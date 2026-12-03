"""Exact-image first-command four-stop cost diagnostic, reusing owned cleanup."""
import io
from pathlib import Path
from types import FunctionType, SimpleNamespace
import sys

from elftools.elf.elffile import ELFFile
from timing_calibration import require, uint
import timing_metrics as metrics
import timing_lse_metrics_hil as current
import svc_span_observation as prior
import svc_span_transaction as staged
import svc_tail_transaction as owned

ROOT = Path(__file__).resolve().parents[2]
IMAGE = '89ED31A43CCE9EFA05600D28A58872EA755FA26AA72B658EDB78412AF678A6F2'
NORMAL = '9F488E17A04E5B4B085E354CDAEFDEABF91C6AD5A7E8705B1292B076DB56AA68'
PROTOCOL = 'command-first-envelope-handler-cost-v1'
BEFORE, AFTER = 0x0801a15a, 0x0801a15c
BEGIN, RETURN = 0x08000232, 0x08000242
LOW, HIGH = 0x20019020, 0x2001a000
SITES, NAMES = prior.SITES, prior.NAMES + ('r4',)
SIZES = {**prior.SIZES, 'registers': len(NAMES), 'span_word': 1, 'handler_word': 1, 'reference': 6}


PublisherBackend = current.PublisherIrqBackend
FrameLookupBackend = current.FrameLookupIrqBackend


PROFILES = {
    IMAGE: dict(backend=current.IrqBackend,
        budget='runs/mpu-lse-psp/20261117-v1/timing-budget.json',
        thread_sites=[BEFORE, AFTER], wrapper=0x0801a134, worker=0x08002c1a,
        marker_end='001beff3098109691af060fbbde810407047', prefix_address=0x08002c6c,
        first_call_prefix='40f207102146c4f25830002210300023099017f059fa0028'),
    PublisherBackend.image_sha: dict(backend=PublisherBackend,
        budget='runs/mpu-svc-publisher-resource/20261117-v1/timing-budget.json',
        thread_sites=[0x0801a1b2, 0x0801a1b4], wrapper=0x0801a18c, worker=0x08002c74,
        marker_end='001beff30981096900f07bf8bde810407047', prefix_address=0x08002cc6,
        first_call_prefix='40f207102146c4f25830002210300023099017f058fa'),
    FrameLookupBackend.image_sha: dict(backend=FrameLookupBackend,
        normal_sha='43BA35DEE6C6FFFE0B84FE9F4CD1FB884373D89A6B37A2835BA0F80D0758B2E6',
        budget='runs/mpu-svc-isolated-budget/20261117-v1/timing-budget.json',
        thread_sites=[0x0801a364, 0x0801a366], wrapper=0x0801a33e, worker=0x08002ce8,
        begin_pc=0x08000232, return_pc=0x08000278,
        svc_address=0x20007438, window_address=0x20007dd8,
        marker_prefix='10b5eff309807146204a1268',
        marker_end='001beff30981096900f0adf80f480068001b0f4a92f81430bff35f8f022b01d0032b0ed1eff30981c1f302310a4a52f8213033b113f1010f18bf6ff0010042f82100bde810407047',
        prefix_address=0x08002d3a,
        first_call_prefix='40f207102146c4f25830002210300023099017f0f7fa0028'),
}


def rebound(function, **changes):
    return FunctionType(function.__code__, {**function.__globals__, **changes}, function.__name__,
        function.__defaults__, function.__closure__)


