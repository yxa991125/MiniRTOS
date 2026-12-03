"""Fixed debug-resource transaction and transcript decoding, without device I/O."""
import re
import struct
from pathlib import Path

import reference_backpressure as prerequisite
import reference_backpressure_event as event
from timing_calibration import require
from reference_resources import number

REGISTERS = ('pc', 'msp', 'psp', 'control', 'xPSR', 'basepri', 'primask', 'faultmask')
MMIO = (('icsr', 0xe000ed04), ('cfsr', 0xe000ed28), ('hfsr', 0xe000ed2c))
TX_PAUSE_IMAGE = 'D9A7E8AF1ECE61F555891CB754C600B34269CC034A1D4AFD7A6D58B6311599C9'
TX_PAUSE_IMAGES = frozenset((TX_PAUSE_IMAGE,
    '569F04B67AEA644C69D243136AFD3BBD3F4CB1D55368B69D747BF1F978DB5D3C',
    'B50F1EC84D423393E7B044D9832380C8B8B16FB82F412CBDB35BDC7C7E088FD7',
    '86B32458DFAA5D0CB92004072D02A98FFA2A967C9B8419EA81506F3403F5FF4B',
    '033EAEDDF78CF0F3C78C6DF137E6C45EB022CC506D11FE338B8A02A3F46AF880',
    '65E128416E2E74D0697BE29AE1B7B70B2E80F800780752A8F202A6A41C94DC15',
    '886BE69858186D6D15AA348EF1134C1007B808591D04A7585B0FC200364A1906'))


