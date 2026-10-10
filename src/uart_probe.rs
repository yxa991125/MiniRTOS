//! Standalone UART probe mode.
//!
//! This mode intentionally avoids RTOS/kernel modules. It is used to verify
//! "firmware is running + board UART route + basic LED" before debugging the
//! full default application.

#[cfg(board_f103)]
mod f103 {
    use stm32f1::stm32f103 as _;

    const RCC_BASE: usize = 0x4002_1000;
    const RCC_APB2ENR: *mut u32 = (RCC_BASE + 0x18) as *mut u32;
    const RCC_APB1ENR: *mut u32 = (RCC_BASE + 0x1C) as *mut u32;
    const AFIO_MAPR: *mut u32 = 0x4001_0004 as *mut u32;

    const GPIOA_CRL: *mut u32 = 0x4001_0800 as *mut u32;
    const GPIOA_CRH: *mut u32 = 0x4001_0804 as *mut u32;
    const GPIOA_BSRR: *mut u32 = 0x4001_0810 as *mut u32;
    const GPIOA_BRR: *mut u32 = 0x4001_0814 as *mut u32;
    const GPIOB_CRH: *mut u32 = 0x4001_0C04 as *mut u32;
    const GPIOC_CRH: *mut u32 = 0x4001_1004 as *mut u32;
    const GPIOC_BSRR: *mut u32 = 0x4001_1010 as *mut u32;
    const GPIOC_BRR: *mut u32 = 0x4001_1014 as *mut u32;

    const USART1_BASE: usize = 0x4001_3800;
    const USART2_BASE: usize = 0x4000_4400;
    const USART3_BASE: usize = 0x4000_4800;

    const USART_SR_OFFSET: usize = 0x00;
    const USART_DR_OFFSET: usize = 0x04;
    const USART_BRR_OFFSET: usize = 0x08;
    const USART_CR1_OFFSET: usize = 0x0C;
    const USART_CR2_OFFSET: usize = 0x10;
    const USART_CR3_OFFSET: usize = 0x14;

    const SR_RXNE: u32 = 1 << 5;
    const SR_TXE: u32 = 1 << 7;
    const SR_TC: u32 = 1 << 6;
    const CR1_RE: u32 = 1 << 2;
    const CR1_TE: u32 = 1 << 3;
    const CR1_UE: u32 = 1 << 13;

    const LED_PC13: u32 = 13;
    const LED_PA1: u32 = 1;
    const BRR_115200_AT_8MHZ: u32 = 0x45;

    #[inline]
    fn usart_sr(base: usize) -> *const u32 {
        (base + USART_SR_OFFSET) as *const u32
    }

    #[inline]
    fn usart_dr(base: usize) -> *mut u32 {
        (base + USART_DR_OFFSET) as *mut u32
    }

    #[inline]
    fn usart_brr(base: usize) -> *mut u32 {
        (base + USART_BRR_OFFSET) as *mut u32
    }

    #[inline]
    fn usart_cr1(base: usize) -> *mut u32 {
        (base + USART_CR1_OFFSET) as *mut u32
    }

    #[inline]
    fn usart_cr2(base: usize) -> *mut u32 {
        (base + USART_CR2_OFFSET) as *mut u32
    }

    #[inline]
    fn usart_cr3(base: usize) -> *mut u32 {
        (base + USART_CR3_OFFSET) as *mut u32
    }

    #[inline]
    fn write_uart_all(bytes: &[u8]) {
        for base in [USART1_BASE, USART2_BASE, USART3_BASE] {
            write_uart(base, bytes);
        }
    }

    #[inline]
    fn write_uart(base: usize, bytes: &[u8]) {
        unsafe {
            for &b in bytes {
                let mut guard = 200_000u32;
                while usart_sr(base).read_volatile() & SR_TXE == 0 {
                    if guard == 0 {
                        break;
                    }
                    guard = guard.saturating_sub(1);
                }
                if guard == 0 {
                    break;
                }
                usart_dr(base).write_volatile(b as u32);
            }

            let mut guard = 200_000u32;
            while usart_sr(base).read_volatile() & SR_TC == 0 {
                if guard == 0 {
                    break;
                }
                guard = guard.saturating_sub(1);
            }
        }
    }

