# CortexOS

面向 `Cortex-M` 开发板的 Rust `no_std` RTOS 工程，提供抢占式多任务、同步通信、健康监控、多板 BSP 和可直接落板的 UART 控制 APP。系统保留无 MPU 的低资源可信兼容模式，并提供显式启用的 F411 原生 MPU 受保护参考配置。

**截至 2026-12-02，F411 `protected-reference` 已完成原生 MPU 首版验收与 N25 终签。** 该配置运行命令、RX、TX、健康四个非特权生产任务及 Idle，通过私有内存域与受控 SVC 服务访问系统资源。默认 `app` 与 `bench` 继续使用可信任务；CNC/Fake Bridge 专属功能列为可选扩展。整体架构、配置关系和工程状态见 [CortexOS v1.0 最终架构与工程状态](docs/dev/CORTEXOS_V1_ARCHITECTURE_AND_STATUS.md)，验收依据见 [最终验收与 N25 终签报告](docs/dev/MPU_FINAL_SIGNOFF_REPORT_2026-12-02.md)。

文档更新：2026-12-03；本页验收状态以 2026-12-02 冻结候选为准。

## 当前支持

| Board Profile | Target | 当前状态 | 默认 UART | LED | PWM |
|---|---|---|---|---|---|
| `board-f411-nucleo` | `thumbv7em-none-eabihf` | 默认可信 APP 的 build / smoke / `1h soak` 与 bench 保持兼容；显式 `protected-reference` 已完成原生 MPU 首版终签 | `USART2 PA2/PA3` | `PA5` | `TIM1 CH1 / PA8` |
| `board-f407vet6-c63a` | `thumbv7em-none-eabihf` | Release build / flash / UART4 smoke / LED-PWM 物理复核 / `1h soak` 已通过 | `UART4 PC10/PC11` | `PD5` | `TIM4 CH1..CH4 / PD12..PD15` |
| `board-f103c8-bluepill` | `thumbv7m-none-eabi` | 默认 APP 的 build / smoke 已复验；既有 `900s soak` 与 `1h soak` 通过，仍有可恢复的低频 `ERR line_drop` | `USART1 PA9/PA10` | `PC13` | `TIM1 CH1 / PA8` |
| `board-f103rct6-generic` | `thumbv7m-none-eabi` | `STM32F103RCT6` 实验板；`256K/48K` profile；既有 Phase 2 CNC bridge 目标板 | `USART1 PA9/PA10` | `PC13` | `TIM1 CH1 / PA8` |

说明：

- `bench` 当前只绑定 `board-f411-nucleo`，具有独立可信配置身份；其他板型及 F411 默认入口保留无 MPU 兼容模式。
- 原生 MPU 首版实机签收对象为 STM32F411RE；多板构建通过与各板既有 APP 样本分别记录，详见 [TESTING.md](TESTING.md)。
- `board-f407vet6-c63a` 当前完成默认 APP bring-up 与 `1h soak`；`CncUart` 暂未分配第二物理 UART/USB-host 通道。
- `board-f103c8-bluepill` 的链接脚本固定为保守配置 `FLASH=64K`、`RAM=20K`。
- `board-f103rct6-generic` 使用独立链接脚本，配置为 `FLASH=256K`、`RAM=48K`。

## 配置与固件用途

| 模式 | 组成与用途 | 状态 |
|---|---|---|
| `app` | 默认可信 APP；UART 行协议、LED/PWM、状态回传 | 保持多板兼容，未自动切换为 MPU 配置 |
| `bench` | 独立可信性能基准固件 | F411 入口保证，使用专用采集脚本 |
| `protected-reference` | F411 四个非特权 worker + Idle；单应用 UART、复制通信、健康与 watchdog | 原生 MPU 首版已签收；普通 Release `3F158DE1`、普通 Debug `569F04B6` |
| `protected-reference-timing` | 参考配置的独立计时镜像 | Release `71F52ACA` 用于 N22 路线 1 物理时序验收 |
| `protected-app` | 含 Sender 的五 worker CNC 配置 | F411 显式可选配置；保留既有串口、容量及 PC Fake Bridge 实验结果，N14 为 `OPTIONAL` |
| `protected-app-timing` | 历史五 worker CNC 计时配置，独立 role8 | 与本次签收的 `protected-reference-timing` 分开记录 |
| `mpu-probe`、`reference-fault-probe`、`context-probe` | 权限、故障、上下文与 FP 等专用验证镜像 | 使用各自验证入口与身份；故障和上下文派生镜像支撑首版验收 |
| `mpu-layout`、`mpu-entry-layout` | 链接、布局和调用栈静态审计 | 仅供静态审计，不运行 APP，禁止烧录 |

