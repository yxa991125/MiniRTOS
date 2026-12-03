"""Exact loaded-byte comparison for the two finite Idle read diagnostics."""
import io
import re

from elftools.elf.elffile import ELFFile

from timing_calibration import require


def elf(data):
    return ELFFile(io.BytesIO(data))


def loads(data):
    return [(tuple(s[k] for k in ('p_vaddr', 'p_paddr', 'p_filesz', 'p_memsz', 'p_flags')),
             s.data()) for s in elf(data).iter_segments() if s['p_type'] == 'PT_LOAD']


def canonical(name):
    return re.sub(r'17h[0-9a-f]{16}E$', 'E', name)


def functions(data):
    e = elf(data)
    result = {}
    symbols = sorted(e.get_section_by_name('.symtab').iter_symbols(), key=lambda s: s['st_value'])
    counts = {}
    for s in symbols:
        if s['st_info']['type'] != 'STT_FUNC' or not s['st_size']:
            continue
        key = canonical(s.name)
        counts[key] = counts.get(key, 0) + 1
        if counts[key] > 1:
            key += '@'+str(counts[key])
        section = e.get_section(s['st_shndx'])
        at = s['st_value'] & ~1
        offset = at - section['sh_addr']
        result[key] = (at, section.data()[offset:offset+s['st_size']])
    return result


def pair(wfi, awake):
    a, b = loads(wfi), loads(awake)
    require(len(a) == len(b), 'load segment count changed')
    changes = []
    for (ha, da), (hb, db) in zip(a, b):
        require(ha == hb, 'load segment layout changed')
        changes.extend(ha[1]+i for i, (x, y) in enumerate(zip(da, db)) if x != y)
    fa, fb = functions(wfi), functions(awake)
    require(fa.keys() == fb.keys(), 'pair function set changed')
    at, body = fa['cortexos_idle_read_wait']
    require(body == bytes.fromhex('30bf7047')
            and fb['cortexos_idle_read_wait'] == (at, bytes.fromhex('00bf7047')),
            'expected WFI/NOP then BX LR')
    require(changes == [at], 'pair differs outside the wait instruction')
    require(all(fa[k] == fb[k] for k in fa if k != 'cortexos_idle_read_wait'),
            'non-wait function changed')
    return dict(wait_address=at, changed_loaded_bytes=1, load_segments=len(a),
                wfi_hex=body.hex(), awake_hex=fb['cortexos_idle_read_wait'][1].hex(),
                function_count=len(fa), other_loaded_bytes_identical=True)


