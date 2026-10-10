# SESSION_SUMMARY

生成时间：2026-05-25

说明：本文件基于 `.codex-handoff/` 中的恢复资料、当前 Git 状态、项目日志与必要源码整理。未读取原始 rollout JSONL 文件。

## 1. 当前目标

当前主线以上位计划 `CortexOS_plan.md` 为准。CNC 控制默认验证已完成，Phase 2 可按“雕刻机控制桥接主验证样板落地”关闭；下一主线应切到阶段 3：控制类 RTOS 底座扩展。

已确认的当前阶段结论：
- Phase 2 已达到“CortexOS Controller + PC bridge + GRBL”的工程原型闭环完成线。
- `CortexOS_plan.md` 是年度完整主线计划；`Phase2_plan.md` 只是 CNC/GRBL sender 的阶段局部计划。
- 后续重点不应继续扩大 CNC 默认验证，而是提炼通用控制类 APP 模板：通信任务、控制调度任务、状态监控任务、故障处理任务。
- 后续不建议直接进入真实加工文件，应先进入非阻塞优化与分级安全验证：`abort`、回零、主轴控制、长文件传输确认机制、AppUart 高流量鲁棒性。
- 当前仓库工作区有大量未提交修改与新增文件，后续 session 首要任务应是梳理改动、验证、决定提交范围。

## 当前仓库状态

- 接管路径已由用户确认：仓库根目录和工作区均为 `D:\Code\microOS\CortexOS`。
- 当前工作区不是干净状态：tracked 修改、新增源码/脚本/文档/NC 样本、PDF、`codex_recovery.ps1` 和 `host_tests/target` 产物同时存在。
- `.codex-handoff/` 已按用户确认移除；后续不要再依赖该目录作为上下文来源，也不要读取原始 rollout JSONL。
- `SESSION_SUMMARY.md` 是当前接管摘要；`CortexOS_plan.md` 是完整主线计划；`Phase2_plan.md` 只描述 CNC/GRBL sender 阶段局部计划。
- 已在本 session 完成真实硬件验证前的最小验证：host tests 通过，`f411-nucleo`、`f407vet6-c63a`、`f103rct6-generic` 的 release app 构建通过。

## 已验证结论

- CNC 控制默认验证已完成，Phase 2 可按主验证样板完成处理。
- 已验证链路覆盖：只读探测、fake bridge、check mode 文件验证、最小真实运动、hold/resume、120 行 check mode 压力、40 行安全真实运动。
- 当前结论不等同于可直接运行真实加工文件；真实加工文件、回零、主轴和 abort 仍属于后续分级安全验证。
- 年度主线不应停留在 CNC 验证扩展上；下一步应按 `CortexOS_plan.md` 进入阶段 3，提炼控制类 RTOS 底座与通用控制类 APP 模板。
- F407 C63A 是有效的辅助验证路径，但年度主验证平台仍应按 `CortexOS_plan.md` 约束在 F411/F103。

## 不要重复尝试的方案

- 不要继续把“扩大 CNC 默认验证范围”当作当前主线；CNC 默认验证已经完成。
- 不要把 `abort`、`$H` 回零、主轴控制、真实加工文件列为 Phase 2 关闭阻塞项；它们是后续非阻塞增强或分级安全验证。
- 不要直接执行真实加工文件，也不要在未获人工安全确认前发送 `$X`、`$H`、真实 `G0/G1` 或主轴命令。
- 不要把 `Phase2_plan.md` 当作年度上位计划；需要先看 `CortexOS_plan.md`。
- 不要擅自清理或提交 `host_tests/target`、PDF、`codex_recovery.ps1` 等产物/恢复资料；提交前需单独确认范围。
- 不要把 F407 C63A 的 PC bridge 验证误解为 MCU 直连 GRBL 已完成；当前 C63A `CncUart` 未分配第二物理 UART/USB-host 通道。

## 2. 项目背景

`CortexOS` 是面向低端 `Cortex-M` 开发板的 `Rust + no_std` RTOS 原型，不是通用桌面 OS。当前工程目标是先形成可落板、可验证的 RTOS 工程底座，再用真实控制类样板证明系统价值，最终服务于 Rust RTOS 安全性研究。

当前支持/涉及的板卡：
- `board-f411-nucleo`：稳定参考板，支持默认 APP 与 bench。
- `board-f407vet6-c63a`：F407VET6 C63A 板，默认 APP、UART4、LED/PWM、`1h soak` 已验证；近期作为 CNC bridge Controller 做了 Phase 2 收尾验证。
- `board-f103c8-bluepill`：低资源保守 profile，`64K/20K`，不承诺完整 CNC sender runtime。
- `board-f103rct6-generic`：F103RCT6/RC 类实验板，`256K/48K`，早期 Phase 2 CNC bridge 目标板。

