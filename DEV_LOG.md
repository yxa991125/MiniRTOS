# 开发日志

## 2026-04-15 文档与目录整理
- 新增 `docs/` 分层：`docs/release/`、`docs/dev/`、`docs/agent/`、`docs/data/`
- 根目录只保留发布入口文档：`README.md`、`TESTING.md`
- 历史协作文档迁移到 `docs/agent/`
- 原始分析材料迁移到 `docs/data/`
- 修复 `docs/dev/PLAN.md` 的 UTF-8 编码问题，保留为当前多板封装计划文档

## 2026-04-15 产物目录收口
- 新增统一产物根目录 `runs/`
- 历史目录迁移如下：
  - `app_soak_runs` -> `runs/soak`
  - `app_smoke_runs` -> `runs/smoke`
  - `bench_runs` -> `runs/bench`
  - `board_builds` -> `runs/build`
  - `board_flash_runs` -> `runs/flash`
  - `regression_runs` -> `runs/regression`

## 2026-04-15 脚本目录重组
- `scripts/build/`: `build_board.ps1`、`flash_board.ps1`、`new_board_scaffold.ps1`
- `scripts/test/`: `run_app_smoke.ps1`、`run_host_tests.ps1`、`run_multiboard_regression.ps1`、`soak_default_app.ps1`、`start_24h_soak.ps1`
- `scripts/bench/`: `collect_release_bench.ps1`
- `scripts/config/`: `board_profiles.json`
- `scripts/lib/`: `board_profiles.ps1`

## 2026-04-15 脚本路径修正
- 所有主脚本改为按自身目录推导 `repoRoot`
- 板配置统一切换到 `scripts/config/board_profiles.json`
- `build/flash/smoke/soak/bench/regression` 默认输出目录全部切换到 `runs/*`
- 子脚本调用改为新路径：
  - `scripts/build/*`
  - `scripts/test/*`
  - `scripts/bench/*`

## 2026-04-15 发布面文档收口
- `README.md` 只保留项目结构、能力边界、使用入口、默认 APP 与 bench 的最小说明
- `TESTING.md` 只保留测试范围、环境基线、测试矩阵、当前通过情况、基线目录与关键结论
- 历史长过程日志归档，不再继续堆入根目录正式文档

## 2026-04-18 阶段 1 收口计划文档
- 新增 `docs/dev/PHASE1_ENGINEERING_CLOSEOUT.md`
- 将“阶段 1：工程底座收口”细化为正式开发文档
- 文档内容包括：目标、退出条件、工作包、验收要求、时间成本分析与风险缓冲

- 扩展 docs/dev/PHASE1_ENGINEERING_CLOSEOUT.md，补充背景说明、范围边界、工作包解释、阶段衔接与更细的时间成本分析，并修复该文件编码异常

## 2026-04-18 RTOS 总览文档
- 新增 `docs/dev/RTOS_TECHNICAL_STATUS.md`
- 总结当前 RTOS 的定位、结构、运行形态、核心功能、模块原理、实现方式与完成度
- 面向非项目负责人和新接手开发者提供系统级技术全景说明

## 2026-04-18 模块关系图与数据流图文档
- 新增 `docs/dev/RTOS_ARCHITECTURE_DIAGRAMS.md`
- 使用 Mermaid 图补充说明模块分层、启动路径、调度链路、默认 APP 数据流、bench 链路、健康监控与多板支持路径
- 用于帮助非负责人和新成员快速建立工程整体认知
- 修复第 9 节“多板支持接入图”的 Mermaid 兼容性问题，去除节点标签中的尖括号占位符，避免 PDF 渲染时报语法错误

