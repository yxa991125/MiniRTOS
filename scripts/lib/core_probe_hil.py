"""Owned, fully read-back HIL for the existing F411 mpu-probe/core selection."""
import argparse
from datetime import datetime, timezone
import io
import json
from pathlib import Path
import re
import struct
import sys
import time
from uuid import uuid4

from elftools.elf.elffile import ELFFile
import app_isolation_hil as shared
import app_isolation_observation as sources
import timing_hil as common
import timing_reference_capture as restore
from timing_calibration import require
from timing_calibration_image import sha

ROOT = common.ROOT
CORE_SHA = '633D967131E207E701AE754C8AA60F1E0B7D618FD82108209F997268B2445F0D'
PROTOCOL = 'existing-core-buffer-hil-v1'
RESOURCE_REVIEW = 'runs/mpu-n05-core-replay/20261110-v1/resource-review.json'


def resources(plan, root=ROOT):
    """This exact diagnostic stays offline until its resource review is complete."""
    path = Path(root)/RESOURCE_REVIEW
    require(path.is_file(), 'core MSP resource review is not ready; no hardware access')
    raw = path.read_bytes()
    review = json.loads(raw.decode('utf-8-sig'))
    require(review.get('status') == 'dedicated-core-resource-bounds-reviewed'
            and review.get('elf_sha256') == plan['firmware_sha256'] == CORE_SHA,
            'resource review must bind this exact core ELF')
    require(review.get('unresolved_sites') == [] and review.get('complete_call_chain_review') is True,
            'core resource review still has unresolved paths')
    bound = review.get('composed_MSP_bytes')
    require(type(bound) is int and 0 < bound <= plan['layout']['msp_bytes'], 'core MSP exceeds available stack')
    rows = review.get('psp')
    require(type(rows) is list and len(rows) == 5, 'five core PSP bounds required')
    capacities = {'sender':8160,'command':4064,'health':4064,'rx':2016,'tx':2016}
    require({r.get('role') for r in rows} == set(capacities), 'missing or duplicate core PSP role')
    for row in rows:
        require(type(row.get('composed_bytes')) is int and 0 < row['composed_bytes'] <= capacities[row['role']],
                'core PSP exceeds usable registered stack')
    inputs = review.get('inputs')
    require(type(inputs) is dict and inputs, 'resource proof inputs must be preserved')
    for name,digest in inputs.items():
        source = (Path(root)/name).resolve()
        source.relative_to(Path(root).resolve())
        require(sha(source.read_bytes()) == digest, 'core resource proof input changed: '+name)
    return dict(review=RESOURCE_REVIEW, composed_MSP_bytes=bound, psp=rows,
                inputs={**inputs,RESOURCE_REVIEW:sha(raw)}, full_normal_resource_accepted=False)