def checked_plan(plan):
    profile = PROFILES.get(plan.get('firmware_sha256'))
    require(profile is not None and plan.get('span_protocol') == PROTOCOL,
        'exact reviewed envelope cost protocol required')
    require(plan['normal_restore']['firmware_sha256'] == profile.get('normal_sha', NORMAL),
        'envelope diagnostic restoration pair changed')
    require(plan['thread_sites'] == profile['thread_sites']
        and plan['begin_pc'] == profile.get('begin_pc', BEGIN)
        and plan['return_pc'] == profile.get('return_pc', RETURN)
        and plan['registered_command_stack'] == [LOW, HIGH] and plan['saved_frame_bytes'] == 8,
        'envelope diagnostic sites or stacks changed')
    require(plan['metrics']['svc']['address'] == profile.get('svc_address', 0x20007418)
        and plan['metrics']['svc']['bytes'] == 2424
        and plan['metrics']['window']['address'] == profile.get('window_address', 0x20007d90)
        and plan['metrics']['window']['bytes'] == 32,
        'envelope fixed read ranges changed')
    require(plan['handler_word_address'] == 0x20006f84 and plan['svc_envelope']['address'] == 0x20007414
        and plan['metric_abi'] == metrics.image.LSE_ABI, 'envelope typed counters changed')
    require(plan['msp_bounds'] == [0x2001e000, 0x20020000]
        and plan['psp_envelope'] == [0x20010000, 0x2001e000]
        and type(plan['handler_control']) is int and plan['handler_control'] == 1,
        'envelope linked stack or Handler privilege changed')
    metrics.image.regions(plan)
    return plan


def prepare(args):
    # Reuse the current exact-image, source, four-slot, static-budget and
    # ordinary-restore checks. Preparation performs no endpoint operations.
    profiles = [value for value in PROFILES.values()
        if Path(args.build_meta).resolve() == ROOT/value['backend'].meta_path]
    require(len(profiles) == 1, 'exact reviewed measurement receipt required')
    profile = profiles[0]
    backend_type = profile['backend']
    normal_sha = profile.get('normal_sha', NORMAL)
    require(PROFILES.get(backend_type.image_sha) is profile and backend_type.normal_sha == normal_sha,
        'upstream image pair changed; envelope diagnostic requires explicit rebinding')
    before, after = profile['thread_sites']
    begin, returned = profile.get('begin_pc', BEGIN), profile.get('return_pc', RETURN)
    values = {**vars(args), 'metrics': True, 'metrics_load': 'normal',
        'build_meta': Path(args.build_meta), 'restore_meta': Path(args.restore_build_meta),
        'budget_evidence': ROOT/profile['budget']}
    backend = backend_type(SimpleNamespace(**values), ROOT)
    backend.verify_archives()
    base = backend.prepare_plan()
    data = (Path(args.build_meta).parent / 'CortexOS.elf').read_bytes()
    elf = ELFFile(io.BytesIO(data))
    table = elf.get_section_by_name('.symtab')
    def code(address, raw):
        sections = [s for s in elf.iter_sections() if s['sh_flags'] & 6 == 6
            and s['sh_addr'] <= address and address+len(raw) <= s['sh_addr']+s['sh_size']]
        require(len(sections) == 1, 'cost instruction is not uniquely executable')
        offset = address-sections[0]['sh_addr']
        require(sections[0].data()[offset:offset+len(raw)] == raw, 'cost instruction signature changed')
    for address, expected in ((before, '01df0646'),
        (0x080001f0, profile.get('marker_prefix', '10b5eff309807146124a1268')),
        (begin, profile['marker_end']), (profile['prefix_address'], profile['first_call_prefix'])):
        code(address, bytes.fromhex(expected))
    calls = [s for s in table.iter_symbols() if s['st_info']['type'] == 'STT_FUNC' and 'engine13envelope_call' in s.name]
    workers = [s for s in table.iter_symbols() if s['st_info']['type'] == 'STT_FUNC' and 'command_worker13reference_run' in s.name]
    require(len(calls) == len(workers) == 1 and calls[0]['st_value'] & ~1 == profile['wrapper']
        and calls[0]['st_size'] == 66 and workers[0]['st_value'] & ~1 == profile['worker']
        and workers[0]['st_size'] == 3286, 'first command/call owner changed')
    for name, value in (('_stack_end', 0x2001e000), ('_stack_start', 0x20020000)):
        found = table.get_symbol_by_name(name)
        require(len(found) == 1 and found[0]['st_value'] == value, 'linked exception stack changed')
    bank = base['metrics']['mask']['layout']['item']['fields']['__0']['type']['fields']['value']['type']
    require(bank['fields']['handler_cycles']['offset'] == 108 and bank['bytes'] == 112,
        'packed handler counter layout changed')
    handler = base['metrics']['mask']['address'] + 112 + 108
    base.update(protocol='svc-return-tail-diagnostic-v1', span_protocol=PROTOCOL,
        thread_sites=[before, after], begin_pc=begin, return_pc=returned, saved_frame_bytes=8,
        registered_command_stack=[LOW, HIGH], handler_control=1, handler_word_address=handler,
        msp_bounds=[0x2001e000, 0x20020000], psp_envelope=[0x20010000, 0x2001e000],
        normal_restore=dict(meta=str(Path(args.restore_build_meta).resolve()),
            image=str(Path(args.restore_build_meta).resolve().parent/'CortexOS.elf'), firmware_sha256=normal_sha),
        fixture_protocol=PROTOCOL, status='offline-envelope-cost-plan', hardware_entry_ready=False,
        initial_sample_policy='first original command heartbeat; START already owns slot zero; no filtering or retry')
    base.pop('load', None)
    base.pop('metrics_protocol', None)
    return checked_plan(base)


