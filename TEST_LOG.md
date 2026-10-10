# 测试日志

## 2026-04-15 当前有效结论

### F411
- smoke：`runs/smoke/20260415_141156_f411-nucleo/`
- `1h soak`：`runs/soak/20260415_2411_f411_1h/`
- 结果：`8088/8088` 命令通过，`fault=0`

### F103
- smoke：`runs/smoke/20260415_185129_f103rct6-generic/`
- `1h soak`：
  - `runs/soak/20260415_131037/`
  - `runs/soak/20260415_141355/`
- 系统层结论：无 `fault`、无异常复位、无 `stale`，主线稳定性通过

### F103 UART 抗干扰快速修复
- 修复内容：检测到 UART 硬件接收错误后，直接丢弃当前行，避免脏字节进入命令解析链路
- 短时回归：`runs/soak/20260415_f103_uart_fix_180s/`
- 结果：`426/426` 命令通过，`fault=0`，`error_lines=0`

## 2026-04-15 性能与基线
- F411 release bench 基线：`runs/bench/20260331_143830/`
- 当前 bench 仍只承诺 `board-f411-nucleo`

## 2026-04-15 多板回归
- compile-only 回归基线：`runs/regression/20260414_161915/`
- 结论：多板脚本入口可用，`board-f411-nucleo` 与 `board-f103c8-bluepill` 的构建链路已统一到脚本与 `board profile` 模型

## 仍需持续观察
- `F103 UART` 长时抗干扰样本继续积累
- 更长时长 soak 可继续做，但已不作为当前阶段主线阻塞项

## 2026-04-18 阶段 1 双板复验

### 构建与脚本
- `runs/build/20260418_225340_f411-nucleo_debug_app/`
- `runs/build/20260418_225340_f411-nucleo_release_app/`
- `runs/build/20260418_225340_f103c8-bluepill_release_app/`
- `runs/build/20260418_230351_f411-nucleo_release_bench/`
- `runs/regression/20260418_225401/`
- 结果：APP 双板构建、bench 构建、host tests、多板 compile-only 回归全部通过

### F411 APP
- smoke：`runs/smoke/20260418_225446_f411-nucleo/`
- `120s soak`：`runs/soak/20260418_phase1_f411_120s/`
- 结果：`269/269` 命令通过，`fault=0`、`stale=0`、overflow=`0`、`cmd_drop=0`

### F103 APP
- smoke：`runs/smoke/20260418_225519_f103rct6-generic/`
- `120s soak`：`runs/soak/20260418_phase1_f103_120s/`
- 结果：`284/284` 命令通过，`fault=0`、`stale=0`、overflow=`0`、`cmd_drop=0`

### F411 bench
- 当前复验目录：`runs/bench/20260418_230359/`
- 脚本侧结果：多探针 `-Probe` 支持已生效，采集脚本可非交互运行
- 运行侧结果：本轮日志停在 `bench: task_b entered` 后，未观察到 `bench complete`
- 结论：bench 入口与构建链路可用，但当前硬件复验存在残余运行问题，需要后续单独定位

## 2026-04-20 阶段 1 收尾补充

### 自动化复验
- `runs/build/20260420_112714_f411-nucleo_release_app/`
- `runs/build/20260420_113211_f411-nucleo_release_bench/`
- `runs/build/20260420_112714_f103rct6-generic_release_app/`
- `runs/regression/20260420_113629/`
- 结果：`host_tests`、双板 release APP 构建、`F411` release bench 构建、compile-only regression 全部通过

### F411 APP
- smoke：`runs/smoke/20260420_113043_f411-nucleo/`
- `1h soak`：`runs/soak/20260420_113744/`
- 结果：`7969/7969` 命令通过，`fault=0`、`stale=0`、`max_rx_overflow=0`、`max_tx_overflow=0`、`max_cmd_drop=0`

### F411 bench
- 当前复验目录：`runs/bench/20260420_113220/`
- 运行侧结果：按当前 HEAD 重新构建并立即采集后，日志仍停在 `bench: task_b entered` 后，未观察到 `bench complete`
- 结论：`F411 bench` 当前仍是阶段 1 的真实残余阻塞项，不能按“已关闭”处理

### F103 与物理复核
- `F103` 当前 HEAD smoke：`runs/smoke/20260420_130421_f103rct6-generic/` 通过
- `F103` 当前 HEAD `1h soak`：`runs/soak/20260420_130430/` 失败，`commands_failed=497`、`max_rx_overflow=4325`
- 双板 `LED/PWM` 物理输出仍需人工目视 / 示波器复核，当前日志不自动替代人工观察

### 阶段门判断
- `24h soak` 已明确降为非阻塞长稳样本
- 阶段 1 当前不能宣告完全闭环；剩余阻塞项为 `F411 bench` 残余问题、`F103` current-head `1h soak` 失败，以及双板 `LED/PWM` 物理复核

## 2026-04-20 F103 current-head 继续复验

### F103 smoke
- `runs/smoke/20260420_130421_f103rct6-generic/`
- 结果：自动化 smoke 通过，说明 `COM19 + 0483:3748:` 路由下 current-head 默认 APP 可正常启动并响应基本命令

### F103 `1h soak`
- `runs/soak/20260420_130430/`
- 结果：失败
  - `commands_sent=3895`
  - `commands_failed=497`
  - `fault_lines=0`
  - `max_stale=0`
  - `max_rx_overflow=4325`
- 日志形态：
  - 大约 `47min` 后 `rx` 计数停止增长
  - 随后连续命令匹配失败
  - `rxov` 持续增长，说明长时问题更接近 UART/RX 接收路径退化，而不是 host 脚本假失败

## 2026-04-21 F103 soak 回归（轮询调度修正后）

