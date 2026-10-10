# Phase 2 CNC 测试问题与处理建议

## 1. 文档目的
本文档用于归档 Phase 2 CNC/GRBL Sender 实验中遇到的问题、现象、影响和建议处理方案。

它不是开发日志，也不是最终测试报告；正式测试结论仍以 `TESTING.md` 和 `TEST_LOG.md` 为准。

## 2. 当前实验环境
- MCU 板卡：`f103rct6-generic`
- F103 AppUart：`COM20`，`19200 8N1`
- GRBL 雕刻机串口：`COM16`，`115200 8N1`
- 调试器：`ST-LINK 0483:3748:`
- F411：本轮不参与

## 3. 已确认基础链路

### 3.1 F103 AppUart
F103 已能正常启动并响应：

```text
boot ok (F103)
PONG
```

已验证命令：
- `PING`
- `STAT`
- `CNC CLEAR`
- `CNC LOAD BEGIN`
- `CNC LOAD LINE G4 P0.1`
- `CNC LOAD END`
- `CNC STAT`
- `CNC START`
- `CNC ABORT`

当前状态：`CNC LINK BRIDGE` 已接入，fake GRBL bridge 下 `CNC START` 可以输出 `CNCOUT RT` / `CNCOUT LINE`，并在回灌 `ok` 后推进到 `completed`。`CNC ABORT` 仍只允许在 sender 处于运行、保持、等待 banner 或 fault 状态时执行。

### 3.2 GRBL 雕刻机
雕刻机串口已确认是 GRBL 设备：

```text
Grbl 1.1f ['$' for help]
[MSG:'$H'|'$X' to unlock]
```

只读查询结果：

```text
<Alarm|MPos:0.000,0.000,0.000|FS:0,0|Ov:100,100,100>
[VER:1.1f.20170801:]
[OPT:VZ,15,128]
[GC:G0 G54 G17 G21 G90 G94 M5 M9 T0 F0 S0]
```

说明：
- 控制板早期处于 `Alarm` 状态。
- 后续已在人工确认急停可用后完成 `$X + G4 P0.1` 无运动复验。
- 当前已完成真实 GRBL `check mode` 下的 `F200Test.nc` 解析/发送验证；没有在真实运动模式下执行轴运动或主轴命令。

## 4. 问题归档

### 4.1 GRBL 行结束符导致双 `ok`

#### 现象
PC 直接向 GRBL 发送 `$I\r\n` 或 `$G\r\n` 时，每条命令后会出现两个 `ok`。

#### 复验
改为发送 `$I\r` 和 `$G\r` 后，每条命令只返回一个 `ok`。

#### 判断
GRBL 将 `\r` 作为命令结束，同时把后续 `\n` 视为一条空命令，因此额外返回一个 `ok`。

#### 影响
如果 PC bridge 使用 `WriteLine()` 或默认 `\r\n`，可能导致：
- sender 误以为额外命令已完成；
- GRBL 窗口推进计数错误；
- 后续真实 job 发送时出现状态错位。

#### 建议处理
PC bridge 发往 GRBL 的普通 G-code 命令必须只追加 `\r`，不能使用 `\r\n`。

当前固件中的直接 `CncUart` sender 已经只发送 `\r`，该问题主要约束后续 PC bridge 脚本实现。

### 4.2 `CNC START` 离线保护问题已关闭

#### 历史现象
早期 F103 侧执行 `CNC START` 返回：

```text
ERR sender_offline
```

#### 当前状态
已实现 PC bridge transport：
- F103 通过 `AppUart` 输出 `CNCOUT ...` 帧；
- PC bridge 将 `CNCOUT` 转发到 fake GRBL 或真实 GRBL；
- PC bridge 将 GRBL 响应包装为 `CNC RX ...` 注入 F103；
- sender 状态机仍运行在 F103 上，PC bridge 只做 USB Host 转发。

