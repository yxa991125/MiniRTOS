# 阶段 2 计划：CNC / GRBL Sender 工程验证

## 1. 阶段目标
阶段 2 的目标是把 CNC / GRBL Sender 做成 CortexOS 的第一个工程验证 APP，用来证明 RTOS 可以承载真实控制类任务，而不是把 RTOS 改造成 CNC 专用系统。

当前第一版目标固定为：
- 主机通过 `AppUart` 把 G-code 行流上传到 STM32。
- STM32 完成轻量 G-code 预处理、静态 job 缓存、sender 状态管理。
- 在 F103RCT6 上通过 PC bridge 连接真实 GRBL 控制板。
- 在人工确认机械安全前，只做只读探测和 fake bridge 闭环，不执行解锁、回零、运动或主轴命令。

## 2. 当前架构

### 2.1 UART 角色
系统固定三类 UART 角色：

- `BootConsole`
- `AppUart`
- `CncUart`

当前 CNC 实验采用两种 transport：

- `CncUart`：未来用于 MCU 直连 GRBL 控制板。
- `Bridge`：当前使用 `AppUart` 输出 `CNCOUT ...`，由 PC bridge 转发到 USB GRBL 设备，再把 GRBL 响应包装为 `CNC RX ...` 回灌 F103。

### 2.2 当前硬件链路

- F103RCT6：`f103rct6-generic`
- F103 AppUart：`COM20` / `19200 8N1`
- GRBL 雕刻机：`COM16` / `115200 8N1`
- ST-LINK：`0483:3748:`
- F411：本轮 CNC bridge 不参与

## 3. Host 控制面
当前命令集：

- `CNC CLEAR`
- `CNC LOAD BEGIN`
- `CNC LOAD LINE <raw gcode line>`
- `CNC LOAD END`
- `CNC START`
- `CNC START NORESET`
- `CNC PAUSE`
- `CNC RESUME`
- `CNC ABORT`
- `CNC STAT`
- `CNC LINK UART`
- `CNC LINK BRIDGE`
- `CNC LINK STAT`
- `CNC RX <raw grbl response>`

返回规则：

- 成功：`OK`
- 非法参数：`ERR ...`
- 超长行：`ERR line_too_long`
- 缓冲区满：`ERR job_full`
- transport 不可用：`ERR uart_unavailable`
- 受损行：`ERR line_drop`

## 4. G-code 预处理边界
第一版只做轻量预处理：

- trim 首尾空白
- 去空行
- 去掉 `;...` 和 `( ... )` 注释
- 转大写
- 超长行拒绝

当前不做：

- 完整 G-code 语义翻译
- 坐标系 / 模态状态重写
- 圆弧重算
- 运动规划
- probing / heightmap / autolevel
- 文件系统 / SD 卡

## 5. Sender 状态机
当前 sender 状态：

- `Disconnected`
- `Idle`
- `AwaitBanner`
- `Streaming`
- `Hold`
- `Aborting`
- `Completed`
- `Faulted`

响应处理：

- `Grbl ...` banner
- `<Idle|...>` / `<Run|...>` / `<Hold:...>` / `<Queue|...>` / `<Alarm|...>` / `<Check|...>`
- `ok`
- `error:n`

实时命令：

- `0x18`：软复位
- `?`：状态查询
- `!`：Hold
- `~`：Resume

## 6. 当前实现状态

### 6.1 已完成
- `src/cnc_gcode.rs`：G-code 行预处理。
- `src/cnc_sender.rs`：sender 状态机、job 装载、bridge transport、GRBL 响应处理。
- `src/device/cnc_uart.rs`：CNC UART 角色门面。
- `src/app_protocol.rs` / `src/app.rs`：CNC 命令面、`CNC LINK`、`CNC RX`。
- `scripts/test/cnc_bridge.ps1`：fake GRBL、真实 GRBL 只读探测、PC bridge 转发。
- `f103rct6-generic`：独立 `256K Flash / 48K RAM` profile，承载完整 CNC sender runtime。

### 6.2 已验证
- F103 启动与 `PING` 正常。
- `CNC STAT` 初始状态正常：`state=disconnected`、`errors=0`。
- Fake GRBL bridge 可完成 `$I` job，最终进入 `completed`。
- 真实 GRBL 只读探测可返回 `?`、`$I`、`$G`。
- 真实 GRBL bridge 已完成 `$X` 解锁和 `G4 P0.1` 无运动控制复验。
- `F200Test.nc` 已完成 fake GRBL 整文件 sender 闭环。
- `F200Test.nc` 已在真实 GRBL `check mode` 下完成 9 行解析/发送验证，最终 `sent=9`、`acked=9`、`errors=0`。
- `MINIMAL_MOTION_TEST.nc` 已在真实 GRBL `check mode` 下完成 12 行解析/发送验证，最终 `sent=12`、`acked=12`、`errors=0`。
- `MINIMAL_MOTION_TEST.nc` 已完成真实 GRBL 最小 X 轴往返运动，最终 `sent=12`、`acked=12`、`errors=0`，GRBL 回到 `Idle`。
- `HOLD_RESUME_TEST.nc` 已在真实 GRBL `check mode` 下完成 12 行解析/发送验证，最终 `sent=12`、`acked=12`、`errors=0`。
- `cnc_bridge.ps1` 已支持 `-TimedF103Commands`，可用于后续定时注入 `CNC PAUSE` / `CNC RESUME` / `CNC ABORT` / `CNC STAT`。
- `HOLD_RESUME_TEST.nc` 已完成真实 GRBL `hold/resume` 功能复验，最终 `sent=12`、`acked=12`、`errors=0`，GRBL 回到 `Idle`。
- C63A bridge 已完成 `CHECKMODE_STRESS_80.nc` 与 `CHECKMODE_STRESS_120.nc` 的 check mode 压力验证，120 行最终 `state=completed`、`machine=idle`、`errors=0`。
- C63A bridge 已完成 `SAFE_REAL_STRESS_40.nc` 的 40 行安全真实运动压力验证，最终 `state=completed`、`machine=idle`、`errors=0`，GRBL 回到 `Idle`。
- `board-f103c8-bluepill` 继续作为低资源默认 APP profile，不作为完整 CNC sender runtime 目标。

