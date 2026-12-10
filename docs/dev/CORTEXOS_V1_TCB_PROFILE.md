# CortexOS v1.0 静态 TCB、内存与耦合画像（Step 1.1）

- **Map 来源**：`d:\Code\microOS\CortexOS\runs\build\20261201_201648_02ecc4_f411-nucleo_release_protected-reference\CortexOS.map`
- **Flash 总量**：`123,592 B`（含 `.data` LMA）
- **内核静态 RAM**：节合计 `28,404 B`，节间对齐填充 `4 B`，跨度 `28,408 B`
- **源码安全面**：Rust `142` 文件 / `33,103` LOC（`#![forbid(unsafe_code)]`：`74` 文件），ASM `7` 文件 / `435` LOC，`unsafe` 构造 `434` 处
- **Feature 耦合**：`Cargo.toml` 共 `23` 个 feature；`src/main.rs` 顶层模块 `42` 个（其中 `#[cfg]` 门控 `41` 个）

## 1. 按架构分层拆解（Flash / 静态 RAM / unsafe）

| 分层 | Flash (B) | Flash 占比 | RAM (B) | RAM 占比 | Rust LOC | ASM LOC | `unsafe` 处 |
|---|---:|---:|---:|---:|---:|---:|---:|
| `core-sched` | 10,340 | 8.4% | 6,586 | 23.2% | 4,024 | 0 | 48 |
| `arch-cm-mpu` | 1,018 | 0.8% | 8 | 0.0% | 1,002 | 291 | 40 |
| `isolation-svc` | 32,148 | 26.0% | 608 | 2.1% | 3,029 | 0 | 26 |
| `services-ipc-wait` | 30,546 | 24.7% | 17,868 | 62.9% | 3,770 | 0 | 12 |
| `services-health-diag` | 3,986 | 3.2% | 0 | 0.0% | 966 | 0 | 0 |
| `bsp-platform-drv` | 9,076 | 7.3% | 1,760 | 6.2% | 4,565 | 0 | 83 |
| `workers-reference` | 25,090 | 20.3% | 0 | 0.0% | 3,422 | 0 | 1 |
| `cnc-legacy-residue` | 14 | 0.0% | 1,564 | 5.5% | 2,382 | 0 | 1 |
| `probes-timing-bench` | 0 | 0.0% | 0 | 0.0% | 9,556 | 144 | 219 |
| `core-std-panic` | 9,852 | 8.0% | 0 | 0.0% | 0 | 0 | 0 |
| `other` | 1,522 | 1.2% | 10 | 0.0% | 387 | 0 | 4 |

## 2. Top 15 RAM 占用符号

| 大小 (B) | 节 | 分层 | 符号 |
|---:|---|---|---|
| 13,268 | `.data` | `services-ipc-wait` | `CortexOS::task::protection::channels::STATE::h3d96ab880dab6384` |
| 4,104 | `.bss` | `core-sched` | `CortexOS::task::scheduler::TIMEOUT_WHEEL::h327ba219d69f90c5` |
| 4,100 | `.bss` | `services-ipc-wait` | `CortexOS::task::protection::COPIES::he0f7fe93b522a417` |
| 1,060 | `.data` | `core-sched` | `CortexOS::task::scheduler::TASKS::hf5007a4391402774` |
| 1,040 | `.bss` | `bsp-platform-drv` | `CortexOS::bsp::f411_nucleo::uart::APP_TX_RING::h5e5370a740ec9968` |
| 1,040 | `.bss` | `cnc-legacy-residue` | `CortexOS::bsp::f411_nucleo::uart::CNC_TX_RING::h1f7c5fa2f9d04c0e` |
| 532 | `.data` | `isolation-svc` | `CortexOS::task::protection::SERVICES::h932b28488b60c0c5` |
| 524 | `.bss` | `bsp-platform-drv` | `CortexOS::bsp::f411_nucleo::uart::APP_RX_RING::h8434414027df56d9` |
| 524 | `.bss` | `cnc-legacy-residue` | `CortexOS::bsp::f411_nucleo::uart::CNC_RX_RING::h08e5250250f33038` |
| 512 | `.bss` | `core-sched` | `CortexOS::task::scheduler::IDLE_STACK::ha0bb51e84cb27633` |
| 324 | `.data` | `core-sched` | `CortexOS::timer::soft_timer::TIMERS::h462dd98292a5d42a` |
| 256 | `.data` | `services-ipc-wait` | `CortexOS::task::protection::WAITS::h233ec7bfc521abf2` |
| 244 | `.data` | `services-ipc-wait` | `CortexOS::task::protection::uarts::STATE::had048ba1e0224d4b` |
| 196 | `.bss` | `core-sched` | `CortexOS::task::scheduler::STACK_SAMPLES::h45c1385a121fa26f` |
| 144 | `.bss` | `core-sched` | `CortexOS::timer::soft_timer::PENDING::hc022a0e09d887816` |

