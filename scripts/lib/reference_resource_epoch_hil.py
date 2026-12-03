"""Build the existing Release v3 epoch, then run the unchanged resource observation."""
import argparse
from datetime import datetime,timezone
import json
from pathlib import Path
import re
from uuid import uuid4

import reference_resource_hil as parent
import reference_resources as resource

ROOT,common,require=parent.ROOT,parent.common,parent.require
PROTOCOL="release-resource-epoch-bootstrap-v1"
CURRENT="B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69"


class Backend(parent.Backend):
    def prepare_plan(self):
        evidence=json.loads(self.args.resource_evidence.read_text(encoding="utf-8-sig"))
        require(evidence.get("status")=="one-hour-normal-reference-observation-delivered",
                "bootstrap requires the original same-image hour, not a nested resource epoch")
        plan=super().prepare_plan()
        require(plan["profile"]=="release" and plan["firmware_sha256"]==CURRENT
                and plan["budget_kind"]=="ordinary-basic-context","bootstrap supports exact ordinary B8F Release only")
        plan["inputs"]["scripts/lib/reference_resource_epoch_hil.py"]=common.image.sha(Path(__file__).read_bytes())
        plan["epoch_bridge_protocol"]=PROTOCOL
        return plan

    def admit_baseline(self,folder):
        folder=Path(folder).resolve();folder.relative_to(ROOT / "runs/soak")
        summary=json.loads((folder / "summary.json").read_text(encoding="utf-8-sig"))
        health=json.loads((folder / "health_summary.json").read_text(encoding="utf-8-sig"))
        require(summary.get("serial_byte_diagnostic",False) is False,
                "a diagnostic byte capture cannot become an ordinary epoch baseline")
        paths=[folder / name for name in ("summary.json","health_summary.json","soak_meta.json","image_preflight.json",
            "serial.jsonl","session.log","stat_frames.jsonl","pressure_summary.json","pressure_bursts.jsonl")]
        paths.extend((self.args.resource_evidence,self.args.build_meta,self.args.build_meta.parent / "source_hashes.json",
                      self.args.build_meta.parent / "CortexOS.elf"))
        for path in paths: path.resolve().relative_to(ROOT)
        evidence=dict(status=resource.RELEASE_EPOCH_EVIDENCE,profile="release",elf_sha256=CURRENT,
            observed_ms=health["observed_ms"],endurance_evidence=self.args.resource_evidence.relative_to(ROOT).as_posix(),
            load_directory=folder.relative_to(ROOT).as_posix(),
            inputs={p.resolve().relative_to(ROOT).as_posix():common.image.sha(p.read_bytes()) for p in paths})
        path=self.run / "resource-epoch-evidence.json"
        common.write_json(path,evidence)
        admitted=resource.prepare(self.args.build_meta,self.args.resource_budget,path,ROOT)
        admitted["epoch_bridge_protocol"]=PROTOCOL
        admitted["timing_protocol"]=admitted["resource_protocol"]
        for name,digest in self.plan["inputs"].items():
            require(name not in admitted["inputs"] or admitted["inputs"][name]==digest,"bridge input conflict")
            admitted["inputs"][name]=digest
        ignored={"inputs","historical_inputs","evidence_protocol","resource_epoch","endurance_qualification"}
        require({k:v for k,v in self.plan.items() if k not in ignored}=={k:v for k,v in admitted.items() if k not in ignored},
                "baseline admission changed a resource bound, image or read contract")
        for manifest in (admitted["inputs"],admitted["historical_inputs"]):
            for name,digest in manifest.items():
                source=(ROOT / name).resolve();actual=common.image.sha(source.read_bytes())
                require(actual==digest and (str(source) not in self.pins or self.pins[str(source)]==digest),
                        "bridge consumed input changed")
                self.pins[str(source)]=digest
        self.plan=admitted
        common.write_json(self.run / "resource-epoch-plan.json",admitted)
        common.write_json(self.run / "resource-epoch-inputs.json",self.pins)
        return path

    def load(self):
        self.board_state="ordinary-release-epoch-baseline-started-debugger-closed"
        out,_=self.invoke("resource-epoch-baseline",[self.args.powershell,"-NoProfile","-ExecutionPolicy","Bypass","-File",
            ROOT / "scripts/test/soak_default_app.ps1","-Board","f411-nucleo","-Port",self.args.port,
            "-Probe",self.args.probe,"-Speed","1800","-Mode","protected-reference","-BuildMeta",self.args.build_meta,
            "-NoFlash","-NoReset","-FullHealth","-ReferencePressure","-DurationSec","60","-Baud","115200",
            "-PauseMs","100","-StatEvery","1","-ReadSliceMs","1800","-RetryLimit","0"],120)
        paths=re.findall(r"(?m)^summaryj:\s*(.+)$",out)
        require(len(paths)==1,"one completed ordinary baseline required")
        self.admit_baseline(Path(paths[0].strip()).resolve().parent)
        self.board_state="ordinary-release-v3-epoch-admitted-resource-load-pending"
        # The original second load, tick association and MSP reader are unchanged.
        super().load()


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ("build-meta","resource-budget","resource-evidence","openocd","openocd-scripts","probe-rs","powershell"):
        parser.add_argument("--"+name,type=Path,required=True)
    parser.add_argument("--probe",required=True);parser.add_argument("--port",required=True)
    parser.add_argument("--confirmed-f411",action="store_true");parser.add_argument("--motion-disconnected",action="store_true")
    args=parser.parse_args()
    for name in ("build_meta","resource_budget","resource_evidence"):
        setattr(args,name,getattr(args,name).resolve())
    run=ROOT / "runs/mpu-release-resource-epoch-hil" / (datetime.now().strftime("%Y%m%d-%H%M%S-")+uuid4().hex[:6])
    run.mkdir(parents=True);backend=Backend(args,run)
    result=dict(status="incomplete",started_utc=datetime.now(timezone.utc).isoformat(),protocol=PROTOCOL,
        full_resource_accepted=False,timing_performance_accepted=False,runtime_margin_accepted=False,complete_goal=False)
    code=1
    try:
        observation=parent.sequence(backend,args.confirmed_f411,args.motion_disconnected)
        common.write_json(run / "resource-observation.json",observation)
        result.update(status="normal-reference-release-epoch-and-MSP-observed",cached_used_bytes=observation["cached_used_bytes"],
            raw_used_bytes=observation["raw_used_bytes"],elf_sha256=observation["elf_sha256"],
            hour_qualification_reused=True,new_epoch_baseline_observed=True,resource_load_observed=True)
        code=0
    except Exception as error: result.update(status="failed",error=str(error))
    finally:
        result.update(finished_utc=datetime.now(timezone.utc).isoformat(),hardware_access=backend.hardware_access,
            board_state=backend.board_state,process_tree_unknown=backend.process_tree_unknown,
            flashed=False,reset=False,canary_repainted=False,measurement_retry_count=0)
        common.write_json(run / "result.json",result)
        print(json.dumps(result,indent=2));print("Artifacts:",run)
    return code


if __name__=="__main__":raise SystemExit(main())