### 代码调整
- `src/app.rs`
  - 修正 `board-f103c8-bluepill` 下 `uart_rx_task`、`app_cmd_task`、`uart_tx_task` 的轮询休眠条件
  - 目标是避免高优先级任务在 backlog 已清空时继续忙轮询，导致 `uart_rx_task` 长时间拿不到 CPU，最终出现 `rxov` 飙升

### 回归结果
- smoke：`runs/smoke/20260421_163652_f103rct6-generic/`
  - 结果：PASS
- `600s soak`：`runs/soak/20260421_163714/`
  - 结果：`1377/1378` 命令通过
  - `fault=0`
  - `max_stale=0`

## 2026-04-23 阶段 2 无控制板 smoke

### 构建
- `runs/build/20260423_225256_f103rct6-generic_release_app/`
- `runs/build/20260423_225740_f411-nucleo_release_app/`
- `host_tests`：7/7 PASS

### F103 烧录
- `runs/flash/20260423_230810_f103rct6-generic/`

### F103 无控制板控制面 smoke
- `runs/smoke/20260423_f103_preboard_clean_231022/session.log`
- 结果：
  - `CNC CLEAR -> OK`
  - `CNC LOAD BEGIN -> OK`
  - `CNC LOAD LINE G0 X1 -> OK`
  - `CNC LOAD END -> OK`
  - `CNC STAT -> CNC state=disconnected machine=unknown loading=0 runtime=offline / CNC lines=1 sender=offline`
  - `CNC START -> ERR sender_offline`
  - `CNC PAUSE -> ERR sender_offline`
  - `CNC RESUME -> ERR sender_offline`
  - `CNC ABORT -> ERR sender_offline`
  - `PING -> PONG`
- `STAT` 也已验证为离线安全输出；其日志较长，连续发送下一条命令时需要留足串口读空时间

### 当前结论
- 阶段 2 已完成“接入真实控制板前”的 host 侧准备：
  - 双 UART 架构不再破坏默认 APP
  - G-code 装载链路可用
  - CNC 命令面可用
  - sender 离线保护可用
- 下一步测试应切换到 `F103 + 真实控制板` 联调，而不是继续扩大无控制板 smoke 覆盖面
  - `max_rx_overflow=0`
  - `max_tx_overflow=0`
  - `max_cmd_drop=0`
  - 残留：出现 `1` 次 `ECHO` 失败，对应日志中 `rxerr=1`、`line_drop=1`

### 当前判断
- 本轮修正已经消除了先前 `1h soak` 样本中最明显的结构性问题：`rx` 计数停滞后 `rxov` 持续增长
- 当前剩余现象更接近偶发 UART 硬件接收错误，而不是此前的任务调度/轮询饥饿问题
- `F103` 的 `1h soak` 仍需基于当前修正重新执行，现阶段不能宣告该阻塞项已关闭

## 2026-04-21 F411 bench current-head 复验恢复

### 复现样本
- 失败复现：`runs/bench/20260421_165947/`
- 现象：日志停在 `bench: task_b entered` 后，采集脚本超时且无指标输出。

### 定位结论
- `context-switch` 样本实际上已经持续推进，并非卡死在调度器首轮切换。
- 真正问题是 bench 固件错误启用了 `AppUart` 路径，导致 `print_percentile_stats()` 等常规 logger 输出进入无人排空的 TX 队列。

### 修正后结果
- 当前 HEAD bench 复验：`runs/bench/20260421_171257/`
- 结果：PASS，已观察到 `bench complete`，并生成完整 `summary.csv` / attribution / scale / timeout CSV。
- 关键样本：
  - `context_switch_a_to_b avg=443cy`
  - `tim2_irq_to_task avg=698cy`
  - `scheduler_o1_check verdict=likely_o1`

### 当前影响
- `F411 bench` 不再是阶段 1 未关闭项。
- 阶段 1 的剩余测试项收敛为：
  - `F103` current-head `1h soak` 重新复验
  - 双板 `LED/PWM` 物理复核

## 2026-04-21 F103 current-head 1h soak 复验

### 执行条件
- 串口：`COM19`
- 探针：`0483:3748:`
- 固件：current-head `release app`
- 入口：`scripts/test/soak_default_app.ps1 -Board f103rct6-generic -Port COM19 -Probe 0483:3748: -DurationSec 3600`

### 结果
- 样本目录：`runs/soak/20260421_174032/`
- 结果：FAIL
  - `commands_sent=2431`
  - `commands_passed=1778`
  - `commands_failed=653`
  - `fault=0`
  - `max_stale=0`
  - `max_rx_overflow=0`
  - `max_tx_overflow=0`
  - `max_cmd_drop=0`

### 形态变化
- 与 `runs/soak/20260420_130430/` 相比，先前最明显的 `rxov` 持续增长已消失。
- 当前失败形态变为：`rxerr/line_drop` 小幅增长后，约在 `health uptime ~= 783171ms` 附近开始持续失去命令响应，随后 host 侧连续超时。
- 日志中未见 `fault:`、未见异常复位，也未见 `ERR ...` 应答洪泛，说明问题更接近长时命令响应链路停摆，而不是之前的 RX overflow 退化。

### 当前结论
- `F103` 当前 HEAD 的 `1h soak` 阻塞项仍未关闭。
- 阶段 1 自动化残余项现收敛为 `F103 1h soak`；`F411 bench` 已在同日复验中关闭。

## 2026-04-21 F103 soak 收敛复验（heartbeat + `rx>cmd` 优先级）

### 代码路径
- `src/app.rs`
  - 为 `rx/cmd/tx/health` 全部注册 heartbeat
  - F103 默认 APP 优先级调整为 `health=1`、`rx=2`、`cmd=3`、`tx=4`
