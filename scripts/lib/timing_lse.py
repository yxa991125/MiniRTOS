"""Decode the dedicated TIM5/LSE capture; reference accuracy stays explicit."""
from fractions import Fraction
import io
import json
from pathlib import Path
import struct

from elftools.elf.elffile import ELFFile
from timing_calibration import require, uint
from timing_calibration_image import sha

COUNT = 129
WORDS = 64 + COUNT * 7
ARM = 0x4C534531
PROTOCOL = 'lse-tim5-reference-v1'

def ratio_band(ticks, periods, *, endpoint_ticks, reference_error_ppm):
    require(type(ticks) is int and type(periods) is int and periods > 0, 'integer capture ratio required')
    require(type(endpoint_ticks) is int and 0 <= endpoint_ticks < ticks, 'explicit capture endpoint error required')
    require(type(reference_error_ppm) in (int, Fraction) and 0 <= reference_error_ppm < 1_000_000,
            'explicit total LSE error required')
    error = Fraction(reference_error_ppm, 1_000_000)
    return (Fraction(ticks - endpoint_ticks, periods) * 32768 * (1 - error),
            Fraction(ticks + endpoint_ticks, periods) * 32768 * (1 + error))

def decode(words):
    require(type(words) is list and len(words) == WORDS, 'LSE record length')
    for word in words:
        uint(word)
    require(words[1:3] == [1, 6] and words[6:8] == [WORDS, 0], 'LSE schema/case/initialization')
    require(words[45:49] == [COUNT, 8, 1024, 8_400_000] and words[63] == ARM,
            'LSE sample/edge/window/arm contract')
    before, during, after = words[8:16], words[16:24], words[24:32]
    cr, pll, cfgr, dck, enable, reset, bdcr, pwr = before
    require(cr & 0x030F0003 == 0x03000003 and pll & (1 << 22) == 0
            and cfgr & 0xFFFF == 0x100A and dck & (1 << 24) == 0,
            'LSE independent HSI PLL/AHB/APB/TIMPRE source')
    m, n, p = pll & 63, (pll >> 6) & 511, 2 * (((pll >> 16) & 3) + 1)
    require(2 <= m <= 63 and 50 <= n <= 432
            and 1_000_000 * m <= 16_000_000 <= 2_000_000 * m
            and 100_000_000 * m <= 16_000_000 * n <= 432_000_000 * m
            and 16_000_000 * n == 84_000_000 * m * p,
            'LSE PLL multiplier/divisors')
    require(enable & 9 == 1 and reset & 8 == 0 and bdcr == 0 and after == before,
            'LSE/TIM5 ownership or clock/backup restoration')
    require(words[50:55] == [0] * 5 and words[57] & 3 == 0 and words[58:61] == [0] * 3
            and words[55] & ((1 << 25) | 1) == 1 and words[56] & (1 << 24),
            'LSE context/interrupts/debug/counter')
    if words[3] == 4:
        require(words[0] == 0x80000004 and words[4:6] == [0, 0] and words[49] == 1
                and not any(words[64:]), 'invalid missing-LSE receipt')
        return dict(protocol=PROTOCOL, status='lse-not-ready-within-cycle-budget',
                    lse_available=False, cleanup_verified=True, physical_calibration_verified=False)
    require(words[:6] == [2, 1, 6, 0, 0, COUNT] and words[49] == 4, 'LSE capture incomplete/failed')
    require(during[:4] == before[:4] and during[4] == enable | (1 << 28) | 8
            and during[5] == reset and during[6] == 3 and during[7] == words[62] | (1 << 8),
            'LSE armed clock/backup state')
    require(words[32:40] == [1, 0, 13 << 8, 1 << 12, 0, 0xFFFFFFFF, 2 << 6, 0]
            and words[44] == 83, 'TIM5/TIM2 capture configuration')
    span = (words[41] - words[40]) & 0xFFFFFFFF
    timer_span = (words[43] - words[42]) & 0xFFFFFFFF
    require(0 < span < 8_400_000 and abs(timer_span * 84 - span) <= 512,
            'LSE whole window or TIM2/DWT ratio')
    previous = None
    captures = []
    intervals = []
    for i in range(COUNT):
        ccr, sr, after_sr, a, b, x, y = words[64 + i * 7:71 + i * 7]
        a, b = (a - words[40]) & 0xFFFFFFFF, (b - words[40]) & 0xFFFFFFFF
        x, y = (x - words[42]) & 0xFFFFFFFF, (y - words[42]) & 0xFFFFFFFF
        require(sr & 16 and (sr | after_sr) & ~17 == 0, 'missing/overcaptured TIM5 event')
        require(0 < ccr <= b < span and 0 <= a <= b and 0 <= x <= y <= timer_span
                and y - x <= (b - a + 83) // 84 + 1, 'capture counter/read bracket')
        if previous is not None:
            old_ccr, old_b, old_y = previous
            require(ccr > old_ccr and a >= old_b and x >= old_y, 'duplicate/reordered capture')
            intervals.append(ccr - old_ccr)
        previous = ccr, b, y
        captures.append(ccr)
    delta = captures[-1] - captures[0]
    return dict(protocol=PROTOCOL, status='lse-tim5-frequency-ratio-observed', lse_available=True,
                capture_count=COUNT, reference_periods=1024, counter_ticks=delta,
                minimum_interval_ticks=min(intervals), maximum_interval_ticks=max(intervals),
                window_dwt_cycles=span, window_tim2_ticks=timer_span,
                nominal_reference_cpu_hz=str(Fraction(delta * 32768, 1024)),
                nominal_reference_tim2_hz=str(Fraction(delta * 32768, 1024 * 84)),
                cleanup_verified=True, physical_calibration_verified=False,
                historical_timing_samples_calibrated=False, timing_performance_accepted=False)

def prepare(meta_path, root, *, expected_mode):
    root, path = Path(root).resolve(), Path(meta_path).resolve()
    path.relative_to(root / 'runs/build')
    meta = json.loads(path.read_text(encoding='utf-8-sig'))
    require(meta['status'] == 'passed' and meta['exit_code'] == 0 and meta['profile'] == 'release'
            and meta['board'] == 'f411-nucleo' and meta['mode'] == expected_mode
            and meta['runnable'] is True and meta['flash_allowed'] is True, 'reviewed F411 Release receipt required')
    inputs = {path.relative_to(root).as_posix(): sha(path.read_bytes())}
    sources = path.parent / 'source_hashes.json'
    inputs[sources.relative_to(root).as_posix()] = sha(sources.read_bytes())
    for row in json.loads(sources.read_text(encoding='utf-8-sig')):
        source = (root / row['path']).resolve()
        name = source.relative_to(root).as_posix()
        require(name not in inputs and sha(source.read_bytes()) == row['sha256'].upper(), 'source drift: ' + name)
        inputs[name] = row['sha256'].upper()
    image = path.parent / 'CortexOS.elf'
    data = image.read_bytes()
    require(sha(data) == meta['firmware_sha256'], 'image hash mismatch')
    inputs[image.relative_to(root).as_posix()] = sha(data)
    elf = ELFFile(io.BytesIO(data))
    require(elf.elfclass == 32 and elf.little_endian and elf['e_machine'] == 'EM_ARM', 'ARM ELF required')
    identity = elf.get_section_by_name('.cortexos.identity')
    variant, role = (6, 9) if expected_mode == 'timing-probe' else (0, 11)
    require(identity is not None and identity.data() == struct.pack('<8I', 0x43584944, 1, 32, 1, role, variant, 5 if role == 9 else 3, 0),
            'native identity mismatch')
    result = dict(meta=str(path), image=str(image), firmware_sha256=sha(data), inputs=inputs)
    if role == 9:
        require(meta['timing_case'] == 'lse-capture', 'explicit LSE case required')
        symbols = elf.get_section_by_name('.symtab')
        rows = [s for s in symbols.iter_symbols() if s.name == 'CORTEXOS_LSE_CAPTURE_RESULT']
        require(len(rows) == 1 and rows[0]['st_size'] == WORDS * 4, 'unique LSE record layout')
        at = rows[0]['st_value']
        require(at % 4 == 0 and 0x20000000 <= at <= 0x2001E000 - WORDS * 4, 'record overlaps exception stack')
        result['record'] = at
    return result