    #[inline]
    fn read_uart(base: usize) -> Option<u8> {
        unsafe {
            if usart_sr(base).read_volatile() & SR_RXNE == 0 {
                None
            } else {
                Some(usart_dr(base).read_volatile() as u8)
            }
        }
    }

    #[inline]
    fn toggle_led() {
        static mut PC13_ON: bool = false;
        static mut PA1_ON: bool = false;

        unsafe {
            PC13_ON = !PC13_ON;
            if PC13_ON {
                GPIOC_BRR.write_volatile(1 << LED_PC13);
            } else {
                GPIOC_BSRR.write_volatile(1 << LED_PC13);
            }

            PA1_ON = !PA1_ON;
            if PA1_ON {
                GPIOA_BSRR.write_volatile(1 << LED_PA1);
            } else {
                GPIOA_BRR.write_volatile(1 << LED_PA1);
            }
        }
    }

    fn init_board() {
        const APB2_AFIOEN: u32 = 1 << 0;
        const APB2_IOPAEN: u32 = 1 << 2;
        const APB2_IOPBEN: u32 = 1 << 3;
        const APB2_IOPCEN: u32 = 1 << 4;
        const APB2_USART1EN: u32 = 1 << 14;
        const APB1_USART2EN: u32 = 1 << 17;
        const APB1_USART3EN: u32 = 1 << 18;

        unsafe {
            RCC_APB2ENR.write_volatile(
                RCC_APB2ENR.read_volatile()
                    | APB2_AFIOEN
                    | APB2_IOPAEN
                    | APB2_IOPBEN
                    | APB2_IOPCEN
                    | APB2_USART1EN,
            );
            RCC_APB1ENR.write_volatile(RCC_APB1ENR.read_volatile() | APB1_USART2EN | APB1_USART3EN);

            let mut mapr = AFIO_MAPR.read_volatile();
            mapr &= !((1 << 2) | (1 << 3) | (0b11 << 4));
            AFIO_MAPR.write_volatile(mapr);

            let mut a_crl = GPIOA_CRL.read_volatile();
            a_crl &= !((0x0F << 8) | (0x0F << 12) | (0x0F << 4));
            a_crl |= (0x0B << 8) | (0x04 << 12) | (0x02 << 4);
            GPIOA_CRL.write_volatile(a_crl);

            let mut a_crh = GPIOA_CRH.read_volatile();
            a_crh &= !((0x0F << 4) | (0x0F << 8));
            a_crh |= (0x0B << 4) | (0x04 << 8);
            GPIOA_CRH.write_volatile(a_crh);

            let mut b_crh = GPIOB_CRH.read_volatile();
            b_crh &= !((0x0F << 8) | (0x0F << 12));
            b_crh |= (0x0B << 8) | (0x04 << 12);
            GPIOB_CRH.write_volatile(b_crh);

            let mut c_crh = GPIOC_CRH.read_volatile();
            c_crh &= !(0x0F << 20);
            c_crh |= 0x02 << 20;
            GPIOC_CRH.write_volatile(c_crh);

            GPIOC_BSRR.write_volatile(1 << LED_PC13);
            GPIOA_BRR.write_volatile(1 << LED_PA1);
        }
    }

    fn init_uart(base: usize) {
        unsafe {
            usart_cr2(base).write_volatile(0);
            usart_cr3(base).write_volatile(0);
            usart_brr(base).write_volatile(BRR_115200_AT_8MHZ);
            usart_cr1(base).write_volatile(CR1_UE | CR1_TE | CR1_RE);
        }
    }

    pub fn run() -> ! {
        init_board();
        init_uart(USART1_BASE);
        init_uart(USART2_BASE);
        init_uart(USART3_BASE);

        write_uart_all(b"boot ok (F103 uart-probe)\r\n");
        write_uart_all(b"routes: USART1(PA9/PA10), USART2(PA2/PA3), USART3(PB10/PB11)\r\n");

        let mut line_buf = [0u8; 128];
        let mut line_len = 0usize;
        let mut hb = 0u32;
        let mut blink = 0u32;

        loop {
            for base in [USART1_BASE, USART2_BASE, USART3_BASE] {
                while let Some(byte) = read_uart(base) {
                    match byte {
                        b'\r' | b'\n' => {
                            if line_len != 0 {
                                write_uart_all(b"rx: ");
                                write_uart_all(&line_buf[..line_len]);
                                write_uart_all(b"\r\n");
                                line_len = 0;
                            }
                        }
                        _ => {
                            if line_len < line_buf.len() {
                                line_buf[line_len] = byte;
                                line_len += 1;
                            } else {
                                write_uart_all(b"rx: [line overflow]\r\n");
                                line_len = 0;
                            }
                        }
                    }
                }
            }

            hb = hb.wrapping_add(1);
            if hb >= 200_000 {
                hb = 0;
                write_uart_all(b"uart probe heartbeat\r\n");
            }

            blink = blink.wrapping_add(1);
            if blink >= 100_000 {
                blink = 0;
                toggle_led();
            }
        }
    }
}

