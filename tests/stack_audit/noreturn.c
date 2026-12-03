__attribute__((noreturn, noinline)) void holds_stack_forever(void) {
    volatile unsigned held[4];
    held[0] = 7;
    for (;;) {
        __asm__ volatile("nop" : : "m"(held));
    }
}

__attribute__((noinline)) void calls_noreturn(void) {
    volatile unsigned caller[4];
    caller[0] = 11;
    __asm__ volatile("" : : "m"(caller));
    holds_stack_forever();
}

__attribute__((noinline)) unsigned returns_normally(unsigned value) {
    return value + 1;
}
