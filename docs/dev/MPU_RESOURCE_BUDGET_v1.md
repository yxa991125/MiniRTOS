# CortexOS MPU 资源预算 v1

日期：2026-10-27；更新：2026-10-29。状态：**当前四任务role11候选取第70-73节：布局/owner/五基本PSP及支持模型内13阶段静态MSP生命周期已重绑，运行余量/完整资源运行验收仍未签。** 第57-58节原五任务资源/实机及第69节旧测量静态前置保留原配置范围，不自动转给新候选；不将历史条件值或Q水位当当前完整资源/性能批准。

## 1. 配置与证据范围

当前四任务参考配置的实际二进制和预算范围取第70-73节/报告160-163。原五任务正常/测量配置的阶段结果保留第53-69节历史；其中69只接受其冻结支持模型的静态测量前置，不是完整资源或新role11测量批准。旧host联合FAIL仍未关闭。

冻结布局为 512 KiB Flash、64 KiB 内核 RAM、56 KiB 任务 arena、8 KiB 异常 MSP。任务栈均在 arena 内，预留量包含底部 32 B guard；默认五域没有 PROBE/FPU 权限，不缩业务容量。实际地址见[保护链接脚本](../../memory/f411-protected.x)与 [F411_DOMAINS](../../src/task/domain.rs)。

初始化布局基线（报告34）的静态值来自正式 `mpu-layout` 两 profile；当前native候选及静态值见第27节，三个基本PSP子项见第30节，不覆盖下表历史样本：

| Profile | 构建目录 | text / data / bss (B) | Flash 加载 (B) | 内核静态 RAM (B) |
|---|---|---|---|---|
| release | `runs/build/20261024_095037_303247_f411-nucleo_release_mpu-layout/` | 107760 / 15696 / 12036 | 123456 | 27732 |
| debug | `runs/build/20261024_095145_7d00e4_f411-nucleo_debug_mpu-layout/` | 358560 / 15760 / 12088 | 374320 | 27848 |

每目录保存 ELF/map、编译前输入哈希、原始构建输出、工具版本、符号/节表/rodata、CFI 与反汇编。报告核对 ALLOC/LOAD 地址及含空隙的跨度；本样本跨度恰与表中对应合计一致。`mpu-layout` 只保留真实 BSP/五 worker/装配与服务图，不执行初始化或任务；手工根集不等于未来正常 main 图，不据此签收正常 APP 的最终 Flash/RAM。

