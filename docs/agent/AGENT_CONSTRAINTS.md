# AGENT_CONSTRAINTS

## Exact D459 Startup Byte Diagnostic

The existing run_app_smoke.ps1 entry has an explicit StartupByteDiagnostic for
the exact ordinary D459 image on the selected F411/COM6/ST-Link endpoint. It
requires ResetBeforeCapture and RequireBootBanner and forbids Flash, image-only
selection, framing, timing or alternate serial budgets. Use the existing raw
SerialPort.Read collector before the reset, after the old-epoch drain. Preserve
every chunk and strict line rejection; do not strip NUL, retry reset, or claim
this diagnostic as normal protocol acceptance. Default ReadLine behavior is
unchanged. One failed diagnostic may be followed by a separate no-reset/no-flash
default recovery, which never changes its original outcome. Do not infer UART
wire timing or an electrical cause from host byte chunks alone.

## Exact 6F8B SVC Span Admission

The existing four-stop diagnostic additionally admits exact timing Release
6F8B8C628D04941E4C75F1A07565F3B0B53DE5FB96BAA74ABC9F10CB75200D31,
with ordinary D459 restoration through the existing hash-bound tail backend.
Prove the actual thread bytes at 08001848, SVC/continuation 08001856/08001858,
tail sites 08018BBA/08018C1E and registered health/basic-frame contract.
Retain C28 admission, four 1000 ms waits, first-failure stop, owned cleanup,
full Flash comparison and strict boot-banner restoration. Do not retry or
weaken restoration after a NUL-prefixed banner. A separate default warm smoke
may establish ordinary channel recovery but never changes the HIL result.
Historical CPU transcript replay does not satisfy a stale source preflight.
This single-call diagnostic does not calibrate all SVC operations or change
production firmware, measurement endpoints or thresholds.

## Exact D459 CTS Admission

The existing finite CTS mode additionally admits ordinary Release D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303. Prove native Idle call 08014308, lower-halfword FPB 48014309, shared WFI 08019024, ticks 20006E64 and channel owner 20000404/13268 B from its actual ELF/DWARF. Preserve the old upper-halfword bindings. The original 50/55-second hold/gate, 60-second observation, 3-second post-release reply, zero retry, current same-image hour/epoch, full Flash, exclusive journal/cleanup and warm recovery checks remain. Historical offline fixture views never authorize the current device epoch. No production layout, source, microsecond endpoint or threshold changes follow from this host binding.

## Exact Debug Idle Resource Capture

The ordinary Debug image 033EAEDDF78CF0F3C78C6DF137E6C45EB022CC506D11FE338B8A02A3F46AF880 uses the existing resource entry with an ELF-proven Idle-only call at 0803B1B2. One owned FPB v1 comparator and one wait_halt 1000 replace the arbitrary halt. Exact PC, trusted Thread, registered Idle PSP/MSP and zero masks are mandatory; original borrow-busy refusal, two-copy reads, age, capacity and load contract remain. Journal ownership before writes. Remove only the owned comparator and restore original FPB enable/freeze before resume. External cleanup requires known observer termination and matching journals; refuse foreign state or a new halt after resume intent. Never loop-halt for a sample. Other images, production firmware and timing acceptance are unchanged.

## 当前普通串口字节诊断边界

`run_mpu_hil.ps1 -ReferenceSerialByteDiagnostic` 仅接纳精确普通B8F Release及当前预算/同镜像观察来源，复用唯一端点和全部Flash核对；不烧录、复位或采集MSP。只执行原60秒/四STAT/3秒截止/115200/零重试的一次诊断。显式字节读取替换主机ReadLine，原始块与生成行逐项对应，默认路径不变；诊断`protocol_passed=false`，不得冒充普通资源、微秒性能或旧失败已解决。第一次失败停止，保留原始数据；未复现也不证明问题消失。

## 1. 文档用途
本文件是 **项目规范约束文件**，用于约束后续 agent 在本仓库中的文档写法、代码边界、脚本入口、结果声明和文件落位。

