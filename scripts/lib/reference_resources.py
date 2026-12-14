"""Fixed normal-reference MSP geometry and after-load observation decoding."""
import io
import json
from pathlib import Path
import re
import struct

from elftools.elf.elffile import ELFFile
import app_isolation_image as typed
from hil_observation import require, uint
from hil_digest import sha

PROTOCOL="reference-resources-v1"
DEBUG_PROTOCOL="reference-resources-debug-v2"
DEBUG_EVIDENCE="normal-debug-resource-load-established-v2"
ORDINARY_BUDGET="ordinary-candidate-conditional-budgets-reviewed"
RELEASE_EPOCH_EVIDENCE="same-image-hour-with-independent-resource-epoch-v3"
SAMPLE=("total","free","cursor","passes","tick","valid","saturated")


def budget_profile(budget,profile,digest):
    """Keep ordinary resource evidence distinct from paired timing budgets."""
    if budget.get("status")==ORDINARY_BUDGET:
        require(budget.get("basic_psp_only") is True and budget.get("timer_source_unchanged_during_analysis") is True,
            "ordinary basic-context budget scope required")
        require(all(budget.get(k) is False for k in ("hardware_access","runtime_margin_accepted",
            "timing_instrumentation_budget_accepted","full_resource_accepted","complete_goal")),
            "ordinary budget cannot accept hardware, timing or resource margins")
        rows=budget.get("profiles")
        require(type(rows) is list and len(rows)==2 and {r["profile"] for r in rows}=={"debug","release"},
            "unique ordinary debug/release budgets required")
        capacities=dict(idle=512,command=4064,rx=2016,tx=2016,health=4064)
        for row in rows:
            psp=row["basic_psp"]
            require(type(psp) is dict and set(psp)==set(capacities),"all ordinary PSP roles required")
            require(all(type(psp[k]["bound_bytes"]) is int and psp[k]["bound_bytes"]%4==0
                and 0<psp[k]["bound_bytes"]<=capacity and type(psp[k]["usable_bytes"]) is int
                and psp[k]["usable_bytes"]==capacity for k,capacity in capacities.items()),"ordinary PSP budget/capacity invalid")
            require(type(row["msp_bytes"]) is int and row["msp_bytes"]%4==0
                and type(row["msp_capacity_bytes"]) is int and 0<row["msp_bytes"]<=row["msp_capacity_bytes"]==8192,
                "ordinary MSP budget/capacity invalid")
            require(type(row["kernel_static_bytes"]) is int and 0<row["kernel_static_bytes"]<=65536
                and type(row["assumptions"]) is str and bool(row["assumptions"].strip()),"ordinary storage/scope missing")
            require(type(row["elf_sha256"]) is str and re.fullmatch(r"[0-9a-fA-F]{64}",row["elf_sha256"])
                and type(row["build_meta"]) is str,"ordinary image binding missing")
        selected=[r for r in rows if r["profile"]==profile and r["elf_sha256"].upper()==digest.upper()]
        require(len(selected)==1,"matching ordinary image/profile budget required")
        row=selected[0]
        return dict(kind="ordinary-basic-context",msp_static_bound=row["msp_bytes"],
            basic_psp=row["basic_psp"],build_meta=row["build_meta"])
    require(budget.get("status")=="current-counter-supported-static-budget-prerequisite-delivered"
        and budget.get("firmware_changed") is False and budget.get("supported_bound_difference_gate_bytes")==64,
        "supported static budget required")
    rows=[r for r in budget["profiles"] if r["profile"]==profile and r["normal_elf_sha256"].upper()==digest.upper()]
    require(len(rows)==1 and type(rows[0]["normal_lifecycle_msp_bytes"]) is int
        and 0<rows[0]["normal_lifecycle_msp_bytes"]<=rows[0]["msp_capacity_bytes"]==8192,"matching normal MSP budget required")
    return dict(kind="paired-timing-prerequisite",msp_static_bound=rows[0]["normal_lifecycle_msp_bytes"])


