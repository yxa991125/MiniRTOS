"""Bounded non-halting read-transfer comparison for the exact B2 image."""
import struct
from pathlib import Path

from elftools.elf.elffile import ELFFile

from timing_lse_clock_fixed import ClockFixedIrqBackend
from timing_lse_read_observation import decode, packet_command
import timing_lse_metrics_hil as retained

clock = retained.h.clock
MODES = ('word-block', 'word-single', 'byte-block')


def command(address, size, mode):
    clock.require(mode in MODES and address % 4 == 0 and size in (4, 16, 64),
                  'invalid transfer comparison range')
    if mode == 'word-single':
        body = 'concat ' + ' '.join('[read_memory 0x%x 32 1]' % at
                                   for at in range(address, address+size, 4))
    else:
        width = 8 if mode == 'byte-block' else 32
        body = 'read_memory 0x%x %d %d' % (address, width, size*8//width)
    return ('concat [read_memory 0xe000edf0 32 1] [' + body
            + '] [read_memory 0xe000edf0 32 1]')


def parse(raw, size, mode):
    clock.require(mode in MODES and size in (4, 16, 64), 'invalid transfer parse contract')
    values = clock.parse_values(raw)
    width = 8 if mode == 'byte-block' else 32
    clock.require(len(values) == size*8//width+2, 'transfer packet length')
    clock.require(all(0 <= value < 1 << width for value in values[1:-1]),
                  'transfer value outside width')
    clock.require(all(0 <= value < 1 << 32 for value in (values[0], values[-1])),
                  'invalid DHCSR value')
    data = b''.join(value.to_bytes(width//8, 'little') for value in values[1:-1])
    return dict(dhcsr_before=values[0], dhcsr_after=values[-1],
                sampled_halt=bool((values[0] | values[-1]) & (1 << 17)),
                bytes_hex=data.hex(), words=list(struct.unpack('<'+'I'*(size//4), data)))


class TransferObservationBackend(ClockFixedIrqBackend):
    diagnostic_option = 'transfer_observation'

    def prepare_plan(self):
        clock.require(getattr(self.args, self.diagnostic_option, False)
            and not getattr(self.args, 'read_observation', False)
            and self.args.irq_capture and self.args.metrics_load == 'normal'
            and not self.args.metrics_cts, 'exclusive B2 transfer observation required')
        plan = super().prepare_plan()
        addresses = plan['addresses']
        clock.require(addresses['boot'] == 0x20003da8 and addresses['source'] == 0x20007410,
                      'exact B2 static ranges required')
        elf_path = self.args.build_meta.parent/'CortexOS.elf'
        with elf_path.open('rb') as stream:
            elf = ELFFile(stream)
            parts = [s.data()[0x08000000-int(s['p_vaddr']):0x08000010-int(s['p_vaddr'])]
                     for s in elf.iter_segments() if s['p_type'] == 'PT_LOAD'
                     and int(s['p_vaddr']) <= 0x08000000
                     and int(s['p_vaddr'])+int(s['p_filesz']) >= 0x08000010]
        clock.require(len(parts) == 1 and len(parts[0]) == 16, 'unique ELF vector bytes required')
        plan['transfer_observation'] = dict(performance_samples=0, load_executed=False,
            halt_commands=0, configuration_writes=0, automatic_retries=0,
            modes=list(MODES), vector_bytes_hex=parts[0].hex(),
            ranges=[dict(name='vectors', address=0x08000000, size=16),
                    dict(name='boot', address=addresses['boot'], size=64),
                    dict(name='source', address=addresses['source'], size=4)])
        for path in (Path(__file__).resolve(), Path(retained.ROOT/'scripts/lib/timing_lse_read_observation.py')):
            plan['inputs'][path.relative_to(retained.ROOT).as_posix()] = retained.h.image.sha(path.read_bytes())
        return plan

    def capture(self, reader, emit, diagnostic):
        control = retained.Control(reader.connection, emit)
        addresses = self.plan['addresses']
        plan = self.plan['transfer_observation']
        before = decode(control.call('transfer-before', packet_command(addresses)), addresses)
        retained.h.write_json(self.run/'transfer-before.json', before)
        clock.require(before['dhcsr'] & (1 << 17) == 0, 'unexpected pre-existing halt')
        records = []
        for region in plan['ranges']:
            for mode in MODES:
                label = region['name']+'-'+mode
                sample = parse(control.call(label, command(region['address'], region['size'], mode)),
                               region['size'], mode)
                sample.update(region=region['name'], mode=mode, address=region['address'])
                if region['name'] == 'vectors':
                    sample['matches_elf'] = sample['bytes_hex'] == plan['vector_bytes_hex']
                retained.h.write_json(self.run/(label+'.json'), sample)
                clock.require(not sample['sampled_halt'], 'unexpected halt during transfer observation')
                records.append(sample)
        after = decode(control.call('transfer-after', packet_command(addresses)), addresses)
        retained.h.write_json(self.run/'transfer-after.json', after)
        clock.require(after['dhcsr'] & (1 << 17) == 0, 'unexpected final halt')
        return 'transfer-observation.json', dict(diagnostic_only=True, performance_samples=0,
            running_before=before, running_after=after, records=records,
            physical_calibration_verified=False, timing_performance_accepted=False,
            halt_commands=0, configuration_writes=0,
            note='Sequential reads; DHCSR brackets are not continuous state or atomicity proof.')