它不是：
- 任务分派文档
- 阶段目标说明书
- handoff 说明
- 当前未完成事项清单

项目阶段、当前状态、未关闭问题等内容应放在：
- `docs/dev/PROJECT_CONTEXT.md`
- `docs/dev/PLAN.md`
- `README.md`
- `TESTING.md`

本文件只定义“什么可以做、什么不可以做、应该怎么做”。

---

## 2. 文档规范约束

### 2.1 根目录正式文档角色固定
根目录只保留以下正式入口文档：
- `README.md`
- `TESTING.md`
- `DEV_LOG.md`
- `TEST_LOG.md`

禁止行为：
- 在根目录新增 Prompt、分析草案、handoff、agent 工作记录、阶段草稿
- 在根目录堆放临时说明文档或过程性文档

### 2.2 各文档目录职责固定
- `docs/release/`
  - 面向用户、维护者、二次开发者
  - 允许：用户指南、开发者指南、板移植指南
  - 禁止：agent 协作记录、Prompt、分析草案、任务说明
- `docs/dev/`
  - 面向工程维护、架构说明、阶段规划、技术状态
  - 允许：技术文档、架构图、阶段计划、状态说明、边界规则
  - 禁止：聊天式记录、Prompt 汇总、agent 元信息
- `docs/agent/`
  - 面向 agent 协作和内部约束
  - 允许：Prompt、handoff、协作规则、agent 工作记录
  - 禁止：伪装成正式发布文档或正式状态报告

### 2.3 README 约束
`README.md` 只允许包含：
- 项目定位
- 当前支持板卡与能力边界
- 仓库结构
- Quickstart / 正式入口命令
- 默认 APP 使用说明
- bench 使用说明
- 补充文档入口
- 当前已知限制

`README.md` 禁止包含：
- agent 协作内容
- 阶段性复盘
- 过程日志
- 长时间线叙述
- 大量样本目录罗列
- “计划中的事项”伪装成“已实现能力”

### 2.4 TESTING 约束
`TESTING.md` 只允许包含：
- 测试范围
- 环境基线
- 测试矩阵与通过标准
- 当前通过情况
- 当前测试基线
- 当前结论
- 未关闭测试项

`TESTING.md` 禁止包含：
- 排障过程
- 试错历史
- agent 对话内容
- 长日志复制
- 阶段计划文字

### 2.5 日志文档约束
- `DEV_LOG.md` 只记录结构、代码、脚本、文档体系方面的变更
- `TEST_LOG.md` 只记录测试执行、验收结果、回归变化

禁止行为：
- 把测试结果写进 `DEV_LOG.md`
- 把结构调整写进 `TEST_LOG.md`
- 把长过程日志堆进 `README.md` / `TESTING.md`

### 2.6 编码与格式
- 所有 Markdown 文档统一使用 UTF-8
- 出现乱码时，先修复编码，再判断内容
- 标题层级必须清晰，禁止把聊天记录直接贴进文档
- 正式文档中避免使用口语化、聊天式、情绪化表达

---

## 3. 代码结构约束

### 3.1 固定分层
当前工程分层固定为：
- `src/arch/cortex_m/`: 架构层
- `src/kernel.rs`、`src/monitor.rs`、`src/task/`、`src/timer/`、`src/sync/`、`src/ipc/`、`src/log.rs`: RTOS 核心层
- `src/platform/`: 平台门面层
- `src/device/`: 板无关设备 API
- `src/driver/`: 更高层驱动包装
- `src/bsp/`: 板级实现层
- `src/app.rs`、`src/app_protocol.rs`: 默认 APP 层

新增代码必须尽量落在正确层级，不能为了方便而跨层堆放。

### 3.2 禁止的依赖方向
禁止引入以下依赖：
- `app -> HAL/PAC`
- `app -> task/scheduler.rs` 等内核内部实现
- `kernel -> 某块板专属 BSP 类型`
- 新驱动或新 APP 直接依赖具体板级寄存器实现
- 为实现功能直接把板级初始化重新堆回 `main.rs`