#[cfg(feature = "board-f303vct6-generic")]
mod f303 {
    use cortex_m::asm;
    use stm32f3xx_hal::pac as _;

    const RCC_BASE: usize = 0x4002_1000;
    const RCC_AHBENR: *mut u32 = (RCC_BASE + 0x14) as *mut u32;
    const RCC_APB2ENR: *mut u32 = (RCC_BASE + 0x18) as *mut u32;

    const GPIOC_BASE: usize = 0x4800_0800;
    const GPIOE_BASE: usize = 0x4800_1000;

    const GPIO_MODER_OFFSET: usize = 0x00;
    const GPIO_OSPEEDR_OFFSET: usize = 0x08;
    const GPIO_PUPDR_OFFSET: usize = 0x0C;
    const GPIO_BSRR_OFFSET: usize = 0x18;
    const GPIO_AFRL_OFFSET: usize = 0x20;
    const GPIO_AFRH_OFFSET: usize = 0x24;

    const USART1_BASE: usize = 0x4001_3800;

    const USART_CR1_OFFSET: usize = 0x00;
    const USART_CR2_OFFSET: usize = 0x04;
    const USART_CR3_OFFSET: usize = 0x08;
    const USART_BRR_OFFSET: usize = 0x0C;
    const USART_ISR_OFFSET: usize = 0x1C;
    const USART_ICR_OFFSET: usize = 0x20;
    const USART_RDR_OFFSET: usize = 0x24;
    const USART_TDR_OFFSET: usize = 0x28;

    const ISR_PE: u32 = 1 << 0;
    const ISR_FE: u32 = 1 << 1;
    const ISR_NE: u32 = 1 << 2;
    const ISR_ORE: u32 = 1 << 3;
    const ISR_RXNE: u32 = 1 << 5;
    const ISR_TC: u32 = 1 << 6;
    const ISR_TXE: u32 = 1 << 7;
    const CR1_UE: u32 = 1 << 0;
    const CR1_RE: u32 = 1 << 2;
    const CR1_TE: u32 = 1 << 3;
    const ICR_ERROR_CLEAR: u32 = (1 << 0) | (1 << 1) | (1 << 2) | (1 << 3);
    const BRR_115200_AT_8MHZ: u32 = 0x45;
    const LED_PE8: u32 = 8;

    #[inline]
    fn reg(base: usize, offset: usize) -> *mut u32 {
        (base + offset) as *mut u32
    }

    #[inline]
    fn usart_cr1(base: usize) -> *mut u32 {
        reg(base, USART_CR1_OFFSET)
    }

    #[inline]
    fn usart_cr2(base: usize) -> *mut u32 {
        reg(base, USART_CR2_OFFSET)
    }

    #[inline]
    fn usart_cr3(base: usize) -> *mut u32 {
        reg(base, USART_CR3_OFFSET)
    }

    #[inline]
    fn usart_brr(base: usize) -> *mut u32 {
        reg(base, USART_BRR_OFFSET)
    }

    #[inline]
    fn usart_isr(base: usize) -> *const u32 {
        (base + USART_ISR_OFFSET) as *const u32
    }

    #[inline]
    fn usart_icr(base: usize) -> *mut u32 {
        reg(base, USART_ICR_OFFSET)
    }

    #[inline]
    fn usart_rdr(base: usize) -> *const u32 {
        (base + USART_RDR_OFFSET) as *const u32
    }

    #[inline]
    fn usart_tdr(base: usize) -> *mut u32 {
        reg(base, USART_TDR_OFFSET)
    }

