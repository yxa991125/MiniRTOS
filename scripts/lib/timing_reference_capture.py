"""Fixed reference HIL spans, resource admission and normal restore contract."""
import json
from pathlib import Path
import re
import time

import timing_reference as packet
import timing_probe as legacy
from timing_calibration import require, uint, parse_values
from timing_calibration_image import sha

ELF_SHA = "0C1B86959DC14FC7C8C2E1B4820BEB051E45B57AB64F6570FD546A3683F23022"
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
RESOURCE = "runs/mpu-reference-capture-hil/20261110-v1"
STACK_SHA = "5414B824C25216F884ED9BC769DBF75AE7CF6226ACC68DAF9259F6182A74282D"
RESOURCE_SHA = "DA350F481594E1302F170D7197B0FBDF76C1A167347B77AC152889C02D432A56"
LIVE = ((0x40023800, 1), (0x40023804, 1), (0x40023808, 1), (0x4002388C, 1),
        (0x40023844, 1), (0x40023824, 1), (0x40023870, 1),
        (0x40000000, 1), (0x40000028, 1), (0x4000002C, 1), (0x40023840, 1),
        (0xE0042004, 1), (0xE0042008, 1), (0xE004200C, 1),
        (0xE0001000, 1), (0xE000EDFC, 1), (0xE000E100, 8), (0xE000E010, 1),
        (0x40023C14, 1), (0xE000EDF0, 1), (0xE000ED28, 2), (0xE000ED04, 1))
LIVE_WORDS = 30


def resources(root, digest):
    root = Path(root).resolve()
    require(digest == ELF_SHA, "reference fixture has no reviewed stack bound")
    paths = {RESOURCE + "/stack-extraction.json": STACK_SHA,
             RESOURCE + "/resource-review.json": RESOURCE_SHA}
    for path, expected in paths.items():
        require(sha((root / path).read_bytes()) == expected, "resource proof changed")
    review = json.loads((root / RESOURCE / "resource-review.json").read_text(encoding="utf-8"))
    roots = {r["name"]: r for r in review["roots"]}
    require(review["elf_sha256"] == digest and review["initial_msp"] == 0x20020000
            and review["ram_objects_end"] <= 0x2001E000
            and all(roots[n]["ordinary_call_chain_upper_bytes"] == b and roots[n]["reachable_gap_sites"] == 0
                    for n, b in (("Reset", 2432), ("main", 2432), ("HardFault", 8), ("DefaultHandler", 8))),
            "reference resource scope mismatch")
    # No enabled NVIC IRQ or SysTick in this trusted fixture. Conservatively
    # reserve extended+padded hardware frames for HardFault and a preempting NMI.
    return dict(inputs=paths, thread_upper_bytes=2432, fatal_levels=2,
                hardware_frame_bytes=108, fatal_handler_bytes=8, msp_upper_bytes=2664,
                stack_bytes=8192, margin_bytes=5528, full_resource_accepted=False)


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


def command(addresses):
    at = uint(addresses["record"])
    require(addresses["bytes"] == packet.WORDS * 4 and at % 4 == 0
            and 0x20000000 <= at <= 0x2001E000 - packet.WORDS * 4,
            "reference record overlaps stack or is outside RAM")
    return "list " + " ".join(f"{{*}}[read_memory 0x{address:08x} 32 {count}]"
                              for address, count in ((at, packet.WORDS), *LIVE))


def validate(words, live):
    result = packet.validate(words)
    require(type(live) is list and len(live) == LIVE_WORDS, "reference live register length")
    for value in live:
        uint(value)
    require(live[:7] == words[22:29], "live/restored RCC mismatch")
    require(live[7:10] == [1, 83, 0xFFFFFFFF] and live[10] & 1, "live TIM2 configuration")
    require(live[11:14] == [0, 0, 0] and live[14] == words[51] and live[15] == words[52],
            "live debug/freeze/DWT configuration")
    require(live[16:24] == [0] * 8 and live[24] & 3 == 0, "live interrupts enabled")
    legacy.watchdog(live[25])
    require(live[26] & ((7 << 17) | 8) == 0 and live[27:29] == [0, 0]
            and live[29] & (0x1FF | (1 << 22) | (1 << 26) | (1 << 28)) == 0,
            "reference halted/sleeping/faulted/pending")
    return result


