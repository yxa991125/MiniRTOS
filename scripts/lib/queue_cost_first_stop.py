"""Bounded first-panic/reset diagnosis for exact B1 condition 22, not timing data."""
import io
from pathlib import Path
import queue
import struct

from elftools.elf.elffile import ELFFile
import queue_cost_clock_fixed_admission as admission
from queue_cost_transport import Backend, ROOT, save, stopped_after


def contract(resource):
    admission.require(resource['variant'] == 'control'
        and resource['elf_sha256'] == admission.CASES['control'][2], 'exact B1 required')
    elf = ELFFile(io.BytesIO(Path(resource['elf']).read_bytes()))
    symbols = list(elf.get_section_by_name('.symtab').iter_symbols())
    panic, = [s for s in symbols if 'rust_begin_unwind' in s.name]
    waits, = [s for s in symbols if 'protection5WAITS' in s.name]
    text = elf.get_section_by_name('.text')
    address = panic['st_value'] & ~1
    offset = address - text['sh_addr']
    admission.require(address == 0x08018680 and panic['st_size'] == 6
        and text.data()[offset:offset+6] == bytes.fromhex('80b56f46fee7'), 'panic entry changed')
    admission.require(waits['st_value'] == 0x2000044c and waits['st_size'] == 252,
                      'wait bank changed')
    return dict(panic=address, reset=resource['entry']['reset'],
        waits_address=waits['st_value'], waits_bytes=waits['st_size'],
        timeout_seconds=5, performance_acceptance=False)


def classify(spec, before, after, bank):
    admission.require(before['pc'] == after['pc'] and before['xpsr'] == after['xpsr'],
                      'CPU changed during first-stop readout')
    admission.require(len(bank) == 1100, 'incomplete bank')
    selection, status, completed = struct.unpack_from('<3I', bank)
    admission.require(selection == 22, 'selected epoch lost before first-stop capture')
    admission.require(before['pc'] in (spec['panic'], spec['reset']), 'unselected stop')
    return dict(stop='panic' if before['pc'] == spec['panic'] else 'reset',
        selection=selection, fixture_status=status, completed_before_stop=completed,
        calls=0, diagnostic_only=True, performance_acceptance=False)


class FirstStopBackend(Backend):
    def __init__(self, args, plan, out):
        self.spec = contract(plan['resource_admission'])
        super().__init__(args, plan, out)
        self.inputs[str(Path(__file__).resolve())] = admission.sha(__file__)
        save(out/'first-stop-inputs.json', self.inputs)

    def capture(self, index):
        admission.require(index == 22, 'only failed condition 22 is authorized')
        self.unchanged()
        folder = self.out/'first-stop'
        folder.mkdir(exist_ok=False)
        self.open(folder)
        mi = self.mi
        admission.require(mi.value('$pc') == self.resource['entry']['reset']
            and mi.value('$xpsr') & 511 == 0, 'not at fresh Reset')
        admission.require(mi.value('*(unsigned int*)0xe0042008') == 0, 'foreign debug freeze')
        fp = mi.value('*(unsigned int*)0xe0002000')
        admission.require(((fp >> 4) & 15) == 6 and fp >> 28 == 0, 'unsupported FPB')
        admission.require(all(mi.value(f'*(unsigned int*){0xe0002008+4*j:#x}') == 0
            for j in range(6)), 'foreign breakpoint')
        save(folder/'owner.json', dict(pid=self.server.pid, fpb=fp,
            sites=[self.resource['entry']['main'], self.spec['panic'], self.spec['reset']],
            timeout_seconds=5, writes='owned FPB and boot selector only'))
        mi.console(f'hbreak *{self.resource["entry"]["main"]:#x}')
        stopped_after(mi, '-exec-continue')
        admission.require(mi.value('$pc') == self.resource['entry']['main'], 'not at main')
        bank = self.resource['bank']['address']
        admission.require(mi.value(f'*(unsigned int*){bank:#x}') == 0xffffffff,
                          'fixture already selected')
        mi.console(f'set {{unsigned int}}{bank:#x} = 22')
        admission.require(mi.value(f'*(unsigned int*){bank:#x}') == 22, 'selection mismatch')
        mi.console('delete breakpoints')
        mi.console(f'hbreak *{self.spec["panic"]:#x}')
        mi.console(f'hbreak *{self.spec["reset"]:#x}')
        save(folder/'armed.json', dict(case=22, spec=self.spec, continuous_until_first_stop=True))
        lines = mi.command('-exec-continue')
        if not any(line.startswith('*stopped') for line in lines):
            try:
                mi.stopped(timeout=self.spec['timeout_seconds'])
            except (queue.Empty, TimeoutError):
                # One bounded terminal observation, not a retry or timing sample.
                stopped_after(mi, '-exec-interrupt')
                save(folder/'not-reproduced.json', dict(pc=mi.value('$pc'), calls=0))
                mi.console('delete breakpoints')
                raise
        before = {name:mi.value('$'+name) for name in ('pc','lr','sp','xpsr','r0','r1','r2','r3','r7')}
        save(folder/'registers-before.json', before)
        raw = mi.memory(bank, 1100)
        (folder/'CORTEXOS_QUEUE_COST.bin').write_bytes(raw)
        (folder/'waits.bin').write_bytes(mi.memory(self.spec['waits_address'], self.spec['waits_bytes']))
        (folder/'msp.bin').write_bytes(mi.memory(0x2001e000, 8192))
        sp = before['sp']
        if 0x20010000 <= sp < 0x2001e000 and sp % 4 == 0:
            size = min(512, 0x2001e000-sp)
            (folder/'thread-stack.bin').write_bytes(mi.memory(sp, size))
            save(folder/'thread-stack-range.json', dict(address=sp, bytes=size))
        after = {name:mi.value('$'+name) for name in ('pc','xpsr')}
        save(folder/'registers-after.json', after)
        mi.console('delete breakpoints')
        admission.require(all(mi.value(f'*(unsigned int*){0xe0002008+4*j:#x}') == 0
            for j in range(6)), 'owned comparator removal failed')
        mi.console(f'set {{unsigned int}}0xe0002000 = {(fp & 1) | 2}')
        admission.require(mi.value('*(unsigned int*)0xe0002000') == fp, 'FPB restore failed')
        report = classify(self.spec, before, after, raw)
        save(folder/'report.json', report)
        self.close()
        self.unchanged()
        return dict(case=22, calls=0, diagnostic_only=True, report=str(folder/'report.json'))