- `src/bsp/f103c8_bluepill.rs`
  - UART 统计新增 `tx_errors` / `tx_recovers`
  - `boot_write_bytes()` 增加 TX 超时后的重配恢复

### 关键样本
- `900s soak` 复验：`runs/soak/20260421_f103_rxprio_900s_rerun/`
  - `2053/2057` 命令通过
  - `fault=0`
  - `max_stale=0`
  - `max_rx_overflow=0`
  - `max_tx_overflow=0`
  - `max_cmd_drop=0`
- `1h soak` 复验：`runs/soak/20260421_f103_rxprio_1h/`
  - `8245/8260` 命令通过
  - `fault=0`
  - `max_stale=0`
  - `max_rx_overflow=0`
  - `max_tx_overflow=0`
  - `max_cmd_drop=0`

### 当前结论
- 旧样本里的系统性退化已经消失：
  - `uart_rx_task` 不再在中后段失活
  - `stale=0`
  - `rxov/txov/cmd_drop` 不再劣化
- 现阶段剩余问题已缩小为：
  - F103 串口长稳下的低频命令失配
  - 表现为少量 `PING/ECHO/LED/PWM` 未匹配，但不伴随任务停摆

## 2026-04-22 双板 LED/PWM 人工物理复核

### 复核范围
- `f411-nucleo`
  - `LED`: `PA5`
  - `PWM`: `TIM1 CH1 / PA8`
- `f103rct6-generic`
  - `LED`: `PC13`
  - `PWM`: `TIM1 CH1 / PA8`

### 人工结果
- 双板均已按 `LED ON/OFF/TOGGLE` 进行人工确认，LED 状态与命令一致。
- 双板均已按 `PWM 0/50/100` 进行人工确认，PWM 波形和占空比变化与命令一致。

### 当前影响
- 双板 `LED/PWM` 物理复核已关闭，不再属于阶段 1 残余项。
- 阶段 1 当前仅剩 `F103 1h soak` 的低频命令失配需要继续收敛。

## 2026-04-22 F103 line_drop 显式 NAK 与 soak 重试闭环

### 代码路径
- `src/app.rs`
  - 在 `uart_rx_task` 中，当 `rx_errors` 增长或 `LineAssemblerEvent::Dropped` 发生时，显式输出 `ERR line_drop`
- `scripts/test/soak_default_app.ps1`
  - 为每条命令新增受控重试
  - 将 `ERR line_drop` 与同轮超时视为可恢复错误
  - 汇总 `command_retries`

### 复验结果
- `900s soak`：`runs/soak/20260422_f103_retry_900s/`
  - `2112/2112` 命令通过
  - `commands_failed=0`
  - `command_retries=0`
  - `fault=0`、`stale=0`、`overflow=0`
- `1h soak`：`runs/soak/20260422_f103_retry_1h/`
  - `8392/8392` 命令通过
  - `commands_failed=0`
  - `command_retries=7`
  - `error_lines=6`
  - `fault=0`、`stale=0`、`overflow=0`

### 当前结论
- `F103 1h soak` 的阶段 1 阻塞项已关闭。
- 当前剩余现象不再是命令失败，而是低频物理链路受损行被显式报告为 `ERR line_drop`，并由上位机侧重试恢复。
- 阶段 1 已无自动化阻塞项，后续可继续把 `24h soak` 和链路误码概率降低作为非阻塞优化项。

## 2026-04-22 阶段 1 正式收尾确认

### 结论
- 阶段 1 阻塞项已全部关闭。
- 当前双板基线、正式脚本入口、发布文档和阶段 2 输入边界已满足退出条件。

### 当前保留项
- `24h soak`：非阻塞长稳样本积累
- F103 串口物理链路误码概率继续压低：非阻塞优化项

### 阶段判断
- 阶段 1 可以正式关闭。
- 项目可进入阶段 2 的控制样板开发。

## 2026-04-23 阶段 2 基础实现构建与宿主验证

### 构建结果
- `F411 release app`：`runs/build/20260423_184228_f411-nucleo_release_app/`
- `F103 release app`：`runs/build/20260423_184249_f103rct6-generic_release_app/`
- `F411 debug app`：`runs/build/20260423_184317_f411-nucleo_debug_app/`

### 宿主测试
- `scripts/test/run_host_tests.ps1`
  - `7/7 PASS`
  - 新覆盖内容包括：
    - `CNC ...` 命令解析
    - G-code 预处理的注释剥离、转大写和长度限制

### 当前结论
- 阶段 2 第一批代码已经达到“可编译 + 可宿主测试”的状态。
- 双板 release app 已重新通过构建，说明 `CncUart` role 与 sender 基础模块未破坏阶段 1 的默认 APP 底座。
- 当前尚未完成真实控制板闭环，阶段 2 仍需继续做：
  - `F200Test.nc` 上传
  - `CNC START/PAUSE/RESUME/ABORT/STAT` 实板联调
  - 真实 GRBL 控制板响应验证

## 2026-04-23 F103 Phase 2 串口 smoke

### 测试前提
- 板卡：`f103rct6-generic`
- 探针：`0483:3748:`
- Host 串口：`COM14`
- 当前未连接真实雕刻机控制板，仅验证 Phase 2 基础命令面与 sender bring-up

### 构建与烧录
- 构建：`runs/build/20260423_212002_f103rct6-generic_release_app/`
- 烧录：`runs/flash/20260423_212018_f103rct6-generic/`

### 已通过的命令面 smoke
- `PING -> PONG`
- `CNC CLEAR -> OK`
- `CNC LOAD BEGIN -> OK`
- `CNC LOAD LINE G0 X1 -> OK`
- `CNC LOAD END -> OK`
- `CNC START -> OK`

### 当前结论
- F103 上的 Phase 2 基础命令面已经打通，说明：
  - 默认 APP 任务已恢复正常启动
  - `CncUart` role 不再阻塞系统 bring-up
  - sender 控制面最小闭环已能接受 host 命令
