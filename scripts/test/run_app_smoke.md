# run_app_smoke.ps1

## 用途
- 做可信或显式保护 APP 的串口协议烟雾验证，不单凭串口输出验收内存隔离。
- 默认要求镜像已经构建完成。
- 正式回归路径中不负责烧录；仅人工便捷场景允许通过 `-Flash` 链式调用烧录。

## 当前支持
- `f411-nucleo`
- `f103c8-bluepill`
- `f103rct6-generic`（独立 `board-f103rct6-generic` profile，便于 `STM32F103RC*` 实板验收）

## 参数
- `-Board`：板型名称
- `-Port`：串口号
- `-BaudRate`：默认 `115200`
- `-ReadTimeoutMs`：单条命令等待超时
- `-StartupWindowMs`：启动阶段日志观察窗口
- `-ProbeSpeed`：执行 `probe-rs reset` 的 SWD 速度（默认 `100` kHz，范围 0–50000）；`0` 表示省略 `--speed`、使用探针默认速率，与烧录入口一致。
- `-Probe`：可选，指定 `probe-rs --probe`（多探针场景建议显式指定）
- `-RequireBootBanner`：要求在启动窗口内看到 `boot ok`
- `-ResetBeforeCapture`：打开串口后先执行一次 `probe-rs reset`
- `-Flash`：本地便捷模式下先调用 `flash_board.ps1`
- `-Mode app|protected-app|protected-reference`：默认 `app`；两种保护模式仅支持 F411，必须与实际构建身份一致
- `-BuildMeta`：保护模式必填，指定正式成功构建的 `build_meta.json`
- `-FramingValidation`：仅保护模式，先通过PING/ECHO/LED/PWM，再运行固定八场景组帧套件，最后执行STAT；默认不启用
- `-Image`：可选镜像；提供构建回执时，内容必须与回执归档 ELF 的 SHA-256 相同

说明：
- 当使用 `-Flash` 时，脚本会执行“烧录 -> 打开串口 -> reset -> 采集/命令验证”。
- 这样可以降低启动日志在串口尚未打开时丢失的问题。
- 可信模式保留旧归一化；保护模式只移除最多一个末尾 CR，不裁剪空格，控制字节/非 ASCII 直接失败。保护串口使用 Latin-1 解码，避免高位字节被替换后误通过。
- 保护模式在发送任何请求前，按原有启动窗口记录未同步数据；损坏启动行另记startup-quarantined，绝不删字节后当有效横幅。窗口结束后关闭该阶段，并用一次新随机ECHO精确回复建立通道；此后任何损坏行仍立即失败。RequireBootBanner仍要求完整合法横幅，不能用隔离过的行或ECHO替代。
- `serial.jsonl` 在归一化前记录完整 `ReadLine` 值，并区分命令写入尝试与本地写入成功；不是线级、部分读或超时前残片的完整捕获。保护模式回复区分大小写，超时/异常 ERR 后停止，不重放命令。
- 原始记录使用会话内保持打开的UTF-8 writer并逐条AutoFlush，退出时关闭；记录内容和截止不因降低文件开关开销而放宽。
- 板配置来自 `scripts/config/board_profiles.json`。
- 保护模式先校验回执状态、板型/target/profile、归档 ELF 哈希和嵌入身份：protected-app为role7，protected-reference为role11，均variant0/flags3。两者不能互换；缺回执不回落到可变target镜像，重命名可信APP、Bench、probe、测量或审计固件不能通过。
- 镜像、回执及源哈希清单保持只读 lease；带回执的镜像复制到本次运行的 `image/CortexOS.elf` 后才允许设备动作。`-Flash` 仍调用正式 `flash_board.ps1`，随后打开串口再复位。
- 默认可信 `app` 的串口-only 路径不要求本地 ELF，此时镜像来源明确为未验证。显式 `-Image` 或实际烧录会验证 ELF 必须是所选板的可信 APP；不再接受 Bench/无身份镜像冒充 APP。
- 未使用 `-Flash` 不代表板上镜像已经与回执一致。预检不是签名、设备镜像证明或 MPU 运行证明，`runtime_image_attested/isolation_verified/resource_budget_verified/timing_verified` 均不由此置为真。