def command(plan, arm_gate=None, *, pause_tx=False):
    require(plan['protocol'] == event.PROTOCOL, 'native event plan required')
    require(type(pause_tx) is bool, 'explicit TX availability mode required')
    require(not pause_tx or (arm_gate is not None and plan['elf_sha256'] in TX_PAUSE_IMAGES
            and plan['profile'] == 'debug'), 'TX pause requires current Debug and an owned gate')
    prerequisite.validate_spans(plan['spans'])
    pc = plan['trigger']['breakpoint_pc']
    candidate = prerequisite.IMAGES.get(plan['elf_sha256'])
    require(candidate is not None and candidate['profile'] == plan['profile']
            and type(pc) is int and pc == candidate['call_pc']+4, 'image-bound native breakpoint required')
    require(all(re.fullmatch('[a-z_]+', row['name']) for row in plan['spans']), 'invalid snapshot label')
    spans = ' '.join('{%s 0x%08x %d}' % (r['name'], r['address'], r['bytes']) for r in plan['spans'])
    script = 'set bp_pc 0x%08x\nset bp_ranges {%s}\n' % (pc, spans) + r'''
proc bp_read32 {addr count} {
    set words {}
    for {set i 0} {$i < $count} {incr i} {
        lappend words {*}[read_memory [expr {$addr + $i * 4}] 32 1]
    }
    return $words
}
set bp_payload ""
set bp_owned 0
set bp_ok [catch {
    set bp_prior [lindex [read_memory 0xE0042008 32 1] 0]
    set bp_fpb [lindex [read_memory 0xE0002000 32 1] 0]
    set bp_comparators [bp_read32 0xE0002008 6]
    set bp_before [lindex [read_memory 0xE000EDF0 32 1] 0]
    if {$bp_prior != 0 || ($bp_before & 0x20000) != 0} {error {Existing freeze/halt; ownership refused}}
    if {($bp_fpb >> 28) != 0 || (($bp_fpb >> 4) & 15) != 6 || (($bp_fpb >> 12) & 7) != 0} {
        error {Unsupported native FPB geometry}
    }
    if {[llength $bp_comparators] != 6} {error {Incomplete FPB read}}
    foreach bp_word $bp_comparators {if {$bp_word != 0} {error {Preexisting FPB comparator}}}
    echo [format "BACKPRESSURE_FREEZE_ORIGINAL=%08X" $bp_prior]
    echo [format "BACKPRESSURE_FPB_ORIGINAL=%08X" $bp_fpb]
    append bp_payload [format "BACKPRESSURE_BEFORE=%08X\n" $bp_before]
    set bp_owned 1
    mww 0xE0042008 0x1800
    bp $bp_pc 2 hw
    set bp_armed [bp_read32 0xE0002008 6]
    append bp_payload "BACKPRESSURE_FPB_ARMED=$bp_armed\n"
    wait_halt 10000
    set bp_hit [lindex [read_memory 0xE000EDF0 32 1] 0]
    set bp_dfsr [lindex [read_memory 0xE000ED30 32 1] 0]
    append bp_payload [format "BACKPRESSURE_HIT=%08X\nBACKPRESSURE_DFSR=%08X\n" $bp_hit $bp_dfsr]
    append bp_payload "BACKPRESSURE_REGISTERS=[get_reg -force {pc msp psp control xPSR basepri primask faultmask}]\n"
    append bp_payload "BACKPRESSURE_MMIO=[list {*}[read_memory 0xE000ED04 32 1] {*}[read_memory 0xE000ED28 32 2]]\n"
    for {set bp_pass 1} {$bp_pass <= 2} {incr bp_pass} {
        foreach bp_span $bp_ranges {
            set bp_label [lindex $bp_span 0]
            set bp_start [lindex $bp_span 1]
            set bp_end [expr {$bp_start+[lindex $bp_span 2]}]
            for {set bp_at $bp_start} {$bp_at < $bp_end} {incr bp_at 256} {
                set bp_count [expr {($bp_end-$bp_at)/4}]
                if {$bp_count > 64} {set bp_count 64}
                set bp_words [read_memory $bp_at 32 $bp_count]
                if {[llength $bp_words] != $bp_count} {error {Incomplete resource chunk}}
                append bp_payload [format "BACKPRESSURE_%s_%d_%08X=%s\n" $bp_label $bp_pass $bp_at $bp_words]
            }
        }
    }
    append bp_payload "BACKPRESSURE_REGISTERS_AFTER=[get_reg -force {pc msp psp control xPSR basepri primask faultmask}]\n"
    append bp_payload [format "BACKPRESSURE_HALTED_AFTER=%08X\n" [lindex [read_memory 0xE000EDF0 32 1] 0]]
} bp_failure]
set bp_cleanup ""
if {$bp_owned} {
    if {[catch {rbp $bp_pc} bp_error]} {append bp_cleanup "rbp:$bp_error;"}
    if {[catch {
        set bp_end_comparators [bp_read32 0xE0002008 6]
        foreach bp_word $bp_end_comparators {if {$bp_word != 0} {error {Comparator not removed}}}
        if {[llength $bp_end_comparators] != 6} {error {Incomplete cleanup comparator read}}
        mww 0xE0002000 [expr {($bp_fpb & 1) | 2}]
        if {([lindex [read_memory 0xE0002000 32 1] 0] & 1) != ($bp_fpb & 1)} {error {FPB enable restore failed}}
    } bp_error]} {append bp_cleanup "fpb:$bp_error;"}
    if {[catch {
        mww 0xE0042008 $bp_prior
        if {[lindex [read_memory 0xE0042008 32 1] 0] != $bp_prior} {error {Freeze restore failed}}
    } bp_error]} {append bp_cleanup "freeze:$bp_error;"}
    if {[catch {
        if {([lindex [read_memory 0xE000EDF0 32 1] 0] & 0x20000) != 0} {resume}
    } bp_error]} {append bp_cleanup "resume:$bp_error;"}
    if {[catch {
        if {([lindex [read_memory 0xE000EDF0 32 1] 0] & 0x20000) != 0} {error {CPU remains halted}}
    } bp_error]} {append bp_cleanup "running:$bp_error;"}
}
if {$bp_ok} {append bp_payload "BACKPRESSURE_STATUS=failed\nBACKPRESSURE_ERROR=[string map [list "\n" " " "\r" " "] $bp_failure]\n"} else {
    append bp_payload "BACKPRESSURE_STATUS=ok\n"
}
if {$bp_owned && $bp_cleanup == ""} {append bp_payload "BACKPRESSURE_CLEANUP=restored-resumed\n"} else {
    append bp_payload "BACKPRESSURE_CLEANUP=unverified\nBACKPRESSURE_CLEANUP_ERROR=$bp_cleanup\n"
}
set bp_payload
'''
    if event.preserves_guard(plan):
        marker = '    wait_halt 10000\n'
        require(script.count(marker) == 1, 'unique pre-capture guard observation point required')
        script = script.replace(marker, r'''
    set bp_guard_before [bp_read32 0x2001D800 8]
    set bp_guard_repeat [bp_read32 0x2001D800 8]
    if {[llength $bp_guard_before] != 8 || [llength $bp_guard_repeat] != 8 ||
        $bp_guard_before ne $bp_guard_repeat} {error {Unstable/incomplete pre-capture guard baseline}}
    append bp_payload "BACKPRESSURE_GUARD_BEFORE=$bp_guard_before\n"
    append bp_payload "BACKPRESSURE_GUARD_REPEAT=$bp_guard_repeat\n"
''' + marker)
    if arm_gate is not None:
        require(set(arm_gate) == {'path', 'token'}, 'fixed stimulus gate fields required')
        path = Path(arm_gate['path']).resolve()
        require(path.is_relative_to(Path(__file__).resolve().parents[2]/'runs')
                and path.name == ('debug-tx-pause.armed' if pause_tx else 'debug-backpressure.armed')
                and not any(c in path.as_posix() for c in '{}\n\r\x00'), 'gate must be a fixed owned run artifact')
        token = arm_gate['token']
        require(type(token) is str and re.fullmatch('[0-9a-f]{32}', token), 'fixed gate token required')
        comparator = (pc & 0x1ffffffc) | 1 | (0x80000000 if pc & 2 else 0x40000000)
        gate_script = '''
    set bp_expected 0x%08x
    set bp_matches 0
    if {[llength $bp_armed] != 6} {error {Incomplete armed gate comparator read}}
    foreach bp_word $bp_armed {
        if {$bp_word == $bp_expected} {incr bp_matches} elseif {$bp_word != 0} {error {Unowned armed gate comparator}}
    }
    if {$bp_matches != 1 || ([lindex [read_memory 0xE0002000 32 1] 0] & 1) == 0} {error {Gate breakpoint not armed}}
    set bp_gate [open {%s} {WRONLY CREAT EXCL}]
    puts $bp_gate {%s|%s}
    close $bp_gate
    append bp_payload "BACKPRESSURE_STIMULUS_ARMED=%s\\n"
''' % (comparator, path.as_posix(), 'debug-tx-pause-v1' if pause_tx else 'debug-unknown-pressure-v1', token, token)
        marker = '    wait_halt 10000\n'
        require(script.count(marker) == 1, 'unique fixed gate insertion point required')
        script = script.replace(marker, gate_script + marker)
    if pause_tx:
        # Only EXTI0 (IRQ6) is masked. USART2 (IRQ38), SysTick, priorities and
        # pending bits remain untouched; cleanup owns only the one W1S bit.
        script = script.replace('set bp_owned 0\n',
            'set bp_owned 0\nset bp_pause_owned 0\nset bp_pause_restored 1\n', 1)
        marker = '    set bp_gate [open '
        at = script.index(marker)
        script = script[:at] + r'''
    set bp_irq_original [bp_read32 0xE000E100 2]
    if {[llength $bp_irq_original] != 2 ||
        ([lindex $bp_irq_original 0] & 0x40) == 0 ||
        ([lindex $bp_irq_original 1] & 0x40) == 0} {error {EXTI0/USART2 not enabled; pause ownership refused}}
    append bp_payload "BACKPRESSURE_IRQ_ORIGINAL=$bp_irq_original\n"
    set bp_pause_receipt [open {%s} {WRONLY CREAT EXCL}]
    puts $bp_pause_receipt [format {debug-tx-pause-v1|%s|%%08X|%%08X|%%08X} [lindex $bp_irq_original 0] [lindex $bp_irq_original 1] $bp_fpb]
    close $bp_pause_receipt
    set bp_pause_owned 1
    set bp_pause_restored 0
    mww 0xE000E180 0x40
    set bp_irq_paused [bp_read32 0xE000E100 2]
    if {[llength $bp_irq_paused] != 2 ||
        [lindex $bp_irq_paused 0] != ([lindex $bp_irq_original 0] & ~0x40) ||
        [lindex $bp_irq_paused 1] != [lindex $bp_irq_original 1]} {error {TX pause readback differs}}
    append bp_payload "BACKPRESSURE_IRQ_PAUSED=$bp_irq_paused\n"
''' % (Path(arm_gate['path']).resolve().with_suffix('.owned').as_posix(), arm_gate['token']) + script[at:]
        for marker, label in (
                ('    for {set bp_pass 1}', 'IRQ_CAPTURED'),
                ('} bp_failure]\n', 'IRQ_CAPTURED_AFTER')):
            require(script.count(marker) == 1, 'unique halted IRQ observation point required')
            check = r'''
    set bp_irq_check [bp_read32 0xE000E100 2]
    if {$bp_irq_check ne $bp_irq_paused} {error {TX availability changed during capture}}
    append bp_payload "BACKPRESSURE_%s=$bp_irq_check\n"
''' % label
            script = script.replace(marker, check + marker)
        marker = '    if {[catch {\n        mww 0xE0042008 $bp_prior'
        require(script.count(marker) == 1, 'unique pre-resume cleanup required')
        script = script.replace(marker, r'''
    if {$bp_pause_owned} {
        if {[catch {
            mww 0xE000E100 0x40
            set bp_irq_restored [bp_read32 0xE000E100 2]
            if {[llength $bp_irq_restored] != 2 ||
                [lindex $bp_irq_restored 0] != [lindex $bp_irq_original 0] ||
                [lindex $bp_irq_restored 1] != [lindex $bp_irq_original 1]} {error {TX availability restore failed}}
            append bp_payload "BACKPRESSURE_IRQ_RESTORED=$bp_irq_restored\n"
            set bp_pause_restored 1
        } bp_error]} {append bp_cleanup "irq:$bp_error;"}
    }
''' + marker)
        marker = '        if {([lindex [read_memory 0xE000EDF0 32 1] 0] & 0x20000) != 0} {resume}'
        require(script.count(marker) == 1, 'unique owned resume required')
        script = script.replace(marker,
            '        if {!$bp_pause_restored} {error {TX availability not restored; resume refused}}\n' + marker)
    return script


