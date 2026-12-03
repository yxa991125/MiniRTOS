"""Fixed CubeProgrammer HOTPLUG read transport for the sleep diagnostic only."""
from pathlib import Path
import re

import timing_sleep_read_hil as base

SERIAL = '02290191523200213638414B'
TOOL = Path('D:/Software/STM32CubeProgrammer/bin/STM32_Programmer_CLI.exe')


def spans(addresses):
    return [(0xe000edf0, 1), (0xe0042004, 1), (0x08000000, 16)] + [
        (address, count) for _, address, count in base.h.clock.spans(addresses)
    ] + [(0xe000edf0, 1)]


def command(tool, probe, addresses):
    base.h.clock.require(probe == '0483:374b:'+SERIAL, 'exact diagnostic probe required')
    args = [str(tool), '-c', 'port=SWD', 'sn='+SERIAL, 'mode=HOTPLUG',
            'freq=1800', 'ap=0', 'LPM']
    for address, count in spans(addresses):
        # CubeProgrammer sizes are bytes, unlike OpenOCD word counts.
        args += ['-r32', f'0x{address:08X}', str(count*4)]
    return args


def parse(raw, addresses):
    """Require each addressed word once, in command order, including repeats."""
    text = raw.decode('utf-8-sig', errors='strict')
    base.h.clock.require('STM32CubeProgrammer v2.23.0' in text, 'unexpected vendor tool version')
    base.h.clock.require(not re.search(r'\b(error|failed)\b', text, re.I), 'vendor reported failure')
    expected = [address+4*i for address, count in spans(addresses) for i in range(count)]
    words = []
    for line in text.splitlines():
        match = re.fullmatch(r'\s*(?:0x)?([0-9a-fA-F]{8})\s*:\s*(.*?)\s*', line)
        if not match:
            continue
        address, values = int(match[1], 16), match[2].split()
        base.h.clock.require(bool(values), 'empty addressed vendor row')
        for offset, word in enumerate(values):
            base.h.clock.require(re.fullmatch(r'(?:0x)?[0-9a-fA-F]{8}', word) is not None,
                                 'invalid vendor word')
            base.h.clock.require(len(words) < len(expected) and address+4*offset == expected[len(words)],
                                 'missing, duplicated or reordered vendor address')
            words.append(int(word, 16))
    base.h.clock.require(len(words) == len(expected), 'incomplete vendor read packet')
    return ' '.join(map(str, words)).encode('ascii')


class VendorSleepReadBackend(base.SleepReadBackend):
    def prepare_plan(self):
        plan = super().prepare_plan()
        tool = self.args.cube_programmer.resolve()
        base.h.clock.require(tool == TOOL.resolve() and tool.is_file(), 'installed diagnostic tool required')
        # Pin the executable and its adjacent runtime DLLs, not only the CLI name.
        plan['vendor_tools'] = {str(path): base.h.image.sha(path.read_bytes())
                                for path in [tool, *sorted(tool.parent.glob('*.dll'))]}
        path = Path(__file__).resolve()
        plan['inputs'][path.relative_to(base.ROOT).as_posix()] = base.h.image.sha(path.read_bytes())
        plan['idle_read_diagnostic'].update(transport='cubeprogrammer-hotplug',
            connection_per_packet=True, final_halted_control=False,
            low_power_debug_connection=True, register_writes='tool-managed-debug-connection-only')
        plan['vendor_command'] = command(tool, self.args.probe, plan['addresses'])
        return plan

    def preflight(self):
        super().preflight()
        for path, digest in self.plan['vendor_tools'].items():
            base.h.clock.require(base.h.image.sha(Path(path).read_bytes()) == digest, 'vendor tool changed')
            self.pins[path] = digest

    def observe(self, diagnostic=False):
        import struct
        import time
        base.h.clock.require(not diagnostic, 'exact flashed sleep candidate required')
        raw = (base.build_path(self.mode)/'CortexOS.elf').read_bytes()
        vector, = [data[:64] for header, data in base.binding.loads(raw) if header[1] == 0x08000000]
        expected = list(struct.unpack('<16I', vector))
        records = []
        for index in range(base.READS):
            if index:
                time.sleep(.2)
            name = 'vendor-running-'+str(index)
            self.invoke(name, self.plan['vendor_command'], 20)
            row = base.decode(parse((self.run/(name+'.stdout.log')).read_bytes(), self.plan['addresses']),
                              self.plan['addresses'], expected)
            row['index'] = index
            base.h.write_json(self.run/(name+'.json'), row)
            base.h.clock.require(not row['halt_before'] and not row['halt_after'], 'unexpected vendor halt')
            base.h.clock.require(row['dbgmcu_cr'] == 7, 'vendor debug configuration differs')
            records.append(row)
        result = dict(diagnostic_only=True, mode=self.mode, transport='cubeprogrammer-hotplug',
                      records=records, performance_samples=0, timing_performance_accepted=False,
                      valid_running_reads=sum(r['flash_matches'] and r['clock_record_valid'] for r in records),
                      halted_control_valid=None)
        base.h.write_json(self.run/'sleep-read.json', result)
        return result
