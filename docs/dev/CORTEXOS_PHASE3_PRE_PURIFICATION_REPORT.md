# CortexOS Phase 3-Pre 前期工程提纯与全栈去硬编码验收报告

- **签收日期**：2026-12-15
- **开发分支**：`feat/phase3-pre-eng-purification`（基于 `main @ 04e36b5`）
- **提交链**：`effbb7b` (P1) → `67e3166` (P2) → `2e1ec40` (P3) → `4bd1d35` (P4)
- **目标定位**：严格区分**工程提纯**与**学术创新**——在不预设创新路线、不改变安全隔离与 `COPIES` 语义的前提下，彻底消除 L0–L6 单板硬编码与实现层噪音，在 STM32F411RE 实机上测出当前架构去噪后的真实物理底盘，并为后续全面理解与创新问题发现提供零开销可观测工具。

---

## 一、四步工程提纯总览（P1–P4）

| 步骤 | Commit | 核心工程产出 |
| :--- | :--- | :--- |
| **P1：全栈去单板硬编码** | `effbb7b` | 在 `cortexos-types` 建立芯片无关 `MemoryTopology`（支持非连续 CCM MSP）；彻底清除 L0–L4 中 `F411_DOMAINS`、`512K/128K/56K` 及 `0x4000_0000` 硬编码（扫描 `0` 命中）；`boot.S`/`msp.S` 绑定链接脚本符号；`protected_startup` 启动期强校验板级拓扑与链接脚本符号一致；新增 `memory/f407-protected.x` |
| **P2：静态内存去噪** | `67e3166` | 以零成本全零 `Slot<T>`（`#[repr(u8)] Empty = 0`）替代 `Option<T>` 非零 niche，将 `channels::STATE`/`TASKS`/`SERVICES`/`WAITS`/`TIMERS`/`uarts::STATE`/`msp::STATE`/`health::SPEC` 全部迁入 `.bss`（`.data: 15,788 B → 12 B`，0 新增 `unsafe`）；`TIMEOUT_WHEEL`（`4,104 → 520 B`）与 `READY_QUEUES`（`140 → 28 B`）窄化为 0-哨兵 `u8`；集中管理容量至 `cortexos-types::config`，收敛 CNC 冗余池（`11,552/37 → 9,824/28`） |
| **P3：热路径与节拍去冗余** | `2e1ec40` | `mpu::init` 一次性清槽并固化槽 0，`mpu::activate` 用 Flash 预编码属性表 + `RBAR.VALID` 仅覆写槽 1–3；核心轻量 SVC 旁路重型 `Services::handle`（`Services::handle` 同步瘦身 `10,066 → 4,900 B`）；消除同临界区重复 `domain.valid()` 与立即拷贝二次校验；RPC 请求/应答补齐直通交付；`WaitTable` 增设 32 位回绕安全 `earliest_deadline` 门控；`soft_timer` 空快路径 + `msp::on_tick` 稳态 8-tick 降频采样 |
| **P4：零开销 6 锚点 TraceSink** | `4bd1d35` | 将 6 处 `TraceSink` 锚点接通 `critical.rs` / `scheduler.rs` / `gate.rs`；默认关闭（`NoopTrace`）实测 **0 / 0 / 0 B 零开销（F411 Ref `.text` 与 P3 SHA-256 逐字节一致）**；开启 `--features trace-counters` 启用纯 Safe `.bss` 原子计数，并修复非特权态误触 mask 的有效掩码守卫 |

---

## 二、静态体量演进（`v1.0.0` → `Phase 2` → `Phase 3-Pre`）

### 2.1 STM32F411RE Release ELF 体积（`arm-none-eabi-size`，单位 Bytes）

