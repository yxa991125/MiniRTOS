# CNC / GRBL 人工调试教程

## 1. 适用范围
本文档用于指导 Phase 2A 的 CNC/GRBL Sender 人工调试。

当前目标是验证：
- CortexOS 能在 F103 上运行 CNC 控制类 APP；
- F103 能完成 G-code 装载、预处理和 sender 控制面；
- PC 作为 USB Host bridge 连接 GRBL 雕刻机；
- 在人工确认机械安全前，不执行解锁、回零或运动命令。

## 2. 当前硬件连接

### 2.1 F103
- F103 AppUart：`COM20`
- 波特率：`19200`
- 串口参数：`8N1`
- ST-LINK：`0483:3748:`

### 2.2 GRBL 雕刻机
- 雕刻机串口：`COM16`
- 波特率：`115200`
- 串口参数：`8N1`
- 协议：`GRBL 1.1f`

### 2.3 本轮不参与
- F411 本轮不参与 CNC bridge 调试。

## 3. 安全边界
人工确认前只允许执行：
- `PING`
- `STAT`
- `CNC STAT`
- `CNC CLEAR`
- `CNC LOAD BEGIN`
- `CNC LOAD LINE ...`
- `CNC LOAD END`
- GRBL `?`
- GRBL `$I`
- GRBL `$G`

人工确认前禁止执行：
- `$X`
- `$H`
- `G0`
- `G1`
- `G2`
- `G3`
- `M3`
- `M4`
- `M5`
- 任何可能造成轴运动、主轴启动或解除报警状态的命令

## 4. 环境检查

### 4.1 检查串口

```powershell
[System.IO.Ports.SerialPort]::GetPortNames() | Sort-Object
```

预期至少看到：

```text
COM16
COM20
```

### 4.2 检查 ST-LINK

```powershell
probe-rs list
```

预期看到：

```text
STLink V2 -- 0483:3748:
```

## 5. F103 基础连通性

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/serial_io_test.ps1 `
  -Board f103rct6-generic `
  -Port COM20 `
  -Probe 0483:3748: `
  -ResetTarget `
  -Command PING
```

预期输出：

```text
boot ok (F103)
PONG
```

## 6. GRBL 只读探测

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 `
  -GrblPort COM16 `
  -ReadOnlyProbe
```

预期输出包含：

```text
Grbl 1.1f
<Alarm|...>
[VER:1.1f...]
[GC:...]
ok
```

注意：
- 发送给 GRBL 的普通命令必须只用 `\r` 结尾。
- 不要使用默认 `WriteLine()`，因为它通常会发送 `\r\n`，导致 GRBL 额外返回一个 `ok`。

## 7. F103 CNC 控制面测试

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/serial_io_test.ps1 `
  -Board f103rct6-generic `
  -Port COM20 `
  -Command "CNC CLEAR"
```

依次测试：

```text
CNC CLEAR
CNC LOAD BEGIN
CNC LOAD LINE G4 P0.1
CNC LOAD END
CNC STAT
```

预期：
- 前四条返回 `OK`
- `CNC STAT` 返回 sender 状态

## 8. Fake GRBL Bridge 测试

该测试不连接真实雕刻机，只验证 F103 bridge 输出和 `CNCRX` 注入。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 `
  -F103Port COM20 `
  -FakeGrbl `
  -ResetF103 `
  -AutoSafeJob `
  -RunMs 8000