def parse(text, plan, arm_gate=None, *, pause_tx=False):
    require(type(pause_tx) is bool and (not pause_tx or (arm_gate is not None
            and plan['elf_sha256'] in TX_PAUSE_IMAGES and plan['profile'] == 'debug')),
            'invalid TX availability capture mode')
    require(type(text) is str and len(text) <= 262144 and '\x1a' not in text, 'invalid event transcript')
    lines = text.splitlines()
    def single(label):
        rows = [line.split('=', 1)[1] for line in lines if line.startswith('BACKPRESSURE_'+label+'=')]
        require(len(rows) == 1, 'missing/duplicate event marker: '+label)
        return rows[0]
    guard_reference = None
    if event.preserves_guard(plan):
        before = [number(word) for word in single('GUARD_BEFORE').split()]
        repeat = [number(word) for word in single('GUARD_REPEAT').split()]
        require(len(before) == len(repeat) == 8 and before == repeat, 'pre-capture guard baseline differs')
        guard_reference = struct.pack('<8I', *before)
        labels = ('FPB_ARMED', 'GUARD_BEFORE', 'GUARD_REPEAT', 'STIMULUS_ARMED' if arm_gate is not None else 'HIT')
        positions = [lines.index('BACKPRESSURE_'+label+'='+single(label)) for label in labels]
        require(positions == sorted(positions), 'pre-capture guard baseline reordered')
    if arm_gate is not None:
        require(single('STIMULUS_ARMED') == arm_gate['token'], 'stimulus gate receipt differs')
    else:
        require(not any(line.startswith('BACKPRESSURE_STIMULUS_ARMED=') for line in lines),
                'unexpected gated stimulus in legacy capture')
    if pause_tx:
        irq = {}
        for label in ('IRQ_ORIGINAL', 'IRQ_PAUSED', 'IRQ_CAPTURED', 'IRQ_CAPTURED_AFTER', 'IRQ_RESTORED'):
            words = [number(token) for token in single(label).split()]
            require(len(words) == 2, 'complete fixed IRQ enable banks required')
            irq[label] = words
        before, paused, restored = [irq[k] for k in ('IRQ_ORIGINAL', 'IRQ_PAUSED', 'IRQ_RESTORED')]
        require(before[0] & 0x40 and before[1] & 0x40
                and paused == [before[0] & ~0x40, before[1]] and restored == before,
                'TX availability ownership/readback/restore differs')
        require(irq['IRQ_CAPTURED'] == irq['IRQ_CAPTURED_AFTER'] == paused,
                'TX availability changed while halted')
        positions = [lines.index('BACKPRESSURE_'+label+'='+single(label)) for label in
                     ('FPB_ARMED', 'IRQ_ORIGINAL', 'IRQ_PAUSED', 'STIMULUS_ARMED', 'HIT',
                      'IRQ_CAPTURED', 'HALTED_AFTER', 'IRQ_CAPTURED_AFTER', 'IRQ_RESTORED', 'STATUS', 'CLEANUP')]
        require(positions == sorted(positions), 'TX availability phase reordered')
    require(single('STATUS') == 'ok' and single('CLEANUP') == 'restored-resumed',
            'resource capture/restore failed')
    require(not any('ERROR=' in line for line in lines), 'event transaction reported error')
    def hexword(label):
        value = single(label)
        require(re.fullmatch('[0-9A-F]{8}', value), 'invalid fixed hex word')
        return int(value, 16)
    require(not hexword('BEFORE') & 0x20000 and hexword('HIT') & 0x20000
            and hexword('HALTED_AFTER') & 0x20000 and hexword('DFSR') & 2,
            'running-to-breakpoint-to-halted transition missing')
    pc = plan['trigger']['breakpoint_pc']
    comparator = (pc & 0x1ffffffc) | 1 | (0x80000000 if pc & 2 else 0x40000000)
    armed = [number(token) for token in single('FPB_ARMED').split()]
    require(len(armed) == 6 and armed.count(comparator) == 1 and armed.count(0) == 5,
            'unique hardware comparator not established')
    registers = None
    for label in ('REGISTERS', 'REGISTERS_AFTER'):
        tokens = single(label).split()
        require(len(tokens) == 16 and len(set(tokens[::2])) == 8 and set(tokens[::2]) == set(REGISTERS),
                'fixed register set missing/duplicated')
        values = {('xpsr' if key == 'xPSR' else key): number(value) for key, value in zip(tokens[::2], tokens[1::2])}
        require(registers is None or values == registers, 'registers changed while halted')
        registers = values
    mmio = [number(token) for token in single('MMIO').split()]
    require(len(mmio) == 3, 'fixed exception status set required')
    registers.update({name: value for (name, _), value in zip(MMIO, mmio)})
    chunks = [line for line in lines if re.match(r'^BACKPRESSURE_[a-z_]+_[12]_', line)]
    expected = [(r['name'], p, r['address']+off, min(256, r['bytes']-off)//4)
                for p in (1, 2) for r in plan['spans'] for off in range(0, r['bytes'], 256)]
    require(len(chunks) == len(expected), 'missing/extra event chunks')
    memory = {1: {}, 2: {}}
    for line, (name, p, address, count) in zip(chunks, expected):
        prefix = 'BACKPRESSURE_%s_%d_%08X=' % (name, p, address)
        require(line.startswith(prefix), 'event chunk reordered/outside fixed plan')
        words = [number(token) for token in line[len(prefix):].split()]
        require(len(words) == count, 'incomplete/extra event words')
        memory[p].setdefault(name, bytearray()).extend(struct.pack('<%dI' % count, *words))
    known = {'BACKPRESSURE_'+name for name in ('BEFORE', 'HIT', 'DFSR', 'HALTED_AFTER', 'FPB_ARMED',
        'REGISTERS', 'REGISTERS_AFTER', 'MMIO', 'STATUS', 'CLEANUP')}
    if event.preserves_guard(plan):
        known.update(('BACKPRESSURE_GUARD_BEFORE', 'BACKPRESSURE_GUARD_REPEAT'))
    if arm_gate is not None:
        known.add('BACKPRESSURE_STIMULUS_ARMED')
    if pause_tx:
        known.update('BACKPRESSURE_'+k for k in
                     ('IRQ_ORIGINAL', 'IRQ_PAUSED', 'IRQ_CAPTURED', 'IRQ_CAPTURED_AFTER', 'IRQ_RESTORED'))
    require(all(line.split('=', 1)[0] in known or line in chunks for line in lines), 'unknown event record')
    snapshots = [{name: bytes(raw) for name, raw in memory[p].items()} for p in (1, 2)]
    decoded = event.decode(plan, *snapshots, registers, guard_reference=guard_reference)
    if guard_reference is not None:
        decoded['guard_observation'] = dict(reference_hex=guard_reference.hex(), reads_before_capture=2,
            preserved_during_capture=True, initialization_verified=False, hardware_verified=False)
    if pause_tx:
        decoded['tx_availability'] = dict(protocol='debug-tx-pause-v1', irq=6,
            enable_banks_before=before, enable_banks_paused=paused, enable_banks_restored=restored,
            performance_sample=False, hardware_verified=False)
    # Content is still offline until the owning formal backend associates this
    # transcript with its actual current transport and completed load process.
    return decoded, snapshots, registers