## 3. Top 15 Flash 占用符号

| 大小 (B) | 节 | 分层 | 符号 |
|---:|---|---|---|
| 13,268 | `.data` | `services-ipc-wait` | `CortexOS::task::protection::channels::STATE::h3d96ab880dab6384` |
| 11,658 | `.text` | `isolation-svc` | `CortexOS::task::protection::create_boot_system_with_health::_$u7b$$u7b$closure$u7d$$u7d$::h1371c79850c07c1f` |
| 7,340 | `.text` | `workers-reference` | `CortexOS::protected_startup::initialize::he81aec0b379c9fba` |
| 6,154 | `.text` | `isolation-svc` | `__cortexos_memory_fault` |
| 3,374 | `.text` | `isolation-svc` | `__cortexos_syscall` |
| 3,280 | `.text` | `workers-reference` | `CortexOS::command_worker::reference_run::h991fc30c3ab6b521` |
| 2,480 | `.text` | `bsp-platform-drv` | `CortexOS::bsp::f411_nucleo::uart::record_rx_error::h692b8f8643429926` |
| 2,178 | `.text` | `isolation-svc` | `CortexOS::task::fault_text::Encoder$LT$S$GT$::region::h7dda91f9610557c8` |
| 2,104 | `.text` | `core-sched` | `CortexOS::task::scheduler::plan_boot_locked::h7f48a10861733d71` |
| 2,002 | `.text` | `services-ipc-wait` | `CortexOS::task::protection::channels::pump::hd97f62b2bdf47820` |
| 1,990 | `.text` | `services-ipc-wait` | `CortexOS::task::protection::channels::send_inner::ha608adbc33c155d3` |
| 1,710 | `.text` | `services-ipc-wait` | `CortexOS::task::protection::channels::rpc::reply::h7ff8699da312b756` |
| 1,670 | `.text` | `core-sched` | `CortexOS::task::context::startup::check_interrupt_policy::h12e81d6480fd9282` |
| 1,610 | `.text` | `core-std-panic` | `core::fmt::Formatter::pad::hb4f9d61b30d5e9f6` |
| 1,452 | `.text` | `bsp-platform-drv` | `SysTick` |

## 4. Top 15 `unsafe` 热点文件

| `unsafe` 总计 | `block` / `fn` / `impl` / `attr` | 分层 | 文件 |
|---:|---|---|---|
| 87 | 54 / 11 / 1 / 21 | `probes-timing-bench` | `src/task/timing_runtime/engine.rs` |
| 26 | 26 / 0 / 0 / 0 | `probes-timing-bench` | `src/task/probe.rs` |
| 24 | 24 / 0 / 0 / 0 | `bsp-platform-drv` | `src/bsp/f303vct6_generic.rs` |
| 23 | 22 / 1 / 0 / 0 | `arch-cm-mpu` | `src/arch/cortex_m/startup.rs` |
| 23 | 23 / 0 / 0 / 0 | `bsp-platform-drv` | `src/bsp/f407vet6_c63a.rs` |
| 23 | 21 / 0 / 0 / 2 | `core-sched` | `src/task/scheduler.rs` |
| 21 | 19 / 0 / 1 / 1 | `probes-timing-bench` | `src/queue_cost_fixture.rs` |
| 20 | 19 / 0 / 0 / 1 | `probes-timing-bench` | `src/uart_probe.rs` |
| 19 | 19 / 0 / 0 / 0 | `bsp-platform-drv` | `src/bsp/f103c8_bluepill.rs` |
| 15 | 13 / 1 / 0 / 1 | `isolation-svc` | `src/task/protection.rs` |
| 14 | 14 / 0 / 0 / 0 | `bsp-platform-drv` | `src/bsp/f411_nucleo.rs` |
| 14 | 2 / 5 / 0 / 7 | `core-sched` | `src/task/context.rs` |
| 13 | 11 / 0 / 1 / 1 | `probes-timing-bench` | `src/bsp/f411_timing.rs` |
| 12 | 9 / 3 / 0 / 0 | `arch-cm-mpu` | `src/arch/cortex_m/mpu.rs` |
| 12 | 10 / 0 / 1 / 1 | `probes-timing-bench` | `src/task/timing_runtime/stages.rs` |
