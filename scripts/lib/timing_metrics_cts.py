"""Fixed running-CPU CTS transaction for the current measurement image.

No transport, CLI, halt, core-register access or performance acceptance lives
here. The formal collector must own the endpoint, full Flash verification,
capture epoch, finite hold, serial gate and eventual ordinary-image recovery.
"""
from pathlib import Path
import re

import reference_cts as c
import reference_cts_transaction as old

ROOT = Path(__file__).resolve().parents[2]
IMAGE = '39FBFD003461936A15B123B401E0A8C7E120E5277E44C8B766A34A05D664491E'
PUBLICATION_IMAGE = '11B8353D999BCD42BB4F80B31868F55D39057121F92D400607C8D31A026F61C5'
STARTUP_IMAGE = 'FE45FE19E23F9EF962E53F6028B0DB9C295AC624974F7D342CE0043847094C3E'
IMAGES = (IMAGE, PUBLICATION_IMAGE, STARTUP_IMAGE)
# Separate admission: the ordinary metrics backend must not inherit this
# image's native LSE ABI or its different ordinary restoration receipt.
IRQ_IMAGE = 'A71087A368F8D4726F67D80E36ECBBB24A35D1ED2AB6C26CA47392D31386796F'
WITNESS_IRQ_IMAGE = '0F14A29F947A98B928C88DA33AE3BF1A8631C541F5BB6CFB204F6ECCB9354FD0'
DEFERRED_IRQ_IMAGE = '4925AFF66A2303252CE0B8DBD73A9245AAC8C9092DA1A5332B9FB22A1FAF5DD7'
FASTPATH_IRQ_IMAGE = 'F20F66ED177E066EBC03543A5D55B282C6461D7E7E862E3A3E57D7CE6DD165C5'
SVC_NESTED_IRQ_IMAGE = '0D0FE4E3E29BD412FE2922C3960365B1E6AB90F6004BEFBA976C7E4C48815886'
FRAME_LOOKUP_IRQ_IMAGE = '6AAA45F0DB7A32132D54EBEA360B7A794FF34062A606758CCE473E548E2ACF77'
CLOCK_FIXED_IRQ_IMAGE = '01CD4C0416BBC593504B063EDF85B202E24BF33E3B2D44CEBEC251DDA2109871'
SERIAL_WINDOW_IRQ_IMAGE = 'CD52CC5277AEE25647634F1923460095348158CEEFAD66A82C4DF2EE11180CAB'
ROUTE1_SERIAL_WINDOW_IRQ_IMAGE = '71F52ACA178E8FF3D1E3480F45883C3FC7F00E13CB60D8C52BC71CF3A4647E4E'
IRQ_IMAGES = (IRQ_IMAGE, WITNESS_IRQ_IMAGE, DEFERRED_IRQ_IMAGE, FASTPATH_IRQ_IMAGE, SVC_NESTED_IRQ_IMAGE, FRAME_LOOKUP_IRQ_IMAGE, CLOCK_FIXED_IRQ_IMAGE, SERIAL_WINDOW_IRQ_IMAGE, ROUTE1_SERIAL_WINDOW_IRQ_IMAGE)
PROTOCOL = 'metrics-running-cts-v1'


def query_script():
    # Read-only wire format shared with the old transaction, not its halted
    # channel sampler, image admission, arm/finish or ownership journal.
    return old.query_script()


def parse_query(text):
    c.require(type(text) is str and len(text) < 4096, 'bounded CTS query required')
    labels = [*('CTS_DEBUG_'+n for n in old.DEBUG), 'CTS_COMPARATORS',
              *('CTS_QUERY_'+n for n in old.REGISTERS)]
    lines = text.splitlines()
    c.require(len(lines) == len(labels)+2 and lines[0] == 'CTS_QUERY_BEGIN'
              and lines[-1] == 'CTS_QUERY_END', 'complete ordered CTS query required')
    values = {}
    for label, line in zip(labels, lines[1:-1]):
        c.require(line.startswith(label+'='), 'missing/duplicate/reordered CTS query')
        words = line[len(label)+1:].split(' ')
        c.require(len(words) == (6 if label == 'CTS_COMPARATORS' else 1), 'CTS query width differs')
        values[label] = [old.number(word) for word in words]
    result = dict(registers={n: values['CTS_QUERY_'+n][0] for n in old.REGISTERS},
                  debug={n: values['CTS_DEBUG_'+n][0] for n in old.DEBUG},
                  comparators=values['CTS_COMPARATORS'])
    validate_query(result)
    return result


def validate_query(query):
    c.require(type(query) is dict and set(query) == {'registers', 'debug', 'comparators'}, 'complete CTS query required')
    registers, debug = query['registers'], query['debug']
    c.require(type(registers) is dict and set(registers) == set(old.REGISTERS)
              and type(debug) is dict and set(debug) == set(old.DEBUG), 'fixed register set required')
    for value in (*registers.values(), *debug.values()):
        c.word(value)
    c.require(all(registers[n] & mask == 0 for n, mask in c.MASKS.items()), 'CTS fields already owned')
    c.require(registers['otyper'] & 1 == 0 and registers['lckr'] == 0
              and all(registers[n] & 1 == 0 for n in ('exti_imr', 'exti_emr', 'exti_rtsr', 'exti_ftsr')),
              'PA0 type/lock/EXTI conflict')
    c.require(registers['cr1'] & ~(1 << 7) == 0x202c and registers['cr2'] == 0
              and registers['cr3'] in (0, 1) and registers['sr'] & (c.CTS_FLAG | 15) == 0,
              'CTS requires ordinary asynchronous USART without errors')
    c.require(debug['dhcsr'] & ((1 << 17) | (1 << 19) | (1 << 25)) == 0
              and debug['freeze'] == debug['cfsr'] == debug['hfsr'] == 0,
              'halt/reset/lockup/freeze/fault present')
    c.require(debug['fpb'] in (0x260, 0x261) and type(query['comparators']) is list
              and len(query['comparators']) == 6
              and all(type(v) is int and v == 0 for v in query['comparators']), 'foreign breakpoint state')