def geometry(data):
    elf=ELFFile(io.BytesIO(data))
    require(elf.elfclass==32 and elf.little_endian and elf["e_machine"]=="EM_ARM" and elf["e_type"]=="ET_EXEC", "ARM ELF32 executable required")
    identities=[s for s in elf.iter_sections() if s.name==".cortexos.identity"]
    require(len(identities)==1,"unique identity required")
    identity=identities[0]
    require(identity["sh_size"]==32 and identity["sh_addralign"]==4
        and identity["sh_flags"] in (2,0x200002), "unique read-only identity required")
    require(typed.bytes_at(elf,identity["sh_addr"],32)==struct.pack("<8I",0x43584944,1,32,1,11,0,3,0), "normal F411 role11/variant0/flags3 required")
    table=elf.get_section_by_name(".symtab")
    require(table is not None and elf.has_dwarf_info(),"symbols and DWARF required")
    symbols=list(table.iter_symbols())
    def symbol(test,size):
        rows=[s for s in symbols if test(s.name)]
        require(len(rows)==1 and rows[0]["st_size"]==size,"ambiguous/wrong-size resource symbol")
        s=rows[0]
        require(isinstance(s["st_shndx"],int),"resource symbol section missing")
        section=elf.get_section(s["st_shndx"]);at=s["st_value"]
        require(s["st_info"]["type"] in ("STT_OBJECT","STT_NOTYPE") and section["sh_flags"]&7==3
            and at%4==0 and 0x20000000<=at<=0x20010000-max(size,4)
            and section["sh_addr"]<=at<=section["sh_addr"]+section["sh_size"]-max(size,4),"resource outside writable non-executable kernel RAM")
        return s,section
    # Archived reference images predate the Cortex-M crate extraction.
    state,_=symbol(lambda n:n.startswith(("_ZN16cortexos_arch_cm3msp5STATE",
                                         "_ZN8CortexOS4task7context3msp5STATE")),64)
    variables=[d for cu in elf.get_dwarf_info().iter_CUs() for d in cu.iter_DIEs()
        if d.tag=="DW_TAG_variable" and d.attributes.get("DW_AT_linkage_name")
        and d.attributes["DW_AT_linkage_name"].value.decode()==state.name]
    require(len(variables)==1,"ambiguous MSP state variable")
    variable=variables[0]
    require(bytes(variable.attributes["DW_AT_location"].value)==b"\x03"+struct.pack("<I",state["st_value"]),"MSP DWARF address mismatch")
    die=variable.get_DIE_from_attribute("DW_AT_type")
    require(typed.type_bytes(die)==64,"MSP wrapper type size")
    fields={name:typed.typed_field(die,("inner","value","value","value","sample",name)) for name in SAMPLE}
    fields["borrow"]=typed.typed_field(die,("inner","value","borrow","value","value"))
    fields["observer_boundary"]=typed.typed_field(die,("inner","value","value","value","observer_boundary"))
    ordered=sorted(fields.values())
    require(all(size==(1 if name in ("valid","saturated","observer_boundary") else 4) and 0<=offset<=64-size
        for name,(offset,size) in fields.items()),"MSP scalar width/range")
    require(all(a+n<=b for (a,n),(b,_) in zip(ordered,ordered[1:])),"overlapping MSP fields")
    cookie,section=symbol(lambda n:n=="__cortexos_msp_paint_cookie",0)
    require(section.name==".uninit" and section["sh_size"]==4 and section["sh_addr"]==cookie["st_value"],"cookie storage differs")
    # Match the module suffix across CortexOS and cortexos_core; symbol()
    # still requires exactly one live owner of each resource, including archives.
    ticks,_=symbol(lambda n:"7systick5TICKS" in n,4)
    idle,_=symbol(lambda n:"9scheduler10IDLE_STACK" in n,512)
    def address(name):
        rows=table.get_symbol_by_name(name)
        require(rows is not None and len(rows)==1,"stack linker symbol missing")
        return rows[0]["st_value"]
    require((address("_stack_end"),address("_stack_start"))==(0x2001e000,0x20020000),"MSP layout changed")
    return dict(state=state["st_value"],cookie=cookie["st_value"],ticks=ticks["st_value"],fields=fields,
        variable_die=variable.offset,msp=0x2001e000,msp_bytes=8192,
        psp_ranges=[[idle["st_value"],512],[0x20019020,4064],[0x2001c820,2016],[0x2001d820,2016],[0x2001b020,4064]])