### 3.3 允许的依赖方向
默认允许：
- `app -> platform/device/kernel facade`
- `driver -> device/platform`
- `platform -> device/bsp`
- `kernel -> task/timer/platform facade`
- `bsp -> HAL/PAC`

如果需要打破这一方向，必须先说明理由，并同步更新边界文档。

---

## 4. 接口与变更约束

### 4.1 稳定基础接口
以下接口和入口视为基础稳定面，不能随意重写语义：
- `app::register_default_app(DefaultAppStacks)`
- `platform::{uart, controls, diagnostics, watchdog}`
- `board profile` 参数模型
- 正式脚本入口模型

允许扩展，但不允许随意变更其职责边界。

### 4.2 变更要求
2026-10-23 用户批准的原生 MPU 改造允许调整任务创建接口：公共创建必须使用显式可信/受保护 `TaskSpec` 并返回可区分错误；兼容接口不得把要求硬件保护的任务静默降级。受保护任务的系统调用只能传受检标量、句柄和有界复制数据，不得执行调用者闭包。CPU MPU 寄存器操作留在架构层，权限和等待策略留在内核层。

当 agent 修改这些稳定接口时，必须同时完成：
- 代码修改
- 文档同步
- 测试入口或结果说明同步

禁止只改代码、不改文档；也禁止只改文档、不核对代码。

---

## 5. `unsafe` 约束

### 5.1 `unsafe` 禁止区
以下区域默认禁止引入新的 `unsafe`：
- `src/app.rs`
- `src/app_protocol.rs`
- `src/platform/mod.rs`
- `src/platform/controls.rs`
- `src/platform/diagnostics.rs`
- `src/platform/uart.rs`
- `src/platform/watchdog.rs`
- `src/device/mod.rs`
- `src/device/adc.rs`
- `src/device/gpio.rs`
- `src/device/pwm.rs`
- `src/device/timer.rs`
- `src/device/uart.rs`
- `src/driver/mod.rs`
- `src/driver/encoder.rs`
- `src/driver/motor.rs`
- `src/driver/sensor.rs`

### 5.2 规则
- 在上述区域引入新的 `unsafe` 属于例外，而不是默认选项
- 若确需引入，必须写明：
  - 为什么必须使用 `unsafe`
  - 为什么无法留在更底层
  - 哪个文档需要同步更新

### 5.3 当前阶段限制
- 当前阶段不允许以“安全研究”为由发起全面 `safe/unsafe` 重构
- 当前阶段不允许为引入“框内核”概念而直接重写全仓库目录结构

---

## 6. 脚本与多板约束

### 6.1 正式入口固定
多板模式下，正式入口只能是脚本：
- `scripts/build/build_board.ps1`
- `scripts/build/flash_board.ps1`
- `scripts/test/run_app_smoke.ps1`
- `scripts/test/soak_default_app.ps1`
- `scripts/test/run_multiboard_regression.ps1`
- `scripts/test/run_host_tests.ps1`
- `scripts/test/run_qemu_scheduler.ps1`：独立内核模拟测试，不替代产品板卡 profile 或多板入口
- `scripts/test/run_qemu_mpu.ps1`：复用生产保护路径的专用 QEMU 验证，不替代真实 APP 或实机验收
- `scripts/test/run_mpu_hil.ps1`：编排已批准的 F411 MPU 专用固件验收；显式 `-TimingCalibration` 可编排 role8 测量固件的有界时基观察，默认full-v1，显式 `-TimingProtocol endpoint-v2` 使用版本化端点协议，不得记成旧50 ms协议通过。加 `-TimingReadDiagnostic` 仅作不烧录/不复位的full-v1只读链路诊断，不能当时基或运行态验收。不接受普通 APP 或冒充完整性能验收。板参数读取 profile，烧录复用 `flash_board.ps1`；必须确认当次板型、探针/串口及运动设备断开，不能绕过保护或自动整片擦除
- `scripts/bench/collect_release_bench.ps1`

