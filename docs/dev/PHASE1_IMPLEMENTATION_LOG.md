# 阶段 1 实施日志

## 1. 文档目的
本文档记录本轮阶段 1 实施中实际完成的工作、涉及文件、验证结果和残余问题。它面向：
- 项目负责人
- 后续接手实现或复验的开发者
- 需要快速了解“这轮到底改了什么”的协作者

## 2. 本轮目标
本轮执行的阶段 1 工作，重点是把当前工程底座从“可运行”收口为“边界更清楚、入口更正式、双板基线可复验”的状态。具体目标有四项：
- 收口默认 APP 的 boot-facing 接口
- 扩大 `unsafe` 禁止区，明确安全边界
- 修正脚本和文档中的正式入口定义
- 用双板 smoke / soak / regression 对阶段 1 基线重新验收

## 3. 代码侧变更

### 3.1 默认 APP 启动入口收口
涉及文件：
- `src/app.rs`
- `src/main.rs`

变更内容：
- 把默认 APP 的启动注册接口固定为：
  - `app::register_default_app(DefaultAppStacks) -> Option<DefaultAppTaskSet>`
- `main.rs` 不再直接散落创建四个默认 APP 任务，而是：
  - 准备静态栈
  - 调用 `app::register_default_app(...)`
  - 仅负责启动编排和日志打印

收益：
- 默认 APP 的启动逻辑被收口到 `app.rs`
- `main.rs` 更接近“框架启动器”，不是默认 APP 细节的承载点
- 为后续阶段把业务样板替换成雕刻机桥接版本提供稳定接口

### 3.2 `unsafe` 禁止区扩大
涉及文件：
- `src/app.rs`
- `src/app_protocol.rs`
- `src/platform/mod.rs`
- `src/platform/controls.rs`
- `src/platform/diagnostics.rs`
- `src/platform/uart.rs`
- `src/platform/watchdog.rs`
- `src/device/mod.rs`
- `src/device/adc.rs`
- `src/device/gpio.rs`
- `src/device/pwm.rs`
- `src/device/timer.rs`
- `src/device/uart.rs`
- `src/driver/mod.rs`
- `src/driver/encoder.rs`
- `src/driver/motor.rs`
- `src/driver/sensor.rs`

变更内容：
- 对上述模块增加 `#![forbid(unsafe_code)]`

收益：
- 默认 APP / platform / device / driver 侧形成编译期硬边界
- 后续阶段如果有人尝试把 `unsafe` 重新带回这些区域，编译会直接失败
- 为后续研究阶段的 `unsafe inventory` 和 TCB 识别提供更干净的边界

### 3.3 bench 脚本多探针支持
涉及文件：
- `scripts/bench/collect_release_bench.ps1`
- `scripts/bench/collect_release_bench.md`

变更内容：
- 为 `collect_release_bench.ps1` 增加 `-Probe`
- `probe-rs download` / `probe-rs reset` 现在都能显式传 `--probe`
- bench 脚本文档同步加入多探针使用方法，并明确 bench 前必须先按 `Mode bench` 构建镜像

收益：
- 双探针同时在线时，bench 采集脚本不再进入交互式 probe 选择
- 形式上与 `flash_board.ps1` / `run_app_smoke.ps1` / `run_multiboard_regression.ps1` 保持一致

## 4. 文档侧变更

### 4.1 发布入口与测试文档收口
涉及文件：
- `README.md`
- `TESTING.md`

变更内容：
- 明确正式构建入口是 `scripts/build/build_board.ps1`
- 移除把 `cargo build` / `cargo build --release` 作为正式多板入口的表述
- 更新双板当前串口、probe、smoke、短时 soak、regression 结果
- 新增阶段 1 当前的残余事项说明：
  - `F103 UART` 长时抗干扰继续观察
  - `F411 bench` 当前硬件复验出现一次停在 `context-switch` 阶段后的现象