## 2026-04-18 阶段 1 实施
- 默认 APP 启动入口收口为 `app::register_default_app(DefaultAppStacks)`
- 新增 `DefaultAppTaskSet`，让默认 APP 任务 PID 以结构化方式返回给启动层
- 在 `app/platform/device/driver` 侧扩大 `#![forbid(unsafe_code)]` 覆盖范围，形成阶段 1 的 `unsafe` 禁止区
- 修复 `scripts/bench/collect_release_bench.ps1` 在多探针环境下无法非交互运行的问题，新增 `-Probe` 支持
- 同步更新 `README.md`、`TESTING.md`、`docs/release/USER_GUIDE.md`、`docs/release/DEVELOPER_GUIDE.md`、`docs/dev/PROJECT_CONTEXT.md`
- 新增阶段 1 专项文档：
  - `docs/dev/PHASE1_BOUNDARY_RULES.md`
  - `docs/dev/PHASE1_IMPLEMENTATION_LOG.md`
  - `docs/dev/PHASE1_NEW_CONTENTS.md`

## 2026-04-21 文档核查与规范化
- 复核 `阶段1闭环收尾与阶段2就绪计划.md`，并统一为可直接读取的 UTF-8 编码
- 清理 `README.md` 中不适合作为发布入口文档的内容，移除阶段性收尾补充与日志式叙述，仅保留项目结构、能力边界、Quickstart、默认 APP/bench 用法与当前限制
- 清理 `TESTING.md` 中不规范的过程化内容，收口为测试范围、环境基线、测试矩阵、当前通过情况、基线目录与未关闭测试项

## 2026-04-21 agent 约束文件
- 新增 `docs/agent/AGENT_CONSTRAINTS.md`
- 明确后续 agent 的文档分层、代码边界、脚本入口、测试结果声明、阶段边界与交接最低要求
- 用于防止接手 agent 在根目录堆放文档、混淆 README/TESTING 角色、越层改代码或错误宣告阶段完成
- 将 `docs/agent/AGENT_CONSTRAINTS.md` 从“接手 agent 的任务说明”改写为“项目规范约束文件”，去掉阶段任务与当前状态要求，保留文档、代码、脚本、测试和结果声明的统一约束
- 新增 `docs/agent/AGENT_CHECKLIST.md`，作为 `AGENT_CONSTRAINTS.md` 的配套一页式自查清单，用于约束后续 agent 在改代码、写文档、声明结果前进行统一检查

## 2026-04-23 阶段 2 接入真实控制板前收口
- 将 `Phase2_plan.md` 重写为 UTF-8 正常编码版本，并按当前实现状态收口为“接入真实控制板前”计划文档
- 清理阶段 2 bring-up 过程中遗留的临时调试输出：
  - `src/app.rs`
  - `src/cnc_sender.rs`
  - `src/kernel.rs`
  - `src/main.rs`
  - `src/task/scheduler.rs`
- 保留并稳定当前 Phase 2 样板边界：
  - `src/cnc_gcode.rs`
  - `src/cnc_sender.rs`
  - `src/device/cnc_uart.rs`
- 将 `CNC STAT` 的离线模式输出收口为安全字段：
  - `state`
  - `machine`
  - `loading`
  - `runtime`
  - `lines`
  - `sender=offline`
- 更新 `docs/dev/PROJECT_CONTEXT.md`，将项目状态同步到“阶段 2 已推进到接入真实控制板前”


## 2026-04-21 F103 默认 APP 轮询调度修正
- 修正 `src/app.rs` 中 `board-f103c8-bluepill` 轮询分支的睡眠条件
- `uart_rx_task`、`app_cmd_task`、`uart_tx_task` 现在仅在“未打满整批 burst”时休眠，避免在队列已被排空后高优先级忙轮询，长期饿死 RX/TX 路径
- 该修正用于定位 `F103` current-head `1h soak` 中后段 `rxov` 持续增长、接收路径退化的问题

