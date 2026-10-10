# cnc_bridge.ps1

`cnc_bridge.ps1` 用于 Phase 2A 的 CNC/GRBL bridge 测试。


## 板卡无关命名

该脚本当前以 `Controller` 表示运行 CortexOS CNC sender 的控制板。早期版本围绕 F103 开发，因此旧参数 `-F103Port`、`-F103Baud`、`-ResetF103`、`-TimedF103Commands` 仍作为兼容别名保留，但新命令应优先使用 `-Controller*` 参数。

建议新用法显式提供 `-Board`，脚本会从 `scripts/config/board_profiles.json` 读取默认串口波特率和 chip：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 `
  -Board f407vet6-c63a `
  -ControllerPort COM21 `
  -GrblPort COM23 `
  -AutoSafeJob `
  -AutoJobLines '$I','$G' `
  -NoResetOnStart `
  -RunMs 6000
```
## 作用
脚本同时连接：

- Controller AppUart：接收 `CNCOUT ...`，并向 Controller 注入 `CNC RX ...`
- GRBL 雕刻机串口：转发 G-code、实时控制字节和 GRBL 响应

PC 只作为 USB Host 转发层，不承担 sender 状态机。

## 安全规则
- 发给 GRBL 的普通命令只使用 `\r` 结尾，不能使用 `\r\n`。
- 默认不执行 `$X`、`$H`、`G0/G1`、`M3/M5`。
- `-AutoSafeJob` 在真实 GRBL 模式下默认会触发软复位 `0x18`，必须显式添加 `-AllowReset`；如果使用 `-NoResetOnStart`，则不会向 GRBL 发送软复位。
- 运动测试必须人工确认机械安全后再执行。

## Fake GRBL 闭环

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 `
  -ControllerPort COM20 `
  -FakeGrbl `
  -ResetController `
  -AutoSafeJob `
  -RunMs 6000
```

该模式不连接雕刻机，只验证：

- Controller 是否能进入 `CNC LINK BRIDGE`
- `CNC START` 是否输出 `CNCOUT RT`
- Controller 是否能接收 `CNC RX`
- sender 是否能推进到发送一条安全 `$I` job

## GRBL 只读探测

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 `
  -GrblPort COM16 `
  -ReadOnlyProbe
```

只发送：

- `?`
- `$I`
- `$G`

不会解锁、回零或运动。

## 经 Controller 转发的只读 GRBL 验证

该命令通过 CortexOS Controller 装载并转发 `$I` / `$G`，不复位 GRBL、不解锁、不运动。建议在每次 fake bridge 后先用 `-ResetController` 复位 Controller，避免 sender 停留在上一轮 `streaming` 状态。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 `
  -Board f407vet6-c63a `
  -ControllerPort COM21 `
  -GrblPort COM23 `
  -ResetController `
  -Probe c251:f001:FS-00000000 `
  -AutoSafeJob `
  -AutoJobLines '$I','$G' `
  -NoResetOnStart `
  -RunMs 6000
```

## Bridge 稳定性参数

真实 GRBL 设备在运动结束时可能连续返回 `ok`、`[MSG:Pgm End]` 和状态帧。脚本默认采用保守策略：

- `-BridgePostWriteDrainMs`：向 GRBL 写入一条 G-code 或实时字节后，立即短窗口读取并回灌响应。
- `-BridgeProgramEndSettleMs`：观察到程序结束后等待一小段时间，让 Controller 侧 sender 收敛。
- `-BridgeSuppressProgramEndRx`：默认启用，不把 `[MSG:Pgm End]` 回灌到 Controller，避免结束消息在高流量窗口中造成额外 AppUart 压力；Controller 仍可通过 `ok + Idle` 完成判定。

当前 C63A 实测推荐值：

```powershell
-ControllerCommandGapMs 350 `
-ControllerCommandAckMs 2500 `
-ControllerRxGapMs 220 `
-BridgeResponseDelayMs 180 `
-BridgePostWriteDrainMs 150 `
-BridgeProgramEndSettleMs 1000
```

## 真实 Bridge 待机

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 `
  -ControllerPort COM20 `
  -GrblPort COM16 `
  -RunMs 30000
```

该模式只转发现有串口数据。需要另一个终端或上层脚本向 Controller 发送 `CNC ...` 命令。

## 自动安全 Job

真实 GRBL 自动安全 Job 会发送 GRBL 软复位，并执行 `$I`：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 `
  -ControllerPort COM20 `
  -GrblPort COM16 `
  -AutoSafeJob `
  -AllowReset `
  -RunMs 8000
```

此命令不运动，但会改变 GRBL 运行状态。执行前需要确认设备处于安全状态。

## 解锁与无运动控制测试

在人工确认急停和机械安全后，可执行只解锁、不运动的 bridge job：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 `
  -ControllerPort COM20 `
  -GrblPort COM16 `
  -ResetController `
  -AutoSafeJob `
  -AutoJobLines '$X','G4 P0.1' `
  -AllowReset `
  -AllowUnlock `
  -RunMs 10000
