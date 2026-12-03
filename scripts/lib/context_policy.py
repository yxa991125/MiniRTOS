"""Independent validation of the F411 boot-policy mutation transcript."""
from timing_calibration import require

ADDRESSES = (0xE000ED18,0xE000ED19,0xE000ED1A,0xE000ED20,0xE000ED1F,0xE000ED23,0xE000ED22,
             0xE000ED0C,0xE000ED24,0xE000ED24,0xE000ED24,0xE000ED14,0xE000ED14,0xE000ED14,
             0xE000EDFC,0xE000E100,0xE000E104,0xE000E406,0xE000ED18,0xE000E104)
REASONS = (1,1,1,1,1,1,1,1,2,2,2,2,2,2,2,2,2,1,1,2)


def validate(raw):
    require(type(raw) is list and len(raw) == 129 and all(type(w) is int and 0 <= w < 2**32 for w in raw),
            'complete fixed policy transcript required')
    require(raw[:9] == [2,0x43584950,1,18,2,1,3,(1<<28)|(1<<26),0], 'policy transcript header/count/stimulus mismatch')
    rows = [raw[9+i*6:15+i*6] for i in range(20)]
    for index,(row,address,reason) in enumerate(zip(rows,ADDRESSES,REASONS)):
        number,at,original,changed,error,restored = row
        require(number == index and at == address and error == reason and restored == original,
                'policy identity/address/reason/restore mismatch')
        if index < 7:
            require(original == (0,0,0,0,0x10,0xF0,0xF0)[index] and changed == original ^ 0x20,
                    'effective four-bit core priority stimulus')
        elif index == 7:
            require(original & 0xFFFF0700 == 0xFA050000 and changed == original | 0x100, 'actual PRIGROUP stimulus')
        elif index < 11:
            require(original & (7<<16) == 7<<16 and original & 0x7FFF == 0
                    and changed == original & ~(1<<(16+index-8)), 'real fault-enable stimulus')
        elif index < 14:
            expected = (original & ~(1<<9),original|1,original|2)[index-11]
            require(original & 0x203 == 0x200 and changed == expected, 'real CCR stimulus')
        elif index == 14:
            require(original & (15<<16) == 0 and changed == original | (1<<16),
                    'DebugMonitor must be physically enabled and then restored')
        elif index == 15:
            require(original == 1<<6 and changed == 0, 'missing required EXTI0 enable stimulus')
        elif index in (16,19):
            require(original == 1<<6 and changed == (1<<6)|(1<<8), 'extra unapproved NVIC IRQ stimulus')
        elif index == 17:
            require(original == 0x20 and changed == 0x60, 'real EXTI0 priority stimulus')
        else:
            require(original == 0 and changed == 0x20, 'late core-priority stimulus')
    require(len({r[2] for r in rows[8:11]}) == 1 and len({r[2] for r in rows[11:14]}) == 1,
            'same-register original state drifted between mutations')
    return dict(native_preparation_rejections=18,native_late_readonly_rejections=2,
                debug_monitor_enable_verified=True,implemented_priority_bits=4,nvic_banks=3,
                actual_nested_irq_verified=False)