```

预期看到：

```text
CNCOUT RT ... 18
CNCOUT LINE ... $I
GRBL->F103 Grbl 1.1f ...
GRBL->F103 ok
```

## 9. 当前软件状态
`f103rct6-generic` 已使用独立 `256K Flash / 48K RAM` profile，`CNC STAT` 初始状态和 fake GRBL bridge 状态均已恢复正常。

正常初始输出应类似：

```text
CNC state=disconnected machine=unknown loading=0 runtime=online link=uart
CNC lines=0 sent=0 acked=0 inflight=0 inflight_lines=0
CNC errors=0 last_error=0 last_resp_len=0
```

fake bridge 完成后应类似：

```text
CNC state=completed machine=idle loading=0 runtime=online link=bridge
CNC lines=1 sent=1 acked=1 inflight=0 inflight_lines=0
CNC errors=0 last_error=0 last_resp_len=2
```

`f103c8-bluepill` 仍使用保守 `64K Flash / 20K RAM` profile，不作为完整 CNC sender runtime 的目标板。

## 10. 人工确认后才能进入的步骤
以下步骤必须在人工确认机械安全后执行：

1. 确认刀具、主轴、电机和限位状态安全。
2. 根据设备实际状态选择 `$H` 或 `$X`。
3. 使用极小位移测试，例如低速、短距离、无主轴启动。
4. 确认 `ABORT` 和急停手段有效。
5. 再考虑执行真实 G-code job。


## 10.1 已完成的无运动控制复验
当前已在真实 GRBL 设备上完成以下 bridge job：

```text
$X
G4 P0.1
```

结果：
- GRBL 返回 `[MSG:Caution: Unlocked]`。
- 两条命令均返回 `ok`。
- F103 `CNC STAT` 返回 `state=completed`、`machine=idle`、`sent=2`、`acked=2`、`errors=0`。
- GRBL 只读状态返回 `<Idle|MPos:0.000,0.000,0.000|FS:0,0>`。

该复验不包含轴运动或主轴命令。


## 10.2 F200Test.nc 文件评估
`F200Test.nc` 当前包含 9 条有效命令：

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

风险判断：
- `G1 Z-10 F200`：Z 轴运动。
- `G0 X-70.0 Y-60.0 Z-25.0`：多轴快速运动。
- `G0 Z-2.0`、`G0 X-1.0 Y-1.0 Z-2.0`：快速运动。
- `M03 S1000`：启动主轴。
- `M05`：主轴停止，仍属于主轴控制类命令。

当前结论：
- 该文件可以用于 fake GRBL 完整 sender 测试。
- 该文件已在真实 GRBL `check mode` 下完成解析/发送验证。
- 该文件不能直接作为真实雕刻机首个运动测试文件。
- 真实执行前必须确认坐标系、刀具高度、夹具、急停、主轴安全和限位状态。

## 10.3 真实 GRBL Check Mode 文件验证
`F200Test.nc` 包含真实运动和主轴命令，因此只能先在 GRBL check mode 下验证解析和发送链路。

命令：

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

安全说明：
- `-EnableCheckMode` 会先发送 `$C`，并确认 GRBL 返回 `[MSG:Enabled]` 或 `<Check|...>`。
- `-NoResetOnStart` 会让 F103 使用 `CNC START NORESET`，避免 sender 软复位 `0x18` 退出 check mode。
- `-AllowMotion` 在这里只表示允许脚本装载含 `G0/G1/M03` 的文件；由于 GRBL 已处于 check mode，不代表执行真实运动。
- 如果脚本没有确认进入 check mode，会直接停止，不应继续发送文件。

已验证结果：

```text
CNC state=completed machine=check loading=0 runtime=online link=bridge
CNC lines=9 sent=9 acked=9 inflight=0 inflight_lines=0
CNC errors=0 last_error=0 last_resp_len=59
GRBL <Idle|MPos:0.000,0.000,0.000|FS:0,0|WCO:0.000,0.000,0.000>
```

注意：退出 check mode 后，F103 的 `machine=check` 可能只是最后一次回灌状态缓存；以直接查询 GRBL 得到的 `<Idle|...>` 为准。

## 10.4 真实运动前置要求
进入真实运动前必须新建一份极小位移测试文件，不使用 `F200Test.nc` 作为首个真实运动 job。

建议首个真实运动 job 满足：
- 不启动主轴，禁止 `M03/M04`。
- 单轴、小距离、低速，例如 `G91` 相对模式下 `X1 F50` 级别。
- 先验证 `!` hold、`~` resume 和急停，再扩大动作范围。
- 每次测试前确认坐标系、限位、夹具、刀具高度和人员位置。

## 10.5 最小真实运动测试文件
当前已新增 `MINIMAL_MOTION_TEST.nc`，用于首个真实运动前的安全验证。

文件特点：
- 不启动主轴，显式 `M5`。
- 不移动 Z 轴。
- 使用 `G91` 相对模式。
- 仅 X 轴 `+1mm` 后 `-1mm` 返回。
- 进给速度为 `F50`。

文件内容：

```text
G21
G94
M5
G91
G4 P0.5
G1 X1.000 F50
G4 P0.5
G1 X-1.000 F50
G4 P0.5
G90
M5
M2
```

已完成 check mode 结果：

```text
CNC state=completed machine=check loading=0 runtime=online link=bridge
CNC lines=12 sent=12 acked=12 inflight=0 inflight_lines=0
CNC errors=0 last_error=0 last_resp_len=37
GRBL <Idle|MPos:0.000,0.000,0.000|FS:0,0|WCO:0.000,0.000,0.000>
```

真实运动前必须再次确认：
- 急停可用且手在急停附近。
- X 轴 `+1mm` 与 `-1mm` 的方向和空间安全。
- 主轴不会启动。
- 夹具、刀具、线缆不会干涉。

真实运动命令模板如下，只有在人工确认后使用：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 `
  -F103Port COM20 `
  -GrblPort COM16 `
  -ResetF103 `
  -AutoSafeJob `
  -AutoJobFile MINIMAL_MOTION_TEST.nc `
  -AllowMotion `
  -NoResetOnStart `
  -RunMs 12000 `
  -F103CommandGapMs 300 `
  -F103CommandAckMs 800 `
  -F103CommandRetries 5 `
  -F103RxGapMs 200 `
  -BridgeResponseDelayMs 250 `
  -StartupDrainMs 2500
```