工程结构要点：
- 内核层：`src/kernel.rs`、`src/task/`、`src/sync/`、`src/ipc/`、`src/timer/`。
- 平台门面：`src/platform/`。
- 板级实现：`src/bsp/`。
- 应用与样板：`src/app.rs`、`src/cnc_sender.rs`、`src/cnc_gcode.rs`。
- 正式构建入口是 `scripts/build/build_board.ps1`，多板模式下不把裸 `cargo build` 作为正式入口。

## 3. 已完成工作

已完成的阶段性工作：
- 阶段 1 RTOS 底座收尾已完成，F411/F103 默认 APP、bench、soak、host tests 均有历史基线。
- 新增/接入 `board-f407vet6-c63a`，包括 board profile、链接脚本、BSP、UART4 PC10/PC11、PD5 LED、TIM4 CH1..CH4 / PD12..PD15 PWM。
- F407 C63A 已通过 release build、flash、UART4 smoke、LED/PWM 物理复核、`1h soak`。
- F103RCT6 从 C8 `20K RAM` 保守 profile 中拆出，新增 `board-f103rct6-generic` 与 `memory/f103rct6-generic.x`，解决完整 CNC sender runtime 的 RAM 余量问题。
- CNC sender 基础实现已落地：G-code 轻量预处理、静态 job 装载、`CNC CLEAR/LOAD/START/PAUSE/RESUME/ABORT/STAT`、`CNC LINK UART/BRIDGE/STAT`、`CNC RX ...`。
- `scripts/test/cnc_bridge.ps1` 已从 F103 专用命名收口为通用 Controller 命名，保留 F103 参数作为兼容别名。
- 已完成真实 GRBL 只读探测、fake bridge、check mode 文件验证、最小真实运动、hold/resume、长文件 check mode 压力和 40 行安全真实运动压力验证。

关键测试结论：
- `F200Test.nc`：真实 GRBL check mode 下完成 9 行解析/发送，最终 `sent=9`、`acked=9`、`errors=0`。
- `MINIMAL_MOTION_TEST.nc`：check mode 12 行通过；真实 X 轴 `+1mm/-1mm` 低速往返通过。
- `HOLD_RESUME_TEST.nc`：check mode 12 行通过；真实 `CNC PAUSE` / `CNC RESUME` 功能通过。
- `CHECKMODE_STRESS_80.nc` 与 `CHECKMODE_STRESS_120.nc`：C63A bridge 下 check mode 压力验证通过，120 行最终 `completed/idle`、`errors=0`。
- `SAFE_REAL_STRESS_40.nc`：40 行 XY 小范围相对运动真实验证通过，最终 `state=completed machine=idle lines=40 sent=40 acked=40 inflight=0 errors=0`，GRBL 回到 `Idle`。

关键日志路径：
- 120 行 check mode：`runs/cnc_bridge/20260521_131019/checkmode_stress_120.log`
- 40 行真实运动：`runs/cnc_bridge/20260521_132221/safe_real_stress_40.log`

## 4. 当前代码改动

当前工作区未提交，且改动范围很大。删除 `.codex-handoff/` 前读取到的恢复资料显示 tracked diff 约 `54 files changed, 3415 insertions(+), 862 deletions(-)`；另有大量 untracked 文件。

主要代码改动：
- `Cargo.toml`：新增/调整 `board-f407vet6-c63a`、`board-f103rct6-generic` features。
- `build.rs`：按启用 board feature 选择 `memory/<board>.x`，并输出 `board_f103` cfg。
- `src/bsp/mod.rs`：新增 F407 C63A 与 F103RCT6 feature 路由。
- `src/bsp/f407vet6_c63a.rs`：新增 C63A BSP，使用 UART4 PC10/PC11、PD5 LED、TIM4 PWM。
- `src/bsp/f103c8_bluepill.rs`、`src/bsp/f411_nucleo.rs`：扩展多 UART role / CNC UART 相关接口与板级差异。
- `src/platform/uart.rs`：引入 `UartRole::{BootConsole, AppUart, CncUart}`，统一 AppUart / CncUart 门面。
- `src/device/cnc_uart.rs`：新增 CNC UART role 包装。
- `src/cnc_gcode.rs`：新增 G-code 预处理，去注释、转大写、固定长度限制；F103 与非 F103 使用不同 job 容量。
- `src/cnc_sender.rs`：新增/扩展 GRBL sender 状态机、bridge transport、inflight 统计、状态轮询、`[MSG:Pgm End]` 处理、bridge 完成态收敛、尾部 `ok` 不回退 completed。
- `src/app_protocol.rs`：扩展 CNC 命令解析，包含 `CNC START NORESET`、`CNC LINK ...`、`CNC RX ...`。
- `src/app.rs`：默认 APP 增加 CNC 命令处理、健康/统计输出扩展、`ERR line_drop`、bridge 模式裸 GRBL 响应容错。
- `src/main.rs`：默认 APP 任务栈扩展为 RX/CMD/TX/HEALTH/SENDER；F407/F103 sender 栈按板配置。
- `scripts/test/cnc_bridge.ps1`：通用 Controller 参数、check mode、安全门、LOAD 阶段可恢复重试、post-end final status sync、GRBL CR-only 转发、timed controller commands。
- `scripts/test/serial_io_test.ps1`、`scripts/test/cnc_bridge.md`：新增人工串口与 CNC bridge 文档/工具。
- `host_tests/tests/protocol_and_ringbuf.rs`：新增 CNC 命令解析与 G-code 预处理 host tests。