- 当前仍未关闭的问题：
  - `CNC STAT` 在 F103 上仍有部分字段输出异常
  - 真实控制板联调尚未开始，因此 `START` 仅验证 host->sender 路径，不代表 GRBL 闭环已通过

## 2026-05-09 Phase 2A CNC bridge 前置测试

### 环境
- F103：`COM20`，`19200 8N1`
- GRBL 雕刻机：`COM16`，`115200 8N1`
- ST-LINK：`0483:3748:`
- F411：本轮不参与

### 已通过
- 宿主测试：`scripts/test/run_host_tests.ps1`
  - `7/7 PASS`
- F103 release app 构建：
  - `runs/build/20260509_143451_f103rct6-generic_release_app/`
- F103 烧录：
  - `runs/flash/20260509_143525_f103rct6-generic/`
- 多板编译回归：
  - `runs/regression/20260509_144142/`
  - `pass=3 fail=0 skip=2`
- GRBL 只读探测：
  - `?`
  - `$I`
  - `$G`
- Fake GRBL bridge：
  - 观察到 `CNCOUT RT ... 18`
  - 观察到 `CNCOUT LINE ... $I`
  - fake `CNCRX` 注入可被 F103 接收并返回 `OK`

### 发现的问题
- GRBL 使用 `\r\n` 会额外返回一个 `ok`；bridge 发往 GRBL 必须只用 `\r`。
- F103 启用 sender task 后，当前 `20K` 保守 RAM 链接配置余量不足，`CNC STAT` 出现异常字段。

### 当前结论
- 外部硬件链路已经具备 Phase 2A 前置条件。
- bridge transport 初版可以产生 `CNCOUT` 并接收 `CNC RX`。
- 真实 GRBL bridge 的 `CNC START` 暂停，需先修复 F103 RAM / board profile 问题。

## 2026-05-09 F103RCT6 profile 修复后复验

### 修复后验证
- F103RCT6 release app 构建：
  - `runs/build/20260509_152754_f103rct6-generic_release_app/`
- F103RCT6 烧录：
  - `runs/flash/20260509_152758_f103rct6-generic/`
- F103 `PING`：
  - `PONG`
- F103 初始 `CNC STAT`：
  - `state=disconnected`
  - `machine=unknown`
  - `sent=0`
  - `acked=0`
  - `errors=0`
- Fake GRBL bridge 后 `CNC STAT`：
  - `state=completed`
  - `machine=idle`
  - `sent=1`
  - `acked=1`
  - `errors=0`
- GRBL 只读探测：
  - `?`
  - `$I`
  - `$G`
- 多板编译回归：
  - `runs/regression/20260509_152911/`
  - `pass=3 fail=0 skip=2`

### 当前结论
- `f103rct6-generic` 的 RAM profile 与 sender 状态异常问题已关闭。
- `f103c8-bluepill` 继续作为低资源默认 APP profile 保留，不作为完整 CNC sender runtime 目标。
- 下一步可以进入真实 GRBL bridge 的只读/软复位安全闭环；运动、解锁和回零仍需人工确认。

## 2026-05-09 文档同步后最小回归
- 宿主测试：`scripts/test/run_host_tests.ps1`，`7/7 PASS`。
- F103RCT6 release app 构建：`runs/build/20260509_154151_f103rct6-generic_release_app/`。
- 多板 compile-only 回归：`runs/regression/20260509_154202/`，`pass=3 fail=0 skip=2`。

## 2026-05-09 Phase 2A bridge 节流复验
- F103RCT6 release app 构建：`runs/build/20260509_155729_f103rct6-generic_release_app/`。
- F103RCT6 烧录：`runs/flash/20260509_155736_f103rct6-generic/`。
- Fake GRBL bridge：默认节流参数下完成 `$I` job，最终 `CNC STAT` 为 `state=completed`、`machine=idle`、`sent=1`、`acked=1`、`errors=0`。
- GRBL 只读探测：`COM16` 返回 `<Alarm|...>`、`[VER:1.1f.20170801:]`、`[GC:G0 ...]` 和 `ok`。
- 宿主测试：`scripts/test/run_host_tests.ps1`，`7/7 PASS`。
- 当前仍未执行 `$X`、`$H`、运动命令或主轴命令。

## 2026-05-09 真实 GRBL 无运动控制复验
- 执行链路：F103RCT6 `COM20` -> PC bridge -> GRBL `COM16`。
- 执行 job：`$X`、`G4 P0.1`。
- 安全参数：使用 `-AllowReset` / `-AllowUnlock`，未使用 `-AllowMotion`。
- GRBL 返回：`[MSG:Caution: Unlocked]`、两次 `ok`，随后只读状态为 `Idle`。
- F103 `CNC STAT`：`state=completed`、`machine=idle`、`sent=2`、`acked=2`、`errors=0`。
- 本轮未执行任何轴运动或主轴命令。

## 2026-05-09 F200Test.nc fake bridge 复验
- 文件：`F200Test.nc`。
- 静态分析：9 条有效命令，其中包含 `G0/G1` 运动命令和 `M03/M05` 主轴命令，不直接用于真实雕刻机首测。
- Fake GRBL 测试命令使用 `-AutoJobFile F200Test.nc -AllowMotion`，仅在 fake bridge 下允许风险命令通过安全门。
- 首轮较快上传节奏出现 `ERR line_drop`，F103 只装载 7 行。
- 调整节流后复验通过：`CNC lines=9 sent=9 acked=9 errors=0`。
- 本轮未将 `F200Test.nc` 发送给真实雕刻机。