### 4.2 使用者 / 开发者文档同步
涉及文件：
- `docs/release/USER_GUIDE.md`
- `docs/release/DEVELOPER_GUIDE.md`
- `docs/dev/PROJECT_CONTEXT.md`

变更内容：
- 使用者文档改为脚本化构建 / 烧录 / smoke 路径
- 开发者文档更新默认 APP 的启动注册模型
- `PROJECT_CONTEXT.md` 的构建描述同步到当前多板脚本模型

### 4.3 阶段 1 专项文档
新增文件：
- `docs/dev/PHASE1_BOUNDARY_RULES.md`
- `docs/dev/PHASE1_IMPLEMENTATION_LOG.md`
- `docs/dev/PHASE1_NEW_CONTENTS.md`

用途：
- 明确阶段 1 已冻结的边界
- 记录本轮实现日志
- 给非负责人或后续接手者提供“新引入内容到底是什么”的说明

## 5. 实际验证

### 5.1 构建与脚本
执行并通过：
- `scripts/build/build_board.ps1 -Board f411-nucleo -Profile debug -Mode app`
- `scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode app`
- `scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode bench`
- `scripts/build/build_board.ps1 -Board f103c8-bluepill -Profile release -Mode app`
- `scripts/test/run_host_tests.ps1`
- `scripts/test/run_multiboard_regression.ps1 -SkipSmoke`

对应产物：
- `runs/build/20260418_225340_f411-nucleo_debug_app/`
- `runs/build/20260418_225340_f411-nucleo_release_app/`
- `runs/build/20260418_225340_f103c8-bluepill_release_app/`
- `runs/build/20260418_230351_f411-nucleo_release_bench/`
- `runs/regression/20260418_225401/`
- `runs/regression/20260418_232329/`

### 5.2 F411 板级验证
执行并通过：
- smoke：`runs/smoke/20260418_225446_f411-nucleo/`
- `120s soak`：`runs/soak/20260418_phase1_f411_120s/`

关键结果：
- `269/269` 命令通过
- `fault=0`
- `max_stale=0`
- `max_rx_overflow=0`
- `max_tx_overflow=0`
- `max_cmd_drop=0`

### 5.3 F103 板级验证
执行并通过：
- smoke：`runs/smoke/20260418_225519_f103rct6-generic/`
- `120s soak`：`runs/soak/20260418_phase1_f103_120s/`

关键结果：
- `284/284` 命令通过
- `fault=0`
- `max_stale=0`
- `max_rx_overflow=0`
- `max_tx_overflow=0`
- `max_cmd_drop=0`

### 5.4 bench 当前状态
执行：
- `scripts/bench/collect_release_bench.ps1 -Port COM6 -Probe 0483:374b:02290191523200213638414B -Runs 1`

结果：
- 多探针 probe 选择问题已经修复
- 当前采样目录：`runs/bench/20260418_230359/`
- 本轮日志可看到：
  - `boot ok (F411)`
  - `bench: task_a entered`
  - `bench: context-switch start`
  - `bench: task_b entered`
- 但未看到 `bench complete`

结论：
- bench 构建入口和采集入口可用
- 当前硬件复验存在一次运行停在 `context-switch` 阶段后的现象
- 该问题不阻塞默认 APP 主线和阶段 1 底座收口，但必须进入后续问题列表

### 5.5 2026-04-20 收尾补充
执行并通过：
- `scripts/test/run_host_tests.ps1`
- `scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode app`
- `scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode bench`
- `scripts/build/build_board.ps1 -Board f103rct6-generic -Profile release -Mode app`
- `scripts/test/run_app_smoke.ps1 -Board f411-nucleo -Port COM6 -Probe 0483:374b:02290191523200213638414B -Flash`
- `scripts/test/soak_default_app.ps1 -Board f411-nucleo -Port COM6 -Probe 0483:374b:02290191523200213638414B -DurationSec 3600`
- `scripts/test/run_multiboard_regression.ps1 -SkipSmoke`