def prepare(meta_path,budget_path,evidence_path,root):
    root=Path(root).resolve();inputs={};history={}
    def bind(path,expected=None):
        path=Path(path).resolve();name=path.relative_to(root).as_posix();raw=path.read_bytes();digest=sha(raw)
        require(expected is None or digest==expected.upper(),"input changed: "+name)
        inputs[name]=digest
        return raw
    budget=json.loads(bind(budget_path).decode("utf-8-sig"))
    evidence=json.loads(bind(evidence_path).decode("utf-8-sig"))
    meta_path=Path(meta_path).resolve();meta=json.loads(bind(meta_path).decode("utf-8-sig"));folder=meta_path.parent
    require(meta["status"]=="passed" and type(meta["exit_code"]) is int and meta["exit_code"]==0
        and meta["runnable"] is True and meta["flash_allowed"] is True,"passed runnable receipt required")
    profile=meta["profile"]
    require((meta["board"],meta["feature"],meta["chip"],meta["target"],meta["mode"])
        ==("f411-nucleo","board-f411-nucleo","STM32F411RETx","thumbv7em-none-eabihf","protected-reference")
        and meta["mpu_case"] is None,"normal reference receipt required")
    if evidence.get("status")==RELEASE_EPOCH_EVIDENCE:
        return prepare_release_epoch(meta_path,budget_path,evidence_path,root,evidence)
    if profile=="debug":
        require(evidence["status"]==DEBUG_EVIDENCE and evidence.get("profile")=="debug",
            "normal reference release receipt required unless distinct debug load evidence is supplied")
        require(type(evidence["observed_ms"]) is int and evidence["observed_ms"]>=60000,"completed 60s debug load required")
        health_folder=(root/evidence["load_directory"]).resolve();health_folder.relative_to(root/"runs/soak")
        health_path=health_folder/"health_summary.json"
    else:
        require(profile=="release","normal reference release receipt required")
        require(evidence["status"]=="one-hour-normal-reference-observation-delivered"
            and type(evidence["observed_ms"]) is int and evidence["observed_ms"]>=3600000,"sealed same-image endurance evidence required")
        health_path=Path(evidence_path).resolve().parent/"soak/session/health_summary.json"
    bound=budget_profile(budget,profile,meta["firmware_sha256"])
    for manifest in (budget["inputs"],evidence["inputs"]):
        require(bool(manifest),"empty evidence inputs")
        for name,digest in manifest.items():
            path=(root/name).resolve();path.relative_to(root)
            require(sha(path.read_bytes())==digest.upper(),"historical input changed: "+name)
            history[name]=digest.upper()
    health_name=health_path.relative_to(root).as_posix()
    require(health_name in evidence["inputs"],"endurance health association missing")
    health=json.loads(bind(health_path,evidence["inputs"][health_name]).decode("utf-8-sig"))
    require(health["full_stat_observation_passed"] is True,"completed endurance health required")
    if profile=="debug" or bound["kind"]=="ordinary-basic-context":
        summary_path=health_path.parent/"summary.json";summary_name=summary_path.relative_to(root).as_posix()
        require(summary_name in evidence["inputs"],"load summary association missing")
        summary=json.loads(bind(summary_path,evidence["inputs"][summary_name]).decode("utf-8-sig"))
        require(health["completed"] is True and health["failure"] is None and health["observed_ms"]==evidence["observed_ms"]
            and health["periodic_records"]>0 and health["sample_records"]>0
            and health["roles"]==dict(idle=0,command=1,rx=2,tx=3,health=4),"load incomplete")
        require(all(health["last_stat"][k]==0 for k in ("stale","stack_warn","rxov","txov","rxerr","txerr","txrec","line_drop","cmd_drop"))
            and health["last_stat"]["wd"] is True and health["last_stat"]["live"]==5 and health["last_stat"]["hb"]==4,
            "load health error state")
        require(summary["mode"]=="protected-reference" and summary["firmware_sha256"]==evidence["elf_sha256"]
            and summary["protocol_passed"] is True and summary["full_stat_observation_passed"] is True
            and summary["full_health_requested"] is True and summary["reference_pressure_requested"] is True
            and summary["flashed"] is False and summary["reset"] is False
            and type(summary["duration_sec"]) is int and summary["duration_sec"]==(60 if profile=="debug" else 3600)
            and summary["commands_sent"]==summary["commands_passed"]>0
            and all(type(summary[k]) is int and summary[k]==0 for k in ("command_retries","commands_failed","fault_lines","error_lines")),
            "load identity/configuration mismatch")
    require(Path(meta["output_dir"]).resolve()==folder and Path(meta["snapshot"]).resolve()==folder/"CortexOS.elf","receipt must own archived image")
    require(evidence["inputs"].get(meta_path.relative_to(root).as_posix())==sha(meta_path.read_bytes()),"receipt not bound by endurance evidence")
    sources=json.loads(bind(folder/"source_hashes.json").decode("utf-8-sig"));seen=set()
    require(isinstance(sources,list) and sources,"nonempty source inventory required")
    for row in sources:
        name=row["path"];relative=Path(name)
        require(not relative.is_absolute() and ".." not in relative.parts and relative.as_posix() not in seen,"invalid/duplicate source")
        seen.add(relative.as_posix());bind(root/relative,row["sha256"])
    data=bind(folder/"CortexOS.elf",meta["firmware_sha256"]);digest=sha(data)
    require(digest==evidence["elf_sha256"],"endurance image mismatch")
    if bound["kind"]=="ordinary-basic-context":
        require(bound["build_meta"]==meta_path.relative_to(root).as_posix(),"ordinary budget receipt path mismatch")
        for path in (meta_path,folder/"source_hashes.json",folder/"CortexOS.elf"):
            require(budget["inputs"].get(path.relative_to(root).as_posix())==sha(path.read_bytes()),
                "ordinary budget must bind receipt, source inventory and image")
    layout=geometry(data)
    protocol=DEBUG_PROTOCOL if profile=="debug" else PROTOCOL
    return dict(schema=1,mode="protected-reference",profile=profile,firmware_sha256=digest,inputs=inputs,historical_inputs=history,
        resource_protocol=protocol,fixture_protocol=protocol,layout=layout,
        endurance_tick=health["last_stat"]["uptime"],endurance_reset=health["last_stat"]["reset"],
        budget_kind=bound["kind"],msp_static_bound=bound["msp_static_bound"],hardware_access=False,
        hardware_authorized=False,runtime_margin_accepted=False,full_resource_accepted=False,timing_performance_accepted=False)


