"""Exact clock-initialization-fixed B2 admission through the retained IRQ collector."""
from pathlib import Path

import timing_lse_metrics_hil as retained


class ClockFixedIrqBackend(retained.FrameLookupIrqBackend):
    image_sha = '01CD4C0416BBC593504B063EDF85B202E24BF33E3B2D44CEBEC251DDA2109871'
    normal_sha = '457A3D02D4C825C9D5BF34BB268FA02C028947D44C5BEE04958C8D0D944594E8'
    meta_path = 'runs/build/20261123_193831_e01f7b_f411-nucleo_release_protected-reference-timing/build_meta.json'
    restore_path = 'runs/build/20261123_205721_bfa0d8_f411-nucleo_release_protected-reference/build_meta.json'
    budget_path = 'runs/queue-cost/20261123-b2-resource/timing-budget.json'
    budget_sha = '37E3FFF7570BCD650BBA10FCED4612405FC043F21155472C4475FB3964410934'

    def prepare_plan(self):
        retained.h.clock.require(self.args.budget_evidence.resolve() == retained.ROOT/self.budget_path,
                                 'exact clock-fixed B2 resource receipt required')
        retained.h.clock.require(retained.h.image.sha(self.args.budget_evidence.read_bytes()) == self.budget_sha,
                                 'clock-fixed B2 resource receipt changed')
        plan = super().prepare_plan()
        path = Path(__file__).resolve()
        plan['inputs'][path.relative_to(retained.ROOT).as_posix()] = retained.h.image.sha(path.read_bytes())
        plan['probe_command_speed'] = 'default'
        return plan

    def invoke(self, name, arguments, timeout):
        # Preserve the old collector commands; only this exact new pair uses
        # the already-supported default-speed option of the formal entries.
        arguments = list(arguments)
        option = {'flash':'-Speed', 'normal-flash':'-Speed',
                  'normal-smoke':'-ProbeSpeed', 'new-epoch-reset':'--speed'}.get(name)
        if option:
            retained.h.clock.require(arguments.count(option) == 1,
                                     'expected single inherited probe speed')
            at = arguments.index(option)
            retained.h.clock.require(at+1 < len(arguments) and arguments[at+1] == '1800',
                                     'unexpected inherited probe speed')
            if option == '--speed':
                del arguments[at:at+2]
            else:
                arguments[at+1] = '0'
        return super().invoke(name, arguments, timeout)
