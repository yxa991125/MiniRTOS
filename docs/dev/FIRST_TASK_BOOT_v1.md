# 首任务与 SysTick 启动 v1

日期：2026-10-24；归属N05/N06/N17/N18/N20。本增量把时钟启动移到可信的一次性SVC交接，不给受保护线程PROBE或重配时钟权限。**普通保护APP的main/BSP/正式构建尚未开放，实机待验收。**

## 1. 分层与两种策略

`src/arch/cortex_m/startup_config.rs`是宿主共享的纯校验；`startup.rs`配置并读取CPU/SCB状态、持有启动屏蔽和一次性时钟意图；scheduler选择/提交首任务；boot.S安装PSP/CONTROL后解除屏蔽。无业务闭包、用户函数注册、等待循环或新SVC操作。

| 策略 | 行为与前提 |
|---|---|
| Unchanged | 保持旧kernel::start的时钟所有权，不读取或重配SysTick CTRL/LOAD/CURRENT；旧可信任务/probe可以按原方式启动时钟。首次交接仍屏蔽SysTick/PendSV |
| StartConfigured | 可信BSP先设置时钟源和有效24位非零reload，counter/interrupt保持关闭；准备阶段校验，首次SVC才清CURRENT并保留时钟源启用counter/interrupt；不清ICSR pending位 |

准备只允许特权Thread/MSP，拒绝PRIMASK/FAULTMASK/已有BASEPRI，不能靠临时打开PRIMASK使同步SVC“碰运气”。优先级校验读取实际优先级字节与AIRCR.PRIGROUP，按组优先级归一化阈值，SVC必须严格高于SysTick/PendSV的屏蔽组；无可用抢占组或只靠子优先级区分时拒绝。未实现的低优先级位由硬件读0处理，不假定所有平台实现同样位数。准备后可信代码不得修改分组、这三个异常优先级或已选SysTick配置；应在允许发布前等待者/IRQ完成请求出现之前取得准备值。