## 2026-04-21 F411 bench logger 路径修正
- 复现 `runs/bench/20260421_165947/` 后确认：`context-switch` 样本实际已经完成，但后续 `print_*` 输出未出现在串口。
- 根因定位到 `src/bsp/f411_nucleo.rs`：bench 构建也执行了 `uart::init_app_uart()`，导致 `APP_UART_READY=true`。
- 在 bench 模式下，`log::with_logger()` 因此错误走到 `AppUart` TX 队列；但 bench 固件没有 `uart_tx_task` 去排空队列，后续日志被吞掉，表现为停在 `bench: task_b entered`。
- 修正：仅在 `not(feature = "bench")` 的默认 APP 构建中初始化 `AppUart`。
- 修正后重新验证，bench current-head 已恢复完整采集：`runs/bench/20260421_171257/`。

## 2026-04-21 F103 长稳收敛修正
- 为 `board-f103c8-bluepill` 的默认 APP 全部任务注册 heartbeat，避免仅监测 `health_task` 时掩盖 `uart_rx_task` 长时失活。
- 为 F103 UART 统计补充 `tx_errors` / `tx_recovers`，并在 `boot_write_bytes()` 中增加串口写超时后的端口重配恢复路径，用于区分 RX 失活与 TX 卡死。
- 将 F103 默认 APP 的优先级调整为 `health=1`、`rx=2`、`cmd=3`、`tx=4`，让 RX 处理优先于命令消费，减少长时运行时的串口输入饥饿。
- 同步扩展 `health` / `STAT` 输出，携带 `txerr` / `txrec` 诊断字段，便于 soak 样本后续归因。
- 基于这些改动，F103 的 `900s` 与 `1h soak` 已从“中后段命令链路停摆”收敛到“少量低频命令失配”。

## 2026-04-22 LED/PWM 物理复核状态同步
- 根据人工实板验证结果，同步更新 `README.md`、`TESTING.md`、`docs/dev/PROJECT_CONTEXT.md`
- 双板 `LED/PWM` 物理复核已从阶段 1 残余项中移除
- 当前阶段 1 未关闭项收敛为：`F103 1h soak` 的低频命令失配

## 2026-04-22 F103 line_drop 恢复路径
- 在 `src/app.rs` 中，为默认 APP 的 UART 接收任务新增显式 `ERR line_drop` 输出，用于把受损输入行从“静默超时”改为“可恢复 NAK”
- 在 `scripts/test/soak_default_app.ps1` 中新增受控重试与 `command_retries` 统计，把 `ERR line_drop` 和同轮超时纳入重试逻辑
- 基于该改动完成 F103 `900s` 与 `1h soak` 复验：
  - `runs/soak/20260422_f103_retry_900s/`
  - `runs/soak/20260422_f103_retry_1h/`
- 当前阶段 1 自动化阻塞项已关闭，后续剩余工作转为非阻塞优化：继续降低 F103 串口链路误码与重试次数

## 2026-04-22 阶段 1 正式收尾确认
- 新增 `docs/dev/PHASE1_CLOSEOUT_CONFIRMATION.md`
- 统一阶段 1 当前口径为“已完成正式收尾”
- 同步修正文档中的“阶段 1 收尾接近完成 / 基本闭环”表述，使其与当前验证结果一致

- 2026-04-23: 新增 docs/agent/CANDLE2_ANALYSIS_FOCUS.md，用于约束后续 Candle2 源码分析 agent 的重点关注范围与输出要求。

## 2026-04-23 阶段 2 基础实现
- 重写 `Phase2_plan.md`，修复编码损坏并按 Candle2 协议分析结果收口为“GRBL sender + 轻量 G-code 预处理 + 双 UART role”方案。
- 新增 `src/cnc_gcode.rs`，提供注释剥离、空行过滤、转大写和超长行拒绝等最小 G-code 预处理能力。
- 新增 `src/cnc_sender.rs`，实现静态 job 缓冲、sender 控制命令、`ok/error/<...>` 响应解析、`127-byte inflight window` 和基础状态机。
- 新增 `src/device/cnc_uart.rs`，并将 `platform::uart` / 双板 BSP 扩展到 `BootConsole/AppUart/CncUart` 三角色模型。
- 将默认 APP 扩展为可接收 `CNC CLEAR/LOAD/START/PAUSE/RESUME/ABORT/STAT` 命令，但未将 CNC/GRBL 语义下沉到内核层。
- 同步更新 `docs/dev/PROJECT_CONTEXT.md` 与 `docs/dev/RTOS_TECHNICAL_STATUS.md`，说明阶段 2 已进入基础实现阶段而非仅停留在计划阶段。