def prepare_release_epoch(meta_path,budget_path,evidence_path,root,evidence):
    """Keep the original hour qualification and a separately observed sample epoch."""
    import reference_load_pressure as pressure
    require(evidence.get("profile")=="release","independent resource epoch requires Release evidence")
    manifest=evidence.get("inputs")
    require(type(manifest) is dict and bool(manifest),"resource epoch inputs required")
    def relative(name):
        require(type(name) is str and bool(name),"resource epoch path required")
        value=Path(name)
        require(not value.is_absolute() and ".." not in value.parts and value.as_posix()==name,
                "invalid resource epoch relative path")
        path=(root/value).resolve();path.relative_to(root/"runs")
        return path
    parent_path=relative(evidence.get("endurance_evidence"))
    require(parent_path!=Path(evidence_path).resolve(),"resource epoch cannot qualify itself")
    parent_name=parent_path.relative_to(root).as_posix()
    require(parent_name in manifest and sha(parent_path.read_bytes())==manifest[parent_name],
            "resource epoch endurance parent unbound or changed")
    parent=json.loads(parent_path.read_text(encoding="utf-8-sig"))
    require(parent.get("status")=="one-hour-normal-reference-observation-delivered",
            "resource epoch requires original one-hour qualification")
    plan=prepare(meta_path,budget_path,parent_path,root)
    require(plan["profile"]=="release" and plan["budget_kind"]=="ordinary-basic-context"
            and evidence.get("elf_sha256")==plan["firmware_sha256"],"resource epoch image/profile mismatch")
    require(type(evidence.get("observed_ms")) is int and evidence["observed_ms"]>=60000,
            "resource epoch requires a completed 60s load")
    for name,digest in manifest.items():
        require(type(name) is str and type(digest) is str and re.fullmatch("[0-9A-F]{64}",digest),
                "resource epoch input identity invalid")
        path=(root/name).resolve();path.relative_to(root)
        require(sha(path.read_bytes())==digest,"resource epoch input changed: "+name)
        require(name not in plan["historical_inputs"] or plan["historical_inputs"][name]==digest,
                "resource epoch input conflicts with qualification")
        plan["historical_inputs"][name]=digest
    folder=Path(meta_path).resolve().parent
    for path in (Path(meta_path).resolve(),folder/"source_hashes.json",folder/"CortexOS.elf"):
        require(manifest.get(path.relative_to(root).as_posix())==sha(path.read_bytes()),
                "resource epoch must bind current receipt, sources and image")
    load=relative(evidence.get("load_directory"));load.relative_to(root/"runs/soak")
    names=("summary.json","health_summary.json","soak_meta.json","image_preflight.json",
           "serial.jsonl","session.log","stat_frames.jsonl","pressure_summary.json","pressure_bursts.jsonl")
    require(all((load/name).relative_to(root).as_posix() in manifest for name in names),
            "resource epoch raw load association missing")
    summary=json.loads((load/"summary.json").read_text(encoding="utf-8-sig"))
    health=json.loads((load/"health_summary.json").read_text(encoding="utf-8-sig"))
    meta=json.loads((load/"soak_meta.json").read_text(encoding="utf-8-sig"))
    require(summary["firmware_sha256"]==plan["firmware_sha256"] and summary["mode"]=="protected-reference"
            and summary["protocol_passed"] is True and summary["full_stat_observation_passed"] is True
            and summary["full_health_requested"] is True and summary["reference_pressure_requested"] is True
            and type(summary["duration_sec"]) is int and summary["duration_sec"]==60
            and summary["flashed"] is summary["reset"] is False
            and summary["commands_sent"]==summary["commands_passed"]>0
            and all(type(summary[k]) is int and summary[k]==0 for k in
                    ("commands_failed","command_retries","fault_lines","error_lines")),"resource epoch load identity/configuration mismatch")
    require(meta["status"]=="protocol-completed" and meta["flash_requested"] is meta["reset_requested"] is False,
            "resource epoch load changed or reset")
    require(health["completed"] is True and health["full_stat_observation_passed"] is True
            and health["failure"] is None and health["observed_ms"]==evidence["observed_ms"]
            and health["roles"]==dict(idle=0,command=1,rx=2,tx=3,health=4)
            and health["periodic_records"]>=2 and health["sample_records"]>=2,"resource epoch health incomplete")
    frames=[json.loads(line) for line in (load/"stat_frames.jsonl").read_text(encoding="utf-8-sig").splitlines()]
    require(bool(frames) and frames[0]["Header"]==health["first_stat"] and frames[-1]["Header"]==health["last_stat"],
            "resource epoch endpoints differ from raw frames")
    previous=health["first_stat"]
    for frame in frames:
        header=frame["Header"]
        tick=uint(header["uptime"]);uint(header["feeds"])
        require(header["reset"]==health["first_stat"]["reset"]
                and (tick-previous["uptime"])&0xffffffff<0x80000000
                and header["feeds"]>=previous["feeds"]
                and header["wd"] is True and header["live"]==5 and header["hb"]==4
                and all(header[k]==0 for k in ("stale","stack_warn","rxov","txov","rxerr","txerr","txrec","line_drop","cmd_drop")),
                "resource epoch reset/tick/health discontinuity")
        previous=header
    require(health["last_stat"]["feeds"]>health["first_stat"]["feeds"],"resource epoch watchdog progress missing")
    fields=("uptime","reset","wd","feeds","live","hb","stale","stack_warn","rx","tx",
            "rxov","txov","rxerr","txerr","txrec","rx_pending","tx_pending","line_drop","cmd_drop","queue")
    expected=[]
    for frame in frames:
        header=frame["Header"]
        expected.append("STAT "+" ".join(name+"="+(str(header[name])+"ms" if name=="uptime" else
                         str(header[name]).lower() if name=="wd" else str(header[name])) for name in fields))
    journal=[json.loads(line) for line in (load/"serial.jsonl").read_text(encoding="utf-8-sig").splitlines()]
    actual=[r["text"].removesuffix("\r") for r in journal
            if r.get("phase")=="rx-line" and r.get("text","").startswith("STAT ")]
    require(actual==expected,"resource epoch raw STAT headers differ from decoded frames")
    base={"class":"pressure","observed":True,"commands":summary["commands_sent"],
          "stat_frames":health["stat_frames"],"periodic_records":health["periodic_records"],
          "sample_records":health["sample_records"],"artifacts":{name:manifest[(load/name).relative_to(root).as_posix()] for name in names}}
    pressure.validate_result(load,{"load":pressure.specification()},base)
    own=Path(evidence_path).resolve()
    plan["inputs"][own.relative_to(root).as_posix()]=sha(own.read_bytes())
    for name in ("scripts/lib/reference_resources.py",*pressure.SOURCES):
        plan["inputs"][name]=sha((root/name).read_bytes())
    plan.update(evidence_protocol=RELEASE_EPOCH_EVIDENCE,
        resource_epoch=dict(tick=health["last_stat"]["uptime"],reset=health["last_stat"]["reset"],
                            load_directory=load.relative_to(root).as_posix()),
        endurance_qualification=dict(evidence=parent_name,observed_ms=parent["observed_ms"],
                                    tick=plan["endurance_tick"],reset=plan["endurance_reset"],same_epoch_claimed=False))
    return plan