`run_mpu_hil.ps1`的显式`-TimingProbe`仅接受F411可信role9时基刺激夹具，和上述校准/诊断模式互斥；必须检查当前来源/端点、软件watchdog选项、正式烧录/全Flash/恢复及独立复位后的稳定原始结果。不得改option bytes、用自报成功代替样本判定，或把可信夹具记成五任务隔离/完整校准。默认模式继续拒绝role9。

显式`-TimingCalibration -TimingProtocol endpoint-v2 -TimingBoundary reset|natural-wrap`仅对role8执行独立边界协议，先走原正式镜像/端点/烧录/全Flash/新epoch。自然回绕不得写计数器加速或在区间内停核/复位，最多75分钟；复位挑战只允许专用传输的一条固定reset run，普通只读接口不得因此获得任意写命令。边界通过不等于粗频率、完整校准、业务长稳或性能通过。

`build_board.ps1 -Mode app-isolation-probe`仅构建F411专用role10/flags7五角色入口插桩镜像；身份必须区分正常APP，watchdog从启动不启用以验稳定停机，不放宽生产授权/映射/容量。构建与离线ELF检查不授权烧录或证明隔离。正常smoke、计时模式和默认MPU HIL必须拒绝role10；只有正式HIL显式`-AppIsolationProbe`按当前来源、完整Flash、软件watchdog选项、独立复位、串口及至少10秒非停核观察合同执行，不能绕过正式入口补样。任何格失败停止，不自动继续或换固件刷到通过；整批成功后的普通APP恢复单列。

用户2026-10-28确认当前NUCLEO-F411RE为独立测试板，仅板载ST-Link/虚拟串口、无外接设备，并要求后续不要重复询问运动设备断开。该已知测试台沿用此安全确认与测试授权，每批仍自动核对唯一探针和串口父关系；板卡/端点不符或用户说明接线改变时停止并重新核实，不把此授权扩大到其他板卡或设备。

`run_mpu_hil.ps1 -ReferenceReadDiagnostic -FailureEvidence`仅对报告166封存失败与精确role11 debug镜像提供固定范围只读诊断，和所有专用/计时模式互斥；默认HIL仍拒绝role11。设备前核对失败nonce、回执/ELF/当前生产源、DWARF及工具，随后核对唯一端点；不打开串口、不发命令、不烧录/复位/停核/冻结狗、不跟随未验证指针。坏首样本即停止，两次非原子快照不得当根因、同一复位epoch或运行身份/隔离/性能验收。仍只复用正式入口，不新增设备旁路。

上述入口显式增加`-ReferenceRxErrors`时，可使用各自精确绑定的错误计数诊断；2026-11-01新增绑定仅支持`runs/mpu-debug-gated-hil/20261101-v1/closeout.json`固定指纹与3273134A...普通Debug ELF。必须核对其156项当前编译来源及固定13字范围；不得以旧149/151项清单或任意新失败文件替代，不允许动态跟随指针或读取有副作用的UART数据寄存器。累计计数和条件字节守恒不证明该失败的复位epoch；恢复其他固件后不得把旧地址观察当作当前固件身份。正式入口及原只读/首错停止/进程清理边界不变。

`build_board.ps1 -Mode protected-reference`是F411显式实验四任务配置，mpu-reference/role11/variant0/flags3，与原CNC role7和专用role10分离；不初始化CNC UART，正常健康/watchdog保留。构建、身份或静态符号通过不授权宣称CPU/实机隔离、资源或性能通过。smoke/soak只有显式protected-reference及匹配成功回执/实际ELF才可验此配置；默认app、旧protected-app/CNC与默认专用HIL仍必须拒绝role11，不能改名冒充。参考完整STAT/健康使用实际五在场角色/四心跳，不接受CNC或Sender；组帧故意丢弃和零错误健康必须分开复位记账。