def diagnostic_begin_pc(plan): return checked_plan(plan)['begin_pc']
def diagnostic_frame_bytes(plan): checked_plan(plan); return 8
def diagnostic_names(plan): checked_plan(plan); return NAMES
def diagnostic_sizes(plan): checked_plan(plan); return SIZES
def stack_bounds(plan): checked_plan(plan); return LOW, HIGH
def first_publication(plan): checked_plan(plan); return True
def cost_mode(plan): checked_plan(plan); return True


def frame_contract(plan):
    checked_plan(plan)
    before, after = plan['thread_sites']
    context = {**vars(prior.frames), 'SITES': {before: after}, 'LOW': LOW, 'HIGH': HIGH}
    for name, value in vars(prior.frames).items():
        if isinstance(value, FunctionType) and value.__globals__ is vars(prior.frames):
            context[name] = FunctionType(value.__code__, context, value.__name__, value.__defaults__, value.__closure__)
    return SimpleNamespace(**context)


def snapshot(plan, value, site):
    checked_plan(plan)
    require(site in SITES and type(value) is dict and set(value) == set(SIZES), 'envelope snapshot fields')
    for name, count in SIZES.items():
        if name == 'registers':
            require(type(value[name]) is dict and set(value[name]) == set(NAMES), 'envelope register set')
            for word in value[name].values(): uint(word)
        elif count == 1: uint(value[name])
        else: prior.tail.word_bytes(value[name], count)
    r = value['registers']
    handler = site in ('BEGIN', 'RETURN')
    before, after = plan['thread_sites']
    require(r['pc'] == dict(zip(SITES, (before, plan['begin_pc'], plan['return_pc'], after)))[site]
        and r['xpsr'] & 0x0700fc00 == 0x01000000 and r['xpsr'] & 511 == (11 if handler else 0)
        and r['control'] == (1 if handler else 3)
        and [r['primask'], r['basepri'], r['faultmask']] == [0, 0, 0], 'envelope execution state')
    require(value['cycles'][0] == value['cycles'][1] and 1_000_000 <= value['counter_gap_ns'] <= 1_000_000_000
        and value['dwtctrl'] & 0x02000001 == 1 and value['demcr'] & 0x1000000
        and value['dhcsr'] & 0x20a0001 == 0x20001 and value['freeze'] == 0x1800,
        'envelope halted counter/debug state')
    require(value['faults'] == [0, 0, 2] and value['priorities'] == prior.tail.PRIORITIES
        and value['ccr'] & 512 and value['icsr'] & 511 == (11 if handler else 0), 'envelope fault or IRQ state')
    ref = value['reference']
    require(ref[0] & 8 == 0 and ref[1] == (64 | (1 << 18)) and (ref[2] | ref[3]) & (1 << 18) == 0
        and ref[4:] == [0, 0], 'diagnostic requires inactive native LSE reference')
    if handler:
        require(r['sp'] == r['msp'] == 0x20020000-(8 if site == 'BEGIN' else 0), 'envelope MSP frame')
        require(value['saved_lr'] == (0xfffffffd if site == 'BEGIN' else 0)
            and (site == 'BEGIN' or r['lr'] == 0xfffffffd), 'envelope EXC_RETURN')
        f = frame_contract(plan).frame(value['frame'], r['psp'], 0xfffffffd)
        require(value['frame'][:5] == [0, 0, 0, 0, 0], 'heartbeat result or outcome differs')
    else:
        require(r['sp'] == r['psp'] and LOW+32 <= r['psp'] <= HIGH and r['psp'] % 4 == 0
            and r['msp'] == 0x20020000 and not any(value['frame']) and value['saved_lr'] == 0, 'envelope Thread stack')
        f = None
    window = metrics.window(prior.tail.word_bytes(value['window'], 8), plan)
    require(window['phase'] == 2 and not any(window['owners']) and value['span_word'] == 1 << 24,
        'first command envelope or original owner changed')
    bank = metrics.unbank(metrics.decode(prior.tail.word_bytes(value['svc'], 606), plan['metrics']['svc']['layout']))
    if site == 'BEFORE':
        frame_contract(plan).before_thread({n: r[n] for n in prior.frames.REGISTERS})
        require(r['r12'] == 3 and not any(value['svc']) and window['svc_observed_cycles'] == 0
            and window['svc_published_cycles_64'] == 0 and value['handler_word'] == 0, 'original service is not cold')
    else:
        require(bank['faults']['rejected_samples'] == 0 and bank['faults']['flags'] & ~metrics.BUDGET_FAULT == 0,
            'original service accounting fault')
        for index, row in enumerate(bank['classes']):
            require(sum(row['histogram']['bins']) == int(index == 23) and row['rejected'] == row['blocked'] == 0,
                'not exactly one successful original heartbeat')
            metrics.histogram(row['histogram'], 100)
        require(bank['largest']['operation'] == 23 and 0 < window['svc_observed_cycles'] < 65535
            and 0 < window['svc_published_cycles_64'] < 255, 'first original publication missing')
        maximum = bank['classes'][23]['histogram']['maximum']
        metrics.sample(bank['largest']['sample'], maximum)
        metrics.faults(bank['faults'], maximum > 100)
        require(bank['largest']['sample']['cycles'] <= window['svc_observed_cycles']
            <= window['svc_published_cycles_64']*64, 'original publications miss the first witness')
    return dict(registers=r, window=window, bank=bank, frame=f)