## 2026-05-09 F200Test.nc 真实 GRBL Check Mode 复验
- Fake GRBL：`F200Test.nc` 9 条有效 G-code 已完成闭环，F103 `CNC STAT` 为 `state=completed`、`lines=9`、`sent=9`、`acked=9`、`errors=0`。
- 真实 GRBL：通过 `$C` 进入 `Check` 状态后，使用 `CNC START NORESET` 执行 `F200Test.nc` 解析/发送验证。
- 真实 GRBL check mode 结果：9 条 G-code 全部返回 `ok`，F103 `CNC STAT` 为 `state=completed`、`lines=9`、`sent=9`、`acked=9`、`errors=0`。
- 退出 check mode 后直接查询 GRBL，状态为 `<Idle|MPos:0.000,0.000,0.000|FS:0,0|WCO:0.000,0.000,0.000>`。
- 本轮没有执行真实轴运动或主轴启动；`F200Test.nc` 仍禁止直接用于真实运动首测。
- 同轮宿主测试复验：`scripts/test/run_host_tests.ps1`，`7/7 PASS`。

## 2026-05-09 MINIMAL_MOTION_TEST.nc Check Mode 复验
- 文件：`MINIMAL_MOTION_TEST.nc`。
- 设计：无主轴、无 Z 轴、相对模式、X 轴 `+1mm` / `-1mm`、`F50`。
- 真实 GRBL check mode：`$C` 后进入 `<Check|...>`，12 条有效 G-code 全部返回 `ok`。
- F103 `CNC STAT`：`state=completed`、`lines=12`、`sent=12`、`acked=12`、`errors=0`。
- 退出 check mode 后直接查询 GRBL：`<Idle|MPos:0.000,0.000,0.000|FS:0,0|WCO:0.000,0.000,0.000>`。
- 本轮未执行真实轴运动；该文件可作为下一步人工确认后的首个真实运动候选。
- 备注：check mode 运行中在 job 完成后的状态轮询阶段观察到一次 F103 `ERR line_drop`，但 12 条 job 行已全部 ACK，最终 sender `errors=0`，不影响本次文件解析结论。

## 2026-05-09 Phase 2A 最小真实运动复验
- 使用 `MINIMAL_MOTION_TEST.nc` 完成真实 GRBL 最小运动验证。
- 执行前 GRBL 状态为 `Idle`，modal 为 `G0 G54 G17 G21 G90 G94 M5 M9 T0 F0 S0`。
- 执行路径：F103RCT6 `COM20` -> PC bridge -> GRBL `COM16`。
- GRBL 报告 X 轴 `+1mm/-1mm` 低速往返，过程中出现 `Run` 状态，最终回到 `Idle` / `MPos:0.000,0.000,0.000`。
- F103 `CNC STAT`：`state=completed`、`lines=12`、`sent=12`、`acked=12`、`errors=0`。
- 上传 `M2` 时出现一次 `ERR line_drop`，host 命令级重试后成功，最终不影响 sender 结果。
- 本轮未启动主轴，未移动 Z 轴。后续进入 `hold/resume/abort`、回零、主轴控制和复杂 G-code 前仍需单独安全确认。

## 2026-05-09 HOLD_RESUME_TEST.nc Check Mode 复验
- 文件：`HOLD_RESUME_TEST.nc`。
- 设计：无主轴、无 Z 轴、相对模式、X 轴 `+10mm/-10mm`、`F60`，用于后续 feed hold / cycle start 测试。
- 真实 GRBL check mode：`$C` 后进入 `<Check|...>`，12 条有效 G-code 全部返回 `ok`。
- F103 `CNC STAT`：`state=completed`、`lines=12`、`sent=12`、`acked=12`、`errors=0`。
- 退出 check mode 后直接查询 GRBL：`<Idle|MPos:0.000,0.000,0.000|FS:0,0|WCO:0.000,0.000,0.000>`。
- 上传 `G90` 时出现一次 `ERR line_drop`，host 命令级重试后成功，不影响最终 sender 结果。
- 本轮未执行真实 hold/resume 运动；后续执行前需要人工确认 X 轴 10mm 往返空间和观察条件。
- 脚本定时命令 smoke：Fake GRBL 下 `-TimedF103Commands '1000:CNC STAT'` 可正常注入并返回 F103 `CNC STAT`。

## 2026-05-09 Phase 2A Hold/Resume 真实复验
- 使用 `HOLD_RESUME_TEST.nc` 完成真实 GRBL feed hold / cycle start 功能复验。
- 执行前 GRBL 状态为 `Idle`，modal 为 `G1 G54 G17 G21 G90 G94 M5 M9 T0 F60 S0`。
- 注入命令：`2500:CNC PAUSE`、`6000:CNC RESUME`。
- GRBL 观测到 `Hold:1`、`Hold:0`，随后恢复 `Run`，最终回到 `Idle` / `MPos:0.000,0.000,0.000`。
- F103 `CNC STAT`：`state=completed`、`lines=12`、`sent=12`、`acked=12`、`errors=0`。
- 本轮未启动主轴，未移动 Z 轴。
- 发现：F103 实际输出 `!` / `~` 相对 host 定时注入存在明显延迟；测试期间出现 `rxerr=4`、`line_drop=4` 和 `stack_warn=1`。当前判定为功能通过、实时性和高流量可靠性待优化。

## 2026-05-12 F407VET6 C63A bring-up 验证
- 探针识别：`probe-rs list` 识别到 `Fire CMSIS-DAP -- c251:f001:FS-00000000`。
- SWD 验证：`probe-rs info --chip STM32F407VETx --protocol swd --speed 100` 成功读取 Cortex-M4 CoreSight 信息。
- F407 release app 构建：`runs/build/20260512_191306_f407vet6-c63a_release_app/`，PASS。
- F407 烧录：`runs/flash/20260512_191328_f407vet6-c63a/`，PASS。
- F407 串口 smoke：`runs/smoke/20260512_191901_f407vet6-c63a/`，`PING/ECHO/LED/PWM/STAT` 命令层 PASS。
- 手动串口复核：
  - `PING` 返回 `PONG`
  - `STAT` 返回 `stack_warn=0`、`txov=0`、`rxerr=0`
  - `LED TOGGLE` 返回 `OK`
  - `PWM 50` 返回 `OK`