## 2026-04-23 F103 Phase 2 bring-up 修正
- 针对 `board-f103c8-bluepill` / `f103rct6-generic`，收紧 Phase 2 新增内存占用：
  - `src/main.rs` 中默认 APP 栈按 F103 单独缩小
  - `src/cnc_gcode.rs` 中 F103 job 容量改为更保守配置
  - `src/bsp/f103c8_bluepill.rs` 中 `AppUart/CncUart` ring buffer 进一步缩小
- 结论：F103 当前已从“任务创建后未进入运行态”恢复到“默认 APP 与 CNC 命令入口可工作”。
- 当前已确认可用命令链路：
  - `PING`
  - `CNC CLEAR`
  - `CNC LOAD BEGIN`
  - `CNC LOAD LINE ...`
  - `CNC LOAD END`
  - `CNC START`
- 当前仍存在的 Phase 2 软件问题：
  - `CNC STAT` 在 F103 上的输出字段仍有部分格式/数值异常，需继续收敛后再进入真实控制板联调。

## 2026-05-09 Phase 2A PC bridge 初版
- 在 `src/cnc_sender.rs` 中新增 `SenderTransport`，支持 `uart` 与 `bridge` 两种 sender transport。
- 在 `src/app_protocol.rs` / `src/app.rs` 中新增：
  - `CNC LINK UART`
  - `CNC LINK BRIDGE`
  - `CNC LINK STAT`
  - `CNC RX <raw grbl response>`
- 新增 `scripts/test/cnc_bridge.ps1` 与 `scripts/test/cnc_bridge.md`，用于：
  - fake GRBL bridge 闭环
  - 真实 GRBL 只读探测
  - 后续真实 bridge 转发
- 新增 `docs/release/CNC_MANUAL_DEBUG_GUIDE.md`，记录人工调试步骤和安全边界。
- 更新 `docs/dev/PHASE2_CNC_TEST_ISSUES.md`，记录 GRBL 行结束符问题和 F103 RAM 余量阻塞问题。
- 重要状态：当前 F103 启用 sender task 后仍存在 RAM 余量不足导致的 `CNC STAT` 状态异常，真实 GRBL bridge 的 `CNC START` 暂不应执行。

## 2026-05-09 F103RCT6 独立 profile 与 CNC sender 修复
- 新增 `board-f103rct6-generic` feature，并新增 `memory/f103rct6-generic.x`，按 `STM32F103RCT6 256K Flash / 48K RAM` 链接。
- 将 `scripts/config/board_profiles.json` 中 `f103rct6-generic` 从 `board-f103c8-bluepill` 拆出，避免继续受 `20K RAM` 保守 profile 限制。
- `src/bsp/mod.rs` 允许 `board-f103c8-bluepill` 与 `board-f103rct6-generic` 复用同一个 F103 BSP。
- `build.rs` 新增 `board_f103` cfg 输出，供 F103 系列共享调度和缓冲策略。
- `f103c8-bluepill` 保持低资源默认 APP profile，不再创建完整 CNC sender task；`f103rct6-generic` 承载完整 CNC sender runtime。
- 调整 F103 轮询任务优先级为 `tx > cmd > rx > sender > health`，解决启用 sender 后 APP 串口命令队列堆积但无响应的问题。