def validate(plan, snapshots):
    require(type(snapshots) is list and len(snapshots) == 4, 'four native stops required')
    a, b, c, d = [snapshot(plan, value, site) for site, value in zip(SITES, snapshots)]
    contract = frame_contract(plan)
    before = {n: a['registers'][n] for n in prior.frames.REGISTERS}
    after = {n: d['registers'][n] for n in prior.frames.REGISTERS}
    restored = contract.returned(before, after, snapshots[1]['frame'], snapshots[2]['frame'], b['registers']['psp'])
    require(b['frame']['pre_exception_psp'] == before['psp'] and snapshots[1]['frame'] == snapshots[2]['frame']
        and snapshots[1]['frame'][2:4] == [before['r2'], before['r3']]
        and snapshots[1]['frame'][4] == 0 and snapshots[1]['frame'][5] == before['lr']
        and snapshots[1]['frame'][7] & ~512 == before['xpsr'] & ~512
        and c['registers']['psp'] == b['registers']['psp'], 'originating envelope frame differs')
    require(b['bank'] == c['bank'] == d['bank'] and b['window'] == c['window'] == d['window'], 'post-service accounting changed')
    require(all(s['window'][key] == a['window'][key] for s in (b, c, d) for key in ('end_lo', 'end_hi', 'phase', 'invalid')),
        'diagnostic window changed')
    require(a['registers']['r4'] == c['registers']['r4'] == d['registers']['r4'], 'Thread R4 not restored')
    start, end = b['registers']['r4'], b['registers']['r0']
    counts = [s['cycles'][0] for s in snapshots]
    body = prior.delta(end, start)
    require(b['window']['svc_observed_cycles'] <= body, 'inner observation exceeds the same-call Handler interval')
    prefix, postlude, returned = prior.delta(start, counts[0]), prior.delta(counts[2], end), prior.delta(counts[3], counts[2])
    require(prior.delta(counts[1], end) <= postlude and prefix+body+postlude+returned == prior.delta(counts[3], counts[0]),
        'envelope cycle partition does not conserve')
    require(snapshots[0]['handler_word'] == snapshots[1]['handler_word'] == 0
        and snapshots[2]['handler_word'] == snapshots[3]['handler_word'] == body,
        'handler maximum was not published by this call')
    return dict(protocol=PROTOCOL, operation=23, outcome=0, handler_software_cycles=body,
        prefix_to_handler_start_cycles=prefix, handler_end_to_before_bx_cycles=postlude,
        before_bx_to_thread_cycles=returned, outside_handler_cycles=prefix+postlude+returned,
        before_svc_to_thread_cycles=prior.delta(counts[3], counts[0]), handler_new_maximum_observed=True,
        includes_possible_irq_tailchain_and_debug_resume_cost=True, halted_wall_clock_metrics_tainted=True,
        inactive_lse_reference=True, frame=restored['frame'], snapshots=snapshots,
        cycle_cost_observed=False, physical_calibration_verified=False, timing_performance_accepted=False, complete_goal=False)