def geometry(data):
    require(sha(data) == CORE_SHA, 'reviewed Release core image required')
    elf = ELFFile(io.BytesIO(data))
    require(elf.elfclass == 32 and elf.little_endian and elf['e_machine'] == 'EM_ARM'
            and elf['e_type'] == 'ET_EXEC' and elf.has_dwarf_info(), 'linked ARM32 DWARF ELF required')
    identities = [s for s in elf.iter_sections() if s.name == '.cortexos.identity']
    require(len(identities) == 1 and identities[0].data() == struct.pack('<8I', 0x43584944, 1, 32, 1, 4, 1, 7, 0),
            'dedicated core role4/variant1/flags7 identity required')
    span, loads = common.flash_geometry(data)
    symbols = elf.get_section_by_name('.symtab')
    require(symbols is not None, 'symbol table required')
    def value(name):
        matches = symbols.get_symbol_by_name(name)
        require(matches is not None and len(matches) == 1, 'unique symbol required: ' + name)
        return int(matches[0]['st_value'])
    require((value('_stack_end'), value('_stack_start')) == (0x2001E000, 0x20020000), '8 KiB MSP layout changed')
    writable = []
    for section in elf.iter_sections():
        if section['sh_flags'] & 3 == 3 and section['sh_size']:
            start, end = section['sh_addr'], section['sh_addr'] + section['sh_size']
            require(0x20000000 <= start < end <= 0x20010000, 'kernel static data overlaps private arenas/MSP')
            writable.append(dict(name=section.name, start=start, end=end))
    require(writable, 'kernel RAM sections missing')
    vectors = struct.unpack('<16I', loads[0][1][:64])
    require(vectors[0] == 0x20020000 and vectors[1] == value('Reset')
            and vectors[11] == value('SVCall_Handler') and vectors[14] == value('PendSV')
            and vectors[15] == value('SysTick'), 'reset/exception vectors changed')
    state_names = ('SenderPrivate','CommandPrivate','HealthPrivate','RxPrivate','TxPrivate')
    state_sizes = {name:set() for name in state_names}
    for unit in elf.get_dwarf_info().iter_CUs():
        for die in unit.iter_DIEs():
            name = die.attributes.get('DW_AT_name')
            size = die.attributes.get('DW_AT_byte_size')
            if die.tag == 'DW_TAG_structure_type' and name and size:
                decoded = name.value.decode('utf-8')
                if decoded in state_sizes:
                    state_sizes[decoded].add(int(size.value))
    require(all(len(values) == 1 for values in state_sizes.values()), 'unique linked private state sizes required')
    # ImageLayout::for_state prints the registered stack after the 32-byte guard.
    images = [dict(domain=index, state=next(iter(state_sizes[name])), data_capacity=capacity, stack=stack)
              for index,(name,capacity,stack) in enumerate(zip(state_names,
                  (24576,4096,4096,2048,2048),(8160,4064,4064,2016,2016)))]
    return dict(flash_span=span, flash_loaded_bytes=sum(len(raw) for _, raw in loads),
        kernel_sections=writable, msp_start=0x2001E000, msp_bytes=8192,
        image_records=images,
        boot_vectors_line='VEC PendSV=0x%08x SysTick=0x%08x' % (vectors[14], vectors[15]),
        full_call_chain_budget_accepted=False, resource_scope='dedicated diagnostic layout, not ordinary resource signoff')


def prepare(meta_path, normal_meta, root=ROOT):
    root, path = Path(root).resolve(), Path(meta_path).resolve()
    pins = {}
    def bind(path, expected=None):
        path = Path(path).resolve()
        name = path.relative_to(root).as_posix()
        raw = path.read_bytes()
        digest = sha(raw)
        require(expected is None or digest == expected.upper(), 'input changed: ' + name)
        pins[name] = digest
        return raw
    meta = json.loads(bind(path).decode('utf-8-sig'))
    require(meta.get('status') == 'passed' and type(meta.get('exit_code')) is int and meta['exit_code'] == 0
            and meta.get('runnable') is True and meta.get('flash_allowed') is True, 'passed runnable receipt required')
    require(tuple(meta[k] for k in ('board','feature','chip','target','mode','profile','mpu_case')) ==
        ('f411-nucleo','board-f411-nucleo','STM32F411RETx','thumbv7em-none-eabihf','mpu-probe','release','core'),
        'existing Release core selection required')
    require(all(meta.get(k) is None for k in ('timing_stage','timing_case','app_actor','fault_case')),
            'cannot combine core and another fixture selection')
    folder = path.parent
    require(Path(meta['output_dir']).resolve() == folder and Path(meta['snapshot']).resolve() == folder/'CortexOS.elf',
            'formal receipt must own archived image')
    data = bind(folder/'CortexOS.elf', CORE_SHA)
    require(meta['firmware_sha256'] == CORE_SHA, 'receipt hash mismatch')
    bind(folder/'CortexOS.map', meta['map_sha256'])
    manifest = json.loads(bind(folder/'source_hashes.json').decode('utf-8-sig'))
    expected = {p.casefold() for p in sources.expected_sources(root) if not p.startswith('tests/fixtures/app_isolation_probe/')}
    seen = set()
    for row in manifest:
        name = row['path']
        require(type(name) is str and not Path(name).is_absolute() and '..' not in Path(name).parts,
                'invalid source inventory path')
        normalized = (root/name).resolve().relative_to(root).as_posix().casefold()
        require(normalized not in seen, 'duplicate normalized source')
        seen.add(normalized)
        bind(root/name, row['sha256'])
    require(seen == expected, 'incomplete or unexpected core source inventory')
    layout = geometry(data)
    normal = restore.restore_plan(normal_meta, root)
    pins.update(normal['inputs'])
    for module in tuple(sys.modules.values()):
        name = getattr(module, '__file__', None)
        if name and Path(name).resolve().is_relative_to(root/'scripts') and Path(name).suffix == '.py':
            bind(name)
    for name in ('scripts/test/run_mpu_hil.ps1','scripts/lib/app_isolation_serial.ps1',
                 'scripts/test/run_app_smoke.ps1','scripts/lib/app_test_image.ps1',
                 'scripts/lib/app_serial.ps1','scripts/lib/app_framing.ps1'):
        bind(root/name)
    return dict(fixture_protocol=PROTOCOL, profile='release', firmware_sha256=CORE_SHA, inputs=pins,
                layout=layout, normal_restore=normal, compiled_sources=len(manifest),
                sampling=dict(observation_seconds=10, hard_seconds=15),
                boot_vectors_line=layout['boot_vectors_line'], full_resource_accepted=False)