## 2026-05-09 Phase 2A bridge 节流修复
- `scripts/test/cnc_bridge.ps1` 增加 F103 启动窗口 drain、host 命令间隔、GRBL 响应回灌间隔和结束前 `CNC STAT` 查询。
- `src/cnc_sender.rs` 对 `Bridge` transport 使用 `500ms` 状态轮询，降低 F103 `19200` AppUart 上的 `CNCOUT RT ?` 压力。
- 更新 `Phase2_plan.md`、`scripts/test/cnc_bridge.md`、`docs/release/CNC_MANUAL_DEBUG_GUIDE.md`、`docs/dev/PHASE2_CNC_TEST_ISSUES.md`，同步当前 Phase 2A 状态。

## 2026-05-09 Phase 2A 自定义 bridge job 支持
- `scripts/test/cnc_bridge.ps1` 增加 `-AutoJobLines`，支持通过 PC bridge 执行自定义小型 job。
- 增加 `-AllowUnlock` / `-AllowMotion` 安全门，默认拒绝 `$X`、`$H`、运动和主轴命令。
- 默认关闭 bridge 结束前自动 `CNC STAT`，避免在 F103 `19200` AppUart 上额外制造低频 `line_drop`。

## 2026-05-09 Phase 2A AutoJobFile 支持
- `scripts/test/cnc_bridge.ps1` 增加 `-AutoJobFile`，支持从 G-code 文件加载自动 job。
- 自动 job 文件会在 host 侧去除 `;...` 和 `( ... )` 注释，再发送给 F103。
- 修复 `$X,G4 P0.1` 参数被当作单行的问题，保留逗号拆分以适配 PowerShell 数组传参。
- 修复 motion / spindle 安全门正则，避免误用退格字符导致匹配失效。

## 2026-05-09 Phase 2A Check Mode 与可靠上传修复
- `src/app_protocol.rs` / `src/app.rs` / `src/cnc_sender.rs` 增加 `CNC START NORESET`，用于 PC bridge 已确认 GRBL `$C` check mode 后启动 sender，避免默认软复位退出 check mode。
- `src/cnc_sender.rs` 增加 `[MSG:Pgm End]` 处理与 `M02` 后完成判定，修复 GRBL 程序结束消息导致的完成态边界问题。
- `scripts/test/cnc_bridge.ps1` 增加 F103 命令级 `OK/ERR` 等待、`ERR line_drop` 有限重试，以及 `-EnableCheckMode` / `-DisableCheckModeAfter` / `-NoResetOnStart` 测试路径。
- 更新 Phase 2 计划、CNC bridge 脚本文档、人工调试教程和问题归档，明确 `F200Test.nc` 只允许 fake bridge 或真实 GRBL check mode 验证，不能直接作为首个真实运动 job。

## 2026-05-09 Phase 2A 最小运动测试文件
- 新增 `MINIMAL_MOTION_TEST.nc`，作为首个真实运动候选文件。
- 文件采用 `G91` 相对模式，仅执行 X 轴 `+1mm` / `-1mm` 低速往返，显式 `M5`，不移动 Z 轴。
- 更新 `docs/release/CNC_MANUAL_DEBUG_GUIDE.md`、`docs/dev/PHASE2_CNC_TEST_ISSUES.md`、`Phase2_plan.md`、`TESTING.md`，记录该文件的用途、限制和 check mode 验证结果。

## 2026-05-09 Phase 2A 定时控制命令与 Hold/Resume 准备
- 新增 `HOLD_RESUME_TEST.nc`，用于后续真实 `hold/resume` 测试；文件采用相对模式、无主轴、无 Z 轴、X 轴 `+10mm/-10mm`、`F60`。
- `scripts/test/cnc_bridge.ps1` 增加 `-TimedF103Commands`，支持在 bridge 主循环中定时注入 `CNC PAUSE`、`CNC RESUME`、`CNC ABORT`、`CNC STAT`。
- 新增安全门：`CNC PAUSE/RESUME/ABORT` 需要 `-AllowRealtimeControl`，`CNC ABORT` 额外需要 `-AllowAbort`。
- 更新 `scripts/test/cnc_bridge.md`、`docs/release/CNC_MANUAL_DEBUG_GUIDE.md`、`docs/dev/PHASE2_CNC_TEST_ISSUES.md`、`TESTING.md`、`Phase2_plan.md`。