def common(plan, token, owner_path):
    checked_plan(plan)
    tail_view = SimpleNamespace(MSP_LOW=0x2001e000, MSP_HIGH=0x20020000, USER_LOW=0x20010000,
        USER_HIGH=0x2001e000, has_observer=lambda p: True, frame_bytes=lambda p: 8,
        has_publication=lambda p: True)
    owned_view = SimpleNamespace(_common=rebound(owned._common, checked_plan=checked_plan, tail=tail_view),
        comparator=owned.comparator)
    span_view = SimpleNamespace(**{name: globals()[name] for name in ('checked_plan', 'stack_bounds',
        'first_publication', 'diagnostic_begin_pc', 'diagnostic_frame_bytes', 'cost_mode')}, tail=tail_view)
    text = rebound(staged.common, span=span_view, owned=owned_view)(plan, token, owner_path)
    text += '\nset eg_span %d\nset eg_handler %d\nset eg_reference %d\n' % (
        plan['svc_envelope']['address'], plan['handler_word_address'], plan['lse_irq_reference']['address'])
    return text + TAKE


def transaction_script(plan, token, owner_path):
    return rebound(staged.transaction_script, common=common)(plan, token, owner_path)


def cleanup_script(plan, token, owner_path):
    return rebound(staged.cleanup_script, common=common)(plan, token, owner_path)


def parse(text, plan, token):
    return rebound(staged.parse, span=sys.modules[__name__])(text, plan, token)


