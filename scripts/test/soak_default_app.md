# soak_default_app.ps1

## 用途
- `-CaptureSerialBytes` 仅供正式 `run_mpu_hil.ps1 -ReferenceSerialByteDiagnostic` 内部调用，限定普通B8F、60秒ReferencePressure及原全部截止/波特率参数。单一串口所有者先记录base64原始块、连续offset/count，再进行Latin1/LF分行；保留CR及超时残片，启动残片仍隔离。最多1 MiB采集和64 KiB待分行缓冲，超限停止。默认仍使用原ReadLine。诊断结果的`protocol_passed`固定为false，独立`diagnostic_protocol_observed`记录严格负载完成，不作为普通资源或计时资格。
- 显式 `-ReferencePressure -CtsLogSaturation -CtsGate <owned-run/cts.released> -CtsToken <token>` 仅接纳精确43E普通Release的原60秒、NoFlash/NoReset/FullHealth压力配置。首批四STAT完成后原子发布ready，在无未决请求时持续读串口、最多55秒等待正式HIL恢复CTS，不发送新命令；phase-v2要求50秒阻塞阶段，旧30/45秒失败及版本保留。恢复后仍为原四STAT/20字节、3秒共享截止、零重试。60秒包含此可用性注入，不称连续60秒输入；该阶段不是单独的硬件队满证明，须由正式HIL核对原始快照和完整字节账，不可与Debug可用性注入或计时模式组合。
- `-FullHealth` 是显式 F411 保护模式完整 STAT/健康观察，不能用于可信 app；要求启用 STAT、观察至少 15 秒。默认基本 soak 行为不因此升级为完整健康验收。
- 保护模式使用共享严格行检查和 `serial.jsonl`：先记录完整解码行，再校验 ASCII/控制字节；只去单个末尾 CR，不清洗损坏行。原始记录不包含未完成的 `ReadLine` 残片，不是完整线路捕获。
- 原始JSONL保持会话writer打开并逐条AutoFlush、清理时关闭，不以每次重新开文件的成本压住协议循环；不改变记录内容或原截止。
- 保护模式基本回复精确匹配，截止或异常 ERR 后停止且不重放；缺失健康字段仍是未知。短时样本和基本 STAT 前缀不能代替完整任务/健康、权限、性能或一小时验收。
- 原启动观察窗口内、尚无任何请求时的损坏行以原样startup-quarantined记录，不清洗为有效数据。观察结束后只能进行一次新随机ECHO准入，此后关闭隔离入口，损坏回复继续严格失败；不会借准入重置丢弃/健康计数或延长命令截止。
- 默认 APP 的板级 soak 稳定性测试（可短时样本，也可长时运行）
- 自动执行：
- 可选烧录
- 可选复位
- 串口轮询命令并统计通过率
- 汇总健康/故障相关计数

## 支持与前提
- 板配置来自 `scripts/config/board_profiles.json`
- 支持通过 `-Board` 选择板型（如 `f411-nucleo`、`f103rct6-generic`）
- 多探针场景建议显式 `-Probe`（映射到 `probe-rs --probe`）

## 基本命令

### 1) F411 短时 soak（烧录+复位）
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/soak_default_app.ps1 -Board f411-nucleo -Port COM6 -DurationSec 60
```

### 2) F103 短时 soak（烧录+复位+指定 probe）
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/soak_default_app.ps1 -Board f103rct6-generic -Port COM17 -Probe 0483:3748 -DurationSec 60
```

### 3) F303 短时 soak（使用 profile DTR/RTS）
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/soak_default_app.ps1 -Board f303 -Port COM24 -Probe 0483:374b:066DFF575285514867225020 -DurationSec 60
```

### 4) 已预烧录，串口-only soak（不烧录不复位）
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/soak_default_app.ps1 -Board f103rct6-generic -Port COM17 -NoFlash -NoReset -DurationSec 60
```