## 2026-05-09 Phase 2A Hold/Resume 文档同步
- 更新 `docs/release/CNC_MANUAL_DEBUG_GUIDE.md`，补充真实 `hold/resume` 复验过程、结果和限制。
- 更新 `docs/dev/PHASE2_CNC_TEST_ISSUES.md`，记录 F103 实时控制延迟、AppUart `line_drop` 和 `stack_warn` 风险。
- 更新 `TESTING.md` 与 `Phase2_plan.md`，将 `hold/resume` 标记为功能通过但实时性待优化。

## 2026-05-12 F407VET6 C63A board profile bring-up
- 新增 `board-f407vet6-c63a` feature，复用 `stm32f4xx-hal` 的 `stm32f407` PAC 支持。
- 新增 `memory/f407vet6-c63a.x`，按 `FLASH=512K`、`RAM=128K` 配置，暂不使用 CCM RAM。
- 新增 `src/bsp/f407vet6_c63a.rs`：
  - 默认 App UART：`USART1 PA9/PA10`，`115200 8N1`
  - LED：`PE1`，对应 CubeMX `LED_G`
  - PWM：`TIM4 CH1 / PD12`，默认 1 kHz
  - IWDG/raw reset reason/boot banner 支持
  - `CncUart` 暂未启用，等待分配第二物理 UART 或 USB-host 通道
- 更新 `scripts/config/board_profiles.json`，加入 `f407vet6-c63a`、`f407-c63a`、`c63a` aliases。
- 调整 `src/main.rs` 中 F407 health task 栈为 `768 words`，避免新板 smoke 中出现健康任务栈水位告警。
- 调整 F407 AppUart TX ring 至 `4096 bytes`，避免 `STAT` 长输出触发非必要 `tx_overflow`。
- 更新 `scripts/test/run_multiboard_regression.ps1` 默认 build matrix，将 `f407vet6-c63a:release:app` 纳入常规 compile-only 回归。

## 2026-05-12 F407 UART 路径诊断模式
- 扩展 `src/uart_probe.rs`，为 `board-f407vet6-c63a` 增加独立 UART probe 模式。
- 该模式不进入 RTOS/kernel，仅初始化：
  - `PE0/PE1/PE5/PE6` heartbeat LED 候选脚，便于覆盖不同板卡丝印/修订差异
  - `USART1 PA9/PA10`
  - `UART4 PC10/PC11`
  - `USART3 PB10/PB11`
- 目的：区分“镜像未执行/未从 Flash 启动”和“板级 UART 物理路径不通”。
- 更新 `scripts/config/board_profiles.json`，允许 `f407vet6-c63a` 使用 `-Mode uart-probe`。

## 2026-05-12 F407 默认 APP 串口切换到 UART4
- 根据 C63A 板卡资料与实测，板载上方 Type-C 为运行时通信口 `UART4`，下方 Type-C 的 `USART1` 更偏代码下载/ISP 通道。
- 将 `src/bsp/f407vet6_c63a.rs` 的默认 `BootConsole/AppUart` 从 `USART1 PA9/PA10` 切换为 `UART4 PC10/PC11`。
- Boot banner 同步更新为 `board=f407vet6-c63a uart=UART4 PC10/PC11`。
- `CncUart` 仍保持未启用，等待第二物理 UART 或 USB-host 通道分配。

## 2026-05-12 F407 LED/PWM 板级资源修正
- 根据 `docs/C63A-V2.1集成板资源分配(2025.10.21).pdf` 修正 F407 C63A 控制资源：
  - 可编程 LED 从误用的 `PE1` 改为 `PD5`
  - PWM 从单路 `TIM4 CH1 / PD12` 扩展为 `TIM4 CH1..CH4 / PD12..PD15`