分组和异常处理依据：[Arm Cortex-M4 Generic User Guide](https://documentation-service.arm.com/static/5f2ac76d60a93e65927bbdc5)的2.3.6、4.3.5节；位数分解对照[官方CMSIS NVIC说明](https://arm-software.github.io/CMSIS_6/latest/Core/group__NVIC__gr.html)。实现中的阈值取整是保证SVC不受启动屏蔽影响的保守策略，不用子优先级替代抢占组。

## 2. 一次性交接

```text
phase0：尚未准备，特权Thread/MSP
  -> prepare：上下文/优先级/时钟校验，设置BASEPRI -> phase1，返回不透明Prepared
  -> 发布前完成镜像/资源全量预检与初始化
  -> start_prepared：选首任务/检查初始帧，arm消费Prepared -> phase2
  -> SCHED_STARTED/BOOT_PENDING，安装首域MPU，SVC 0
  -> 原BOOT_PENDING一次性校验 + startup验证，按策略启用时钟 -> phase3
  -> boot.S重置异常MSP，加载首任务软件现场，设置PSP/CONTROL
  -> BASEPRI=0 + 屏障 -> 异常返回或处理已挂起SysTick/PendSV
```

phase3表示启动SVC已验证，不是任意高优先级ISR据此认定PSP已安装的公开同步协议；`completed`仅用于当前可信验证观察。一般任务的SVC仍走原完整帧/来源/授权分派，不能重用MSP启动路径。新机制不修改现有优先级、时间片或普通等待的截止语义。

Prepared字段不可构造，且不允许跨线程传送；arm只允许原特权Thread/MSP，消费后不执行Drop。取消未arm的准备会恢复BASEPRI=0，但必须仍在同一启动上下文、屏蔽值未变且没有挂起PendSV；否则停机，不把PendSV清掉或将它释放到未初始化的PSP。该取消不是任务退出/恢复协议，启动内部失败仍按既有fail-stop边界处理。

## 3. 生产装配顺序

kernel配置/准备/提交门面允许在任务/资源发布前校验时钟，而不是启动watchdog之后才发现时钟配置错误。顺序示意，不是新构建命令：

```rust
let tick = kernel::TickConfig::for_frequency(board.sysclk_hz(), kernel::TICK_HZ)?;
kernel::configure_systick(&mut cp.SCB, &mut cp.SYST, tick)?;
kernel::init();
kernel::set_reset_reason(board.reset_reason());
kernel::init_protection()?;
let prepared = kernel::prepare_start_with_systick()?;
let ids = protected_boot::register()?;
// Trusted boot may record the returned identities here.
kernel::start_prepared(prepared)
```

实际调用者处理各层分类错误；取得Prepared不预留任务槽或授予任何任务服务权限，错误返回由原整批事务保证。不能把“已准备启动”当作允许从Handler或非特权线程调用可信初始化。`start_with_systick`是已准备好全部资源的可信便捷入口；需要发布前失败保证的APP装配使用上述两阶段门面。

QEMU command-worker与boot-pending均直接使用生产register和五个生产入口，不替换命令入口、不设置任何Domain原型权限。测试设备/peer与pid1可信保留任务仍仅在fixture，普通板卡main和硬件初始化不能由这两个用例替代。

## 4. 必需断言与边界

- 宿主校验上下文、掩码、时钟位/reload、分组与优先级组合；旧策略不解释或改写调用者时钟配置。纯校验不是CPU异常时序证明。
- boot-pending在实际SCB上验证错误优先级/分组、PRIMASK、BASEPRI、运行counter/interrupt、零reload、重复准备和取消恢复；ISR与运行中的可信PSP线程不能重新准备启动。
- 同时挂起真实SysTick和PendSV后，准备阶段tick和实际切换计数仍为0，两pending位均在；随后走同一首任务提交和SVC，不直接调用IRQ或软件递增tick。
- 首个PendSV的真实PSP等于首任务初始基本硬件帧，PC仍为生产BootImage trampoline，且调度器没有另发PendSV请求；因此不是后来任务阻塞/时间片到期掩盖了丢失的初始pending。首个SysTick与PendSV都观察到已验证SVC和解除BASEPRI。
- 不要求首个切换必在tick0或1：较早到达/优先处理的SysTick可先服务多次。用初始现场和请求计数判定交接，不把逻辑tick当实机时延或放宽为“最终发生过切换”。
- 保留旧13+1调度契约、MPU正反向、基本/扩展浮点现场和业务用例。默认五个APP仍创建基本帧；静态Domain::FPU授权任务按[浮点上下文v1](FPU_CONTEXT_v1.md)创建完整初始化的扩展帧，首次启动恢复可选高FP状态。不能把默认基本帧布局用于所有恢复现场；完整N18及F411矩阵仍须单列验收。

执行结果、原失败、源码/ELF与运行索引见[报告28](MPU_NATIVE_VALIDATION.md#28-首任务时钟与挂起异常交接-2026-10-24)。本批不关闭完整N/K组；普通main/BSP/构建身份、完整PSP/MSP/性能和F411仍待验收。正常watchdog与专用故障停机策略不改变，未执行烧录。

## 5. 停止时钟配置与显式 MPU 初始化

TickConfig的字段不可由调用者任意构造。from_cycles接受2..=16777216个核心周期，对应非零24位reload；for_frequency要求实际核心频率可被tick频率整除，拒绝零分频、非整除、周期不足和超范围，不截断或悄悄改变tick频率。QEMU使用固定周期构造器，不能把模拟周期当作F411频率测量。

configure_systick只允许尚未准备启动的特权Thread/MSP，在配置写入前检查执行上下文、阶段、PRIMASK/FAULTMASK/BASEPRI、counter/interrupt关闭及实际PRIGROUP是否能支持目标异常优先级。配置目标为SVC=0、PendSV=0xFF、SysTick=0xFE（未实现位由硬件处理），启用MemManage/BusFault/UsageFault，选择核心时钟并写入已验证reload/清CURRENT。它不启用counter/interrupt、不改PRIGROUP、不写ICSR，不清除挂起异常。CSR读取本身的COUNTFLAG语义按硬件处理；“拒绝无配置写入”不承诺运行计数器或硬件状态静止。

生产main已从BSP的实际sysclk_hz构造TickConfig，通过kernel固定门面调用同一架构配置。非MPU可信APP/Bench仍由原启动代码启用SysTick，kernel::start保留Unchanged策略；MPU专用配置不再先启用再关闭时钟，而是在内核初始化后显式init_protection、发布前取得Prepared，最后一次性SVC启动时钟。MPU初始化不再藏在probe镜像描述或各QEMU任务夹具中；专用“不初始化MPU时创建必须拒绝”的用例在显式初始化前执行，其余创建检查在初始化后执行，原断言保留。

QEMU也使用同一配置实现；原九个base用例沿显式MPU初始化/准备/注册/提交路径，其他已有夹具保持各自时钟启动策略。boot-pending增加六次实际配置拒绝：无抢占组、PRIMASK、BASEPRI、counter已开、interrupt已开、已持有Prepared；每次核对CTRL有效位/LOAD/三个异常优先级/故障使能未被改写，修正后可配置且仍停止。原十次prepare拒绝与已挂异常断言独立保留，不合并成同一计数。

QEMU现在与生产main一样启用UsageFault，未授权FP指令应由异常6报告NOCP/HFSR=0，而非旧快照中的HardFault升级；地址无效标志和CPACR拒绝规则不变。正常五任务main调用、正式保护APP配置、实际USART/IWDG、完整PSP/MSP和F411验收尚未交付，不由该核心配置路径代替。

## 6. 真实镜像与初始参数绑定

boot-pending在register返回后、安装首任务前观察五镜像的typed入口/状态、TCB及完整基本初始帧，随后保留原首PendSV的PSP/PC断言并核对R0=命令域初始化头；此刻五头的8 B快照必须未变。宿主另实际调用生产trampoline核对回调与私有状态；两者分别验证Rust头到回调传递和CPU启动交接，不能互相替代。

可信观察和回执仅在QEMU测试文件中，不执行用户注册回调或添加任务侧权限。负向预期/副本对照不意味着内核禁止任务改写自域头，typed DWARF/ELF身份也不是运行期控制流或完整栈证明。正常main/BSP、扩展帧完整矩阵、MSP/性能/F411仍待验收；样本与原debug哨兵失败见[报告41](MPU_NATIVE_VALIDATION.md#41-五镜像初始化绑定与首交接观察-2026-10-24)。

## 7. 外部 IRQ 启动配置

configure_irqs是crate内的可信启动门面，不是任务SVC。IrqPriority使用NVIC原始左对齐优先级字节，不能把CMSIS的逻辑优先级直接当原始字节。纯校验与宿主共享；实际IPR/ISER/IABR/ICTR访问仅在架构层，BSP只描述PAC中的设备编号与NVIC_PRIO_BITS。

调用须处于phase0的特权Thread/MSP，PRIMASK/FAULTMASK/BASEPRI为0且PRIGROUP为0。先检查3-8个实现位、ICTR所给容量上界（最多496）、编号、低未实现位和重复项；再在临界区检查全部目标均未启用/活动，最后写全部IPR并执行DSB/ISB。所有可恢复错误在IPR写入前返回。回读不匹配说明硬件/描述契约失效，停机而不返回半配置可重试成功。ICTR按32路银行报告，不确认银行内保留编号，BSP仍须使用有效PAC设备。

该函数不重设PRIGROUP、NVIC使能/挂起、SysTick或核心异常。F411保护BSP在两UART初始化前安装USART1=37/USART2=38、位数4、原始优先级均0；这使原复位值成为显式策略，兼容可信BSP不调用新门面。随后configure_systick仍设置SVC=0、SysTick=0xFE、PendSV=0xFF；F411实现4位时后两者有效字节均0xF0，同级不互相抢占。UART与SVC同组0，不代表NMI/HardFault或其他未登记IRQ不能嵌套；完整预算及实际寄存器值仍需单独取证。分组和编码依据为[Arm官方CMSIS NVIC说明](https://arm-software.github.io/CMSIS_6/latest/Core/group__NVIC__gr.html)与[ST PM0214](https://www.st.com/resource/en/programming_manual/pm0214-stm32-cortexm4-mcus-and-mpus-programming-manual-stmicroelectronics.pdf)。

boot-pending的独立配置阶段在真实NVIC上预置两个不同优先级和禁用状态的外部pending，验证9次拒绝（位数、末项编码/范围、重复、分组、两种掩码、已准备、末IRQ已启用）及合法写入。拒绝后比较IPR/ISER/ISPR、核心分组/异常/时钟和掩码；已准备场景另带真实PendSV/SysTick pending。成功只改变目标IPR，保留外部pending，测试再明确清除自己的刺激。原六个核心配置拒绝先于本阶段，十个准备拒绝、挂起异常交接和五生产worker在其后继续，均保持独立计数。

结果归报告43。此测试没有触发物理UART IRQ，没有覆盖IABR活动路径的独立刺激、FAULTMASK或所有嵌套组合；不据此关闭N06/N18，亦不替代普通保护APP与F411验收。

## 8. 完整中断策略的准备与提交检查

F411保护BSP现在提供只读静态`InterruptPolicy`，描述4个优先级实现位及USART1/2原始优先级0。`prepare_start_with_interrupts`将该描述交给架构层；内核不依赖具体BSP类型，不由策略校验器修复寄存器。现有通用`prepare_start_with_systick`保留旧契约，不能把旧入口通过当作完整策略通过。当前板卡实际调用者仍是mpu-probe，普通保护APP守卫未开放。

完整策略在原上下文/时钟校验外要求：

| 项目 | 必须满足 |
|---|---|
| 分组与核心优先级 | PRIGROUP=0；SVC、MemManage、BusFault、UsageFault、DebugMonitor原始字节为0；SysTick/PendSV分别为0xFE/0xFF按声明位数屏蔽后的字节，F411均为0xF0 |
| 故障与线程规则 | 三类可配置故障均使能；CCR.STKALIGN=1，NONBASETHRDENA/USERSETMPEND=0 |
| DebugMonitor | DEMCR.MON_EN/MON_PEND/MON_STEP/MON_REQ均0；不禁止无关TRCENA位 |
| 外部IRQ | 检查ICTR报告的全部银行；使能集合恰为两个声明IRQ、活动集合为空、各声明IPR正确；编号及编码合法且不重复 |
| 挂起请求 | 不拒绝或清除外部pending、SysTick/PendSV pending；既有请求仍须交给正常启动现场处理 |

准备在短PRIMASK临界区内读取策略，全部可恢复错误先于phase发布和BASEPRI写入返回。Prepared保存静态策略引用及准备时的核心/时钟快照；只读`check_interrupts`可在调用者已有PRIMASK临界区内复核中断策略，不能单独证明SVC可进入。最终提交由第11节的独立检查负责；此时调度器已选择首任务，失配按内部启动失败停机，不宣称回滚已发布任务。提交临界区退出后仍依赖可信启动代码/ISR遵守策略，不是持续运行期审计器。

QEMU boot-pending对可实际写入的17种非法状态逐一拒绝，另外在准备后分别改动故障优先级和额外IRQ使能，验证两次复核拒绝、无配置写入及真实挂起请求保留。原6次核心配置、9次IRQ配置、10次准备拒绝和生产五worker交接均独立保留。活动IRQ由宿主位图边界覆盖，尚无独立CPU活动状态刺激；`arm`失配停机分支尚未单独制造CPU负向样本。

当前QEMU实际保留SysTick=0xFE/PendSV=0xFF字节，fixture显式将其配置为F411策略要求的0xF0/0xF0并回读，生产校验没有放宽。DebugMonitor使能写入则读回0，不能构造该负向硬件刺激；输出`UNSUPPORTED_INTERRUPT_POLICY`且结果元数据标为`unsupported-required-F411`，不算该格PASS。纯谓词有宿主测试，实际F411刺激仍待验收。原始失败、修正及回归索引见报告44；不据此签收完整MSP或普通APP。

## 9. 普通启动调用者与首次SVC的MSP

守卫下的protected_startup::run现在编排实际五任务注册及提交；probe共用其initialize前置，原未初始化MPU拒绝刺激仍在initialize返回后、MPU初始化前。原普通APP编译守卫不删除，正常固件尚不能选择该run。两个新函数在link-only中单独保留，序言及阶段驻留见[资源第11节](MPU_RESOURCE_BUDGET_v1.md#11-正常启动编排与阶段驻留)。

bootstrap SVC的调用者仍是特权Thread/MSP，其硬件帧及boot.S的8 B临时保存先计MSP，校验返回后才重置MSP并恢复未来任务PSP。启动代码FPCA未被禁止时还须考虑扩展硬件帧；五任务的基本初始帧不决定启动者现场类型。运行期Thread/PSP异常保存与此分开，不能用现有72 B任务初始帧预算替代启动MSP链。

本批不修改boot.S/PendSV/MPU/时钟与优先级策略；QEMU旧89项CPU输入未变，可复核复用其既有覆盖，但它们不包含新的生产编排模块。新H流程测试和native构建不代替该新入口的CPU/实际BSP/F411验收，只有N01关闭。

## 10. 生产编排的真实 CPU 交接观察

报告46的protected-startup新Q组已纳入生产编排模块，旧89输入复用口径不再用于该新组；当前正式矩阵92输入/25组/70次。真实kernel路径的Q门面只添加固定观察，BSP采用明确的QEMU八位优先级/测试I/O模型，不修改F411生产策略、MPU或汇编。

成功选择0/6先由生产initialize取得core外设、配置停止的时钟并初始化内核/复位原因，再执行实际MPU/prepare/register/start。五任务从真实SVC/PSP运行，不由fixture直接调用entry；第一次真实tick要求启动完成、BASEPRI=0。选择6预置真实SysTick/PendSV，交接前仍pending且tick/switch均0，首实际切换必须仍是原基本帧PSP及trampoline PC/R0，且调度器没有另发请求；不强迫固定tick值。

五个预期初始化停止独立验证来源/阶段/错误及未发布状态；Q捕获后退出，不模拟unwind回滚或稳定故障停机。新组不覆盖实际F411的四位优先级、物理USART/IWDG、完整晚期arm/活动IRQ/故障矩阵或首SVC完整MSP峰值。各任务仍无FPU/PROBE授权，原浮点专项独立保留，普通APP守卫不开放。

## 11. 最终提交的来源、掩码与时钟快照

`PreparedConfig`在准备时捕获有效BASEPRI、PRIGROUP与三个核心优先级的精确字节；配置时钟模式另保存LOAD与CLKSOURCE。最终检查适用于所有Prepared，包括没有板级策略的兼容入口，不再由可选策略是否存在决定是否检查启动上下文。

`check_commit`是只读预检：先检查特权Thread/MSP，再在短PRIMASK临界区读取实际配置；校验的是进入临界区前调用者的PRIMASK。必须PRIMASK/FAULTMASK为0、BASEPRI等于token持有值、核心优先级/分组与捕获值一致。允许启动代码FPCA，不将基本任务初始帧误当启动者现场类型。配置时钟必须仍停止计数与中断，LOAD/CLKSOURCE不得改动；分别返回ClockAlreadyRunning或ClockChanged。Unchanged兼容模式不读取或接管调用者的SysTick配置。读CSR有硬件COUNTFLAG清除副作用，不承诺保持该动态状态位。

`arm`不依赖调用者先执行预检：在同一个PRIMASK临界区内重新验证并发布BOOT_MASK/START_CLOCK/phase2，失配在生产架构代码中停止。成功后恢复进入时的PRIMASK，保留BASEPRI及已有PendSV/SysTick挂起请求；不修复寄存器、不提前运行时钟。NMI/HardFault或提交后可信代码破坏配置仍不在此原子区保证内，不能据此宣称持续审计。

报告47保留旧实现晚期PRIMASK导致首次SVC升级HardFault的CPU反例。新增7-15九参数在全部五任务/服务已发布且watchdog已启动后修改一个配置，先核对预检错误及无修复，再调用真实start/arm；停止时首任务已选择但SCHED_STARTED/BOOT_PENDING尚未发布，tick/switch/feed为0，真实pending和五个初始化头保持。此为晚期fail-stop，不是前期事务回滚；Q观察后退出仍不等于产品稳定停机、实际IWDG复位或完整故障矩阵。

## 12. 首SVC校验子链的资源依据

报告50在同一生产native link-only ELF中核对`__cortexos_validate_bootstrap`及其全部普通被调函数。仅为三个debug原子TBB和两个release断言包装补具体指令依据，不改生产代码、自动图或通用分析器。包含断言/调试前置检查的保守软件上界为release56 B/debug428 B；相对启动Thread当前MSP，计入硬件基本/扩展帧、最多4 B填充及boot.S的8 B前缀后分别为100/172 B和472/544 B。

校验返回后先释放8 B前缀，再重置MSP并加载未来PSP现场，不能将未来任务的整个初始帧再累计进MSP。校验失败进入panic-halt时不会执行该复位；失败分支的软件保存已保守计入，但其更高异常、故障或watchdog复位不是本子链的证明范围。完整父链、8 KiB峰值与F411水位仍待验收，固定ELF结果不能自动外推后续普通固件。明细见[资源第16节](MPU_RESOURCE_BUDGET_v1.md#16-首svc校验链的具体elf依据)。

## 13. 启动提交驻留父链

报告51在同一native ELF核对prepared-start普通调用链及首SVC的真实父子BL。相对run入口，SVC时仍驻留的run/kernel/scheduler合计release112 B/debug264 B，含首SVC校验/硬件场景后基本/扩展阶段为212/284 B与736/808 B。完整提交普通软件链另算，两个阶段取最大得到304/1232 B，不把两个峰值相加。

初始化/注册函数此前已经返回，不能重复叠加其帧。成功交接复位MSP后才清BASEPRI，因此后续pending SysTick/PendSV不再与旧启动父帧同驻留；复位前的IRQ/更高异常和失败停机另计。普通main守卫、实际Reset/main父链、初始化/注册及运行期完整预算和F411验收仍保留，明细见[资源第17节](MPU_RESOURCE_BUDGET_v1.md#17-启动提交父链与阶段合成)。

## 14. 注册阶段的普通调用资源

报告52核对固定native五镜像注册普通链，并将预采样及健康/watchdog安装移出持有策略副本的深层帧，仍保持整个启动事务和预采样先于watchdog。正常无trace hook绑定下，从run入口计注册阶段release2760 B不变，debug7756 B降至7156 B；错误/panic分支保守计入，不是运行峰值或溢出测量。

注册返回后再进入prepared-start，两阶段应取最大值，不能把7156 B与首SVC阶段808 B相加。实际Reset/main父链、initialize、注册阶段IRQ/NMI/故障及后续Handler预算必须另验；正常main守卫、完整8 KiB MSP和F411验收仍保留。具体合同、原图缺口及限定见[资源第18节](MPU_RESOURCE_BUDGET_v1.md#18-五镜像注册普通链与健康安装深度)。

## 15. 初始化与当前Reset前缀

报告53补生产initialize普通软件链：release500 B/debug4328 B，含run驻留548/4440 B；保护F411启动横幅改为固定160 B载荷，不改变字段、整数格式或换行。普通软件检查包含HAL初始化与错误分支，UDF/BKPT/SVC及异步IRQ的硬件处理成本另计，不以其证明启动时间或8 KiB峰值。

实际Reset自身无软件帧，DefaultPreInit使用8 B临时帧并在调用main前返回；当前main包装8 B仍进入link-only halt。整个run的准备阶段尚有BASEPRI写入与compare-exchange表分派缺口，合成明确失败并保持null；不能借初始化/注册两个已证明子链跳过这些代码。正常main父链、阶段嵌套及F411仍待验收，具体PC与预算见[资源第19节](MPU_RESOURCE_BUDGET_v1.md#19-初始化普通链与实际reset前缀)。

## 16. 准备阶段与整个普通run

报告54对同一ELF补BASEPRI写入的恒定SP/完整调用依据，以及u8 compare-exchange的25种Ordering组合与两个panic出口。整个run普通软件上界2760/7156 B，prepare_checked子链184/1000 B；与首SVC基本/扩展阶段取最大仍2760/7156 B。准备阶段会改变异常屏蔽，并非无副作用，但确切指令不切换MSP/PSP或CONTROL。

这是完整普通软件根，不是完整异常栈。普通main仍未构建开放，当前link-only包装不可外推；更高IRQ/NMI/故障、BKPT/UDF处理与PSP/实机水位仍待验收。旧run-gaps/null失败不改写，具体字节、遗漏调用的恢复和复用边界见[资源20](MPU_RESOURCE_BUDGET_v1.md#20-整个run普通软件链与准备阶段)。

## 17. 正常IRQ与启动可中断窗口

报告55补普通SysTick、UART1/2和切换C链，PendSV的8 B MSP汇编前缀单列；向R0所指PSP的任务现场不得重复计MSP。基本/扩展任务保存76/212 B只含上下文，不是完整PSP预算。

F411四实现位下SysTick/PendSV同为0xF0、UART1/2为0，同级不互相抢占。有效PSP建立后，SysTick+UART局部MSP贡献928/3360 B，PendSV+UART792/2672 B，含最大108 B嵌套硬件帧，不涵盖SVC/故障/NMI。

启动run与UART粗叠3408/9056 B，debug尚不能以此证明8 KiB足够，但也不是实测溢出；PRIMASK事务内深层与可中断阶段要分开核算，实际普通main仍缺。全局预算/峰值保持false，不增加异常栈或放开APP守卫。指令依据和后续窗口任务见[资源21](MPU_RESOURCE_BUDGET_v1.md#21-普通irq链与pendsv分账)。

## 18. 注册屏蔽体与事务前构造

报告56对旧debug ELF验证外层注册体及19个嵌套free不会清除已有PRIMASK，排除其646个普通可达函数时仍保留外层24 B与祖先帧。UART可中断普通run为6700 B，叠加现场/UART仍8600 B，最深处在事务前的权限构造，而不在被排除的注册体。

当前改为局部常量空PolicyBuilder，继续原完整授权/错误检查，不把权限构造移进更长临界区。新debug原1168 B运行时构造帧不再被调用，policy局部2592 B未变；没有据此推算新整体栈界。旧地址合同要在新ELF重验证，普通APP守卫、完整预算/峰值、SVC/故障/PSP及F411门槛保留，见[资源22](MPU_RESOURCE_BUDGET_v1.md#22-启动可中断窗口与常量权限构造器)。

## 19. 当前ELF的首交接与UART窗口

报告57已对当前两ELF重新核对普通run/首SVC/IRQ及debug PRIMASK窗口，首次SVC向量与两个入口别名一致；原子分派、有限初始化器、NoHook和全部实际调用亦重新检查。首SVC基本/扩展阶段仍212/284 B和736/808 B，与普通run取最大仍2760/7156 B，不叠加已经返回或已复位的旧帧。

debug从run入口计的普通UART可中断部分5868 B，连同最大108 B现场及1792 B UART为7768 B，普通run与该窗口取最大不增。此为当前重新合成的部分界，不是旧值减法、完整启动/MSP签收或实测余量；正常main仍受守卫限制，SVC/故障/NMI、完整PSP和F411待验收。详见[资源23](MPU_RESOURCE_BUDGET_v1.md#23-当前elf的普通链与uart启动窗口)。

## 20. 运行期SVC不重走启动交接

报告58核对当前SVCall实际向量与PSP运行期分支：只将PSP及EXC_RETURN传给系统调用C根并尾跳，MSP软件前缀0 B，不复位MSP或执行首交接。运行期普通链为release1412 B/debug5040 B，调用任务的硬件帧在PSP；这与启动MSP上的首SVC阶段212/284 B和736/808 B分开，不叠加已经返回/复位的启动父帧。

实际四故障汇编无额外软件分配，但也不重置MSP，故障Rust/通用格式化仍未知。NMI实际为8 B默认停机体，无新RAM现场或恢复保证；给从run入口计的普通/UART再加一次最大NMI得到3524/7884 B，仍不是含故障/正常main/全嵌套的完整8 KiB预算。未修改启动汇编、优先级、布局或APP守卫，完整PSP、CPU边界及F411继续待验收，详见[资源24](MPU_RESOURCE_BUDGET_v1.md#24-运行期svc与实际异常入口)。

## 21. 固定故障输出与当前ELF范围

报告59替换的是生产MPU_FAULT的通用格式化，不改变首SVC、MSP复位、时钟/pending或调度策略。新ELF故障C普通链148/1364 B，无可达格式化器/未知间接调用，固定文本保留原字段与共享轮询预算。此子链仍须叠加实际故障时驻留的启动/Handler父帧与硬件现场；当前没有应急栈切换，RAM先发布不等于完整8 KiB保证。

此前第19-20节的run/SVC/UART数值归报告56固定ELF；本次重链接后其他具体地址合同尚未重新绑定，不能直接拼接为当前完整预算。普通main/完整PSP/异常嵌套和F411继续待验收，普通APP守卫不变，见[资源25](MPU_RESOURCE_BUDGET_v1.md#25-固定故障文本与新elf故障链)。

## 22. 致命故障与启动MSP父链

报告60重新核对当前run/首SVC/IRQ/UART窗口及运行期SVC/故障合同。普通切换/首SVC语义不变；仅四类致命故障在保存原帧指针和EXC_RETURN后将MSP重基到既有链接顶部，再进入不返回的诊断。这是丢弃旧MSP父链，不是保存后准备恢复，不运行旧帧析构，也不保证旧MSP帧内容仍可读取。PSP及规范任务帧的安全读取规则保留。

从run入口计并保守包含重基前两层故障硬件帧和NMI，限定合成界为3740/8100 B；原未重基8628/9356 B样本保留。正常main父链和完整PSP尚未签收，不能将92 B差额称系统余量。Q新增真实Thread/MSP及IRQ Handler/MSP的F9/F1深栈场景，仍不是完整异常矩阵或F411水位/停机保证，详见[资源26](MPU_RESOURCE_BUDGET_v1.md#26-致命故障msp重基与限定预算)。

## 23. 静态业务入口与现场分账

固定五任务现首次进入`enter_static<T>`，其类型关联常量指向原worker，不再从可写启动头加载entry回调。R0仍为原header.start，state仍来自同一头；初始帧、CONTROL/EXC_RETURN、首SVC与PendSV汇编、优先级和时间片策略未改。旧可信动态入口保留独立兼容语义。

新native ELF核对全部五个类型化入口与实际直接BL。RX/TX从该入口开始的完整普通软件链为release376/136 B、debug1764/1612 B；成本已含入口驻留，不再另加旧32 B前缀。基本现场76 B或最大扩展现场212 B可用于后续候选计算，但本批未签收CPU现场合成、完整PSP、正常main或水位，不能把这两个数直接当作最终栈预算。首启动帧在异常返回时释放，也不得与运行帧重复计费。

本次重链接后，报告60的run/IRQ/SVC/故障MSP具体合同未重新绑定；其旧3740/8100 B保持历史作用域。继续补当前ELF剩余三任务/Idle、正常main与CPU边界，不扩大栈或开放普通APP，详见[资源27](MPU_RESOURCE_BUDGET_v1.md#27-静态任务入口与普通psp子链)。