```

该命令会发送 GRBL 软复位、`$X` 解锁和 `G4 P0.1` dwell，不包含轴运动或主轴命令。

完成后建议单独查询 Controller 和 GRBL 状态：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/serial_io_test.ps1 -Board f103rct6-generic -Port COM20 -Command "CNC STAT" -StartupWindowMs 0 -DrainWindowMs 2000
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 -GrblPort COM16 -ReadOnlyProbe
```

## F200Test.nc fake bridge 验证

`F200Test.nc` 包含运动和主轴命令，因此禁止直接对真实雕刻机执行。可以先用 fake GRBL 验证 CortexOS 的装载、预处理和 sender 流程：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 `
  -ControllerPort COM20 `
  -FakeGrbl `
  -ResetController `
  -AutoSafeJob `
  -AutoJobFile F200Test.nc `
  -AllowMotion `
  -RunMs 10000 `
  -ControllerCommandGapMs 300 `
  -ControllerCommandAckMs 800 `
  -ControllerCommandRetries 5 `
  -ControllerRxGapMs 200 `
  -BridgeResponseDelayMs 250 `
  -StartupDrainMs 2500
```

复验结果应满足：

```text
CNC state=completed machine=idle loading=0 runtime=online link=bridge
CNC lines=9 sent=9 acked=9 inflight=0 inflight_lines=0
CNC errors=0 last_error=0
```

## F200Test.nc 真实 GRBL Check Mode 验证

`F200Test.nc` 可以在 GRBL check mode 下做真实控制板解析验证，但不能直接进入真实运动模式。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 `
  -ControllerPort COM20 `
  -GrblPort COM16 `
  -ResetController `
  -AutoSafeJob `
  -AutoJobFile F200Test.nc `
  -AllowMotion `
  -NoResetOnStart `
  -EnableCheckMode `
  -DisableCheckModeAfter `
  -RunMs 12000 `
  -ControllerCommandGapMs 300 `
  -ControllerCommandAckMs 800 `
  -ControllerCommandRetries 5 `
  -ControllerRxGapMs 200 `
  -BridgeResponseDelayMs 250 `
  -StartupDrainMs 2500
```

关键约束：
- `-EnableCheckMode` 会先发送 `$C` 并确认 `<Check|...>`。
- `-NoResetOnStart` 使用 `CNC START NORESET`，避免 `0x18` 软复位退出 check mode。
- `-AllowMotion` 只放开脚本安全门；真实运动由 GRBL check mode 阻止。
- 退出时使用 `-DisableCheckModeAfter` 发送 `$C`，恢复正常解析模式。

## 定时 Controller 控制命令

脚本支持在 bridge 主循环中按相对时间向 Controller 注入控制命令：

```powershell
-TimedControllerCommands '2000:CNC PAUSE','5000:CNC RESUME'
```

当前只允许：
- `CNC PAUSE`
- `CNC RESUME`
- `CNC ABORT`
- `CNC STAT`

安全规则：
- `CNC PAUSE`、`CNC RESUME`、`CNC ABORT` 必须显式添加 `-AllowRealtimeControl`。
- `CNC ABORT` 还必须额外添加 `-AllowAbort`，因为它可能触发 sender 的复位/中止路径。
- 定时命令的时间基准是自动 job 启动后的 `Pump-Bridge` 主循环开始时刻。

示例：只做状态查询，不涉及实时控制：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 `
  -ControllerPort COM20 `
  -FakeGrbl `
  -ResetController `
  -AutoSafeJob `
  -RunMs 2500 `
  -TimedControllerCommands '1000:CNC STAT'
```

## HOLD_RESUME_TEST.nc Check Mode 验证

`HOLD_RESUME_TEST.nc` 是后续真实 `hold/resume` 测试的候选文件。它不启动主轴、不移动 Z 轴，但包含较长的 X 轴低速运动，真实运行前必须确认机械安全。

先用真实 GRBL check mode 验证：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 `
  -ControllerPort COM20 `
  -GrblPort COM16 `
  -ResetController `
  -AutoSafeJob `
  -AutoJobFile HOLD_RESUME_TEST.nc `
  -AllowMotion `
  -NoResetOnStart `
  -EnableCheckMode `
  -DisableCheckModeAfter `
  -RunMs 10000 `
  -ControllerCommandGapMs 300 `
  -ControllerCommandAckMs 800 `
  -ControllerCommandRetries 5 `
  -ControllerRxGapMs 200 `
  -BridgeResponseDelayMs 250 `
  -StartupDrainMs 2500
```

已验证结果：

```text
CNC state=completed machine=check loading=0 runtime=online link=bridge
CNC lines=12 sent=12 acked=12 inflight=0 inflight_lines=0
CNC errors=0 last_error=0
GRBL <Idle|MPos:0.000,0.000,0.000|FS:0,0|WCO:0.000,0.000,0.000>
```