    fn set_pin_af(base: usize, pin: u32, af: u32, pull_up: bool) {
        unsafe {
            let moder = reg(base, GPIO_MODER_OFFSET);
            let ospeedr = reg(base, GPIO_OSPEEDR_OFFSET);
            let pupdr = reg(base, GPIO_PUPDR_OFFSET);
            let afr = if pin < 8 {
                reg(base, GPIO_AFRL_OFFSET)
            } else {
                reg(base, GPIO_AFRH_OFFSET)
            };
            let afr_shift = if pin < 8 { pin * 4 } else { (pin - 8) * 4 };

            let mut mode = moder.read_volatile();
            mode &= !(0b11 << (pin * 2));
            mode |= 0b10 << (pin * 2);
            moder.write_volatile(mode);

            let mut speed = ospeedr.read_volatile();
            speed |= 0b10 << (pin * 2);
            ospeedr.write_volatile(speed);

            let mut pull = pupdr.read_volatile();
            pull &= !(0b11 << (pin * 2));
            if pull_up {
                pull |= 0b01 << (pin * 2);
            }
            pupdr.write_volatile(pull);

            let mut af_bits = afr.read_volatile();
            af_bits &= !(0xF << afr_shift);
            af_bits |= af << afr_shift;
            afr.write_volatile(af_bits);
        }
    }

    fn init_led() {
        unsafe {
            let moder = reg(GPIOE_BASE, GPIO_MODER_OFFSET);
            let bsrr = reg(GPIOE_BASE, GPIO_BSRR_OFFSET);
            let pin = LED_PE8;

            let mut mode = moder.read_volatile();
            mode &= !(0b11 << (pin * 2));
            mode |= 0b01 << (pin * 2);
            moder.write_volatile(mode);
            bsrr.write_volatile((1 << pin) << 16);
        }
    }

    fn toggle_led() {
        static mut LED_ON: bool = false;
        unsafe {
            let bsrr = reg(GPIOE_BASE, GPIO_BSRR_OFFSET);
            LED_ON = !LED_ON;
            if LED_ON {
                bsrr.write_volatile(1 << LED_PE8);
            } else {
                bsrr.write_volatile((1 << LED_PE8) << 16);
            }
        }
    }

    fn init_board() {
        const AHB_IOPCEN: u32 = 1 << 19;
        const AHB_IOPEEN: u32 = 1 << 21;
        const APB2_USART1EN: u32 = 1 << 14;

        unsafe {
            RCC_AHBENR.write_volatile(RCC_AHBENR.read_volatile() | AHB_IOPCEN | AHB_IOPEEN);
            let _ = RCC_AHBENR.read_volatile();
            RCC_APB2ENR.write_volatile(RCC_APB2ENR.read_volatile() | APB2_USART1EN);
        }

        configure_usart1_pc4_pc5();
        init_led();
    }

    fn configure_usart1_pc4_pc5() {
        set_pin_af(GPIOC_BASE, 4, 7, false);
        set_pin_af(GPIOC_BASE, 5, 7, true);
    }

    fn init_uart(base: usize) {
        unsafe {
            usart_cr1(base).write_volatile(0);
            usart_cr2(base).write_volatile(0);
            usart_cr3(base).write_volatile(0);
            usart_brr(base).write_volatile(BRR_115200_AT_8MHZ);
            usart_icr(base).write_volatile(ICR_ERROR_CLEAR);
            usart_cr1(base).write_volatile(CR1_UE | CR1_TE | CR1_RE);
        }
    }

    #[inline]
    fn write_uart(base: usize, bytes: &[u8]) {
        unsafe {
            for &b in bytes {
                let mut guard = 200_000u32;
                while usart_isr(base).read_volatile() & ISR_TXE == 0 {
                    if guard == 0 {
                        break;
                    }
                    guard = guard.saturating_sub(1);
                }
                if guard == 0 {
                    break;
                }
                usart_tdr(base).write_volatile(b as u32);
            }

            let mut guard = 200_000u32;
            while usart_isr(base).read_volatile() & ISR_TC == 0 {
                if guard == 0 {
                    break;
                }
                guard = guard.saturating_sub(1);
            }
        }
    }

    #[inline]
    fn write_uart_all(bytes: &[u8]) {
        write_uart(USART1_BASE, bytes);
    }