#### 复验结果
当前 fake GRBL bridge 已能完成 `$I` 安全 job：

```text
CNC state=completed machine=idle loading=0 runtime=online link=bridge
CNC lines=1 sent=1 acked=1 inflight=0 inflight_lines=0
CNC errors=0 last_error=0 last_resp_len=36
```
### 4.3 GRBL 当前处于 `Alarm` 状态

#### 现象
`?` 返回：

```text
<Alarm|...>
```

#### 判断
这通常表示控制板上电后尚未完成回零或解锁。

#### 影响
在 `Alarm` 状态下，不应直接发送运动命令。

#### 建议处理
真实运动测试前必须人工确认机械安全，再选择：
- `$H`：执行回零；
- `$X`：解锁。

在未确认机械安全前，只允许执行：
- `?`
- `$I`
- `$G`
- 其他明确无运动副作用的只读命令。

### 4.4 F103 启用 sender 任务后 RAM 余量不足

#### 现象
启用 F103 `cnc_sender::sender_task` 后，固件能启动，但 `CNC STAT` 在刚启动后即出现异常字段：

```text
CNC state=disconnected machine=home loading=0 runtime=online link=uart
CNC lines=0 sent=6 acked=1 inflight=5 inflight_lines=0
CNC errors=536870912 last_error=38629 last_resp_len=1000
```

这些值不符合 `SenderCore::new()` 的初始状态，说明 sender 核心状态区已经被破坏。

#### 定位
修复前，`f103rct6-generic` 复用 `board-f103c8-bluepill` feature 和 `memory/f103c8-bluepill.x`，RAM 按 `20K` 保守值链接。

构建产物 RAM 使用情况：

```text
.data = 1200 bytes
.bss  = 18220 bytes
```

静态数据合计约 `19.4K`，距离 `20K` RAM 顶部只剩约 `1K` 左右给 MSP / 异常栈使用。启用 sender 任务后，新增 sender 栈和相关静态状态让 F103 保守内存布局进入危险区，容易出现栈与静态区相互踩踏。

#### 影响
- 不能继续用当前固件对真实 GRBL 执行 `CNC START`。
- Fake bridge 虽然能观察到 `CNCOUT RT` 和 `CNCOUT LINE`，但 sender 状态统计已不可信。
- 在修复 RAM 布局或压缩静态占用前，Phase 2A 只能停留在环境检测和协议脚本验证。

#### 修复记录
已采用“独立 RCT6 board profile”修复：

- 新增 `board-f103rct6-generic` feature。
- 新增 `memory/f103rct6-generic.x`，按 `256K Flash / 48K RAM` 链接。
- `scripts/config/board_profiles.json` 中 `f103rct6-generic` 已从 `board-f103c8-bluepill` 拆出。
- `f103c8-bluepill` 继续保留 `64K Flash / 20K RAM` 保守 profile，不承诺运行完整 CNC sender runtime。

同时发现 F103 轮询任务优先级存在交互链路饥饿问题，已将 F103 运行时优先级调整为：

```text
tx > cmd > rx > sender > health
```

#### 修复后验证
修复后 `CNC STAT` 已恢复正常：

```text
CNC state=disconnected machine=unknown loading=0 runtime=online link=uart
CNC lines=0 sent=0 acked=0 inflight=0 inflight_lines=0
CNC errors=0 last_error=0 last_resp_len=0
```

Fake GRBL bridge 完成后状态正常：

```text
CNC state=completed machine=idle loading=0 runtime=online link=bridge
CNC lines=1 sent=1 acked=1 inflight=0 inflight_lines=0
CNC errors=0 last_error=0 last_resp_len=2
```


### 4.5 F103 AppUart bridge 节流问题

#### 现象
在 fake GRBL bridge 中，如果 reset 后立即连续写入多条 `CNC ...` 命令，或在 F103 刚输出 `CNCOUT` 后立刻回灌多条 `CNC RX ...`，低速 `19200` AppUart 链路上会偶发：