def epoch_reference(plan):
    if plan.get("evidence_protocol")==RELEASE_EPOCH_EVIDENCE:
        require(plan["profile"]=="release" and plan["endurance_qualification"]["same_epoch_claimed"] is False,
                "explicit independent Release resource epoch required")
        return uint(plan["resource_epoch"]["tick"]),plan["resource_epoch"]["reset"]
    require("resource_epoch" not in plan,"resource epoch requires explicit evidence protocol")
    return plan["endurance_tick"],plan["endurance_reset"]


def ranges(layout):
    return [("STATE",layout["state"],64),("COOKIE",layout["cookie"],4),("TICKS",layout["ticks"],4),("MSP",layout["msp"],8192)]


def script(layout,base):
    require(layout["msp"]==0x2001e000 and layout["msp_bytes"]==8192,"fixed MSP required")
    spans=" ".join("{%s 0x%08X %d}"%row for row in ranges(layout))
    return base+"\nset resource_ranges {"+spans+"}\n"+'''
set prior [lindex [read_memory 0xE0042008 32 1] 0]
echo [format "RESOURCE_FREEZE_ORIGINAL=%08X" $prior]
if {$prior != 0} { error "Unexpected preexisting debug freeze" }
set result [catch {
    mww 0xE0042008 0x1800
    halt
    wait_halt 1000
    echo "RESOURCE_REGISTERS=[get_reg -force {pc msp psp control xPSR}]"
    for {set pass 1} {$pass <= 2} {incr pass} {
        foreach span $resource_ranges {
            set label [lindex $span 0]
            set start [lindex $span 1]
            set end [expr {$start + [lindex $span 2]}]
            for {set address $start} {$address < $end} {incr address 256} {
                set count [expr {($end - $address) / 4}]
                if {$count > 64} { set count 64 }
                set words [read_memory $address 32 $count]
                if {[llength $words] != $count} { error "Incomplete resource read" }
                echo [format "RESOURCE_%s_%d_%08X=%s" $label $pass $address $words]
            }
        }
    }
    echo "RESOURCE_WORD_READ_COMPLETE"
} failure]
mww 0xE0042008 $prior
set restored [lindex [read_memory 0xE0042008 32 1] 0]
echo [format "RESOURCE_FREEZE_RESTORED=%08X" $restored]
resume
if {$restored != $prior} { error "Debug freeze restore mismatch" }
echo "RESOURCE_RESTORED_AND_RESUMED"
if {$result} { error $failure }
shutdown
'''