    #[inline]
    fn read_uart(base: usize) -> Option<u8> {
        unsafe {
            let status = usart_isr(base).read_volatile();
            let has_error = status & (ISR_PE | ISR_FE | ISR_NE | ISR_ORE) != 0;
            if status & ISR_RXNE == 0 {
                if has_error {
                    let _ = usart_rdr(base).read_volatile();
                    usart_icr(base).write_volatile(ICR_ERROR_CLEAR);
                }
                None
            } else {
                let byte = usart_rdr(base).read_volatile() as u8;
                if has_error {
                    usart_icr(base).write_volatile(ICR_ERROR_CLEAR);
                }
                Some(byte)
            }
        }
    }

    pub fn run() -> ! {
        init_board();
        init_uart(USART1_BASE);

        write_uart_all(b"boot ok (F303 uart-probe)\r\n");
        write_uart_all(b"routes: AppUart USART1(PC4/PC5)\r\n");
        write_uart_all(b"candidate LED: PE8\r\n");
        write_uart_all(b"usart1-only rx probe active\r\n");
        write_uart_all(b"route-test: USART1 PC4/PC5\r\n");

        let mut line_buf = [0u8; 128];
        let mut line_len = 0usize;
        let mut hb = 0u32;
        let mut dropped_ff = 0u32;

        loop {
            while let Some(byte) = read_uart(USART1_BASE) {
                if byte == 0xFF {
                    dropped_ff = dropped_ff.saturating_add(1);
                    continue;
                }
                match byte {
                    b'\r' | b'\n' => {
                        if line_len != 0 {
                            write_uart_all(b"rx: ");
                            write_uart_all(&line_buf[..line_len]);
                            write_uart_all(b"\r\n");
                            line_len = 0;
                        }
                    }
                    _ => {
                        if line_len < line_buf.len() {
                            line_buf[line_len] = byte;
                            line_len += 1;
                        } else {
                            write_uart_all(b"rx: [line overflow]\r\n");
                            line_len = 0;
                        }
                    }
                }
            }

            hb = hb.wrapping_add(1);
            if hb >= 20 {
                hb = 0;
                write_uart_all(b"uart probe heartbeat\r\n");
                if dropped_ff > 0 {
                    dropped_ff = 0;
                    write_uart_all(b"rx-noise: dropped 0xFF\r\n");
                }
            }

            toggle_led();
            asm::delay(400_000);
        }
    }
}

#[cfg(feature = "board-f407vet6-c63a")]
mod f407 {
    use cortex_m::asm;
    use stm32f4xx_hal::pac as _;

    const RCC_BASE: usize = 0x4002_3800;
    const RCC_AHB1ENR: *mut u32 = (RCC_BASE + 0x30) as *mut u32;
    const RCC_APB1ENR: *mut u32 = (RCC_BASE + 0x40) as *mut u32;
    const RCC_APB2ENR: *mut u32 = (RCC_BASE + 0x44) as *mut u32;

    const GPIOA_BASE: usize = 0x4002_0000;
    const GPIOB_BASE: usize = 0x4002_0400;
    const GPIOC_BASE: usize = 0x4002_0800;
    const GPIOE_BASE: usize = 0x4002_1000;

    const GPIO_MODER_OFFSET: usize = 0x00;
    const GPIO_OSPEEDR_OFFSET: usize = 0x08;
    const GPIO_PUPDR_OFFSET: usize = 0x0C;
    const GPIO_ODR_OFFSET: usize = 0x14;
    const GPIO_BSRR_OFFSET: usize = 0x18;
    const GPIO_AFRH_OFFSET: usize = 0x24;

    const USART1_BASE: usize = 0x4001_1000;
    const USART3_BASE: usize = 0x4000_4800;
    const UART4_BASE: usize = 0x4000_4C00;
    const USART_SR_OFFSET: usize = 0x00;
    const USART_DR_OFFSET: usize = 0x04;
    const USART_BRR_OFFSET: usize = 0x08;
    const USART_CR1_OFFSET: usize = 0x0C;
    const USART_CR2_OFFSET: usize = 0x10;
    const USART_CR3_OFFSET: usize = 0x14;

    const SR_RXNE: u32 = 1 << 5;
    const SR_TXE: u32 = 1 << 7;
    const SR_TC: u32 = 1 << 6;
    const CR1_RE: u32 = 1 << 2;
    const CR1_TE: u32 = 1 << 3;
    const CR1_UE: u32 = 1 << 13;

