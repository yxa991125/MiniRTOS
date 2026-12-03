"""Exact C28/6F8B four-stop SVC observation. No transport or target writes."""
from copy import deepcopy
from hashlib import sha256
import importlib.util
import io
from pathlib import Path
from types import FunctionType, SimpleNamespace

from elftools.elf.elffile import ELFFile
from timing_calibration import require, uint
import svc_tail_observation as tail
import svc_tail_transaction as owned
import timing_metrics as metrics

ROOT = Path(__file__).resolve().parents[2]
FRAME_PATH = "runs/mpu-svc-span-admission/20261111-v1/frame_contract.py"
FRAME_SHA = "D5FD2789D321CFD14C84E7684F326C29E0D44DA9BE0EB7D237704B6F548F198C"
require(sha256((ROOT / FRAME_PATH).read_bytes()).hexdigest().upper() == FRAME_SHA,
        "retained basic-frame contract changed")
spec = importlib.util.spec_from_file_location("svc_span_basic_frame", ROOT / FRAME_PATH)
frames = importlib.util.module_from_spec(spec)
spec.loader.exec_module(frames)
PROTOCOL = "health-heartbeat-entry-return-span-v1"
COST_PROTOCOL = "health-heartbeat-same-call-observer-cost-v1"
PUBLICATION_COST_PROTOCOL = "health-heartbeat-same-call-publication-cost-v1"
FIRST_PUBLICATION_PROTOCOL = "command-first-heartbeat-publication-cost-v1"
COMMAND_STACK = (0x20019020, 0x2001A000)
BEFORE, AFTER = 0x08001856, 0x08001858
NAMES = owned.NAMES + ("r0", "r1", "r2", "r3")
SIZES = dict(owned.SIZES, registers=16, frame=8, ccr=1, icsr=1)
SITES = ("BEFORE", "BEGIN", "RETURN", "AFTER")
ADMITTED_IMAGES = (tail.CURRENT_ELF_SHA, tail.DEFERRED_ELF_SHA, tail.OBSERVER_ELF_SHA, tail.PUBLICATION_ELF_SHA, tail.STARTUP_ELF_SHA)
THREAD_SITES = {
    tail.CURRENT_ELF_SHA: (BEFORE, AFTER), tail.DEFERRED_ELF_SHA: (BEFORE, AFTER),
    tail.OBSERVER_ELF_SHA: (0x0800189E, 0x080018A0),
    tail.PUBLICATION_ELF_SHA: (0x080018D4, 0x080018D6),
    tail.STARTUP_ELF_SHA: (0x08002818, 0x0800281A),
}


def cost_mode(plan):
    return plan.get("span_protocol") in (COST_PROTOCOL, PUBLICATION_COST_PROTOCOL, FIRST_PUBLICATION_PROTOCOL)


def first_publication(plan):
    return plan.get("span_protocol") == FIRST_PUBLICATION_PROTOCOL


def stack_bounds(plan):
    return COMMAND_STACK if first_publication(plan) else (frames.LOW, frames.HIGH)


def diagnostic_begin_pc(plan):
    return plan["same_call_cost_pc"] if cost_mode(plan) else plan["begin_pc"]


def diagnostic_frame_bytes(plan):
    return 8 if cost_mode(plan) else tail.frame_bytes(plan)


def diagnostic_names(plan):
    return NAMES + ("r4",) if cost_mode(plan) else NAMES


def diagnostic_sizes(plan):
    return dict(SIZES, registers=len(diagnostic_names(plan)))


def frame_contract(plan):
    if not tail.has_observer(plan):
        return frames
    # Rebind only the immutable contract's reviewed PC table in a private
    # namespace. Its code and the archived module's globals remain unchanged.
    low, high = stack_bounds(plan)
    context = dict(vars(frames), SITES=dict([THREAD_SITES[plan["firmware_sha256"]]]), LOW=low, HIGH=high)
    for name, value in vars(frames).items():
        if isinstance(value, FunctionType) and value.__globals__ is vars(frames):
            context[name] = FunctionType(value.__code__, context, value.__name__, value.__defaults__, value.__closure__)
    return SimpleNamespace(**context)


