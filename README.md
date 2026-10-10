# CortexOS

面向无 `MPU/MMU` 的低端 `Cortex-M` 开发板的 `no_std` RTOS 原型工程。当前主线目标是：
- 形成稳定的多板 RTOS 工程底座
- 提供可直接落板的默认 APP：`UART` 行协议收发、`LED/PWM` 控制、状态回传

## 当前支持

| Board Profile | Target | 当前状态 | 默认 UART | LED | PWM |
|---|---|---|---|---|---|
| `board-f411-nucleo` | `thumbv7em-none-eabihf` | 默认 APP 的 build / smoke / `1h soak` 已复验；bench current-head 采集已重新打通 | `USART2 PA2/PA3` | `PA5` | `TIM1 CH1 / PA8` |
| `board-f407vet6-c63a` | `thumbv7em-none-eabihf` | 新增 F407VET6 C63A profile；release build / flash / UART4 smoke / LED-PWM 物理复核 / `1h soak` 已通过 | `UART4 PC10/PC11` | `PD5` | `TIM4 CH1..CH4 / PD12..PD15` |
| `board-f103c8-bluepill` | `thumbv7m-none-eabi` | 默认 APP 的 build / smoke 已复验；`900s soak` 与 `1h soak` 当前 HEAD 已通过，残余表现收敛为可恢复的低频 `ERR line_drop` 重试 | `USART1 PA9/PA10` | `PC13` | `TIM1 CH1 / PA8` |
| `board-f103rct6-generic` | `thumbv7m-none-eabi` | `STM32F103RCT6` 实验板；`256K/48K` profile；当前 Phase 2 CNC bridge 目标板 | `USART1 PA9/PA10` | `PC13` | `TIM1 CH1 / PA8` |

说明：
- `bench` 当前只绑定 `board-f411-nucleo`
- `board-f407vet6-c63a` 当前完成默认 APP bring-up 与 `1h soak`；`CncUart` 暂未分配第二物理 UART/USB-host 通道
- `board-f103c8-bluepill` 的链接脚本按保守值固定为 `FLASH=64K`、`RAM=20K`
- `board-f103rct6-generic` 使用独立链接脚本，按 `FLASH=256K`、`RAM=48K`
- 详细测试结论、样本目录和通过情况见 `TESTING.md`

## 仓库结构

### 根目录
- `src/`: RTOS 核心、平台门面、BSP、默认 APP、bench
- `memory/`: 各板链接脚本
- `host_tests/`: 宿主侧协议 / ring buffer 测试
- `scripts/`: 构建、烧录、测试、bench、板配置脚本
- `runs/`: smoke / soak / build / flash / bench / regression 产物
- `docs/release/`: 面向使用者与维护者的正式说明文档
- `docs/dev/`: 架构、阶段计划、技术状态、开发专题文档
- `README.md`: 发布入口文档
- `TESTING.md`: 测试规范与当前通过情况
- `DEV_LOG.md`: 结构与实现变更日志
- `TEST_LOG.md`: 验证与验收日志

### 代码层次
- `src/arch/cortex_m/`: Cortex-M 启动与上下文切换汇编
- `src/kernel.rs`: 内核门面、系统健康、看门狗协调
- `src/platform/`: UART / watchdog / diagnostics / controls 门面
- `src/bsp/`: 各板 BSP 与 HAL/PAC 绑定
- `src/task/`: TCB、调度器、上下文、任务诊断
- `src/timer/`: SysTick、软定时器、硬件定时器
- `src/sync/`: `IrqMutex`、`BlockingMutex`、`Semaphore`、`Event`
- `src/ipc/`: ring buffer、消息队列
- `src/device/`: 板无关设备封装
- `src/app.rs`: 默认 UART 控制 APP
- `src/bench.rs`: RTOS 性能基准固件

## 系统能力
- 调度：`priority bitmap + ready queue`
- 超时：`timeout wheel`
- idle：不入 ready queue，不参与时间片
- 健康监控：任务心跳、栈水位、任务运行 tick、trace 计数器、reset reason
- 生存性：默认 `release` 非 bench 固件启用 `IWDG`
- 默认 APP 通信链路：RX IRQ -> ring buffer -> `uart_rx_task` -> 命令队列 -> `app_cmd_task` -> TX 队列 -> `uart_tx_task`
- 阶段 1 基础接口收口：默认 APP 启动入口固定为 `app::register_default_app(DefaultAppStacks)`，`app/platform/device/driver` 侧维持 `unsafe` 禁止区

## Quickstart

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
- bench 固件入口在 `src/bench.rs`
- bench 当前只对 `board-f411-nucleo` 提供入口保证
- bench 的详细指标、脚本用法和最新状态以 `scripts/bench/collect_release_bench.md` 与 `TESTING.md` 为准

## 补充文档
- `docs/release/USER_GUIDE.md`: 面向使用者和应用开发者
- `docs/release/DEVELOPER_GUIDE.md`: 面向维护者与二次开发者
- `docs/release/BOARD_PORTING_GUIDE.md`: 新增开发板方法
- `docs/dev/RTOS_TECHNICAL_STATUS.md`: 当前 RTOS 技术状态
- `docs/dev/RTOS_ARCHITECTURE_DIAGRAMS.md`: 模块关系图与数据流图

## 当前已知限制
- `board-f407vet6-c63a` 当前已完成默认 APP 路径与 `1h soak`；CNC 直连和 bench 尚未纳入该板验收范围
- `F103` 当前 HEAD 的 `1h soak` 已通过，但串口物理链路上仍可观察到低频 `ERR line_drop`；当前通过显式 NAK + 受控重试完成恢复，后续可继续优化物理链路鲁棒性
- `F411/F103/F407` 的 `LED/PWM` 人工物理复核已完成；F407 复核口为 `PD5` 与 `TIM4 CH1..CH4 / PD12..PD15`
- `24h soak` 当前不作为阶段阻塞项，仅作为后续长稳样本积累
