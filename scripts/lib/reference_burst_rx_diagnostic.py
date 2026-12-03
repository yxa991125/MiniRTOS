"""Thirteen-word, nonhalting RX diagnostic for the sealed Debug burst failure."""
import base64
import io
import json
from pathlib import Path
import struct

from elftools.elf.elffile import ELFFile
import reference_rx_diagnostic as errors

clock, image, common = errors.clock, errors.image, errors.common
ROOT = common.ROOT
FAILURE = 'runs/mpu-debug-gated-hil/20261101-v1/closeout.json'
FAILURE_SHA = 'AE6280C973F5564A42539981C6F3BE5A5DA9DA8A1CF184E3609B7B0F442CFEF8'
FIRMWARE_SHA = '3273134A6A8E839521DD8AE4449D94A9A0CBA4853F1822AB6800E0DBCCE0DD65'
BUILD = 'runs/build/20261101_111339_ecad98_f411-nucleo_debug_protected-reference'
FAILED = 'runs/mpu-reference-backpressure-hil/20261101-122318-f4a0ad'
SPAN_SPEC = (('errors', 0x20004a78, 1), ('overflows', 0x20004a88, 1),
             ('received', 0x20004a08, 1), ('error_detail', 0x20004a98, 8),
             ('dhcsr', 0xe000edf0, 1), ('freeze', 0xe0042008, 1))


def selected(path):
    return path is not None and Path(path).resolve() == (ROOT/FAILURE).resolve()


def audit(data):
    clock.require(image.sha(data) == FIRMWARE_SHA, 'sealed burst Debug ELF required')
    elf = ELFFile(io.BytesIO(data))
    clock.require(elf.elfclass == 32 and elf.little_endian and elf['e_machine'] == 'EM_ARM'
                  and elf['e_type'] == 'ET_EXEC', 'ARM ELF32 executable required')
    identities = [s for s in elf.iter_sections() if s.name == '.cortexos.identity']
    clock.require(len(identities) == 1 and identities[0]['sh_size'] == 32
                  and identities[0].data() == struct.pack('<8I', 0x43584944, 1, 32, 1, 11, 0, 3, 0),
                  'ordinary role11 identity required')
    symbols = elf.get_section_by_name('.symtab')
    clock.require(symbols is not None and elf.has_dwarf_info(), 'symbols and DWARF required')
    for (_, address, count), name in zip(SPAN_SPEC[:4],
            ('APP_RX_ERRORS', 'APP_RX_OVERFLOWS', 'APP_RX_BYTES', 'APP_RX_ERROR_DETAIL')):
        matches = [s for s in symbols.iter_symbols() if name in s.name]
        clock.require(len(matches) == 1, 'unique RX diagnostic symbol required')
        symbol = matches[0]
        clock.require(symbol['st_info']['type'] == 'STT_OBJECT' and isinstance(symbol['st_shndx'], int)
                      and symbol['st_size'] == count*4 and symbol['st_value'] == address,
                      'reviewed RX symbol range differs')
        section = elf.get_section(symbol['st_shndx'])
        clock.require(section['sh_flags'] & 7 == 3 and address % 4 == 0
                      and 0x20000000 <= address <= 0x20010000-count*4
                      and section['sh_addr'] <= address <= section['sh_addr']+section['sh_size']-count*4,
                      'RX diagnostic counter outside kernel RAM')
    layouts = set()
    for cu in elf.get_dwarf_info().iter_CUs():
        for die in cu.iter_DIEs():
            if die.tag == 'DW_TAG_structure_type' and die.attributes.get('DW_AT_name') \
                    and die.attributes['DW_AT_name'].value == b'RxErrorCounters':
                layouts.add((errors.legacy.layout.type_bytes(die),
                    tuple(errors.legacy.layout.typed_field(die, (name,)) for name in errors.FIELDS)))
    clock.require(layouts == {(32, tuple((4*i, 4) for i in range(8)))}, 'RX error counter DWARF differs')
    return dict(spans=[list(row) for row in SPAN_SPEC], fields=list(errors.FIELDS), words_per_observation=13)