def number(token):
    require(re.fullmatch(r"0x[0-9a-fA-F]{1,8}|0|[1-9][0-9]*",token) is not None,"invalid resource word")
    return uint(int(token,16 if token.startswith("0x") else 10))


def decode(text,plan):
    require(not re.search(r"(?im)^Error:",text),"OpenOCD reported error")
    for marker in ("RESOURCE_FREEZE_ORIGINAL=00000000","RESOURCE_FREEZE_RESTORED=00000000","RESOURCE_RESTORED_AND_RESUMED","RESOURCE_WORD_READ_COMPLETE"):
        require(text.count(marker)==1,"missing/duplicate resource completion/restore")
    rows=re.findall(r"(?m)^RESOURCE_REGISTERS=([^\r\n]+)",text)
    require(len(rows)==1,"one register snapshot required")
    tokens=rows[0].split();require(len(tokens)==10 and set(tokens[::2])=={"pc","msp","psp","control","xPSR"},"register keys differ")
    registers={k:number(v) for k,v in zip(tokens[::2],tokens[1::2])}
    layout=plan["layout"];exception=registers["xPSR"]&511
    require(0x08000000<=registers["pc"]<0x08080000 and registers["xPSR"]&0x1000000 and exception in (0,11,14,15,22,54),"unexpected halted PC/exception")
    require(registers["control"] in ((2,3) if exception==0 else (0,1)),"normal basic-context premise missing")
    require(0x2001e000<=registers["msp"]<=0x20020000 and registers["msp"]%4==0,"MSP outside fixed stack")
    require(registers["psp"]%4==0 and any(at<=registers["psp"]<=at+size for at,size in layout["psp_ranges"]),"PSP outside reference stacks")
    chunks=re.findall(r"(?m)^RESOURCE_([A-Z]+)_([12])_([0-9A-F]{8})=([^\r\n]+)",text)
    expected=[(label,str(p),at+off,min(256,size-off)//4) for p in (1,2) for label,at,size in ranges(layout) for off in range(0,size,256)]
    require(len(chunks)==len(expected),"missing/extra resource chunks")
    blobs={}
    for (label,p,at,payload),(want,pass_id,address,count) in zip(chunks,expected):
        require((label,p,int(at,16))==(want,pass_id,address),"reordered/duplicate/out-of-range chunk")
        words=payload.split();require(len(words)==count,"resource word count differs")
        blobs.setdefault((label,p),bytearray()).extend(b"".join(struct.pack("<I",number(w)) for w in words))
    memory={}
    for label,_,size in ranges(layout):
        a,b=bytes(blobs[(label,"1")]),bytes(blobs[(label,"2")])
        require(len(a)==size and a==b,"halted repeat differs")
        memory[label]=a
    require(struct.unpack("<I",memory["COOKIE"])[0]==0x4d535031,"paint cookie invalid")
    fields={name:int.from_bytes(memory["STATE"][off:off+size],"little") for name,(off,size) in layout["fields"].items()}
    require(fields["borrow"]==0,"MSP cache busy; no retry")
    require(fields["valid"]==1 and fields["saturated"]==0 and fields["observer_boundary"] in (0,1),"invalid/unknown/saturated cache")
    require(fields["total"]==2048 and 64<fields["free"]<=2048 and fields["cursor"]<=fields["free"] and fields["passes"]>0,"cache geometry/progress/reserve invalid")
    tick=struct.unpack("<I",memory["TICKS"])[0];age=(tick-fields["tick"])&0xffffffff
    require(age<=10000,"stale MSP cache")
    words=struct.unpack("<2048I",memory["MSP"])
    free=next((i for i,w in enumerate(words) if w!=0xa55ab007),2048)
    raw_used=8192-4*free;cached_used=8192-4*fields["free"]
    require(free>64 and 0<raw_used<=plan["msp_static_bound"] and cached_used<=plan["msp_static_bound"],"observed MSP exceeds static bound/reserve")
    return dict(protocol=plan["resource_protocol"],registers=registers,current_tick=tick,cached=fields,cached_age_ticks=age,
        cached_used_bytes=cached_used,raw_prefix_free_words=free,raw_used_bytes=raw_used,
        static_bound_bytes=plan["msp_static_bound"],read_copies=2,debug_freeze_restored=True,
        worst_case_proven=False,runtime_margin_accepted=False,full_resource_accepted=False,timing_performance_accepted=False)
