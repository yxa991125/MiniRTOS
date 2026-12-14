# CortexOS Phase 2 模块化架构重构与双板对等收口报告

- **签收日期**：2026-12-14
- **历史基线锚点**：`v1.0.0`（`ef94f10`，永久保留全部 N01–N25 证据、CNC 桥接与旧板基线）
- **Phase 1 基准节点**：`5737a1e`（`feat/v2-p0-light-baseline`）
- **Phase 2 重构提交链**：`0edfbff` → `a1c5246` → `fa9904a` → `2607343` → `0a4e8c3` → `c045ad7` → `79a710e`
- **重构原则**：**严格纯结构拆包 + 清包袱 + F411/F407 双板对等**，不混入任何 Phase 3 算法/布局优化（`.data→.bss`、`TIMEOUT_WHEEL` 压缩、MPU 寄存器表预计算等全部留待 Phase 3）。

---

## 一、6+4 虚拟 Cargo Workspace 分层结构

旧根目录 `src/` 与 `build.rs` 已全部退休，仓库重塑为单向无环的 6 层内核/平台库 + 4 个独立固件应用：

| 层级 | Crate / 目录 | 依赖边界 | 核心职责与预留契约 |
| :--- | :--- | :--- | :--- |
| **L0** | `crates/cortexos-types` | **0 外部依赖**，`#![forbid(unsafe_code)]` | 纯数据结构与状态机、固件身份编码；预留零成本 `IsolationPolicy`/`TrustedPolicy`、6 锚点 `TraceSink`/`NoopTrace` 及 `UartBackend`/`ControlsBackend`/`WatchdogBackend`/`ConsoleBackend`/`FaultSink` |
| **L1** | `crates/cortexos-arch-cm` | `types`, `cortex-m` | 独占 4 份核心汇编（`boot.S`/`pendsv.S`/`fault.S`/`msp.S`，共 237 LOC，`+whole-archive`）、`StaticMpuPolicy`、嵌套临界区、异常与启动校核 |
| **L2** | `crates/cortexos-core` | `types`, `arch-cm`, `cortex-m` | O(1) 优先级抢占调度器、TCB、SysTick、软定时器、同步原语与环形缓冲/消息队列（与日志/基准/保护服务解耦） |
| **L3** | `crates/cortexos-isolation` | `types`, `arch-cm`, `core`, `cortex-m` | SVC 门控（`SERVICES`/`WAITS`/`COPIES`、句柄与用户窗口校验、泛型分发）与结构化故障捕获 |
| **L4** | `crates/cortexos-services` | `types..isolation`, `cortex-m`（**零 HAL 依赖**） | 跨保护域 IPC 通道、RPC、受保护串口、健康/监控与日志运行时，通过泛型 Trait 绑定底层平台 |
| **L5** | `crates/cortexos-bsp` | `types..services`, `stm32f4xx-hal`, `cortex-m-rt` | STM32F411RE 与 STM32F407VET6 C63A 全四模式对等驱动与 `BoardPlatform` 适配 |
| **L6** | `apps/{app-protected-ref,app-protected-bench,app-bench,app-default}` | `cortexos-bsp` 等 | 4 个独立二进制固件；`apps/*/src/main.rs` 顶层 `#[cfg]` 门控归零，均带编译期 `assert!(!FIXTURES_ENABLED)` 守卫 |

- **历史清理与封存**：CNC 半成品遗留与 N22 一次性测量/timing/LSE/queue-cost 脚手架已从主线剥离（`cnc-legacy-residue = 0 B`）；F103 / F303 源码与链接脚本完整封存至 `legacy/boards/`。

---

## 二、静态体量与安全面对比（`v1.0.0` vs Phase 2）

### 2.1 双板 Release ELF 体积（`arm-none-eabi-size`，单位 Bytes：`text / data / bss`）

| 应用模式 | STM32F411RE (84 MHz) | STM32F407VET6 (84 MHz) | STM32F407VET6 (168 MHz) | 说明 |
| :--- | ---: | ---: | ---: | :--- |
| `app-protected-ref` | **`99,420 / 15,788 / 11,008`** | `98,156 / 15,780 / 14,080` | — | F411 RAM 与 Cut 0 **逐字节持平（26,796 B）**，相对 `v1.0.0` 净减 `1,564 B`（清除 CNC 死环）且 `.text` 净减 `8,384 B`；F407 BSS 多 3 KiB 来自其保留的 4096 B TX 缓冲 |
| `app-protected-bench` | `85,628 / 15,764 / 11,008` | `84,416 / 15,756 / 14,072` | `84,576 / 15,760 / 14,072` | 双档时钟均支持动态 `TIM2:CPU` 换算（84 MHz 1:1 / 168 MHz 1:2） |
| `app-bench` | `67,736 / 5,916 / 46,428` | `66,864 / 5,916 / 46,436` | — | Trusted 基准套件 |
| `app-default` | `42,408 / 1,396 / 16,516` | `41,608 / 1,388 / 21,124` | — | 非 MPU 默认四任务应用 |

### 2.2 源码安全面收敛（`analyze_tcb_profile.py`）

- **Rust 源码**：`33,103 LOC`（v1.0.0） → **`21,208 LOC`**（Phase 2，`-35.9%`），其中 `#![forbid(unsafe_code)]` 文件 `47` 个；
- **汇编底座**：`435 LOC` → **`237 LOC`**（`4` 个 `.S` 文件，`-45.5%`）；
- **`unsafe` 构造**：`434` 处 → **`175` 处**（`-59.7%`，包含双板 F411 + F407 全部 BSP 及 `bench`）。