## 参数
- `-Port`：必填，串口号
- `-Board`：板型，默认 `f411-nucleo`
- `-Probe`：可选，指定探针 `VID:PID[:SERIAL]`
- `-DurationSec`：测试时长，默认 `60`
- `-Baud`：串口波特率，默认 `115200`
- `-Binary`：可选，覆盖默认镜像路径
- `-Chip`：可选，覆盖默认 chip
- `-Mode app|protected-app|protected-reference`：默认可信 `app`；两种保护模式仅支持 F411，分别要求role7/role11且不能互换
- `-BuildMeta`：保护模式必填，指定正式成功构建的 `build_meta.json`
- `-ReferencePressure`：普通 `protected-reference` 的四 STAT 突发/诊断日志/完整健康联合负载；必须显式使用下文固定参数、不烧录不复位，时长至少 60 秒。`-TimingPressure` 仍仅用于原有 60 秒计时配置，两者不能混用。
- `-DebugBackpressureStimulus`：当前暂停，显式使用会在串口访问前拒绝。原单次 512 字节刺激未证明能被实际 256 字节 RX ring 及时排空；2026-11-01 实机出现 `ERR line_drop`，未取得背压现场。既有门控协议及离线用例仅用于历史重放，不能当作当前可用验收入口。恢复前还须证明命令队列接纳能力，不能只缩小输入或增加 ring 容量。默认四 STAT 负载不变；详见[正式门控观察入口](run_mpu_hil.md#explicit-debug-stimulus)。
- `-Speed`：SWD 速度，默认 `100`
- `-RetryLimit`：可信模式默认 `2`；两种保护模式默认且只允许 `0`，避免超时后重放可能已执行的副作用。初始同步循环也会在保护模式超时/异常ERR时立即停止；可信路径保留旧重试
- `-NoFlash`：跳过烧录
- `-NoReset`：跳过 probe reset
- `-RunId`：可选，指定输出目录名（供后台启动脚本复用）

## 固定命令轮询
- `PING`
- `ECHO soak`
- `LED TOGGLE`
- `PWM 50`
- `STAT`

判定：
- `PING` -> `PONG`
- `ECHO` -> `soak`
- `LED` -> `OK` 或 `ERR led_unavailable`
- `PWM` -> `OK` 或 `ERR pwm_unavailable`
- `STAT` -> 以 `STAT ` 开头

补充：
- 当前默认 APP 在检测到受损输入行时会返回 `ERR line_drop`
- soak 脚本会将 `ERR line_drop` 或同轮超时视为可恢复错误，并在 `-RetryLimit` 范围内对当前命令做受控重试
- 上述自动重试只保留在可信模式；它不是保护 APP 的严格完成/未知结果协议。

## 保护模式来源预检

- protected-reference的FullHealth要求五个在场角色（Idle、命令、RX、TX、健康）/四心跳、五个已知栈样本；STAT后直接收五个TASK，不等待或接受CNC报告。protected-app保留六角色/五心跳和三行CNC快照顺序。两者都按角色优先级识别动态PID，重复/缺失/越截止/停止喂狗仍拒绝。
- 新模式仅扩展正式工具的验收能力，不代表该固件已实机通过。来源预检、完整STAT和周期健康分别记账，runtime_image_attested/isolation/resource/timing/one_hour等验收标记不由此置真。
- 在任何串口、探针、烧录和复位前，核对成功回执、F411/target/profile、实际 ELF SHA-256 与嵌入的正常保护身份。`-NoFlash/-NoReset` 不豁免来源预检，`-Chip` 不得覆盖为其他芯片。
- 不从可变 `target/` 自动选择保护固件。可显式提供与回执字节相同的 `-Binary` 副本，但实际使用本次归档的 `image/CortexOS.elf`，输入及归档镜像保持只读 lease。
- 保护模式烧录复用正式 `flash_board.ps1`；可信模式保留原下载及 Chip 覆盖边界。默认可信串口-only 流程可没有本地镜像，来源记为未验证；显式镜像必须具有匹配板型的可信 APP 身份。
- 保护协议测试仍不是五任务隔离/资源/性能或一小时联合负载验收。未烧录时尤其不能据本地回执认定板上运行的是该 ELF。`cnc_bridge.ps1` 当前未提供同等模式/来源预检，不能借它的旧结果签收正常保护 APP。

以下只说明参数；执行前仍须当次硬件及运动设备断开确认：
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/soak_default_app.ps1 -Board f411-nucleo -Port COM6 -Mode protected-app -BuildMeta runs/build/<successful-build>/build_meta.json -DurationSec 60
```

## 普通保护配置联合压力

先通过正式入口烧录并核对普通 `protected-reference` 固件。每批自动核对唯一探针、在线串口父设备及候选来源后，以同一固件执行短程核对，再执行一小时负载：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/soak_default_app.ps1 -Board f411-nucleo -Port COM6 -Probe <probe-id> -Mode protected-reference -BuildMeta runs/build/<normal-build>/build_meta.json -NoFlash -NoReset -FullHealth -ReferencePressure -DurationSec 3600 -Baud 115200 -PauseMs 100 -StatEvery 1 -ReadSliceMs 1800 -RetryLimit 0
```

每批一次发送四条 `STAT`，共用原有 3000 ms 截止，不为后续帧续期；批间只读 100 ms。持续解析五角色快照、周期健康及诊断日志，记录队列/发送积压和诊断丢弃计数，不重放输入。`pressure_bursts.jsonl`、`pressure_summary.json` 及 `stat_frames.jsonl` 保留原始证据。

`reference_pressure_requested=true` 与 `mode=protected-reference` 区分普通压力和计时压力。完成时长本身不代表日志队满、权限、时延或整个 N24 通过；须核对实际积压、日志交付、所有任务进度、完整持续时长和无非预期错误。短程核对可使用 `-DurationSec 60`，不能替代一小时联合样本。

离线入口边界检查见 `run_reference_pressure_tests.py`；共享压力解析器检查见 `run_app_pressure_tests.ps1`。

## 输出
- `runs/soak/<timestamp>/session.log`
- `runs/soak/<timestamp>/summary.csv`
- `runs/soak/<timestamp>/summary.json`
- `soak_meta.json`、`image_preflight.json`、`tool-source-hashes.json`、`tool-source/`，带回执时另存 `image/` 下的回执、源清单和 ELF

关键字段：
- `commands_sent / commands_passed / commands_failed`
- `command_retries`
- `fault_lines / error_lines`
- `max_feeds / max_stale / max_rx_overflow / max_tx_overflow / max_cmd_drop`
- `max_rx_errors / max_tx_errors / max_tx_recovers / max_line_drop`

说明：
- 如果 profile 定义了 `serial_dtr_enable` / `serial_rts_enable`，脚本会在打开串口前应用该配置。
- `commands_passed == commands_sent` 且存在 `command_retries > 0` 时，结果只能标记为可恢复通过，需要在测试记录中保留 retry/error 计数。
- 未观察到的健康计数为 JSON `null`，不是实测零；CSV 对应空值。零命令、命令失败或 fault 行使脚本失败退出，不能仅据进程结束判断通过。
- `protocol_passed` 与 `runtime_image_attested/isolation_verified/resource_budget_verified/timing_verified` 分开；预检和协议回复不使后四项通过。
- 已存在镜像证据的运行目录拒绝复用，避免覆盖旧样本。`start_24h_soak.ps1` 仍是可信模式启动器，未扩展保护参数。

离线预检测试见 [run_app_image_tests.md](run_app_image_tests.md)。

## 完整 STAT 与健康观察

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/soak_default_app.ps1 `
  -Board f411-nucleo -Port COM6 -Probe <verified-probe> -Speed 1800 `
  -Mode protected-app -BuildMeta runs/build/<successful-build>/build_meta.json `
  -NoFlash -FullHealth -StatEvery 1 -DurationSec 60
```

执行前核对当次板卡/探针/串口及运动设备断开；上述命令会复位，不烧录。1800 kHz须已对本次探针验证，来源预检不证明板上镜像。`-NoReset` 另行显式选择，不把旧待发送串口内容当当前证据。

- 唯一 ECHO 作为 FIFO 同步边界，固定 15000 ms 采样预热后才开始接受观察；startup/warmup原始记录保留但不计入结果。保护模式不清空串口缓冲区。
- 一条完整 STAT 必须含完整汇总、三条 boolean-loading CNC 报告及六个不同 TASK，允许周期健康行交错。校验字段顺序/类型/范围、角色/优先级/可用栈尺寸、心跳、零告警/错误/丢弃及每流计数前进；角色按正常优先级和栈几何绑定，不假设非Idle PID顺序。
- 原 `ReadSliceMs` 命令截止不变，使用单调主机时钟判断；缺行、旧/重复行、异常或到期后停止，不重试、不以首行/静默窗口代替完整结束。观察须至少两份完整 STAT、两份周期健康和两份全六任务新鲜采样，并有 uptime/feed前进。
- `stat_frames.jsonl` 逐完整事务保存；`health_summary.json` 即使观察失败也在会话建立后写出未完成状态、已得证据和首错误。`summary.json` 的 `full_stat_observation_passed` 与基础协议、隔离/资源/性能分开。
- TASK行是不同时间的缓存诊断；`min_cached_free_words` 是被动缓存水位，不是即时栈指针、最坏峰值或静态预算接受。周期采样新鲜度不超过生产的10000 ms；忽略的 `diag:`/`health_task` 只记原始数据、不作为已验证诊断。
- TASK输出没有保护位，不能据此验收非特权权限。60秒、正常喂狗前进、无告警不等于完整watchdog拒绝/复位/故障、目标时延、MSP或一小时长稳验收。

纯格式/事务控制见 [run_app_health_tests.md](run_app_health_tests.md)。