## 10.6 最小真实运动复验结果
已使用 `MINIMAL_MOTION_TEST.nc` 完成一次真实运动复验。

执行前状态：

```text
<Idle|MPos:0.000,0.000,0.000|FS:0,0|Ov:100,100,100>
[GC:G0 G54 G17 G21 G90 G94 M5 M9 T0 F0 S0]
```

执行中观察到 GRBL 状态：

```text
<Run|MPos:0.295,0.000,0.000|FS:50,0>
<Idle|MPos:1.000,0.000,0.000|FS:0,0>
<Run|MPos:0.601,0.000,0.000|FS:50,0>
<Idle|MPos:0.000,0.000,0.000|FS:0,0>
```

执行后状态：

```text
CNC state=completed machine=idle loading=0 runtime=online link=bridge
CNC lines=12 sent=12 acked=12 inflight=0 inflight_lines=0
CNC errors=0 last_error=0 last_resp_len=36
GRBL <Idle|MPos:0.000,0.000,0.000|FS:0,0>
```

结论：
- CortexOS F103 bridge 已能驱动真实 GRBL 完成最小 X 轴往返运动。
- 本轮未启动主轴，未移动 Z 轴。
- 上传阶段出现过一次 `ERR line_drop`，host 重试后成功，不影响最终 sender 结果。
- 后续仍需单独验证 `hold/resume/abort`、回零、主轴控制和更复杂 G-code。

## 10.7 Hold / Resume 候选测试文件
当前已新增 `HOLD_RESUME_TEST.nc`，用于后续验证 feed hold 与 cycle start。

文件特点：
- 不启动主轴，显式 `M5`。
- 不移动 Z 轴。
- 使用 `G91` 相对模式。
- X 轴 `+10mm` 后 `-10mm` 返回。
- 进给速度为 `F60`，给 `CNC PAUSE` / `CNC RESUME` 留出观察时间。

文件内容：

```text
G21
G94
M5
G91
G4 P0.5
G1 X10.000 F60
G4 P0.5
G1 X-10.000 F60
G4 P0.5
G90
M5
M2
```

已完成 check mode 结果：