def prepare(meta_path, failure_path):
    clock.require(selected(failure_path), 'only the sealed burst failure is supported')
    inputs = {}

    def bind(path, expected=None):
        path = Path(path).resolve()
        name = path.relative_to(ROOT).as_posix()
        raw = path.read_bytes()
        digest = image.sha(raw)
        clock.require(expected is None or digest == expected.upper(), 'input hash mismatch: '+name)
        clock.require(name not in inputs or inputs[name] == digest, 'conflicting input hash')
        inputs[name] = digest
        return raw

    failure = json.loads(bind(failure_path, FAILURE_SHA).decode('utf-8-sig'))
    clock.require(failure['status'] == 'debug-baseline-delivered-gated-burst-failed-admission-suspended'
                  and failure['last_flashed_elf_sha256'] == FIRMWARE_SHA
                  and failure['release_restored'] is False and failure['physical_root_cause_proved'] is False,
                  'sealed failed Debug burst required')

    def proof(name):
        return bind(ROOT/name, failure['inputs'][name])

    failed = json.loads(proof(FAILED+'/result.json').decode('utf-8-sig'))
    worker = json.loads(proof(FAILED+'/ordinary-pressure-load.result.json').decode('utf-8-sig'))
    observer = json.loads(proof(FAILED+'/observer.result.json').decode('utf-8-sig'))
    clock.require(failed['status'] == 'failed' and not failed['flashed'] and not failed['reset']
                  and failed['process_tree_unknown'] is False and worker['exit_code'] == 1
                  and worker['parent_live'] is False and observer['owned_process_stopped'] is True,
                  'failed burst and terminal observer/load required')
    gate = proof(FAILED+'/debug-backpressure.armed').decode().strip()
    capture = proof(FAILED+'/capture-response.bin')
    clock.require(gate.startswith('debug-unknown-pressure-v1|')
                  and ('BACKPRESSURE_STIMULUS_ARMED='+gate.split('|')[1]).encode() in capture
                  and b'BACKPRESSURE_STATUS=failed\n' in capture
                  and b'BACKPRESSURE_CLEANUP=restored-resumed\n' in capture,
                  'owned failed capture and restored debug state required')
    rows = [json.loads(row) for row in proof(FAILED+'/load/ordinary/serial.jsonl').decode('utf-8-sig').splitlines()]
    writes = [r for r in rows if r['phase'].startswith('debug-backpressure-tx-')]
    clock.require([r['phase'] for r in writes] == ['debug-backpressure-tx-attempt', 'debug-backpressure-tx-written']
                  and all(r['encoding'] == 'base64' and base64.b64decode(r['text'], validate=True) == b'?\n'*256 for r in writes)
                  and rows[-1]['phase'] == 'rx-line' and rows[-1]['text'] == 'ERR line_drop\r',
                  'one completed burst and failed reply required')
    meta_path = Path(meta_path).resolve()
    clock.require(meta_path == ROOT/BUILD/'build_meta.json', 'receipt is not the sealed burst image owner')
    meta = json.loads(proof(BUILD+'/build_meta.json').decode('utf-8-sig'))
    clock.require(meta['status'] == 'passed' and type(meta['exit_code']) is int and meta['exit_code'] == 0
                  and meta['runnable'] is True and meta['flash_allowed'] is True
                  and (meta['board'], meta['target'], meta['mode'], meta['profile'])
                      == ('f411-nucleo', 'thumbv7em-none-eabihf', 'protected-reference', 'debug')
                  and meta['firmware_sha256'] == FIRMWARE_SHA
                  and Path(meta['output_dir']).resolve() == ROOT/BUILD
                  and Path(meta['snapshot']).resolve() == ROOT/BUILD/'CortexOS.elf', 'sealed runnable Debug receipt required')
    sources = json.loads(proof(BUILD+'/source_hashes.json').decode('utf-8-sig'))
    clock.require(isinstance(sources, list) and len(sources) == 156, 'complete native source inventory required')
    seen = set()
    for row in sources:
        name = Path(row['path'])
        clock.require(not name.is_absolute() and '..' not in name.parts, 'invalid native source path')
        normalized = (ROOT/name).resolve().relative_to(ROOT).as_posix()
        clock.require(normalized not in seen, 'duplicate native source path')
        seen.add(normalized)
        bind(ROOT/name, row['sha256'])
    data = proof(BUILD+'/CortexOS.elf')
    for name in ('scripts/lib/reference_burst_rx_diagnostic.py', 'scripts/lib/reference_rx_diagnostic.py',
                 'scripts/lib/reference_diagnostic.py', 'scripts/lib/app_isolation_image.py'):
        bind(ROOT/name)
    return dict(schema=1, status='offline-burst-failure-read-plan-ready', profile='debug', inputs=inputs,
        firmware_sha256=FIRMWARE_SHA, layout=audit(data), fixture_protocol=errors.PROTOCOL,
        diagnostic_scope='Non-atomic error counters after the sealed burst, not attribution to that burst or its reset epoch',
        runtime_image_attested=False, root_cause_proved=False, hardware_access=False, complete_goal=False)


class FixedReader(errors.FixedReader):
    def __init__(self, connection, plan):
        clock.require(plan['firmware_sha256'] == FIRMWARE_SHA and plan['fixture_protocol'] == errors.PROTOCOL
                      and plan['layout']['spans'] == [list(row) for row in SPAN_SPEC], 'fixed burst RX spans changed')
        # The v1 word labels/order are unchanged; only the reviewed ELF-bound addresses differ.
        clock.require([(name, n) for name, _, n in SPAN_SPEC] == [(name, n) for name, _, n in errors.SPAN_SPEC],
                      'error decoder word order changed')
        clock.ReadOnlyTcl.__init__(self, connection)
        self.request = 'concat '+' '.join(f'[read_memory 0x{at:08x} 32 {count}]' for _, at, count in SPAN_SPEC)


class Backend(errors.Backend):
    def prepare_plan(self):
        return prepare(self.args.build_meta, self.args.failure_evidence)

    def make_reader(self, connection):
        return FixedReader(connection, self.plan)