def collect(reader, plan, emit, clock_ns=time.perf_counter_ns, sleep=time.sleep):
    require(plan["fixture_protocol"] == packet.PROTOCOL and plan["timing_case"] == packet.CASE,
            "explicit reference capture plan required")
    request = command(plan["addresses"])
    start = clock_ns()
    sleep(0.2)
    first, result = None, None
    for index in range(2):
        before = clock_ns()
        try:
            raw = reader._exchange(request)
            after = clock_ns()
            emit(dict(index=index, before_ns=before, after_ns=after, request=request, raw_hex=raw.hex()))
            values = parse_values(raw)
            require(len(values) == packet.WORDS + LIVE_WORDS, "incomplete/extra reference reply")
            require(0 <= after - before <= 1_000_000_000 and 0 <= after - start <= 3_000_000_000,
                    "reference read window exceeded")
            result = validate(values[:packet.WORDS], values[packet.WORDS:])
            if first is None:
                first = values[:packet.WORDS]
                sleep(0.1)
            else:
                require(values[:packet.WORDS] == first, "published reference packet changed")
        except Exception as error:
            reader.failed = True
            emit(dict(index=index, error=str(error), partial_raw_hex=reader.last_raw.hex()))
            raise
    return dict(status="reference-frequency-ratio-observed", stable_reads=2, **result)


def reset_config(probe, prefix, sp, pc):
    text = legacy.reset_config(probe, prefix, sp, pc)
    marker = "resume\necho {FIXTURE_RESET_VECTOR_DEBUG_CHECKED_AND_RESUMED}"
    require(text.count(marker) == 1, "unreviewed legacy reset sequence")
    addition = debug_checks(halted=True) + "echo {REFERENCE_RESET_NO_BREAKPOINTS_OR_FREEZE}\n"
    return text.replace(marker, addition + marker)


def debug_checks(halted):
    require(type(halted) is bool, "explicit expected halt state required")
    return """set debug [lindex [read_memory 0xE0042004 32 1] 0]
set freeze1 [lindex [read_memory 0xE0042008 32 1] 0]
set freeze2 [lindex [read_memory 0xE004200C 32 1] 0]
set fpctrl [lindex [read_memory 0xE0002000 32 1] 0]
set fpcomp [read_memory 0xE0002008 32 8]
set dwtctrl [lindex [read_memory 0xE0001000 32 1] 0]
set halted [lindex [read_memory 0xE000EDF0 32 1] 0]
if {$debug != 0 || $freeze1 != 0 || $freeze2 != 0 || ($fpctrl >> 28) != 0 || ($fpctrl & 0x7ff0) != 0x260 || [llength $fpcomp] != 8 || ($dwtctrl >> 28) != 4} { error {Reference debug ownership refused} }
foreach value $fpcomp { if {$value != 0} { error {Foreign FPB comparator} } }
foreach address {0xE0001028 0xE0001038 0xE0001048 0xE0001058} {
    set function [lindex [read_memory $address 32 1] 0]
    if {($function & 15) != 0} { error {Foreign DWT comparator} }
}
""" + f"if {{($halted & 0x20000) != {0x20000 if halted else 0}}} {{ error {{Unexpected reference halt state}} }}\n"


def smoke_summary(stdout, root, *, expected_sha=NORMAL_SHA):
    require(type(expected_sha) is str and expected_sha in RESTORE_PROFILES, "unreviewed ordinary smoke image")
    matches = re.findall(r"(?m)^smoke ok: ([^\r\n]+)\s*$", stdout)
    require(len(matches) == 1, "normal restore smoke receipt missing/duplicated")
    directory = Path(matches[0].strip()).resolve()
    directory.relative_to(Path(root).resolve() / "runs/smoke")
    summary = json.loads((directory / "summary.json").read_text(encoding="utf-8-sig"))
    require(summary["mode"] == "protected-reference" and summary["firmware_sha256"] == expected_sha
            and summary["commands_sent"] == 5 and summary["commands_passed"] == 5
            and summary["commands_failed"] == 0 and summary["boot_seen"] is True,
            "ordinary normal restore smoke incomplete")
    return dict(directory=str(directory), summary=summary,
                physical_output_verified=False, full_resource_accepted=False)