`run_mpu_hil.ps1 -ReferenceEntryObservation`仅观察已明确绑定的两份普通role11候选首次进入四个真实任务的现场，与其他模式及其证据参数互斥。设备前核对完整普通来源、实际ELF身份/符号和固定ARM布局；复用正式烧录及全Flash对照，再于同一有界事务内reset halt、安装四个硬件断点并采集固定范围。v2仅在实际Reset PC/MSP和调试所有权已核对、首次resume之前，将固定私有状态涂为0xA5A5A5A5、四个32 B guard涂为0x47554152，每段最多64字写后回读；不得扩大到内核RAM、头、可用栈或跟随指针，入口必须证明状态已清零且guard原样保留，v1样本不能充当v2证据。首个权限/栈/指针/初始化或MPU异常即停止，不跟随指针、不替换任务或修改指令。原有停核、freeze或断点拒绝取得所有权；仅清理本次拥有的调试状态并恢复CPU。该调试干预样本不验性能、运行期栈余量、长稳或看门狗行为，默认HIL继续拒绝普通APP。

保护串口请求前的启动观察可原样隔离未同步损坏行，但不得清洗为有效横幅、抹去日志或复位健康计数。观察窗口结束必须关闭隔离入口，先用一次新随机ECHO精确回复建立通道；所有后续回复/健康/组帧行仍严格拒绝控制字节及非ASCII，不延长截止或自动重放。显式RequireBootBanner必须有合法完整横幅，不能以隔离行、ECHO或推断替代。

`run_mpu_hil.ps1 -ReferenceBackpressureObservation -DebugTxPause`仅对已绑定的普通Debug D9A7E8AF注入EXTI0暂不可用，与暂停的512 B刺激互斥。仍用原四STAT/20 B、3秒回复、10秒断点等待及零重试；USART2/SysTick、优先级与pending不改。IRQ写入前必须独占保存本轮token、原enable与FPB所有权；正常及外部清理核对原bank、只恢复IRQ6 enable后才resume。未知进程树、错误token或外来IRQ/调试状态拒绝清理接管；恢复成功不改判失败。烧录后需新的同epoch Debug负载，不把旧Flash前的健康样本直接继承。该受控服务不可用/调试采集不是普通性能或完整资源签收。

对保留guard原字节的当前D9/CFF候选，背压观察必须先在固定TX guard范围读取两遍基准，再与两遍停核现场比较。不得沿用旧整arena清零的guard全零假设，也不得直接放行任意非零guard；没有事前基准的旧样本保持原失败/缺项，不以停核后的值补造基准或宣称初始化/隔离通过。

2026-11-10 背压工具另行精确绑定普通 Debug `B50F1EC84D423393E7B044D9832380C8B8B16FB82F412CBDB35BDC7C7E088FD7`（返回断点 `0x08022DF0`）及 Release `43E00BF47343C68BD7D28A03CD3D5F05D4FCEF720B29F7790AE436EFF36E4159`（`0x0800C0FC`）；两者仍必须逐次验证真实 ELF 的 pending-copy 前缀、固定范围及上述双读 guard 基准。`DebugTxPause` 仅额外接纳该 B50 Debug，保留 D9 旧绑定，不接纳任意 Debug、Release 或更换 profile 的计划。正常与异常清理均核对镜像、profile 和本次所有权；刺激、期限、恢复顺序及资源/epoch 准入不变。离线绑定不代表正式 HIL 已就绪或新实机资源证据已通过。

2026-11-12 同一背压协议额外精确接纳普通 Debug `86B32458DFAA5D0CB92004072D02A98FFA2A967C9B8419EA81506F3403F5FF4B`。实际 ELF 必须重新证明 UART pending-copy 前缀、调用08022DEC/返回08022DF0、原固定范围和 guard 双读，不能仅因站点与 B50 相同继承旧现场。`DebugTxPause` 的5秒arm、3秒回复、10秒断点、60秒观察、零重试、原IRQ/FPB/freeze恢复及新epoch来源规则不变。测试的三个显式来源选择器须同时给出，保留旧默认回执；离线夹具不签F411、微秒或整体资源。

背压采集的完整输入哈希检查及固定命令构造须在启动负载前完成；门控窗口内仍检查全部实际执行/共享输入、工具、ELF、生成命令及未变的计划/清单/token。仅归档证据的哈希在负载后、接受结果前再次全量复核，不能占用5秒arm窗口，也不能省略或把变化样本记为通过。3秒回复、10秒断点等待、零重试及原清理所有权不变；因主机准备过迟而未发出第二批输入，必须记未到达目标站点，不推断CPU缺陷或放宽期限。