| 镜像配置 | 阶段 | `.text` | `.data` | `.bss` | Flash 总量 (`.text+.data`) | 静态 RAM (`.data+.bss`) |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: |
| `app-protected-ref` | `v1.0.0` (`ef94f10`) | 107,804 | 15,788 | 12,616 | 123,592 | 28,404 |
| `app-protected-ref` | `Phase 2` (`04e36b5`) | 99,420 | 15,788 | 11,008 | 115,208 | 26,796 |
| **`app-protected-ref`** | **`Phase 3-Pre` (`4bd1d35`)** | **101,764** | **12** | **21,072** | **101,776（-17.7%）** | **21,084（-25.8%）** |
| `app-protected-bench` (Trace OFF) | `Phase 3-Pre` (`4bd1d35`) | 87,552 | 16 | 21,048 | 87,568 | 21,064 |
| `app-protected-bench` (Trace ON) | `Phase 3-Pre` (`4bd1d35`) | 95,376 | 16 | 21,168 | 95,392 | 21,184 |
| `app-bench` (Trusted) | `Phase 3-Pre` (`4bd1d35`) | 64,804 | 308 | 48,500 | 65,112 | 48,808 |
| `app-default` | `Phase 3-Pre` (`4bd1d35`) | 42,108 | 12 | 13,772 | 42,120 | 13,784 |

- **安全面保持收敛**：全双板工作区 `unsafe` 保持 `175` 处（相较 `v1.0.0` `434` 处 `-59.7%`），汇编保持 `4 文件 / 237 LOC`（`-45.5%`），`#![forbid(unsafe_code)]` 文件 `47` 个，Top 15 内核 RAM 符号 **100% 全部位于 `.bss`**。

---

## 三、STM32F411RE 实机验收与性能对比（84 MHz，cycles）

探针：`0483:374b:02290191523200213638414B`（`COM6`，`DBGMCU_IDCODE = 0x10006431`）。

### 3.1 `app-protected-bench`（Trace OFF，连续 3 轮 SHA-256 100% 比特级一致，`bad_seq=0`）

证据：`runs/phase3-pre/f411-protected-bench/20261215_053022/run_01..03.log`（`SHA256 = E0DA43FC...`）。

| 指标（84 MHz，单位 cy） | Phase 1 (`v1.0`) | Phase 2 (`04e36b5`) | **Phase 3-Pre (`4bd1d35`)** | 相对 Phase 1 变化 | 标称时间 |
| :--- | ---: | ---: | ---: | ---: | ---: |
| `m1a_mpu_activate_3region` | 202 | 184 | **235** | +33 (+16.3%) *(注 1)* | 2.80 μs |
| `m1b_mpu_activate_4region` | 281 | 273 | **236** | **-45 (-16.0%)** | 2.81 μs |
| `m4_tim2_irq_to_task_e2e` (`p50/max`) | 2,040 | 1,800 | **1,668** | **-372 (-18.2%)** | **19.86 μs** |
| `m4_tim2_isr_unblock` | 836 | 618 | **582** | **-254 (-30.4%)** | 6.93 μs |
| `m4_tim2_isr_exit_to_task` | 1,170 | 1,130 | **1,034** | **-136 (-11.6%)** | 12.31 μs |
| `m2_svc_clock_now` (`min / p50`) | 554 | 700 | **484** | **-70 (-12.6%)** | **5.76 μs** |
| `m2_svc_clock_now` (`max`，含空 `SysTick`) | 2,690 | 2,806 | **836** | **-1,854 (-68.9%)** | **空 `SysTick` 仅 `~352 cy`（0.42% CPU，提速 6×！）** |
| `m1c_signal_give_to_peer_wake` (`p50`) | 2,684 | 2,654 | **2,168** | **-516 (-19.2%)** | **25.81 μs** |
| `m3_queue_send_0b` (`p50`) | 2,196 | 2,396 | **1,740** | **-456 (-20.8%)** | 20.71 μs |
| `m3_queue_recv_0b` (`min`) | 2,250 | 2,548 | **1,958** | **-292 (-13.0%)** | 23.31 μs |
| `m3_queue_send_64b / 192b / 512b` (`p50`) | 2,334 / 2,478 / 2,838 | 2,536 / 2,680 / 3,040 | **1,880 / 2,024 / 2,384** | **-454 cy (-16%~-20%)** | 22.4 / 24.1 / 28.4 μs |
| `m3_queue_recv_64b / 192b / 512b` (`min`) | 2,472 / 2,712 / 3,312 | 2,764 / 3,004 / 3,604 | **2,178 / 2,434 / 3,074** | **-238~-294 cy** | 25.9 / 29.0 / 36.6 μs |
| `m5_rpc_rtt_64b` (`min / p50`) | 10,990 / 11,608 | 11,474 / 12,120 | **9,428 / 9,984** | **-1,562 / -1,624 (-14.2%)** | **112.2 / 118.9 μs** |