```text
ERR line_drop
ERR no_job
```

#### 判断
这不是 G-code 语义错误，而是测试脚本在 F103 启动输出、命令输入、bridge 回灌三类流量之间没有做足够节流，导致 F103 UART 接收链路出现低频损坏行。

#### 修复
已做两层修复：
- `cnc_bridge.ps1` 增加默认节流：`StartupDrainMs=1500`、`F103CommandGapMs=120`、`F103RxGapMs=100`、`BridgeResponseDelayMs=150`。
- `cnc_sender` 对 bridge transport 使用更低频的状态轮询：`BRIDGE_STATUS_POLL_MS=500`，避免通过低速 AppUart 过度输出 `?` 轮询。

#### 复验
修复后 fake GRBL bridge 默认参数可完成 `$I` job，最终 `CNC STAT` 为：

```text
CNC state=completed machine=idle loading=0 runtime=online link=bridge
CNC lines=1 sent=1 acked=1 inflight=0 inflight_lines=0
CNC errors=0 last_error=0 last_resp_len=36
```


### 4.6 真实 GRBL 解锁与无运动控制复验

#### 操作
在人工确认急停可用后，通过 F103 bridge 执行：

```text
$X
G4 P0.1
```

命令使用 `-AllowReset` 和 `-AllowUnlock`，但未使用 `-AllowMotion`，因此不允许轴运动和主轴命令。

#### 结果
GRBL 输出：

```text
[MSG:Caution: Unlocked]
ok
ok
<Idle|MPos:0.000,0.000,0.000|FS:0,0>
```

F103 输出：

```text
CNC state=completed machine=idle loading=0 runtime=online link=bridge
CNC lines=2 sent=2 acked=2 inflight=0 inflight_lines=0
CNC errors=0 last_error=0 last_resp_len=36
```

#### 判断
- F103 bridge 已能通过真实 GRBL 控制链路完成“解锁 + 无运动 dwell”控制。
- 当前仍未验证轴运动、主轴控制、暂停/恢复/急停闭环。
- 下一步进入真实位移前，必须明确轴、方向、距离、进给速度和物理安全边界。


### 4.7 F200Test.nc 文件接入评估

#### 静态分析
`F200Test.nc` 有 9 条有效命令，低于当前 F103 job 上限。文件包含：

```text
G90
G1 Z-10 F200
M03 S1000
G0 X-70.0 Y-60.0 Z-25.0
G0 Z-2.0
G0 X-1.0 Y-1.0 Z-2.0
M05
G4 P1
M02
```

#### 风险
该文件包含真实轴运动和主轴命令，不适合作为真实雕刻机首个执行文件。

#### 已完成验证
已通过 fake GRBL bridge 加载并发送整份文件。复验结果：

```text
CNC state=completed machine=idle loading=0 runtime=online link=bridge
CNC lines=9 sent=9 acked=9 inflight=0 inflight_lines=0
CNC errors=0 last_error=0 last_resp_len=2
```

随后在真实 GRBL `check mode` 下完成整份文件解析/发送验证：

```text
GRBL [MSG:Enabled]
GRBL <Check|MPos:0.000,0.000,0.000|FS:0,0|WCO:0.000,0.000,0.000>
CNC state=completed machine=check loading=0 runtime=online link=bridge
CNC lines=9 sent=9 acked=9 inflight=0 inflight_lines=0
CNC errors=0 last_error=0 last_resp_len=59
GRBL <Idle|MPos:0.000,0.000,0.000|FS:0,0|WCO:0.000,0.000,0.000>
```

#### 发现的问题
首次使用较快上传节奏时，F103 只装载了 7 行，出现 `ERR line_drop`。后续已在 `cnc_bridge.ps1` 中加入 F103 命令级 ACK/ERR 等待与 `ERR line_drop` 重试，避免 host 在 `19200` AppUart 上继续盲写下一行。