    const BRR_115200_AT_16MHZ: u32 = 0x8B;
    // C63A docs/CubeMX mark several PE pins as LEDs. Blink all candidates so
    // the probe remains useful even if a board revision changes the visible LED.
    const LED_MASK: u32 = (1 << 0) | (1 << 1) | (1 << 5) | (1 << 6);

    #[inline]
    fn reg(base: usize, offset: usize) -> *mut u32 {
        (base + offset) as *mut u32
    }

    #[inline]
    fn usart_sr(base: usize) -> *const u32 {
        (base + USART_SR_OFFSET) as *const u32
    }

    #[inline]
    fn usart_dr(base: usize) -> *mut u32 {
        (base + USART_DR_OFFSET) as *mut u32
    }

    #[inline]
    fn usart_brr(base: usize) -> *mut u32 {
        (base + USART_BRR_OFFSET) as *mut u32
    }

    #[inline]
    fn usart_cr1(base: usize) -> *mut u32 {
        (base + USART_CR1_OFFSET) as *mut u32
    }

    #[inline]
    fn usart_cr2(base: usize) -> *mut u32 {
        (base + USART_CR2_OFFSET) as *mut u32
    }

    #[inline]
    fn usart_cr3(base: usize) -> *mut u32 {
        (base + USART_CR3_OFFSET) as *mut u32
    }

    fn set_pin_af(base: usize, pin: u32, af: u32, pull_up: bool) {
        unsafe {
            let moder = reg(base, GPIO_MODER_OFFSET);
            let ospeedr = reg(base, GPIO_OSPEEDR_OFFSET);
            let pupdr = reg(base, GPIO_PUPDR_OFFSET);
            let afrh = reg(base, GPIO_AFRH_OFFSET);

            let mut mode = moder.read_volatile();
            mode &= !(0b11 << (pin * 2));
            mode |= 0b10 << (pin * 2);
            moder.write_volatile(mode);

            let mut speed = ospeedr.read_volatile();
            speed |= 0b10 << (pin * 2);
            ospeedr.write_volatile(speed);

            let mut pull = pupdr.read_volatile();
            pull &= !(0b11 << (pin * 2));
            if pull_up {
                pull |= 0b01 << (pin * 2);
            }
            pupdr.write_volatile(pull);

            let mut afr = afrh.read_volatile();
            afr &= !(0xF << ((pin - 8) * 4));
            afr |= af << ((pin - 8) * 4);
            afrh.write_volatile(afr);
        }
    }

    fn init_led() {
        unsafe {
            let moder = reg(GPIOE_BASE, GPIO_MODER_OFFSET);
            let bsrr = reg(GPIOE_BASE, GPIO_BSRR_OFFSET);
            let mut mode = moder.read_volatile();
            for pin in [0u32, 1u32, 5u32, 6u32] {
                mode &= !(0b11 << (pin * 2));
                mode |= 0b01 << (pin * 2);
            }
            moder.write_volatile(mode);
            bsrr.write_volatile(LED_MASK << 16);
        }
    }

    fn toggle_led() {
        static mut LED_ON: bool = false;
        unsafe {
            let bsrr = reg(GPIOE_BASE, GPIO_BSRR_OFFSET);
            LED_ON = !LED_ON;
            if LED_ON {
                bsrr.write_volatile(LED_MASK);
            } else {
                bsrr.write_volatile(LED_MASK << 16);
            }
        }
    }

    fn init_board() {
        const AHB1_GPIOAEN: u32 = 1 << 0;
        const AHB1_GPIOBEN: u32 = 1 << 1;
        const AHB1_GPIOCEN: u32 = 1 << 2;
        const AHB1_GPIOEEN: u32 = 1 << 4;
        const APB1_USART3EN: u32 = 1 << 18;
        const APB1_UART4EN: u32 = 1 << 19;
        const APB2_USART1EN: u32 = 1 << 4;

        unsafe {
            RCC_AHB1ENR.write_volatile(
                RCC_AHB1ENR.read_volatile()
                    | AHB1_GPIOAEN
                    | AHB1_GPIOBEN
                    | AHB1_GPIOCEN
                    | AHB1_GPIOEEN,
            );
            let _ = RCC_AHB1ENR.read_volatile();
            RCC_APB1ENR.write_volatile(RCC_APB1ENR.read_volatile() | APB1_USART3EN | APB1_UART4EN);
            RCC_APB2ENR.write_volatile(RCC_APB2ENR.read_volatile() | APB2_USART1EN);
        }

        // USART1: PA9/PA10, AF7. UART4: PC10/PC11, AF8. USART3: PB10/PB11, AF7.
        set_pin_af(GPIOA_BASE, 9, 7, false);
        set_pin_af(GPIOA_BASE, 10, 7, true);
        set_pin_af(GPIOC_BASE, 10, 8, false);
        set_pin_af(GPIOC_BASE, 11, 8, true);
        set_pin_af(GPIOB_BASE, 10, 7, false);
        set_pin_af(GPIOB_BASE, 11, 7, true);
        init_led();
    }