- F407 PWM 频率从 1 kHz 调整为 50 Hz，更贴合板卡标注的“舵机/航模接口”用途。
- `PWM <0-100>` 现在同步更新 `CCR1..CCR4`，便于在 `PD12/PD13/PD14/PD15` 任一路复核波形。

## 2026-05-14 F407 物理复核状态同步
- 根据人工测试结果，同步更新 F407 C63A 默认 APP 验收状态。
- `PD5` LED 与 `TIM4 CH1..CH4 / PD12..PD15` PWM 物理复核已通过。
- 更新 `README.md`、`TESTING.md`、`docs/release/USER_GUIDE.md` 与 `TEST_LOG.md`。

## 2026-05-14 F407 soak 状态同步
- F407 C63A 默认 APP `1h soak` 已通过，结果目录为 `runs/soak/20260514_155039/`。
- 同步更新 `README.md`、`TESTING.md` 与 `TEST_LOG.md`，将 F407 从“默认 APP bring-up”提升为“默认 APP + 1h soak 已验证”。

## 2026-05-19 开发者文档多板口径修正
- 更新 `docs/release/DEVELOPER_GUIDE.md`，移除默认 APP 章节中遗留的 F411 单板假设。
- 将默认 UART、启动初始化、UART 中断职责、默认 APP `LED/PWM` 控制资源改为按 board profile 描述。
- 将 F407 C63A 当前资源同步为 `UART4 PC10/PC11`、`PD5`、`TIM4 CH1..CH4 / PD12..PD15`。

## 2026-05-19 新板扩展回归自束条件
- 在 `docs/release/BOARD_PORTING_GUIDE.md` 与 `TESTING.md` 中新增“影响范围自束”规则。
- 新增板若只新增独立 BSP/profile/linker/doc，不修改共享层，可执行定向验证而不强制完整多板回归。
- 一旦修改 RTOS 核心、共享 device/platform/app/main、构建系统或通用脚本，仍必须执行完整多板回归。

## 2026-05-21 CNC bridge 脚本板卡无关化
- 将 scripts/test/cnc_bridge.ps1 从 F103 专用命名收口为通用 Controller 命名。
- 新增 -Board、-ControllerPort、-ControllerBaud、-ResetController、-TimedControllerCommands 等通用参数。
- 保留 -F103Port、-F103Baud、-ResetF103、-TimedF103Commands 作为兼容参数，避免破坏既有 F103 测试记录。
- 脚本现在可从 scripts/config/board_profiles.json 读取 controller 默认波特率与 chip。
- 更新 scripts/test/cnc_bridge.md，明确 F103 只是历史验证板，后续新命令应使用 Controller 参数。

## 2026-05-21 C63A CNC bridge 稳定性收敛
- scripts/test/cnc_bridge.ps1 新增 -BridgePostWriteDrainMs，向 GRBL 写入 G-code/实时字节后立即短窗口转发响应，减少响应堆积。
- 新增 -BridgeProgramEndSettleMs 与默认启用的 -BridgeSuppressProgramEndRx，在真实 GRBL 返回 [MSG:Pgm End] 后不再把该消息回灌到 Controller，并丢弃 post-end 状态查询，降低 AppUart 高流量窗口压力。
- src/cnc_sender.rs 将 bridge 模式状态轮询周期从 500ms 调整到 1000ms，并在收到 [MSG:Pgm End] 后收敛 inflight 统计到 completed。
- src/app.rs 增加 bridge 模式裸 GRBL 响应容错，对 ok、error:、[MSG:]、[VER:]、[OPT:]、<...>、Grbl ... 可按 CNC RX 处理。
- 更新 scripts/test/cnc_bridge.md，记录 C63A 推荐 bridge 稳定性参数。

