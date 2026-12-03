"""Owned after-load MSP observation through the existing formal F411 entry."""
import argparse
from datetime import datetime,timezone
import json
from pathlib import Path
import re
from uuid import uuid4

import timing_hil as common
import reference_resources as resource
import reference_resource_idle as idle_boundary

ROOT=common.ROOT
require=common.clock.require


def sequence(backend,confirmed,motion_disconnected):
    require(confirmed is True and motion_disconnected is True,"explicit board/safety selection required")
    backend.preflight()
    backend.identify()
    backend.readback()
    backend.load()
    return backend.read_resources()


class Backend(common.Backend):
    SERIAL_BYTE_DIAGNOSTIC=False
    def prepare_plan(self):
        plan=resource.prepare(self.args.build_meta,self.args.resource_budget,self.args.resource_evidence,ROOT)
        for name in ("scripts/lib/reference_resources.py","scripts/lib/reference_resource_hil.py","scripts/lib/reference_resource_idle.py",
            "scripts/lib/app_isolation_image.py","scripts/test/soak_default_app.ps1","scripts/lib/app_test_image.ps1",
            "scripts/lib/app_serial.ps1","scripts/lib/app_health.ps1","scripts/lib/app_pressure.ps1"):
            plan["inputs"][name]=common.image.sha((ROOT/name).read_bytes())
        if plan["profile"]=="debug" and plan["firmware_sha256"]==idle_boundary.IMAGE:
            plan["resource_idle_boundary"]=idle_boundary.geometry(self.args.build_meta.parent.joinpath("CortexOS.elf").read_bytes())
        return plan

    def preflight(self):
        super().preflight()
        require(self.board["supports"]["protected_reference"] is True and self.board["baud"]==115200,"reference board capability/baud missing")
        for name,digest in self.plan["historical_inputs"].items():
            self.pins[str((ROOT/name).resolve())]=digest
        # Historical raw journals/models stay in their sealed packets; pin them
        # without copying the entire evidence archive into every observation.
        common.write_json(self.run/"historical-inputs.json",self.plan["historical_inputs"])

    def flash(self):
        raise ValueError("Resource mode must preserve the running image and watermark")

    def reset(self):
        raise ValueError("Resource mode does not reset or repaint the stack")

    def load(self):
        self.board_state="normal-reference-load-started-debugger-closed"
        out,_=self.invoke("reference-load",[self.args.powershell,"-NoProfile","-ExecutionPolicy","Bypass","-File",
            ROOT/"scripts/test/soak_default_app.ps1","-Board","f411-nucleo","-Port",self.args.port,
            "-Probe",self.args.probe,"-Speed","1800","-Mode","protected-reference","-BuildMeta",self.args.build_meta,
            "-NoFlash","-NoReset","-FullHealth","-ReferencePressure","-DurationSec","60","-Baud","115200",
            "-PauseMs","100","-StatEvery","1","-ReadSliceMs","1800","-RetryLimit","0"]+self.load_arguments(),120)
        paths=re.findall(r"(?m)^summaryj:\s*(.+)$",out)
        require(len(paths)==1,"one completed reference load required")
        folder=Path(paths[0].strip()).resolve().parent
        folder.relative_to(ROOT/"runs/soak")
        summary=json.loads((folder/"summary.json").read_text(encoding="utf-8-sig"))
        health=json.loads((folder/"health_summary.json").read_text(encoding="utf-8-sig"))
        require(summary.get("serial_byte_diagnostic",False) is self.SERIAL_BYTE_DIAGNOSTIC,
            "resource/byte-diagnostic load classes differ")
        require(summary["firmware_sha256"]==self.plan["firmware_sha256"]
            and summary["protocol_passed"] is (not self.SERIAL_BYTE_DIAGNOSTIC)
            and (not self.SERIAL_BYTE_DIAGNOSTIC or summary.get("diagnostic_protocol_observed") is True)
            and summary["full_stat_observation_passed"] and health["observed_ms"]>=60000
            and summary["reference_pressure_requested"] is True and summary["full_health_requested"] is True
            and summary["command_retries"]==0 and not summary["flashed"] and not summary["reset"],"reference load identity/coverage mismatch")
        epoch_tick,epoch_reset=resource.epoch_reference(self.plan)
        require(health["first_stat"]["reset"]==epoch_reset
            and (health["first_stat"]["uptime"]-epoch_tick)&0xffffffff<0x80000000,
            "uptime/reset association with preceding endurance missing")
        self.last_tick=health["last_stat"]["uptime"]
        self.load_directory=folder
        self.board_state="normal-reference-load-finished-resource-read-pending"
        common.write_json(self.run/"load-association.json",dict(directory=folder.relative_to(ROOT).as_posix(),last_stat_tick=self.last_tick,
            health_sha256=common.image.sha((folder/"health_summary.json").read_bytes()),
            summary_sha256=common.image.sha((folder/"summary.json").read_bytes()),debugger_during_load=False))

    def load_arguments(self):
        return []

    def read_resources(self):
        script=self.run/"read-resources.tcl"
        boundary=self.plan.get("resource_idle_boundary")
        if boundary is not None:
            token=uuid4().hex
            owner=self.run/"resource-idle.owned"
            text=idle_boundary.script(boundary,self.plan["layout"],common.observer_config(self.args.probe),token,owner)
            metadata=self.run/"resource-idle-ownership.json"
            common.write_json(metadata,dict(token=token,owner=str(owner),boundary=boundary))
            self.pins[str(metadata.resolve())]=common.image.sha(metadata.read_bytes())
        else:
            text=resource.script(self.plan["layout"],common.observer_config(self.args.probe))
        script.write_text(text,encoding="ascii")
        self.pins[str(script.resolve())]=common.image.sha(script.read_bytes())
        self.board_state="resource-read-started-restore-not-yet-confirmed"
        try:
            out,err=self.invoke("resource-read",[self.args.openocd,"-s",self.args.openocd_scripts,"-f",script],30)
            text=out+"\n"+err
            require(text.count("RESOURCE_RESTORED_AND_RESUMED")==1,"resource debug restore not established")
            self.board_state="resource-read-restored-resumed-data-unverified"
            result=resource.decode(text,self.plan)
            if boundary is not None:
                result["capture_boundary"]=idle_boundary.validate_text(text,boundary,result)
            gap=(result["current_tick"]-self.last_tick)&0xffffffff
            require(gap<=10000,"load-to-observation tick association exceeded")
            result.update(load_to_halt_ticks=gap,elf_sha256=self.plan["firmware_sha256"],load_directory=self.load_directory.relative_to(ROOT).as_posix())
            self.board_state="normal-reference-resources-observed-running"
            return result
        except Exception:
            text="\n".join(p.read_text(encoding="utf-8",errors="replace") for p in
                (self.run/"resource-read.stdout.log",self.run/"resource-read.stderr.log") if p.exists())
            if text.count("RESOURCE_RESTORED_AND_RESUMED")==1:
                self.board_state="resource-read-failed-restore-reported-no-acceptance"
            elif boundary is not None:
                self.board_state="resource-idle-failed-owner-or-cleanup-unverified"
                if not self.process_tree_unknown and owner.exists():
                    cleanup=self.run/"resource-idle-cleanup.tcl"
                    cleanup.write_text(idle_boundary.cleanup(boundary,common.observer_config(self.args.probe),token,owner),encoding="ascii")
                    self.pins[str(cleanup.resolve())]=common.image.sha(cleanup.read_bytes())
                    try:
                        a,b=self.invoke("resource-idle-cleanup",[self.args.openocd,"-s",self.args.openocd_scripts,"-f",cleanup],15)
                        if (a+"\n"+b).splitlines().count("RESOURCE_IDLE_FAILURE_CLEANED")==1:
                            self.board_state="resource-idle-failed-cleaned-resumed-no-acceptance"
                    except Exception as error:
                        common.write_json(self.run/"cleanup-error.json",dict(error=str(error),board_state=self.board_state))
            elif text.count("RESOURCE_FREEZE_ORIGINAL=00000000")==1 and not self.process_tree_unknown:
                cleanup=self.run/"resource-cleanup.tcl"
                cleanup.write_text(common.observer_config(self.args.probe)+
                    "mww 0xE0042008 0\nset restored [lindex [read_memory 0xE0042008 32 1] 0]\nresume\n"
                    "if {$restored != 0} { error {Freeze cleanup failed} }\necho RESOURCE_FAILURE_CLEANED_AND_RESUMED\nshutdown\n",encoding="ascii")
                self.pins[str(cleanup.resolve())]=common.image.sha(cleanup.read_bytes())
                try:
                    a,b=self.invoke("resource-cleanup",[self.args.openocd,"-s",self.args.openocd_scripts,"-f",cleanup],15)
                    if "RESOURCE_FAILURE_CLEANED_AND_RESUMED" in a+b:self.board_state="resource-read-failed-cleaned-resumed-no-acceptance"
                except Exception as error:
                    common.write_json(self.run/"cleanup-error.json",dict(error=str(error),board_state=self.board_state))
            raise


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ("build-meta","resource-budget","resource-evidence","openocd","openocd-scripts","probe-rs","powershell"):
        parser.add_argument("--"+name,type=Path,required=True)
    parser.add_argument("--probe",required=True);parser.add_argument("--port",required=True)
    parser.add_argument("--confirmed-f411",action="store_true");parser.add_argument("--motion-disconnected",action="store_true")
    args=parser.parse_args()
    run=ROOT/"runs/mpu-reference-resource-hil"/(datetime.now().strftime("%Y%m%d-%H%M%S-")+uuid4().hex[:6]);run.mkdir(parents=True)
    backend=Backend(args,run)
    result=dict(status="incomplete",started_utc=datetime.now(timezone.utc).isoformat(),protocol=resource.PROTOCOL,
        full_resource_accepted=False,timing_performance_accepted=False,runtime_margin_accepted=False,goal_complete=False)
    code=1
    try:
        observation=sequence(backend,args.confirmed_f411,args.motion_disconnected)
        common.write_json(run/"resource-observation.json",observation)
        result.update(status="normal-reference-msp-observed",cached_used_bytes=observation["cached_used_bytes"],
            raw_used_bytes=observation["raw_used_bytes"],elf_sha256=observation["elf_sha256"])
        code=0
    except Exception as error:result.update(status="failed",error=str(error))
    finally:
        result.update(finished_utc=datetime.now(timezone.utc).isoformat(),hardware_access=backend.hardware_access,
            protocol=(getattr(backend,"plan",None) or {}).get("resource_protocol",resource.PROTOCOL),
            board_state=backend.board_state,process_tree_unknown=backend.process_tree_unknown,
            flashed=False,reset=False,canary_repainted=False)
        common.write_json(run/"result.json",result)
        print(json.dumps(result,indent=2));print("Artifacts:",run)
    return code


if __name__=="__main__":raise SystemExit(main())
