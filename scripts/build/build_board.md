# build_board.ps1

## 用途
- 仅做按板 compile-only 构建。
- 不负责烧录，不负责串口验证。

## 当前支持
- `f411-nucleo`
- `f407vet6-c63a`
- `f303vct6-generic`
- `f103c8-bluepill`
- `f103rct6-generic`

## 参数
- `-Board`：上述 board profile 名称或配置中的别名
- `-Profile`：`debug` 或 `release`
- `-Mode`：`app` / `protected-app` / `protected-reference` / `protected-app-timing` / `timing-probe` / `app-isolation-probe` / `bench` / `uart-probe` / `mpu-probe` / `mpu-layout` / `mpu-entry-layout`；每次仅选一个模式，是否支持由board profile决定。保护APP/参考/测量均为F411显式实验构建；probe不冒充正常配置；默认app仍可信。
- `-MpuCase`：仅用于 F411 `mpu-probe`，默认 `core`，另可选 `kernel` / `cross-domain` / `peripheral` / `guard` / `execute` / `stale-region` / `rpc` / `sender`。
- `-TimingCase`：只能显式用于F411 timing-probe，可选wfi/stopped/prescaler/sleep-gate/reference-capture，默认wfi；其他模式带此参数会拒绝。reference-capture为离线准备中的独立变体，正式HIL尚未接入，当前不要烧录。
- `-AppActor` / `-FaultCase`：仅用于app-isolation-probe，角色command/rx/tx/health/sender，故障peer-read/peer-write/kernel/peripheral/guard/execute；默认command/peer-read，其他模式显式带参数拒绝。
- `-StackAuditPython`：可选 Python 可执行文件路径，仅用于两个 MPU 只链接模式的调用栈证据提取；缺依赖或提取失败报错，不改变编译参数。

## 典型命令
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile debug -Mode app
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode bench
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f103c8-bluepill -Profile release -Mode app
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f103rct6-generic -Profile release -Mode app
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f103rct6-generic -Profile release -Mode uart-probe
```

## 输出
- `runs/build/<timestamp>_<board>_<profile>_<mode>/build.log`
- `runs/build/<timestamp>_<board>_<profile>_<mode>/build_meta.json`
- 同目录 `CortexOS.elf` 为不可变固件快照，元数据记录 SHA-256；`source_hashes.json` 记录源码、链接脚本和配置哈希。`target/` 的镜像会被后续构建覆盖，不作为唯一验收产物。
- 同目录 `CortexOS.map` 为该次链接的区域/段/符号大小记录，元数据保存其 SHA-256；它不是任务栈/MSP 高水位或最坏执行现场测量。入口临时设置并恢复 `CORTEXOS_MAP_PATH`，缺少 map 即报错。
- 输入哈希在编译前保存，覆盖 board profile 及其加载器、构建/报告脚本、Cargo 配置和全部 `src/`、`memory/` 文件；编译后再次比较，变化则拒绝归档为成功。编译失败保留日志、输入清单和失败状态。

## 说明
- 脚本会显式使用 `--no-default-features --features board-*`。
- `f103rct6-generic` 使用独立 `board-f103rct6-generic` feature 和 `48K RAM` 链接脚本。
- `f103c8-bluepill` 继续使用保守 `64K Flash / 20K RAM` profile，不承诺承载完整 CNC sender runtime。
- 板配置来自 `scripts/config/board_profiles.json`，新增板型时优先更新该文件。
- Cargo使用隐藏进程和异步输出读取，等待其进程句柄退出后保存退出码/日志，不以PowerShell进程树等待作为编译完成条件。构建错误仍返回原退出码，源漂移和ELF身份后处理仍须通过。

## 显式实验保护 APP

`protected-app`选择`board-f411-nucleo,mpu`，复用真实BSP/五任务生产启动及role7/variant0/flags3身份，不启用probe、测试I/O或layout。两个profile均已通过正式构建和真实ELF结构/身份检查；非F411、不适用MpuCase及混合模式拒绝。默认APP/Bench不改为保护任务。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode protected-app
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile debug -Mode protected-app
```