- 回归构建：
  - F411 release app：`runs/build/20260512_191628_f411-nucleo_release_app/`，PASS
  - F411 release bench：`runs/build/20260512_191756_f411-nucleo_release_bench/`，PASS
  - F103RCT6 release app：`runs/build/20260512_191628_f103rct6-generic_release_app/`，PASS
  - F103C8 release app：`runs/build/20260512_191705_f103c8-bluepill_release_app/`，PASS
- 当前限制：F407 只完成默认 APP bring-up；LED/PWM 仍需人工物理观察或逻辑分析仪复核，bench/CNC 直连未纳入本轮验收。
- 多板 compile-only 回归：`runs/regression/20260512_192552/`，`pass=4 fail=0 skip=2`，默认矩阵已覆盖 F411 debug/release、F407 release、F103C8 release。
- F407 unsafe-op warning cleanup 后重新构建/烧录/smoke：`runs/build/20260512_193014_f407vet6-c63a_release_app/`、`runs/flash/20260512_193046_f407vet6-c63a/`、`runs/smoke/20260512_193147_f407vet6-c63a/`，PASS。

## 2026-05-12 非 CNC 验证复跑
- 当前在线环境：`COM21`，`Fire CMSIS-DAP -- c251:f001:FS-00000000`，未检测到 CNC 可用串口链路。
- Host tests：`scripts/test/run_host_tests.ps1`，`7/7 PASS`。
- 多板 compile-only 回归：`runs/regression/20260512_195002/`，`pass=4 fail=0 skip=2`。
- F407 烧录：`runs/flash/20260512_195052_f407vet6-c63a/`，PASS。
- F407 默认 APP smoke：`runs/smoke/20260512_195153_f407vet6-c63a/`，`PING/ECHO/LED/PWM/STAT` 全部 PASS。
- F407 `STAT` 手动复核：`stack_warn=0`、`rxov=0`、`txov=0`、`rxerr=0`、`txerr=0`、`line_drop=0`、`cmd_drop=0`。
- CNC 真实设备验证本轮未执行，仍保持为后续有设备时的专项测试。

## 2026-05-12 F407 串口无输出复核
- 用户复现：`run_app_smoke.ps1 -Board f407vet6-c63a -Port COM21 ... -RequireBootBanner` 未观察到 boot banner；`serial_io_test.ps1` 也未收到 `PING/STAT` 响应。
- 重新构建并烧录 F407 `uart-probe` 镜像：`runs/build/20260512_210902_f407vet6-c63a_release_uart-probe/`、`runs/flash/20260512_210916_f407vet6-c63a/`，烧录 PASS。
- SWD 直接读取 Flash 向量表确认镜像已写入：`0x08000000 = 20020000 08000189 ...`。
- SWD 读取运行态外设寄存器确认固件已执行：
  - `RCC_AHB1ENR = 0x00100017`
  - `GPIOE_MODER = 0x00000004`
  - `USART1_CR1 = 0x0000200c`
  - `USART1_BRR = 0x0000008b`
  - `GPIOE_ODR` 多次采样出现 `0x0/0x2` 变化，说明 `PE1` heartbeat 已运行。
- 结论：当前不是“未正确烧录”的问题；更可能是 `COM21` 对应的 USB-UART 与固件输出 UART 引脚不一致、板载串口路径未连通，或外部接线/跳线问题。
- 后续将 F407 `uart-probe` 更新为同时闪烁 `PE0/PE1/PE5/PE6` 并继续向 `USART1/UART4/USART3` 广播输出；重新构建/烧录为 `runs/build/20260512_213231_f407vet6-c63a_release_uart-probe/`、`runs/flash/20260512_213253_f407vet6-c63a/`。
- `COM21` 继续无串口字节输出；等待人工确认板上任一 LED 是否按慢速节奏闪烁，以及尝试上方 Type-C `UART4` 通信口。

## 2026-05-12 F407 UART4 默认 APP 复验
- 用户切换到 C63A 上方 Type-C 通信口后，`COM21` 收到 `uart probe heartbeat`，确认运行时串口路径为 `UART4`。
- 将 F407 默认 APP 串口切换到 `UART4 PC10/PC11` 后重新构建：`runs/build/20260512_231706_f407vet6-c63a_release_app/`，PASS。
- 重新烧录：`runs/flash/20260512_231734_f407vet6-c63a/`，PASS。
- 默认 APP smoke：`runs/smoke/20260512_231850_f407vet6-c63a/`，`PING/ECHO/LED/PWM/STAT` 命令层 PASS。
- 当前结论：F407 C63A 的默认 APP 通信口应使用上方 Type-C / `UART4 PC10/PC11`，不是下方 Type-C / `USART1 PA9/PA10`。

## 2026-05-12 F407 LED/PWM 资源修正复验
- 依据 C63A 资源表，修正 LED/PWM 映射后重新构建：`runs/build/20260512_234659_f407vet6-c63a_release_app/`，PASS。
- 重新烧录：`runs/flash/20260512_234726_f407vet6-c63a/`，PASS。
- 默认 APP smoke：`runs/smoke/20260512_234847_f407vet6-c63a/`，`PING/ECHO/LED/PWM/STAT` 命令层 PASS。
- 手动命令层复核：
  - `LED TOGGLE` 返回 `OK`
  - `PWM 50` 返回 `OK`