---

## 三、离线、QEMU 仿真与 F411RE 实机闭环验证

### 3.1 宿主机、静态审计与 QEMU 仿真（全部 PASS）

- `cargo test -p cortexos-types --locked`：`10 / 10` PASS
- `cargo test --manifest-path host_tests/Cargo.toml --locked`（默认与 `--features mpu-reference`）：`474 / 474` PASS
- `scripts/bench` 单测：`9 / 9` PASS；`tests/stack_audit`：`80 / 80` PASS
- `scripts/build/build_board.ps1`：`9 / 9` 双板 Release 构建与嵌入式身份校验 PASS，且 F407 `reference-fault-probe` 正确拒绝
- `scripts/test/run_firmware_identity_tests.ps1`：`109` 种合法组合及非法 ELF/CLI 拒绝用例全部 PASS；`validate_board_specs.ps1`：`2 boards, 0 warnings`
- WSL QEMU 调度器契约（`-Release`）：`deterministic=13, live=1, contract_gaps=0`
- WSL QEMU 核心 MPU 隔离套件（`-Release`，含 `reference-app` 双 selector）：`11 / 11` PASS

### 3.2 STM32F411RE 实机闭环（`COM6`, `0483:374b:02290191523200213638414B`, `DBGMCU_IDCODE=0x10006431`）

1. **`app-protected-ref`（`3A46DB10`）冒烟**：Boot Banner（`84 MHz`）、`PING / ECHO / LED / PWM / STAT` 全通过（`wd=true feeds=11 live=5 hb=4 stale=0 stack_warn=0 rxov=0 txov=0 rxerr=0 line_drop=0`），证据：`runs/smoke/20261214_204037_0a6c46_f411-nucleo/`。
2. **`app-protected-bench`（`27831726`）连续 3 轮**：3 轮日志 **SHA256 100% 比特级一致**（`90394615...`），`bad_seq=0`，证据：`runs/phase2-closeout/f411-protected-bench/20261214_204158/`：

| 指标（84 MHz，单位 cy） | Phase 1 基线 | Phase 2 实测 | 差值与归因 |
| :--- | ---: | ---: | :--- |
| `m1a_mpu_activate_3region` | `202` | **`184`** | **`-18 cy`** |
| `m1b_mpu_activate_4region` | `281` | **`273`** | **`-8 cy`** |
| `m4_tim2_irq_to_task_e2e`（`p50/max`） | `2,040` | **`1,800`** | **`-240 cy`（-11.8%）**，ISR 解阻塞 `836 → 618 cy` |
| `m1c_signal_give_to_peer_wake`（`p50`） | `2,684` | **`2,654`** | **`-30 cy`** |
| `m2_svc_clock_now`（`p50`） | `554` | `700` | `+146 cy`（`nm` 实证：`Services::handle` `8.5 KiB` 跨 Crate 未内联进 `__cortexos_syscall`，同时使 Flash 净减 `5.9 KiB`） |
| `m3_queue_send`（`0/64/192/512 B` `p50`） | `2,196 / 2,334 / 2,478 / 2,838` | `2,396 / 2,536 / 2,680 / 3,040` | 线性拷贝斜率完全一致（误差 ≤2 cy），仅恒定 `+200 cy` 跨 Crate SVC 分发帧 |
| `m5_rpc_rtt_64b`（`min / p50`） | `10,990 / 11,608` | `11,474 / 12,120` | `+484 / +512 cy`（+4.4%，4 次 SVC 叠加） |

3. **`app-bench`（Trusted）**：全项与 Phase 1 持平或略优——`context_switch p50 = 516 cy`（原 `520`）、`tim2_irq_to_task avg = 904 cy`（原 `905`）、`queue_e2e = 1,034 cy`（原 `1,043`）、`scheduler_scale (2/8/32 tasks) = 495 / 494 / 494 cy`（`ratio=1000‰`, `likely_o1`），证据：`runs/phase2-closeout/f411-trusted-bench/20261214_204242/`。
4. **板卡恢复**：测试完成后已将 F411 恢复刷写为 `app-protected-ref`（`3A46DB10`）并二次冒烟确认 PASS（`runs/smoke/20261214_204415_b438f8_f411-nucleo/`）。

---

## 四、其他板卡状态说明（透明留档）

- **STM32F407VET6 (C63A)**：全部 4 模式源码（84 MHz HSI PLL 默认 + 可选 `f407-168mhz`、UART4+EXTI0 拆半中断、`fault_uart`、`TIM2`）、寄存器/时钟/向量表审计与 9/9 Release 编译/身份校验均已通过；因当前 F407 硬件暂不可接入，实机采数留待板卡就绪时直接补采，不阻塞 Phase 3。
- **STM32F446RE Nucleo**：现场排查发现上电芯片发热且 SWD 持续返回 `JtagGetIdcodeError`，疑似芯片内部硬件损伤，已停止通电并排除出实验计划。
- **STM32F303VCT6**：具备 8 域 MPU，但主 SRAM 仅 `40 KiB`（+ `8 KiB` CCM），当前未瘦身的受保护模式（内核 `26.8 KiB` + `56 KiB` USER + `8 KiB` MSP）无法装入；留作 **Phase 3B（TCB 瘦身）+ Phase 3D（声明式紧凑 MPU 布局）** 完成后的低内存破界验证靶机。