上述命令仅构建。开放的是进入后续受控验证的实验配置，不是实机可用性/完整资源或实时性能认证；默认host QEMU联合负载失败仍保留，指令时钟功能通过不等效F411吞吐。正常固件保留健康检查和watchdog，后续烧录需要当次板/探针/串口及运动设备断开确认。不能用probe或改名审计镜像替代正常配置。见[装配第25节](../../docs/dev/PROTECTED_APP_BOOT_v1.md#25-显式实验配置开放)。

## CNC 独立参考配置

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode protected-reference
```

该模式选择`mpu-reference`及隐含`mpu`，role11/variant0/flags3；运行入口装配命令/RX/TX/健康四个生产任务，单应用UART、两客户端RX统计RPC及正常健康/watchdog。原域/栈/guard与链接分区不变，未使用Sender分区不自动回收；不初始化CNC UART，可信默认APP/原五任务role7保持独立。其他板型、混合固件特征或专用probe参数拒绝，不静默变可信。

当前debug/release仅构建及ELF身份/入口检查通过，尚无该四任务配置的CPU或F411运行验收。旧smoke/soak与默认专用HIL不接受role11，不能用其CNC协议判据或旧五任务Q结果替代新参考验收。参考STAT不含CNC行、CNC命令明确不支持；契约见[服务契约第8节](../../docs/dev/MPU_SERVICE_CONTRACT_v1.md#8-cnc-独立参考配置契约-2026-10-28)。

## 独立测量配置

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode protected-app-timing
```

该模式选择`mpu-timing`并隐含`mpu`，身份为role8/variant0/flags7；运行相同五任务、权限、布局、容量及健康/watchdog，不启用测试I/O。与其他专用模式互斥，非F411拒绝。当前已有可信DWT/TIM2启动、有界运行时基及实验统计/窗口，回执明确`timing_stage=metric-hooks-experimental-unvalidated`、`timing_verified=false`；完整资源及目标性能未验收。启动失败不发布任务，不降级为正常保护模式；运行时基失败使测量不可签收，不改业务调度策略。

正常smoke/soak只接收role7，不接收role8或其改名/伪装回执。该模式可以经正式flash入口选择，但身份并非烧录授权；实机校准仍需当次设备/安全核对，不用它代替正常APP验收。寄存器和64 B记录格式见[目标测量第10节](../../docs/dev/MPU_TARGET_TIMING_v1.md#10-独立身份与可信计时源启动)。

## 可信时基硬件刺激夹具

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode timing-probe -TimingCase wfi
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode timing-probe -TimingCase sleep-gate
```

该模式使用独立tests/fixtures/timing_probe Cargo crate及其锁文件，直接引入生产BSP/架构时基源码，目标目录为target/timing-probe，不修改正常APP入口。role9/flags5明确可信专用、可运行、未请求任务隔离；变体1-4对应原四个TimingCase及576 B记录，变体5为reference-capture及独立768 B记录，不复用旧协议。不是role7/8或MPU probe。专用程序不启用软件watchdog、不配置UART/GPIO/PWM/DMA。构建通过只证明链接及身份；原四用例已有正式TimingProbe验收入口，新变体仍在设备操作前被该入口拒绝，须待专用准入/读出/恢复接通后另验。

源码清单除通用源外包含该fixture的全部源/锁文件；临时设置并恢复CORTEXOS_TIMING_CASE。固定刺激与判据见目标测量25。不要把软件模型、实际WFI指令或仅构建当作实机跨睡眠证明。

## MPU 专用验证固件

### 五角色隔离专用镜像

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode app-isolation-probe -AppActor rx -FaultCase peer-read
```

该F411-only模式由独立tests/fixtures/app_isolation_probe crate构建，目标目录target/app-isolation-probe，role10/flags7、variant1..30明确为专用保护验证，不是正常role7。直接引入生产BSP/内核、五私有类型/实际worker包装与正常Manifest；仅测试入口插桩和watchdog_ms=None不同，不新增普通APP故障开关、PROBE授权、映射或池容量。类型化状态布局由180 B只读APP_ISOLATION_SPEC及实际DWARF交叉检查，故障指令站点有独立汇编符号。

脚本临时设置/恢复CORTEXOS_APP_PROBE_ACTOR和CORTEXOS_APP_PROBE_CASE，源码清单包含fixture全部源码及锁文件。只构建不执行；正常smoke、计时模式与默认MPU HIL不得接收该角色。后续须正式HIL显式适配、当次专用故障授权、软件watchdog前置及至少10秒非停核故障观察，不能按编译/模型签硬件通过。详[五任务隔离专用验证v1](../../docs/dev/MPU_APP_ISOLATION_PROBE_v1.md)。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode mpu-probe
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode mpu-probe -MpuCase kernel
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile debug -Mode mpu-probe -MpuCase rpc
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode mpu-probe -MpuCase sender
```

以上仅构建，绝不自动烧录。所有 `mpu-probe` 固件从启动起不启用看门狗；`core`、`rpc` 和 `sender` 输出 `MPU_PROBE_RESULT 0` 后停止，其余用例故意触发故障并保持停机。`rpc` 验证通用复制传输和两客户端路由；`sender` 通过测试 I/O 执行共用业务核心，但不是完整正常 APP/UART/Fake Bridge。正常 APP 的健康检查和看门狗路径保持不变。非 F411 板型拒绝此模式；该模式不等于五任务 APP 已隔离。烧录前必须核对板型、探针、串口并确认运动设备断开；当前基础验证不需要连接 Fake Bridge，后续 CNC 验收只允许 PC Fake Bridge。完整边界见 [原生 MPU 基线](../../docs/dev/MPU_NATIVE_ARCHITECTURE.md)。

F411保护BSP在UART初始化/unmask前经架构门面显式写USART1/2原始优先级0，要求分组0、目标未启用/活动及未准备启动；不改变可信配置。构建成功只确认该路径被编译，实际寄存器、USART抢占与完整MSP仍须实机验收，详见[启动契约第7节](../../docs/dev/FIRST_TASK_BOOT_v1.md#7-外部-irq-启动配置)。

## MPU 仅链接资源审计

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode mpu-layout
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile debug -Mode mpu-layout
```

仅 F411 支持。`src/layout_audit.rs` 保留真实 BSP、五个生产 worker、共享装配与服务调用图，但不调用初始化器、不启动调度或 watchdog。元数据明确 `runnable=false`、`flash_allowed=false`；该 ELF 不是正常 APP 或运行验收固件，正式烧录入口拒绝它。不得将 probe 或该模式改名冒充保护 APP。

同目录新增 `layout_report.json`、`layout.symbols.txt`、`layout.sections.txt`、`layout.size.txt`、`layout.rodata.bin`、`layout.frames.txt` 和 `layout.disassembly.txt`。报告从 ARM ELF 提取 v2/336 B 描述，核对五状态尺寸/对齐、冻结 arena/栈/guard/权限及真实初始化头/填充/状态末端/数据已用未用。描述直接调用生产常量规划器，提取器独立复算，不接受旧 v1 ELF。还要求五入口、实际 BSP、服务存储及 IRQ/故障符号存在，拒绝旧 CORE/JOB/CMD_POOL；检查 ALLOC/LOAD 地址，保存跨度、段合计和工具版本。

`static_link_verified=true` 和 `initialized_data_layout_verified=true` 只覆盖对应静态范围；`full_call_chain_verified=false`、`complete_budget_verified=false` 保留。根集不等于未来正常 main 的完整图，CFI/CFA 偏移不等于整条调用链栈量；PSP/MSP、嵌套、运行水位、时延和 F411 另验。当前不提供试验中的 StackSizes 参数，不切换 nightly 或使用 RUSTC_BOOTSTRAP 推导本稳定编译器预算。具体数值/缺口见[资源预算](../../docs/dev/MPU_RESOURCE_BUDGET_v1.md)，完整要求见[待办 2.10/2.13 节](../../docs/dev/MPU_IMPLEMENTATION_TODO.md)。

显式传 `-StackAuditPython` 可增加 `layout.stack-roots.json`、`layout.stack-labels.json`、`layout.stack-audit.json` 及原始日志；报告保存哈希/依赖版本和20入口的未知项，不把 null 当0。不传时该字段为null。根集保留两种准备入口及守卫下protected_startup::initialize/run；缺任一新启动根即拒绝，不用旧ELF补齐新启动成本。run包含实际BSP到五任务注册/提交，但只保留不运行；正常模式和APP守卫未开放。依赖准备、模型/字段及验收边界见[调用栈审查v1](../../docs/dev/STACK_AUDIT_v1.md)。该工具不执行ELF，不安装或模拟MPU，不提升链接审计为可运行配置。

当前报告还校验独立32 B现场描述`CORTEXOS_CONTEXT_LAYOUT`，基本40/32 B、扩展104/104 B及最大4 B对齐分别记账；缺失/错误字段明确拒绝，原v2域描述仍336 B。不传Python也提取现场描述，但`stack_evidence`仍null。传入后可增加五首入口前缀和五任务条件候选；未知回调仍留在普通图，头绑定/运行峰值/完整预算不标通过。

固定业务镜像当前使用静态入口时，另记录五个`static_first_entries`完整普通根，不伪造旧动态前缀；报告仅接受恰好五静态或五旧前缀，缺失/混合拒绝。旧前缀算法的五任务条件候选在静态模式保持unknown。静态符号存在或普通链有限仍不自动证明类型/任务绑定、CPU现场、PSP/MSP或运行峰值，完整预算位保持false。

## 正常入口只链接审计

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode mpu-entry-layout
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile debug -Mode mpu-entry-layout -StackAuditPython runs/tooling/stack-audit-py312/Scripts/python.exe
```

仅F411支持，不能与Bench、UART probe或MPU probe组合。它编译与正常保护模式共用的`main -> protected_startup::run`主体，并保留真实CRT Reset及正常主链，而不是把审计halt伪装成正常启动。普通仅启用`mpu`仍编译拒绝，没有开放普通保护APP。

该模式在链接时将Reset引用包装到独立`__wrap_Reset`，ELF入口也明确指向它；原Reset通过只读`__real_Reset`引用保留。包装体只包含CPSID/WFI/自循环，不初始化BSP、RAM、调度或watchdog。构建后无论是否传Python，均核对实际向量、ELF入口、完整6 B指令、原Reset只读引用和双标记；不满足即构建验收失败，不仅相信链接参数。

元数据和`layout_report.json`均为`mode=mpu-entry-layout/runnable=false/flash_allowed=false`，`normal_entry`记录复位隔离证据。额外保存`entry.vector-table.bin/entry.text.bin/entry.header.txt`；正常父链、完整PSP/MSP和运行峰值仍需独立审查，不因隔离检查通过自动置true。原`CORTEXOS_LINK_AUDIT_ONLY_V1`标记继续使正式烧录入口拒绝复制/改名且缺少元数据的产物。这里的Reset静态根是被保留的真实Reset，不是实际复位所执行的包装体；不可用本模式运行APP或实机验收。

## ELF内身份

### F411 FP Context Fixture

`-Board f411-nucleo -Mode context-probe -ContextCase fp-context|fp-denied|fp-revoked`
builds an isolated role15/flags7 fixture. ContextCase is mandatory and rejected
in every other mode; unsupported boards fail before cargo. Debug/release builds
are supported for ELF inspection; physical HIL currently accepts release only.
The fixture reuses `tests/qemu_mpu/src/fp_fixture.S`, the real F411 BSP and
production protection/startup/context code. It does not compile mpu-probe grants,
mock UART I/O or health watchdog startup. A linker-checked SysTick wrapper calls
the real handler and a fixed trusted observer; negative cases reach the real
fault publisher after a fixed evidence snapshot. No user callback is installed.

The 128-byte CONTEXT_SPEC and 1028-byte CONTEXT_RESULT have distinct ELF/DWARF
bindings. This is not a normal reference image, a performance fixture or complete
FP/IRQ/resource acceptance. Explicit `run_mpu_hil.ps1 -ContextProbe` is the only
HIL selection for this role; ordinary smoke and all other HIL modes reject it.

Variant4 adds explicit `-ContextCase irq-policy`: before the positive FP control,
it tests18 real four-bit interrupt-policy mutations and two post-prepare checks.
The actual 516-byte CONTEXT_POLICY_RESULT records each hardware readback, error
and restore. DebugMonitor enable must read back1; unsupported stimulation fails.
This is not an NVIC nesting/alignment test or late-arm fail-stop proof. Existing
variants1..3 and old identity bytes retain their meanings.

Variants5..8 are `irq-basic-aligned`, `irq-basic-padded`, `irq-fp-aligned`, and
`irq-fp-padded`. They cross basic/extended nested MSP frames with0/4byte padding,
using the existing QEMU raw actors/assembly and actual F411 reference IRQ6 at
priority0x20. Only this fixture sets `context_native_irq`: it substitutes the
trusted EXTI0 stimulus for the BSP drain handler, without changing the static
reference IRQ policy. Normal configurations never set this cfg. A128byte typed
descriptor binds two private360byte actor states, a2052byte result and120byte
packet. Both actors must block/resume at least64rounds with private registers,
SVC0 rejection, initial pending tail-chain, actual IRQ IPSR/IABR, and safe frame
geometry. This is not normal UART, performance or complete MSP budget acceptance.

Variants9..10 append `pendsv-legal` and `pendsv-outside-stack`. A single protected
basic-frame actor owns a test-only arena, integer bank and ten-word observation
prefix. Real SysTick/PendSV either saves/resumes the legal registered stack or
rejects an arena-writable but unregistered stack before any software save. The
outside-stack case must publish the real exception14/CFSR0 record with unknown
diagnostic PC; no fault-collector argument substitution is used. The distinct
protocol is `f411-pendsv-boundary-v2`. Offline observer controls use
`scripts/test/run_context_boundary_tests.py` and four explicit build receipts.

ContextProbe assembly must define `CORTEXOS_MPU`. Its actual ELF auditor now
requires the production pre-save validator/MSP scratch path for every variant.
Historical images built without that define do not prove the corrected save
path, even if their earlier observations passed. They are retained unchanged.

The same define and actual compiled-path check are required for
`app-isolation-probe`/`reference-fault-probe`, `startup-probe` and
`uart-deadline-probe`. Their auditors bind the direct production fault entry;
ContextProbe keeps its explicit reviewed wrapper binding. The reviewed Python
environment requires the existing Capstone/pyelftools stack-audit dependencies.
See `scripts/test/run_fixture_save_gate_tests.md` for the offline construction
controls. A correct build does not transfer an older ELF's resource budget or
physical acceptance to the rebuilt fixture.

所有新主工程镜像在Flash保留32 B只读`.cortexos.identity`，无RAM或启动执行开销。build_meta新增firmware_identity，构建后核对实际ELF的板型、用途和MPU probe case；不一致/缺失即后处理失败。独立UART probe不链接RTOS启动/PendSV汇编，不通过伪内核入口满足链接。

### 四任务故障夹具

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode reference-fault-probe -AppActor command -FaultCase kernel -WatchdogPolicy disabled
```

`reference-fault-probe` 复用现有隔离夹具 crate，但使用当前四任务参考配置的生产 worker、私有类型、授权及资源清单。只允许 command/rx/tx/health；不含 Sender。`WatchdogPolicy` 必须显式指定 `disabled` 或 `enabled`，分别表示从启动禁用或保留生产 1500 ms 配置。故障注入发生在所选任务进入 worker 前。enabled 夹具仅在缓存复位原因确认为 IWDG 后改用生产 worker，使正式观察能分别验证首次故障、硬件复位及复位后健康推进；这只是专用夹具的启动选择，不是正常 APP 的故障恢复策略。

专用 role14 与普通 role11、计时 role13、旧五任务 role10 均不同；其 variant 1..24 为禁用看门狗，25..48 为相同角色/故障组合且启用看门狗。schema2 描述器有四行，并记录预期看门狗超时。旧 role10 的身份、五行描述器及禁用看门狗策略保持。

role14 前置检查遵守参考配置的最小授权：健康任务的 ClockNow 必须成功，其他三任务必须收到 Denied；四者均通过已授权的零时长 ClockSleep 做正向检查。不能沿用旧五任务的全员 ClockNow 假设，也不能为通过夹具而扩大生产授权。

构建和离线 ELF 审计不代表实际故障、复位或稳定停机已通过。正式 HIL 仅通过显式 `run_mpu_hil.ps1 -ReferenceFaultProbe` 接受 role14；旧模式仍拒绝，不得借其他模式烧录验收。新入口支持也不是实机通过声明。不能将该夹具或其资源结果冒充普通参考 APP。

可信APP/Bench、UART probe、MPU probe、两种仅链接审计与实验protected-app身份不同。protected-app已开放显式构建，但身份不是签名、运行验收或烧录批准，见[固件身份契约](../../docs/dev/FIRMWARE_IDENTITY_v1.md)。历史ELF及旧预算保留原哈希，不因新身份重写旧样本。

`protected-app-timing`当前回执为`metric-hooks-experimental-unvalidated`。报告137的可选后端独立优化已恢复Q debug功能，mask子链在64 B内；但debug其他三链仍超限，完整资源未过，当前测量版本不得用于实机验收。产品同时拒绝测试cfg和依赖test-io特征。`runnable/flash_allowed`是用途能力字段，不是资源签收或当次烧录批准。原正常`protected-app`不启用测量代码，不能用测量身份代替正常APP验收。

# Dedicated Startup Commit Probe

`-Board f411-nucleo -Mode startup-probe -StartupCase <case>` requires an explicit
case: normal or late-primask/faultmask/basepri/svc/counter/interrupt/reload/source/irq.
Identity role16/flags7 is separate from normal reference and context-probe.
The dedicated crate reuses production reference initialization, four typed
workers, manifest publication and scheduler/arm. Its trusted facade disables
the requested1500ms watchdog before publication and injects one fixed mutation
before the real start call; no task-side callback/API is added. A successful
build is not actual rejection, stable-stop, resource or performance acceptance.

## Firmware-owned LSE preparation for reference timing

`-Board f411-nucleo -Profile release -Mode protected-reference-timing
-SvcEnvelope -LseReference -LsePrepared` explicitly selects preparation of
LSE/TIM5 before the measurement epoch starts. Capture is enabled by the first
validated bootstrap SVC, after the original CAPTURE transition. The existing
TIM5 IRQ collects the reference, and SysTick stops it after the original window.
The additional 32-byte frozen record brackets capture using the existing TIM2
epoch. System clock configuration, task permissions and SVC measurement points
are unchanged. Ordinary images and queue-cost variants do not enable this mode.

The selector rejects missing LseReference/SvcEnvelope, SvcStages, other boards
and other modes. A fresh resource admission and a collector aware of the prepared
record are required before HIL; an earlier host-prepared budget or transaction
does not authorize this new candidate. Initial foreign TIM5/backup-domain state
is rejected without resetting the backup domain. No Option Bytes are modified.

# Dedicated Native UART Deadline Probe

`-Board f411-nucleo -Mode uart-deadline-probe -UartDeadlineCase <case>` builds
role17/flags7, never normal APP or the old MPU probe. Cases are read/write/
rx-ready/tx-ready with before/at/after suffixes. Both profiles are explicit.
The dedicated crate uses the production BSP, USART2 fast IRQ, deferred EXTI0,
SVC, waiting and scheduling paths. A protected actor and trusted blocker exercise
the shared twenty-tick D-1/D/D+1 contract with late resume. UART IRQ enables are
held by trusted test code only; there is no software-filled RX ring or TX sink.

RX requires one physical 0xD3 input qualified as hardware RXNE before wait
registration. TX uses two legal512-byte writes to fill the actual1024-byte ring.
The dedicated watchdog stays disabled. This is not normal four-role workload,
physical performance acceptance or evidence from a successful build alone.
Dedicated HIL/collector/descriptor validation is still required before using
these images for acceptance; default normal/MPU-probe HIL rejects them.