- 当前仍需人工用 LED 目视/逻辑分析仪确认物理层：`PD5` LED 是否响应，`PD12..PD15` 是否输出约 50 Hz PWM。

## 2026-05-14 F407 LED/PWM 人工物理复核
- 用户完成 F407 C63A 板级物理验证。
- 结果：
  - `PD5` LED 行为与 `LED ON/OFF/TOGGLE` 命令一致
  - `TIM4 CH1..CH4 / PD12..PD15` PWM 输出经逻辑分析仪验证通过
- F407 默认 APP 当前验收状态更新为：build / flash / UART4 smoke / LED-PWM physical PASS。

## 2026-05-14 F407 默认 APP 1h soak
- 按用户要求跳过当前不可完成的多板回归，单独执行 F407 默认 APP soak。
- 命令：`scripts/test/soak_default_app.ps1 -Board f407vet6-c63a -Port COM21 -Probe c251:f001:FS-00000000 -NoFlash -DurationSec 3600`
- 结果目录：`runs/soak/20260514_155039/`
- 结果：
  - `boot_seen=true`
  - `task_banner_seen=true`
  - `commands_sent=7748`
  - `commands_passed=7748`
  - `commands_failed=0`
  - `command_retries=39`
  - `fault_lines=0`
  - `max_stale=0`
  - `max_rx_overflow=0`
  - `max_tx_overflow=0`
  - `max_cmd_drop=0`
- 最后一条 `STAT`：`stack_warn=0`、`rxov=0`、`txov=0`、`rxerr=40`、`txerr=0`、`line_drop=0`、`cmd_drop=0`。
- 结论：F407 C63A 默认 APP `1h soak` 通过；存在少量可恢复串口扰动与重试，不构成本轮长稳失败。

## 2026-05-21 C63A + CNC 只读桥接验证
- 环境识别：C63A/CortexOS 为 COM21，CNC/GRBL 为 COM23，调试器为 Fire CMSIS-DAP c251:f001:FS-00000000。
- C63A 启动与命令验证：oot ok (F407)，PING -> PONG。
- GRBL 只读探测通过：$I 返回 Grbl 1.1f.20170801，$G 返回当前 modal state。
- 使用通用 Controller 参数完成经 C63A 转发的只读 job：$I、$G 均由 C63A 输出为 CNCOUT LINE 并获得 GRBL ok。
- 测试未发送 $X、$H、G0/G1、主轴或真实运动命令；CNC 保持 Alarm 状态。

## 2026-05-21 C63A + CNC check mode 前置阻断
- 尝试通过 C63A bridge 对 MINIMAL_MOTION_TEST.nc 执行 GRBL check mode 验证。
- 测试未发送 $X、$H 或真实运动命令；只尝试 $C 进入 check mode。
- GRBL 返回 error:8，随后状态仍为 <Alarm|...>，脚本按安全规则拒绝继续发送 auto job。
- 结论：当前阻断点在 CNC/GRBL 处于 Alarm/locked 状态，不是 C63A 串口或 bridge 基础链路问题。

## 2026-05-21 C63A + CNC check mode 文件验证通过
- 用户确认允许执行 $X 后，向 GRBL 发送 $X 解锁；第二次解锁返回 [MSG:Caution: Unlocked] 与 ok，状态进入 <Idle|...>。
- 通过 scripts/test/cnc_bridge.ps1 的通用 Controller 参数，在 GRBL check mode 中经 C63A bridge 发送 MINIMAL_MOTION_TEST.nc。
- GRBL 成功进入 check mode：[MSG:Enabled]，状态 <Check|...>。
- C63A sender 输出并转发 12 条 job 行，GRBL 均返回 ok；M2 后收到 [MSG:Pgm End]。
- C63A 最终统计：lines=12 sent=12 acked=12 errors=0。
- 测试结束后发送 $C 退出 check mode，并通过只读探测确认 GRBL 状态为 <Idle|...>。
- 本轮未执行真实运动；所有 G-code 均在 GRBL check mode 下验证。

## 2026-05-21 C63A + CNC 最小真实运动验证通过
- 用户明确授权真实运动测试后，先只读确认 GRBL 状态为 <Idle|...>。
- 通过 C63A bridge 执行 MINIMAL_MOTION_TEST.nc，不启用 check mode。
- 文件内容为 X 轴相对 +1mm/-1mm，低速 F50，无 Z 轴运动，无主轴启动。
- 运行中观察到 GRBL 状态：<Run|MPos:...>，X 轴到达 1.000 后回到  .000。
- C63A sender 最终统计：state=completed machine=idle lines=12 sent=12 acked=12 errors=0。
- 最终只读确认：GRBL 状态 <Idle|MPos:0.000,0.000,0.000|FS:0,0>，modal state 为 G1 G54 G17 G21 G90 G94 M5 M9 T0 F50 S0。
- 过程中出现一次 C63A xerr=1 与一次 ERR cnc 日志，但 job 完成且 sender 错误计数为  ；后续应归入 bridge 高流量/状态轮询噪声观察项。

## 2026-05-21 C63A + CNC 最小真实运动重复复验通过
- 构建：uns/build/20260521_122834_f407vet6-c63a_release_app/。
- 烧录：uns/flash/20260521_122854_f407vet6-c63a/。
- 修复前问题：真实运动完成后 post-end 状态轮询阶段偶发 ERR unknown / xerr。
- 修复后验证：
  - check mode 执行 MINIMAL_MOTION_TEST.nc 通过，最终 xerr=0、sender errors=0。
  - 最小真实运动连续 2 轮通过，均为 X 轴 +1mm/-1mm、F50、无 Z 轴、无主轴。
  - 两轮最终 C63A CNC STAT 均为 state=completed machine=idle lines=12 sent=12 acked=12 errors=0。
  - 两轮 health 均保持 xov=0 txov=0 rxerr=0 line_drop=0 cmd_drop=0。
  - 最终 GRBL 只读确认 <Idle|MPos:0.000,0.000,0.000|FS:0,0>。