真实 GRBL `check mode` 复验还暴露了两个 sender 边界：
- 进入 GRBL `$C` check mode 后，不能再由 sender 发送 `0x18` 软复位，否则会退出 check mode。因此新增 `CNC START NORESET`。
- GRBL 在 `M02` 后返回 `[MSG:Pgm End]` 再返回 `ok`，sender 需要把该消息纳入完成判定。当前已修正。

#### 结论
- `F200Test.nc` 可用于 fake bridge / sender 完整性测试。
- `F200Test.nc` 已能在真实 GRBL `check mode` 下完成解析/发送闭环。
- `F200Test.nc` 仍不能直接作为真实雕刻机首个运动测试文件；真实运动测试应先使用更小、更可控的单轴极小位移文件。

### 4.8 真实 GRBL check mode 复验

#### 操作
在真实 GRBL 设备上先启用 `$C` check mode，确认状态进入 `<Check|...>` 后，通过 F103 bridge 执行 `F200Test.nc`：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 `
  -F103Port COM20 `
  -GrblPort COM16 `
  -ResetF103 `
  -AutoSafeJob `
  -AutoJobFile F200Test.nc `
  -AllowMotion `
  -NoResetOnStart `
  -EnableCheckMode `
  -DisableCheckModeAfter `
  -RunMs 12000 `
  -F103CommandGapMs 300 `
  -F103CommandAckMs 800 `
  -F103CommandRetries 5 `
  -F103RxGapMs 200 `
  -BridgeResponseDelayMs 250 `
  -StartupDrainMs 2500