def checked_plan(plan):
    owned.checked_plan(plan)
    require(plan["firmware_sha256"] in ADMITTED_IMAGES and plan.get("span_protocol") in (PROTOCOL, COST_PROTOCOL, PUBLICATION_COST_PROTOCOL, FIRST_PUBLICATION_PROTOCOL)
            and plan.get("thread_sites") == list(THREAD_SITES[plan["firmware_sha256"]])
            and plan.get("registered_command_stack" if first_publication(plan) else "registered_health_stack")
                == list(stack_bounds(plan)), "exact span plan required")
    require((plan["firmware_sha256"] == tail.STARTUP_ELF_SHA) == first_publication(plan),
            "startup image requires its explicit first-publication protocol")
    if cost_mode(plan):
        publication = tail.has_publication(plan)
        expected = FIRST_PUBLICATION_PROTOCOL if plan["firmware_sha256"] == tail.STARTUP_ELF_SHA else (PUBLICATION_COST_PROTOCOL if publication else COST_PROTOCOL)
        require(plan["firmware_sha256"] in (tail.OBSERVER_ELF_SHA, tail.PUBLICATION_ELF_SHA, tail.STARTUP_ELF_SHA)
                and plan["span_protocol"] == expected
                and type(plan.get("same_call_cost_pc")) is int
                and plan["same_call_cost_pc"] == (0x08000220 if publication else 0x08000214)
                and type(plan.get("same_call_cost_frame_bytes")) is int and plan["same_call_cost_frame_bytes"] == 8,
                "same-call observer requires its exact image/protocol/post-read site")
    else:
        require(not tail.has_publication(plan), "publication image requires its separate same-call protocol")
        require("same_call_cost_pc" not in plan and "same_call_cost_frame_bytes" not in plan,
                "observer cost site requires its separate protocol")
    return plan


def prepare(meta, root, *, observer_costs=False, first_update=False):
    require(type(observer_costs) is bool, "explicit observer cost selector required")
    require(type(first_update) is bool and (not first_update or observer_costs), "first publication requires observer costs")
    plan = tail.prepare(meta, root, publication_span=observer_costs)
    require(plan["firmware_sha256"] in ADMITTED_IMAGES, "span requires an exact admitted reference image")
    require((plan["firmware_sha256"] == tail.STARTUP_ELF_SHA) == first_update,
            "first publication is exclusive to the startup-fixed image")
    raw = (Path(meta).parent / "CortexOS.elf").read_bytes()
    elf = ELFFile(io.BytesIO(raw))
    before, after = THREAD_SITES[plan["firmware_sha256"]]
    address = before-14
    expected = bytes.fromhex("40f21710" + ("2146" if first_update else "3146") + "c4f258300022002301df0028")
    sections = [s for s in elf.iter_sections() if s["sh_flags"] & 6 == 6
                and s["sh_addr"] <= address and address+len(expected) <= s["sh_addr"]+s["sh_size"]]
    require(len(sections) == 1, "heartbeat sequence must be uniquely executable")
    offset = address-sections[0]["sh_addr"]
    require(sections[0].data()[offset:offset+len(expected)] == expected, "exact request/SVC/continuation bytes changed")
    table = elf.get_section_by_name(".symtab")
    owner = "command_worker13reference_run" if first_update else "health_worker3run"
    health = [s for s in table.iter_symbols() if s["st_info"]["type"] == "STT_FUNC" and owner in s.name]
    require(len(health) == 1 and (health[0]["st_value"] & ~1) <= address
            and address+len(expected) <= (health[0]["st_value"] & ~1)+health[0]["st_size"],
            "heartbeat site must belong to the linked health run")
    plan.update(span_protocol=PROTOCOL, thread_sites=[before, after],
                registered_health_stack=list(COMMAND_STACK if first_update else (frames.LOW, frames.HIGH)), hardware_entry_ready=False,
                initial_sample_policy=("first command heartbeat; empty original bank and publication fields required; no retry"
                                       if first_update else "first reaching selected heartbeat site; preserve preceding bank, no cold assumption"))
    plan["inputs"][FRAME_PATH] = FRAME_SHA
    if observer_costs:
        require(plan["firmware_sha256"] in (tail.OBSERVER_ELF_SHA, tail.PUBLICATION_ELF_SHA, tail.STARTUP_ELF_SHA),
                "same-call observer requires an exact admitted observer image")
        publication = tail.has_publication(plan)
        plan.update(span_protocol=FIRST_PUBLICATION_PROTOCOL if first_update else (PUBLICATION_COST_PROTOCOL if publication else COST_PROTOCOL),
                    same_call_cost_pc=0x08000220 if publication else 0x08000214, same_call_cost_frame_bytes=8)
    if first_update:
        plan["registered_command_stack"] = plan.pop("registered_health_stack")
    return checked_plan(plan)