TAKE = r'''
if {[llength [info commands sg_previous_take]] != 0} {rename sg_previous_take {}}
rename sg_take sg_previous_take
proc sg_take {site pc} {
    global st_window st_svc eg_span eg_handler eg_reference sg_stack_low sg_stack_high sg_after
    st_debug_check
    set r [sg_registers]
    set handler [expr {$site eq {BEGIN} || $site eq {RETURN}}]
    set msp [lindex $r 2]; set psp [lindex $r 3]
    if {[lindex $r 0] != $pc || ([lindex $r 5] & 0x0700FC00) != 0x01000000 ||
        ([lindex $r 5] & 511) != ($handler ? 11 : 0) || [lindex $r 6] != ($handler ? 1 : 3) ||
        [lrange $r 7 9] ne {0 0 0}} {error {Envelope execution state differs}}
    set ccr [st_word 0xE000ED14]; set icsr [st_word 0xE000ED04]
    if {($ccr & 512) == 0 || ($icsr & 511) != ($handler ? 11 : 0)} {error {Envelope CCR or exception differs}}
    set frame {0 0 0 0 0 0 0 0}; set saved 0
    if {$handler} {
        if {[lindex $r 1] != $msp || $msp != ($site eq {BEGIN} ? 0x2001FFF8 : 0x20020000) ||
            $psp < $sg_stack_low || $psp > $sg_stack_high-32 || ($psp & 7) != 0} {error {Envelope handler stack differs}}
        if {$site eq {BEGIN}} {
            set saved [st_word [expr {$msp+4}]]
            if {$saved != 0xFFFFFFFD} {error {Envelope saved return differs}}
        } elseif {[lindex $r 4] != 0xFFFFFFFD} {error {Envelope return differs}}
        set frame [st_read $psp 32 8]
        set bytes [expr {32+4*!!([lindex $frame 7] & 512)}]
        if {$psp+$bytes > $sg_stack_high || ([lindex $frame 7] & 0x0700FDFF) != 0x01000000 ||
            [lindex $frame 6] != $sg_after || [lrange $frame 0 4] ne {0 0 0 0 0}} {error {Envelope result frame differs}}
    } else {
        if {[lindex $r 1] != $psp || $msp != 0x20020000 || $psp < $sg_stack_low+32 ||
            $psp > $sg_stack_high || ($psp & 3) != 0} {error {Envelope thread stack differs}}
        if {$site eq {BEFORE} && ([lrange $r 12 15] ne {1129840919 3221292292 0 0} || [lindex $r 11] != 3)} {error {Envelope request differs}}
        if {$site eq {AFTER} && ([lrange $r 12 15] ne {0 0 0 0} || [lindex $r 11] != 0)} {error {Envelope reply differs}}
    }
    set faults [list [st_word 0xE000ED28] [st_word 0xE000ED2C] [st_word 0xE000ED30]]
    if {$faults ne {0 0 2}} {error {Envelope fault differs}}
    set window [st_read $st_window 32 8]
    set packed [lindex $window 7]
    set span_word [st_word $eg_span]; set handler_word [st_word $eg_handler]
    if {[lindex $window 5] != 2 || [lindex $window 6] != 0 || ($packed & 255) != 0 ||
        ($packed >> 16) == 65535 || (($packed >> 8) & 255) == 255 || $span_word != 16777216} {error {Envelope window differs}}
    set svc [st_read $st_svc 32 606]
    if {$site eq {BEFORE}} {
        if {$packed != 0 || $handler_word != 0} {error {Envelope counters are not cold}}
        foreach word $svc {if {$word != 0} {error {Envelope bank is not cold}}}
    }
    set priorities [list [lindex [st_read 0xE000ED1F 8 1] 0] [lindex [st_read 0xE000ED23 8 1] 0] \
        [lindex [st_read 0xE000ED22 8 1] 0] [lindex [st_read 0xE000E406 8 1] 0] [lindex [st_read 0xE000E426 8 1] 0]]
    set reference [list [st_word 0x40023840] [st_word 0xE000E104] [st_word 0xE000E204] \
        [st_word 0xE000E304] [lindex [st_read 0xE000E432 8 1] 0] [st_word $eg_reference]]
    if {$priorities ne {16 240 240 32 0} || ([lindex $reference 0] & 8) != 0 ||
        [lindex $reference 1] != 262208 || (([lindex $reference 2] | [lindex $reference 3]) & 262144) != 0 ||
        [lrange $reference 4 5] ne {0 0}} {error {Envelope IRQ or inactive reference differs}}
    set dhcsr [st_word 0xE000EDF0]; set dwtctrl [st_word 0xE0001000]
    set demcr [st_word 0xE000EDFC]; set freeze [st_word 0xE0042008]
    set start [clock milliseconds]; set first [st_word 0xE0001004]
    after 20
    set second [st_word 0xE0001004]; set gap [expr {([clock milliseconds]-$start)*1000000}]
    if {$first != $second || $gap < 1000000 || $gap > 1000000000 || ($dwtctrl & 0x02000001) != 1 ||
        ($demcr & 0x01000000) == 0 || $freeze != 0x1800 || $r ne [sg_registers]} {error {Envelope halted observation differs}}
    st_debug_check
    return [list registers $r cycles [list $first $second] counter_gap_ns [list $gap] faults $faults window $window svc $svc \
        saved_lr [list $saved] dhcsr [list $dhcsr] dwtctrl [list $dwtctrl] demcr [list $demcr] freeze [list $freeze] \
        priorities $priorities frame $frame ccr [list $ccr] icsr [list $icsr] span_word [list $span_word] \
        handler_word [list $handler_word] reference $reference]
}
'''