def owner_text(query, token, image):
    validate_query(query)
    c.require(image in (*IMAGES, *IRQ_IMAGES) and type(token) is str and re.fullmatch('[0-9a-f]{32}', token),
              'exact measurement Release and owner required')
    words = [query['registers'][n] for n in old.REGISTERS]+[query['debug'][n] for n in old.DEBUG]
    return PROTOCOL+'|'+image+'|'+token+'|'+'|'.join('%08X' % v for v in words)


def _prelude(query, token, path, image):
    text = owner_text(query, token, image)
    path = Path(path).resolve()
    c.require(path.is_relative_to(ROOT/'runs') and path.name == 'metrics-cts.owned'
              and not any(ch in path.as_posix() for ch in '{}\r\n\x00'), 'fixed CTS owner path required')
    original = query['registers']
    target = {n: (original[n] & ~mask) | c.BITS[n] for n, mask in c.MASKS.items()}
    lines = [old.PRELUDE, 'set live_owner {%s}' % path.as_posix(), 'set live_text {%s}' % text]
    for name, table in (('live_original', original), ('live_target', target), ('live_addresses', old.REGISTERS)):
        lines.append('array set %s {%s}' % (name, ' '.join('%s 0x%08X' % item for item in table.items())))
    lines.append('set live_fpb 0x%08X' % query['debug']['fpb'])
    return '\n'.join(lines)+r'''
proc live_journal {} {
    global live_owner live_text
    set file [open $live_owner r]
    set text [read $file [expr {[string length $live_text]+2}]]
    close $file
    if {$text ne "$live_text\n"} {error {CTS ownership journal differs}}
}
proc live_check {} {
    global live_fpb live_original live_target live_addresses
    if {[cts_word 0xE000EDF0] & 0x020A0000} {error {CPU halt/reset/lockup}}
    foreach address {0xE0042008 0xE000ED28 0xE000ED2C} {
        if {[cts_word $address] != 0} {error {Freeze/fault present}}
    }
    if {[cts_word 0xE0002000] != $live_fpb} {error {Foreign breakpoint state}}
    foreach word [cts_read 0xE0002008 6] {
        if {$word != 0} {error {Foreign breakpoint state}}
    }
    foreach name {moder pupdr afrl cr3} {
        set value [cts_word $live_addresses($name)]
        if {$value != $live_original($name) && $value != $live_target($name)} {error {Foreign CTS configuration}}
    }
    foreach name {otyper lckr exti_imr exti_emr exti_rtsr exti_ftsr cr2} {
        if {[cts_word $live_addresses($name)] != $live_original($name)} {error {Foreign GPIO/USART owner}}
    }
    if {([cts_word 0x4000440C] & ~0x80) != 0x202C || ([cts_word 0x40004400] & 15) != 0} {
        error {USART mode/error changed}
    }
}
proc live_write {name value} {
    global live_addresses
    live_journal
    live_check
    mww $live_addresses($name) $value
}
proc live_restore {} {
    global live_original live_addresses
    # Disable CTS before returning PA0; preserve all other rc_w0 status bits.
    foreach name {cr3 sr moder pupdr afrl} {
        if {$name eq {sr}} {set value 0x160} else {set value $live_original($name)}
        live_write $name $value
    }
    live_check
    foreach name {moder pupdr afrl cr3} {
        if {[cts_word $live_addresses($name)] != $live_original($name)} {error {CTS restoration mismatch}}
    }
    if {[cts_word 0x40004400] & 0x200} {error {CTS status not cleared}}
}
'''


def arm_script(query, token, path, image=IMAGE):
    return _prelude(query, token, path, image)+r'''
live_check
# Before ownership, partial/target state can only belong to someone else.
foreach name {moder pupdr afrl cr3} {
    if {[cts_word $live_addresses($name)] != $live_original($name)} {error {CTS fields changed before arm}}
}
if {[cts_word 0x40004400] & 0x200} {error {CTS status changed before arm}}
set file [open $live_owner {WRONLY CREAT EXCL}]
puts $file $live_text
flush $file
close $file
if {[catch {
    foreach name {pupdr afrl moder cr3} {live_write $name $live_target($name)}
    live_check
    foreach name {moder pupdr afrl cr3} {
        if {[cts_word $live_addresses($name)] != $live_target($name)} {error {CTS arm mismatch}}
    }
    if {([cts_word 0x40020010] & 1) != 1} {error {CTS pin is not high}}
} message]} {
    if {[catch {live_restore} cleanup]} {error "$message; cleanup unverified: $cleanup"}
    error "$message; owned CTS fields restored"
}
set live_receipt "METRICS_CTS_ARMED|$live_text"
'''


def restore_script(query, token, path, image=IMAGE):
    return _prelude(query, token, path, image)+r'''
live_journal
live_restore
set live_receipt "METRICS_CTS_RESTORED|$live_text"
'''


def validate_receipt(text, query, token, phase, image=IMAGE):
    c.require(phase in ('armed', 'restored'), 'fixed CTS receipt phase required')
    expected = 'METRICS_CTS_'+phase.upper()+'|'+owner_text(query, token, image)
    c.require(type(text) is str and text.splitlines() == [expected], 'missing/duplicate/foreign CTS receipt')
    return dict(protocol=PROTOCOL, phase=phase, token=token, firmware_sha256=image,
                cpu_halt_requested=False, freeze_write_requested=False,
                timing_performance_accepted=False)