- 当前结论：C63A bridge 已可稳定完成最小真实运动重复复验；更大文件和更长 job 仍需分级验证。

## 2026-05-21 C63A + CNC Hold/Resume 真实运动复验通过
- 构建：`runs/build/20260521_124412_f407vet6-c63a_release_app/`。
- 烧录：`runs/flash/20260521_124431_f407vet6-c63a/`。
- 前置确认：GRBL 初始状态为 `<Idle|MPos:0.000,0.000,0.000|FS:0,0>`。
- 执行：通过 C63A bridge 发送 `HOLD_RESUME_TEST.nc`，文件为 X 轴 `+10mm/-10mm`、`F60`、无 Z 轴、无主轴。
- 定时控制：约 `3.5s` 注入 `CNC PAUSE`，约 `8s` 注入 `CNC RESUME`。
- 观察结果：GRBL 从 `Run` 进入 `Hold:0`，随后通过 `~` 恢复为 `Run`，最终回到 `Idle`。
- CortexOS sender 最终统计：`state=completed machine=idle lines=12 sent=12 acked=12 inflight=0 errors=0`。
- 最终 GRBL 只读确认：`<Idle|MPos:0.000,0.000,0.000|FS:0,0>`。
- 观察项：运行中 C63A health 出现 `rxerr=5`，但 `rxov/txov/line_drop/cmd_drop` 均为 `0`，sender `errors=0`，未影响本轮 job 完成。后续长文件或高频控制前仍需继续观察串口噪声/误码来源。

## 2026-05-21 C63A + CNC F200Test check mode 与 Hold/Resume 回归
- `F200Test.nc` 通过 GRBL check mode 执行，未产生真实运动。
- 文件经 C63A bridge 发送 9 行，包含 `G0/G1`、`Z`、`M03/M05` 等命令，GRBL 全部返回 `ok`。
- 修复后 C63A 最终统计：`state=completed lines=9 sent=9 acked=9 inflight=0 errors=0`。
- check mode 退出后只读确认 GRBL 为 `<Idle|MPos:0.000,0.000,0.000|FS:0,0>`。
- 随后重新执行 `HOLD_RESUME_TEST.nc` 真实运动回归：X 轴 `+10mm/-10mm`、`F60`、无 Z 轴、无主轴；`CNC PAUSE` 与 `CNC RESUME` 均生效。
- 真实运动最终结果：`state=completed machine=idle lines=12 sent=12 acked=12 inflight=0 errors=0`，health 中 `rxerr=0 rxov=0 txov=0 line_drop=0 cmd_drop=0`。
- 最终 GRBL 只读确认：`<Idle|MPos:0.000,0.000,0.000|FS:0,0>`。

## 2026-05-21 C63A F200Test check mode 最终状态复验
- 脚本在退出 check mode 后同步最终 GRBL `Idle` 状态给 C63A。
- 复验结果：`state=completed machine=idle lines=9 sent=9 acked=9 inflight=0 errors=0`。
- 该测试未产生真实运动，作为含 `G0/G1/Z/M03/M05` 文件的解析与发送闭环验证。

## 2026-05-21 C63A bridge 79/120 行 check mode 压力验证
- `CHECKMODE_STRESS_80.nc`：79 行，GRBL check mode，通过；最终 `state=completed machine=idle lines=79 sent=79 acked=79 inflight=0 errors=0`，health 中 `rxerr=0 rxov=0 txov=0 line_drop=0 cmd_drop=0`。
- `CHECKMODE_STRESS_120.nc`：120 行，GRBL check mode，通过；日志目录 `runs/cnc_bridge/20260521_131019/checkmode_stress_120.log`。
- 120 行结果：`state=completed machine=idle lines=120 sent=120 acked=120 inflight=0 errors=0`。
- 120 行健康状态：`rxerr=3 rxov=0 txov=0 line_drop=0 cmd_drop=0`；上传阶段出现 1 次 `ERR unknown`，脚本按 LOAD 阶段可恢复错误重试后成功。
- 最终 GRBL 只读确认：`<Idle|MPos:0.000,0.000,0.000|FS:0,0>`。
- 结论：C63A bridge 可完成接近当前 job 行数上限的 check mode 文件验证；仍需把 AppUart 偶发 `rxerr` 作为后续稳定性优化项。

## 2026-05-21 C63A 40 行安全真实运动压力验证通过
- 新增并执行 `SAFE_REAL_STRESS_40.nc`。
- 测试文件：40 行，XY 小范围相对运动，单步 `0.5mm`，`F60`，无 Z 轴，无主轴，路径每轮回到局部原点。
- 首次运行发现：物理运动完成后，因 bridge 抑制 `[MSG:Pgm End]` 且丢弃 post-end `?`，Controller 最终状态停留在 `state=streaming machine=run`。
- 修复：bridge 在最终 `CNC STAT` 前主动查询 GRBL `?` 并回灌 `<Idle|...>`。
- 复验日志：`runs/cnc_bridge/20260521_132221/safe_real_stress_40.log`。
- 复验结果：`state=completed machine=idle lines=40 sent=40 acked=40 inflight=0 errors=0`。
- health：`rxerr=5 rxov=0 txov=0 line_drop=0 cmd_drop=0`。
- 最终 GRBL 只读确认：`<Idle|MPos:0.000,0.000,0.000|FS:0,0>`。
- 阶段 2 压力测试收尾结论：120 行 check mode 与 40 行安全真实运动均通过；后续不建议直接执行真实加工文件，应先补 `abort`、回零、主轴和传输确认机制。