Release资源观察可显式使用 `same-image-hour-with-independent-resource-epoch-v3`：原同镜像至少3600000 ms长稳仍经原分支完整核验；另绑定当次60秒健康压力基线及原始串口/完整帧/压力账，后续无复位采集仅关联该资源epoch。必须保留原小时tick/reset并明确不宣称两次独立实验连续；旧格式、Debug、配对计时预算不隐式改变。历史离线夹具不作为新物理epoch，不能靠等待uptime超过旧数值取得准入；不得因此缩短长稳、放宽采集期限或签收余量。

`run_mpu_hil.ps1 -ReferenceBackpressureObservation -CtsLogSaturation`仅提供精确43E普通Release的有限日志队满事务。仍核对原资源/小时/独立epoch来源及唯一端点、全部Flash，不烧录或复位。首批四STAT后无请求地暂停新提交，总60秒观察及恢复后的3秒截止/零重试不变；ready/release原子发布，v3按容量对照改为固定50秒CTS与55秒未提交门控，旧30/45秒FAIL及源码保留。这是独立刺激版本，不代表连续60秒输入或放宽回复截止。只改变未用PA0的AFRL/PUPDR/MODER及USART2 CTSE，token/原状态须在首次写前落盘；不读写DR、不改时钟/IRQ/授权或关看门狗，独占停核freeze须恢复。双读仅在已独占停核的非临界Thread边界采集；外部清理须确认原观察进程终止及所有权未变，不与未知进程竞争。实际队满/丢弃、可靠输出、成员/feed进度、全Flash及无复位暖运行分别核对；合成Tcl接口不冒充F411，调试干预不验微秒。首次失败停止，恢复不改判通过；默认入口和旧DebugTxPause不变。

CTS显式采集v2只允许实际43E ELF证明的Idle独有调用点080140EE。首槽FPB直接安装/移除经验证的v1比较器，原六槽须全空；单次wait_halt最多1000 ms，返回PC必须精确匹配。Thread/零掩码/borrow/双读条件不变，不循环halt碰运气。每次采集/恢复前移除自有比较器并还原原FPB enable，外来槽、未知控制或失败恢复拒绝接管；外部清理不依赖已终止OpenOCD的断点缓存。故障清理可debug-request halt以恢复硬件，但不能把该Handler现场当有效采集；v1原FAIL及原源不改写。

2026-11-11 CTS同协议另行精确接纳普通Release `B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69`：实际ELF须证明Idle独有站点08013FE6、共享WFI08018D04、UART pending-copy/block返回0800C0FC及固定channel owner 20000404/13268 B。采集、解析及外部清理均按本轮计划的精确镜像选择站点，不继承43E站点。原50/55秒、3秒回复、零重试、唯一端点/全Flash/当前资源与独立epoch来源、首错停止及所有权恢复规则不变。该扩展不接受其他Release/Debug，也不签微秒性能或自动转签旧候选证据。

`run_mpu_hil.ps1 -ReferenceWatchdogObservation -WatchdogLoss member-heartbeat-loss|health-worker-stall`仅对精确43E普通Release补验独立失活，不烧录，与其他模式/证据参数互斥。先核对156项当前来源、实际ELF/map/DWARF/指令、唯一端点、全部Flash和正常心跳；一次初始软件复位建立串口epoch。独占真实pre-SVC站点双读TCB/寄存器/全部MPU bank后，只将任务私有4字节休眠参数20/250改为10000 ms，不改代码、TCB/heartbeat/feed、IRQ、权限、狗配置或Option Bytes。写前journal，恢复原RNR/FPB/freeze后resume；外部清理须确认原观察进程实际终止，resume后拒绝旧RAM回写。固定非停核读与原始串口共同证明失活、其他角色推进、停止feed、IWDG及普通恢复；传输失败不重放，跨复位快照不计有效证据。沿用90秒串口上限及明确的5/8/20秒主机准备/失活/恢复界，不以主机跨度或逻辑tick验物理微秒；之后核对完整Flash和无复位五命令。默认HIL不因此接纳普通APP，离线模型不能签收实际看门狗或N13整项。