## 7. 当前安全边界
人工确认前允许：

- `PING`
- `STAT`
- `CNC STAT`
- `CNC CLEAR`
- `CNC LOAD BEGIN`
- `CNC LOAD LINE ...`
- `CNC LOAD END`
- `CNC LINK BRIDGE`
- fake GRBL bridge
- 真实 GRBL `?` / `$I` / `$G`
- 真实 GRBL `$C` check mode 下的解析验证

人工确认前禁止：

- `$X`
- `$H`
- `G0` / `G1` / `G2` / `G3`
- `M3` / `M4` / `M5`
- 任何可能造成轴运动、主轴启动或解除报警状态的命令

说明：
- 默认 `CNC START` 会先输出 GRBL 软复位 `0x18`。
- `CNC START NORESET` 仅用于已由 PC 侧确认 GRBL `check mode` 的场景，避免软复位退出 check mode。
- 真实 GRBL 自动 job 必须显式使用 `-AllowReset` 或 `-NoResetOnStart`，并在人工确认设备安全后执行。

## 8. 当前问题与修复

### 8.1 F103RCT6 RAM profile
历史问题：`f103rct6-generic` 曾复用 C8 `20K RAM` 保守 profile，启用 sender 后出现状态区损坏。

当前状态：已新增独立 `board-f103rct6-generic` 与 `memory/f103rct6-generic.x`，问题关闭。

### 8.2 AppUart bridge 节流
历史问题：F103 `19200` AppUart 在 reset 后连续命令和快速 `CNC RX` 回灌下会偶发 `ERR line_drop` 或 `ERR no_job`。

当前修复：
- `cnc_bridge.ps1` 增加 `StartupDrainMs`、`F103CommandGapMs`、`F103RxGapMs`、`BridgeResponseDelayMs`。
- `cnc_bridge.ps1` 自动 job 上传改为等待 F103 `OK/ERR`，对 `ERR line_drop` 做有限重试。
- bridge transport 的状态轮询降到 `500ms`，降低低速 AppUart 压力。

### 8.3 Check mode 与 NORESET 启动
历史问题：真实 GRBL `$C` check mode 下，sender 默认 `CNC START` 会先发送 `0x18` 软复位，导致 check mode 被退出。

当前修复：
- 新增 `CNC START NORESET`，用于由 PC bridge 先确认 `$C` check mode 后直接开始发送 job。
- `cnc_bridge.ps1` 增加 `-EnableCheckMode`、`-NoResetOnStart`、`-DisableCheckModeAfter`。
- `cnc_sender` 增加 `[MSG:Pgm End]` 处理与 `M02` 后完成判定。

## 9. 下一步计划

### 9.1 阶段 2 收尾后的非阻塞优化
- 保持 fake GRBL bridge、真实 GRBL 只读探测和 check mode 文件验证作为回归入口。
- 优化 `CNC PAUSE` / `CNC RESUME` 从 host 注入到 Controller 输出 `!` / `~` 的延迟。
- 收敛 AppUart 在高流量 bridge 下的低频 `rxerr`。
- 为长文件上传设计更明确的传输确认机制，例如序号、校验、批量 ACK 或更可靠物理链路。
- 在 `abort`、回零、主轴控制可靠前，不执行真实加工文件。

### 9.2 后续真实设备验证
按顺序进入：

1. `ABORT` / 急停恢复路径复核。
2. `$H` 回零路径验证。
3. 主轴控制的空载安全验证。
4. 更长但仍低风险的真实运动文件。
5. 真实加工文件前的 check mode 与人工安全审查。
6. 真实加工文件小样本验证。

## 10. 阶段通过标准
当前“接入真实控制板前”的通过标准已经基本满足：

- host -> STM32 的 G-code 装载链路可用。
- STM32 的 CNC 控制命令面可用。
- bridge transport 可产生 `CNCOUT` 并处理 `CNC RX`。
- fake GRBL 闭环完成。
- 真实 GRBL 只读探测完成。
- 真实 GRBL check mode 下的 `F200Test.nc` 解析/发送完成。
- 真实 GRBL check mode 下的 `MINIMAL_MOTION_TEST.nc` 解析/发送完成。
- 真实 GRBL 最小 X 轴往返运动完成。
- 真实 GRBL check mode 下的 `HOLD_RESUME_TEST.nc` 解析/发送完成。
- 真实 GRBL `hold/resume` 功能复验完成。
- 真实 GRBL check mode 下的 79 行与 120 行压力验证完成。
- 真实 GRBL 下的 40 行安全真实运动压力验证完成。
- 代码结构仍保持“RTOS 底座 + CNC 样板应用”的边界。

阶段 2 可以按“GRBL sender 工程原型闭环”收尾。下一阶段通过标准将以实时控制延迟优化、`abort`、回零、主轴控制和更复杂 G-code 的人工安全测试为准。