def validate_serial(raw, plan):
    require(isinstance(raw, bytes) and 0 < len(raw) <= 262144, 'missing/oversized raw core serial capture')
    require(all(b in (10,13) or 32 <= b <= 126 for b in raw), 'non-ASCII core serial capture')
    lines = raw.decode('ascii').splitlines()
    require(lines.count('MPU_PROBE_RESULT 0') == 1
            and sum(line.startswith('MPU_PROBE_RESULT') for line in lines) == 1,
            'missing, duplicate or failed core result')
    require(not any(re.search(r'MPU_FAULT|panic|\bFAIL\b', line, re.I) for line in lines), 'core fault/failure recorded')
    require(lines.count('MPU_BOOT_TRANSACTION rejected=10 published=5 traces_after_commit=5') == 1,
            'core boot transaction receipt missing')
    require(lines.count(plan['boot_vectors_line']) == 1, 'core exception vectors missing or duplicated')
    images = [re.fullmatch(r'MPU_IMAGE domain=([0-4]) state=(\d+) data_capacity=(\d+) stack=(\d+)', line)
              for line in lines if line.startswith('MPU_IMAGE')]
    require(len(images) == 5 and all(images), 'five canonical core image records required')
    require(sorted(int(m[1]) for m in images) == list(range(5)), 'duplicate/missing core image domain')
    for row in images:
        index, state, capacity, stack = map(int, row.groups())
        expected = plan['layout']['image_records'][index]
        require(dict(domain=index,state=state,data_capacity=capacity,stack=stack) == expected,
                'image state/data/registered-stack layout mismatch')
    require(lines.index('MPU_PROBE_RESULT 0') > max(i for i, line in enumerate(lines) if line.startswith('MPU_IMAGE')),
            'result precedes completed boot')
    return dict(status='passed', core_result=0, images=5, bytes=len(raw),
                checks='existing compiled core checks reached final zero', per_call_register_trace_claimed=False)