该模式初始复位在核对真实Reset PC/MSP后，只对DFSR已出现的HALTED/BKPT/VCATCH调试粘滞位作W1C并回读0，DWT/EXTERNAL及未知原因拒绝；CFSR/HFSR不改，后继独占站点仍严格要求DFSR=2。普通原生启动横幅按真实LF校验，业务日志仍严格CRLF，不清洗原始串口或把缺失IWDG的样本改为通过。

2026-11-11 watchdog同协议额外绑定普通Release `B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69`。RX实际worker 08014344/942 B、ClockSleep站点08014578；健康worker 08001ADA/814 B、站点08001B22。完整前缀、固定TCB/MPU/只读范围及156项当前生产来源仍须逐次由实际ELF/回执证明。事务与外部清理的durable owner绑定本轮计划的镜像哈希，旧43E记录不可授权新候选。原两种失活、4字节私有休眠参数、5/8/20秒与90秒界、1500 ms配置、首错停止/恢复和无烧录规则不变；离线适配不算新实机看门狗或N13关闭。

`-ReferenceSamplingObservation`经上述普通来源链仅接纳精确43E/B8F及下述D459 Release；必须另由实际ELF/DWARF证明STACK_SAMPLES位于20005CBC、196 B、8槽/24 B和全部标量偏移、五任务登记栈及原固定读范围。仅作非停核双读；变化/借用样本保留而不签一致性。保留原一次软件复位、15000 tick预热、10000 tick观察、40秒主机界、原始LF/CRLF检查、全Flash与无复位五命令恢复；不写任务RAM、注入、烧录或重试。当前测试选择器只选择回执，不更新旧来源、不改变采样/时延阈值或把逻辑tick当物理微秒。

2026-11-12 看门狗与同来源栈采样另行精确绑定普通 Release `D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303`。RX实际worker为08014666/942 B，选定ClockSleep站点0801489A；08014876具有相同前缀但不是本协议选定站点。健康worker仍为08001ADA/814 B、站点08001B22。原完整前缀、TCB/MPU/私有4字节刺激、固定读取及156项来源均须逐次证明，原两种失活、5/8/20秒与90秒边界、1500 ms watchdog及所有权清理保持。采集器共享的背压TCB布局前置仅增加该D459 Release，调用/返回为0800C0F8/0800C0FC；完整动态资源准入仍须同候选长稳/负载证据，不能借旧epoch取得权限。旧映射/旧失败保留；离线模型不计新物理失活/恢复、采样或时延。此次不扩展CTS/DebugTxPause授权，也不解除未解决SWD失败的停止条件。

`-TimingProbe -TimingReferenceCapture -TimingRestoreBuildMeta`仅允许精确role9/variant5参考捕获及已绑定普通43E Release恢复；须先核对专用资源提取、当前来源、唯一端点、软件狗选项和全部Flash。初始及复位后的FPB/DWT比较器、freeze/调试状态必须可证明未被他人使用；采集只读固定192+30字，两次原始发布必须稳定，不在窗口内停核、写计数器或轮询到成功。普通恢复单列正式烧录/全Flash/新epoch五命令，测量失败只能在本轮已核对复位且自有观察进程实际终止、无未知进程树时恢复，保留FAIL、不重试；未知所有权或更早失败不接管硬件。只接受当次频率比，不据此签SI精度、性能、正常RTOS完整资源或整体Goal。