普通参考配置的 smoke/soak 须显式选择 `-Mode protected-reference` 与匹配的 `-BuildMeta`；旧 CNC 配置使用 `-Mode protected-app`。镜像身份、用途与哈希由正式入口核对。具体参数见 [构建入口](scripts/build/build_board.md#cnc-独立参考配置)、[smoke](scripts/test/run_app_smoke.md) 和 [soak](scripts/test/soak_default_app.md)。

## 原生 MPU 首版验收结果

N01–N25 共 25 个编号，其中 **24 项必选任务已关闭，包含 N25 终签；N14 及 CNC/Fake Bridge 专属子项为 `OPTIONAL`**。结果绑定 168 项生产构建输入以及对应不可变镜像；详细用例、失败和替代证据见 [终签报告](docs/dev/MPU_FINAL_SIGNOFF_REPORT_2026-12-02.md)。

| 验证类别 | 2026-12-02 终签结果 |
|---|---|
| 宿主测试 | 86 套件、813 用例通过 |
| 原调度契约 | Debug/Release 各 13 项确定性用例 + 1 项真实闭环通过，契约差异 0 |
| MPU QEMU | 466 次执行中 464 次通过、2 次历史失败保留；包括 14 项 10,000 次交错压力套件的双 Profile 验证 |
| 多板与 Bench 构建 | 7/7 通过；F103 Debug 与实体 smoke 两项非必选跳过独立记录 |
| 普通 Release 长稳 | 连续 3,600 s、29,676 次 STAT，0 错误/丢包/陈旧/栈告警 |
| 普通 Debug | 60 s 基线与真实串口 `TxReady` 背压通过 |
| 故障与上下文 | 43/43 格 F411 故障矩阵通过；包含 35 格无 watchdog 稳定停机至少 10 s、8 格 IWDG 复位恢复；另有 1 个上下文/FP/真实嵌套 IRQ 镜像通过 |
| 健康监控 | 成员心跳丢失和健康任务停滞两类停止喂狗、IWDG 复位及复位后恢复通过；五角色栈采样轮次通过 |
| 资源 | MSP 静态上界 Release `4,304 B` / Debug `7,848 B`，容量 `8,192 B`；实机水位分别 `3,096 B` / `6,620 B` |
| N22 物理时序 | 在已确认的路线 1 验收口径下，关中断 `77.93 μs`、单次 SVC 自身处理 `80.88 μs`、可运行调度等待 `8,458.87 μs`，分别满足 `100 μs / 100 μs / 20 ms` 门槛 |

N22 使用 `protected-reference-timing` 的四类 F411 HIL 负载、LSE 捕获和 NTS 标定；QEMU 的 `host`/`instruction` 时钟用于功能验证。时序定义及条件见 [N22 路线 1 报告](docs/dev/N22_ROUTE1_TIMING_REPORT_2026-12-02.md)。

2026-12-02 收尾时，板上已恢复普通 Release `protected-reference`，ELF SHA-256 为 `3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92`。全 Flash 回读 `123,592 / 123,592 B` 一致，严格启动和收尾在线 5 命令 smoke 均通过。该记录对应当日验收结束状态。

## 仓库结构

### 根目录

- `src/`：RTOS 核心、平台门面、BSP、默认 APP、受保护任务与 bench。
- `memory/`：各板链接脚本。
- `host_tests/`：协议、ring buffer、保护模型、服务契约和其他宿主测试。
- `scripts/`：构建、烧录、测试、bench、板配置脚本。
- `runs/`：不可变构建快照、原始日志、smoke/soak、资源/时序及验收证据。
- `docs/release/`：面向使用者与维护者的说明文档。
- `docs/dev/`：架构、技术状态、开发专题和验收文档。
- `README.md`：工程入口文档。
- `TESTING.md`：测试规范与通过情况。
- `DEV_LOG.md`、`TEST_LOG.md`：实现变更与验证历史。

### 代码层次

- `src/arch/cortex_m/`：Cortex-M 启动、MPU、系统调用与上下文切换。
- `src/kernel.rs`：内核门面、系统健康、看门狗协调。
- `src/platform/`：UART / watchdog / diagnostics / controls 门面。
- `src/bsp/`：各板 BSP 与 HAL/PAC 绑定。
- `src/task/`：TCB、调度器、任务域、授权、等待、消息/RPC 与受控服务。
- `src/timer/`：SysTick、软定时器、硬件定时器。
- `src/sync/`：`IrqMutex`、`BlockingMutex`、`Semaphore`、`Event` 等可信兼容接口。
- `src/ipc/`：ring buffer、消息队列。
- `src/device/`：板无关设备封装。
- `src/app.rs`：默认可信 UART 控制 APP。
- `src/reference_app.rs`、`src/reference_boot.rs`：四任务受保护参考装配与启动。
- `src/protected_startup.rs`：受保护配置的共享生产启动编排。
- `src/bench.rs`：RTOS 性能基准固件。

## 系统能力

- 调度：`priority bitmap + ready queue`；超时管理使用 `timeout wheel`；Idle 不入 ready queue、不参与时间片。
- 可信兼容：保留既有同步、IPC 和多板默认 APP；默认 APP 启动入口为 `app::register_default_app(DefaultAppStacks)`。
- 内存保护：F411 受保护任务使用私有 arena、栈 guard 和非特权执行，任务切换安装当前域 MPU 映射。
- 受控服务：SVC 固定 ABI、逐任务静态授权、完整用户缓冲区检查、有界复制消息/RPC 和 UART 服务。
- 等待语义：受保护服务共用等待记录，支持严格截止、唯一完成和旧完成拒绝；旧可信同步接口保持原有契约。
- 输出：可靠业务记录与可计数丢弃的诊断日志分离，TX 在背压下保留待发记录并按规则公平消费。
- 健康监控：任务心跳、有界栈水位采样、任务运行 tick、trace 计数器和 reset reason；普通参考配置由受控健康服务决定喂狗。
- 故障处理：记录首故障、进行有界诊断并停止业务执行；根据镜像配置稳定停机或由 IWDG 整机复位。
- 上层 `app/platform/device/driver` 维持 `unsafe` 禁止区，硬件访问经明确的平台与 BSP 边界组织。

## Quickstart

以下保留默认可信 APP 与 Bench 的现有入口。使用受保护参考配置时，按上方配置说明显式选择 `protected-reference` 及匹配构建回执。

### 1. 正式构建入口

当前仓库的正式构建入口是板级脚本；`cargo build` / `cargo build --release` 不再作为多板模式下的正式入口。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile debug -Mode app
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode app
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode bench
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f407vet6-c63a -Profile release -Mode app
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f103c8-bluepill -Profile release -Mode app
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f103rct6-generic -Profile release -Mode app
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_host_tests.ps1
```

### 2. 按板烧录

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/flash_board.ps1 -Board f411-nucleo -Image target/thumbv7em-none-eabihf/release/CortexOS -Probe 0483:374b:02290191523200213638414B -ResetAfter
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/flash_board.ps1 -Board f407vet6-c63a -Image target/thumbv7em-none-eabihf/release/CortexOS -Probe c251:f001:FS-00000000 -ResetAfter
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/flash_board.ps1 -Board f103rct6-generic -Image target/thumbv7m-none-eabi/release/CortexOS -Probe 0483:3748: -ResetAfter
```

### 3. 默认 APP 烟雾测试

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_app_smoke.ps1 -Board f411-nucleo -Port COM6 -Probe 0483:374b:02290191523200213638414B -Flash
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_app_smoke.ps1 -Board f407vet6-c63a -Port COM21 -Probe c251:f001:FS-00000000 -ResetBeforeCapture -RequireBootBanner
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_app_smoke.ps1 -Board f103rct6-generic -Port COM14 -Probe 0483:3748: -Flash
```

### 4. 默认 APP soak

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/soak_default_app.ps1 -Board f411-nucleo -Port COM6 -Probe 0483:374b:02290191523200213638414B -NoFlash -DurationSec 120
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/soak_default_app.ps1 -Board f103rct6-generic -Port COM14 -Probe 0483:3748: -NoFlash -DurationSec 120
```

### 5. bench 采集

bench 镜像必须先按 `Mode bench` 构建，再执行采集脚本；多探针场景下显式传 `-Probe`。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode bench
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/bench/collect_release_bench.ps1 -Port COM6 -Probe 0483:374b:02290191523200213638414B -Runs 10
```

### 6. 多板回归

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_multiboard_regression.ps1 -SkipSmoke
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_multiboard_regression.ps1 -SmokeBoardPorts "f411-nucleo:COM6","f103rct6-generic:COM14" -SmokeBoardProbes "f411-nucleo:0483:374b:02290191523200213638414B","f103rct6-generic:0483:3748:" -FlashOnSmoke true
```

## 默认 APP 使用方法

串口协议为 ASCII 行协议，以 `\r\n` 结束。

支持命令：

- `PING` -> `PONG`
- `ECHO <text>` -> 返回 `<text>`
- `LED ON|OFF|TOGGLE` -> 控制板级 LED
- `PWM <0-100>` -> 设置 PWM 占空比
- `STAT` -> 返回健康快照摘要

补充行为：

- 当 UART 接收链路检测到受损行时，默认 APP 会返回 `ERR line_drop`
- 上位机或测试脚本应将其视为瞬时链路错误，并对当前命令做受控重试

开发约束：

- 不使用堆，任务、队列、缓冲区均为静态分配
- 上层 APP 不直接操作 HAL 类型，统一经 `platform` / `device` / `bsp` 边界访问
- 新板接入优先按 `docs/release/BOARD_PORTING_GUIDE.md` 扩展 `board profile`

## bench 使用说明

- bench 固件入口在 `src/bench.rs`。
- bench 当前只对 `board-f411-nucleo` 提供入口保证。
- 详细指标、脚本用法和状态以 [bench 采集说明](scripts/bench/collect_release_bench.md) 与 [TESTING.md](TESTING.md) 为准。

## 补充文档

- [CortexOS v1.0 最终架构与工程状态](docs/dev/CORTEXOS_V1_ARCHITECTURE_AND_STATUS.md)：首版最终配置、运行机制、资源、验收和后续范围。
- [原生 MPU 首版最终验收与 N25 终签报告](docs/dev/MPU_FINAL_SIGNOFF_REPORT_2026-12-02.md)：2026-12-02 冻结候选与逐项验收结论。
- [原生 MPU 验证报告](docs/dev/MPU_NATIVE_VALIDATION.md)：实施、失败、修复和实验历史，末尾追加终签结论。
- [原生 MPU 架构基线](docs/dev/MPU_NATIVE_ARCHITECTURE.md)、[实施 TODO 与验收手册](docs/dev/MPU_IMPLEMENTATION_TODO.md)：保留哈希不变的冻结设计与验收要求；其中实施期状态按对应日期阅读。
- [MPU 资源预算](docs/dev/MPU_RESOURCE_BUDGET_v1.md)：布局与资源审查过程；最终普通/计时镜像预算与实机水位对应关系见终签报告 §2。
- [用户指南](docs/release/USER_GUIDE.md)、[开发者指南](docs/release/DEVELOPER_GUIDE.md)、[板级移植指南](docs/release/BOARD_PORTING_GUIDE.md)。
- [RTOS 技术状态](docs/dev/RTOS_TECHNICAL_STATUS.md)、[模块关系与数据流](docs/dev/RTOS_ARCHITECTURE_DIAGRAMS.md)。

## 当前边界与后续工作

- **默认配置与静态任务**：默认 `app` 和 Bench 仍创建可信任务。受保护任务当前采用启动期静态配置；F411 默认模式切换、动态受保护任务创建/删除、通用协作退出和故障域恢复列入后续工作。
- **首版保护范围**：已验证 Cortex-M4 CPU 内存权限、静态多任务和受控服务。DMA 隔离、设备安全停机、实体 CNC 运动及形式化证明不属于首版签收范围；IWDG 整机复位与单任务故障恢复是不同能力。
- **可选 CNC**：`protected-app`、旧 `protected-app-timing` 和 [PC Fake Bridge](scripts/test/cnc_bridge.md) 保留独立实验记录。已有双容量边界、明确拒绝后新作业及控制实验，最终四任务参考配置的签收不扩展为 N14 的关闭。`-CapacityFixture` 仅用于 PC Fake GRBL；未知完成的有副作用请求不自动重放。
- **健康输出按模式区分**：参考配置为四 worker + Idle，共五个 TASK 角色、四个成员心跳；旧 CNC 配置为五 worker + Idle，共六个 TASK 角色。`-FullHealth` 使用对应模式的协议，原六 TASK 描述只适用于旧 CNC 配置。
- **历史失败与测试尺度**：QEMU 终签统计保留 2 次失败，其他停止样本按报告登记；新样本通过不改写旧结果。F411 一小时联合负载已完成，`24h soak` 作为后续样本积累。单次 SVC 自身处理指标与端到端等待时间分别解释。
- **其他板型与物理输出**：F407 的 CNC 直连和 Bench 尚未纳入该板验收；F103 既有默认 APP 仍有可恢复的低频串口 `ERR line_drop`。既有可信 APP 的 F411/F103/F407 LED/PWM 人工复核记录保留，F407 复核口为 `PD5`、`TIM4 CH1..CH4 / PD12..PD15`；12 月 2 日受保护参考配置的控制引脚证据为寄存器和端点观测，不作为光学 LED 或外部示波器 PWM 波形测量。