保护模式示例仅说明参数，不构成硬件操作批准；当次确认板卡、探针、串口及运动设备断开后才执行：
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_app_smoke.ps1 -Board f411-nucleo -Port COM6 -Probe <verified-probe> -ProbeSpeed 1800 -Mode protected-app -BuildMeta runs/build/<successful-build>/build_meta.json -Flash -RequireBootBanner
```

## 验证内容
- 上例速率须先对当前探针验证；本次 F411/ST-Link V2J31M21 的 100 kHz 设置失败、1800 kHz 可用，不自动修改其他板的默认值。
- `STAT` 仅匹配基本响应前缀，不签收完整快照、全部任务、权限或资源。启动串口可能含复位前待发送内容，`boot_seen` 不是镜像运行身份证明。
- 参考模式仍运行八个组帧场景及192/193边界，但CNC BOGUS精确期望ERR unsupported；旧role7仍期望ERR cnc。组帧计划/结果记录实际模式，不据串口回复声称LED/PWM物理输出已验收。
- `PING -> PONG`
- `ECHO smoke -> smoke`
- `STAT -> STAT ...`
- `LED TOGGLE -> OK / ERR led_unavailable`
- `PWM 50 -> OK / ERR pwm_unavailable`

## 输出
- `runs/smoke/<timestamp>_<board>/session.log`
- `runs/smoke/<timestamp>_<board>/summary.csv`
- `runs/smoke/<timestamp>_<board>/summary.json`
- `runs/smoke/<timestamp>_<board>/smoke_meta.json`
- `image_preflight.json`、`tool-source-hashes.json` 和 `tool-source/`；有回执时另存 `image/` 下的回执、源清单和 ELF
- `summary.json` 的 `protocol_passed` 默认仅表示五条协议检查；显式FramingValidation时还要求八场景全部通过，另记请求/结果标志。LED/PWM 的 unavailable 返回不证明物理输出，其他隔离/资源/性能验收单列

## 显式组帧验收

FramingValidation复用正常role7回执/来源预检和正式烧录入口，不接受测量/probe身份或可信模式。固定覆盖192字节合法命令、193字节溢出、主机分片/合并写、空行/CR、既有噪声过滤、解析错误及丢弃至LF后恢复。每轮nonce、完整片段Base64、原始接收行及逐例结果保存在framing-plan.json、serial.jsonl与framing-result.json；发送区分attempt与本地written，不声称完整线级捕获。

可靠回复按序，line_drop诊断独立计数，不假设两通道全局先后。每例3000 ms、片段间40 ms及结束80 ms有限观察，超时/异常即停、不重放；不会用更宽匹配或清洗串口噪声使结果通过。套件在STAT之前执行，避免STAT后续多行被误认为本套件回复。有限观察不证明任意迟到回复不存在，也不签IRQ分块、绝对时延、健康、完整隔离或1小时负载。

完整合同见[组帧验收v1](../../docs/dev/MPU_APP_FRAMING_VALIDATION_v1.md)，离线测试见[run_app_framing_tests.md](run_app_framing_tests.md)。只有当次安全与端点核对后才可在上述正常smoke命令附加-FramingValidation。

## 最大合法行

显式 `-MaxLineValidation` 仅用于普通 `protected-app` 或 `protected-reference`，与 `-FramingValidation` 互斥，不接受可信或计时模式。它复用原最大合法行：192 B 可打印命令加 CRLF，逐字节核对187 B ECHO回复；不发送193 B溢出、噪声或解析错误，任何意外line_drop仍失败。

独立协议为 `app-maxline-v1`，计划/结果为 `maxline-plan.json`、`maxline-result.json`，另记 `max_line_validation_requested/passed`；不置八场景的 `framing_validation_passed`。原3000 ms、40/80 ms观察及失败不重放保持。可用于干净负载前的最大合法输入关联，但五命令与此单场景本身不证明完整健康、栈或性能验收。

离线预检正反例见 [run_app_image_tests.md](run_app_image_tests.md)，不打开串口或调用探针。
# Protected Reset Admission

For protected modes, an explicitly requested reset now has a250 ms pre-reset
receive capture after opening the port. Old data is preserved verbatim as
`pre-reset-drain` records, with a65536-byte bound; it never counts as a banner
or reply. No input is drained after a command request. No-reset runs keep their
existing admission behavior. Trusted legacy APP matching is unchanged.

Protected RequireBootBanner requires the exact complete `boot ok (F411)` line.
A health-log prefix, suffix, control byte or substring cannot satisfy it. This
repairs the implementation to the existing contract; it does not relax the
contract or change firmware/timing endpoints. Earlier substring-only successes
must be reviewed from their original raw line logs, not blindly inherited.

## 正常参考配置引脚检查

显式 `-ControlPinValidation` 仅接受当前 D459 普通 `protected-reference`、F411/COM6/登记探针，必须提供 `-ControlOpenOcd`、`-ControlOpenOcdScripts`、`-ControlPython`。不允许组合烧录、复位、启动横幅、组帧、最大行或计时选项。默认五命令不变，另执行九条控制命令及八状态 GPIO/TIM1 采样，运行前后完整 Flash 读回。

`control-pins-plan.json`、`control-pins-result.json` 和 `control-pins/<stage>/` 保存原始命令、输出、候选来源及固定寄存器采样。只读观测不请求停核或目标寄存器写入。结果分别标记数字引脚电平、LED 发光、外部波形与绝对频率；详见 [引脚检查准入](../../docs/dev/MPU_CONTROL_PAD_ADMISSION_2026-11-13.md)。

`-ControlPausedFlash` 是显式修饰选项，不能单独使用。仅起始/结束 Flash 核对复用现有暂停读回：临时冻结 watchdog、停核读回、恢复 freeze=0 并继续运行；不烧录或复位。GPIO/TIM1 八状态采样仍不暂停、不写寄存器，且在每次访问检查 debug/freeze/故障状态。此模式与默认全程不停核协议分别记录，不能用于性能或连续运行验收。

`-ControlEndpointsOnly` 必须同时启用上述两个选项，单独补未执行的 PWM100、PWM101拒绝后保持、LED非法命令后保持、PWM0恢复四状态；先发LED OFF建立明确状态，共五条专项命令。`control_pin_coverage=remaining-endpoints-v1`、`control_endpoint_validation_passed`与完整八状态通过分开；此选项不将完整专项置为通过，不重写PWM50覆盖失败或代替其他Goal验收。
