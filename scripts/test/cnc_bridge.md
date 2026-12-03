# cnc_bridge.ps1

`cnc_bridge.ps1` 用于 Phase 2A 的 CNC/GRBL bridge 测试。

## 显式保护模式

默认 `-Mode app` 保留可信兼容路径。保护模式必须显式 `-Board f411-nucleo -Mode protected-app -BuildMeta <成功构建回执> -FakeGrbl`，只连接 PC Fake Bridge，拒绝真实 GRBL、旧 F103 复位别名及只读探测旁路。镜像预检与 smoke/soak 相同，不烧录、不证明设备正在运行该镜像；复位前仍须核对探针、串口及断开运动设备。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 `
  -Board f411-nucleo -ControllerPort COM6 -Mode protected-app `
  -BuildMeta runs/build/<successful-build>/build_meta.json `
  -FakeGrbl -AutoSafeJob -RunMs 6000
```

- 保护模式固定每命令一次尝试，正 ACK 截止及最终快照窗口；不以重试修饰丢失/未知完成。`CNC LOAD LINE` 不具有一般幂等性，可信旧重试策略不作为保护契约。
- 每条命令及每条 `CNC RX` 分别登记 FIFO 回复令牌；`CNCOUT`/健康行不能代替 ACK。`CNC STAT` 必须收齐三条有序、字段合法的快照行，自动作业还核对 completed/idle、发送确认守恒、零在途/错误。最多 64 个 PC 在途令牌不是修改固件容量。
- `ERR outcome_unknown`、回复截止、损坏/旧/重复回复使本次会话停止，不再自动重放。未知完成不等于业务未执行或没有副作用；自动只读协调尚未实现，保留待核查状态。
- `runs/bridge/` 保存来源与工具快照、`bridge_meta.json`、`summary.json` 和 `serial.jsonl`。记录完整解码读行及写入尝试/本地成功/回复归属，不含未完成读残片；不替代线路分析仪。注册命令数不等于已成功传输数。
- 原始JSONL使用有界会话writer，逐条AutoFlush并在退出时释放，避免每行重新打开文件拖慢协议处理；不丢弃/延迟成异步日志。保护启动阶段只记录，不转发旧CNCOUT；唯一ECHO确认FIFO新会话边界后才开始协议令牌及输出序列。
- `run_app_protocol_tests.ps1` 仅作离线协议/CLI 边界验证；真实固件 Fake Bridge、容量、错误恢复、压力、隔离、资源和时延须另行验收。

## 保护模式容量与拒绝恢复

`-CapacityFixture <json>` 是独立保护模式场景，只允许 F411/PC Fake GRBL；不能与真实/旧设备端口、AutoSafeJob、自定义自动作业或定时控制混合。夹具来自协议测试调用现有 `capacity_program.rs` 的宿主导出器，并经生产 G-code 预处理确认；不是新的固件模型。夹具包含 G1 数据，严禁转发运动设备，也不签物理运动。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/cnc_bridge.ps1 `
  -Board f411-nucleo -ControllerPort COM6 -Mode protected-app `
  -BuildMeta runs/build/<successful-build>/build_meta.json `
  -FakeGrbl -CapacityFixture runs/app-protocol-tests/<passed-run>/capacity-lines.json `
  -RunMs 10000 -BridgeResponseDelayMs 0 -ControllerRxGapMs 0 `
  -ResetController -Probe <verified-probe> -Speed 1800
```

另一次独立复位改用 `capacity-bytes.json`。每次都须先核对实际设备、安全条件与板上候选；来源回执不能代替设备镜像核验。固定命令间隙120 ms、原ACK800 ms/单次尝试、Fake响应/RX间隙0、容量窗口10000 ms、新作业恢复窗口6000 ms，不用于慢ACK或目标性能验收。

- 128行/1024 B与69行/8192 B独立先耗尽不同边界；夹具字段/类型/ASCII/归一化/唯一性/几何在串口前校验，读取及归档期间保持只读lease。
- 确认bridge传输后，验证空作业START、未装载写行、121字节行及满后额外一字节分别拒绝。只有明确登记给当前命令的四种业务拒绝可以完成自己的令牌，`OK`错代拒绝或意外ERR仍停止；默认模式仍拒绝所有ERR。
- 满后前后完整快照一致，随后原作业全部流送/ACK；逐字比较每个独特CNCOUT载荷顺序和总字节。再清空并完成一个新 `$I` 作业，检查存储/会话可复用。
- `capacity_fixture.json`、`capacity_summary.json`保留夹具哈希、满后/完成/恢复快照和输出守恒；`summary.json`单列预期业务拒绝数。完成回复数包含这些明确拒绝，不等于业务成功数。未知完成/超时绝不登记为预期成功、不自动重放。
- 本场景不代表所有协议/暂停恢复/中止/错误注入、并发公平/压力、权限/资源/性能/watchdog/一小时验收。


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

## 确定性保护 APP 控制场景

`-ControlFixture <capacity-control.json> -ControlCase hold-abort|grbl-error` 仅允许显式 `protected-app`、归档 `BuildMeta` 与 PC `-FakeGrbl`，禁止真实GRBL及其他作业/定时/check模式混用。夹具由协议测试入口导出，直接复用既有QEMU程序生成器及生产预处理；固定32行、每行64字节，最多一行在途。必须显式 `-RunMs 10000 -BridgeResponseDelayMs 0 -ControllerRxGapMs 0`，保持命令间隔120 ms、ACK800 ms及保护模式单次尝试。

`hold-abort` 暂存首行ACK，暂停后才确认首行，检查至少500 ms无新行；恢复后确认第二行、暂存第三行，再中止。`grbl-error` 对首行回复 `error:7`，检查Faulted及至少500 ms静止。两例都注入两条Hold状态，要求中止发出的软复位在1000 ms内被观察到，取得Aborting快照后才给启动banner；Idle后再检查500 ms无旧作业输出，清空并完成新 `$I` 作业。这里控制的是PC对端响应，不代替Sender状态机。

`acked` 是终结响应数，包含 `error:7`，不是业务成功数；错误累计值不会因CLEAR/中止而归零，`last_error` 在运行态重置后为0。`control_summary.json` 分别记录成功/错误响应、被中止的未确认行、RT顺序、快照及恢复结果。超时、额外输出、未知完成或不匹配立即失败，不自动重放。仅这些功能断言通过不代表完整协议、隔离、资源、性能或长稳通过。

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


