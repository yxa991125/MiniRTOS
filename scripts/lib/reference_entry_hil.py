"""Explicit ordinary first-entry mode of run_mpu_hil.ps1, not a timing sample."""
import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
from uuid import uuid4

import reference_entry as entry
import timing_hil as common
from timing_calibration import require


class Backend(common.Backend):
    def prepare_plan(self):
        return entry.prepare(self.args.build_meta, common.ROOT)

    def reset(self):
        # Reset and the four first-entry observations must be one transaction.
        self.board_state = 'flash-matched-awaiting-owned-reset-and-first-entries'

    def observe(self, diagnostic=False):
        require(not diagnostic, 'first-entry mode is not a read-only diagnostic')
        path = self.run/'first-entry.tcl'
        path.write_text(common.observer_config(self.args.probe)+entry.command(self.plan), encoding='ascii')
        self.pins[str(path.resolve())] = common.image.sha(path.read_bytes())
        self.board_state = 'first-entry-transaction-started-cleanup-unverified'
        try:
            out, err = self.invoke('first-entry', [self.args.openocd, '-s', self.args.openocd_scripts, '-f', path], 60)
            observation = entry.parse(out+'\n'+err, self.plan)
            common.write_json(self.run/'first-entry-observation.json', observation)
            self.board_state = 'four-ordinary-first-entries-observed-debug-restored-running'
            return observation
        finally:
            if self.board_state != 'four-ordinary-first-entries-observed-debug-restored-running':
                text = '\n'.join(p.read_text(encoding='utf-8', errors='replace') for p in
                    (self.run/'first-entry.stdout.log', self.run/'first-entry.stderr.log') if p.exists())
                if text.splitlines().count('N02_CLEANUP=restored-resumed') == 1:
                    self.board_state = 'first-entry-failed-debug-restored-resumed-no-acceptance'
                elif text.splitlines().count('N02_OWNED=1') == 1 and not self.process_tree_unknown:
                    self.cleanup(text)

    def cleanup(self, text):
        # A killed transport never authorizes another observation. Only release
        # our exact comparators after the original process has been reaped.
        originals = [s.split('=', 1)[1] for s in text.splitlines() if s.startswith('N02_FPB_ORIGINAL=')]
        require(len(originals) == 1, 'cleanup requires original FPB receipt')
        original = int(originals[0], 16)
        comparators = [(r['breakpoint_pc'] & 0x1ffffffc) | 1 |
                       (0x80000000 if r['breakpoint_pc'] & 2 else 0x40000000) for r in self.plan['entries']]
        script = common.observer_config(self.args.probe)+'set owned_comparators {%s}\n' % ' '.join(map(str, comparators))
        script += '''
set freeze [lindex [read_memory 0xE0042008 32 1] 0]
set debug [lindex [read_memory 0xE0042004 32 1] 0]
if {($freeze != 0 && $freeze != 0x1800) || ($debug & 0xfffffff8) != 0} {error {Unowned debug state}}
set comps [read_memory 0xE0002008 32 6]
if {[llength $comps] != 6} {error {Incomplete comparator read}}
foreach value $comps {if {$value != 0 && [lsearch -exact $owned_comparators [expr {$value+0}]] < 0} {error {Unowned comparator}}}
for {set address 0xE0002008} {$address < 0xE0002020} {incr address 4} {mww $address 0}
foreach value [read_memory 0xE0002008 32 6] {if {$value != 0} {error {Comparator cleanup failed}}}
'''
        script += 'mww 0xE0002000 %d\n' % ((original & 1) | 2)
        script += 'if {([lindex [read_memory 0xE0002000 32 1] 0] & 1) != %d} {error {FPB restore failed}}\n' % (original & 1)
        script += '''
mww 0xE0042004 0
mww 0xE0042008 0
if {[lindex [read_memory 0xE0042004 32 1] 0] != 0 || [lindex [read_memory 0xE0042008 32 1] 0] != 0} {error {Freeze cleanup failed}}
if {([lindex [read_memory 0xE000EDF0 32 1] 0] & 0x20000) != 0} {resume}
if {([lindex [read_memory 0xE000EDF0 32 1] 0] & 0x20000) != 0} {error {Cleanup did not resume}}
echo N02_FAILURE_CLEANED_AND_RESUMED
shutdown
'''
        path = self.run/'failure-cleanup.tcl'
        path.write_text(script, encoding='ascii')
        self.pins[str(path.resolve())] = common.image.sha(path.read_bytes())
        out, err = self.invoke('failure-cleanup', [self.args.openocd, '-s', self.args.openocd_scripts, '-f', path], 15)
        require((out+err).count('N02_FAILURE_CLEANED_AND_RESUMED') == 1, 'cleanup not confirmed')
        self.board_state = 'first-entry-failed-cleaned-resumed-no-acceptance'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta', 'openocd', 'openocd-scripts', 'probe-rs', 'powershell'):
        parser.add_argument('--'+name, type=Path, required=True)
    parser.add_argument('--probe', required=True)
    parser.add_argument('--port', required=True)
    parser.add_argument('--confirmed-f411', action='store_true')
    parser.add_argument('--motion-disconnected', action='store_true')
    args = parser.parse_args()
    run = common.ROOT/'runs/mpu-reference-entry-hil'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    backend = Backend(args, run)
    result = dict(status='incomplete', protocol=entry.PROTOCOL, started_utc=datetime.now(timezone.utc).isoformat(),
                  timing_performance_accepted=False, full_resource_accepted=False, complete_goal=False)
    code = 1
    try:
        observation = common.sequence(backend, args.confirmed_f411, args.motion_disconnected)
        result.update(status='four-ordinary-first-entries-observed', profile=observation['profile'],
                      elf_sha256=observation['elf_sha256'])
        code = 0
    except Exception as error:
        result.update(status='failed', error=str(error))
    finally:
        result.update(finished_utc=datetime.now(timezone.utc).isoformat(), hardware_access=backend.hardware_access,
                      board_state=backend.board_state, process_tree_unknown=backend.process_tree_unknown)
        common.write_json(run/'result.json', result)
        print(json.dumps(result, indent=2))
        print('Artifacts:', run)
    return code


if __name__ == '__main__':
    raise SystemExit(main())