    fn init_uart(base: usize) {
        unsafe {
            usart_cr1(base).write_volatile(0);
            usart_cr2(base).write_volatile(0);
            usart_cr3(base).write_volatile(0);
            usart_brr(base).write_volatile(BRR_115200_AT_16MHZ);
            usart_cr1(base).write_volatile(CR1_UE | CR1_TE | CR1_RE);
        }
    }

    #[inline]
    fn write_uart(base: usize, bytes: &[u8]) {
        unsafe {
            for &b in bytes {
                let mut guard = 200_000u32;
                while usart_sr(base).read_volatile() & SR_TXE == 0 {
                    if guard == 0 {
                        break;
                    }
                    guard = guard.saturating_sub(1);
                }
                if guard == 0 {
                    break;
                }
                usart_dr(base).write_volatile(b as u32);
            }

            let mut guard = 200_000u32;
            while usart_sr(base).read_volatile() & SR_TC == 0 {
                if guard == 0 {
                    break;
                }
                guard = guard.saturating_sub(1);
            }
        }
    }

    #[inline]
    fn write_uart_all(bytes: &[u8]) {
        for base in [USART1_BASE, UART4_BASE, USART3_BASE] {
            write_uart(base, bytes);
        }
    }

    #[inline]
    fn read_uart(base: usize) -> Option<u8> {
        unsafe {
            if usart_sr(base).read_volatile() & SR_RXNE == 0 {
                None
            } else {
                Some(usart_dr(base).read_volatile() as u8)
            }
        }
    }

    pub fn run() -> ! {
        init_board();
        init_uart(USART1_BASE);
        init_uart(UART4_BASE);
        init_uart(USART3_BASE);

        write_uart_all(b"boot ok (F407 uart-probe)\r\n");
        write_uart_all(b"routes: USART1(PA9/PA10), UART4(PC10/PC11), USART3(PB10/PB11)\r\n");
        write_uart_all(b"PE1 heartbeat LED should blink\r\n");

        let mut line_buf = [0u8; 128];
        let mut line_len = 0usize;
        let mut hb = 0u32;

        loop {
            for base in [USART1_BASE, UART4_BASE, USART3_BASE] {
                while let Some(byte) = read_uart(base) {
                    match byte {
                        b'\r' | b'\n' => {
                            if line_len != 0 {
                                write_uart_all(b"rx: ");
                                write_uart_all(&line_buf[..line_len]);
                                write_uart_all(b"\r\n");
                                line_len = 0;
                            }
                        }
                        _ => {
                            if line_len < line_buf.len() {
                                line_buf[line_len] = byte;
                                line_len += 1;
                            } else {
                                write_uart_all(b"rx: [line overflow]\r\n");
                                line_len = 0;
                            }
                        }
                    }
                }
            }

            hb = hb.wrapping_add(1);
            if hb >= 20 {
                hb = 0;
                write_uart_all(b"uart probe heartbeat\r\n");
            }

            toggle_led();
            asm::delay(4_000_000);
        }
    }
}

#[cfg(board_f103)]
pub use f103::run;
#[cfg(feature = "board-f303vct6-generic")]
pub use f303::run;
#[cfg(feature = "board-f407vet6-c63a")]
pub use f407::run;

#[cfg(not(any(
    board_f103,
    feature = "board-f303vct6-generic",
    feature = "board-f407vet6-c63a"
)))]
pub fn run() -> ! {
    loop {}
}

#[unsafe(no_mangle)]
extern "C" fn __cortexos_switch_context(saved_sp: *mut u32) -> *mut u32 {
    // Probe mode never enters scheduler/PendSV; provide a link-time stub for shared asm objects.
    saved_sp
}