对应回归、原失败与源码快照归[验证报告 34](MPU_NATIVE_VALIDATION.md#34-五域初始化预算与常量规划-2026-10-24)。不把旧 v1 描述的 176 B 或早期 ELF 挪用为本版结果。

## 2. 域初始化数据账

[生产 ImageLayout](../../src/task/image.rs)的 `for_state<T>` 现在可以在编译期执行，域描述直接调用同一个规划器，不另写一套近似布局。它先验证域/栈，再按真实 Bootstrap<T> 对齐放置头，随后按 T 对齐放置状态；溢出、空状态和状态末端越过栈底均拒绝。运行期 BootImage 创建仍使用此实现，零有效性与独占所有权前提不变，没有新增业务初始化回调。

ARM v2 描述为 336 B：4 个 u32 头，5 条各 16 个 u32 的记录。新增真实头地址/尺寸、状态起止、两处填充、数据已用/未用；提取器独立复算并验证闭合。旧 v1/错误版本不按 v2 解码，不改写历史报告。

| 域 | 数据区容量 (B) | 初始化头 (B) | 状态 / 对齐 (B) | 头前 / 状态前填充 (B) | 数据已用 (B) | 数据未用 (B) | 状态末端 |
|---|---|---|---|---|---|---|---|
| Sender | 24576 | 8 | 8940 / 4 | 0 / 0 | 8948 | 15628 | `0x200122F4` |
| 命令 | 4096 | 8 | 908 / 4 | 0 / 0 | 916 | 3180 | `0x20018394` |
| 健康 | 4096 | 8 | 624 / 4 | 0 / 0 | 632 | 3464 | `0x2001A278` |
| RX | 2048 | 8 | 276 / 4 | 0 / 0 | 284 | 1764 | `0x2001C11C` |
| TX | 2048 | 8 | 516 / 2 | 0 / 0 | 524 | 1524 | `0x2001D20C` |
| 合计 | 36864 | 40 | 11264 / 分域对齐 | 0 / 0 | 11304 | 25560 | 各自不越过栈底 |

状态起点均为各 arena 起点加 8。逐域满足：头前填充 + 头 + 状态前填充 + 状态 = 数据已用；数据已用 + 数据未用 = 数据区容量。表中的“数据未用”仍属于该任务的数据区，**不是 PSP 余量、内核空闲池，也不是可以扩大其他域映射的预算**。

host Bootstrap 使用宿主指针宽度，不能拿宿主头尺寸代替 ARM 的 8 B。本版宿主分别验证 const/运行期描述一致、32 B 对齐产生非零填充、恰满/多一字节、空状态及溢出域拒绝；ARM 描述则证明实际目标布局。零初始化有效性仍需按字段/嵌套类型证明，不因常量规划而允许任意 T 清零。

## 3. PSP 已知保留与未完成预算

| 域 | 栈预留 (B) | guard (B) | 可用栈 (B) | 最长支持调用链及运行峰值 |
|---|---|---|---|---|
| Sender | 8192 | 32 | 8160 | 待验收 |
| 命令 | 4096 | 32 | 4064 | 待验收 |
| 健康 | 4096 | 32 | 4064 | 待验收 |
| RX | 2048 | 32 | 2016 | 待验收，debug 余量风险继续跟踪 |
| TX | 2048 | 32 | 2016 | 待验收 |
| 合计 | 20480 | 160 | 20320 | 不能合池使用 |

[架构帧布局](../../src/arch/cortex_m/task_frame.rs)定义基本软件 10 words/硬件 8 words，共 72 B；授权 FP 的软件/硬件各 26 words，共 208 B，适用的硬件对齐填充另计。默认五域未授权 FP，但支持的 FP 专项、IRQ 和混合可信任务必须在其对应预算中入账。这些固定现场不是整个调用链预算，不能用“可用栈减 72/208 B 仍大于零”签收任务。

从 Thread/PSP 进入异常时，被中断线程的硬件帧归 PSP；异常处理本身及后续 Handler 嵌套使用 MSP。PendSV 软件保存归被切出任务的 PSP，汇编自身在 MSP 上使用的临时压栈另算。不得把线程帧重复记到两栈，也不能漏掉 ISR/故障与汇编入口开销。

## 4. 调用链与 MSP 缺口账

本节保留报告34建立时的缺口，当前具体收敛取第49-51节；不能把已完成的当前基础六根或条件MSP继续作为待分析项。完整资源的运行观测/接受依据和联合负载失败仍需处理。

报告34最初归档 `layout.frames.txt` 和 `layout.disassembly.txt`，后续可达图与条件候选见第6-7节。CFI 中 CFA 可由 r13 改为 r7，不能把 CFA 的偏移直接当作所有局部栈空间；一条 FDE、一个最大函数帧或一个哨兵值均不能证明整条调用链峰值。

| 生命周期 / 栈 | 必须覆盖的路径 | 尚缺的通过依据 |
|---|---|---|
| 可信启动 / MSP | 真实 main、BSP、内核初始化、Prepared、images/register/publish/commit、策略与资源提交 | 正常 main 的完整图、分支峰值、临时 Result/大对象生命周期；实际启动水位 |
| 五任务 / PSP | enter<T>、protected_app 入口、各 run、ServiceIo、编解码/格式化和 SVC gate | 各可达被调函数、互斥分支、间接目标/递归上界及支持的最大数据负载；压力水位交叉核对 |
| SVC / MSP | 入口、现场校验、逐操作分派、复制/等待完成、采样/健康和返回 | 立即/阻塞/拒绝/错误路径峰值；合法 IRQ/故障嵌套，不在 handler 等待 |
| IRQ/PendSV / MSP | SysTick、实际 USART、调度与超时批量完成、可信回调 | 实际 NVIC/PRIGROUP、所有使能异常及最大支持嵌套；汇编临时保存/FP 开销和压力测量 |
| 故障 / MSP | 安全取现场、内核表不可借用、诊断 UART 不可用、停止调度/喂狗 | 最坏支持故障路径仍在 8 KiB 内；诊断不因锁或输出无限等待；F411 复验 |
| Idle / 可信兼容 | Idle、混合可信线程及独立旧接口 | 各自栈与保存现场，不从五域数据账推导；保持既有调度契约 |

当前核心配置设置 SVC=0、SysTick=0xFE、PendSV=0xFF，但这不是全部 BSP IRQ/NMI/故障嵌套清单；最终预算必须按真实有效优先级及已支持路径核算，不能假设任意异常都不会嵌套。8 KiB MSP 不借用内核 RAM 余量扩容。

## 5. 编译器元数据尝试与验收边界

`094824_adfe68` 的 stable 1.92.0 链接实验接受 `llvm-args=--stack-size-section`，但实际 ELF/读取结果没有栈尺寸记录，提取器明确失败；试验参数已从正式入口移除，不提供一个必然失败或静默返回空表的新产品选项。原命令、ELF、空 JSON、失败脚本与源码哈希保留。

Rust 的直接开关是仍属不稳定选项的 [`-Z emit-stack-sizes`](https://doc.rust-lang.org/unstable-book/compiler-flags/emit-stack-sizes.html)；LLVM 说明该类数据只记录函数序言分配，不是调用链总量。[LLVM llc 文档](https://llvm.org/docs/CommandGuide/llc.html) 不构成本目标编译器实际输出的证明。本版不启用 RUSTC_BOOTSTRAP、不换 nightly、不扩大映射来取得看似通过的预算。

报告的 `initialized_data_layout_verified=true` 只签收第 2 节；`full_call_chain_verified=false`、`complete_budget_verified=false` 继续保留。下一步按第 4 节逐条补调用图、栈增量、间接调用/嵌套边界及运行证据；普通 APP 开放仍受待办 2.6 节约束。正常配置尚未运行，F411 性能、实际栈水位和长稳仍待验收。

## 6. 可达调用与栈变化证据

新增可选的[调用栈提取器](STACK_AUDIT_v1.md)，直接读取当前ELF，使用pyelftools/Capstone，而非从CFI偏移或最大函数帧推测整链。调用边记录调用者当时活跃字节，尾跳在SP恢复后不叠加旧帧；未知目标、递归、跳转表、SP合流/动态写入和缺失范围均保留缺口。SVC等架构事件另列，不混进普通软件链。

报告35保留初版255/3292个有尺寸函数、17入口均未知及PendSV缺尺寸的历史样本。当前报告36补边界后为256/3293个函数，并以具体匹配的DW_AT_noreturn去掉虚假调用后落空，保留被调成本；详见[报告36](MPU_NATIVE_VALIDATION.md#36-汇编边界与-noreturn-调用链-2026-10-24)。函数局部可分析数不是完成率，保守诊断也不是实机发现栈损坏。

报告36当时普通软件链的条件值为release RX368 B、kernel::init72 B、链接审计Reset80 B；debug仅审计Reset160 B。它们不含完整CPU异常/IRQ/FP/MSP上下文，kernel::init不是整个启动，Reset不是正常APP入口；完整PSP/MSP继续未知。PendSV现有显式76 B，SVCall及Handler别名各90 B；这些是函数代码长度，不是栈占用。报告36前后所有已分配节及八个汇编入口代码相同，变化仅是边界元数据。

报告37继续推进开发提取器：实际LLVM单字SP前/后索引保存恢复可分析，有依据的TBB/TBH逐项展开12/1处；无局部缺口函数release/debug为210/3200，新增release BSP::take普通链条件值264 B。函数和固件不变，新展开路径会暴露更多未解间接调用，不以总缺口数或比例作通过标准。TX release仍有IT相关性缺口；debug RX在ErrorCode::from_raw通过栈槽重载表索引，当前不跟踪栈内存/值别名，因此不猜它等同于已受检的r0。此类跨保存位置的范围依据、格式化/回调目标集和真实PSP/MSP仍待补齐。

报告38补IT上下文/NZCV路径，release TX的0x0801475c表分派已取得索引0..12的条件依据，普通软件链为128 B（run局部72 B），包含普通被调/终止分支而非只取单函数；12处可达SVC事件及完整CPU异常/PSP保存/IRQ/MSP开销仍单列。不能将128 B直接从2016 B可用栈扣除就签收，也不构成真实峰值或WCET。release/debug局部无缺口函数215/3200、表15/1，固件仍与报告37完全相同；debug RX栈槽值关系、其他间接调用和真实异常预算继续未知。

报告39的受限同值/失效模型已核对ErrorCode::from_raw的MOV/STR/CMP/BHI/LDR局部路径，debug RX/TX普通软件条件值1740/1588 B，release RX368/TX128 B不变。该值不是最终PSP预算：还要覆盖实际泛型enter<T>/启动包装、支持的CPU/软件保存区、对齐、异常/IRQ/FP及未建模外部写，并与F411水位交叉核对。不得将1740与2016相减就声明通过，RX的2 KiB风险不关闭；不因软件上界出现就放宽余量、增大栈或映射。完整调用链/嵌套/预算标记仍false，其他worker/间接调用与普通main也未闭合。

第4节完整缺口并未关闭。下一批继续未建模SP、控制流/间接目标和实际异常嵌套；不能改内核运行路径、忽略noreturn被调栈或把未知值填0取得预算通过。

## 7. 首入口与基本现场的条件合成

[报告40](MPU_NATIVE_VALIDATION.md#40-首入口前缀与条件-psp-预算-2026-10-24)补首入口回调前路径及驻留。普通图仍把RAM取出的worker指针视为未知，前缀单独在BLX前结束，已知read/检查/终止分支的被调栈成本仍计入；不是把回调成本改成0。release五入口前缀/驻留均8 B；debug五入口前缀148 B、驻留32 B。

对于五域静态无FP配置，仅在可信初始化头仍正确绑定对应worker/state、所有保留前缀覆盖实际入口、普通链假设成立且无未建模PSP写/异步局部写的前提下，计算`software=max(全部入口前缀上界, worker普通链+最大入口驻留)`，条件预留为`max(初始72 B, software+40+32+4 B)`。初始帧恢复后已释放，不能再额外累计一次；Handler临时压栈和嵌套另归MSP。

| Profile / 任务 | worker普通链 (B) | 含入口软件条件值 (B) | 条件预留 (B) | 2016 B内条件余量 (B) |
|---|---|---|---|---|
| release RX | 368 | 376 | 452 | 1564 |
| release TX | 128 | 136 | 212 | 1804 |
| debug RX | 1740 | 1772 | 1848 | 168 |
| debug TX | 1588 | 1620 | 1696 | 320 |

所有`header_binding_verified/runtime_peak_verified/complete_budget_verified`均false；其他三worker、Idle、正常main与完整MSP/IRQ/故障路径尚未闭合。上述余量不是最终接受余量，不签收RX/TX的2 KiB栈；仍须支持路径审查和F411水位交叉核查。

32 B现场描述复用生产Layout，独立读取ELF/map及实际PendSV指令核对软件PSP40/104 B，`push {r3,lr}`为MSP8 B，不能重复记入任务PSP。对齐取最多4 B保守值，不宣称运行时显式设置了CCR.STKALIGN；依据见[ST PM0214第2.3.7与4.4.7节](https://www.st.com/resource/en/programming_manual/pm0214-stm32-cortexm4-mcus-and-mpus-programming-manual-stmicroelectronics.pdf)。这不是完整Handler嵌套或异常返回验证。

本批layout的text分别107800/358604 B，Flash加载123496/374364 B，内核静态RAM仍27732/27848 B；域数据、栈、guard和冻结容量不变。新增描述和link-only保留引用令layout ELF变化，不能沿用报告39的整ELF相同声明；native core两profile另构建并核对与旧ELF相同。产物索引取报告40。

报告41补宿主实际trampoline调用、QEMU生产五镜像/初始化头/TCB/基本帧及首交接观察；debug另有typed DWARF、release另验有尺寸符号及10字节回调ABI。它不将上述product-budget的header_binding_verified改为true：普通BSP/运行期头可变性、完整调用链/嵌套及实测仍缺。新增观察曾压低debug MSP并覆盖底部128 B测试哨兵，移到register返回后才通过；此证据说明调用者生命周期重要，不证明完整8 KiB已越界或生产MSP已修复。该批不改生产源或重新计算报告40条件值。

## 8. Controls 预检后的资源复验

报告42新增生产只读操作查询/Controls预检，正式双profile重新链接/提取。release/debug的text为111000/359524 B、Flash加载126696/375284 B，内核静态RAM仍27732/27848 B；五域v2数据账、32 B现场描述、栈/guard及冻结容量不变。可达代码发生变化，不沿用旧整ELF相同结论；新产物索引取[报告42](MPU_NATIVE_VALIDATION.md#42-controls-后端预检与普通启动来源账-2026-10-24)。

新提取的入口前缀/驻留和RX/TX条件预留保持第7节数值；所有完整预算验证位仍false。Policy查询不新增对象或存储，Controls读后端Option不操作外设；这些有界结构并不证明F411微秒门槛或完整MSP峰值。普通main与真实IRQ优先级/嵌套、其他间接调用及实测仍按第4节补齐，不能用新七次软件预检通过签收整个资源任务。

## 9. 显式 IRQ 配置后的资源边界

报告43的实际F411 BSP保留根新增configure_irqs路径，不增加静态池、域数据、栈或guard。新layout release/debug的text为111396/362528 B、Flash加载127092/378288 B、内核静态RAM仍27732/27848 B；这不是普通APP的运行验收。

五首入口前缀/驻留及RX/TX条件预留仍为第7节数值，全部完整预算验证位仍false。新版release BoardContext::take普通链不再有旧264 B条件值：实际图在core::panicking::assert_failed调用OUTLINED_FUNCTION_0后缺少可匹配的不返回元数据，保留fallthrough_outside_symbol缺口，不把该路径成本置零或沿用旧根上界。源配置的拒绝/停机语义由源码与QEMU分别核查，开发提取器的未知不冒充硬件故障；该批不为消除未知继续扩展分析器。

F411两USART现在明确为原始优先级0、PRIGROUP=0，核心SysTick/PendSV目标字节在4位实现上均为0xF0。这里只补两已知IRQ的策略来源；全部已启用IRQ、可配置故障优先级、NMI/HardFault、嵌套FP保存、正常main驻留和运行高水位仍须纳入8 KiB MSP核算。QEMU寄存器检查和构建不能替代这些依据与F411测量。

## 10. 已检查策略下的条件嵌套边界

报告44新增完整中断策略的准备/提交复核，规则见[首任务第8节](FIRST_TASK_BOOT_v1.md#8-完整中断策略的准备与提交检查)。只有真实F411通过该策略、后续可信代码保持配置且没有未建模的调试/异常行为时，下表才约束可抢占层级；不是完整8 KiB MSP字节预算。

| 层级 | 此策略的异常/中断 | 抢占关系 |
|---|---|---|
| 可配置组15 | SysTick、PendSV | 同组不能相互抢占 |
| 可配置组0 | SVCall、MemManage、BusFault、UsageFault、USART1/2 | 可抢占组15；彼此同组不抢占；DebugMonitor禁用 |
| 固定-1 | HardFault | 可抢占可配置异常；不表示任意升级均可恢复 |
| 固定-2 | NMI | 高于HardFault；其故障可能进入lockup，不能假设存在通用诊断恢复链 |

因此条件顺序可为`Thread -> 组15 -> 组0 -> HardFault -> NMI`。这是两个可配置层和两个固定层的顺序约束，不是每一条组合都已支持/执行的断言，也不能用“4层乘一个最大函数帧”签收MSP。具体有效优先级和使能仍需F411回读；当前QEMU不能刺激DebugMonitor使能，保留实机待验收。

运行期Thread/PSP的硬件帧归PSP；首次启动SVC的调用者仍在Thread/MSP，不能套用该规则，另见第11节。进入Handler后的嵌套硬件帧、对齐、可选FP低寄存器帧/软件高寄存器保存、Rust调用链、PendSV临时压栈、可信启动驻留和故障诊断均需按活跃生命周期计入MSP。新检查要求STKALIGN=1，但不把所有现场直接视为固定基本帧。尚缺：普通main与三个worker完整链、逐Handler峰值和间接目标、真实嵌套/故障负载、F411启动及运行水位；`interrupt_nesting_verified/full_call_chain_verified/complete_budget_verified`继续false。分区、五栈、guard与业务容量均不扩大。

本批重新提取的layout release/debug分别为text113172/365608 B、Flash加载128868/381368 B、内核静态RAM27732/27848 B。18根明确保留新增完整策略准备及旧通用入口；首入口前缀/驻留和RX/TX条件预留仍为第7节数值，双profile原始字节/算术回执另存。图的未知项不消除，其他三worker/完整MSP仍未签收；索引取报告44，不复用旧ELF图冒充新路径成本。

## 11. 正常启动编排与阶段驻留

报告45的[生产编排](PROTECTED_APP_BOOT_v1.md#9-守卫下的生产启动编排)把实际BSP/core初始化拆成独立initialize，并编译保留包含真实五任务register的run。此前18个分别保留的函数不能证明完整调用者成本；现在新增这两个根共20个，仍不是已经启用的正常Reset/main。

| 当前ELF / 普通局部帧 | release (B) | debug (B) | 依据与限制 |
|---|---|---|---|
| protected_startup::run | 40 | 96 | 固定序言与图的local_upper一致；不包含被调链 |
| protected_startup::initialize | 40 | 48 | 不可内联的真实BL，成功返回后不驻留到register |
| run调用initialize时，两者局部合计 | 80 | 144 | 不含BSP、格式化、配置/内核初始化被调链或父调用者 |
| run调用register时，两者局部合计 | 696 | 1088 | register自身局部为656/992；不含镜像/预检/提交被调链或父调用者 |

`startup-frames.json`对两个profile的四个新包装序言作固定字节核对，结合已提取图检查局部数、调用点、initialize返回和成功路径注册后的调用。register局部沿用当前图模型，不宣称整个函数或工具模型获独立证明。上述合计仅是已知同时驻留的局部项，**不是启动上界/峰值或可接受余量**；不得将80与696等所有阶段直接叠加，也不能据此从8 KiB扣出“已验证剩余”。

令D为进入run前尚存的Reset/main等MSP开销，C为相应完整被调链，则初始化阶段须核算`D + run调用initialize时驻留 + initialize内部各调用点驻留 + C`；注册阶段改为`D + run调用register时驻留 + C(register)`，不再包含已返回的initialize帧。提交及首SVC继续保留run/内核/调度启动链，直到汇编显式重置MSP；D及这些C仍未闭合，已有unknown不填0。

首次SVC从特权Thread/MSP发出，硬件现场首先压在MSP上；boot.S还压8 B的r3/lr并调用bootstrap校验，**校验返回后**才重置MSP。当前实现不禁止启动代码FPCA=1，不能因五APP初始帧为基本帧就假定启动SVC必为32 B。按生产32 B现场描述，基本/扩展硬件分别32/104 B、最多4 B对齐，加汇编8 B，对应固定项44/116 B；这些还没有加Rust校验链、父帧或抢占。依据为[ST PM0214第2.3.7节](https://www.st.com/resource/en/programming_manual/pm0214-stm32-cortexm4-mcus-and-mpus-programming-manual-stmicroelectronics.pdf)及实际boot.S/context描述，不是新CPU测量。正常运行Thread/PSP的现场另归PSP，不与这个启动帧混账。

新layout release/debug为text113820/368296 B、Flash加载129516/384056 B、内核静态RAM27732/27848 B。五域数据、栈/guard和业务容量不变；入口/RX/TX条件值仍为第7节数值。全部完整预算/运行峰值标记继续false。下一步据新run根补BSP/格式化/原子操作/注册及首SVC链，再补运行期Handler/故障/嵌套与F411水位；新宿主顺序验证和仅链接不能代替这些依据。

同批`startup-gap-ledger.json`从当前图完整导出两profile/两启动根的未解PC、函数名、原因及责任范围：release initialize/run为6/13个可达缺口点，debug为13/25。各根可能重复到达同一缺口，不相加作为问题总数或完成率；全部保留unresolved/null，不赋成本0，也不是实际发现这些路径发生硬件损坏。真实普通Reset/main父帧另记缺项，不伪装为链接审计Reset；后续逐条以源码/具体指令/支持契约补依据。

## 12. 新编排 CPU 样本的预算边界

报告46以同一生产run/initialize接真实内核/异常，Q测试板8位优先级与设备I/O另有明确模型；新增正常/带pending及五失败参数，没有改生产src、布局或编译器输入。报告45的native ELF/20根/四包装局部及完整缺口只在完整输入/哈希复核后复用，不称重新构建或重新取得完整上界。

成功Q参数保留底部128 B测试哨兵和cached任务栈余量>64 words等原判据，失败参数检查未来arena/栈/guard的全部14336字未改。这些是对应短负载/观察代码的证据，不是MSP硬件guard、全栈水位测量、完整调用链/FP/嵌套峰值或F411性能；Q适配的BSP体积也不同于Nucleo HAL。所有完整预算/运行峰值标记继续false，不以这七个进程关闭W01或签收8 KiB。

## 13. 最终提交快照变更后的局部资源

报告47修改了生产startup及其纯谓词，报告45/46的原生哈希与包装帧不能自动沿用。新link-only release/debug分别为`runs/build/20261024_180533_5a55c0_f411-nucleo_release_mpu-layout/`和`20261024_180617_9fdae5_f411-nucleo_debug_mpu-layout/`；仍不执行普通APP、不允许烧录，不改64/8/56 KiB分区、五栈/guard或业务容量。

实际ELF序言中的run局部帧由40/96 B增到48/112 B，initialize仍40/48 B；注册局部仍656/992 B。初始化阶段两局部合计88/160 B、注册阶段两局部合计704/1104 B，均只是两层已知驻留，不是完整启动链或峰值。首次SVC仍需另计MSP硬件/汇编44/116 B固定项及Rust父帧/校验链，不能把这些互不完整的局部数直接当作8 KiB通过依据。

新text为113888/369096 B、Flash加载129584/384856 B、内核静态RAM27732/27848 B。20根及五entry/上下文/条件算术从新ELF重新核对；具体字节与来源归`runs/mpu-startup-commit-audit/20261024-v2/`的layout-receipts/startup-frames。RX/TX条件预留仍为release452/212 B、debug1848/1696 B，不提升header_binding/runtime_peak/full_chain/complete_budget标记。

新run/initialize根的未解调用按当前图逐点导出，release initialize/run为6/12点、debug为13/25点；全部仍unresolved/null，跨根重复不合并成完成率。新九种晚期失败发生在注册之后，只核对五初始化头/配置/pending保持，不能套用前期arena全部未改，也不能以短Q负载的底部哨兵签收完整MSP。实际普通Reset/main、被调链、运行期Handler/FP/故障嵌套及F411水位仍待验收。

## 14. 故障首记录与有界输出的资源账

报告48将最小故障现场放入固定内核RAM对象，不使用堆或业务池。新link-only release/debug为`runs/build/20261024_190703_8f8261_f411-nucleo_release_mpu-layout/`与`20261024_190746_8d1a95_f411-nucleo_debug_mpu-layout/`，两者都不可运行/烧录。新text114832/372748 B、Flash加载130528/388508 B、内核静态RAM27804/27928 B；总体RAM增量还受链接填充影响，不能把76 B对象直接等同于整个BSS差值。

实际ELF中的`fault::RECORD`分别位于0x20005794/0x2000588C，尺寸均76 B、在内核64 KiB的BSS内且不与arena/MSP相交；目标编译期断言及独立ELF读取共同核对19个原子字的总尺寸。复位会清除该BSS，不承诺故障后硬件复位仍保留记录。原v2五域描述、五业务状态/栈/guard及所有冻结容量不变。

新图仍20根，initialize/run局部40/48与48/112 B、两阶段已知驻留88/160与704/1104 B不变。故障Rust入口自身局部为240/544 B，普通被调链仍有5/8个可达缺口；这些是函数局部及缺口，不是完整MSP峰值。故障前线程硬件现场在PSP，Handler嵌套再用MSP，浮点/汇编与父链须分别入账。不可把4,194,304次状态读取上限当作时间/栈预算或正常运行时延达标。

当前`fault-receipts-v2.json`从同一ELF保存RAM对象、故障函数局部/调用/缺口；首版候选列表使用过宽名称片段将部分Default函数误列为诊断候选，原文件/脚本保留，尺寸断言未受影响；最终候选改为精确模块边界并保留明确故障根局部。此为具体ELF回执，不扩展通用分析器或给未知被调成本赋0。

六参数Q只观察捕获点MSP在8 KiB区间、底部128 B测试哨兵和对应故障流程。它不是全栈运行高水位、完整调用/嵌套上界或F411复验。RX/TX条件预留仍为release452/212 B、debug1848/1696 B，其余worker/Idle/main、SVC/IRQ/故障完整预算及运行水位继续待验收；所有完整预算/峰值标记保持false。

## 15. 真实IRQ嵌套的局部硬件账

报告49只改宿主/QEMU夹具和正式回执，生产src、普通链接/构建输入不变。报告48的native静态账、20根/局部/条件结果在核对完整输入及原始ELF/map后复用，不记新构建；完整预算及运行峰值标记仍false。

专用IRQ37实际抢占生产SysTick，按基本/扩展帧及0/4 B填充观察到MSP硬件增量32/36/104/108 B，返回后MSP相等。相同ELF的向量53指向强DefaultHandler，读取MSP/EXC_RETURN后先以8 B手工前缀保存r3/lr，再进入Rust观察器。硬件帧、8 B前缀、Rust观察器与被打断SysTick驻留父链必须分别入账，不能只相加前两项就签收8 KiB。

FP/basic两个任务分别使用104/32 B PSP硬件帧，运行期按selector再含0/4 B；首指令前的构造帧无尚未执行的填充调整。该区别来自真实pending尾链，而不是扩大合法范围。任务PendSV软件保存区仍须另计；PSP现场不累计为MSP开销。

测试State为360 B、Packet为120 B，五组寄存器模式和两个测试actor只进入专用Q固件，不增加生产APP资源账。底部128 B哨兵、捕获地址和64轮恢复不是全栈水位或峰值。实际F411的四位策略、USART被调链、NMI/HardFault/故障嵌套、正常main/worker完整链和运行测量仍缺。具体矩阵与限制见[IRQ基线](IRQ_CONTEXT_VALIDATION_v1.md)。

## 16. 首SVC校验链的具体ELF依据

范围仅为生产`SVCall -> __cortexos_validate_bootstrap -> startup::on_bootstrap_svc`的普通软件被调链。使用报告48的release/debug link-only ELF及其同源自动图，完整哈希固定于`runs/mpu-bootstrap-stack-audit/20261024-v1/bootstrap_chain.py`；不是新构建或可运行的普通APP。原自动图保留，人工依据不改通用提取器或全局预算标记。

### 16.1 五个具体缺口

| profile/函数 | 实际地址 | 人工核对内容 | 局部保存 |
|---|---|---|---|
| debug AtomicBool::swap | 0x0800AB58 | TBB在0x0800AB86，五表项04/23/44/65/88；所有Ordering臂均只有原地重试，无被调函数 | 8+72=80 B |
| debug AtomicU8::swap | 0x0800BB44 | TBB在0x0800BB62，同五表项；无其他SP写入或被调函数 | 8+68=76 B |
| debug atomic_load u8实例 | 0x0800ADF4 | TBB在0x0800AE1C，表项04/09/23/2A/44；合法读与两个错误Ordering的panic调用全部计入 | 8+80=88 B，另计实际panic链 |
| release assert_failed两个实例 | 0x080013B4/0x080013BC | 各8字节体为push/mov/BL；BL指向真实OUTLINED_FUNCTION_0，再到assert_failed_inner、panic_fmt、panic-halt自循环 | 各8 B，另计全部实际被调链 |

合法Ordering枚举范围为五个判别值；不对伪造无效Rust枚举作承诺。表内全部合法分支均审查，不按本次调用的单一常量裁掉其他分支。LDREX/STREX重试不增加本函数栈，但此结论不保证重试次数或WCET。release的不返回依据为具体线性指令及最终叶自循环，不是给相似符号统一添加noreturn。五处以外的未解点仍保持未知。

### 16.2 子链上界与分账

| profile | 核对函数数 | 校验普通软件链上界 | 含基本硬件帧的首SVC增量 | 含扩展硬件帧的首SVC增量 |
|---|---|---|---|---|
| release | 11 | 56 B | 32+4+8+56=100 B | 104+4+8+56=172 B |
| debug | 31 | 428 B | 32+4+8+428=472 B | 104+4+8+428=544 B |

按`max(局部保存, 调用点仍驻留字节+被调链上界)`逐边合成，而非把全部函数帧相加。release保守路径经过失败断言；debug保守路径经过on_bootstrap_svc、read/read_volatile及其调试前置检查、panic_nounwind_fmt和panic-halt，包含40+168+16+16+24+104+48+12=428 B。因此不是仅证明正常分支，也不是实测最大值；已知常量地址不会触发的前置检查分支仍保守计入。

同一ELF核对SVC实际分派、8 B push/pop与BL目标、唯一C调用及其后的MSP复位；硬件帧尺寸取同ELF的上下文描述。任务的初始软件/硬件现场在未来PSP地址，恢复S16-S31不在MSP额外压入64 B，不重复累加到上表。

### 16.3 适用限制

上表是相对于被中断启动Thread当前MSP的**局部增量**。Reset/main、run、scheduler::start_prepared等尚驻留的父链必须另算；初始化器此前已返回的帧不能重复叠加。较高异常/NMI/HardFault/故障路径及复位后其他阶段的峰值另列，不能把100/172或472/544 B当8 KiB总预算。未来重编译、配置、panic实现或LTO变化必须重新核对，不能迁移固定地址/数字。

审查脚本只接受这两个固定ELF/自动图，五处具体指令合同外的未知边、递归、空成本或不匹配均拒绝。30项开发控制与14条记录的检查/反汇编命令另记，不属于新宿主/CPU执行；原生/宿主/QEMU及调度仅在完整输入和原始产物核对后复用。独立签收复核仍待安排，原始自动图与`complete_budget_verified/runtime_peak_verified`继续false。执行证据归[报告50](MPU_NATIVE_VALIDATION.md#50-首-svc-校验链的具体资源依据-2026-10-24)。

## 17. 启动提交父链与阶段合成

报告51沿同一固定native ELF的`kernel::start_prepared`向下审查，再以实际BL合成run的驻留帧。只覆盖**完成初始化和注册之后**的提交阶段；普通main仍受守卫限制，link-only不可运行/烧录，不以本节声称正常APP已启动。

### 17.1 具体缺口与普通链

debug原图七个缺口中，0x0800ADF4的u8原子读沿用第16节；新增核对如下六处。所有原子TBB均枚举五个合法Ordering臂，不按单次调用常量裁掉错误分支。

| 函数/地址 | TBB或终点 | 具体依据 |
|---|---|---|
| u32原子读0x0800AD30 | TBB0x0800AD58 | 表04/08/22/28/42，局部88 B，另计两个panic调用 |
| usize原子读0x0800AEC0 | TBB0x0800AEE8 | 同上，局部88 B及两个panic调用 |
| usize原子写0x0800AF84 | TBB0x0800AFB0 | 表04/08/0E/28/42，局部88 B，两个错误Ordering的panic均计入 |
| u8原子写0x0800B04C | TBB0x0800B07C | 同上，局部88 B及两个panic调用 |
| AtomicU32::fetch_and 0x0800BFFC | TBB0x0800C016 | 表04/21/40/5F/80，局部80 B，各重试臂无新SP写入/调用 |
| scheduler::start_prepared 0x080394EC | 终末BL0x080395F4 | 固定144 B，全部调用点核对；真实目标__start_first_task为8字节ldr/str/svc0/自循环，不返回或写SP |

release原普通链已有完整自动依据，本批重新核对；debug只为上述七个具体缺口增加局部人工依据，不改原图或通用分析器。`kernel::start_prepared`普通软件上界release256 B/debug1120 B，分别覆盖25/178函数，包括panic/调试检查，保留实际BKPT和SVC两个异常点。该数字不包含BKPT诱发故障、异步IRQ/更高异常的处理成本。

### 17.2 首SVC驻留与最大值

| 从run入口计的量 | release | debug |
|---|---|---|
| run驻留 | 48 B | 112 B |
| kernel包装驻留 | 8 B | 8 B |
| scheduler提交驻留 | 56 B | 144 B |
| 到SVC时父帧合计 | 112 B | 264 B |
| 首SVC基本现场阶段 | 112+100=212 B | 264+472=736 B |
| 首SVC扩展现场阶段 | 112+172=284 B | 264+544=808 B |
| 提交普通路径阶段 | 48+256=304 B | 112+1120=1232 B |
| 两类阶段取最大值 | 304 B | 1232 B |

三个父函数均核对实际序言、所有调用点的恒定驻留量及无额外SP写入，三个父子关系均对应真实BL。__start_first_task本身不压MSP；第16节首SVC子链另计硬件帧/对齐/8 B汇编前缀，不能以软件根的自动上界替代该异常交接。

debug普通保守路径经过arm、临界区、最终提交/中断策略检查、IRQ列表及范围校验：沿最深路径的驻留为8+144+56+40+72+168+216+80+192+16+104，再加末端局部24 B，共1120 B。release保守路径为arm/策略检查的错误分支，合成256 B；两者均不是测得峰值或时间上界。

### 17.3 生命周期与剩余缺口

initialize和register已在调用start_prepared之前返回，不能将它们的全帧与上表直接相加。成功首SVC在校验返回/释放汇编前缀后将MSP复位为向量初始值，然后安装PSP/CONTROL，最后解除BASEPRI；已挂起的SysTick/PendSV在此后的交接不再与旧run/kernel/scheduler父帧同时驻留。内存中旧内容残留不表示帧仍活跃。MSP复位之前允许的外部IRQ及NMI/HardFault成本仍须另算，失败停机不套用成功复位路径。

全启动预算还缺实际Reset/main父链、初始化/注册完整被调链和这些阶段的异常嵌套；运行期SVC/完成交付/IRQ/故障、五任务/Idle PSP及F411水位另验。不能据304/1232 B推算总MSP余量或签收8 KiB。既有ELF、全局自动图/预算标记不改，当前证据为`runs/mpu-start-parent-audit/20261024-v1/`的final回执、41项控制及18条检查/反汇编命令；无新固件构建或CPU执行，详见[报告51](MPU_NATIVE_VALIDATION.md#51-启动提交父链与首-svc-阶段合成-2026-10-24)。

## 18. 五镜像注册普通链与健康安装深度

本批沿真实`protected_boot::register`普通链补具体依据，并实际调整生产启动事务的调用深度。只接受固定ELF/自动图、正常无trace hook绑定和静态五镜像初始化器，不给未知回调指定零成本；Q观察器、Bench和probe有各自可信hook，不能套用本证书。

| 阶段 | release注册根 / 含run | debug注册根 / 含run |
|---|---|---|
| 报告51原输入 | 2712 / 2760 B | 7644 / 7756 B |
| 第一版仅外移预采样 | 2712 / 2760 B | 7444 / 7556 B |
| 最终版预采样与健康安装均脱离策略安装帧 | 2712 / 2760 B | 7044 / 7156 B |

最初最深路径进入策略安装闭包、健康安装和栈扫描；第一版最深路径转向watchdog HAL初始化，故仅减少200 B。最终二者均在`commit_services`返回后/调用前完成，仍在同一外层PRIMASK事务中，debug总计减少600 B。最终最深保守路径转向通道配置校验/迭代器溢出panic，包含750个普通函数；release覆盖37个函数，其保守根上界不变。7756 B接近8 KiB不表示已观察到溢出，7156 B也不是可以签收的总峰值。

新增具体指令合同包括有限初始化器间接调用、原子TBB、Operation.kind/trace_counter的纯表分派。debug核对五个构造器实际保存的五个函数指针和初始化器ABI；release核对合并初始化器指针拆成字节/半字写入五个镜像，不能只看符号名猜调用目标。正常TRACE_HOOK为私有BSS零值、setter不保留且初始化明确清零，实际guard使未知回调不可达；此绑定失效即拒绝。原自动图保持未知边，未修改通用分析器。

新native link-only release为`runs/build/20261024_213821_84b72d_f411-nucleo_release_mpu-layout/`，debug为`20261024_213902_3d07c1_f411-nucleo_debug_mpu-layout/`。text分别114796/372724 B、Flash130492/388484 B、内核静态RAM27804/27928 B，64/8/56 KiB分区及五栈/guard/容量不变，仍不可运行/烧录。既有首SVC和提交阶段检查在新ELF重新核对，不直接继承旧地址；结果仍56/428 B、304/1232 B。

归档包为`runs/mpu-registration-stack-audit/20261024-v2/`，before/after各30项开发控制、实际重定位清单及逐函数合成回执；第一版和IRQ夹具误报另存不可变证据，不删除旧失败。完整Reset/main和initialize链、阶段异常嵌套、运行期Handler、五任务/Idle PSP和F411水位仍缺；完整预算/峰值/硬件验证标记继续false。执行结果归[报告52](MPU_NATIVE_VALIDATION.md#52-注册调用链与启动健康安装深度-2026-10-24)，W01未关闭。

## 19. 初始化普通链与实际Reset前缀

原initialize图在通用core::fmt::write保留五个未知回调，debug另有原子/枚举表缺口；原样本仍由报告52固定哈希保存。本批为保护配置引入固定容量横幅，保持原字段与编码而消除该初始化路径的通用回调。最多九字节ASCII reset标签、五个八位十六进制数和一个u32十进制时钟，最大135 B文本放入160 B载荷数组。160 B不是结构体/返回值/所有副本或MSP总开销，实际成本以下表的ELF为准。

| 当前普通软件量 | release | debug |
|---|---|---|
| initialize根 / 已核对函数 | 500 B / 36 | 4328 B / 761 |
| 含run驻留的初始化阶段 | 48+500=548 B | 112+4328=4440 B |
| BoardContext::take根 | 264 B | 4280 B |
| emit_boot_banner根 | 460 B | 1636 B |
| 重新核对注册阶段 / 提交阶段 | 2760 / 304 B | 7156 / 1232 B |

新native link-only release为`runs/build/20261024_222143_ebcaa9_f411-nucleo_release_mpu-layout/`，debug为`20261024_222225_9283b4_f411-nucleo_debug_mpu-layout/`。text115652/374764 B、Flash131348/390524 B、内核静态RAM27804/27928 B；Flash相对报告52增加856/2040 B。64/8/56 KiB、五域/栈/guard及业务容量不改，仍不可运行/烧录。

具体debug合同枚举ResetReason八臂（24 B）、DMA四臂全部15调用（144 B局部）及stopbits四臂全部8调用（72 B局部），检查实际表字节、合法落点、所有SP写入和成对释放。范围迭代器48 B普通帧的末端0xDEFE是UDF，Capstone MCLASS称trap；保留前置检查调用及硬件异常点，UsageFault处理成本未计入普通链。原子依据与首SVC/提交/注册合同在新ELF重新核对；不改原图或通用分析器，不裁掉错误/panic/调试分支。

release初始化保守路径经40 B初始化帧、376 B横幅帧及84 B memcpy，合计500 B；debug最深路径经BoardContext::take、HAL RCC/I2S PLL候选搜索及迭代器，合计4328 B，即便当前时钟配置不需要所有候选也保守计入。不表示运行时间或实测峰值。

Reset向量初始MSP为0x20020000，实际Reset自身无SP写入，默认pre-init是8 B的push/mov/pop，返回后不再驻留；调用当前main前的普通软件峰值8 B。当前main包装又有8 B驻留，真实目标仍是link-only halt，不能把这8 B包装外推为普通APP父链。

初始化、注册与提交相继返回，不能相加为总MSP。对整个run的合成仍拒绝：release prepare_checked两处BASEPRI写入被自动图保守标为stack_bank_or_control_write；debug set_mask同类缺口，atomic_compare_exchange的表分派另未解。具体函数/PC/原因在`runs/mpu-initialize-stack-audit/20261024-v1/run-gaps.json`，run上界仍null，不以2760/7156 B宣称整个启动通过。正常main、这些准备缺口、允许的IRQ/NMI/故障嵌套、运行期Handler、五任务/Idle PSP及F411水位仍缺。完整预算/运行峰值/硬件标记继续false，执行及检查器失败归[报告53](MPU_NATIVE_VALIDATION.md#53-初始化普通链与固定容量启动横幅-2026-10-24)。

## 20. 整个run普通软件链与准备阶段

报告54在报告53同一固定native release/debug ELF和三个固定子链回执上继续审查，不修改原图或运行源。原run-gaps/null样本仍保留；本节证书限正常无trace hook、静态五镜像、普通软件调用和既有首SVC阶段，不外推其他编译/LTO/配置、Q可信观察器或Bench。

| 新增具体范围 | 实际帧/指令依据 | 补充调用与普通链 |
|---|---|---|
| release prepare_checked 0x08012246 | 20 B push+16 B宽push+20 B局部=56 B；两套完整释放；0x0801239A/23B0确切字节只写BASEPRI | 原5调用补成10；普通子链184 B |
| debug set_mask 0x08036DDE | 8+8=16 B；0x08036DEA确切字节只写BASEPRI，不写CONTROL/MSP/PSP | 原图停止后未记的dsb/isb两调用全部计入 |
| debug u8 compare-exchange 0x0800B840 | 16 B push+120 B局部=136 B；TBB0x0800B888表04/13/25/37/49/00；成对释放 | 25种Ordering组合，15段LDREXB/STREXB重试；两个非法失败序panic，136+36=172 B |

BASEPRI改变异常屏蔽而不选择SP银行，并不表示可以忽略异常嵌套。具体审查核对所有SP写入、普通分支落点、原调用子集与新增BL目标；尤其不能只删除bank/control gap然后沿用不完整的调用表。同名atomic_compare_exchange有多个单态化，只有确切地址/大小/表与字节型独占指令相符的u8实例纳入，不能用objdump首个同名实例代替。

所有五个成功序臂逐一核对失败序0/2/4分支，失败序1/3进入两个错误出口；全部25组合均保守计入。重试可反复执行但没有新SP保存或调用，证明的是空间而不是迭代次数/WCET。末端panic_fmt实际直达panic-halt叶自循环；24+12=36 B普通帧计入，不靠名称推断不返回。合法Rust枚举外的非法位模式不由本合同保证。

| 从run入口计 | release | debug |
|---|---|---|
| 整个普通软件根 / 覆盖函数 | 2760 B / 67 | 7156 B / 1492 |
| 准备prepare_checked子链，不含run驻留 | 184 B | 1000 B |
| 首SVC基本 / 扩展阶段 | 212 / 284 B | 736 / 808 B |
| 普通run与首SVC阶段取最大 | 2760 B | 7156 B |

整个run现包含此前未能合成的准备/MPU初始化及普通错误/panic分支；上界仍由注册阶段主导，所以数值不增。不能据数值相同反称报告53已证明整个run，也不能把initialize、register或返回的pre-init帧叠加。首SVC成功后复位MSP的生命周期仍按第17节；BKPT/UDF及失败/更高异常处理开销另验。

新依据为`runs/mpu-run-stack-audit/20261024-v1/`的run-final.json、35项控制和精确指令范围；按调用点驻留逐边独立复算。未重编译，Flash/RAM、20根与全局自动图标记保持报告53范围；只新增whole_run_ordinary_chain_verified，不把complete_budget_verified/runtime_peak_verified或interrupt_nesting_verified改true。真实普通main父链、阶段内允许的IRQ/NMI/故障、运行期Handler、五任务/Idle PSP与F411水位仍是8 KiB及整体交付的阻断项，执行与复用依据见[报告54](MPU_NATIVE_VALIDATION.md#54-整个run普通软件链与准备阶段依据-2026-10-24)。

## 21. 普通IRQ链与PendSV分账

沿用报告53的固定native link-only ELF和报告54的普通run依据；不改运行代码、原自动图或通用分析器。适用范围仍为正常无trace hook/静态镜像，具体变体不能外推任意输入ELF、Q观察器或Bench。

| 普通软件根 | release上界 / 函数 | debug上界 / 函数 |
|---|---|---|
| SysTick | 280 B / 24 | 1460 B / 282 |
| USART1 | 540 B / 38 | 1792 B / 506 |
| USART2 | 540 B / 38 | 1792 B / 506 |
| __cortexos_switch_context | 136 B / 15 | 764 B / 152 |

新依据覆盖六个具体TBB函数：release deliver/uart attempt帧56/144 B，完整调用5/24个；debug对应216/320 B、10/17个，另有WaitTable::finish 216 B/18调用及内核回复转换闭包40 B/10调用。后者为内核固定实现，不是用户闭包。枚举四合法判别值、表字节和落点、全部SP写入、各调用点驻留与所有返回均按实际指令核对。控制流同时保守考虑条件分支，不允许循环增长SP；不是只去掉gap。

release UART在0x0800DAC2/0x0800DAD8的BLEQ均是实际条件调用，必须计入。release deliver在0x0800EBDC已完整释放56 B后尾跳unblock_impl，父驻留为0；不能再加56 B。新增可达断言包装也验证8 B帧及实际不返回panic链。地址/表/逐指令深度、各根完整成本和独立递推归`runs/mpu-handler-stack-audit/20261024-v1/handler-final.json`。

实际PendSV共21指令/76 B，MSP仅push/pop r3,lr的8 B，故其软件链为144/772 B。R0取自PSP，R4-R11、CONTROL/EXC_RETURN及条件S16-S31保存写任务PSP，不算MSP。基本/扩展PSP软件40/104 B，连同硬件32/104 B及最多4 B对齐为76/212 B，32 B guard另计；这些只是现场保存，不是任务完整调用链或FP运行峰值。

F411生产策略要求四实现位、PRIGROUP=0，SysTick/PendSV均0xF0，UART1/2和SVC均0。两个低优先级同级不互抢，两个UART亦同级；高UART可在未被PRIMASK屏蔽的低级Handler中抢占。依据是固定策略源码与成功校验契约，尚无当次F411寄存器实测；Q八位的0xFE/0xFF不能直接替代。

| 局部MSP贡献，非全局预算 | release | debug |
|---|---|---|
| SysTick被高UART抢占 | 280+108+540=928 B | 1460+108+1792=3360 B |
| PendSV被高UART抢占 | 144+108+540=792 B | 772+108+1792=2672 B |
| 整个run与UART未分窗口的粗叠 | 2760+108+540=3408 B | 7156+108+1792=9056 B |

前两行限已建立有效PSP后的正常处理器，线程首次异常硬件帧在PSP，不计MSP；Handler被抢占才增加最多108 B硬件帧。不覆盖启动线程驻留、SVC、故障/NMI/HardFault与BKPT/UDF处理，不能据此签收全局嵌套。

第三行debug超过8192 B，是尚未按可中断窗口收紧的保守粗界，不是观察到栈越界，也未证明两个峰值可同时驻留。注册深层在PRIMASK事务内，下一批必须结合逐阶段屏蔽状态、实际正常main父链及允许异常计算；不能扩大8 KiB、删除guard、缩减容量或把9056 B当PASS。whole_boot_interruptible_bound_verified、complete_budget_verified、interrupt_nesting_verified、runtime_peak_verified均false。

83项开发控制最终通过，覆盖未知/空成本/新gap/递归、表/分配/释放/新SP、条件BL丢失、尾调用错误驻留、PendSV向量/PSP银行/FP/前缀/被调目标变化。两版链拒绝和控制生成器失败原样保留。报告53的H/Q/native/兼容/调度仅完整哈希复核后复用，无新CPU/构建/硬件执行；完整PSP、SVC/故障、普通配置及F411水位仍待验收，详见[报告55](MPU_NATIVE_VALIDATION.md#55-普通irq链与pendsv分账-2026-10-24)。

## 22. 启动可中断窗口与常量权限构造器

本节先核对报告55旧debug固定ELF，随后引入新生产输入；两个证据范围分开，不把旧绝对地址用于新ELF。旧具体窗口依据位于`runs/mpu-startup-window-audit/20261024-v1/`，当前常量初始化、构建与执行归`runs/mpu-policy-init-audit/20261025-v1/`。

### 22.1 旧ELF的PRIMASK窗口

外层free为0x08041414，局部24 B，0x08041428调用disable、0x08041436进入0x08026174注册体。检查实际PRIMASK读取、保存槽、重新加载、is_active与CBNZ恢复菱形，以及全部调用/分支。19个嵌套free入口PRIMASK已为1，读取转换为Masked判别值1；is_active与Flash中Active=0比较得到false，跳过enable。对646个可达函数做保守半字扫描，连表数据也不省略，拒绝潜在CPSIE以及PRIMASK/FAULTMASK/CONTROL/MSP/PSP写入；未知callee/成本/gap拒绝。

由此仅排除已证实始终屏蔽的那个注册体调用，保留外层free的24 B、祖先驻留及其他全部普通调用成本。此证明依赖可信ABI/内核内存正确性和既有正常NoHook绑定，排除NMI/故障硬件处理；它不是通用屏蔽分析器或完整形式化证明。

| 旧固定debug范围 | 字节 / 结论 |
|---|---|
| 整个run普通软件 | 7156 B，原证书不变 |
| 仅排除已屏蔽注册体后的UART可中断普通run | 6700 B，保守计入其余临界区 |
| 加一次108 B硬件现场及1792 B UART链 | 8600 B，仍超过8192 B |
| 原未分窗口粗叠 | 9056 B，保留，不是实测溢出 |

最深可中断路径为run112、register992、publish408、commit1296、Manifest::policy48、policy2592、PolicyBuilder::new1168和memcpy84 B，共6700 B。原最深屏蔽注册体被排除后，不代表所有深层构造都在临界区内；不能把8600 B当8 KiB通过。

32项开发正负控制通过，覆盖保存槽、恢复极性/目标、disable丢失、绕过菱形、旧驻留错误、潜在CPSIE/MSR、未知/空成本/gap/递归及辅助函数/Active常量变异。第一版只接受is_active紧邻前的LDR，未识别非unit返回值的中间非r0存储，原拒绝及脚本保留；修正为验证调用前最后一次r0写入仍是原保存槽加载，并加强完整恢复菱形，不放宽掩码要求。

### 22.2 当前常量初始化

生产policy函数采用局部`const { ServicePolicyBuilder::new() }`；原对象定义、逐任务授权、错误返回和原子发布不改。没有新共享可写状态、堆、unsafe、额外关中断或冻结容量变化。新debug实际以memcpy从只读Flash复制528 B全零值，原运行时new局部1168 B不再进入该调用链；所有其他被调目标/次数保留，调用者自身局部仍2592 B。release此前已折叠new，局部568 B不变。

| 新native link-only | Text | Flash载荷 | 内核静态RAM |
|---|---|---|---|
| release `20261025_000436_dd3c5a_f411-nucleo_release_mpu-layout` | 115484 B | 131180 B | 27804 B |
| debug `20261025_000519_6e8cb8_f411-nucleo_debug_mpu-layout` | 374980 B | 390740 B | 27928 B |

相对旧输入release Flash减少168 B，debug增加216 B；不扩大64/8/56 KiB分区，五arena/栈/guard/业务容量不变，仍不可运行/烧录。新policy指令和528 B常量已经具体核对，但旧完整run/IRQ/窗口合同尚未在新ELF重定位。不能从8600直接减1168作为新界，不能因构造器消失而签收总预算；新的最深路径可能改变。

新ELF单独重验policy普通根，release652 B/4函数、debug3012 B/69函数；重新核对当前Operation::kind表字节、27个合法判别值、全部SP写入与返回，不把旧地址当新依据。debug原3844 B减少832 B，因最深被调转为420 B的数组迭代器构造，不是直接减少整个1168 B局部帧。13项当前policy开发正负控制通过，逐函数成本另存policy-chain-final.json；该子链结果不是完整启动预算。

当前current_run_certificate_relocated、current_irq_certificate_relocated、current_window_certificate_relocated及complete_budget_verified/runtime_peak_verified/interrupt_nesting_verified均false。先重定位并重新验证其余具体合同、再重算窗口；普通main、SVC/故障/NMI、五任务/Idle完整PSP及F411仍待验收。当前执行与检查器失败归[报告56](MPU_NATIVE_VALIDATION.md#56-启动窗口与常量权限构造器-2026-10-25)。

## 23. 当前ELF的普通链与UART启动窗口

报告57沿用第22节两份当前native link-only ELF，重新执行具体合同，而不是把旧成本表搬到新地址。源码/固件/图、表字节、SP写入/释放、全部调用、有限初始化器和正常NoHook绑定均重新核对；原自动20根图及全局未知标记不改。

### 23.1 具体合同的重核

`runs/mpu-relocated-stack-audit/20261025-v1/`保存14个按profile隔离的模块、216条常量记录和两份完整回执。159条函数引用按精确mangled身份和字节偏移映射；一个Active=0只读字节及其MOVW/MOVT引用重新核对；56个release模块中的非活动debug常量不执行。抽取的原合同主体仅作这些字面地址变换，分支、帧、调用和拒绝逻辑不改，模块不作为跨profile通用库使用。

首次SVC向量槽11必须指向实际Thumb SVCall入口，SVCall与SVCall_Handler别名需一致；两个profile正样本和篡改向量拒绝均有证据。首SVC校验/提交父链、初始化/注册、BASEPRI和u8 compare-exchange全部重新执行，包含原25种Ordering组合、15段独占重试和10种非法失败序组合。

| 当前ELF普通量，从run入口或标明子根计 | release | debug |
|---|---|---|
| 整个run普通根 / 函数 | 2760 B / 67 | 7156 B / 1490 |
| 首SVC基本 / 扩展阶段 | 212 / 284 B | 736 / 808 B |
| run与首SVC阶段取最大 | 2760 B | 7156 B |
| 初始化子根 / 含run驻留 | 500 / 548 B | 4328 / 4440 B |
| 注册子根 / 含run驻留 | 2712 / 2760 B | 7044 / 7156 B |
| SysTick普通根 | 280 B | 1460 B |
| USART1、USART2各自普通根 | 540 B | 1792 B |
| 切换C根 / 含PendSV MSP前缀 | 136 / 144 B | 764 / 772 B |

六个Handler表函数的完整调用、release两个条件BL及恢复后零驻留尾调用仍核对；PendSV的8 B MSP前缀与写向R0所指PSP的现场分开。基本/扩展PSP上下文76/212 B含硬件与最大对齐，不代表完整任务调用栈，guard仍另计。

### 23.2 当前UART窗口

F411四实现位/PRIGROUP=0，UART1/2及SVC为0，SysTick/PendSV均0xF0；同级不互相抢占。当前策略源码哈希与成功校验契约不变，仍未实测当次F411寄存器。debug当前外层free及19个嵌套free保持已有PRIMASK，646个注册体函数不清掩码或改栈银行；排除该调用时仍保留外层24 B和祖先帧。

| 当前部分MSP贡献 | release | debug |
|---|---|---|
| SysTick被高UART抢占 | 928 B | 3360 B |
| PendSV被高UART抢占 | 792 B | 2672 B |
| 普通run加UART，未按屏蔽细分 | 3408 B | 9056 B |
| debug UART可中断普通run | 未细分，保留上述保守界 | 5868 B |
| debug窗口加108 B现场及1792 B UART | 未细分 | 7768 B |
| 普通run与UART启动部分取最大 | 3408 B | 7768 B |

debug的新最深可中断链为run112、register992、publish408、commit1296、Manifest::policy48、policy2592、数组迭代器构造336、memcpy84 B，合计5868 B。再加108+1792得到7768 B；这由当前逐调用成本计算，不是把旧8600直接减一个构造器帧。普通run7156 B和首SVC阶段不超过该部分界。

以上从run入口计，未包含真实正常main父链、其他早期/异步异常及运行期SVC/故障/NMI。8192与7768的差额不是全局系统可用余量；不能以UART窗口低于8 KiB关闭完整MSP、PSP或峰值。旧9056/8600 B样本保留，当前证明不改写当时结果，也不是新的溢出/水位或WCET测量。

95项开发正负控制通过，涵盖五个普通根的未知/空成本/gap/递归、首SVC向量、六表/帧/新SP/调用驻留、条件BL、PendSV向量/银行/FP/前缀/目标、BASEPRI/屏障以及注册掩码恢复/Active常量。current_run_certificate_relocated/current_irq_certificate_relocated/current_window_certificate_relocated为true，最后一项仅指上述debug UART窗口重核；complete_budget_verified/runtime_peak_verified/interrupt_nesting_verified仍false。未执行新H/Q/构建或硬件操作，复用范围见[报告57](MPU_NATIVE_VALIDATION.md#57-当前elf的普通链与uart启动窗口-2026-10-25)。

## 24. 运行期SVC与实际异常入口

固定ELF沿用第23节的release/debug配对，仅增加具体指令依据，不修改运行源、原自动图、内存布局或容量。完整清单、原始字节、表及调用/SP证据归`runs/mpu-runtime-handler-audit/20261025-v1/`。运行期普通软件量如下，不能外推真实正常main或全局MSP峰值。

| 运行期软件根 / 限定贡献 | release | debug |
|---|---|---|
| `__cortexos_syscall`普通链 / 覆盖函数 | 1412 B / 87 | 5040 B / 1136 |
| 实际SVC PSP尾跳的MSP软件前缀 | 0 B | 0 B |
| 四故障汇编前缀的MSP软件分配 | 0 B | 0 B |
| 实际NMI默认停机体 | 8 B | 8 B |
| SVC普通链 + 一次最大NMI现场/软件 | 1528 B | 5156 B |
| 从run入口计的普通/UART + 一次最大NMI现场/软件 | 3524 B | 7884 B |
| 故障Rust及输出普通链 | 未知 / null | 未知 / null |

### 24.1 具体调用与表依据

八个函数九处TBB/TBH按ELF真实`$d`/`$t`映射、精确表字节/索引前缀和源码类型绑定复核。表覆盖请求解码、原生系统调用分派、RPC接受、版本化内核分派及两个错误转换。合法Operation为1-29/240；release解码索引0-28/239，debug包装索引0及17-45。原生入口在前置检查拒绝240，不表示可以从通用解码表删除239。错误和Result表的填充字节不是额外合法枚举。

release解码原0个调用恢复为5个，原生入口16恢复为43个，RPC接受14恢复为17个；debug分派20恢复为58个，解码3恢复为107个，权限表无调用，两个错误转换各补1个。原有目标/调用点驻留/尾跳逐项保持，完整CFG逐指令核对SP深度、恢复出口与所有条件调用；未知SP/间接目标、冲突深度、递归或残留gap直接拒绝，不以局部帧覆盖整个链。

不返回证明来自实际终点/被调CFG，无ABI返回才停止普通fallthrough；被调链成本仍保留。release合法失败分支的slice_index_fail调用后是UDF，不能将该落空误判为合法ProbeScalar到trap，更不能删除合法索引来通过。普通终点的BKPT/UDF硬件处理仍另计。release最深经send_inner/pump/copy_packet/memcpy，debug经分派/log_submit/publish/pump/等待者选择及比较器，独立逐函数递推分别得到1412/5040 B。

### 24.2 栈银行与异常范围

实际SVCall槽11的PSP分支为`mrs r0,psp; mov r1,lr; b.w __cortexos_syscall`，无软件MSP分配，也没有启动分支的MSP复位。受保护调用任务的32/104 B硬件帧及对齐属于PSP，不再计入MSP；PSP完整任务链尚未签收。SVC普通链与首SVC启动阶段是不同证书，不能互换。

HardFault/MemManage/BusFault/UsageFault实际向量选择传入MSP或PSP帧指针后尾跳同一Rust故障入口，六条汇编自身不分配栈，但没有切换应急MSP。因此故障发生时的所有驻留父帧、硬件现场和Rust/输出链必须合成，不能把0 B前缀解释为整个故障成本为0。

NMI槽2实际指向DefaultHandler_：push保存8 B，随后无调用的自循环；不生成新的首故障RAM记录、不喂狗，也不承诺恢复或已执行CPU NMI刺激。一次抢占Handler最多再叠108 B硬件现场和8 B软件。上表只加入这一次NMI；F411四位策略下SVC/UART同优先级0不相互抢占，NMI不自嵌套，SysTick/PendSV同0xF0。故障升级、故障中NMI及正常main父链未纳入，不以7884 B签收8192 B或称其差额为可用余量。

### 24.3 明确未解项

故障`core::fmt::write`在两profile各有五个未知间接调用；debug另有0x0800B3E8处compare-exchange的0x0800B426表分派，不能复用此前另一处u8实例的合同。故障普通上界仍null。先对固定故障输出和原子实例建立有限目标绑定，或以保持既有诊断字段/传输上界的有界编码替换通用格式化，再重新构建/回归；如果真实合成仍超预算，修正实现/异常栈策略而非扩大8 KiB、删guard或缩业务容量。当前未知既不证明安全，也不证明实测溢出。

69项开发正负控制通过，覆盖未知根/成本/gap/递归、表/索引/分配/新SP/原调用、实际向量/PSP/尾跳、错误枚举及不返回终点。清单读取和落空检查的原失败、debug负向控制错误预期均保留。全部H/Q/native/调度/兼容只在完整输入及原始产物核对后复用报告56，不计新CPU执行；细节见[报告58](MPU_NATIVE_VALIDATION.md#58-运行期svc与实际异常入口-2026-10-25)。runtime_svc_ordinary_verified/exception_entry_bindings_verified/nmi_ordinary_prefix_verified为true，fault_ordinary_verified及完整预算/峰值/全嵌套/普通APP/硬件仍false，只有N01关闭，W01未签收。

## 25. 固定故障文本与新ELF故障链

第24节的通用格式化缺口以生产固定编码消除，不是给未知回调填零。[fault_text](../../src/task/fault_text.rs)只接受已捕获Record和可信权限描述，静态分派到独立FaultWriter；字段/Some/None/完整域描述与十进制/紧凑小写十六进制/CRLF保持。无堆、整行缓存、用户闭包或新增unsafe；20/8 B数值数组不是整条故障链成本。UART状态读取仍共用4,194,304次预算，首失败停止，不重置预算或改变正常UART/日志策略。

| 新native link-only | Text | Flash载荷 | 内核静态RAM |
|---|---|---|---|
| release `runs/build/20261025_015042_c82bc3_f411-nucleo_release_mpu-layout/` | 121608 B | 137304 B | 27804 B |
| debug `runs/build/20261025_015128_d67da7_f411-nucleo_debug_mpu-layout/` | 375336 B | 391096 B | 27928 B |

相对报告56/58固定ELF，Flash为+6124/+356 B，内核静态RAM不变；64/8/56 KiB、五arena/栈/guard和冻结业务容量不变。layout仍不可运行/烧录，不能将这两个仅链接镜像当作普通保护APP。

### 25.1 完整普通故障根

| 当前`__cortexos_memory_fault` | release | debug |
|---|---|---|
| C入口局部帧 | 80 B | 400 B |
| 普通调用链上界 | 148 B | 1364 B |
| 完整覆盖函数 | 13 | 133 |
| 可达通用格式化器/未知间接调用 | 0 / 0 | 0 / 0 |

release原自动图即可闭合本根；debug初始仍有AtomicU32 load/store/compare-exchange三个表缺口，先保留null回执，再逐函数核对实际TBB、`$d`/`$t`数据边界、五种Ordering索引、完整SP控制流与所有调用。局部帧88/88/152 B，比较交换实际15个LDREX/STREX宽字重试体，不套用旧u8的136 B合同。返回/不返回按实际callee CFG核对，所有panic被调成本仍保留；失败Ordering分支保守展开，不借固定AcqRel/Acquire实参删除其他分支。

三处具体合同只用于当前这三个函数，不修改原自动20根图或把人工结果自动传播到其他入口。独立递推、固定新ELF/图/源码及开发控制归`runs/mpu-fault-text-audit/20261025-v1/`，CPU及正式入口结果见[报告59](MPU_NATIVE_VALIDATION.md#59-固定故障文本与普通故障调用链-2026-10-25)。

### 25.2 仍阻断完整预算的条件

148/1364 B不含故障发生时驻留父帧、故障硬件现场、升级/嵌套、NMI、真实正常main或完整PSP。源`fault.S`仍未引入应急栈；先发布RAM并不消除现场采集/输出的栈需求。表内数值也不是WCET、实测峰值或F411稳定停机结论。

本批改变了native ELF，旧run/首SVC/IRQ/UART窗口/运行期SVC的绝对地址依据仍归报告57/58，必须在新ELF复核后才参与合成。current_run_certificate_relocated/current_irq_certificate_relocated/current_window_certificate_relocated/current_runtime_svc_certificate_relocated均false；不得把旧7768/7884 B与新1364 B拼接成当前总预算或实测溢出。后续直接核对实际保留函数及必要重定位，合成真实故障优先级/掩码与父帧，再补完整PSP及正常main；不扩大8 KiB、删guard或缩业务容量。

fault_ordinary_verified为true；complete_budget_verified/runtime_peak_verified/interrupt_nesting_verified/normal_app_verified/hardware_access仍false。只有N01关闭，W01/N03/N18/N19/N22不关闭，独立签收待安排。

## 26. 致命故障MSP重基与限定预算

报告59的故障普通根148/1364 B并不意味着可以与任意启动父链同时驻留。`runs/mpu-exception-budget-audit/20261025-v1/`先在其原ELF重新执行14模块/216常量绑定、两profile普通run/首SVC/IRQ/窗口与95控制。debug普通run+故障硬件/诊断保守界8628 B，启动UART+一次故障+NMI为9356 B；原样本保留，不称实测溢出或所有最深分支同时可达，仍不足以签收8192 B。

### 26.1 致命路径的阶段分离

[fault.S](../../src/arch/cortex_m/fault.S)四入口现先CPSID，再将原MSP/PSP帧指针和EXC_RETURN保存到R0/R1，从链接常量加载原_stack_start，MSR MSP/ISB后尾跳Rust。前缀没有软件push或C调用，PSP/CONTROL/返回编码不变；只在永不返回的致命入口丢弃旧MSP父链，不增加内存或改变8 KiB区域。

重基可能覆盖旧MSP对象/帧，不能恢复或析构它们；记录的原帧地址不保证内容仍在。现有安全PC规则仅允许规范PSP任务帧，MSP现场保持未知；捕获的MSP值现是重基后采样。该策略不支持异常恢复，也不能挽救未能完成硬件压栈而无法进入入口的情况；停机/lockup和watchdog仍须实机验收。

| 当前native link-only | Text | Flash载荷 | 内核静态RAM |
|---|---|---|---|
| release `runs/build/20261025_022733_a273e5_f411-nucleo_release_mpu-layout/` | 121660 B | 137356 B | 27804 B |
| debug `runs/build/20261025_022817_fc28b7_f411-nucleo_debug_mpu-layout/` | 375388 B | 391148 B | 27928 B |

Flash各增加52 B，静态RAM不变。64/8/56 KiB、五arena/栈/guard及业务容量不变，layout不可运行/烧录；正常保护APP守卫保留。

### 26.2 当前限定合成

当前全部普通合同重新执行，run2760/7156 B、首SVC阶段212/284与736/808 B、UART各540/1792 B、SysTick280/1460 B、PendSV MSP144/772 B不变。SVC完整普通根1412/5040 B，故障根148/1364 B；源码/类型、八函数九张SVC表、三张原子表与完整调用/SP另复核，不继承旧绝对地址或给未知成本填零。

| 从run入口起计的限定阶段 | release | debug |
|---|---|---|
| 启动普通/UART部分 | 3408 B | 7768 B |
| 重基前：上述部分 + 2×108 B故障/升级现场 + 108 B NMI + 8 B NMI软件 | 3740 B | 8100 B |
| 重基后：故障C普通根 + 108 B升级现场 + 108 B NMI + 8 B NMI软件 | 372 B | 1588 B |
| SVC运行期重基前：普通SVC + 2×108 B故障/升级现场 + 108 B NMI + 8 B NMI软件 | 1744 B | 5372 B |
| 三阶段取最大 | 3740 B | 8100 B |

每个108 B为最大扩展硬件帧和对齐；保守允许配置故障/HardFault在重基前连续压栈，NMI不自嵌套。重基后再次升级会重新丢弃旧诊断MSP，因此不是旧父链加两份诊断C成本。NMI实际仍为8 B默认停机体，不承诺新增记录或恢复。实际优先级/掩码仍取F411四位策略，不套用Q八位模型。对故障根全部Thumb区间核对无FP指令，literal/data区按真实映射单独记录，非lazy支持或WCET证明。

8100 B仅为当前run/Handler路径的限定资源界，**不含真实正常main父链、完整PSP、水位和全部CPU异常/来源矩阵**；92 B差额不是系统可用余量，也不能以这张表关闭完整MSP。初始硬件压栈条件及实际F411行为仍须验收。

### 26.3 验证与下一步

Q故障矩阵新增Thread/MSP及IRQ37 Handler/MSP深栈，原帧0x2001E0E0和F9/F1保持，诊断MSP高于0x2001F000，MSP帧PC未知、原哨兵/记录/持锁/输出/tick/feed检查保留。两profile完整27组/91次及240项当前开发控制通过；H/Q/构建/调度及读取器误报原样本归[报告60](MPU_NATIVE_VALIDATION.md#60-致命故障msp重基与限定预算)与`runs/mpu-fault-stack-audit/20261025-v1/`。

current_run_certificate_relocated/current_irq_certificate_relocated/current_window_certificate_relocated/current_runtime_svc_certificate_relocated、fault_ordinary_verified及run_handler_partial_envelope_verified为true；complete_budget_verified/runtime_peak_verified/interrupt_nesting_verified/normal_app_verified/hardware_access仍false。下一步直接补完整五任务/Idle PSP、真实正常main父链、水位与剩余CPU边界。只有N01关闭，W01/W03及F411仍待验收，不修改既有失败或扩大预算。

## 27. 静态任务入口与普通PSP子链

固定业务镜像改用`zeroed_static<T: StaticTask>`，关联常量绑定原worker；`enter_static<T>`读取原头中的state，却不加载entry回调。旧可信动态入口保留。ARM头8 B、镜像描述64 B、64/8/56 KiB分区、五栈/guard及冻结业务容量不变；自域state指针仍可写，不承诺恶意任务控制流或任意SP修改的有限栈界。

| 当前native link-only | Text | Flash载荷 | 内核静态RAM |
|---|---|---|---|
| release `runs/build/20261025_032724_f9fc90_f411-nucleo_release_mpu-layout/` | 121660 B | 137356 B | 27804 B |
| debug `runs/build/20261025_032809_faf829_f411-nucleo_debug_mpu-layout/` | 375308 B | 391068 B | 27928 B |

相对报告60，release大小不变、debug Flash少80 B，静态RAM不变；release指令/哈希已变，不能以尺寸相同继承旧ELF证书。layout不可运行/烧录，普通APP守卫保留。

### 27.1 含首次入口的普通根

两profile各五个`enter_static<Private>`均以类型化DWARF、实际BL字节/目标和生产关联常量核对，不按擦除后的符号排序猜绑定。严格递推保留所有普通被调成本和调用者驻留；任一未知/递归/缺口仍返回null。下表从首次入口开始，不是worker本体或最大局部帧。

| 普通软件完整子链 | release | debug | 可用PSP |
|---|---|---|---|
| RX | 376 B | 1764 B | 2016 B |
| TX | 136 B | 1612 B | 2016 B |
| 命令 / 健康 / Sender | null / null / null | null / null / null | 4064 / 4064 / 8160 B |
| 可信Idle | null | null | 512 B，无MPU guard |

RX/TX普通worker本体仍368/128 B和1740/1588 B；静态入口在worker调用时驻留release8 B/debug24 B，已包含在表内，不能再加旧32 B动态前缀。命令/健康/Sender分别有release4/1/6、debug7/1/4个缺口函数，主要为格式化间接调用及跳转表；Idle仍有旧可信timer callback，空队列猜想没有在本批变成证明，也未禁用兼容timer功能。

### 27.2 现场候选与未签收项

仅按现场描述算术附加基本76 B，RX/TX候选release452/212 B、debug1840/1688 B；附加最大扩展212 B则为588/348 B及1976/1824 B。两组均明确`context_composition_verified=false`，不代表CPU现场合成、完整PSP、实测峰值或可用安全余量。初始帧在首次异常返回时释放，不再重复加到运行帧。默认五域仍无FPU授权。

自动图另列`static_first_entries`，原五个动态前缀为空，旧前缀算法的条件候选保持unknown；所有自动完整验证位不变。具体入口身份与普通链证据归`runs/mpu-psp-audit/20261025-v1/psp.json`，28项开发控制不计CPU执行，正式回归/原报告集成失败归[报告61](MPU_NATIVE_VALIDATION.md#61-静态任务入口与普通psp子链-2026-10-25)。

本次新ELF的MSP普通/IRQ/窗口/SVC/故障合同尚未重新绑定，`current_msp_certificate_rebound=false`，不得将报告60的3740/8100 B拼接为当前系统结论。完整三任务/Idle、PSP现场合成、正常main父链、运行水位、剩余CPU/服务/设备矩阵和F411继续待验收；complete_budget_verified/full_psp_verified/runtime_peak_verified/normal_app_verified/hardware_access均false。只有N01关闭，W01未关闭。

## 28. 业务枚举分派与格式化绑定基础

本批沿用第27节同一native ELF/图/map及静态资源数字，没有生产、配置、正式脚本或固件改动。对15个具体函数的18个业务枚举表按类型化DIE、实际表与索引、完整普通SP/调用重新分析，合计111条调用边；仅在独立读取视图中合并证据，原自动图和全局验证位不改。

ControlOp保留1..5，优化Engine::control按五种输入分别遍历；StartNoReset从前表直接进入reset体，不到最后仅四项的表，不能将相邻Thumb代码当第五项。Response的默认Snapshot niche通过实际嵌套DIE定位到byte134的`__0.link_ready`布尔字段，有效0/1；其余Unit2/Load3/Rejected5映射为四个索引，sender_reply另在此前分出Result Err6。CNC Request与其他同名类型由完整变体/值和namespace/CU/DIE区分，不按名称或RAM字节猜范围。

### 28.1 新闭合普通子链

| 子链 | profile | 普通软件上界 |
|---|---|---|
| 命令ServiceIo::sender，含请求编码/回复解码 | release | 548 B |
| Engine::validate_control | debug | 88 B |
| Request::from_command | debug | 40 B |
| Request::encode | debug | 540 B |
| Response::encode | debug | 1068 B |
| SenderState / MachineState / SenderCommandError::as_str | debug | 各24 B |
| cnc_rpc::error_code | debug | 16 B |

这些值包含各自入口和普通被调成本，但不是整体worker、内核SVC、硬件现场、峰值或WCET。恢复调用后发现此前未遍历的error_code/as_str两张表，继续补齐后才计算最终子链；未将旧缺口消失等同无成本。RX/TX静态入口普通根仍376/136 B与1764/1612 B，三任务完整根继续null；debug当前已知缺口集中到core::fmt::write，release还含writer间接调用及formatter flags表。

### 28.2 格式化目标证据的边界

debug十一种参数构造器的实际38 B叶子核对了24 B局部帧、数据/函数指针写入槽和目标Thumb身份，共十个不同callback。Record::write_fmt实际调用前加载只读虚表0x08052C00，size16/align4及write_str/write_char/write_fmt三槽均核对。这里只证明这些真实构造/写入事实，不证明所有worker Arguments来源或所有Formatter接收者只可能是此集合；release构造器已内联，没有从debug移植地址或假造DIE。

因此worker_format_domain_complete/release_format_bindings_verified/complete_budget_verified/full_psp_verified/runtime_peak_verified仍false。86项开发正反控制通过，不计CPU；正式H/Q/构建/调度在输入哈希复核后复用报告61，不新增运行次数。具体原始读取、表/索引/SP、构造器/虚表、恢复调用后的缺口及失败见`runs/mpu-worker-stack-audit/20261025-v1/`与[报告62](MPU_NATIVE_VALIDATION.md#62-业务枚举表与格式化绑定基础-2026-10-25)。

下一步核对完整格式化目标/接收者闭包和release flags表，再补Idle、现场合成、当前MSP合同/正常main及水位；不以候选小于容量或增加白名单绕过未知。原64/8/56 KiB、五栈/guard、容量、普通APP守卫及所有F411门槛保留，只有N01关闭，独立签收待安排，未操作硬件。

## 29. 正常配置Idle空队列不变量与普通栈界

本批只处理W01的具体Idle路径，不改生产源码、配置、ELF或通用分析器。第27节两个native候选各128份构建输入与当前文件全部匹配，清单覆盖当前`src/`全部112个文件，ELF/map/原调用图哈希一致。它们仍是不可运行、不可烧录的`mpu-layout`，不是正常APP已验收。完整依据及源码快照归`runs/mpu-idle-context-audit/20261025-v1/`。

### 29.1 空队列不是默认假设

逐个检查当前源码的状态入口：`protected_startup::initialize -> kernel::init -> soft_timer::init`在发布任务前将TIMERS全部设为None、PENDING长度清零；私有`start_internal`是唯一注册实现，只由两个公开注册函数调用，再由kernel两个兼容门面转发。整个`src/`中门面的调用者只有本配置排除的`bench.rs`；当前两个ELF也未链接这些注册函数。生产SVC没有定时器注册或任意回调执行操作。

后续SysTick的`on_tick`仅对Some(timer)入队，因此全None保持全None且不会增加PENDING；`cancel`只移除，`clear`只清空。Idle在临界区调用pop，长度0返回None，不调用callback，亦不改变空队列。由初始化和全部现有状态转移得到正常配置的持续空队列不变量，而不是以短测未观察到回调推断不可达。

该审查限于当前配置的正常可信控制流及CPU内存权限边界，不覆盖Bench、以后新增注册调用、可信内存破坏或DMA。layout没有实际运行初始化，运行期及F411仍待验收；增加可信注册路径、服务操作或修改相关源码后必须重新审查，不能把不变量推广为通用定时器成本。

### 29.2 固定ELF的限定普通根

复用现有分析器的`stop_at`机制，只在已审查不可达的callback指令处终止该条路径，不改指令或给未知目标填0。release切点为Idle中的`0x08015E48: b047 / blx r6`；debug切点为dispatch中的`0x0803C8E4: 8847 / blx r1`。重新分析得到切点函数局部8/24 B，所有原直接调用与驻留成本逐条一致；包括保守的panic分支在内均保留，再按原递推计算完整普通根。

| 当前配置的Idle普通根 | release | debug |
|---|---|---|
| 普通软件上界 | 40 B | 300 B |
| 保留的普通函数数 | 10 | 32 |
| 仅算术附加基本76 B | 116 B | 376 B |
| 仅算术附加最大扩展212 B | 252 B | 512 B |
| 512 B栈相对扩展候选的差额 | 260 B | 0 B |

40/300 B是绑定正常无注册配置的普通调用界，不是通用Idle回调根。原自动图及第27节通用unknown保留；不将人工合同改成全局白名单。基本/扩展现场的同时存在条件、FPCA/EXC_RETURN、异常嵌套及运行水位尚未闭合，`context_composition_verified`仍false。

debug扩展候选恰好512 B，**没有可接受余量依据，不能签收Idle完整PSP，也不证明实际已经溢出**：保留的panic分支可能使界偏保守，扩展现场可达性也尚未裁决。后续应先核对实际支持现场及具体路径，再决定是否需要生产实现修复；本批不调整Idle栈或其他冻结布局。RX/TX仍复用第27节普通376/136 B、1764/1612 B，现场候选及未签收标记不变；debug RX扩展候选1976 B距2016 B仅40 B，也不是安全余量承诺。

### 29.3 交付与剩余阻断

开发审查16项正反控制检查切点字节/地址、原直接成本、未知目标/未证状态/递归拒绝及源/ELF漂移拒绝；不计宿主或CPU用例。命令、stdout/stderr、结果、源码快照及哈希封存见[报告70](MPU_NATIVE_VALIDATION.md#70-正常配置idle普通栈与资源风险-2026-10-25)。没有新增构建、H/Q、调度或硬件执行，不将历史回归计为本批重跑。

当前MSP合同仍未重绑，报告60旧3740/8100 B不得用于本候选；三任务格式化、正常main父链、完整现场/运行峰值和F411仍缺。`complete_budget_verified/full_psp_verified/runtime_peak_verified/normal_app_verified/hardware_access`均false，只有N01关闭。本批减少的是Idle正常配置普通路径的未知，不是W01整体签收。

## 30. Idle/RX/TX基本现场与静态PSP合成

本节继续使用第27/29节同一native ELF及完整构建输入，未改生产代码、授权、栈或通用分析器。固定指令和输入依据归`runs/mpu-context-composition-audit/20261025-v1/`；原报告中的算术候选不改写，本节新增受支持配置下的合成依据。

### 30.1 基本帧的实际支持条件

架构依据为[ARM DAI0298A](https://documentation-service.arm.com/static/5f0352c0cafe527e86f5bc66)第4-8页及图8/第17页、[ARM DUI0553A](https://documentation-service.arm.com/static/5f2ac4ab60a93e65927bbdbf)第2.1/2.3.7节及CCR/FPU定义。FPCA反映当前上下文，异常返回按EXC_RETURN恢复；Handler使用MSP，嵌套异常不再向任务PSP叠加一份Handler现场，尾链复用原帧。两个原版PDF以正常HTTPS校验证书下载并封存哈希，不使用TLS绕过。

当前五域FPU授权为0，RX/TX初始化CONTROL=3、EXC_RETURN=FFFFFFFD；可信Idle初始化为2/FFFFFFFD。不能仅凭“源码没有浮点表达式”判定基本帧：逐一检查当前两个ELF中已闭合普通根的所有实际函数，依据Thumb/data映射分开处理指令与常量，未发现FP/通用协处理器指令或CONTROL写入。release的Idle/RX/TX分别10/13/8函数、90/992/485条指令；debug分别32/170/138函数、445/6239/4532条指令。计数是每个根集合内的出现数，不宣称跨根唯一函数或CPU执行数。

因此，这三条当前正常执行路径不会自行激活Thread FPCA；Idle还依赖第29节已审查的无注册空队列不变量。可信IRQ使用FP不等于基本任务改成扩展任务：异常返回恢复原任务状态。实际PendSV以EXC_RETURN bit4决定高FP保存，MSP上的C调度代码不成为任务普通调用链。该结论不覆盖未来FP授权、增加FP指令/回调、恶意改写任务SP/控制流或可信内存破坏。

### 30.2 分账与合成

实际两个ELF的PendSV共21条指令逐条核对：R4-R11及CONTROL/LR共40 B写入PSP，条件S16-S31再增64 B；`push {r3,lr}`的8 B和调度被调链属于MSP。基本任务不执行该条件FP保存。首次SVC恢复同样的软件前缀，异常返回释放初始硬件帧；首指令前尾链也复用该帧，不额外再加72 B初始现场。

对这三条正常基本路径，采用保守式`max(初始72 B, 普通完整上界 + 32 B硬件 + 40 B软件 + 最多4 B对齐)`；允许普通最深点与抢占同时出现，不以观测到的短水位减小成本。Handler嵌套成本仍由独立MSP账承担，不能把它删掉后声称完整系统通过。

| 正常配置静态PSP子项 | release上界 / 容量内差额 | debug上界 / 容量内差额 | 可用栈 |
|---|---|---|---|
| Idle | 116 / 396 B | 376 / 136 B | 512 B，无MPU guard |
| RX | 452 / 1564 B | 1840 / 176 B | 2016 B，已扣32 B guard |
| TX | 212 / 1804 B | 1688 / 328 B | 2016 B，已扣32 B guard |

这三个选定根的`context_composition_verified/selected_static_psp_bound_verified`为true；运行峰值、实机和完整五任务标记仍false。差额是相对该静态上界的空间，不是任意未来改动的承诺。第29节debug Idle扩展候选512 B的疑点已在当前正常路径中解释，不需要扩大栈；若以后允许其激活FP或注册回调，本节基本帧证明立即失效，必须重新核算，不能把最大扩展成本永久删除。

### 30.3 验证范围与后续

固定ELF开发控制18项通过，检查FP/CONTROL/协处理器指令使不变量失效、真实PendSV条件与保存区、未知普通成本拒绝及初始帧不重复累计。正式QEMU双profile各irq-context/fp-context/fp-denied/fp-revoked四组、7次、4 ELF/117输入通过；包括基本/扩展、0/4 B填充、真实嵌套IRQ、完整寄存器恢复和FPU拒绝/撤销。Q的基本actor并非native Idle本体，架构行为与native静态路径证据分别使用，不以QELF代替native调用界。

原始命令/日志、两份native及八份Q ELF哈希、PDF/源码/工具哈希见[报告71](MPU_NATIVE_VALIDATION.md#71-基本现场与三个静态psp子项-2026-10-25)。没有新增native构建、宿主、独立调度或硬件测试，没有重跑默认28组/98次全套。

W01下一步聚焦当前MSP合同/真实正常main和剩余三任务格式化，不重复本节已绑定的三根基本合成。全部普通配置/授权、异常/服务矩阵、运行峰值和F411仍待验收，`full_psp_verified/complete_budget_verified/runtime_peak_verified/normal_app_verified/hardware_access`保持false；只有N01关闭。

## 31. 当前native MSP合同重绑与真实main缺口

本批对第27节当前两个ELF重新执行既有初始化、注册、首SVC、run、IRQ、临界区窗口、运行期SVC和致命故障合同，不直接继承第26节旧ELF的数值。新旧候选输入差异为两个提取/报告脚本及`kernel.rs/protected_app.rs/protected_boot.rs/task/image.rs`四份生产源码；当前候选各128输入均与工作区匹配，配置/原64/8/56 KiB分区未变。依据归`runs/mpu-msp-rebind/20261025-v1/`。

### 31.1 重绑不是只替换地址

17份既有固定合同/驱动按实际函数身份和字节偏移机械重定位216处引用，调试只读Active=0常量另按实际加载和只读节检查；原指令、表、SP、普通被调成本及中断策略检查继续执行。运行期SVC八函数/九张表和三份原子函数重新绑定实际表/索引字节；故障入口、向量/MSP重基、NMI默认停机及故障链无FP检查亦重新执行，没有新建通用分析器。

debug初次重放明确拒绝旧构造器槽位：当前`zeroed_static`的描述符基址为SP+24，DWARF确认BootImage为64 B、initialize_header偏移4，因此实际存储为SP+28，而非旧动态构造器的SP+32。五个构造器的真实初始化指针、字段存储及后续完整64 B复制分别核对，五个初始化函数体原字节模板保持。只在取得该依据后修改具体合同；原失败、生成器和注册合同v1均保留，不作为内核失败或扩大栈的理由。

### 31.2 当前局部MSP数值

| 当前合同 / 阶段 | release | debug |
|---|---|---|
| protected_startup::run完整普通链 | 2760 B | 7156 B |
| 首SVC基本 / 最大扩展阶段，从run算起 | 212 / 284 B | 736 / 808 B |
| SysTick / 每个USART普通链 | 280 / 540 B | 1460 / 1792 B |
| PendSV软件MSP（含临时push与C链，不含任务PSP） | 144 B | 772 B |
| 运行期SVC / 致命故障普通根 | 1412 / 148 B | 5040 / 1364 B |
| run与可中断UART窗口的保守阶段 | 3408 B | 7768 B |
| 重基前阶段，保守硬件升级/NMI另加332 B | 3740 B | 8100 B |
| 重基后诊断阶段 | 372 B | 1588 B |
| 运行期SVC叠加阶段 | 1744 B | 5372 B |
| 上述三个限定阶段最大值 | 3740 B | 8100 B |

数值与旧报告相同，但依据已绑定到当前ELF，`current_msp_certificate_rebound=true`。它仍不包含真实正常Reset/main父链：debug的92 B只是8192减当前局部8100 B，须容纳未证明父链及额外余量，不是完整系统安全余量。未知父链以null保留；开发控制验证96 B父链超过容量、92 B父链没有正差额，均拒绝，不默认按0 B父链通过。

### 31.3 当前Reset不是正常启动父链

从当前ELF Reset追踪实际调用：`Reset -> main -> __cortex_m_rt_main -> layout_audit::halt`，三个边的驻留分别0/8/8 B；完整审计Reset普通界release96 B、debug260 B，包含审计保留/black_box及WFI，不到达protected_startup::run。仅以地址保留run不能把它变成Reset的实际调用。因此本批没有将审计前缀16 B或Reset界直接加到正常run，也没有按历史80/160 B等旧审计值补齐真实main。

下一步需要在保持普通MPU APP拒绝、只链接/不可烧录身份的前提下，取得真实正常Reset/main父链的实际编译依据，再重绑该候选和合成完整启动阶段；不能先删除普通守卫，亦不能以当前halt路径代替正常业务入口。若审计入口设计会改变生产路径，应先单独冻结该设计和必要回归，不为分析器静默改运行行为。

### 31.4 验证与未完成项

16项开发控制检查五构造器及错误槽位、未知父链拒绝和容量边界；完整旧合同重放另有原断言，不重新计为过去240项或CPU执行。聚合审查曾误用历史Reset界，修正后依据实际图；输出封存初版包含活跃stdout的哈希漂移也独立修正并保留原样本。原始日志/命令、当前源/ELF/map/图、生成和修改前版本、ABI依据及最终两层哈希见[报告72](MPU_NATIVE_VALIDATION.md#72-当前msp合同重绑与正常main边界-2026-10-25)。

本批未改生产/测试源码或正式入口，无新构建、H/Q、独立调度或硬件执行。完整三任务格式化、正常main、运行峰值及剩余全部验收矩阵仍缺，`normal_main_parent_verified/full_psp_verified/complete_budget_verified/runtime_peak_verified/normal_app_verified/hardware_access`均false，只有N01关闭。

## 32. 隔离复位的正常入口候选与16 B父链

为消除第31节“审计Reset只到halt”的缺口，增加F411专用`mpu-entry-layout`，复用正常main主体但在链接时隔离实际复位。普通仅启用mpu仍拒绝，旧mpu-layout不改变行为。新模式通过只读引用保留原Reset及真实main/run；实际向量和ELF入口均指向独立6 B CPSID/WFI自循环，后链接工具核对全部字节、向量、入口和双标记，不能只相信链接参数。正式烧录入口仍按原标记拒绝，不运行BSP或业务。

| 新的静态入口候选（runs/build/下） | Flash载荷 | 内核静态RAM | run上方父链 |
|---|---|---|---|
| release `20261025_213749_980429_f411-nucleo_release_mpu-entry-layout` | 137428 B | 27804 B | 16 B |
| debug `20261025_213940_b36b53_f411-nucleo_debug_mpu-entry-layout` | 391144 B | 27928 B | 16 B |

各129输入覆盖当前完整113文件src树及构建/布局配置。实际原Reset→main→Rust entry→protected_startup::run的驻留为0/8/8 B；两个8 B包装体完整字节和BL目标逐一核对，Reset本身无SP写。默认pre-init是6 B push/mov/pop、峰值8 B，返回后才进入main，单列为互斥阶段，不再加到16 B父链。该父链已是新候选的实际编译依据，不是第31节halt前缀的假设替换。

两份新候选的`normal_main_parent_verified=true`仅来自独立固定ELF审查；构建报告只自动证明复位隔离，不自动批准完整父链或预算。14项开发正反控制拒绝正常Reset向量/入口、缺CPSID、错引用/标记和未知父成本；无Python构建也必须通过隔离检查。旧模式两profile、可信F411两profile及可信F103 release分别构建回归，普通mpu及不支持组合拒绝；无探针stub下复制/改名产物仍拒绝烧录，详见[报告73](MPU_NATIVE_VALIDATION.md#73-正常入口隔离审计与实际父链-2026-10-25)。

**不得把新父链16 B直接加到旧ELF的8100 B。** 新链接保留图和地址已变化，后续以这两个entry-layout ELF为资源主候选，重绑run/首SVC/IRQ/窗口/故障及五任务/Idle普通合同后再合成；传统mpu-layout只作兼容回归，不在两套候选间反复迁移审查。业务/服务生产修复仍按输入变化重新冻结。

额外探查的F103 debug APP在原64 KiB Flash下失败，最终溢出66752 B，原样保留；原默认兼容项F103 release另行通过，不扩容/缩业务、不追溯声称旧版本也失败，也不据此签收全兼容矩阵。本批宿主323次/313不同名通过，无新Q/实机执行；新候选完整预算、格式化、运行峰值、普通APP与F411仍未验收。

## 33. 同一入口候选的合同重放与阶段合成

本节固定第32节两份entry-layout，不修改生产代码、ELF、栈/guard、权限、容量或通用分析器。各129个构建输入匹配当前完整113文件src树，实际ELF/map/图哈希不变。先重放run、首SVC、初始化、注册、IRQ、PendSV、屏蔽窗口和运行期SVC/故障合同，再重验同一ELF的正常父链与隔离复位；不是将旧候选数字直接相加。

特性变化使Rust单态化hash改变，部分同名实例重新排序。原指令/表/SP/调用检查保留：使用完整DWARF类型/命名空间/CU，或唯一实际调用者和BL目标绑定；五个初始化目标全部保留，期望地址重新排序。单独类型或符号匹配不批准成本，后续具体合同必须执行通过。原拒绝、读取器版本及全部原始输出保留，见[报告74](MPU_NATIVE_VALIDATION.md#74-同一entry-layout资源合同重放-2026-10-25)。

| 同一候选的选定MSP阶段 | release | debug |
|---|---|---|
| run普通根，未加父链 | 2760 B | 7156 B |
| 启动/UART局部，已加16 B父链 | 3424 B | 7784 B |
| 启动故障前重置局部，已加父链 | 3756 B | 8116 B |
| 故障重置MSP后局部，不加父链 | 372 B | 1588 B |
| 运行SVC故障局部，不加启动父链 | 1744 B | 5372 B |
| 以上选定局部包络 | 3756 B | 8116 B |
| 相对8192 B的局部差额 | 4436 B | 76 B |

父链仅在启动MSP尚未被丢弃时驻留。首SVC完成校验后从向量恢复MSP，致命异常入口在诊断前重置MSP，因此后两阶段不叠加父链；默认pre-init已在main前返回，单列8 B及保守故障帧候选340 B，不与run同时累计。上述仍是既有合同限定的局部阶段包络，未据此签收全部IRQ/SVC同时存在条件、完整MSP或运行峰值；76 B不是完整系统余量或增长预算。

| 重新核对的正常基本PSP子项 | release上界 / 容量内差额 | debug上界 / 容量内差额 | 可用栈 |
|---|---|---|---|
| Idle | 116 / 396 B | 376 / 136 B | 512 B，无MPU guard |
| RX | 452 / 1564 B | 1840 / 176 B | 2016 B，已扣32 B guard |
| TX | 212 / 1804 B | 1688 / 328 B | 2016 B，已扣32 B guard |

这些结果重新运行了实际类型入口/worker直接BL、Idle正常空队列合同、普通调用成本递推、全部选定函数Thumb/data映射指令检查及PendSV/SVC保存现场检查。正常基本配置和无注册前提保留，不外推未来FPU/回调策略；其余三个worker的格式化未知仍保留，不用已闭合根为其填零。

证据归`runs/mpu-entry-resource-audit/20261025-v1/`；本批没有新构建、宿主、QEMU、独立调度或硬件执行，不复记历史CPU测试。当前current_run_handler_contracts_rebound/selected_basic_psp_contracts_rebound成立，complete_budget_verified/full_psp_verified/runtime_peak_verified/normal_app_verified/hardware_access仍false。下一批聚焦健康任务一个格式化点；完整资源、正常APP、其余矩阵与F411继续待验收。

## 34. 健康快照格式化单点与默认选项合同

本节仍使用第32/33节两份固定entry-layout，129输入覆盖当前全部113文件src，源/ELF/map/图不变；无生产实现、正式脚本、权限、容量、栈/guard或通用分析器修改。审查仅覆盖`health_line`快照有效时的18参数输出，不据此批准整个健康worker。

### 34.1 输入及接收者

18个参数类型为u64、&str、bool、十个u32和五个`health_worker::Value<u32>`，共五个不同callback目标。debug按完整构造器类型、实际叶子体及36个参数字的复制核对；release按寄存器常量、每一个数据/函数字存储及完整DWARF类型核对，防止把`Value<bool>`或其他同名实例混入。字段标签来自源码审查，不宣称通用源码到机器码数据流证明。

两profile逐段核对18段只读文本和参数个数，实际descriptor的fmt为None；debug的new_v1完整体和只读None常量、release显式descriptor分别检查。release直接在emit中构造Record并进入fmt::write，debug经output::line/Record::write_fmt；二者的真实只读虚表、16 B/4 B布局及实际方法槽分别核对，不能把旧debug helper直接套到release调度后的指令。

### 34.2 默认上下文与有限普通界

实际fmt::write初始化flags=0xe0000020、width/precision为0。fmt=None不执行非默认参数赋值；五种已核对callback的生产实现不替换Formatter.buf，也不改变这些选项。unsigned数值调用实际传is_nonnegative=true；pad的无width/precision快分支、pad_integral的无alternate/零width分支及所有活动路径逐指令检查，调用后保持同一Record/默认选项，支持参数迭代的不变量。源码归纳及失效条件见产物中的`default-options-review.md`。

冷门padding和跳转表不是被赋0：它们在这些已检查前提下不可达；原通用图仍保留全部未知。当前上下文内保留实际局部帧、可能的Record方法和callee成本，包括保守计入的write_prefix/char路径，以及恢复栈后的tail调用；原严格递推遇未知或递归仍拒绝。

| 快照有效单点的普通软件成本 | release | debug |
|---|---|---|
| scoped fmt::write完整普通链 | 340 B | 828 B |
| scoped emit完整普通链 | 396 B | 1300 B |
| health_line调用点仍驻留帧 | 296 B | 760 B |
| 该点普通软件界 | 692 B | 2060 B |

emit的普通集合为21/103个函数，实际1931/4333条编译指令出现数检查无FP/协处理器/CONTROL写入。以上不含enter_static、protected_app/worker/cycle父帧，不含PSP软硬件保存、对齐或guard；不得直接与健康任务4064 B可用栈比较后宣称任务预算完成。它也不是水位、WCET或实机结果。

### 34.3 范围及后续

23项开发反向检查通过，包括9项内存内指令/数据变异；错误参数字、复制目标、new_v1个数、Record布局、文本长度和Formatter帧被拒绝，原ELF未修改。原release读取器失败、源码/本地rust-src辅助快照、具体类型/字节/调用链和两层封存归`runs/mpu-health-format-point/20261025-v1/`，详见[报告75](MPU_NATIVE_VALIDATION.md#75-健康快照格式化单点静态审查-2026-10-25)。本地rust-src是辅助可查源码，不仅凭版本或路径替代实际ELF合同。

selected_point_input_domain_verified/selected_point_ordinary_bound_verified仅在本点成立；worker_format_domain_complete/full_psp_verified/complete_budget_verified/runtime_peak_verified/normal_app_verified/hardware_access仍false。本批无新构建/H/Q/调度或硬件执行，33节MSP和三个PSP子项不变。下一批盘清健康任务其余生产者/参数/选项，满足完整前提才复用；命令/Sender、完整资源、普通APP与F411继续待验收。

## 35. 正常健康worker完整入口与基本静态PSP

本节固定32节两份entry-layout，补完整正常HealthPrivate/ServiceIo格式化生产者及根，不由34节单点外推。各129输入覆盖完整113文件src，ELF/map/图未变；没有生产/测试源码、正式脚本、通用分析器、权限、分区、栈/guard或业务容量变更，审计产物仍不可运行/烧录。

### 35.1 完整生产者及类型域

源码及根可达的实际emit调用者一致：health_line两点、sample_record一点、task_record三点、diagnostic_health两点、diagnostic_trace两点，共十点/72参数。两profile分别核对十个fmt=None descriptor及只读文本/个数；debug逐项核对具体Display构造器、完整参数对复制和Arguments叶子，release核对每个callback字。字段/调用者清单来自固定源码人工审查，文本计数仅作佐证，不伪装成Rust解析器。

八个源类型为u64、&str、bool、u32、Value<u32>、i32、usize、Value<bool>。实际七个目标，usize仅在ELF32、DWARF字宽4及与u32完全相同目标时承认合并；release未保留usize符号，不按同名/顺序猜配对。i32实际符号位提取及pad_integral正负分支补齐，默认零width/无alternate路径仍保持同一选项；Value<bool>的None=2/Some bool分支及Record/pad转发逐指令核对。34节原五类条件之外的这三个类型没有被默认为已支持。

复用合同只将单点前提换为十个已证明生产者/72参数/七目标，不制造虚假的18参数descriptor，也不改原字节/SP/槽位检查。非默认参数/未知callback仍拒绝，原通用图保持unknown；默认选项/接收者归纳现已覆盖整个健康格式化域，源码依据、机械合同和失效条件归产物`source-review.md`/`reused_contracts.py`。

### 35.2 根及基本现场合成

| 正常HealthPrivate完整入口子项 | release | debug |
|---|---|---|
| enter_static至完整worker普通界 | 1060 B | 3636 B |
| 普通集合函数数 | 43 | 402 |
| 编译指令出现数 | 4418 | 17019 |
| 基本静态PSP：max(72,普通+32+40+4) | 1136 B | 3712 B |
| 可用栈（扣32 B guard） | 4064 B | 4064 B |
| 对该静态界的容量差额 | 2928 B | 352 B |

根由同一ELF的具体HealthPrivate入口/worker绑定，不遗漏protected_app、run/cycle/periodic/诊断等父帧；原严格递推对所有剩余callee入账，未知/递归仍拒绝。完整普通集合按Thumb/data映射核对，无FP/协处理器或CONTROL写入；当前Health初始基本状态、FPU授权0和同一PendSV/SVC依据满足与先前三根相同的基本现场规则，初始72 B不重复累加。MSP/Handler开销仍独立分账。

debug最深保守链来自诊断TaskInfo解码及其检查/错误分支，不仅是日志格式化；release最深链包含周期健康输出。352 B是该限定静态界的差额，不是运行水位、任意改动预算或完整系统余量。没有以删panic、缩队列/业务或扩大健康栈使其通过。

### 35.3 验收范围

16项开发反向检查通过，覆盖生产者遗漏、非默认选项、参数总量、额外callback、未审查范围、通用根unknown、符号位/Option<bool>及非终止POP等。原返回块寄存器读取与usize符号合并拒绝、旧读取器、配置/源码/ELF/map/图/逐函数路径和原始日志归`runs/mpu-health-worker-audit/20261025-v1/`（25日开始、26日收尾），详见[报告76](MPU_NATIVE_VALIDATION.md#76-正常健康worker完整静态psp-2026-10-26)。334输入封存并在进程结束后复核，产物中保留源快照与两层hash。

当前仅正常Health格式化域和完整基本静态根成立；连同Idle/RX/TX已有四个子项，命令/Sender仍未知。full_psp_verified/complete_budget_verified/runtime_peak_verified/normal_app_verified/hardware_access仍false；无新构建、宿主套件、QEMU、调度或硬件执行。完整MSP生命周期/峰值、普通APP、其余矩阵和F411继续待验收，W01及N整体不关闭。

## 36. 正常命令worker源码合同与基本静态PSP

固定第32节双profile entry-layout候选，没有生产修改/新构建。人工审查command_worker、command_output、cnc_output及Record/ServiceIo流向，完整25源码格式化点、23文字/类型族、53参数；不把机器调用点与源码点假设为一一对应。源类型&str/bool/u32/Value(Option<u32>)/usize/u16对应五个实际目标；usize仅在ELF32/DWARF宽度4且目标等于u32时承认合并。

debug核对53个类型化Display构造器和25个完整Arguments叶子/只读文本/族；release核对21个可见Display常量及十个实际fmt::write调用点的Record虚表。**release的内联/合并descriptor未全部逐字解码；本节采用固定源码及类型化编译合同，不是全部descriptor字节证书。** Echo文本是&str参数，不作格式串解析；没有动态选项或用户callback，所有生产者仍使用同一Record/默认选项。三/九个相关枚举表函数在当前ELF重验，原通用fmt图保持未知。

复用默认上下文前新增两项实际差异检查：u16的Formatter指针在lr而非u32的ip，最终pad_integral仍传is_nonnegative=true；命令Value按值复制Some(u32)，release驻留16 B后普通调用，不套用健康Value的恢复后尾调用。None无驻留帧尾调Record，debug完整两分支保留32 B；完整指令/分支和原选项保持分别核对。

| 正常CommandPrivate完整入口子项 | release | debug |
|---|---|---|
| 普通软件上界 | 1140 B | 3396 B |
| 普通集合函数数 | 53 | 482 |
| 编译指令出现数 | 6178 | 20730 |
| 基本静态PSP：max(72,普通+32+40+4) | 1216 B | 3472 B |
| 扣32 B guard后可用栈 | 4064 B | 4064 B |
| 对该静态界的差额 | 2848 B | 592 B |

根为当前ELF的具体CommandPrivate enter_static，含protected_app、worker/ServiceIo/RPC及所有检查/panic路径，严格递推无未解callee/递归。最深保守路径经unknown_fields的Sender RPC/Response解码，debug继续经过slice前置检查/panic，不只是格式化开销。完整普通集合无FP/协处理器/CONTROL写入；权限0、基本初始状态、同一ELF的40 B软件/32 B硬件/最多4 B对齐依据复核，MSP独立记账。旧Record证据哈希、当前两份ELF及实际24 B虚表另行交叉核对。

28项开发反向检查通过；辅助脚本失败/版本、源快照、输入/调用链及原始命令日志归`runs/mpu-command-worker-audit/20261026-v1/`，353输入、初次190产物和最终197产物封存复核无漂移，详见[报告77](MPU_NATIVE_VALIDATION.md#77-正常命令worker源码闭域与静态psp-2026-10-26)。两profile各129输入覆盖全部113文件src，未扩大栈/映射、删guard、减容量或丢panic路径。

当前正常基本静态子项为Idle/RX/TX/Health/Command；Sender仍未闭合。差额不是运行水位或系统余量，release_descriptor_words_all_decoded/full_psp_verified/complete_budget_verified/runtime_peak_verified/normal_app_verified/hardware_access仍false。本批无新构建、宿主套件、QEMU、独立调度或硬件执行；完整MSP（第33节debug局部仅76 B差额）、实际运行峰值、普通APP及其余矩阵/F411仍待验收。

## 37. 正常Sender及六个基本静态PSP入口

固定第32节同一双profile entry-layout，无生产/测试源码、正式入口、通用分析器、编译配置或冻结容量变化。SenderPrivate经真实protected_app/worker/ServiceIo及共享Engine执行，源码可达格式化只有Bridge LINE和RT两点/四参数。默认LINE为u32/&str；RT为默认u32及{:02X}的u8 UpperHex，不能将第35-36节默认选项合同直接推广。

### 37.1 非默认选项和实际编译形态

debug核对四个具体参数构造器、默认new_v1<3,2>及非泛型new_v1_formatted完整56 B/40 B帧叶子、参数对复制及实际pieces/args/fmt计数。release RT内联进Engine::realtime，LINE进一步内联进sender_worker::run；两个实际虚调用按明确SP偏移的Record/默认Formatter构造绑定，u32/&str目标与真实文字分别核对。全部优化descriptor未逐字解码的限制保留，未覆盖部分使用固定源码及类型化编译合同，不宣称全量字节证明。

DWARF核对Placeholder实尺寸24 B、precision/width/position/flags实际偏移0/8/16/20及Count布局，两份只读48 B选项表一致：第0项默认flags0xe0000020/Implied宽精度，第1项flags0xe9000020、字面width2、Implied precision。实际fmt::write的Count解码、逐参数覆盖选项/目标位置及错误立即退出核对；默认分派只绑定u32/&str，非默认分派只绑定u32/u8 UpperHex。

UpperHex实际字节输入/大写查表/一至二位数/非负参数，pad_integral补零分支、Record.write_char('0')及成功后选项恢复分别核对。错误可提前返回，但实际上层立即中止，不带着未恢复选项执行下一参数。泛用alignment表在默认零宽或固定补零条件下不可达；成本仍保守计入完整体所有直接及Record callee，包括冷门路径，未将冷门成本填零。完整映射体所有SP写入/固定epilogue及虚表槽检查，原泛用图的未知不改。

当前一/四个Engine/RPC枚举函数重验，release五种ControlOp分支完整并集合成，原调用不丢。严格递推包含整个SenderPrivate enter_static/worker/服务/Engine、检查及panic链；无旧可信Sender/logger适配器可达。

| 正常SenderPrivate完整静态入口 | release | debug |
|---|---|---|
| 普通软件上界 | 1548 B | 3876 B |
| 普通集合函数数 | 39 | 435 |
| 编译指令出现数 | 5011 | 18700 |
| 基本静态PSP：max(72,普通+32+40+4) | 1624 B | 3952 B |
| 扣32 B guard后可用栈 | 8160 B | 8160 B |
| 对该静态界差额 | 6536 B | 4208 B |

全普通集合无FP/协处理器/CONTROL写入，权限0、基本初始状态及同一ELF现场依据成立。最深保守链经过serve/Engine控制/RT输出及格式化，debug继续进入复制检查/panic链，不仅是单个输出点成本。Handler/MSP独立分账。

### 37.2 同一候选六根汇总

下表仅为当前冻结正常五域无FPU授权及固定可信Idle的基本静态入口，复用旧证据前核对源/ELF/具体根及原封存哈希。不是运行水位、任意FP/回调策略或完整资源验收。

| 正常入口 | 可用栈 B | release基本静态PSP B | debug基本静态PSP B | release/debug差额 B |
|---|---|---|---|---|
| Idle（可信，无MPU guard） | 512 | 116 | 376 | 396 / 136 |
| RX | 2016 | 452 | 1840 | 1564 / 176 |
| TX | 2016 | 212 | 1688 | 1804 / 328 |
| Health | 4064 | 1136 | 3712 | 2928 / 352 |
| Command | 4064 | 1216 | 3472 | 2848 / 592 |
| Sender | 8160 | 1624 | 3952 | 6536 / 4208 |

37项开发拒绝控制及三项正向控制通过；原单case/POP-PC限定的辅助脚本失败及版本保留，不当作生产缺陷。各129输入覆盖全部113文件src，350输入/174产物封存并复核无漂移。源码/选项/逐函数路径/日志及`normal-basic-roots.json`归`runs/mpu-sender-worker-audit/20261026-v1/`，详见[报告78](MPU_NATIVE_VALIDATION.md#78-正常sender非默认格式化与六根静态psp-2026-10-26)。

all_normal_basic_static_roots_reviewed=true仅签该静态子范围；all_descriptor_words_decoded/full_psp_verified/full_msp_verified/complete_budget_verified/runtime_peak_verified/normal_app_verified/hardware_access仍false。无新构建、宿主套件/QEMU/调度或硬件执行。下一项是第33节MSP局部3756/8116 B之外的完整生命周期/嵌套和接受余量；debug76 B差额不能当系统余量。普通APP、其余矩阵、运行峰值及F411仍待验收，W01及N整体不关闭。

## 38. 正常支持拓扑的条件静态MSP生命周期

固定第32节候选及全部129输入/113文件src。旧MSP固定字节/表合同经输入/ELF/原封存复核复用，未宣称重跑全部旧断言；本批对run、运行SVC、诊断C根及SysTick/两UART/切换C根共七个普通根/profile独立严格递推，数值不变。debug实际PRIMASK排除边及完整体依据核对后，可中断上界再算5868 B，未排除仍驻留父帧。

### 38.1 正常拓扑和丢弃边界

F411生产策略四位、PRIGROUP0、SVC/UART1/UART2=0、SysTick/PendSV=0xf0，正常Handler无SVC；只有IRQ37/38启用、DebugMonitor关闭，CCR/故障状态须通过启动检查。依据[ARM DUI0553A 2.3.6-2.3.7](https://documentation-service.arm.com/static/5f2ac4ab60a93e65927bbdbf#page=38)，同级不抢占，tail-chain/late-arrival不逐次增加硬件帧。五个单Handler和SysTick/PendSV各接一个UART为九条正常链，最多两层，不套Q八位策略。

首SVC验证前保留16 B父帧；实际MSR MSP后无软件push/C调用，先装PSP/CONTROL再放BASEPRI。运行Thread首次异常硬件帧归PSP，PendSV的40/104 B PSP保存不计MSP。四致命入口均捕获原指针、CPSID后重基再进Rust，无软件前缀压栈，诊断不依赖旧MSP现场仍存活。保持重基前2×108+108+8=332 B保守故障/升级/NMI项，重基后计自身普通根及108+108+8 B，不叠加旧父链或两份诊断C栈。

### 38.2 条件静态结果

下表已含相应故障/NMI项，不再加同一份预留；产物保留每profile16阶段，两个UART相同者合并呈现。

| MSP阶段 | release B | debug B |
|---|---|---|
| Reset/default pre-init独立阶段 | 340 | 340 |
| 启动普通链+16 B父帧 | 3108 | 7504 |
| 可中断启动+UART+16 B父帧 | 3756 | 8116 |
| 首SVC重基前 / 重基后 | 632 / 332 | 1156 / 332 |
| 运行SVC | 1744 | 5372 |
| 运行单UART | 872 | 2124 |
| 运行SysTick / SysTick+UART | 612 / 1260 | 1792 / 3692 |
| 运行PendSV / PendSV+UART | 476 / 1124 | 1104 / 3004 |
| 致命诊断重基后 | 372 | 1588 |
| 正常支持拓扑静态最大值 | 3756 | 8116 |
| 8192 B内静态差额 | 4436 | 76 |

补算正常嵌套未抬高旧局部最大值，但不是物理NVIC测量、CPU异常矩阵或水位。debug峰值来自run/register/publish/commit/policy构造叠加UART；policy局部2592 B、数组迭代336 B及复制帧为来源，不是任务PSP。未复现越界，也未取得接受76 B运营余量的实测依据，不因静态差额直接扩栈。

结论要求正常Flash复位、有效可信状态、生产策略验证成功且不变。正常Reset/pre-init足迹不等于Rust初始化前诊断保证；四致命入口本身已纳入，但物理RAM/Flash失效、任意初始IRQ/回调/MSP破坏、未完成硬件压栈/lockup不因此获恢复承诺。完整CPU/F边界保留。

40项开发拒绝/两项正向控制通过；319输入/154产物封存复核无漂移，证据归`runs/mpu-msp-lifecycle-audit/20261026-v1/`，详见[报告79](MPU_NATIVE_VALIDATION.md#79-正常支持拓扑的条件静态msp生命周期-2026-10-26)。本批无生产/配置/容量/通用分析器变更、新构建/宿主套件/QEMU/调度或硬件执行。

normal_supported_static_msp_lifecycle_reviewed=true仅签条件静态范围；complete_msp_verified/complete_budget_verified/runtime_peak_verified/interrupt_nesting_cpu_matrix_verified/normal_app_verified/hardware_access仍false。下一步转MSP涂色/有界水位观测设计与实现，不再重复静态工具；不覆盖活动帧，不开放任务原始MSP读取，先共享启动Q样本，再F411及接受余量。六个PSP子项不变，普通APP守卫、其余矩阵和全部W/N关闭门槛保持。

## 39. MSP观测实现与当前候选边界

报告80引入架构pre_init与SysTick观测；这是新的生产候选，不直接继承第38节或旧六根PSP的完整字节/绝对地址合同。原表保留原ELF范围，完整当前资源标记仍false。

| 当前native仅链接候选 | release | debug |
|---|---|---|
| 目录（runs/build/） | 20261026_031010_adcbcb_f411-nucleo_release_mpu-entry-layout | 20261026_031205_76eba8_f411-nucleo_debug_mpu-entry-layout |
| Flash加载 B | 138172 | 394200 |
| 内核静态RAM B / 65536 | 27872 | 27996 |
| MSP B | 8192 | 8192 |
| 五arena合计 B | 57344 | 57344 |
| 采样缓存 / .uninit cookie B | 64 / 4 | 64 / 4 |
| painter局部软件栈 B | 0 | 0 |
| on_tick局部栈 B | 8 | 16 |
| step局部栈 B | 64 | 72 |

两个候选均保留强__pre_init/__cortexos_msp_paint同址98 B体，Reset在BSS初始化前实际BL到该体；固定MSP端点及.uninit标记位置核对。painter无push/pop/C调用/SP写入，运行读取块实际包含MRS MSP/CMP/无符号高于等于跳过/LDR序列。debug另有step闭包局部352 B、Reader.word局部40 B及被调函数；上表局部数值不能相加当完整链，也未签收关中断时延。相比前一候选静态RAM均增加68 B，无布局/guard/容量调整。

共享真实五worker的Q startup0/6，release两样本观察free=1166字/使用痕迹3528 B，debug两样本free=245字/使用痕迹7212 B，每步最多32位置。它包含Q可信观察器/测试I/O及采样器开销，不执行F411 BSP，不是瞬时SP、完整最坏上界或接受余量。专用actor用例的1520/6188 B另属安全性刺激，不能当业务水位。canary仅记录被改变的字，未写入的分配或偶合标记也不能据此排除。

宿主326次与每profile六组/17次Q专项、双native构建是本批范围；不是完整29组/99次Q、配置/兼容/调度或F411验收。完整采样调用链、临界区开销、当前候选合成预算/接受余量及其余回归待下一批；原始源/ELF/map/图/符号/反汇编与执行日志见`runs/mpu-msp-watermark/20261026-v1/`和[报告80](MPU_NATIVE_VALIDATION.md#80-msp有界观测与专项验证-2026-10-26)。

## 40. 采样普通链与临界区边界

固定第39节双profile native及其全部生产输入，不重建或修改生产src。直接复用已有严格reachable/bound递推，无overlay、未知抑制或通用分析器改动；全部可达普通函数无gaps/未知callee/未知驻留。

| 新运行采样分支 | release | debug |
|---|---|---|
| on_tick普通函数数 | 9 | 66 |
| on_tick普通软件界 B | 88 | 892 |
| SysTick到该分支的仍驻留父帧 B | 0 | 8+16 |
| 从SysTick计该分支普通软件界 B | 88 | 916 |

release实际恢复SysTick帧后尾调，不能再加该帧48 B；debug SysTick包装8 B及内体16 B保持驻留。最大保守链包括step、借用/布局/索引检查及panic，不只数32次成功加载。全部集合逐指令无FP/协处理器或MSP/PSP/CONTROL写入；16项未知/缺callee/递归/负驻留/超限负向控制拒绝。原图无修改，不由软件界推断最长执行时间。

此处只闭合新增采样分支。它不包含SysTick其他分支、UART/故障/NMI嵌套、硬件帧、正常启动父链、任务PSP或当前整体接受余量；旧8116 B不能因此继承。源码/完整集合/最深路径与现有递推器哈希见`runs/mpu-msp-sampler-audit/20261026-v1/release.json`、`debug.json`和`checked.json`。

正常返回临界区固定内核数据/2048字MSP，最多32位置/步且每位置最多一次实际加载，Busy立即返回，不访问设备或调用阻塞服务/用户回调。CPU补测原始PRIMASK位0/1成功及位1缺cookie拒绝，均恢复原掩码且不清既有pending。cortex-m 0.7.7的Primask::Active表示可配置异常允许，原始位为0；夹具初版误解该谓词，原失败保留，生产free未改。panic可在屏蔽态停机，故障路径没有返回时延承诺。

这是正常工作量/掩码边界，不是F411≤100 us或WCET。当前没有硬件周期测量，active-boundary也未触发；完整预算/运行余量/长稳仍待验收。全release Q通过但debug两个业务场景失败，不能据此开放普通APP；逐项结果和取证卡见[报告81](MPU_NATIVE_VALIDATION.md#81-采样调用链掩码与回归阻断-2026-10-26)。

## 41. 固件身份的Flash增量与当前候选

报告83新增32 B只读`.cortexos.identity`，4字节对齐并KEEP在Flash，位于.rodata之后/数据加载镜像之前。main只有静态字节，不增加运行函数、RAM状态、栈或SVC；build.rs的纯编码器仅在主机执行。GNU_RETAIN属于保留属性，不代表该记录可写/可执行或经过认证。

| 当前entry-layout | release | debug |
|---|---|---|
| 构建ID | 20261026_051706_74dc60 | 20261026_051752_bd2447 |
| 正式输入数 | 135 | 135 |
| Flash加载 B | 138204 | 394232 |
| 内核静态RAM B | 27872 | 27996 |
| 相比报告80增量 | Flash32/RAM0 | Flash32/RAM0 |

ELF SHA256分别50B1EBAF327CA678EDF17C001FB17A017D52A17FCE29563F01D39F47DB168EB3、02989B0FC84C87F860CE3791A61ACAF119382EF073D82961FE4D30E98A5CE407。实际只读节/PT_LOAD、板型/用途、原冻结布局/20根及复位隔离由正式构建验证；两者仍不可运行/烧录。独立UART模式不链接RTOS汇编的兼容修正不改变这些RTOS模式的编译选择。

这些是新布局和身份子项，不是完整PSP/MSP/接受余量。原候选局部合同保留原源/ELF适用范围，地址与哈希不能直接套用；后续生产收敛后按手册2.10和9.7复核受影响依据，不因32 B只在Flash就自动签收整项。原Q二进制输入无漂移的复用不覆盖新native Reset/链接和真实BSP运行，F411仍待验收。

## 42. 恢复开发前的资源红线复核

本批只增加独立UART多等待者测试，不改变生产源/布局/构建输入，不新建native候选。继续以第41节135输入/双profile ELF为当前链接基线；原64/8/56 KiB分区、五栈、32 B guard和业务容量不变。

| 复核对象 | 已知事实 | 本批决策 |
|---|---|---|
| 当前静态Flash/RAM | 第41节Flash138204/394232 B，内核静态RAM27872/27996 B，在512/64 KiB内；MSP8192 B、arena57344 B | 静态容量未显示越界；不能推导运行栈可接受 |
| 历史debug RX PSP | 第37节条件合成1840 B/可用2016 B，差额176 B；不是当前完整运行峰值 | 高风险，完整当前根/现场与观测需重定，不把176 B签为余量 |
| 历史debug MSP | 第38节旧候选条件最大8116 B/8192 B，差额76 B | 高风险，旧值不是当前完整生命周期，也没有接受76 B的依据 |
| 旧到当前的输入变化 | 新增MSP painter/sampler/state、身份模型/链接节，context接入采样及main/build脚本变化 | 采样单分支88/916 B不与旧整表机械相加，也不因身份仅占Flash而自动继承整表 |
| 本批UART观测 | 专用actor、基本帧、测试I/O，不是正常五worker的F411负载 | 不用于签PSP/MSP最坏界、运行余量或微秒性能 |

早期复核的出口是确定资源阻断及处理顺序，不是提前关闭W01：当前完整PSP/MSP、运行峰值和有依据的接受余量均未通过，普通APP资源门槛保持关闭。若出现可复现越界或预算不可容纳，优先修复具体生命周期/实现；否则先收敛会改变生产实现的服务/来源缺口，再冻结候选一次合成当前六根与支持的完整MSP拓扑。不得扩大分区、删除guard、缩容量或只选release规避debug风险；也不以再建通用分析器作为出口。

本批输入复核与结构化风险账归`runs/mpu-uart-multi/20261026-v1/resource-triage.json`；该文件记录旧值适用范围、当前ELF与输入变化，不提供新的静态栈上界。完整矩阵、普通APP和F411性能/水位/watchdog/长稳仍待验收。

## 43. Probe刺激修订后的正常镜像身份

报告89只修改probe-only两处SVC刺激及Q夹具/runner，普通生产SVC/MPU/上下文/等待/调度、域/栈/guard/容量不变。原native135输入的probe.rs哈希变化，不能声明全部输入未变；本批正式重建正常entry-layout双profile并重新提取原生布局/图，结果如下。

| entry-layout | release | debug |
|---|---|---|
| runs/build构建ID | 20261026_083551_dc6eb5 | 20261026_083642_452653 |
| 输入数 | 135 | 135 |
| ELF SHA256 | 50B1EBAF327CA678EDF17C001FB17A017D52A17FCE29563F01D39F47DB168EB3 | 02989B0FC84C87F860CE3791A61ACAF119382EF073D82961FE4D30E98A5CE407 |
| 与报告83 ELF逐字节比较 | 相同 | 相同 |

probe.rs不编入正常entry-layout，双ELF/布局与第41节相同；这为后续复用具体字节/根/调用图提供身份依据，不会自动把第37/38节旧源码/假设或第40节单分支提升为完整当前预算。当前完整PSP/MSP、运行峰值/接受余量仍false，旧176/76 B差额仍不是当前余量。下一批按手册11.12先核对MSP生命周期与新采样分支的同时驻留/支持嵌套关系，再决定具体修复，不再重建泛用分析器或机械相加旧值。

另有F411 probe core release083732_a5908a/debug083804_e01896编译通过，但未烧录，不是正常APP或实际栈/性能测量。Q六相关probe的只读目标观察器增加的是专用夹具成本，不写入上述正常native预算；真实基本/扩展帧目标分别已有报告88/89子证据，未完成整个帧/嵌套/实机矩阵。原始源/配置/图/ELF/日志及身份复核归`runs/mpu-probe-frame/20261026-v1/`，只有N01关闭。

## 44. 授权构造的借用表与当前MSP子链

报告90核对注册与新增采样的生命周期：prepare先安装BASEPRI，注册时SysTick尚未启动；Prepared::arm记录时钟意图，首SVC验证hook在屏蔽状态启用时钟，实际boot.S先重基MSP、安装PSP/CONTROL再解除BASEPRI。旧注册父帧与采样不能直接相加。SysTick中的保护/调度/采样是先后子调用，不把已返回孩子帧累加；普通UART可能的嵌套及故障/NMI项仍保留，未据此签完整SysTick/MSP。

本批不改分区或服务，针对当前debug政策构造的真实大临时帧，将十处固定表/身份数组从按值遍历改为借用遍历。原对象/grant顺序与内容、返回Policy、错误传播、动态TaskIds和组合发布不变；没有增加静态scratch、API、闭包或关中断范围。前后严格递推复用原Review和具体Operation::kind叶表检查，原自动图不改，任何未解callee/local/live继续拒绝。

| 具体普通软件子项 B | release前/后 | debug前/后 |
|---|---|---|
| policy本地帧 | 568/568 | 2592/2000 |
| 完整policy根，含错误/复制子链 | 652/652 | 3012/2232 |
| run/register/publish/commit等仍驻留父帧 | 2016/2016 | 2856/2856 |
| 选定run→policy子链 | 2668/2668 | 5868/5088 |
| SysTick→sampler完整子链 | 88/88 | 916/916 |

debug减少592 B本地帧和780 B所选软件子链，十条owned-array into_iter边变0；release普通软件成本不变。前后各profile未知/缺口/递归/未知live/负live共20拒绝控制通过。这不是全启动/全Handler最大值；不可从旧8116 B减780得到新MSP上界，也不能把916 B加到它上面。源/byte/current caller-live关系见`runs/mpu-policy-stack/20261026-v1/before.json`、`after.json`及source-review。

| 当前entry-layout候选 | release | debug |
|---|---|---|
| runs/build构建ID | 20261026_085539_1cc844 | 20261026_085443_2a0726 |
| 输入数 | 135 | 135 |
| ELF SHA256 | BD77F8D783C21D0DB653D893451DFA5C3DA47C02FED968DEE55AD158AED62293 | 1FC5AB4E3BBCE169C632FD705A56939F6B63842A7752003108418B79FA68B08E |
| Flash加载 B | 138204 | 393276 |
| 内核静态RAM B | 27872 | 27996 |
| MSP / 五arena B | 8192/57344 | 8192/57344 |

这是新正常ELF，报告43旧相同字节结论不直接继承。两profile静态数据布局仍通过，原64/8/56 KiB分区、五栈/guard、池和业务容量不变。当前完整Q双profile/宿主通过，但共享五worker startup0/6 MSP痕迹仍为release3528/debug7212 B，不能宣称总峰值降低780 B，亦不签F411水位或接受余量。

完整当前普通run其他分支、SVC/Handler/启动与致命重基、支持拓扑及PSP仍须逐项绑定与合成；先前具体合同保留各自源/ELF范围，不把小于8 KiB或Q痕迹当整体资源验收。W01、N03/N18/N22及普通APP门槛保持未关闭，只有N01关闭，无硬件操作。新旧候选和全部原始构建/测试/图哈希归报告90及本批归档。

## 45. 当前运行期Handler与正常嵌套

报告91固定第44节双native、不改生产输入，重新执行已有具体跳转表/原子/叶表检查，重建当前函数调用与栈深。前缀仅允许已核对的同目标直接调用和只读对象重定位；Request::decode的184 B索引表完整一致，诊断字符串/元数据一致，其他指令字节不放宽。旧地址、旧成本和未解间接调用不能直接继承。

| 普通软件根 B | release | debug |
|---|---|---|
| SysTick，含采样等先后分支的最大值 | 280 | 1460 |
| USART1 / USART2，各自 | 540 | 1792 |
| __cortexos_switch_context | 136 | 764 |
| PendSV，含实际MSP手工保存8 B | 144 | 772 |
| 普通SVC，非首次启动 | 1412 | 5040 |
| 致命诊断C根，重基后 | 148 | 1364 |

debug trace的间接边只在fresh正常Flash、已执行kernel::init、TRACE_HOOK零BSS/实际写零、零分支平衡返回、setter未链接且无后续可信重配置的条件下排除；实际代码和对象均核对。不签probe、允许回调或任意可信内存写入的镜像。严格递推拒绝未知local/live/callee、负值、gap及递归；原图不改写。

正常F411四位/PRIGROUP0，SVC及UART37/38优先级0，SysTick/PendSV为0xf0，形成五单层加四个低优先级Handler被UART抢占的链，最大深度2。首次Thread异常现场计入PSP；每个嵌套Handler硬件帧保守108 B。重基前保留332 B用于故障升级/额外现场/NMI；致命入口先禁中断、捕获旧指针，再无push/C调用地重基MSP，重基后只加224 B额外预留，不与丢弃前软件栈相加。该拓扑依赖成功生产配置与不再重配置，不是Q八位模型或本批硬件测量。

| 已含上述预留的阶段 B | release | debug |
|---|---|---|
| 普通SVC | 1744 | 5372 |
| 单UART | 872 | 2124 |
| SysTick | 612 | 1792 |
| SysTick被任一UART抢占 | 1260 | 3692 |
| PendSV | 476 | 1104 |
| PendSV被任一UART抢占 | 1124 | 3004 |
| 致命重基后独立路径 | 372 | 1588 |

限定运行期包络为1744/5372 B，不是完整生命周期，也不是可接受余量。新采样子链88/916 B没有超过当前SysTick其他分支，不能重复相加。当前尚缺启动run所有分支、真实Reset/main与首SVC/屏蔽窗口的完整合成；不能据此签8 KiB整体预算或把旧8116减780。52模型拒绝控制不是CPU测试；报告90的H/Q/native仅复核复用。证据归`runs/mpu-current-handlers/20261026-v1/`；完整资源、普通配置、运行峰值与F411仍未签，无硬件操作。

## 46. 当前启动与限定正常MSP生命周期

报告92继续使用第44节双ELF，未修改生产输入。完整run可达成本由严格递推重算，release67/debug1479函数；已有初始化表、原子25种组合、非返回终端和有限私有初始化函数指针合同重新按当前代码执行。PRIMASK窗口重新核对实际禁中断/原掩码保存恢复、只读Active=0比较常量、全部排除子树及无提前解屏蔽；不是直接减去旧policy节省值。

| 当前启动子项 B | release | debug |
|---|---|---|
| initialize普通根 | 500 | 4328 |
| register普通根 | 2712 | 7044 |
| 完整run普通软件 | 2760 | 7156 |
| 可被UART抢占的run上界 | 2760，保守不排除任何分支 | 5088 |
| Reset/main两驻留wrapper之和 | 16 | 16 |
| 当前涂色pre-init，独立非驻留阶段 | 0 | 0 |
| 首SVC基本/扩展，从run计 | 212/284 | 736/808 |

旧DefaultPreInit8 B检查对当前强pre-init明确拒绝；实际98 B涂色汇编独立核对完整指令哈希、字面量池/链接边界/cookie、无SP写入/压栈/C调用及正常返回，软件成本0。该阶段不与main驻留帧相加，非法布局停机路径同样不增长软件栈。首SVC验证成本56/428 B，当前MSP丢弃、PSP/CONTROL安装、BASEPRI解除顺序及四故障入口重查。

| 含父帧/硬件及保守预留的阶段 B | release | debug |
|---|---|---|
| pre-init | 332 | 332 |
| 普通启动 | 3108 | 7504 |
| 可抢占启动加一个UART | 3756 | 7336 |
| 首SVC丢弃旧MSP前，扩展最保守 | 632 | 1156 |
| 首SVC丢弃后/Thread使用PSP | 332 | 332 |
| 运行SVC最大 | 1744 | 5372 |
| 致命丢弃后 | 372 | 1588 |
| 16阶段限定静态最大包络 | 3756 | 7504 |
| 距8 KiB的静态差额，未接受 | 4436 | 688 |

其余运行链沿第45节当前具体结果；同优先级不嵌套、首Thread异常帧属PSP、嵌套108 B、重基前332/后224 B预留保持。debug现在由关中断普通启动分支主导，旧8116与新7504相差612 B，不能称减少780 B；7156软件根并未降低，变化的是可抢占policy窗口。当前Q痕迹7212/3528 B未重新观测，也不替代该静态模型。

上述结论限定fresh正常Flash、成功且不再重配的四位F411拓扑、正常静态初始化/无trace回调，以及支持的非返回NMI/故障策略；不签任意初始IRQ状态、可信SP/内存破坏、DMA、任意回调、完整FP/调试状态矩阵或硬件执行。31启动模型反例拒绝，全部源码/ELF/图/检查器/原回执归`runs/mpu-current-startup/20261026-v1/`。完整PSP、接受余量和实际配置/水位/服务/业务/F411仍独立待验收，W01与普通APP不整体关闭。

## 47. Probe刺激修订后的同字节正常镜像

报告94修正的是probe-only的ProbeScalar240及Q UART522刺激，生产分派、内存检查、权限、布局、容量与截止均不变。Q观察器成本属于专用固件，不移入正常native预算。为避免把源哈希变化当作全部输入不变，本批正式重建正常entry-layout双profile并比较完整ELF。

| entry-layout | release | debug |
|---|---|---|
| runs/build构建ID | 20261026_111950_ee8a01 | 20261026_112143_5829ce |
| 源输入数 | 135 | 135 |
| ELF SHA256 | BD77F8D783C21D0DB653D893451DFA5C3DA47C02FED968DEE55AD158AED62293 | 1FC5AB4E3BBCE169C632FD705A56939F6B63842A7752003108418B79FA68B08E |
| 与第44/46节实际ELF比较 | 完全相同 | 完全相同 |
| 条件静态MSP包络，按身份复用 | 3756 B | 7504 B |
| 未接受的8 KiB静态差额 | 4436 B | 688 B |

135个源项只有src/task/probe.rs不同；正常命令的features不含mpu-probe，task/mod.rs也不编入该模块。完整ELF相同、其余134输入及实际策略源匹配，为复用原具体指令/静态资源合同提供依据，而非重新执行或扩大这些合同。新probe core两构建只证明编译，不证明硬件栈或实际目标；审计镜像继续不可运行/烧录。

本批完整Q startup0/6痕迹仍debug7212/release3528 B，不能据此接受正常8 KiB余量、F411水位/性能或全部上下文矩阵。普通APP与W01/完整资源仍未签，只有N01关闭。来源、同字节比较与各源/配置/ELF/图/日志哈希归`runs/mpu-remaining-frame/20261026-v1/`及报告94；下一卡不因同字节镜像再次重绑本节资源。

## 48. UART过期重检后的新候选与成本失效边界

报告96修复公共expire在UART头超时后未推进就绪后继的问题。生产只变protection.rs与uart_runtime.rs，新增expire→after_expire→pump分支；与报告94/95的专用fixture修改不同，不能继续用正常ELF同字节作为预算复用依据。已重建两profile，未运行或烧录。

| 当前entry-layout | release | debug |
|---|---|---|
| build ID | 20261026_122419_e07900 | 20261026_122609_1dd2ec |
| 源输入 | 135 | 135 |
| ELF SHA256 | 9EF4CFDE7D42DC6E484E46A0ADC3A10A997A92EE557AA4C8A68109F20F6E16F3 | 686504286D7C5E075C0C7E76C96C19FE28B79C60C0DFBEA0510750CCA1FB31A8 |
| Flash加载 B | 138620 | 393676 |
| 相对第47节增加 B | 416 | 400 |
| 内核静态RAM B | 27872，不变 | 27996，不变 |
| 任务arena / 异常MSP B | 57344 / 8192，不变 | 57344 / 8192，不变 |

链接容量/初始化布局/guard仍通过，但不等于运行栈或完整资源签收。局部位图4 B、无新增持久RAM，不代表父链最坏成本只增4 B。重新进入原pump/复制/交付可能发生在SVC、SysTick和UART IRQ，需要重核实际同时驻留、支持嵌套与原失效前后假设；旧3756/7504 B及静态差额4436/688 B均保留其原ELF范围，不当作当前上界/余量。未知成本不记0，也不机械累加已经返回的分支。

当前完整Q两profile、H及解析控制通过，startup0/6痕迹仍7212/3528 B，但额外actor测试并非正常五任务F411运行峰值。下一卡固定上述双ELF，沿原具体图/表/指令合同只重核受影响根，再合成当前资源门槛；没有发现不能容纳前不扩建通用工具，发现不可容纳则先修生命周期/实现，不扩大MSP/arena、删guard或缩容量。

scope.json及源/ELF/原日志/失败快照/复核归`runs/mpu-uart-progress/20261026-v1/`。完整成本重绑、PSP/MSP、接受余量和F411仍false；普通APP守卫及仅N01关闭保持，无硬件操作。

## 49. 当前过期子链及条件MSP重绑

报告97在第48节同一正常双ELF上重新执行既有具体合同，不改生产或扩大分析器。旧protection源pin只由精确两源差异合同扩展，debug只读Location仅允许901→910行/列15及相同22 B文件名；其他表/代码/未知成本仍严格拒绝，初始拒绝与错误文件名匹配样本保留。

| 当前普通软件 B | release | debug |
|---|---|---|
| expire，含后继推进 | 572 | 1784 |
| SysTick | 620 | 1888 |
| USART1/USART2各自 | 604 | 2032 |
| 普通SVC | 1468 | 5040 |
| 切换C / PendSV含MSP8 B | 136 / 144 | 764 / 772 |
| 致命C重基后 | 148 | 1364 |
| 条件运行期包络 | 1800 | 5372 |
| SysTick被一个UART打断，含预留 | 1664 | 4360 |

release辅助已内联，pump508 B；debugafter_expire1656 B/closure1600 B/pump1544 B。不能累加这些嵌套根成本，也不能把顺序执行的过期清理与推进简单相加。新SVCdebug仍5040 B只因另一支主导；UART增加64/240 B、SysTick增加340/428 B。

按原正常四位/无回调/成功且不再重配策略，当前首启动/真实父链/涂色/掩码/首SVC与九运行链重新合成16阶段。run普通2760/7156 B不变，debug可抢占窗口5088 B不变；最大为保守启动加一个完整UART根：3820/7576 B，距8 KiB4372/616 B未接受。debug普通启动仍7504 B，当前保守最大比旧包络增72 B，不是其局部帧增72 B。该启动叠加未利用空等待表限制进一步收紧，故不声称最紧或实际同时发生。

初始Thread帧仍属PSP、嵌套108 B、故障/NMI重基前332/后224 B的条件不变；完整PSP、任意初始IRQ/回调/SP破坏/完整FP矩阵、运行峰值及接受余量不在本节保证内。100模型反例拒绝通过，非CPU或新Rust测试。当前H/Q/native/调度输入与原产物匹配复用，未重跑/重建，Q水位不当最坏界；证据及原失败归`runs/mpu-expiry-resource/20261026-v1/`。

下一卡核对当前六根PSP及资源汇合，不重复这些MSP合同或生成通用分析框架。普通APP守卫、原分区/栈/guard/容量与仅N01关闭保持，接受余量/正常APP/F411仍false，无硬件操作。

## 50. 当前六个正常基础PSP根与资源汇合入口

同第48-49节release122419_e07900/debug122609_1dd2ec双ELF，各135输入不变。重新核对具体入口、普通链、格式化生产点/类型/接收者和分派表，不转用历史地址或成本；现有合同仅适配当前读者/实际符号及一个Sender内联字面量站点，不新增通用分析器。

| 根 | 普通链release/debug B | 基础PSP release/debug B | 可用B | 静态差额release/debug B |
|---|---|---|---|---|
| Idle | 40 / 300 | 116 / 376 | 512 | 396 / 136 |
| RX | 376 / 1764 | 452 / 1840 | 2016 | 1564 / 176 |
| TX | 136 / 1612 | 212 / 1688 | 2016 | 1804 / 328 |
| 健康 | 1060 / 3636 | 1136 / 3712 | 4064 | 2928 / 352 |
| 命令 | 1140 / 3396 | 1216 / 3472 | 4064 | 2848 / 592 |
| Sender | 1548 / 3876 | 1624 / 3952 | 8160 | 6536 / 4208 |

基础合成取max(72,普通链+40软件+32硬件+4最大对齐)，不再次叠加已经返回的初始帧；32 B保护区已从受保护可用栈扣除。当前具体普通图无FP/CONTROL写入；正常五域无FPU授权。Idle间接回调排除仅适用于fresh初始化/无软定时器注册的正常范围，不扩展到Bench或任意可信写。格式化保留原源码/编译器合同限制，未宣称逐字解码全部优化描述符。

133模型拒绝/3正向控制通过，非新增CPU/Rust执行；结果/原失败适配器/原始输出归`runs/mpu-current-psp/20261026-v1/`。静态数值与历史六根相同但证据绑定当前ELF；没有新构建、H/Q或硬件操作。第49节3820/7576 B条件MSP不重复计算。

本节退出的是当前正常基础六根，不是完整2.10节。剩余收口为：域/池/元数据与PSP/MSP的同候选总账、支持的FP/IRQ边界、正常/最大载荷/背压观测以及有依据的余量裁决；任意FPU/外部写/完整异常矩阵和F411观测仍未签。176 B的RX debug、136 B的Idle与616 B的debug MSP差额不是运行峰值或可接受裕量。下一步按手册2.15查真实缺项，不重复六根求值、不改变64/8/56 KiB分区或容量/guard。

## 51. 当前候选资源汇合与联合负载观测

`runs/mpu-joint-load/20261026-v1/resource.ps1`核对当前两native各135输入、ELF/map与原布局报告哈希后，汇合第48-50节，不重建固件或重求调用链。数据见同目录resources.json。两镜像仍为只链接审计，不可运行/烧录；Q负载是共享生产源码的测试设备配置，不与native当作同一可运行固件。

| 同候选静态账 B | release | debug | 口径 |
|---|---|---|---|
| Flash加载 / 预算 | 138620 / 524288 | 393676 / 524288 | 原ELF/加载段，非测试聚合镜像 |
| 内核静态RAM / 预算 | 27872 / 65536 | 27996 / 65536 | 含全部链接owner/填充 |
| 下列14个具名owner合计 | 25972 | 25972 | 内核RAM子集，不另加一次 |
| 其他内核owner/填充 | 1900 | 2024 | 与前项闭合，不称运行栈空闲 |
| 五arena的数据区 / 已用 | 36864 / 11304 | 同左 | 含40 B初始化头、无当前填充 |
| 五arena栈预留 / guard / 可用 | 20480 / 160 / 20320 | 同左 | 分域，不能合池 |
| 五arena总量 | 57344 | 57344 | 数据区+栈预留，guard已包含 |
| 异常MSP / 条件上界 | 8192 / 3820 | 8192 / 7576 | 第49节支持范围，差额未接受 |

14个实际ELF符号为：通道/RPC运行态13268 B、COPIES4100 B、WAITS252 B、UART服务244 B、授权532 B、栈采样196 B、超时轮4104 B、Idle栈512 B、故障记录76 B、MSP观测64 B、两RX ring各272 B与两TX ring各1040 B。符号尺寸含RefCell/元数据；逻辑37槽/11552 B载荷已在通道运行态中，4096 B待发送副本已在COPIES中，两UART的256/1024 B载荷已在对应ring中，不重复分配或搬业务状态入内核。

当前六基础PSP取第50节，默认五域无FP权限；支持四位IRQ/条件嵌套及致命重基取第49节，不推广到任意可信回调、FP配置或外部总线。静态账可闭合，但运行裕量尚无接受裁决，F411真实水位/时延仍缺。

当前按真实字节事件通知的Q联合负载release150201-a306ed跑完十窗，MSP痕迹3528 B，五任务历史空闲771/420/432/750/1733字；它包含测试观察器，不是native最坏峰值。原四场景debug回归143621-f93c36的MSP痕迹7284 B也只属于其Q夹具。旧事件模型debug143434-5f02b5第三窗feed未增长；补SVC计数后的144430-836d57首窗Sender未完成RPC，feed尝试1/成功1/拒绝0。修正无事件重复IRQ/临时缓冲后，145829-9852c0先在原协议收到OutcomeUnknown，未进入联合阶段。各失败保留原范围，不能合成当前模型已证明饥饿或硬件feed拒绝，也不能以release通过签收debug/余量。不存在据这些样本扩大栈/映射或放宽截止的批准。

上述段落保留报告99当时的样本范围。后续[报告100](MPU_NATIVE_VALIDATION.md#100-原协议未知ack确认与联合进度收尾-2026-10-26)以只读快照确认九个已提交副作用，没有盲重放；[报告101](MPU_NATIVE_VALIDATION.md#101-有限正常入口来源与预检收口-2026-10-26)补确定性提交/接受/登记握手，并再次取得双profile十窗联合进度。报告101的参数24 debug完成148请求/129 ECHO/19快照、209诊断、7次TX阻塞及34次feed，release为211/184/27、233诊断、73次阻塞及40次feed。不能继续将debug前置失败描述为当前未解决问题，也不能用Q观察器水位签收native最坏峰值或物理watchdog。当前下一步是完整资源观测/支持条件与接受余量裁决；普通APP、必需F及余量继续未签，不重复已经解决的ACK子项。

## 52. RPC回复直接编码后的新候选与RX成本

报告116只改任务侧encode_rpc_reply：保持检查顺序与12 B ID/地址/长度小端布局，直接构造固定字节数组，不再先encode_send(Poll)构造20 B再截取8 B。未关闭debug检查、删地址/长度验证或扩大业务/栈/guard。ABI源码输入改变，故正式重建两profile并提取实际栈证据，原第48-51节保留历史候选归属。

| 最新entry-layout | release | debug |
|---|---|---|
| build ID | 20261027_145701_e9ce71 | 20261027_145404_2a8ed3 |
| 源输入 | 135 | 135 |
| ELF SHA256 | A6FB4E860C745D82F20AE0E03537A356234CDB382A0ECBC0C3C9EF818467FDA3 | B3E03430F32AC2DC84DA605C40061F40B76946C804E28388BB91B2A0C967918F |
| Flash加载 B | 138540 | 393760 |
| 内核静态RAM B | 27872 | 27996 |
| RX普通完整链 B | 352 | 1660 |
| RX基本PSP合成 B | 428 | 1736 |
| RX可用 / 静态差额 B | 2016 / 1588 | 2016 / 280 |
| 相对旧RX基本上界减少 B | 24 | 104 |

本节复用现有提取器和具体静态入口/普通成本/Thumb映射/PendSV保存检查，仅重核实际RX根及回复编码器。通过当前DIE类型、真实入口到worker的BL、无未知普通callee及全部可执行区指令，确认RX路径无FP/CONTROL写入；基本合成仍max(72,普通链+40+32+4)，32 B guard已从2016 B扣除。新debug回复编码器普通链236 B且无encode_send/encode_wait后代，但整体RX最深点已转为input→command→queue_send→encode_send→encode_wait及debug拷贝检查，所以整体只减104 B。release最长点为input→uart_stats→memclr，不从局部变化推算整体收益。

两新链接报告的地址/域初始化/静态容量仍有效；RAM分区64/8/56 KiB、五栈/guard/状态与池容量均不变。当前StackReview的other_roots_rebound/complete_budget_verified/runtime_peak_verified/accepted_margin均false，不能把旧MSP3820/7576 B或另外五根绝对地址当作新候选证明。下一步只重定受影响调用者/现有合同及同候选总账，不新建通用分析器；最终接受条件/运行观测/普通模式/F411仍保留。

H401/387/Python80及定向Q双profile15组各42次通过，含真实RX/RPC/命令/健康、四种保存现场与启动0/6/24/25；不是默认40组160次全套重跑，也不是F411测量。证据、指令/路径、源哈希和固件/原日志归runs/mpu-reply-stack/20261027-v1及报告116；本批无新FAIL、无硬件操作，普通APP守卫及仅N01关闭保持。

## 53. 回复编码候选的静态总账与观测归属

报告117固定第52节release145701_e9ce71/debug145404_2a8ed3，各135输入与ELF/map/图/布局原哈希匹配。旧具体检查器在新实际字节/表/类型/目标上重放，不复制旧地址或通过局部成本相减推算。源pin仅扩展最后encode_rpc_reply函数的精确变化，之前全部操作/解码文本不变；未知callee/帧/未解边仍拒绝。

| 当前基本PSP B | release | debug | 可用B | 静态差额release/debug B |
|---|---|---|---|---|
| Idle | 116 | 376 | 512 | 396 / 136 |
| RX | 428 | 1736 | 2016 | 1588 / 280 |
| TX | 212 | 1688 | 2016 | 1804 / 328 |
| 健康 | 1136 | 3712 | 4064 | 2928 / 352 |
| 命令 | 1216 | 3472 | 4064 | 2848 / 592 |
| Sender | 1624 | 3952 | 8160 | 6536 / 4208 |

合成仍max(72,普通+40+32+4)，保护任务32 B guard已扣；实际路径无FP/CONTROL写入。Idle仅在fresh正常初始化/无软定时器注册范围排除回调，不能推广到Bench或任意可信回调。健康/命令/Sender的格式化生产点、接收者与编译器具体合同重新检查，不宣称通用格式描述符证明。

| 当前总账 B | release | debug |
|---|---|---|
| Flash加载 / 预算 | 138540 / 524288 | 393760 / 524288 |
| 内核静态RAM / 预算 | 27872 / 65536 | 27996 / 65536 |
| 14个实际具名owner | 25972 | 25972 |
| 其他owner/填充 | 1900 | 2024 |
| 五arena / 数据已用 | 57344 / 11304 | 同左 |
| arena栈预留 / guard合计 | 20480 / 160 | 同左 |
| 条件运行MSP | 1800 | 5372 |
| 16阶段完整支持静态MSP / 容量 | 3820 / 8192 | 7576 / 8192 |
| MSP静态差额，未接受 | 4372 | 616 |

owner逐符号尺寸和域头/对齐/数据/栈闭合见[resources.json](../../runs/mpu-reply-resource/20261027-v1/resources.json)。37槽/11552 B、4096 B待发送副本及两UART合计2560 B载荷包含在各owner内，不重复累加。MSP保持四位F411固定优先级、至多普通两层、初Thread帧属PSP及故障重基前332/后224 B条件；不把首SVC之前已丢弃的启动栈带入运行期。

现有Q联合负载原始日志/ELF/162来源重新绑定，未重跑。十窗debug/release五任务进度仍成立，MSP痕迹7284/3528 B，五任务历史空闲字节分别768/416/432/712/4532与3084/1640/1744/3032/6896。Q为八位IRQ/测试I/O及另一个ELF，native为四位实际BSP的隔离链接候选，不能把这些数值挪作native峰值或签收余量。尤其Q release TX观察272 B，而native基本静态212 B；不同编译图不能直接大小比较，这既不是native溢出证据，也不能被隐藏成“所有观测均小于静态界”。细目见[observations.json](../../runs/mpu-reply-resource/20261027-v1/observations.json)。

135既有模型拒绝重新通过：运行52、启动31、基本现场/直接根52；不是新CPU/Rust测试。健康/命令/Sender原拒绝套件未重跑，原133不冒称本批次数。116的H401/387/Python80、定向Q各15/42和构建产物按哈希复用，没有生产修改、新构建或硬件操作。

本批明确退出“新ELF其余静态根/总账待绑”。完整运行支持/余量接受、实际正常固件与F411水位/性能仍未验收，不凭差额为正或短测不告警改为PASS。下一卡不重做这些根/格式化/Handler，而按装配v1第23节准备正常模式及资源接受的有限决策；2.6守卫、冻结布局/容量/优先级/截止与仅N01关闭不变。源码/原始输出/精确适配/拒绝/哈希归runs/mpu-reply-resource/20261027-v1。

## 54. 实际正常候选与发布停止点

报告118的resource-disposition.md对第53节完整支持合成作有限裁决：任务基本现场、全部已知普通嵌套/致命预留和域/池/元数据已包含，在原预算内，允许进入实验构建；不是因差额为正或任意百分比自动接受，也不是2.10/native运行余量/F411最终验收。随后已从真实正常配置取得如下新产物。

| 正常候选 | release | debug |
|---|---|---|
| build前缀 | 155919_20bc68 | 160016_1ef3fa |
| Flash加载跨度 / 预算 B | 137228 / 524288 | 392944 / 524288 |
| 内核静态跨度 / 预算 B | 27872 / 65536 | 27996 / 65536 |
| 初始MSP / 栈底 | 0x20020000 / 0x2001E000 | 同左 |
| 身份 | role7 / variant0 / flags3，真实Reset | 同左 |

135输入仅main/board_profiles/build_board相对117变化，共用业务/内核/域/链接源码相同；五入口/生产启动/必要服务与IRQ、分配节/加载段/只读身份及无旧owner检查通过。正常图不保留审计额外强制根，一些函数可能内联，故第53节六PSP/条件MSP及其绝对地址不直接转成新normal证书。normal-elf.json的完整资源/运行验证保持false，不以更小Flash推断更小栈。

新debug共享Q联合负载出现窗口失败，固定指令时钟诊断又在排空失败；旧成功ELF与新失败ELF完全相同。未证明栈溢出或纯环境问题，也不能用Q水位签native余量。门槛7重开后已恢复普通编译守卫，当前模式8候选停止发布，135输入先归档；上述是候选资源而非恢复守卫后HEAD正常可用结论。原64/8/56 KiB、栈/guard/容量不改，无硬件操作。下一卡定位具体未完成条件，不重求第53节旧根或开发新分析器。

## 55. 正常保护固件的实际图与RX/TX基本PSP

第54节是118当时的停止点；122已有限开放正常实验构建，不能继续将其描述为当前全面守卫状态。124直接读取122正常release183517_ecf528/debug183647_23c1e4的原ELF/map，135源核对不变；调用现有stack_audit和锁定依赖提取21根，实际图为245/3460函数。正常配置不含审计描述，context_layout为null，自动PSP候选为空；正常Rust符号hash已改变，旧审计成本/地址不自动继承。

| 当前正常资源 B | release | debug | 证据范围 |
|---|---|---|---|
| Flash加载跨度 | 137228 | 392944 | 正常ELF的PT_LOAD与分配范围 |
| 内核静态跨度 | 27872 | 27996 | 原64 KiB内，不是任务栈余量 |
| 14具名owner合计 | 25972 | 25972 | 当前正常符号逐项，互不重叠 |
| 其他内核owner/填充 | 1900 | 2024 | 与前项闭合，不重复加逻辑载荷 |
| RX完整普通链 / 基本PSP | 352 / 428 | 1660 / 1736 | 实际静态入口、保留callee与当前PendSV |
| TX完整普通链 / 基本PSP | 136 / 212 | 1612 / 1688 | 同上，不从旧审计数字推算 |
| RX静态差额，未接受 | 1588 | 280 | 2016 B可用，32 B guard已扣 |
| TX静态差额，未接受 | 1804 | 328 | 同上 |

五状态实际DWARF尺寸为Sender8940、命令908、健康624、RX276、TX516 B，对齐分别4/4/4/4/2；逐类型记录CU/DIE并核对原状态布局。它不单独证明正常启动已初始化所有域头/填充，未将审计描述或旧地址塞入正常ELF。14 owner仍含37槽/11552 B载荷、4096 B副本、UART rings及等待/采样/超时轮等既有元数据，不在25972 B之外再加一次。

RX/TX基本合成仍max(72,普通+40+32+4)，在正常字节重放既有具体PendSV序列检查，并扫描保留普通函数的Thumb映射，无FP/CONTROL写入。条件为冻结的正常无FP配置和已有ABI假设；SVC用MSP，未计入这些PSP值。静态入口至worker由实际BL绑定，不称任务已经真实运行，也不以静态差额为正签收运行余量。

其余根保持未知并记录PC：release命令/健康/Sender/Idle分别8/5/16/1个可达缺口，debug为11/5/8/1；共享缺口在不同根重复计数，不是独立故障数。完整启动/Handler还有表分派、noreturn落空和跨栈写等保守缺口。它们需要现有具体合同在正常字节重绑，不应放宽提取器、照搬旧地址或自动当作内核bug。完整PSP/MSP、初始化CPU、真实水位/性能及F仍未验收。

证据：runs/mpu-normal-resource/20261027-v1的两profile原始图/日志、normal-resources.json及报告124。未修改生产/构建/提取器或重跑H/Q；当前用户已确认后续F411操作与安全条件，本批仍离线。下一批可按有限实验前置和first-run-scope取得正常release首启动/基础协议证据，同时保留完整资源及最终验收缺项，不以smoke代替它们。

## 56. 正常release短时缓存水位观测

报告127以同一正常release SHA256=8E4893596D4FED260F0593E8C9457618CB9B40CC51DCB8D7ACA9B6AC3CEE0295，在正式soak固定15000 ms预热后执行60秒基本命令/完整STAT负载，接受区间及尾部采集61848 ms。111完整STAT、13周期健康/13新鲜全六任务采样，222命令全过，原ReadSliceMs=1800、重试0。不是Fake Bridge满容量、恶意输入或长稳负载。

| 角色 / 实际PID | 可用栈 B | 最低缓存空闲 / 对应使用 B |
|---|---|---|
| Idle / 0 | 512 | 432 / 80 |
| 命令 / 1 | 4064 | 2888 / 1176 |
| RX / 2 | 2016 | 1632 / 384 |
| TX / 3 | 2016 | 1832 / 184 |
| 健康 / 4 | 4064 | 3056 / 1008 |
| Sender / 5 | 8160 | 6944 / 1216 |

保护栈可用量已扣32 B guard，Idle可信无guard；本次实际PID不写回槽位假设。TASK为不同时间的单调缓存水位，不是即时SP或原子六任务快照。对应使用量是可用字减最低空闲字，不代表所有路径峰值、完整基本/扩展现场或最坏界。周期采样known6/unknown0/stale0、age≤10000 ms只支持本次缓存有效性。RX最后runtime=0是tick采样值，心跳新鲜且UART/命令推进，不能解释为未执行。

本批无新生产实现、栈/guard/arena/容量或静态分析器变化。第55节其他正常根及完整启动/Handler/MSP仍有未知，本表没有MSP观测；静态界和有依据的余量接受仍false。观察期间不连接调试器，正常watchdog开启；此前暂停读Flash的调试冻结恢复原值0，独立于接受区间，不算watchdog/性能证明。完整业务/实际权限/资源/压力/时延、watchdog拒绝/故障及1小时仍独立。

原始stat_frames.jsonl/health_summary.json及完整行/来源在runs/soak/20261027_212439_4fc7e3，由runs/mpu-normal-health/20261027-v1封存。不能用主机61848 ms推导100 us/20 ms目标时延通过。

## 57. 实际正常六根与支持的MSP阶段重绑

报告130以第55节同一正常release/debug 8E489359.../AC89ABDB...及135源，复用原具体指令/类型/格式化/表分派/上下文检查器；不新建通用分析器，不重编固件或访问硬件。结果归runs/mpu-normal-bounds/20261027-v1/resources.json，原图仍保持context_layout=null及自动未知，不将人工具体合同写回提取结果。

| 正常基本PSP B | release | debug | 可用B | 静态差额release/debug B，未接受 |
|---|---|---|---|---|
| Idle | 116 | 376 | 512 | 396 / 136 |
| RX | 428 | 1736 | 2016 | 1588 / 280 |
| TX | 212 | 1688 | 2016 | 1804 / 328 |
| 健康 | 1136 | 3712 | 4064 | 2928 / 352 |
| 命令 | 1216 | 3472 | 4064 | 2848 / 592 |
| Sender | 1624 | 3952 | 8160 | 6536 / 4208 |

基本合成为max(72,普通链+40+32+4)，按当前正常PendSV实际字节和普通可达代码无FP/CONTROL写入检查；SVC的MSP单列。保护栈已扣32 B guard，不能合池或从PSP差额再扣一次。Idle仅对fresh正常初始化、无链接定时器注册成立，不推广到Bench/任意可信回调、外部写或任意Flash控制流。

正常构建改变Rust符号hash；泛型同名不凭名字/大小配对，以完整DWARF类型/命名空间和实际worker直调边唯一绑定。健康10点/72参数、命令25点/53参数及Sender两种格式选项域重新检查实际正常生产点/接收者/回调，不声称任意fmt::Arguments或每个优化描述字都已通用解码。正常无审计描述；域权限/guard/可用量来自哈希不变的原domain/image/boot策略约束和实际私有类型，不伪造正常ELF描述或初始化CPU证据。

| 正常MSP B | release | debug | 支持条件 |
|---|---|---|---|
| 条件运行阶段上界 | 1800 | 5372 | 实际六个Handler根/向量/PendSV软件前缀及固定四位IRQ拓扑 |
| 16阶段完整支持静态合成 | 3828 | 7576 | 真实Reset/main/初始化/注册/首SVC/运行/致命重基与既有保守预留 |
| 容量 / 静态差额，未接受 | 8192 / 4364 | 8192 / 616 | 不以正差额或短时无告警签余量 |

release的prepare_checked在正常ELF中内联进run，后者为500 B代码/56 B驻留、两次BASEPRI写和20个完整静态调用；原审计run为48 B。实际首SVC从run起父帧120 B、debug264 B；普通run链2768/7156 B，debug临界区窗口经现有完整掩码/恢复检查分账后可中断部分5088 B。最大合成均是启动可中断链加一层UART、108 B嵌套硬件、332 B致命重基前预留和16 B主入口父帧。release3828与旧审计3820相差8，不能照搬旧预算；其余同值也是重新验算结果。

MSP保留原四位F411策略、普通嵌套限制、基本/扩展硬件最大填充及故障丢弃旧MSP后的独立224 B预留，不把首SVC成功丢弃的旧启动父链累加到运行阶段。两份相同语义掩码小函数均逐体检查，is_active/eq由实际BL配对，不冒称它们与旧地址唯一对应。实际中断寄存器测量/完整FP与IRQ矩阵仍独立。

216个既有拒绝合同在正常图重跑：direct52/健康16/命令28/Sender37/运行52/启动31；另2个泛型目标缺失/别名污染拒绝和Sender3正向控制通过，均为主机模型而非CPU执行。路径分隔符、泛型歧义、启动内联及双份掩码helper适配的四次失败和原始输入/输出保留；没有把未知填0、修改生产代码或扩大栈。

本节退出“实际正常其余PSP/支持MSP静态重绑”，不退出完整2.10或N03/N18/N22。14 owner25972 B、内核27872/27996 B和五域原预算保持第55节，不能把逻辑载荷再加一次。第56节缓存水位是历史有限负载，没有MSP观测；正常/最大载荷/背压运行水位、实测MSP/时延、支持边界和有依据的运行余量仍未验收。下一卡直接冻结这些运行测量与裁决，不重复六根/格式化工具或已验控制夹具。

## 58. 正常release三负载PSP与MSP观测

报告131沿用同一正常release8E489359...及135源，没有生产修改/新固件构建/Flash。先冻结负载、原截止/容量/64字警戒余量与读数规则，取当前探针/COM6身份和整段Flash137228 B匹配；串口接受区间不连接调试器，结束后才独立暂停读固定RAM，冻结寄存器原0恢复0并resume。证据runs/mpu-normal-watermarks/20261028-v1。

| 实际负载及接受范围 | 完整结果 | MSP缓存/原始前缀观测使用B |
|---|---|---|
| 正常FullHealth60秒，soak000624_947acd | 312/312命令、156完整STAT、13健康/13采样，观察61721 ms | 2768 / 2768 |
| 满8192 B/69行Fake作业及新$I后NoReset FullHealth15秒，soak000832_1cff63 | 原作业69输出/确认、四明确拒绝及新$I；后续75/75命令、37STAT、3健康/3采样，16760 ms，保留completed单行状态 | 2768 / 2768 |
| 十窗各四个并行STAT，仅响应放大负载 | 40/40完整帧、零待决；UART TX待发送峰值1018 B、命令队列峰值3，不声明已覆盖每种内部阻塞路径或FullHealth时长 | 2768 / 2768 |

| 角色 | 可用B | 基线观测使用B | 满字节作业后B | 响应放大后B | 57节基本静态界B |
|---|---|---|---|---|---|
| Idle | 512 | 80 | 80 | 80 | 116 |
| 命令 | 4064 | 1176 | 1176 | 1176 | 1216 |
| RX | 2016 | 384 | 384 | 384 | 428 |
| TX | 2016 | 184 | 184 | 184 | 212 |
| 健康 | 4064 | 1008 | 952 | 952 | 1136 |
| Sender | 8160 | 1216 | 1440 | 1224 | 1624 |

每格由该独立复位以来的缓存最低空闲与负载结束后固定栈区域原始canary前缀分别计算，本批六任务两种观测相同；不是跨复位的单调序列。Sender满字节作业1440 B高于基线1216 B，反映新增路径实际使用；不是只复述历史基本命令水位。保护栈已扣32 B guard。所有观察小于对应支持静态界并保持原64字警戒，仍不把差额直接当接受裕量。

实际正常ELF DWARF确定MSP::STATE64 B、RefCell借用偏移0、Sample字段36/40/44/48/52/56/57及observer_boundary60，避免假定Rust字段声明顺序。汇编cookie符号st_size=0，按实际专用.uninit四字节节及原源码核定，不将零尺寸当无存储。仅在借用标志为0、两遍固定读取完全一致、cookie/布尔/总量/轮次/回绕年龄合法时接受；每次29096 B读两遍，共58192 B，没有写入或重涂任务/内核栈。

三次缓存已完成1968/1715/623轮，tick年龄21/10/32，observer_boundary均false；MSP空闲1356字，使用2768 B。原始前缀相同。最后已验UART快照至暂停的tick差5558/5715/4041均在预先10000界内，跨连续字节作业/NoReset观察还校验CNC已完成状态未丢；不是把PC壁钟当目标微秒。记录实际pc/MSP/PSP/CONTROL/xPSR，Handler读SPSEL为0按上下文处理。

首20261027-v1正常60秒负载虽通过，读回阶段因OpenOCD0.12.0要求xPSR而非最新文档xpsr退出1，未取得RAM观测；冻结0恢复0/resume成立。按[版本化官方源](https://raw.githubusercontent.com/openocd-org/openocd/v0.12.0/src/target/armv7m.c)修正工具输入并新建独立复位样本，不更改判据/固件或覆盖失败。新48个纯读取控制/15个四请求peer控制通过，含缺块/重复/不一致、缓存忙/过期/回绕、寄存器上下文、越静态界及截止D拒绝，非CPU执行。

本节补交正常release限定负载的PSP/MSP观测，不能证明最坏运行峰值、debug实机、全部IRQ/FP/阻塞路径或完整资源接受。原58之前的静态界仍按57节条件，不据本测量收缩它。完整支持边界/有依据的余量裁决、分类压力/日志公平、目标SVC/掩码/调度时延、watchdog故障/1小时及旧host联合FAIL仍未签，仅N01关闭；下一步做支持/余量与测量入口的有限裁决，不重复六根或这三个样本。

## 59. 目标测量配置的有限资源裁决

报告132不新求根/新编固件或访问硬件；消费57的双normal静态总账与58三摘要，逐hash绑定131封存。详细支持条件、量化/端点/计数和必需回归取[目标测量契约v1](MPU_TARGET_TIMING_v1.md)。

当前正常无任务FP/任意可信回调，SVC与两个UART优先级0，SysTick/PendSV均0xF0，按原四位/PRIGROUP0建模；真实运行配置读回及完整FP矩阵未在本轮验证。实际双ELF解码明确mask/启动/故障分类；现有post-critical TraceHook不能给准确就绪时刻，不将其直接启用冒充20ms测量。

三次MSP2768 B包含启动历史，且与release run普通分配2768 B相同。不能定位为独占运行阶段峰值，不能与运行1800 B条件界直接比较判溢出，也不据此收缩原3828 B生命周期界。

下一实现包限定跟踪状态≤4096 B、新增每条受影响支持PSP/MSP驻留≤64 B，仍在原分区/guard/容量中；这两个数字是实现成本上限，不是新的接受余量或已测帧。

| 原候选按探测上限筛查，非新ELF证明 | release | debug |
|---|---|---|
| 内核65536−原静态−4096 B | 33568 | 33444 |
| Idle512−原基本界−64 B | 332 | 72 |
| RX2016−原基本界−64 B | 1524 | 216 |
| MSP8192−原生命周期界−64 B | 4300 | 552 |

据完整已知条件成本和现有有限观测，允许在此上限内实现独立身份测量模式；不是因正差额/64字警戒而接受运行余量。debug窄差额仍需实际新图/运行裁决，不能由release外推或自动豁免。测量新图若超4096/64先修实现，不自动扩大预算。计数器/时钟/实际上下文、探针开销、全部未完成区间和原100us/100us/20ms均须独立核对；完整预算/运行峰值/余量、实际性能及N关闭保持false。

## 60. 纯计时核心的实际ARM几何

报告133实现纯状态核心但不连接正常运行，原双normal的135输入/字节保持；新对象不替代正常或完整测量固件。输入src/task/timing_state.rs由正式宿主和独立no_std对象共同编译，未使用审计数据重写生产图。

| 实际thumbv7em-none-eabihf对象存储 | 字节 | 包含 |
|---|---|---|
| SVC Bank | 2424 | 30类/16桶、返回由总量导出、拒绝/阻塞、最大原始样本/故障 |
| Mask Bank ×6 | 112×6 | 各16桶/最大样本/故障、外层active与publishing epoch |
| Ready Bank | 880 | 五角色双时间/双直方图、代数/阶段、守恒和取消/合并/超龄计数 |
| 总几何/对齐 | 3976 / 8 | 原4096 B上限中余120 B，尚非全部探针状态 |

样本数从16个u32桶的u64和导出，避免每桶组冗余计数；单桶/错误/完成计数溢出在写前拒绝而非回绕。各库单独独占访问，StorageLayout只是尺寸聚合，不能并发借用整个可变根。就绪排空与已覆盖任务数分别给出，不以空集合签性能。

目标对象只证明本模块在实际ARM ABI下的存储几何/无std编译，未执行CPU，也未证明后续时钟、窗口、校准/快照等额外状态能留在120 B内或新增驻留≤64 B。完整测量ELF必须重新核对，超限先优化，不提高4096/64上限。现有PSP/MSP条件界、正常水位及完整资源/运行余量/性能标记不变；N03/N18/N22继续未关闭。

## 61. 独立测量配置的计时源启动成本

报告134经正式入口新增role8测量配置；与正常五任务的布局、guard、栈、容量和授权一致，未接运行统计。实际ELF的CORTEXOS_TIMING_CLOCK均为64 B，位于内核RAM；正常和七个兼容构建均不含该符号。启动期读回/有界前进检查不提供扩展时间戳、物理频率或性能验收。

| 当前正式构建 | Flash B | 内核静态 B | 计时记录 B |
|---|---:|---:|---:|
| protected-app release | 137228 | 27872 | 0 |
| protected-app debug | 392944 | 27996 | 0 |
| protected-app-timing release | 138464 | 27936 | 64 |
| protected-app-timing debug | 400488 | 28060 | 64 |

这些段/符号数字不代表调用栈或运行余量。原纯核心3976 B与新64 B的合计下界4040 B，4096内仅余56 B给运行时基/窗口等；尚未证明完整链接态跟踪存储、新增驻留≤64 B或新测量PSP/MSP。双正常ELF也重新生成，旧源码/绝对地址不能仅凭段大小继承；按实际ALLOC/PT_LOAD字节比较的复用边界取报告134和runs/mpu-timing-clock/20261028-v1/audit.json。旧实机样本保持原镜像身份，不改写为新测量运行。

没有改变原64 KiB/56 KiB/8 KiB分区或扩大映射；完整支持/余量、debug实机、目标100us/100us/20ms和N03/N18/N22仍未签收。

## 62. 可抢占运行时基的实际存储

报告135的双测量ELF实际符号为CORTEXOS_TIMING_CLOCK64 B、CORTEXOS_TIMING_EPOCH12 B、CORTEXOS_TIMING_SOURCE4 B，均在内核RAM。Clock的三个原子32位字段不依赖原子64位、互斥或运行期CAS。默认APP/Bench及正常role7构建均无这三个符号，不给任务开放新映射或服务。

| 正式测量profile | Flash B | 内核静态 B | 时基/启动总记录 B |
|---|---:|---:|---:|
| release | 138952 | 27952 | 80 |
| debug | 403412 | 28076 | 80 |

统计仍未接入，3976+80=4056 B只是下界；40 B须容纳后续窗口和其他控制状态。源地址/锚点实际尺寸不证明完整跟踪存储或额外驻留≤64 B，采集函数尚无生产端点调用，不能从Q组件栈推导生产SVC/mask/ready最大链。完整测量图/预算须在接线后核验，超限优化而不扩大分区/guard/栈或4096/64 B。

正常release的ALLOC/PT_LOAD与134一致，debug差异限.rodata；本批六个F411构建不等效全部板回归。两小时纯轨迹和Q可信测试I/O只支持有界算法/异常抢占，物理频率/WFI、独立长停顿界、微秒指标及实机余量均未签。

## 63. 实验钩子实际几何与明确栈超限

报告136的实际双测量/双正常ELF和原始图见runs/mpu-timing-hooks/20261028-v1/facts.json及native-debug-stack.json。七个计时符号均在内核64 KiB：SVC2424 B、六mask合672 B、ready880 B、window32 B、启动64 B、epoch12 B、源地址4 B，合4088 B。两个profile相对当前正常镜像的内核静态增量均4096 B，含8 B净对齐影响；不是尚有8 B可另分配。

| debug实际函数 | 局部帧B | 独立限制 |
|---|---:|---|
| mask_before / mask_begin | 88 / 88 | 尚未计包装、采样/状态调用与原调用者 |
| mask_take / mask_end | 160 / 200 | 尚未计包装、统计/时基调用与原调用者 |
| 链接汇编包装 | 24 | 每个wrapper独立驻留，不抵消Rust帧 |

仅上述局部帧已超过新增链64 B，明确FAIL，不需要把未知图边填0才能作此拒绝。原图仍有未解析路径，不能宣称完整PSP/MSP上界；release一次水位/功能通过也不能替代。debug Q真实五worker首错误及panic退出尚须定位，Idle PSP溢出并影响相邻SERVICES为重点风险假设而非已唯一确认原因。后续先修调用边界和实际成本，再重验双profile及mask/pending/冻结；不扩大原Idle512 B、域栈、guard、MSP或4096/64 B限制。

当前正常release全部ALLOC与报告135一致，debug只.rodata不同；没有从该比较继承完整栈验收。测试计数源/缩短窗口仅属Q功能夹具；实际权限/FP、目标时延、完整余量和1小时仍未签。
## 64. 当前后端子链与未满足的整体增量

报告137实际ELF/图/原始计数在runs/mpu-timing-stack/20261028-v1/facts.json和current-debug/current-release-stack.json。后端独立优化而非把整个debug固件改为release；Window仍32 B，复用未使用的启动起点空间并压缩独立控制字段来保存SVC起点，无新增共享写锁或隐藏业务域存储。

| 实际普通调用子链 B | debug | release | 接受范围 |
|---|---:|---:|---|
| mask disable / enable（含24 B包装） | 56 / 56 | 56 / 60 | 两条子链0未解析边；不是所有父调用者总增量 |
| SVC begin / end（不含桥的阶段驻留） | 32 / 40 | 32 / 44 | begin另有16 B，原分派期间桥为8 B |
| ready_start / commit | 32 / 48 | 32 / 32 | 父链额外驻留仍须核对 |
| selected / valid_svc | 96 / 88 | 36 / 32 | debug已超过64 B |
| tick_masked | 104 | 独立符号未保留 | debug已超限；release按内联调用者计算，不填0 |

七个内核计时符号仍4088 B，实际净增release4096/debug4092 B；只是静态账，不签新增64 B。SVC整图仍有debug5/release1个未知点，不以裸桥或子链通过掩盖。旧normal六根/支持MSP亦不因字段尺寸相同自动继承；当前正常ELF比较见facts.json，未声明完整资源重绑。

初debug测量原型已能观察到caller5的RpcAccept从启动可用变为拒绝；只读PSP探针点未低于Idle底，不把未观测的更深路径解释成首写点证明。独立优化及去栈副本后两profile正常/待决启动通过，当前缓存最小空闲debug69/release108字、无警戒；Q的测试I/O不能替代原生栈或F411物理接受。

下一动作限debug tick/selected/valid_svc及父链/内联成本，不再开发时基/身份或反复旧根。保留原分区、512 B Idle、arena/guard/MSP及4096/64 B；完整资源未过，测量版本不进入实机校准。

## 65. 两条就绪子链收敛与tick剩余路径

报告138对应四个当前源构建和final-debug/final-release-stack.json，ELF SHA与图逐一绑定。原137输入/产物已独立封存；本轮不复核祖先或宣布N25签收。

| 普通子链 B | debug | release | 本轮判定 |
|---|---:|---:|---|
| mask disable / enable，含24 B包装 | 56 / 56 | 56 / 60 | 与137相同，仍非所有父调用者增量 |
| selected / valid_svc | 56 / 56 | 56 / 56 | 两profile均零未知边；debug原96/88 B收敛 |
| ready_start / commit | 32 / 48 | 32 / 32 | 原调用者增量另核 |
| SVC begin / end | 32 / 40 | 32 / 44 | 不含桥的阶段驻留，SVC整图未知仍在 |
| tick_masked | 96 | 未保留独立符号 | debug超64 B，release实际内联路径不填0 |

debug tick实际分三阶段：捕获24+24=48 B；截止24+36=60 B；窗口service_ready局部80+Window::service16=96 B。两处尾分支caller_live=0，不将三阶段串行相加，但也不能把96 B改写成已过。下一卡仅压缩这条窗口路径，再绑定父链/内联及SVC未知边。

七个状态符号仍4088 B，实际内核静态净增debug4092/release4096 B，正常固件双profile全部ALLOC与137逐段地址/尺寸/内容一致。只是非测量固件未变的证据，不继承完整资源接受。SVC整图仍debug5/release1处未知；所有完整资源/物理时间接受位为false。

中间采集拆分候选的tick128 B、统计分段候选120 B、分族求和候选104/112 B和size优化的mask292 B全部保留ELF/配置/图，均非验收结果；最终恢复原只读守恒与opt-level=3。Q两profile正常/待决的五角色/守恒/零整栈扫描通过，缓存最小69/108字不变；不替代原生完整预算或峰值。当前不访问硬件，不放宽Idle/arena/guard/MSP、业务容量或4096/64 B。

## 66. 有限子链满足上限与父帧筛查

报告139的accepted-debug/accepted-release-stack.json逐一绑定当前ELF。受检残量保持完整宽和比较的语义，窗口内部紧凑三态减少参数驻留；没有新增RAM或删检查。

| 普通子链 B | debug | release | 证据边界 |
|---|---:|---:|---|
| mask disable / enable，含24 B包装 | 56 / 56 | 56 / 60 | 与138相同 |
| selected / valid_svc | 56 / 56 | 56 / 56 | 零未知边 |
| ready_start / commit | 32 / 48 | 32 / 32 | 原父链额外驻留另核 |
| SVC begin / end | 32 / 40 | 32 / 44 | 桥阶段仍分别16/8/0 B；整图未签 |
| tick_masked | 64 | 无独立符号 | release后端tick_at为60 B，不含调用者内联捕获 |

所有有限独立观察子链现均<=64 B，不能据此接受完整新增预算。debug窗口普通链已由96降到64 B；当前正常/测量父帧对照为push96/144、pop72/96、tick闭包128/128、dispatch288/312 B，正常SVC包装16 B、测量分派桥8 B。选定帧加子链的筛查96/80/64/72 B只是提示：未合成全部祖先、临界区包装、原路径竞争峰值和未知边，不是完整峰值差、完整上界或溢出证明。

下一步依据当前normal-debug-parents.json、accepted-*和既有支持合同匹配实际调用前缀/原有子链峰值，必要时再修父帧；不盲目按筛查重构，也不重复压已满足的独立子链。release后端tick_at60 B用同一已测试chain_upper递推计算，完整内联调用者仍false。SVC整图仍debug5/release1处未知，未知不填0，完整父链增量/运行余量/性能接受仍未成立。

七符号4088 B、静态净增debug4092/release4096 B；正常两profile全部ALLOC与138相同。Q缓存警戒仍69/108字，当前MSP缓存debug7284/release3560 B，均非原生峰值证明。中间72 B子链候选/原输入/ELF/图保留；本轮无硬件操作，完整1.2及原分区/guard/容量/4096/64 B不变。

## 67. 当前运行父链与支持异常阶段

报告140使用139的四个实际ELF，不改生产源或重新构建。原具体检查方法按当前完整类型/调用目标、SP变化、表数据和全部普通分支重验；原自动图的未知标记不删除，派生图与合同存于runs/mpu-timing-parents/20261028-v1。

| 普通调用根，正常 -> 测量 B | debug | release |
|---|---:|---:|
| SVC C入口 | 5040 -> 5056 | 1468 -> 1484 |
| SysTick | 1888 -> 1888 | 620 -> 668 |
| USART1 / USART2 | 2032 -> 2032 | 604 -> 604 |
| switch_context C根，不含PendSV手动8 B | 764 -> 764 | 136 -> 200 |
| 致命诊断C根，重基之后 | 1364 -> 1364 | 148 -> 148 |

debug入队188->236、选取276->300 B，分别增加48/24 B，不是旧选定帧筛查96/80 B。SVC两profile均增加16 B，不是debug筛查72 B；原日志/等待选择链的竞争峰值被保留。release SysTick的48 B和切换的64 B已经包含当前实际内联观察，不把捕获遗漏为0。

release测量dispatch已从旧C入口中分离，原自动图停在第一张TBH；完整代码/映射边界发现第二张TBH，派生副本先显式登记未知再由具体CFG重建。第一表按受检Operation的1..29及240共30个值收费，240的拒绝分支不省略；第二表按权限拒绝后的生产29操作合同。RPC accept当前96 B帧/766 B体与旧104/794不同，其Result<(),RpcError>表和实际生产者重新绑定，不按旧偏移搬用。

实际四个ELF的PendSV指令/向量、PSP软件基本40/扩展104 B、手动MSP8 B，SVC尾、故障重基/NMI及UART/SysTick向量均重验。沿既有4位优先级/PRIGROUP0、SVC/UART0及SysTick/PendSV240的支持合同，九条正常链和一条致命重基阶段共十项，逐阶段条件上界差均<=64 B；运行包络debug5372->5388、release1800->1816 B。初Thread硬件帧记PSP，嵌套每层MSP按108 B，致命前332/后224 B沿原支持模型，不新称CPU嵌套实测。

队列/debug运行/release运行/入口分别30/124/44/32次拒绝模型执行，存在重叠，不是230次不同CPU用例。初release适配的拒绝与入口变异控制失败有源码和终端观察摘录，摘录不是完整原始进程日志；最终四入口各有原始stdout/stderr/命令/退出记录。未新H/Q/native或访问硬件；当前四构建消费源逐hash核对，139功能记录未重跑。

这里只签固定合同下的普通根、实际入口和运行支持阶段上界，**不签逐动态路径差、启动16阶段、六PSP入口、完整新增64 B、运行余量或物理性能**。下一动作限这些未完成部分；不再重复运行根或按旧局部筛查盲改生产代码，不改变原分区/512 B Idle/guard/容量/4096与64 B上限。

## 68. 当前六个基本PSP入口与启动前沿

报告141按139四个既有ELF重验六根，八个正向离线分析进程退出0。沿既有具体方法重新检查空定时器、接收者/生产者、格式化选项、枚举全分支及可达指令；不是旧上界转移或新CPU执行。

| 基本PSP B | 正常release | 测量release | 正常/测量debug | 可用量 |
|---|---:|---:|---:|---:|
| Idle | 116 | 144 | 376 / 376 | 512 |
| RX | 428 | 428 | 1736 / 1736 | 2016 |
| TX | 212 | 212 | 1688 / 1688 | 2016 |
| 健康 | 1136 | 1136 | 3712 / 3712 | 4064 |
| 命令 | 1216 | 1216 | 3472 / 3472 | 4064 |
| Sender | 1624 | 1624 | 3952 / 3952 | 8160 |

只release Idle增加28 B，五业务任务两profile上界均不变；不是每条动态路径无新增成本的证明。实际可达指令无FP/CONTROL写，基本合成max(72,普通+40+32+4)；不推广扩展现场、任意软定时器回调、Bench或被外部修改的可信状态。Idle按fresh-init且无链接注册入口的空队列合同，域可用量沿未变的生产domain/image/boot源约束，非注入ELF描述符或新的MPU实机证据。

健康十格式点/72参数、命令25点/53参数、Sender默认LINE及实际:02X宽2/补零选项域逐项重验。当前native无审计sidecar：表重分析仅取消可选名称标签文件，不删调用/SP/枚举检查；域几何从原源约束适配。三个适配失败（两sidecar缺失、控制执行namespace缺__file__）及完整命令/源码版本/stdout/stderr保留。早期四正向/两控制使用其实际归档适配版本，不冒充全套由最后版本执行。

测量版direct/health/command/Sender分别52/16/28/37拒绝及Sender3正向模型控制通过，共133/3，不是CPU/压力次数；正常版本批只跑正向重绑，没有新跑拒绝套件。140父seal在文档更新前复核193输入/268产物通过，当前四固件消费源一致；无生产变更、新构建/H/Q/硬件。

启动前沿另存startup-frontier.json：正常release/debug1/9、测量2/10个未解析函数，debug均一条初始化器间接边；测量新增configure/closure枚举。run局部帧release56/debug112 B未变，体积正常500/126、测量504/130 B；不是完整上界。下一卡仅重绑BASEPRI、枚举/初始化器/终止路径、新配置枚举、实际父前缀/首SVC/窗口及16阶段；不重做已验证PSP与运行根。完整新增64 B、运行余量/物理时延及最终1.2仍未签，证据runs/mpu-timing-lifecycle/20261028-v1。

## 69. 当前启动生命周期与支持静态预算汇合

报告142使用相同四ELF和生产输入，未改实现、布局或容量。按当前指令重验BASEPRI不选择SP、初始化器有限集合、终止调用、原子Ordering及三类初始化枚举；新增clock Error由实际DWARF生产者/消费者定位，debug不任取重复定义。release Result<(),Error>收费0..3错误及Ok=4 niche；完整配置CFG和全部调用均保留。

测量release初始化器实际BLX r8，重验BootImage私有字段offset4、布局28、entry56、memclr跨调用保存及实际布局副本装配，沿原400 B调用帧收费；debug仍80 B。旧检查器只绑定回调，新负控发现调用者前缀不在其范围后，补明确帧前缀再验，不借此改变通用分析器或旧原图。

| 条件静态阶段 B，正常/测量相同 | release | debug |
|---|---:|---:|
| run普通调用链 | 2768 | 7156 |
| run可中断子范围 | 保守使用完整2768 | 5088 |
| 首SVC校验C根 | 56 | 428 |
| Reset-main保留父帧 | 16 | 16 |
| 16阶段MSP生命周期包络 | 3828 | 7576 |
| 原MSP容量减包络，非接受余量 | 4364 | 616 |

debug窗口仍验证保存PRIMASK及恢复菱形、完整嵌套free和无清屏蔽子树；测量版把实际两个24 B汇编wrapper的全指令/目标/恢复分支纳入原检查，不把wrapper或观察子链算0。首SVC前/后MSP丢弃、PendSV PSP现场和致命重基继续沿固定架构/IRQ合同，不声称新增CPU嵌套矩阵。

汇合141的12个PSP对照与本批32个MSP阶段对照，每个冻结支持入口/阶段的保守上界差均<=64 B；其中MSP最大差仍release PendSV64 B、SVC16 B。不能将该结论写成逐动态路径或精确真实峰值差。实际四ELF重新读取七跟踪符号4088 B、kernel静态净增debug4092/release4096 B，全部位于原64 KiB内核区，MSP顶/底及8 KiB不变。新增4096 B是内核静态账，不加到MSP栈账。

本批测量31原启动拒绝和48当前帧/表/ABI/额外未知控制通过；正常版完整正向重绑通过，但未重跑拒绝套件。原适配拒绝与未检出变异样本均保存完整源码/命令/原始日志。证据runs/mpu-timing-startup/20261028-v1/facts.json绑定最终两生命周期进程及控制进程，旧普通/中间进程不是统一最终版本全量回归。

**裁决：当前冻结支持模型的静态测量预算前置满足4096/64 B，可准备有界物理校准；完整资源和运行余量不接受。** 物理频率、WFI/回绕、目标时延、实际权限/FP、分类压力/watchdog故障/1小时与完整1.2均独立；当次安全确认及校准协议先于任何设备动作。无新生产修改/H/Q/native/F，不重复静态根或扩大原容量。

## 70. 四任务参考候选的实际资源重绑定

报告160针对报告158原生protected-reference/role11双ELF，逐项复核149构建输入、ELF/map及真实身份/Reset/MSP边界，未重建或烧录。复用已有提取器取得20实际根/每profile，release218/debug3163个有尺寸函数；raw图保留全部未知，不把派生格式化/空队列条件写回全局图。旧五任务及带观察器Q图不作新候选的栈依据。

| 实际原生资源 B | release | debug | 边界 |
|---|---:|---:|---|
| Flash加载地址跨度 | 123156 | 347756 | 含向量/代码/常量/身份/数据加载，512 KiB内 |
| 内核静态地址跨度 | 27864 | 27996 | 64 KiB内，不含USER/MSP运行峰值 |
| 14具体owner | 25972 | 25972 | 原固定消息/复制/等待/授权/轮/缓存/诊断/驱动等逐符号范围/不重叠检查 |
| 其余内核静态 | 1892 | 2024 | 单独剩余账，不冒充全部逐对象归因 |

MessageBank仍37槽/11552 B载荷，参考使用28槽/9824 B；不是删除未用通道就回收整个池。原CNC RX/TX ring仍272/1040 B，共1312 B；USART1处理函数也因向量仍链接，但参考策略不使能IRQ37，不把它算作正常可嵌套IRQ。实际可用策略仍为F411四位/PRIGROUP0、SVC/UART2优先级0、SysTick/PendSV有效240，不移植Q八位拓扑。

四域合计24576 B，其余Sender32768 B保持预留且未分配；原kernel64/USER56/MSP8 KiB、arena/guard无扩容。以下几何取冻结reference manifest/生产ImageLayout，状态ABI取当前原生DWARF，不伪造ELF域描述符或宣称F411已初始化：

| 域 | arena / 栈预留 B | 数据区容量 / 已用 / 预留 B | 原生状态尺寸 / 对齐 B | 可用PSP B |
|---|---:|---:|---:|---:|
| 命令 | 8192 / 4096 | 4096 / 916 / 3180 | 908 / 4 | 4064 |
| RX | 4096 / 2048 | 2048 / 284 / 1764 | 276 / 4 | 2016 |
| TX | 4096 / 2048 | 2048 / 524 / 1524 | 516 / 2 | 2016 |
| 健康 | 8192 / 4096 | 4096 / 632 / 3464 | 624 / 4 | 4064 |

数据已用含8 B头；原生优化镜像只保留部分Bootstrap<T> DIE，缺失项不伪造。每种T的头均由两个32位指针字段组成，无内联T；共同原生头8 B/对齐4与冻结源结构对应，逐状态ABI独立核对。底部32 B guard从各PSP可用量扣除，数据预留不是栈余量或可转借池。

| 条件基本PSP B | release | debug | 可用量 | 本批依据 |
|---|---:|---:|---:|---|
| Idle | 116 | 376 | 512 | 当前实际空定时器初始化/无链接注册，回调前缀重新分析，全部直接调用保留 |
| RX | 428 | 1736 | 2016 | 当前静态入口直达reference_app::rx及全部普通callee |
| TX | 212 | 1688 | 2016 | 当前静态入口直达reference_app::tx及全部普通callee |
| 健康 | 1136 | 3712 | 4064 | 当前入口/十格式生产者/72参数、实际Record接收者/全部已限定formatter重新核对 |
| 命令 | 未闭合 | 未闭合 | 4064 | 参考STAT/协议选择改变；不移植旧SenderIo命令预算 |

上述普通链均检查可达指令无FP/CONTROL写入，按实际PendSV软件40 B、硬件32 B、最多4 B填充独立合成；SVC的MSP另算。Idle只适用fresh-init且无回调注册的参考镜像，健康只适用已逐点证明的默认格式域，不扩展到Bench、任意格式化/可信修改/DMA或FP任务。22项分析拒绝控制（Idle6、健康16）通过，不是CPU交错次数或运行峰值证明。

保留适配失败：初版错误要求每角色Bootstrap DIE均保留；健康初版绑定原镜像全部构造器，包含本配置没有的CNC实例，单纯DWARF重绑仍拒绝；改从当前ELF重新收集实际构造器后，漏收new_display的校验再次失败，诊断修复后十点/72参数及原16拒绝全部通过。没有放宽生产者数、参数数、未知成本或容量，源码/入口版本/失败stderr均在同批原目录。

下一卡只补命令：release五个fmt::write间接站点；debug另有reference_handle的枚举表，须实际生产者/默认格式/接收者和全部表分支依据。随后绑定当前完整MSP生命周期与支持边界，不直接转用旧3828/7576 B，不重复这四PSP根。所有小于容量的差额仍非接受余量；当前无参考F411、物理峰值/延迟或1小时证据，旧测量身份/静态4096/64 B也不直接签当前参考性能。

## 71. 参考命令及五基本 PSP 汇合

报告161继续使用第70节的实际双role11 ELF，无新构建/生产修改。NoSender参考命令的静态入口重新绑定当前普通调用/格式/枚举和实际PendSV基本保存，命令PSP为release960/debug3048 B，4064 B可用量内的差额3104/1016 B仍不作为接受余量。

固定源码人工审查域为reference_handle/basic/parse_error/tasks及command_output五个STAT/TASK生产者，共16点、14族、36参数；共享command_worker文件还含八个可选CNC格式点，不计入该可达域，也不伪称已从源码删除。实际Display目标只有&str/bool/u32/command_output::Value四个，不纳入旧CNC使用的usize/u16族。debug16个实际构造/36个参数均逐项核对，release另核13个Display常量站点与六个实际core::fmt::write调用的Record接收者；不是声称已逐字解码所有优化描述符，也不向任意Arguments开放。

debug reference_handle在+168的TBB并非旧handle的+174表：实际parse_command返回12 B Result，tag位于偏移0，Err标签17、ParseError位于偏移1；完整BL/sret地址、标签读取/相等分支、错误字节/栈槽到r1投影与原生DWARF对应，类型值Empty/Unknown/InvalidLed/InvalidPwm/InvalidCnc完整0..4收费。来源/台阶、表数据/映射、全部分支/原有调用及SP成本由既有具体检查器重新分析，未知不填0。

| 当前基本PSP B | release | debug | 可用量 |
|---|---:|---:|---:|
| Idle | 116 | 376 | 512 |
| RX | 428 | 1736 | 2016 |
| TX | 212 | 1688 | 2016 |
| 健康 | 1136 | 3712 | 4064 |
| 命令 | 960 | 3048 | 4064 |

其余四根复用160的同ELF/原始产物及未变来源，不重新分析。所有行仅为固定正常生产域、无FP/CONTROL写的普通代码和基本PSP现场，SVC/异常处理的MSP不混入；不保证任意可信回调/非默认格式/外部改写或测量版本。没有由更小的命令值推导CPU时限、增大其他任务栈或回收arena。

32项当前模型拒绝通过：原28项命令来源/类型/参数/接收者/默认格式/编译字面量等控制按实际16/14/36与u32域执行，另4项Err标签、错误分支守卫、索引误读和五变体缩成四变体的拒绝。不是32次真实CPU或竞争。初版已完成实际生产者核验，却仍被旧五目标formatter断言拒绝；改为当前精确四目标后通过，未放宽来源或编译字节检查，原执行/部分成果/入口版本保留。

证据runs/mpu-reference-command/20261029-v1。下一卡限当前MSP六普通运行根/实际异常入口、单UART支持拓扑及启动生命周期，不转用旧五任务3828/7576 B，也不重做当前PSP。完整资源/运行峰值、参考测量身份与4096/64 B、真实时延/故障/watchdog/压力/1小时及N/K仍未签；本轮未执行新H/Q/F，旧失败/板态保持。

## 72. 参考运行期 MSP 与启动前沿

报告162在同一role11双ELF重核六普通C根和真实异常入口。release/debug分别为SVC1468/5040、tick620/1888、UART各604/2032、切换136/764、致命诊断148/1364 B。当前只读策略及实际启动引用确认单IRQ38/4位优先级；USART1只链接，不假装使能。六正常链及致命重基七阶段条件运行期MSP包络1800/5372 B，含嵌套108 B和致命升级/NMI预留；103分析反例拒绝通过，不计CPU或实机覆盖。

启动未合成：release事务原图触及20000步，明确用同一模型/100000工作限额后21333步收敛、pending=0，调用111增至114且旧调用全保留；观察局部帧368 B，初始化回调仍未知。debug九前沿另存，当前run局部104 B不能套旧112 B。原图和容量均未改，不把分析限额当OS期限，也不据运行期包络签完整8192 B预算或运行余量。

证据runs/mpu-reference-msp/20261029-v1。下一卡仅实际启动缺口、四初始化来源、首SVC/Reset父链/debug掩码窗口；五PSP及六运行根不重复。无新构建/H/Q/F，参考测量身份/性能/压力/故障/watchdog/长稳、完整资源和N/K仍未签；旧FAIL/板态保持。

## 73. 当前参考静态启动生命周期

报告163闭合实际四image初始化来源/回调、当前启动枚举/原子/BASEPRI/终末和首SVC：release run普通链2576/debug6812 B，首SVC校验56/428 B、从run驻留120/256 B；当前debug run104 B，不套旧112 B。初始化模板均有当前机器码/类型字段依据，release通过r5分片存四对象、sl跨memclr的实际ABI核验，debug四构造器/四回调覆盖。

实际Reset/main另16 B，preinit返回不重复常驻。debug事务free的保存/恢复及645个屏蔽节点/19个嵌套恢复分支核对后，仅排除已证明屏蔽调用边，允许UART抢占的run子界4688 B。当前单IRQ38模型合成13阶段MSP包络release3636/debug7176 B，距8192 B差额4556/1016 B；支持的静态生命周期已重绑，差额不是运行余量接受、测量峰值或性能结论。

79个当前分析反例拒绝通过，初模块遮蔽与控制脚本语法失败保留。证据runs/mpu-reference-startup/20261029-v1，原图/通用分析器/生产代码/容量不改，无新构建/Rust H/Q/F。静态重绑定卡退出；下一卡转正式参考smoke/soak来源/协议离线适配，运行水位/压力/接受依据及测量身份/4096与64 B、性能/权限/FP/watchdog/长稳仍待验收，不重复未变静态根。

## 76. F411 接收错误分项记录存储

报告170当前reference双ELF/151输入：release Flash125172 B、内核静态28448 B；debug Flash350960 B、内核静态28580 B。相对169各增加64 B RAM，来自App/Cnc各一个32 B RxErrorCounters；实际ARM符号/DWARF核对8字段0..28、原子字4 B及初始全零。RX私有276 B、环容量/arena/栈/guard/消息池不变，未变更公开快照或SVC编码。

只在错误分支追加计数/首末SR，仍会改变该分支执行成本，目标开销尚未测量；不能把新记录之后的错误数量等同原失败数量。audit.json的13词固定读取布局仅离线准备，未接正式诊断、未实机执行。完整栈/MSP/运行余量/性能未签，旧受影响静态上界不直接继承；本轮无硬件操作。

## 75. UART 空等待早退后的存储核对

报告169的当前reference双ELF各150输入，storage.json核对实际加载段/分配节/符号及RX私有DWARF：release Flash122816 B、内核静态28384 B；debug Flash348944 B、内核静态28516 B；RX私有276 B、两环各532 B不变。仅测试配置的IRQ计数未链接原生固件，无新增生产缓存；arena/栈/guard/池容量未改。

此为存储核对，不继承160-163旧受影响调用链/MSP上界，不签运行余量、100 us或完整资源。新debug实机准入失败，无有效本轮运行水位/性能；修复收敛后统一重绑受影响预算，避免反复分析未变静态根。

## 74. 有序 RX 元数据存储增量

报告168最终参考双ELF/150输入的layout-final.json逐哈希核对加载段、内核分配节及实际符号/DWARF：release Flash122968 B、内核静态28384 B；debug Flash348696 B、内核静态28516 B。对比73所用旧候选，各增加520 B内核RAM，源于两RX环各272到532 B；每环仍只容纳256个字节，新增位是损坏/断点元数据，不扩大有效容量。RX私有状态276 B保持，字段由累计错误基线改为gap消费计数；arena/栈/guard/消息池均未调整。

本节只签当前存储及类型，**不直接继承旧候选的受影响PSP/MSP/启动栈上界**，也不把H/Q采样或静态RAM余量当完整运行接受。新的驱动read/IRQ及RX分支需要在接收延迟修复收敛后按9.7集中绑定受影响根；未变源的已有合同按实际输入复核，不重新开发通用分析器。新候选未烧录，完整资源、性能/压力/FP/故障/watchdog/长稳及原FAIL保持。