class Backend(shared.Backend):
    def prepare_plan(self):
        plan = prepare(self.args.build_meta, self.args.restore_build_meta, ROOT)
        plan['resource_review'] = resources(plan, ROOT)
        plan['inputs'].update(plan['resource_review']['inputs'])
        return plan

    validate_serial = staticmethod(validate_serial)

    def reset(self):
        self.epoch_verified = False
        super().reset()
        self.epoch_verified = True

    def observe(self, diagnostic=False):
        require(not diagnostic and self.epoch_verified and self.serial is not None
                and self.serial.process.poll() is None, 'verified epoch and live serial owner required')
        start = time.monotonic()
        while time.monotonic() - start < self.plan['sampling']['observation_seconds']:
            require(self.serial.process.poll() is None, 'serial collector exited during core observation')
            time.sleep(0.05)
        require(time.monotonic()-start <= self.plan['sampling']['hard_seconds'], 'core host observation deadline exceeded')
        self.core_observation_finished = True
        return dict(observed_seconds=time.monotonic()-start, no_observer_process=True)

    def restore_normal(self):
        require(not self.process_tree_unknown and self.epoch_verified
                and self.serial is not None and self.serial.closed
                and not getattr(self, 'normal_restore_attempted', False),
                'normal restoration requires known stopped collector and verified epoch, no retry')
        self.normal_restore_attempted = True
        normal = self.plan['normal_restore']
        self.invoke('normal-restore-flash', [self.args.powershell, '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File',
            ROOT/'scripts/build/flash_board.ps1', '-Board', self.board['name'], '-Image', normal['image'],
            '-Probe', self.args.probe, '-Speed', '1800', '-ResetAfter'], 180)
        self.readback_image(Path(normal['image']).read_bytes(), 'normal-')
        out, _ = self.invoke('normal-restore-smoke', [self.args.powershell, '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File',
            ROOT/'scripts/test/run_app_smoke.ps1', '-Board', 'f411-nucleo', '-Mode', 'protected-reference',
            '-BuildMeta', normal['meta'], '-Port', self.args.port, '-Probe', self.args.probe,
            '-ProbeSpeed', '1800', '-ResetBeforeCapture', '-RequireBootBanner'], 90)
        result = restore.smoke_summary(out, ROOT)
        common.write_json(self.run/'normal-restore.json', result)
        self.board_state = 'ordinary-43E-restored-full-flash-new-epoch-five-commands-verified'
        return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('build-meta','restore-build-meta','openocd','openocd-scripts','probe-rs','powershell'):
        parser.add_argument('--'+name, type=Path, required=True)
    for name in ('probe','port'):
        parser.add_argument('--'+name, required=True)
    parser.add_argument('--confirmed-f411', action='store_true')
    parser.add_argument('--motion-disconnected', action='store_true')
    args = parser.parse_args()
    run = ROOT/'runs/mpu-core-hil'/(datetime.now().strftime('%Y%m%d-%H%M%S-')+uuid4().hex[:6])
    run.mkdir(parents=True)
    backend = Backend(args, run)
    error = cleanup_error = serial = restored = None
    try:
        common.sequence(backend, args.confirmed_f411, args.motion_disconnected)
    except Exception as failure:
        error = repr(failure)
    finally:
        if backend.serial is not None:
            try:
                serial = backend.serial.close()
            except Exception as failure:
                cleanup_error = repr(failure)
        # Do not restore from a timeout or an unverified reset/readback state.
        if getattr(backend, 'epoch_verified', False) and not backend.process_tree_unknown and backend.serial is not None:
            process = backend.serial.process
            if process is not None and process.poll() is not None and backend.serial.closed:
                try:
                    restored = backend.restore_normal()
                except Exception as failure:
                    cleanup_error = repr(failure)
        try:
            shared.check_pins(backend.pins)
        except Exception as failure:
            cleanup_error = repr(failure)
        passed = (error is None and cleanup_error is None and serial is not None and restored is not None
                  and not backend.process_tree_unknown)
        common.write_json(run/'result.json', dict(status='passed' if passed else 'failed', protocol=PROTOCOL,
            error=error, cleanup_error=cleanup_error, serial=serial, restoration=restored,
            hardware_access=backend.hardware_access, process_tree_unknown=backend.process_tree_unknown,
            board_state=backend.board_state, full_resource_accepted=False, timing_accepted=False, complete_goal=False,
            finished_utc=datetime.now(timezone.utc).isoformat()))
        print('Artifacts:', run)
    return 0 if passed else 2


if __name__ == '__main__':
    raise SystemExit(main())