```text
CNC state=completed machine=check loading=0 runtime=online link=bridge
CNC lines=12 sent=12 acked=12 inflight=0 inflight_lines=0
CNC errors=0 last_error=0 last_resp_len=37
GRBL <Idle|MPos:0.000,0.000,0.000|FS:0,0|WCO:0.000,0.000,0.000>
```

真实 `hold/resume` 测试前必须再次确认：
- X 轴 `+10mm / -10mm` 的空间安全。
- 急停可用。
- 暂停后机器停止、恢复后继续运行的观察人员已就位。

真实 `hold/resume` 测试命令模板如下，只有在人工确认后使用：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 `
  -F103Port COM20 `
  -GrblPort COM16 `
  -ResetF103 `
  -AutoSafeJob `
  -AutoJobFile HOLD_RESUME_TEST.nc `
  -AllowMotion `
  -NoResetOnStart `
  -TimedF103Commands '2500:CNC PAUSE','6000:CNC RESUME' `
  -AllowRealtimeControl `
  -RunMs 26000 `
  -F103CommandGapMs 300 `
  -F103CommandAckMs 800 `
  -F103CommandRetries 5 `
  -F103RxGapMs 200 `
  -BridgeResponseDelayMs 250 `
  -StartupDrainMs 2500
```

## 10.8 Hold / Resume 真实复验结果
已使用 `HOLD_RESUME_TEST.nc` 完成一次真实 `hold/resume` 复验。

执行前状态：

```text
<Idle|MPos:0.000,0.000,0.000|FS:0,0>
[GC:G1 G54 G17 G21 G90 G94 M5 M9 T0 F60 S0]
```

执行中观察到：

```text
<Run|MPos:0.681,0.000,0.000|FS:60,0>
<Run|MPos:3.911,0.000,0.000|FS:60,0|WCO:0.000,0.000,0.000>
<Hold:1|MPos:4.501,0.000,0.000|FS:0,0|Ov:100,100,100>
<Hold:0|MPos:4.520,0.000,0.000|FS:0,0>
<Run|MPos:4.543,0.000,0.000|FS:60,0>
<Idle|MPos:10.000,0.000,0.000|FS:0,0>
<Run|MPos:9.834,0.000,0.000|FS:60,0>
<Idle|MPos:0.000,0.000,0.000|FS:0,0>
```

执行后状态：

```text
CNC state=completed machine=idle loading=0 runtime=online link=bridge
CNC lines=12 sent=12 acked=12 inflight=0 inflight_lines=0
CNC errors=0 last_error=0 last_resp_len=58
GRBL <Idle|MPos:0.000,0.000,0.000|FS:0,0|Ov:100,100,100>
```

结论：
- CortexOS F103 bridge 已能通过 `CNC PAUSE` / `CNC RESUME` 触发 GRBL feed hold 与 cycle start。
- 本轮未启动主轴，未移动 Z 轴。
- 观察到 F103 定时控制命令存在延迟：host 在计划时间发送 `CNC PAUSE` / `CNC RESUME`，但 F103 实际输出 `!` / `~` 有滞后。当前功能可用，但实时控制路径仍需优化。
- 测试期间出现多次 `ERR line_drop`，最终 sender `errors=0`，但说明 F103 `19200` AppUart 在高流量 bridge 场景下仍有低频损坏行。

## 11. 异常处理

### 11.1 串口无响应
- 检查 COM 号是否变化。
- 检查串口是否被其他软件占用。
- 检查 CH340 / ST-LINK 是否仍在线。

### 11.2 GRBL 返回双 `ok`
- 检查 bridge 是否使用了 `\r\n`。
- 修正为只发送 `\r`。

### 11.3 F103 `CNC STAT` 数值异常
- 停止真实 CNC bridge 测试。
- 检查 RAM 使用量。
- 不要执行 `CNC START`。

### 11.4 GRBL 处于 `Alarm`
- 不要发送运动命令。
- 人工确认安全后再决定是否 `$H` 或 `$X`。