## 2026-05-21 C63A bridge 完成态收敛修复
- 修复 `src/cnc_sender.rs` 的 bridge 完成判定：当所有 job 行已输出且 GRBL 状态回到 `Idle/Check` 时，bridge 模式允许把剩余 inflight 统计收敛为 `completed`。
- 保留直连 `CncUart` 的严格完成条件：仍要求 `inflight_len == 0`，避免掩盖真实 UART 直连场景中的响应丢失。
- 将 `[MSG:Pgm End]` 完成路径复用为统一的 `complete_all_sent_lines()`，避免多个分支手写 inflight 清理逻辑。
- 目的：配合 PC bridge 端对 `[MSG:Pgm End]` 的抑制策略，避免真实运动结束后机床已完成但 CortexOS sender 停留在 `streaming`。

## 2026-05-21 C63A bridge 尾部 ok 回退修复
- 发现问题：`F200Test.nc` 在 GRBL check mode 下 9 行全部返回 `ok`，但 `[MSG:Pgm End]` 后的尾部 `ok` 会把 sender 从 `completed` 回退到 `streaming`。
- 修复 `src/cnc_sender.rs`：`Completed` 状态收到后续 `ok` 时直接忽略，不允许完成态回退。
- 修复 `scripts/test/cnc_bridge.ps1`：启用 `-EnableCheckMode` 时强制转发 `[MSG:Pgm End]`，为 check mode 提供确定性完成信号。
- 重新构建并烧录 C63A：`runs/build/20260521_125317_f407vet6-c63a_release_app/`、`runs/flash/20260521_125335_f407vet6-c63a/`。

## 2026-05-21 C63A check mode 最终状态同步修正
- `scripts/test/cnc_bridge.ps1` 在 `-DisableCheckModeAfter` 后增加一次 GRBL `?` 查询，并把最终 `<Idle|...>` 状态回灌给 Controller。
- 复验 `F200Test.nc` check mode：最终 C63A `CNC STAT` 为 `state=completed machine=idle lines=9 sent=9 acked=9 inflight=0 errors=0`。

## 2026-05-21 C63A bridge 长文件上传重试收敛
- 新增 `CHECKMODE_STRESS_80.nc` 与 `CHECKMODE_STRESS_120.nc`，用于 GRBL check mode 下的中等规模 sender/bridge 压力验证，均不用于直接真实运动。
- `scripts/test/cnc_bridge.ps1` 在 auto job 上传阶段增强重试策略：`CNC LOAD ...` 遇到 `ERR unknown`、`ERR cnc`、`ERR line_drop` 或空白响应时按串口帧损坏处理并重试。
- 重试策略仅作用于 `CNC LOAD ...`，不放宽 `START/PAUSE/RESUME/ABORT` 等运行控制命令。
- 背景：120 行快速上传时观察到偶发 `rxerr` 与 `ERR unknown`，但降低上传节奏并允许 LOAD 阶段重试后可稳定完成。

## 2026-05-21 Phase 2 CNC 原型收尾
- 新增 `SAFE_REAL_STRESS_40.nc`，用于阶段 2 收尾前的安全真实运动压力验证。
- 文件特征：40 行，`G91` 相对模式，8 轮 `0.5mm x 0.5mm` XY 小方形路径，`F60`，无 Z 轴运动，无主轴启动，最终回到原点。
- `scripts/test/cnc_bridge.ps1` 增加 post-end final status sync：当 bridge 已观察到程序结束且即将执行最终 `CNC STAT` 时，主动查询 GRBL `?` 并把最终 `<Idle|...>` 回灌给 Controller。
- 目的：避免真实运动结束后 `[MSG:Pgm End]` 被抑制、post-end `?` 被丢弃时，Controller 停留在旧的 `machine=run/streaming` 缓存状态。
- 阶段 2 当前可按“GRBL sender 工程原型闭环”收尾；后续工作转入 `abort`、回零、主轴、真实加工文件和传输协议鲁棒性优化。