`run_mpu_hil.ps1 -SvcTailObservation -SvcTailRestoreBuildMeta`只接受精确6DA/43E与C28/B8F两对计时/普通Release，作首次冷SVC返回尾段诊断，与其他模式/证据参数互斥。先核对当前来源、唯一端点、软件狗选项及全Flash；MSP必须由实际ELF的_stack_end/_stack_start绑定为2001E000..20020000，复位向量栈顶同为20020000，不按文案推定内存排列。写前journal，仅安装两个独占FPB，单次各1000 ms等待所选镜像的080189B6/08018A1A或0801889A/080188FE站点，只读固定现场并核对DWT停核不增长及真实优先级；不写RAM、计数器、IRQ或MPU，不修改固件/端点/门槛。故障清理仅在原进程确已终止、token及调试所有权匹配时进行，不重试测量；随后复用该镜像配对的正式普通恢复/全Flash/新epoch五命令，失败仍保留。旧映射和原始回执保留；旧来源过期仍拒绝，不接受任意地址/哈希或混配恢复。停核污染该轮墙钟统计，只能记录实际周期差，不作为正常负载、完整SVC时延、WCET或N22通过。

该尾段协议在Handler模式读实时CONTROL时须为1（nPRIV=1、SPSEL=0、FPCA=0）；保存的Thread上下文CONTROL=3是另一个语义，不能直接作为实时读值要求或将1/3一并放行。Thread/PSP返回仍须由实际EXC_RETURN及现场检查证明。

2026-11-12 同一尾段协议额外精确接纳计时 Release `6F8B8C628D04941E4C75F1A07565F3B0B53DE5FB96BAA74ABC9F10CB75200D31`，仅配普通 Release `D45996856220F592C9F8D5F23347A55F25679712F56C5CBB3EED9F4256621303` 恢复。实际ELF须证明08018BBA/08018C1E、原11处指令签名、44 B撤栈、2001E000..20020000 MSP及固定指标范围；旧两对映射保留，三对不得混配。原单次冷SVC、两次1000 ms等待、原始现场、独占所有权/清理/恢复及全部来源检查不变，不继承旧219/220周期或把离线绑定记为实机时延。该扩展不授权在SWD连接失败未解释时自动重试板卡。

### 6.2 禁止行为
- 在正式文档中把 `cargo build` / `cargo build --release` 写成多板正式入口
- 绕过 `scripts/config/board_profiles.json` 硬编码板参数
- 为某块板新增单独的“旁路脚本体系”

### 6.3 板级扩展规则
新增板时必须走标准路径：
- `board profile`
- `memory/*`
- `src/bsp/*`
- 正式脚本支持
- 文档补充

不能只补代码、不补脚本和文档。

---

## 7. 测试与结果声明约束

### 7.1 结果必须可追溯
文档里写测试结论时，至少应满足一项：
- 给出对应 `runs/` 目录
- 给出执行命令与结果摘要
- 明确说明是“当前 HEAD 样本”还是“历史样本”

### 7.2 禁止混淆
禁止把以下内容混为一谈：
- 计划目标 与 当前结果
- 历史通过样本 与 当前 HEAD 通过
- smoke 通过 与 soak 通过
- 编译通过 与 板级可用
- 串口有输出 与 功能已验收

### 7.3 未验证不得宣告完成
没有新的验证结果时，不得写：
- 已完成
- 已关闭
- 已通过
- 已闭环

除非有实际样本、命令结果或人工复核结果支撑。

---

## 8. 文件与产物管理约束

### 8.1 运行产物
所有测试、构建、bench、regression 产物统一落在 `runs/`。

禁止行为：
- 重新在根目录创建新的零散产物目录
- 在文档中引用已不存在或已废弃的旧目录结构

### 8.2 根目录整洁性
未经明确必要性，agent 不得在根目录新增：
- 计划草案
- Prompt 文档
- 分析草稿
- 临时记录
- handoff 文件

此类内容必须分别落到：
- `docs/dev/`
- `docs/agent/`
- `runs/`

---

## 9. 交接与提交说明约束
每轮 agent 工作结束时，至少要说明：
- 改了哪些文件
- 是否运行了测试
- 如果运行了，测试结果是什么
- 如果没运行，原因是什么
- 是否需要同步更新 `README.md`、`TESTING.md`、`DEV_LOG.md`、`TEST_LOG.md`

但这些说明应写在合适的日志或交接文档中，而不是污染正式发布文档。

---

## 10. 一句话原则

**规范优先于便利，边界优先于堆功能，结果必须与当前代码和当前样本一致。**
