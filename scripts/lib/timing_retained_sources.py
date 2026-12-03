"""Explicit source binding for the retained CD52/692F measurement pair."""
from pathlib import Path
import hashlib
import json

SNAPSHOT = 'runs/mpu-lse-load-hil/20261125-002838-c992f7/inputs'
META = 'runs/build/20261124_215731_342a1c_f411-nucleo_release_protected-reference-timing/build_meta.json'
RESTORE = 'runs/build/20261124_215826_c06f7e_f411-nucleo_release_protected-reference/build_meta.json'
IMAGES = {
    META: 'CD52CC5277AEE25647634F1923460095348158CEEFAD66A82C4DF2EE11180CAB',
    RESTORE: '692F527DF5E264F3051A4A444A7CE4591D0FB58B4FBBFC76AE2DF1D89D84FC4B',
}
SOURCES = {
    'build.rs': '4691DC823E1C952928AA8C58C7AF94B824CE2BD3B45279BE14A903BB3C3FBD09',
    'Cargo.toml': '3FE9862FCE4314FE16B90DE8A68CF3DC00F3163B639DA528BBA2B2B7392F61B2',
    'scripts/build/build_board.ps1': 'F69A6864DFFF1F7D37446484C2250F4DD76EC24E74E8EA11BB94C4AC62FCE867',
    'src/task/scheduler.rs': '19143B57D3FF97E6179897646FA67C0D3A710A85B9DEC6A7B6CDC2C29F8D2ADE',
}
ARCHIVAL_TOOLS = {
    'scripts/lib/timing_calibration_image.py': 'BEB7F7FC4ECBE04538592D1309AF70877AC6022907AC3359F0D6A5E6FEB33A18',
    'scripts/lib/timing_metrics_image.py': 'E05AF34199A5D5CA371399520F6B54FEF67C3E4C5365A08578E8382035C4D03C',
}


def require(value, message):
    if not value:
        raise ValueError(message)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest().upper()


def validate_selection(root, meta):
    root, meta = Path(root).resolve(), Path(meta).resolve()
    name = meta.relative_to(root).as_posix()
    require(name in IMAGES, 'retained sources require exact CD52/692F receipt')
    record = json.loads(meta.read_text(encoding='utf-8-sig'))
    require(record.get('firmware_sha256') == IMAGES[name]
            and digest(meta.parent / 'CortexOS.elf') == IMAGES[name],
            'retained source image mismatch')
    return name


def resolve(root, name, enabled=False, *, archival_tool=False):
    root = Path(root).resolve()
    name = str(name).replace('\\', '/')
    relative = Path(name)
    require(name and not relative.is_absolute() and not relative.drive
            and '..' not in relative.parts, 'invalid retained source path')
    path = (root / relative).resolve()
    path.relative_to(root)
    allowed = ARCHIVAL_TOOLS if archival_tool else SOURCES
    if enabled and name in allowed:
        base = (root / SNAPSHOT).resolve()
        base.relative_to(root)
        path = (base / relative).resolve()
        path.relative_to(base)
        require(digest(path) == allowed[name], 'retained source changed: ' + name)
    return path


def bind_inputs(root, inputs):
    """Keep logical budget bindings separate from files actually rechecked/copied."""
    bound = dict(inputs)
    replacements = {}
    for name, expected in SOURCES.items():
        require(bound.get(name) == expected, 'retained plan source missing: ' + name)
        actual = resolve(root, name, True).relative_to(Path(root).resolve()).as_posix()
        require(actual not in bound or bound[actual] == expected, 'conflicting retained physical input')
        del bound[name]
        bound[actual] = expected
        replacements[name] = dict(path=actual, sha256=expected)
    helper = Path(__file__).resolve()
    bound[helper.relative_to(Path(root).resolve()).as_posix()] = digest(helper)
    return bound, dict(protocol='exact-cd52-692f-retained-sources-v1', replacements=replacements,
                      working_tree_rebuilt=False, remaining_inputs_checked_in_place=True)