```

#### 结果
- GRBL 进入 `Check` 状态后接收 9 条 G-code 行。
- F103 sender 最终统计：`lines=9 sent=9 acked=9 errors=0`。
- 退出 check mode 后 GRBL 状态为 `Idle`。
- 本轮没有执行真实轴运动或主轴启动。

#### 注意
F103 内部 `machine` 字段在退出 check mode 后可能仍显示最近一次转发给它的 `check` 状态；这是因为最终 `Idle` 查询直接由 PC 读 GRBL，没有再回灌给 F103，不代表 GRBL 仍处于 check mode。

### 4.9 最小真实运动文件准备

#### 文件
新增 `MINIMAL_MOTION_TEST.nc`，作为首个真实运动前的最小测试文件。

#### 设计原则
- 不启动主轴，显式 `M5`。
- 不移动 Z 轴。
- 使用 `G91` 相对模式，降低坐标系误用风险。
- 仅 X 轴 `+1mm` 后 `-1mm` 返回。
- 低速 `F50`。

#### Check mode 复验
已在真实 GRBL `check mode` 下完成解析/发送验证：

```text
CNC state=completed machine=check loading=0 runtime=online link=bridge
CNC lines=12 sent=12 acked=12 inflight=0 inflight_lines=0
CNC errors=0 last_error=0 last_resp_len=37
GRBL <Idle|MPos:0.000,0.000,0.000|FS:0,0|WCO:0.000,0.000,0.000>
```

复验过程中，在 job 完成后的状态轮询阶段观察到一次 F103 `ERR line_drop`，但 12 条 job 行均已发送并 ACK，最终 `CNC STAT` 的 sender 错误计数仍为 `0`。该现象归入已知的低速 AppUart 回灌噪声，不影响本次文件解析结论。

#### 结论
该文件可以作为首个真实运动候选文件，但执行前仍必须人工确认急停、X 轴方向、机械空间、夹具、刀具和线缆安全。

### 4.10 最小真实运动复验

#### 操作
在确认急停和 X 轴空间安全后，使用 `MINIMAL_MOTION_TEST.nc` 执行真实运动路径。

#### 结果
GRBL 报告执行了 X 轴低速往返：

```text
<Run|MPos:0.295,0.000,0.000|FS:50,0>
<Idle|MPos:1.000,0.000,0.000|FS:0,0>
<Run|MPos:0.601,0.000,0.000|FS:50,0>
<Idle|MPos:0.000,0.000,0.000|FS:0,0>
```

F103 最终状态：

```text
CNC state=completed machine=idle loading=0 runtime=online link=bridge
CNC lines=12 sent=12 acked=12 inflight=0 inflight_lines=0
CNC errors=0 last_error=0 last_resp_len=36
```

GRBL 最终状态：

```text
<Idle|MPos:0.000,0.000,0.000|FS:0,0>
```

#### 发现的问题
上传 `M2` 行时出现一次 `ERR line_drop`，host 侧命令级重试后成功，最终 sender 统计 `errors=0`。该现象说明 F103 `19200` AppUart 链路仍可能出现低频损坏行，但当前重试机制可恢复。

#### 结论
- CortexOS F103 bridge 已完成真实 GRBL 最小 X 轴往返运动复验。
- 本轮未启动主轴，未移动 Z 轴。
- 后续应继续验证 `hold/resume/abort`，再进入回零、主轴和复杂 G-code。

### 4.11 Hold / Resume 候选文件准备

#### 文件
新增 `HOLD_RESUME_TEST.nc`，作为后续真实 `hold/resume` 测试候选文件。

#### 设计原则
- 不启动主轴，显式 `M5`。
- 不移动 Z 轴。
- 使用 `G91` 相对模式。
- X 轴 `+10mm` 后 `-10mm` 返回。
- 低速 `F60`，为 `CNC PAUSE` / `CNC RESUME` 留出观察时间。

#### Check mode 复验
已在真实 GRBL `check mode` 下完成解析/发送验证：

```text
CNC state=completed machine=check loading=0 runtime=online link=bridge
CNC lines=12 sent=12 acked=12 inflight=0 inflight_lines=0
CNC errors=0 last_error=0 last_resp_len=37
GRBL <Idle|MPos:0.000,0.000,0.000|FS:0,0|WCO:0.000,0.000,0.000>
```

#### 脚本准备
`cnc_bridge.ps1` 已新增定时 F103 控制命令：

```powershell
-TimedF103Commands '2500:CNC PAUSE','6000:CNC RESUME'
```

安全门：
- `CNC PAUSE` / `CNC RESUME` / `CNC ABORT` 需要 `-AllowRealtimeControl`。
- `CNC ABORT` 还需要 `-AllowAbort`。

#### 结论
软件链路已准备好真实 `hold/resume` 测试，但尚未执行真实 `hold/resume` 运动。执行前需要人工确认 X 轴 10mm 往返空间和观察条件。

### 4.12 Hold / Resume 真实复验

#### 操作
在确认急停和 X 轴 `10mm` 往返空间安全后，使用 `HOLD_RESUME_TEST.nc` 执行真实运动，并通过脚本定时注入：

```text
2500:CNC PAUSE
6000:CNC RESUME
```

#### 结果
GRBL 状态显示 feed hold 与 cycle start 生效：

```text
<Hold:1|MPos:4.501,0.000,0.000|FS:0,0|Ov:100,100,100>
<Hold:0|MPos:4.520,0.000,0.000|FS:0,0>
<Run|MPos:4.543,0.000,0.000|FS:60,0>
```

最终状态：

```text
CNC state=completed machine=idle loading=0 runtime=online link=bridge
CNC lines=12 sent=12 acked=12 inflight=0 inflight_lines=0
CNC errors=0 last_error=0 last_resp_len=58
GRBL <Idle|MPos:0.000,0.000,0.000|FS:0,0|Ov:100,100,100>
```

#### 发现的问题
- `CNC PAUSE` / `CNC RESUME` 从 host 注入到 F103，再由 F103 输出 `!` / `~` 存在明显延迟。当前功能通过，但控制实时性还不能作为最终指标。
- 测试期间 F103 输出多次 `ERR line_drop`，health 中 `rxerr=4`、`line_drop=4`。最终 sender `errors=0`，说明 job 完成不受影响，但 bridge 高流量下的 AppUart 可靠性仍需改进。
- 测试期间出现 `stack_warn=1`，需在后续阶段复核 F103 任务栈水位，特别是 `cmd/rx/tx/sender` 的峰值占用。

#### 结论
- CortexOS F103 bridge 已完成真实 GRBL `hold/resume` 功能复验。
- 该复验属于“功能通过”，不代表实时控制路径已经达到工程最终质量。
- 后续优化重点是实时控制命令优先级、F103 AppUart 抗干扰和任务栈水位。

## 5. 后续测试建议

### 5.1 短期
- 保持真实运动保守策略，不直接发送实际运动命令。
- fake GRBL 与真实 GRBL check mode 作为当前主要回归路径。
- bridge 脚本必须显式设置 GRBL 行结束符为 `\r`，并保持 F103 命令级 ACK/ERR 重试。

### 5.2 真实运动前的建议顺序
建议顺序：

1. fake GRBL：验证 `CNCOUT` / `CNCRX` 帧格式和 sender 状态推进。
2. 真实 GRBL 只读：通过 bridge 发送 `?`、`$I`、`$G`。
3. 真实 GRBL check mode：验证包含运动/主轴命令的文件只做解析、不运动。
4. 单独设计极小位移、低速、无主轴或受控主轴测试文件。
5. 人工确认安全后，再进入 `$H` / `$X`、最小运动、hold/resume/abort。

## 6. 当前结论
当前硬件环境已满足 Phase 2A 的外部链路前置条件：
- F103 AppUart 可用；
- GRBL 串口可用；
- GRBL 协议确认为 `1.1f`；
- `f103rct6-generic` 的 RAM profile 与 sender 状态异常问题已修复；
- 真实 GRBL `$X + G4 P0.1` 无运动复验已完成；
- `F200Test.nc` 已在真实 GRBL check mode 下完成解析/发送闭环。

下一步若进入真实运动，必须另行制定极小位移、低速、无主轴或受控主轴的人工安全测试脚本。



## 2026-05-21 C63A check mode 前置阻断
- 环境：C63A COM21，GRBL/CNC COM23。
- 已完成：C63A 启动、GRBL 只读探测、C63A bridge 转发 $I / $G。
- 阻断：尝试进入 GRBL check mode 时，$C 返回 error:8，状态保持 <Alarm|...>。
- 安全处理：脚本确认 check mode 未进入后拒绝发送 MINIMAL_MOTION_TEST.nc，未发送 $X、$H、G0/G1、主轴或真实运动命令。
- 处理建议：若继续 check mode 文件验证，需要人工确认机床安全后先解除 Alarm，例如 $X；若使用 $H，可能触发回零运动，必须单独确认限位与急停。

## 2026-05-21 C63A check mode 文件验证通过
- 在用户确认允许 $X 后，GRBL 解锁成功，状态进入 <Idle|...>。
- 使用 C63A 作为 CortexOS Controller，经 PC bridge 转发 MINIMAL_MOTION_TEST.nc。
- 验证路径：$C 进入 check mode -> C63A 装载 12 行 G-code -> CNC START NORESET -> GRBL check mode 返回 ok / [MSG:Pgm End] -> $C 退出 check mode。
- C63A sender 统计：lines=12 sent=12 acked=12 errors=0。
- 退出后直接只读探测确认 GRBL 为 <Idle|...>。
- 结论：C63A 可替代早期 F103 路径完成 CNC sender 的文件级 check mode 验证；下一步如果要做真实运动，必须重新进行人工安全确认，并单独允许运动命令。

## 2026-05-21 C63A 最小真实运动验证通过
- 前置：用户授权真实运动，GRBL 初始状态 <Idle|...>。
- 执行：C63A bridge 发送 MINIMAL_MOTION_TEST.nc，包含 X 轴 +1mm/-1mm，F50，无 Z 轴和主轴启动。
- 结果：GRBL 进入 <Run|...>，位置从  .000 到 1.000 再回到  .000。
- C63A sender 统计：lines=12 sent=12 acked=12 errors=0，最终 state=completed machine=idle。
- 最终 GRBL 状态：<Idle|MPos:0.000,0.000,0.000|FS:0,0>。
- 观察项：运行中出现一次 ERR cnc 与 xerr=1，但未影响 sender 完成；后续真实作业前应继续优化 bridge 状态轮询和响应回灌节奏。

## 2026-05-21 C63A bridge post-end 噪声收敛
- 现象：C63A 最小真实运动功能通过，但结束阶段偶发 ERR unknown / xerr=1~2，主要集中在 GRBL [MSG:Pgm End] 与后续状态轮询回灌窗口。
- 修复：
  - PC bridge 对 GRBL 写入后立即短窗口 drain 响应，减少 burst 回灌。
  - 默认抑制 [MSG:Pgm End] 回灌，只保留 ok + Idle 作为完成判定输入。
  - 程序结束后丢弃 Controller 侧继续输出的 post-end CNCOUT RT ?，避免无意义状态查询。
  - C63A 固件 bridge 轮询周期调整为 1000ms，并增强 sender completed 收敛。
  - APP bridge 模式增加裸 GRBL 响应容错。
- 复验：
  - check mode 执行 MINIMAL_MOTION_TEST.nc：通过，xerr=0。
  - 最小真实运动连续 2 轮：通过，均 lines=12 sent=12 acked=12 errors=0，health xerr=0。
- 剩余风险：该结论只覆盖小文件、低速、短距离真实运动；更长 G-code 文件、暂停恢复、abort、错误恢复仍需后续分级验证。

## 2026-05-21 C63A Hold/Resume 完成态收敛修复与复验
- 问题：真实 `HOLD_RESUME_TEST.nc` 已完成物理运动，GRBL 返回 `Idle`，但 C63A sender 曾停留在 `streaming`，显示 `acked=10`、`inflight=6`。
- 原因：PC bridge 为降低结束阶段噪声抑制了 `[MSG:Pgm End]` 回灌，导致 firmware 侧缺少一个尾部完成信号；同时尾部 `ok` 与状态响应在 bridge 高流量窗口下可能被延后或被过滤。
- 修复：`src/cnc_sender.rs` 在 bridge 模式下增加终态收敛规则：当所有 job 行已发出，且 GRBL 状态回到 `Idle/Check`，即允许清空 inflight 并设置 `state=completed`。直连 UART 模式仍保留严格 `inflight_len == 0` 条件。
- 复验：重新构建并烧录 C63A 后，执行 `HOLD_RESUME_TEST.nc` 真实运动，定时注入 `CNC PAUSE` 与 `CNC RESUME`。
- 结果：GRBL `Run -> Hold:0 -> Run -> Idle`，最终 `MPos:0.000,0.000,0.000`；C63A `CNC STAT` 为 `state=completed machine=idle lines=12 sent=12 acked=12 inflight=0 errors=0`。
- 剩余观察项：本轮 health 中出现 `rxerr=5`，但无 overflow、line_drop 或 sender error。该项归入后续高流量/长文件 bridge 稳定性观察，不阻塞当前最小真实运动与 hold/resume 功能结论。

## 2026-05-21 C63A F200Test check mode 尾部状态问题
- 现象：首次执行 `F200Test.nc` check mode 时，GRBL 全部返回 `ok` 且无错误，但 C63A `CNC STAT` 显示 `state=streaming machine=unknown lines=9 sent=9 acked=9 inflight=0`。
- 根因：`[MSG:Pgm End]` 可将 sender 置为 `completed`，但后续尾部 `ok` 进入通用 `ok` 分支后，因为 `machine_state=unknown` 又把状态回退为 `streaming`。
- 修复：`src/cnc_sender.rs` 禁止 `Completed` 状态被尾部 `ok` 回退；`scripts/test/cnc_bridge.ps1` 在 check mode 下强制转发 `[MSG:Pgm End]`。
- 复验：`F200Test.nc` check mode 最终 `state=completed lines=9 sent=9 acked=9 inflight=0 errors=0`；随后 `HOLD_RESUME_TEST.nc` 真实运动回归通过，最终 GRBL 回到 `MPos:0.000,0.000,0.000`。
- 当前状态：C63A bridge 已覆盖只读探测、check mode 文件验证、最小真实运动、hold/resume 真实运动。后续进入更长 G-code 或更高频控制前，需要单独做分级压力与安全验证。

## 2026-05-21 C63A check mode 最终 machine 状态补齐
- 追加修复：`scripts/test/cnc_bridge.ps1` 在退出 check mode 后查询一次 `?`，并将 `<Idle|...>` 回灌给 Controller。
- 复验：`F200Test.nc` 最终 `CNC STAT` 已从 `state=completed machine=unknown` 收敛为 `state=completed machine=idle`。

## 2026-05-21 C63A 长文件 check mode 压力验证
- 新增压力样本：`CHECKMODE_STRESS_80.nc` 与 `CHECKMODE_STRESS_120.nc`。
- 测试边界：仅 GRBL check mode，不产生真实运动；120 行样本接近当前 C63A `MAX_JOB_LINES=128` 上限。
- 首次 120 行快速上传失败：上传阶段出现 `rxerr` 与 `ERR unknown`，未进入 sender streaming，也未发送真实运动。
- 修复策略：PC bridge 脚本仅对 `CNC LOAD ...` 阶段加入可恢复重试，将 `ERR unknown/ERR cnc/ERR line_drop/空白响应` 视为可能的串口帧损坏；运行控制命令不放宽。
- 复验结果：120 行 check mode 通过，最终 `state=completed machine=idle lines=120 sent=120 acked=120 inflight=0 errors=0`。
- 观察项：120 行复验仍出现 `rxerr=3`，说明 C63A AppUart 在较长上传窗口仍存在低频串口扰动；当前通过脚本节流与 LOAD 阶段重试可以恢复，但后续若要承载更大文件或更高吞吐，需要继续优化传输协议，例如加入序号/校验/批量 ACK 或改用更可靠的物理链路。

## 2026-05-21 C63A 40 行安全真实运动压力验证与阶段 2 收尾
- 新增样本：`SAFE_REAL_STRESS_40.nc`，40 行，XY 小范围相对运动，`F60`，无 Z 轴，无主轴。
- 首次运行结果：GRBL 实际回到 `Idle/MPos:0`，但 Controller 最终状态仍为 `state=streaming machine=run`。
- 根因：bridge 抑制 `[MSG:Pgm End]` 后继续丢弃 post-end 状态查询，Controller 缺少最终 `Idle` 状态同步。
- 修复：`scripts/test/cnc_bridge.ps1` 在最终 `CNC STAT` 前主动查询 GRBL `?`，并把 `<Idle|...>` 回灌给 Controller。
- 复验结果：`state=completed machine=idle lines=40 sent=40 acked=40 inflight=0 errors=0`，GRBL 最终 `<Idle|MPos:0.000,0.000,0.000|FS:0,0>`。
- 观察项：health 中 `rxerr=5`，但无 overflow、line drop 或 sender error；该项保留为后续 AppUart/bridge 鲁棒性优化目标。
- 阶段 2 当前可按“CortexOS 承载 GRBL sender 工程原型”收尾。已覆盖：只读探测、check mode 文件验证、120 行 check mode 压力、最小真实运动、hold/resume、40 行安全真实运动。