主要新增样本/配置/文档：
- `memory/f407vet6-c63a.x`
- `memory/f103rct6-generic.x`
- `F200Test.nc`
- `MINIMAL_MOTION_TEST.nc`
- `HOLD_RESUME_TEST.nc`
- `CHECKMODE_STRESS_80.nc`
- `CHECKMODE_STRESS_120.nc`
- `SAFE_REAL_STRESS_40.nc`
- `Phase2_plan.md`
- `docs/dev/PHASE2_CNC_TEST_ISSUES.md`
- `docs/release/CNC_MANUAL_DEBUG_GUIDE.md`
- `docs/agent/AGENT_CHECKLIST.md`
- `docs/agent/AGENT_CONSTRAINTS.md`
- `docs/agent/CANDLE2_ANALYSIS_FOCUS.md`
- `docs/agent/CANDLE2_PROTOCOL_ANALYSIS.md`
- C63A 板卡 PDF 资料

需要注意的工作区状态：
- `host_tests/target/...` 下有已修改二进制/构建产物。是否应纳入提交不确定，建议后续先决定是否清理或忽略。
- `.codex-handoff/` 已移除；`codex_recovery.ps1` 仍保留，是否纳入项目提交不确定。
- 部分文档或日志文件曾出现编码/二进制匹配现象，例如 `TEST_LOG.md`、`docs/dev/PHASE2_CNC_TEST_ISSUES.md` 中可能含 NUL 或损坏字符，需后续检查编码完整性。

## 5. 当前问题和阻塞点

当前未发现阻塞 Phase 2 关闭的功能性 blocker。

当前已知问题/风险：
- AppUart 在高流量 bridge 下仍可观察到低频 `rxerr`。40 行真实运动复验中记录 `rxerr=5`，但无 overflow、line_drop 或 sender error。
- 长文件上传目前靠脚本节流和 LOAD 阶段可恢复重试收敛，后续若要承载更大文件或更高吞吐，需要设计明确的传输确认机制，例如序号、校验、批量 ACK 或更可靠物理链路。
- `CNC PAUSE` / `CNC RESUME` 从 host 注入到 Controller 输出 `!` / `~` 存在延迟，功能通过但实时性仍需优化。
- `abort`、`$H` 回零、主轴控制、真实加工文件尚未完成安全验证。
- `board-f407vet6-c63a` 当前 `CncUart` 未分配第二物理 UART/USB-host 通道；C63A 当前 CNC 验证走 PC bridge，不是 MCU 直连 GRBL。
- `board-f103c8-bluepill` 仍是低资源默认 APP profile，不作为完整 CNC sender runtime 目标。
- 工作区改动量大且包含生成产物/恢复资料，提交前需要人工梳理范围。
- 若进入下一主线，应避免把 F407 C63A 的便利验证路径误升格为年度主验证平台；年度主验证平台仍以 `CortexOS_plan.md` 中的 F411/F103 为上位约束。

不确定：
- 旧会话最后是否已完成最终 commit/PR 准备：当前 Git 状态显示未提交，因此结论是不确定。
- `host_tests/target` 中修改是否有意保留：不确定。
- 乱码/编码损坏的历史摘录是否完全覆盖旧会话所有用户意图：不确定；但项目日志与源码状态足以支撑本摘要的 Phase 2 状态判断。

## 6. 关键文件

恢复资料：
- `.codex-handoff/` 已按用户确认移除。
- 本摘要已吸收其中必要恢复信息；后续不要再读取原始 rollout JSONL。

阶段与测试文档：
- `CortexOS_plan.md`
- `README.md`
- `TESTING.md`
- `DEV_LOG.md`
- `TEST_LOG.md`
- `Phase2_plan.md`
- `docs/dev/PROJECT_CONTEXT.md`
- `docs/dev/PHASE2_CNC_TEST_ISSUES.md`
- `docs/release/CNC_MANUAL_DEBUG_GUIDE.md`
- `docs/release/DEVELOPER_GUIDE.md`
- `docs/release/BOARD_PORTING_GUIDE.md`