> **注 1（重要实机微架构发现）**：去掉 8 槽清零循环后，4 域 `m1b` 从 `281 → 236 cy`（`-45 cy`），实际上下文切换路径 `m4_tim2_isr_exit_to_task` 净快了 `-136 cy`；但独立调用 `m1a` 实测 `235 cy`（与 `m1b` 几乎相同），原因有两点：① `activate_production_3region` 仍显式写槽 3 为 `DEVICE_OFF`（防陈旧外设映射），与 4 域写寄存器次数相同；② 独立调用 `mpu::activate` 实测揭示了**硬件瓶颈不再是位运算，而是嵌套 `critical::free` + `MPU_CTRL` 关开 + `CPACR` 带来的 4 组 `DSB+ISB` 流水线冲刷与 `domain_words()` 断言 + `#[inline(never)]` 栈帧**。这是后续开展 3D 隔离机制创新的第一手实测证据。

### 3.2 `app-protected-bench` 实机 `trace-counters` 守恒验证

证据：`runs/phase3-pre/f411-protected-bench-trace/20261215_053036/run_01.log`：
```text
bench:trace basepri=32683 primask=0 svc_in=9327 svc_out=9326 errors=0 switches=3134 begin=1549 granted=1549 timeout=0 cancelled=0 failed=0
```
- `primask=0`（受保护模式全程零全局关中断）、`svc_in - svc_out == 1`（正在读快照的当前 `HealthRead` SVC）、`begin == granted == 1,549`（零等待票据泄漏）、`errors=0`；开启计数仅增加 `~2.9%` 周期开销（`m3_512b: 2,384 → 2,454 cy`），关闭时为严格 0 字节 / 0 周期。

### 3.3 `app-bench`（Trusted）实机结果

证据：`runs/phase3-pre/f411-trusted-bench/20261215_053044/`：
- `context_switch_a_to_b p50`：`520 → 474 cy`（`-8.8%`）
- `scheduler_scale (2 / 8 / 32 tasks)`：`496 / 497 / 497 → 455 / 455 / 454 cy`（`ratio = 1002‰`, `likely_o1`）
- `sleep_1tick_extra`：`1,155 → 860 cy`（`-25.5%`）；`tim2_irq_to_task avg`：`905 → 832 cy`（`-8.1%`）
- `queue_wake / queue_e2e`：`843 / 1,043 → 799 / 998 cy`；`timeout_wheel` 5 项校验 `fail_total = 0`

### 3.4 冒烟与板上恢复

- 实机测试前后均对 F411RE 刷写 `app-protected-ref` 并通过 `run_app_smoke.ps1 -RequireBootBanner -ResetBeforeCapture` 全 5 命令冒烟（`wd=true live=5 hb=4 stale=0 stack_warn=0 rxov=0 txov=0 rxerr=0 line_drop=0`）。
- 宿主机与仿真全绿：`cortexos-types` (16+17)、`host_tests` (476×2)、`scripts/bench` (9)、`stack_audit` (80)、`firmware_identity` (109 组合)、`validate_board_specs` (2 boards)、WSL QEMU 调度器 (`contract_gaps=0`) 与核心 MPU (`11/11`) 全通过。
