"""Admitted ordinary reference restore images."""
import json
from pathlib import Path
import re
from hil_observation import require
from hil_digest import sha

NORMAL_SHA = "43E00BF47343C68BD7D28A03CD3D5F05D4FCEF720B29F7790AE436EFF36E4159"
NORMAL = "runs/build/20261110_161138_4f845f_f411-nucleo_release_protected-reference"
NORMAL_META_SHA = "F707E9F75A91083ED4C3D82E674AF1DBCD318F9B685ADF076B8B7C691A40028C"
NORMAL_SOURCES_SHA = "7E7CC78572D1913E0BC2081B1D4F7376439D00D48B7F60C815493764B95186E0"
CURRENT_NORMAL_SHA = "B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69"
CURRENT_NORMAL = "runs/build/20261111_152459_4edfb5_f411-nucleo_release_protected-reference"
DEFERRED_NORMAL_SHA = "D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303"
DEFERRED_NORMAL = "runs/build/20261112_164123_ae2219_f411-nucleo_release_protected-reference"
STARTUP_NORMAL_SHA = "DB745BF0D112CF386859E16C932BF43227C6C7AA7583916B72AB95ECD0FF9349"
STARTUP_NORMAL = "runs/build/20261115_184211_59c637_f411-nucleo_release_protected-reference"
RESTORE_PROFILES = {
    '3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92': (
        'runs/build/20261201_201648_02ecc4_f411-nucleo_release_protected-reference',
        '19C2182F039E786C2E457E0C745D766081A2A65D01CC954514FAB64390384E74',
        '053F422C7808E0ED7AC84242AF9CFFFC62D67822D6191D220CCBDA4092BE56FD'),
    STARTUP_NORMAL_SHA: (STARTUP_NORMAL,
        "918F549AE9B6CC1559C26A005C9A4D73FA5C2297155D7C10CC45BF7D3B6D547A",
        "4DECA137835003D9202A3E787074A294B501FA947289F19BAFF8B007823519E8"),
    NORMAL_SHA: (NORMAL, NORMAL_META_SHA, NORMAL_SOURCES_SHA),
    CURRENT_NORMAL_SHA: (CURRENT_NORMAL,
        "3C8BA85220DF98E4C4AB5114702848AE899C0396425A2CC2B39C39CC2DE7DEF2",
        "51409AB8509209D5D93666BB629DC2B7D12DE1E3FC5062587633FAD9924B9DF3"),
    DEFERRED_NORMAL_SHA: (DEFERRED_NORMAL,
        "17EEA305A9029B4BA8DC49E722AC196D04776546D4691282014443BBF4B37AB7",
        "89F78231C1A4F3A5B527E483AE00BDA93946FE6D4D782F7881CBB17F58B3F625"),
}
# Same complete D459 ELF, rebuilt with the current 156-source inventory.
# Keep the historical receipt above intact; only this exact alias is admitted.
RESTORE_ALIASES = {
    (DEFERRED_NORMAL_SHA, "runs/build/20261114_035559_e05c79_f411-nucleo_release_protected-reference"): (
        "C53E4651417B0A380B23061BEB768B9E433CB35B2B67077C6F520733AB8BBECE",
        "2DC1CBCE4F8297737BEB70F0DDEB326F7E084480308754E0BB866E83EF336A85"),
    (DEFERRED_NORMAL_SHA, "runs/build/20261113_201508_c99dcf_f411-nucleo_release_protected-reference"): (
        "52AD605E6EA153C6CED12A7EACF9FEC257EF372BBAE13F88829D4160AD78AC52",
        "1DDB1A681C0C457A77B120046AEA9BBCB601758DBD4CAC056EBBA2275371C9BB"),
}
def restore_plan(meta_path, root, *, expected_sha=NORMAL_SHA):
    root, meta_path = Path(root).resolve(), Path(meta_path).resolve()
    require(type(expected_sha) is str and expected_sha in RESTORE_PROFILES, "unreviewed ordinary restore image")
    normal, meta_sha, sources_sha = RESTORE_PROFILES[expected_sha]
    for (digest, directory), (alias_meta, alias_sources) in RESTORE_ALIASES.items():
        if digest == expected_sha and meta_path == root / directory / "build_meta.json":
            normal, meta_sha, sources_sha = directory, alias_meta, alias_sources
    require(meta_path == root / normal / "build_meta.json", "explicit reviewed ordinary restore receipt required")
    raw = meta_path.read_bytes()
    require(sha(raw) == meta_sha, "normal restore receipt changed")
    meta = json.loads(raw.decode("utf-8-sig"))
    source_path = meta_path.parent / "source_hashes.json"
    source_bytes = source_path.read_bytes()
    require(sha(source_bytes) == sources_sha, "normal restore source inventory changed")
    require(meta["mode"] == "protected-reference" and meta["profile"] == "release"
            and meta["board"] == "f411-nucleo" and meta["firmware_sha256"] == expected_sha
            and meta["status"] == "passed" and meta["exit_code"] == 0, "normal restore role/profile mismatch")
    inputs = {meta_path.relative_to(root).as_posix(): meta_sha,
              source_path.relative_to(root).as_posix(): sources_sha}
    rows = json.loads(source_bytes.decode("utf-8-sig"))
    inventory_size = 168 if expected_sha == '3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92' else 156
    require(len(rows) == inventory_size, "normal source count mismatch")
    seen = set()
    for row in rows:
        path = (root / row["path"]).resolve()
        name = path.relative_to(root).as_posix()
        require(name not in seen and sha(path.read_bytes()) == row["sha256"].upper(), "normal restore source drift")
        seen.add(name)
        inputs[name] = row["sha256"].upper()
    image = (meta_path.parent / "CortexOS.elf").resolve()
    require(sha(image.read_bytes()) == expected_sha, "ordinary restore ELF changed")
    inputs[image.relative_to(root).as_posix()] = expected_sha
    return dict(meta=str(meta_path), image=str(image), firmware_sha256=expected_sha, inputs=inputs)