核心代码：
- `Cargo.toml`
- `build.rs`
- `src/main.rs`
- `src/app.rs`
- `src/app_protocol.rs`
- `src/cnc_gcode.rs`
- `src/cnc_sender.rs`
- `src/platform/uart.rs`
- `src/device/cnc_uart.rs`
- `src/bsp/mod.rs`
- `src/bsp/f407vet6_c63a.rs`
- `src/bsp/f103c8_bluepill.rs`
- `src/bsp/f411_nucleo.rs`

脚本：
- `scripts/config/board_profiles.json`
- `scripts/build/build_board.ps1`
- `scripts/build/flash_board.ps1`
- `scripts/test/cnc_bridge.ps1`
- `scripts/test/serial_io_test.ps1`
- `scripts/test/run_app_smoke.ps1`
- `scripts/test/soak_default_app.ps1`
- `scripts/test/run_multiboard_regression.ps1`

样本：
- `F200Test.nc`
- `MINIMAL_MOTION_TEST.nc`
- `HOLD_RESUME_TEST.nc`
- `CHECKMODE_STRESS_80.nc`
- `CHECKMODE_STRESS_120.nc`
- `SAFE_REAL_STRESS_40.nc`

## 7. 下一步计划

建议后续按以下顺序接管：

1. 重新读取 `CortexOS_plan.md`、`SESSION_SUMMARY.md`、`TESTING.md`、`DEV_LOG.md`、`Phase2_plan.md`、`docs/dev/PHASE2_CNC_TEST_ISSUES.md`，确认“年度主线计划 > Phase 2 局部计划”的优先级。
2. 查看 `git status --short`，先分类 tracked 修改、untracked 源码/文档、untracked 产物、恢复资料。
3. 检查并处理明显不应提交的生成产物，尤其是 `host_tests/target/...`、PDF 生成物、`codex_recovery.ps1`。除已移除的 `.codex-handoff/` 外，其他生成产物先尽量不要移除，除非用户另行确认。
4. 运行最小验证：
   - `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_host_tests.ps1`
   - `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode app`
   - `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f407vet6-c63a -Profile release -Mode app`
   - `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f103rct6-generic -Profile release -Mode app`
5. 将 Phase 2 作为已完成主验证样板进行关闭整理；不要把后续 `abort`、回零、主轴、真实加工文件当作阻塞 Phase 2 的默认任务。
6. 下一主线进入阶段 3：从 CNC bridge 中提炼通用控制类 APP 模板与运行期状态/故障模型。
7. 提交前建议把 Phase 2 代码、C63A board bring-up、文档/测试日志、恢复资料/产物分别拆分审查，避免一个巨型提交混入无关生成文件。

## 8. 给后续 Codex session 的接管提示词

请接管 `D:\Code\microOS\CortexOS`。该路径已由用户确认为仓库根目录和工作区。先读取项目根目录 `CortexOS_plan.md`，这是年度完整主线计划；再读取 `SESSION_SUMMARY.md`、`TESTING.md`、`DEV_LOG.md`、`Phase2_plan.md`、`docs/dev/PHASE2_CNC_TEST_ISSUES.md` 和当前 `git status --short`。不要读取原始 rollout JSONL 文件；`.codex-handoff/` 已移除，不再作为后续上下文来源。

当前项目是 `Rust + no_std` Cortex-M RTOS。CNC 控制默认验证已完成，Phase 2 可按主验证样板完成处理：C63A bridge 已通过只读探测、check mode 文件验证、120 行 check mode 压力、最小真实运动、hold/resume、40 行安全真实运动。下一主线按 `CortexOS_plan.md` 进入阶段 3：控制类 RTOS 底座扩展，提炼通用控制类 APP 模板、诊断状态模型和故障处理模型。不要直接执行真实加工文件；`abort`、回零、主轴、AppUart 低频 `rxerr`、长文件传输确认机制属于后续非阻塞增强或分级安全验证。

工作区有大量未提交修改和 untracked 文件，包含源码、脚本、文档、NC 样本、PDF、`codex_recovery.ps1` 和 `host_tests/target` 产物。接手后先分类改动，不要擅自 revert 用户/旧 session 改动。除已移除的 `.codex-handoff/` 外，其他生成产物先尽量不要移除；提交前需要特别确认哪些生成产物应该排除。

如果需要继续验证，优先运行 host tests 和多板 release app build；真实硬件命令必须遵守安全门：只读探测和 check mode 可作为回归入口，`$X`、`$H`、真实 `G0/G1`、主轴命令必须单独获得人工安全确认。