def snapshot(plan, value, site):
    sizes, names = diagnostic_sizes(plan), diagnostic_names(plan)
    require(site in SITES and type(value) is dict and set(value) == set(sizes), "span snapshot schema")
    for key, count in sizes.items():
        if key == "registers":
            require(type(value[key]) is dict and set(value[key]) == set(names), "complete native registers required")
            for word in value[key].values(): uint(word)
        elif count == 1:
            uint(value[key])
        else:
            tail.word_bytes(value[key], count)
    r = value["registers"]
    if tail.has_observer(plan) and not tail.has_publication(plan):
        require(value["window"][7] & 0xFF00 == 0, "reserved observer-window byte is nonzero")
    require(value["cycles"][0] == value["cycles"][1] and 1_000_000 <= value["counter_gap_ns"] <= 1_000_000_000,
            "halted DWT must be stable over bounded gap")
    require(value["dwtctrl"] & 0x02000001 == 1 and value["demcr"] & 0x1000000
            and value["dhcsr"] & 0x20A0001 == 0x20001 and value["freeze"] == 0x1800,
            "counter/debug/freeze contract differs")
    require(value["faults"] == [0, 0, 2] and value["priorities"] == tail.PRIORITIES
            and value["ccr"] & 512, "fault/IRQ/stack-alignment contract differs")
    require(r["xpsr"] & 0x0700FC00 == 0x01000000
            and [r["primask"], r["basepri"], r["faultmask"]] == [0, 0, 0], "unexpected execution state")
    before, after = plan["thread_sites"]
    expected_pc = dict(zip(SITES, [before, diagnostic_begin_pc(plan), plan["return_pc"], after]))[site]
    require(r["pc"] == expected_pc, "wrong native stop site")
    handler = site in ("BEGIN", "RETURN")
    require((r["xpsr"] & 511) == (11 if handler else 0)
            and r["control"] == (1 if handler else 3), "wrong Thread/Handler privilege")
    require(value["icsr"] & 511 == (11 if handler else 0), "ICSR active exception differs")
    if handler:
        require(r["sp"] == r["msp"] and tail.MSP_LOW <= r["msp"] <= tail.MSP_HIGH
                and r["msp"] % 4 == 0, "Handler MSP outside trusted bounds")
        f = frame_contract(plan).frame(value["frame"], r["psp"], 0xFFFFFFFD)
        require(value["frame"][:2] == [0, 0], "HeartbeatOwn must have returned success")
        require((site == "BEGIN" and r["msp"] == tail.MSP_HIGH-diagnostic_frame_bytes(plan) and value["saved_lr"] == 0xFFFFFFFD)
                or (site == "RETURN" and r["msp"] == tail.MSP_HIGH and r["lr"] == 0xFFFFFFFD
                    and value["saved_lr"] == 0), "software frame/EXC_RETURN differs")
    else:
        low, high = stack_bounds(plan)
        require(r["sp"] == r["psp"] and low+32 <= r["psp"] <= high
                and r["psp"] % 4 == 0 and r["msp"] == tail.MSP_HIGH
                and not any(value["frame"]) and value["saved_lr"] == 0, "Thread stack/sentinel differs")
        f = None
    window = metrics.window(tail.word_bytes(value["window"], 8), plan)
    require(window["phase"] == 2 and not any(window["owners"][:6])
            and window["owners"][6] == (0x97 if site == "BEGIN" else 0), "not a sole completed heartbeat")
    bank = metrics.unbank(metrics.decode(tail.word_bytes(value["svc"], 606), plan["metrics"]["svc"]["layout"]))
    for row in bank["classes"]:
        metrics.histogram(row["histogram"], 100)
    require(bank["faults"]["rejected_samples"] == 0 and bank["faults"]["flags"] & ~metrics.BUDGET_FAULT == 0,
            "invalid preceding SVC bank")
    return dict(registers=r, window=window, bank=bank, frame=f)