对应产物：
- `runs/build/20260420_112714_f411-nucleo_release_app/`
- `runs/build/20260420_113211_f411-nucleo_release_bench/`
- `runs/build/20260420_112714_f103rct6-generic_release_app/`
- `runs/smoke/20260420_113043_f411-nucleo/`
- `runs/soak/20260420_113744/`
- `runs/regression/20260420_113629/`

关键结果：
- `F411` smoke 通过
- `F411` 当前 HEAD `1h soak` 通过：`7969/7969` 命令通过，`fault=0`、`max_stale=0`、overflow=`0`、`cmd_drop=0`
- compile-only regression 通过

同时复验：
- `scripts/bench/collect_release_bench.ps1 -Port COM6 -Probe 0483:374b:02290191523200213638414B -Runs 1`
- 当前采样目录：`runs/bench/20260420_113220/`
- 本轮日志仍停在：
  - `bench: task_a entered`
  - `bench: context-switch start`
  - `bench: task_b entered`
- 仍未看到 `bench complete`

本轮未完成项：
- `F103` current-head smoke / `1h soak` 当时尚未重跑；后续补测结果见下文更新
- 双板 `LED/PWM` 物理复核无法自动化，仍需人工目视 / 示波器记录

### 5.6 2026-04-20 F103 current-head 继续复验
执行：
- `scripts/test/run_app_smoke.ps1 -Board f103rct6-generic -Port COM19 -Probe 0483:3748: -Flash`
- `scripts/test/soak_default_app.ps1 -Board f103rct6-generic -Port COM19 -Probe 0483:3748: -DurationSec 3600`

对应产物：
- `runs/smoke/20260420_130421_f103rct6-generic/`
- `runs/soak/20260420_130430/`

结果：
- smoke 通过
- `1h soak` 失败：
  - `commands_sent=3895`
  - `commands_failed=497`
  - `fault=0`
  - `max_stale=0`
  - `max_rx_overflow=4325`

日志形态：
- 大约 `47min` 后 `rx` 计数停止增长
- 随后命令持续匹配失败
- `rxov` 持续上升，说明当前更像 UART/RX 接收路径的长时退化，而不是短时 smoke 回归失败

## 6. 当前判断
本轮阶段 1 已经完成了以下关键收口：
- 默认 APP 启动接口收口
- `unsafe` 禁止区扩大
- 正式构建入口与脚本文档统一
- 双板 APP 基线重新复验
- 多探针 bench 脚本入口修正

截至 `2026-04-20` 的更新判断：
- 阶段 1 的 current-head 自动化收尾已完成大部分闭环
- `F411` 默认 APP 当前 HEAD smoke / `1h soak` 已补齐，`24h soak` 明确降为非阻塞样本
- 但阶段 1 还不能正式宣告完成，真实阻塞项有两个：
  - `F411 bench` 当前硬件复验中的运行停滞还需要单独定位
  - `F103` current-head `1h soak` 已失败，仍需单独定位长时 UART/RX 退化
- 另外还有一项人工收尾：
  - 双板 `LED/PWM` 物理复核仍待人工目视 / 示波器记录

## 7. 一句话总结
本轮阶段 1 的主要结果不是新增 RTOS 功能，而是：

**让默认 APP、平台门面、设备包装、正式脚本入口和阶段 2 可依赖的输入边界都收口到一个更稳定、更可交接的工程状态。**

## 8. 后续收尾结果补记
在本文件形成后的继续复验中，阶段 1 的原阻塞项已继续关闭：

- `F411 bench` 已重新打通
- 双板 `LED/PWM` 人工物理复核已通过
- `F103 1h soak` 已通过“显式 `ERR line_drop` + 上位机受控重试”闭环

当前更准确的口径应为：
- 阶段 1 自动化阻塞项已关闭
- 后续保留项为非阻塞优化：
  - `24h soak` 样本积累
  - 继续降低 F103 串口链路误码与重试次数