def delta(end, start):
    result = (end-start) & 0xFFFFFFFF
    require(0 < result < 1 << 31, "stopped/reversed/ambiguous cycle span")
    return result


def validate_cost(plan, snapshots, checked, restored):
    a, b, c, d = checked
    require(b["bank"] == c["bank"] == d["bank"], "SVC bank changed after svc_end")
    for key in ("svc_lo", "svc_hi", "svc_cycles"):
        require(b["window"][key] == c["window"][key] == d["window"][key], "same-call Start changed")
    before, after = a["bank"], b["bank"]
    for bank in (before, after):
        maximum = max(row["histogram"]["maximum"] for row in bank["classes"])
        largest = bank["largest"]
        require(largest["operation"] < 30 and bank["classes"][largest["operation"]]["histogram"]["maximum"] == maximum,
                "SVC largest witness operation mismatch")
        metrics.sample(largest["sample"], maximum)
        metrics.faults(bank["faults"], maximum > 100)
        for index, row in enumerate(bank["classes"]):
            count = sum(row["histogram"]["bins"])
            require(row["blocked"]+row["rejected"] <= count, "SVC outcomes exceed samples")
            if index == 0:
                require(row["rejected"] == count and row["blocked"] == 0, "unknown SVC was not rejected")
    for index, (old, new) in enumerate(zip(before["classes"], after["classes"])):
        if index != 23:
            require(old == new, "another SVC class changed")
            continue
        require(old["blocked"] == new["blocked"] and old["rejected"] == new["rejected"], "not a successful heartbeat")
        x, y = old["histogram"], new["histogram"]
        changes = [end-start for start, end in zip(x["bins"], y["bins"])]
        require(changes.count(1) == 1 and all(v in (0, 1) for v in changes), "not one original heartbeat update")
        require(y["maximum"] >= x["maximum"] and y["exceeded"]-x["exceeded"] in (0, 1), "heartbeat metadata regressed")
        added = changes.index(1)
        low, high = metrics.bin_range(added)
        if y["maximum"] > x["maximum"]:
            require(low <= y["maximum"] <= high, "new maximum not in the inserted bin")
        else:
            require(low <= x["maximum"], "inserted bin exceeds preserved maximum")
        if high <= 100 or low > 100:
            require(y["exceeded"]-x["exceeded"] == int(low > 100), "wrong exceeded-count delta")
    require({k:v for k,v in before["faults"].items() if k != "flags"}
            == {k:v for k,v in after["faults"].items() if k != "flags"}, "SVC rejection/fault counters changed")
    if before["largest"] != after["largest"]:
        require(after["largest"]["operation"] == 23 and after["largest"]["sample"]["upper_us"] > before["largest"]["sample"]["upper_us"],
                "largest witness was not raised by this heartbeat")
    counts = [s["cycles"][0] for s in snapshots]
    start, end = b["registers"]["r4"], b["registers"]["r1"]
    prefix, body, postlude, returned, total = (delta(start, counts[0]), delta(end, start),
        delta(counts[2], end), delta(counts[3], counts[2]), delta(counts[3], counts[0]))
    require(delta(counts[1], end) <= postlude and prefix+body+postlude+returned == total,
            "same-call observer partitions do not conserve the full span")
    publication = tail.has_publication(plan)
    require(body <= 16256 if publication else body < 65535, "independent cycle observation saturated")
    if publication:
        require(b["registers"]["r0"] == plan["metrics"]["window"]["address"],
                "post-publication-read R0 is not the actual window pointer")
        inner = b["window"]["svc_observed_cycles"]
        prior_inner = a["window"]["svc_observed_cycles"]
        prior_units = a["window"]["svc_published_cycles_64"]
        require(bool(prior_inner) == bool(prior_units) and prior_units*64 >= prior_inner
                and prior_inner >= before["largest"]["sample"]["cycles"],
                "preceding publications do not cover the preceding sample")
        require(inner == c["window"]["svc_observed_cycles"] == d["window"]["svc_observed_cycles"]
                and inner >= max(1, prior_inner, after["largest"]["sample"]["cycles"]),
                "inner publication changed after the selected read")
        require(inner == a["window"]["svc_observed_cycles"] or 0 < inner <= body,
                "new inner maximum exceeds the same-call outer span")
        field, quantum = "svc_published_cycles_64", 64
    else:
        require(b["registers"]["r0"] == 1, "svc_end did not admit publication")
        field, quantum = "svc_observed_cycles", 1
    prior, published = a["window"][field], c["window"][field]
    require(b["window"][field] == prior and published == max(prior, (body+quantum-1)//quantum)
            and d["window"][field] == published, "published maximum does not match same-call native stamps")
    if publication:
        require(published*64 >= inner, "outer publication missed the inner maximum")
    if first_publication(plan):
        require(not any(snapshots[0]["svc"]) and prior == 0 and prior_inner == 0
                and published > 0, "first publication requires a cold bank and a real new maximum")
    require(a["registers"]["r4"] == c["registers"]["r4"] == d["registers"]["r4"], "wrapper did not restore Thread R4")
    return dict(protocol=plan["span_protocol"], operation=23, outcome=0,
        independent_start_cycles=start, independent_end_cycles=end,
        prefix_to_independent_Start_active_cycles=prefix, independent_span_active_cycles=body,
        independent_End_to_before_BX_active_cycles=postlude, before_BX_to_Thread_active_cycles=returned,
        before_SVC_to_Thread_active_cycles=total, outside_independent_span_active_cycles=prefix+postlude+returned,
        independent_maximum_before=prior*quantum, independent_maximum_after=published*quantum,
        publication_quantum_cycles=quantum,
        **(dict(publication_branch="new-maximum") if first_publication(plan) else {}),
        exact_original_End_sample_available=False, original_heartbeat_updates=1,
        frame=restored["frame"], preceding_bank_cold=not any(snapshots[0]["svc"]),
        includes_possible_IRQ_tailchain_and_debug_resume_cost=True,
        halted_wall_clock_metrics_tainted=True, debugger_transaction_complete=True,
        snapshots=snapshots, cycle_cost_observed=False, WCET_proved=False,
        physical_calibration_verified=False, timing_performance_accepted=False, complete_goal=False)


def validate(plan, snapshots):
    checked_plan(plan)
    require(type(snapshots) is list and len(snapshots) == 4, "four ordered native stops required")
    a, b, c, d = [snapshot(plan, value, site) for value, site in zip(snapshots, SITES)]
    before = {k: a["registers"][k] for k in frames.REGISTERS}
    contract = frame_contract(plan)
    contract.before_thread(before)
    after = {k: d["registers"][k] for k in frames.REGISTERS}
    end_frame, result_frame = snapshots[1]["frame"], snapshots[2]["frame"]
    psp = b["registers"]["psp"]
    restored = contract.returned(before, after, end_frame, result_frame, psp)
    require(end_frame[2:6] == [before[n] for n in ("r2", "r3", "r12", "lr")]
            and end_frame[7] & ~512 == before["xpsr"] & ~512
            and b["frame"]["pre_exception_psp"] == before["psp"]
            and b["frame"]["return_pc"] == plan["thread_sites"][1], "not the originating Thread frame")
    require(c["registers"]["psp"] == psp and end_frame == result_frame, "result frame changed before BX")
    for key in ("end_lo", "end_hi", "phase", "invalid"):
        require(len({s["window"][key] for s in (a,b,c,d)}) == 1, "capture epoch changed")
    if cost_mode(plan):
        return validate_cost(plan, snapshots, (a,b,c,d), restored)
    require(a["bank"] == b["bank"] and c["bank"] == d["bank"], "another SVC changed the bank")
    excluded = {"owners", "svc_observed_cycles"} if tail.has_observer(plan) else {"owners"}
    require({k:v for k,v in b["window"].items() if k not in excluded}
            == {k:v for k,v in c["window"].items() if k not in excluded}
            == {k:v for k,v in d["window"].items() if k not in excluded}, "same-call Start stamp changed")
    start_cycles = b["window"]["svc_cycles"]
    end_cycles = b["registers"]["r12"]
    wall = (b["registers"]["r6"]-b["window"]["svc_lo"]) & 0xFFFFFFFF
    sample = dict(wall_delta_us=wall, cycles=delta(end_cycles, start_cycles),
                  upper_us=max(wall+1, (delta(end_cycles, start_cycles)+83)//84))
    require(b["window"]["svc_hi"] == 0 and wall <= 1_000_000, "unexpected original wall span")
    expected = deepcopy(a["bank"])
    hist = expected["classes"][23]["histogram"]
    hist["bins"][min(15, max(1, sample["upper_us"]).bit_length()-1)] += 1
    hist["maximum"] = max(hist["maximum"], sample["upper_us"])
    hist["exceeded"] += int(sample["upper_us"] > 100)
    if sample["upper_us"] > expected["largest"]["sample"]["upper_us"]:
        expected["largest"] = dict(operation=23, sample=sample)
    if sample["upper_us"] > 100: expected["faults"]["flags"] |= metrics.BUDGET_FAULT
    require(expected == c["bank"], "not exactly one original HeartbeatOwn record")
    counts = [s["cycles"][0] for s in snapshots]
    prefix = delta(start_cycles, counts[0])
    end_tail = delta(counts[2], end_cycles)
    hardware_return = delta(counts[3], counts[2])
    total = delta(counts[3], counts[0])
    require(prefix+sample["cycles"]+end_tail+hardware_return == total,
            "cycle partitions do not conserve the before/after interval")
    if tail.has_observer(plan):
        prior, observed = a["window"]["svc_observed_cycles"], c["window"]["svc_observed_cycles"]
        require(b["window"]["svc_observed_cycles"] == prior
                and d["window"]["svc_observed_cycles"] == observed
                and observed >= max(prior, sample["cycles"]), "independent maximum not conserved")
        require(observed == prior or observed <= total, "new independent maximum exceeds same-call full span")
    return dict(protocol=PROTOCOL, operation=23, outcome=0, original_sample=sample,
                prefix_to_original_Start_active_cycles=prefix, original_End_to_before_BX_active_cycles=end_tail,
                before_BX_to_Thread_active_cycles=hardware_return, before_SVC_to_Thread_active_cycles=total,
                first_End_stop_to_before_BX_active_cycles=delta(counts[2], counts[1]),
                frame=restored["frame"], preceding_bank_cold=not any(snapshots[0]["svc"]),
                request_observed_in_Thread_registers=True, initial_hardware_stacked_request_captured=False,
                includes_possible_IRQ_tailchain_and_debug_resume_cost=True,
                halted_wall_clock_metrics_tainted=True, debugger_transaction_complete=True,
                snapshots=snapshots, cycle_cost_observed=False, WCET_proved=False,
                physical_calibration_verified=False, timing_performance_accepted=False, complete_goal=False)
