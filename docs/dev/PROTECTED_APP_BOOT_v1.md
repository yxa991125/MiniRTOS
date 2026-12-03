# 五任务保护 APP 装配 v1

日期：2026-10-26。归属：N02-N06/N14-N17；第13节更新当前开放门槛及独立固件身份，前文保留各装配增量的适用范围，**不是普通保护 APP 已开放或 F411 已验收**。编译守卫保留，默认 APP/Bench 仍可信。

## 1. 代码边界

| 模块 | 职责 | 信任与限制 |
|---|---|---|
| `src/protected_app_config.rs` | 12个对象、七通道、两UART绑定、逐角色操作授权、RPC/健康身份 | 纯安全Rust，无硬件/内核内部访问，不保存业务状态；只经kernel门面使用描述类型 |
| `src/protected_app.rs` | 五个生产入口与固定ServiceIo句柄装配 | 安全任务侧代码；每入口检查实际非特权Thread，随后调用原run，不依赖PROBE或固定pid |
| `src/protected_boot.rs` | 类型化镜像描述、候选身份预览、策略生成与整批提交 | 可信启动模块；通过kernel门面，不运行用户业务或接受SVC回调；正常images的原型permissions均为0 |
| kernel/架构层 | 上下文/配置预检、原地初始化、MPU/等待/授权/设备服务 | 既有实现边界不变；应用入口不能借装配绕过校验 |

`protected_boot::images`的五次unsafe仅履行已有BootImage::zeroed的类型证明：RxPrivate、CommandPrivate、TxPrivate、HealthPrivate与SenderPrivate及嵌套状态均为零有效字段，没有引用/非零约束字段。描述阶段不写RAM；初始化由已预检的内核执行，不在MSP构造Sender作业。该模块是可信启动代码，不把unsafe引入五个业务worker或平台门面。字段/类型变化时必须重新审查该前提。

## 2. 正常装配路径

```text
可信板级启动：初始化BSP/内核/MPU，保持启动事务期间时钟策略明确
  -> protected_boot::register
     -> images：命令/RX/TX/健康/Sender，优先级1/2/3/4/5
     -> publish：kernel::plan_protected_images
     -> TaskIds::new：拒绝Idle、越界和重复身份
     -> Manifest::new：只产生小型路由/健康元数据
     -> commit：按真实身份构造只读授权策略
     -> kernel::create_protected_health_system
        -> 重验身份/镜像/所有资源 -> 初始化/发布 -> 采样预热/心跳/watchdog
  -> 可信启动选择首任务/安装MPU/一次性SVC
  -> 非特权protected_app入口 -> 同一生产worker/ServiceIo
```

普通main未接通这条路径，正式构建尚无普通保护APP参数；不能照此示意路径声称已有可执行构建命令。首任务/时钟的两阶段内核交接现已实现并接入QEMU，见[启动v1](FIRST_TASK_BOOT_v1.md)；实际BSP/正常main与配置身份、完整预算及2.6节门槛仍须交付。本装配模块不擅自启用SysTick、修改优先级、重置内核或删除守卫。

`publish`只接受本crate可信启动中的镜像描述，最终校验仍是内核事务，不是受保护注册API。预览不预占槽位；提交时若身份变化，返回IdentityChanged，调用者必须重新构造绑定，不能沿用旧授权。Image/Policy/Boot错误分开；提交后内部不变量或watchdog后端失败仍按既有策略停机，不承诺回滚已经发布的内部故障。

策略表不放入Manifest：它是较大的值，若随多个Result/map_err在debug调用链保留会耗尽MSP。路由/健康构造先结束，独立commit用match取得唯一策略值再提交；没有新增静态暂存池或扩大MSP。这是局部栈收敛，不是全部调用链的最坏界证明。

## 3. 身份、资源与授权

角色顺序固定不等于槽号固定。TaskIds只由校验过的五个真实候选身份构造，字段只读；健康members、唯一manager、两个RPC服务器/客户端掩码均从这些身份生成。已有其他**可信**任务时可以占用槽位；若还有清单外受保护成员，既有HealthSpec全成员校验会拒绝，不默默遗漏其健康义务。

七通道保持深度/载荷：命令8×192、Sender请求8×192/回复1×192、可靠8×512、诊断8×512、RX请求2×16/两个客户端回复2×32；合计37槽/11552 B。两UART为App/CNC，health为1000 ms心跳/1500 ms watchdog。没有新增业务缓冲、消息池或第三个RPC服务，每任务全局最多一个未完成RPC。

共同授权是ClockNow/ClockSleep和HeartbeatOwn。其余逐角色授权可直接对照配置policy函数；没有Signal、ClockYield、UartDrain等“为了方便”的全量赋权。Sender只额外读AppUart统计判断Bridge可用，不能借此读App RX或写App TX。LogSubmit按既有静态角色清单授予命令/RX/健康/Sender，业务循环只按自身需求使用；TX唯一消费两输出通道，健康唯一请求条件喂狗。

## 4. C01-C20 调用来源账

下表是本批生产装配/worker源码的来源盘点，不替代完整恶意参数、可信旧API和F411链接/运行审查。ABI号取[ABI v1](MPU_SYSCALL_ABI_v1.md)。各ServiceIo只调用kernel任务门面，平台固定可信后端由内核服务调用；没有把Io trait方法注册到SVC执行。

| 契约 | 生产路径/ABI操作 | 可信或拒绝边界 |
|---|---|---|
| C01 时钟/调度 | 五worker ServiceIo，1/2 | 不授权3；不直接调scheduler或依赖yield保证低优先级运行 |
| C02 自心跳 | 五ServiceIo，23 | 身份取current，不允许外部pid；注册在启动HealthSpec |
| C03 App输入 | rx_worker_services，13 Poll | 不向RX开放clear/event状态；有限睡眠使统计服务有检查点 |
| C04 UART统计 | RX/命令/健康及Sender只读，17 | 无ring引用；Sender新增只读需求仅为Bridge readiness |
| C05 完整命令/积压 | RX发送6、命令接收7、命令/健康查询8 | 私有行完整复制，不传CMD_POOL索引 |
| C06 RX业务统计 | rx_stats_services，9-12 | 命令/健康各有邮箱；命令与Sender调用串行，不假造共享原子计数 |
| C07 LED/PWM | command_worker_services，27/28 | 固定操作/受检标量；不返回设备对象或承诺物理输出已验 |
| C08 健康/trace | command/health ServiceIo，25 | 复制DTO，格式化留在线程；不调用旧Logger闭包 |
| C09 任务/栈快照 | command/health，26；health另用29 | 只读缓存和有界采样，不返回SP/TCB或运行时旧全扫描 |
| C10 条件喂狗 | health_worker_services，24 | 唯一manager，内核检查全部成员；BSP start只在可信启动 |
| C11 载入/清除 | command编解码→9/12→Sender10/11→Engine | JOB只在Sender域，不从命令调用旧全局setter |
| C12 运行控制 | 同上，业务控制操作 | 已提交回复超时明确结果未知，不重执副作用 |
| C13 link/原始回应 | command/RPC→Sender事件序列 | Bridge fallback先读复制快照；不读取共享transport变量 |
| C14 Sender状态 | command/RPC快照→cnc_output/command_output | 一个副本生成报告，数字/布尔loading协议差别保留 |
| C15 CNC UART | sender_worker_services，13/14/17 Poll | 行和CR一次提交；无UART等待忙循环或旧CncUart getter |
| C16 App TX | tx_worker/output_services，14/16 | 私有单记录、精确空间有限等待；实际排空由固定可信IRQ路径，不给TX UartDrain权限 |
| C17 可靠回复/CNCOUT | command/Sender6→TX22 | 保留整记录、背压不提前记账；结果未知业务与未提交记录重试分开 |
| C18 诊断 | rx/health等任务侧格式化→19→TX20 | Poll满时计丢弃；不是with_logger/用户fmt在Handler执行 |
| C19 共享锁/队列 | 上述复制服务替代 | worker与新装配不依赖旧SyncMsgQueue/IrqMutex/CORE/JOB；旧可信APP另保留 |
| C20 特权杂项 | 无APP SVC授权 | 创建/删除/改优先级/回调/raw console不加入manifest；BootImage入口仅可信启动描述，不是用户可注册回调 |

## 5. 本批验证与剩余门槛

- 宿主遍历1..7中五个不同槽的全部2520种有序分配，对每个槽/对象/27种操作检查精确授权与拒绝，核对两RPC/HealthSpec及冻结容量。非法0/重复/越界/极端身份在移位前拒绝；静态对象不靠保密句柄赋权。
- 当前QEMU command-worker/boot-pending先建立一个无APP授权的可信保留任务pid1，再直接调用生产register，得到pid2-6、members124。五个入口全部使用生产镜像，无命令替换或Domain原型权限；时钟在可信首次SVC启动。各入口实际确认非特权，额外可信任务不算第六个业务任务或保护成员。报告27保留此前“仅共享publish、命令用PROBE包装”的历史版本，不覆盖改写。
- QEMU的固定peer、测试设备与额外可信任务均非正常配置；两个组合均无PROBE权限。MSP底部128 B哨兵在装配前设置、提交后及最终检查；不是硬件guard，也不能证明完整MSP峰值。首次真正使用register曾暴露额外Result副本，已改为match缩短生命周期，执行证据见报告28。
- 架构主线仍缺正常main/BSP与构建身份、完整来源/异常/服务矩阵、持续负载与完整PSP/MSP报告和F411实机。代表性的完整清单末项错误/后端未就绪专项见下节；register已被专用组合直接执行，但尚未被普通板卡固件调用，不能扩展成普通产品启动验收。

本批执行、原失败与不可变证据见[验证报告第27节](MPU_NATIVE_VALIDATION.md#27-共享装配与动态任务身份-2026-10-24)。N02-N06/N17/N21均不因此关闭；后续继续手册2.9/2.10及完整门槛。

## 6. 后端预检与失败重试

要求 watchdog 的 HealthSpec 在最后的健康预检阶段调用平台 `watchdog::kernel::ready`。F411 实现只借用已注册的 IndependentWatchdog Option：缺失或当前不可借用返回 false；其他未支持的保护后端返回 false。此检查不读写外设，不证明硬件倒计时正确，也不替代提交时真正的 start。watchdog_ms=None 不需要该绑定，旧可信 start/feed 入口不因此改变语义。

已知绑定缺失与预检后的硬件失败必须区分：前者返回分类错误，在 arena 初始化、TCB/就绪发布、通道/UART claim、采样、心跳和 watchdog start 之前结束；后者仍属于不可恢复提交故障，停止启动，不向调用者返回可重试的半配置结果。

QEMU-only boot-rollback 使用相同五域/12对象/七通道/两UART/两RPC/HealthSpec，并先占可信槽1。固定测试输入保留 App UART 未就绪、CNC UART 未就绪、末项健康成员缺失、watchdog 未绑定及重复未绑定，现追加LED与PWM未绑定，共七次；不向受保护任务开放就绪修改接口。每次拒绝后检查：

- 五域合计14336个u32哨兵不变，包括未来栈与guard；仅Idle和可信保留任务存在。
- 精确TCB/就绪链/timeout轮及trace计数未变，服务未安装、两端未claim、采样缓存未知、等待数0；watchdog启动尝试与控制副作用均0。
- 身份预览仍为2-6，BASEPRI保持原准备值，SysTick未运行、tick0，未新增pending异常。

修正测试后端后直接调用生产register，不重置内核或清理资源；必须一次成功。五个TaskCreate回调只在全部任务/服务/claim/健康安装后出现，watchdog只启动一次；随后执行相同五个生产worker、原协议和健康检查。测试中的额外可信栈显式8字节对齐，容量仍256 words，不扩大业务栈。

结果与失败样本归验证报告；该专项不代表全部配置组合、真实USART/IWDG、完整MSP峰值或普通保护APP已验收。正常main/构建守卫继续保留。

## 7. 初始化绑定观察

QEMU-only boot-pending现从同一生产images/register读取实际五镜像，在任务启动前核对typed worker/trampoline/初始化器、初始化头的回调/状态、零状态和真实pid2-6的TCB。基本18-word帧以独立固定预期核对R4-R11、CONTROL=3、EXC_RETURN=0xFFFFFFFD、R0=头、LR=退出trap、PC=trampoline及xPSR；不以再次调用生产帧初始化器作为预期。

观察代码位于两个QEMU include文件中，只在该case的可信测试模块可见；不新增生产API、任务权限、SVC操作或私有可写共享区。五项描述/头负向预期与三项帧副本负向比较共40项是观察器对照，不是内核对自有arena头写入的拒绝。头仍处于任务可写arena，不承诺运行期不可修改或控制流完整性。

同一首任务挂起异常交接还核对实际PSP硬件帧R0及五头的8 B原样快照；原PC/pending/权限/协议/心跳和MSP底部128 B测试哨兵断言保留。debug以GNU ELF符号/typed DWARF对应五角色及单态化入口；默认release没有DWARF，保留该验证位false，另核对入口符号及真实10字节回调ABI，不按符号顺序猜绑定。

初版观察调用增加注册helper局部帧压力并覆盖debug测试哨兵；最终在register返回后独立观察，未改变初始化算法或扩大MSP。此结果不证明完整MSP峰值，生产真实main/BSP仍未接通。证据见[报告41](MPU_NATIVE_VALIDATION.md#41-五镜像初始化绑定与首交接观察-2026-10-24)。

## 8. main 与真实 F411 后端来源账

以下是源码来源账，不是新的可运行配置。`main.rs`仍在仅启用mpu时编译拒绝；报告45增加守卫下的protected_startup::run路线，并把旧可信创建分支限制到非mpu。`mpu-layout`只保留函数图后停留，没有执行正常启动；第8节原来源账需结合第9节的实际接线进度阅读。

2026-10-25新增`mpu-entry-layout`只链接审计：编译同一正常main主体，原Reset/main可作为静态父链审查；实际向量及ELF入口进入独立停机包装，不执行该正常链，正式烧录工具拒绝。它不开放普通mpu配置、不证明实际BSP或APP运行通过；后续资源审查须使用该候选自身的ELF/图，不把旧halt父链或旧MSP绝对地址拼接进来。

| 阶段与来源 | 执行身份及实际行为 | 失败/发布边界与剩余验收 |
|---|---|---|
| [main](../../src/main.rs)取得core外设 / [BoardContext::take](../../src/bsp/f411_nucleo.rs) | 可信Thread/MSP；PAC单例、复位原因/清标志，配置HSI/PLL及总线 | 单例缺失返回None或主入口panic；HAL/硬件配置失败不属于内核可重试事务，可能已修改外设 |
| BoardContext::take配置UART | USART2/PA2-3为App，USART1/PA9-10为CNC，配置115200；调用两个init_port建立rings/events/ready | 名义频率84 MHz、波特率来自配置，不是实机测量。Serial::new当前unwrap；不能称为完整硬件失败回滚 |
| init_port与USART1/2 IRQ | 保护配置先在BoardContext::take调用架构configure_irqs，写USART1/2原始优先级0；随后BSP配置RXNEIE并unmask，ISR可信Handler，claim后走固定kernel::uart_irq | 配置要求PRIGROUP=0、目标均未启用/活动且启动尚未准备；F411 PAC位数4。可信兼容路径不改。完整预算仍须收集所有已启用IRQ、故障/NMI/HardFault及最终有效值，不能由两IRQ配置签收 |
| LED/PWM/watchdog注册 | BSP把PA5输出、TIM1/PA8 PWM及IWDG保存为可信驱动对象；先设置LED低/PWM零，尚未启动IWDG | 驱动对象在内核RAM，不映射给任务。后续软件绑定预检不回滚这些已发生的BSP物理配置，也不证明物理输出正确 |
| emit_boot_banner / log::init | 主入口可信启动输出，随后初始化日志；不作为用户SVC回调执行 | boot UART的TXE/TC轮询不在有界运行期UART服务内；硬件不前进时的启动/故障输出风险须单列，不假装有超时或完整诊断兜底 |
| [TickConfig/configure_systick](../../src/arch/cortex_m/startup.rs) | 从BSP返回的sysclk_hz计算reload，共享架构门面设置异常优先级/故障使能；受保护策略保持时钟停止 | 拒绝非整除/非法reload/来源/掩码/已运行时钟。旧非MPU主入口仍在kernel::init前启用SysTick，本批不暗改兼容策略 |
| kernel::init / set_reset_reason | 可信初始化调度/Idle/时间与监控；导入已读取复位原因 | 尚未初始化保护域或APP资源，不能用Idle存在当五任务发布完成 |
| 当前mpu-probe分支 | 共享protected_startup::initialize，随后保留未初始化MPU拒绝检查、显式init_protection、Prepared、probe::register、start_prepared | 是专用验证固件，不调用正常五任务register；本批仅构建，无正常watchdog/协议/Fake Bridge签收意义 |
| 守卫下普通保护分支 | protected_startup::run调用共享initialize，再显式MPU初始化/策略准备、protected_boot::register和start_prepared | 已实现并在layout保留，但不可选择为普通固件；完整资源/矩阵及2.6节通过前不开放参数或移除守卫 |
| [共享register/publish/commit](../../src/protected_boot.rs) | 可信启动构造五镜像、动态身份与Manifest，经kernel门面整体预检 | 预览不占槽；IdentityChanged重建授权。已知镜像/通道/RPC/UART/Health/Controls绑定错误在任何arena/TCB/就绪/claim发布前拒绝 |
| 预检设备与控制能力 | UART支持/ready、要求的watchdog ready，以及实际授予LedSet/PwmSet所需的已安装后端 | Controls查询只读BSP Option，不设置LED/PWM或启动watchdog。无对应授权不强制该能力；多个Controls对象仍拒绝 |
| 内核原子提交 | 临界区内初始化镜像/TCB、安装策略/复制通道/RPC/UART claim、预热采样/心跳和要求的watchdog | 可恢复配置错误已排除；内部不变量/硬件启动故障失效则停机，不返回半配置成功。主入口需避免在1500 ms watchdog启动后无界打印/等待 |
| 首任务 / 运行期 | 架构安装MPU、一次性SVC恢复PSP/CONTROL；五安全入口检查非特权后执行原worker | 线程不直接碰HAL/PAC/driver/内核锁。实际UART ISR/服务固定调用、复制消息/RPC、条件喂狗分别验收；完整现场/性能/F411矩阵不能由链接或测试I/O代替 |

内核发布原子性仅覆盖创建事务，不等于回滚BoardContext::take。普通配置开放前须冻结：实际IRQ优先级与使能顺序、启动到首次健康进度的窗口、构建身份/模式标记、完整PSP/MSP及全部2.6节证据。守卫下实现见第9节；W02仍需验证并开放正常入口，不能把probe改名。

### 8.1 Controls 已安装能力预检

[Policy::has_operation](../../src/task/service_policy.rs)只汇总是否存在某操作授权，不新增任何调用者权限。[validate_controls](../../src/task/health.rs)复用这一只读结果，继续限制最多一个Controls对象；[生产预检](../../src/task/health_runtime.rs)在提交前读取平台led_available/pwm_available并返回既有InvalidResource分类。

| 已授予操作 | 启动所需软件绑定 |
|---|---|
| 无LedSet/PwmSet授权 | 两者均非必需；空策略或未使用Controls对象不因设备缺失而失败 |
| 仅LedSet | LED必须已安装，不要求PWM |
| 仅PwmSet | PWM必须已安装，不要求LED |
| 两者都有 | LED/PWM必须均已安装；正常五任务Manifest属于此行 |

这只证明软件对象已绑定，不证明接线、电平、PWM占空比、IWDG倒计时或设备安全停机。运行期间设备不可用仍按服务错误处理；任务不获得ready修改接口。QEMU boot-rollback保留原五拒绝场景并追加LED/PWM缺失两项，仍要求失败不发布、无控制副作用/喂狗、修正后直接成功及原协议/健康推进；执行证据归[报告42](MPU_NATIVE_VALIDATION.md#42-controls-后端预检与普通启动来源账-2026-10-24)。

### 8.2 USART 优先级的配置边界

保护BSP在PAC单例取得后、读取复位原因/RCC配置之前，描述USART1/2编号和优先级，经kernel门面交给架构层校验/写NVIC。若分组、编码、范围、重复项或目标启用/活动状态非法则在任何优先级写入前拒绝，BoardContext::take停止启动；这不是已配置硬件的可恢复内核事务。架构读回与请求不一致也停止启动，不允许带着半安装优先级继续。

实现保留原复位优先级0并显式声明，不改变任务调度策略；不自动设置PRIGROUP，不改NVIC使能/挂起或核心异常。UART可在两次初始化之间运行，但这时两者的优先级均已配置；未claim阶段仍只走既有可信事件路径。该策略不检测未列出的额外IRQ，也不冻结故障优先级；完整MSP必须继续审查这些路径与NMI/HardFault。

验证契约见[首任务第7节](FIRST_TASK_BOOT_v1.md#7-外部-irq-启动配置)，当前构建与QEMU证据见报告43。QEMU读写真实NVIC但不执行F411 BoardContext或物理USART；F411最终配置、实际抢占/时延仍待验收。

### 8.3 完整启动中断策略

第8.2节的`configure_irqs`仍只负责声明项安装；新增只读`InterruptPolicy`负责准备时检查全部银行与核心异常，二者职责不同。策略定义在`src/bsp/f411_interrupt_policy.rs`，由真实BSP、宿主和QEMU共享；板卡PAC位数/USART编号另用常量断言绑定。BSP返回静态描述，kernel只转交架构门面，不读取设备寄存器。

mpu-probe分支在显式MPU初始化后使用`prepare_start_with_interrupts`，提交时同一Prepared再检查。故障优先级/使能、CCR/DebugMonitor、额外/缺失IRQ、活动状态或目标IPR失配均不能带入首次交接；具体规则及晚期失败边界见[首任务第8节](FIRST_TASK_BOOT_v1.md#8-完整中断策略的准备与提交检查)。当前共享前置与守卫下编排见第9节；普通配置/运行仍未开放，检查实际BSP不等于已运行真实UART/Fake Bridge或签收完整启动MSP。

## 9. 守卫下的生产启动编排

[protected_startup](../../src/protected_startup.rs)新增两个可信、不可内联的函数，普通main在仍被原compile_error拒绝的mpu选择下路由到run；旧可信APP创建分支只在非mpu编译。没有新增正式模式、测试peer、PROBE授权或特权业务闭包。

```text
run [普通配置尚不开放]
  initialize
    core Peripherals / 实际 BoardContext / 启动横幅
    实际频率 -> TickConfig -> 停止的SysTick配置
    log::init / kernel::init / reset reason
    返回只读静态InterruptPolicy，结束cp/board局部帧
  init_protection -> prepare_start_with_interrupts
  protected_boot::register [真实五镜像及原Manifest]
  start_prepared [成功注册后不再打印或等待]
```

probe共享initialize，返回后才执行其原有的MPU未初始化拒绝检查及专用register；normal run没有这些probe钩子。共用前置保持原BSP/时钟/内核顺序，可信兼容APP/Bench不调用新模块。initialize返回static策略，不返回指向已退出局部对象的引用；调用边界由inline(never)及当前ELF实际BL/序言确认。

启动层遇到错误仍明确停机，不把BSP副作用包装为可恢复事务；任务/资源的分类Result及整批无发布保证留在原register实现。register成功已启动watchdog，run不在其后增加格式化、串口等待或其他业务工作。正常串口/健康开始窗口与F411时延仍须实测，不能从源码中“没有打印”直接推导满足1500 ms。

9个宿主测试实际包含这个生产编排模块，外设/内核/注册/提交由host doubles替换，检查成功顺序、静态策略引用传递、局部阶段结束和7个错误截断。它不验证硬件、真实发布回滚或异常时序；相关生产服务H/Q证据另列。native probe和link-only的正式双profile构建、20根及启动局部帧依据见报告45/[资源第11节](MPU_RESOURCE_BUDGET_v1.md#11-正常启动编排与阶段驻留)。普通模式、完整预算/CPU矩阵与F411仍待验收，不把新函数存在或宿主顺序通过当作正常APP运行。

## 10. 生产编排的 QEMU 执行边界

报告46新增protected-startup专用Q组，直接包含并执行相同的protected_startup::run/initialize与protected_boot，而非另写一个启动顺序。测试门面转发到真实scheduler/timer/monitor、MPU、策略准备、整批发布及首SVC/PendSV；阶段观察不提供伪造内核成功值。BoardContext及UART/控制/watchdog/诊断出口仍是测试适配，不执行Nucleo HAL、物理UART或IWDG。

QEMU实际IPR写0xFF回读0xFF，适配板显式描述8位策略，保留生产配置写出的FE/FF，不把它伪装成F411的4位/F0策略。两IRQ编号仍来自共享F411描述。160 MHz仅供构造160000周期的逻辑tick，不是F411频率/时延测量；要求的MPU/优先级模型不具备时失败，不用软件权限模拟兜底。

| 参数 | 生产路径与断言 |
|---|---|
| 0 正常、6 带pending | 没有额外保留任务，Idle0与APP1-5；真实五域/原Manifest、0原型权限，检查五初始化头/18字基本帧及真实SVC后原协议、两RPC/Bridge和健康/心跳。6另验证预存PendSV/SysTick保留及首实际切换PSP/PC/R0 |
| 1 core已取、2非法clock | 生产initialize实际expect停机；未初始化内核时live=0，全部arena未改，无APP/服务/喂狗/时钟推进 |
| 3错误策略 | 在真实MPU初始化后，由实际prepare拒绝不符的优先级字节；仅Idle存在，未发布APP，BASEPRI仍0 |
| 4 App UART缺失、5 LED缺失 | 真实register预检返回InvalidResource后run停止；仅Idle，全部14336字arena未改、无策略/claim/wait/控制/watchdog副作用。token仍持有、BASEPRI=0xFE，不宣称回滚启动阶段 |

预期停止只允许来自生产启动文件且阶段/真实错误吻合；观察器或其他路径panic不能算PASS。Q观察后退出进程，不证明10秒稳定停机、正常故障后物理复位或任意硬件失败回滚。重观察在register返回后进行；底部128 B哨兵与各任务警告阈值保留，但不是完整MSP/PSP峰值。

该增量补上新编排的专用CPU证据，不开放普通APP模式，不签收实际F411 BSP、完整矩阵/资源、持续业务或性能长稳。旧command-worker/boot-pending/boot-rollback保留保留任务及APP2-6情形，与新的APP1-5独立回归，不能混用身份/输出数量。

## 11. 发布后的最终启动拒绝

报告47将protected-startup扩展到16个参数；原0-6边界不删，新增7-15分别破坏PRIMASK、FAULTMASK、BASEPRI、SVC优先级、SysTick计数/中断/LOAD/源和额外IRQ使能。破坏发生在register成功、五初始化头及服务已经发布之后；真实start先选择Command1为Running，再由架构arm最终检查拒绝。内核任务/服务仍存在、两UART仍claim、watchdog已启动一次而未喂，不能套用前期“14336字未改/无发布”断言。

新增观察核对来源必须是生产cortex_m/startup.rs，配置与pending不被修复或清除，五初始化头未改、无tick/切换/业务输出。只读check_commit返回后仍保持调用者原PRIMASK；实际arm的预期停止处于自身PRIMASK临界区，属于fail-stop而不是恢复执行。与完整MSP、活动IRQ/故障及F411实机矩阵分开验收。最终启动契约见[首任务第11节](FIRST_TASK_BOOT_v1.md#11-最终提交的来源掩码与时钟快照)。

## 12. 固定业务入口绑定

`protected_boot::images`的五个构造改为`BootImage::zeroed_static::<Private>(domain, priority)`；`protected_app`以安全的`StaticTask`实现将类型关联到原command/rx/tx/health/sender函数。零初始化有效性仍由可信构造调用者保证，整批预检/身份预览/发布及权限策略不变，未增加任意业务闭包或系统调用注册接口。

新`enter_static<T>`与旧入口一样在首次异常返回后、任务PSP及既定权限下执行；它读取原8 B头中的state指针，却不读取或调用可写entry指针。头仍保留原布局和描述值以兼容初始化/观察，数据容量和所有业务状态不变。旧可信`zeroed<T>(...,entry)`继续允许同一类型绑定不同入口，不将其偷偷改成静态语义。

绑定观察现检查新trampoline、关联常量、原initializer、真实头/TCB/初始帧及首交接快照，旧40项负向观察仍保留。宿主另实际执行五种静态入口，并以同ABI合法函数替换RX头内entry，确认仍选择固定worker和原state；这不意味着state指针只读、任意Flash跳转受控或整个任务PSP已验收。新普通链和未知项见[资源27](MPU_RESOURCE_BUDGET_v1.md#27-静态任务入口与普通psp子链)。

## 13. 当前开放门槛与实际后端缺口

2026-10-26按手册2.6逐项核对，结构化工作表归`runs/mpu-boot-identity/20261026-v1/normal-gates.json`。这是实现和证据缺口盘点，不以文档存在自动关闭N条目；普通保护APP守卫保留。

| 门槛 | 当前可核验依据 | 仍阻断的部分 |
|---|---|---|
| 1 五入口/私有状态/初始化 | `protected_boot::images`的五具体类型/域/优先级，`StaticTask::ENTRY`和五个真实run/ServiceIo；零有效性、头/帧、动态身份及实际非特权已有共享源码H/Q | 本项要求的源码和专用证据就绪；不是新普通固件运行、完整栈或F411签收 |
| 2 清单和C01-C20 | 原第3-4节及protected_app_config：12对象、七通道、两UART、两RPC/HealthSpec按实际ID绑定，正常原型权限0 | 最终普通配置的完整链接/调用来源及旧可信适配审查仍须完成 |
| 3 内存/现场/余量 | 固定布局、初始化描述、采样与历史有条件PSP/MSP依据 | 完整当前候选生命周期/异常/接受余量及运行观测不足；不能由历史8116 B、Q低水位或新增身份32 B推导通过 |
| 4 配置失败无发布 | 生产原子预检、末项健康/后端错误、IdentityChanged、代表性失败重试已有H/Q | 正常配置所需完整参数组合未签收；BSP物理初始化不属于内核回滚事务 |
| 5 正常来源与无测试旁路 | main单独普通分支，probe模块/操作feature-gated，五正常入口与授权不依赖PROBE | 普通构建未开放，最终可达性/实际配置需复核，不能改probe名字代替 |
| 6 全受控服务 | 五worker经同一门面，UART/RPC等已有严格截止与阻塞恢复代表样本 | 逐操作完整授权/编码/范围/现场/多等待者/回绕/取消矩阵和最终实际配置仍有缺项 |
| 7 持续负载进度 | 原优先级，慢TX/日志500 tick压力、实际Sender行及全心跳/feed推进 | 不是持续联合负载、分类压力、F411时延或无饥饿证明 |
| 8 正式用途/构建身份 | 本批增加ELF内[固件身份](FIRMWARE_IDENTITY_v1.md)、构建一致性及探针前拒绝；独立UART模式不再链接无所有者的RTOS启动汇编 | protected-app只是保留的描述角色，普通Mode参数不开放；全部门槛满足后才发布并重新验证 |

实际F411 BSP已有明确实现，不需重写：BoardContext配置84 MHz与两路115200 UART，PA5 LED、TIM1/PA8 PWM、IWDG注册；保护UARTclaim后固定IRQ/有界drain与共同等待表连接。现有Q替换设备I/O，因而不能签真实USART TXE/RXNE、PWM物理输出、IWDG或四位优先级执行。启动banner仍属可信启动轮询，不能计为有界运行期服务或故障输出保证。

身份记录只描述用途，不授予权限或表示验收完成。初始兼容矩阵发现独立UART入口没有kernel/task模块，却仍链接引用内核校验/系统调用入口的boot.S；构建现只在RTOS模式编译boot/PendSV，不添加伪服务入口，不放宽MPU组合。N23仍须保留全部兼容/运行要求，未做硬件操作。

报告84补UART同类多等待者八场景和完整Q双profile102行回归，不签门槛6全部矩阵；ABI2.3澄清level就绪不预留资源及无身份IRQ通知的当前条件重检。资源42复核当前静态容量但未接受完整运行余量，门槛3仍关闭；普通五任务授权、BSP与守卫不变。

下一工作包先形成操作1-29适用性/C01-C20来源的有限缺格账，再补必需的服务/上下文证据；实现收敛后按当前候选一次闭合门槛3，再开放门槛8。不得因元数据/兼容构建或多等待者子项通过而提前删除守卫、重新实现已有worker或再扩建通用静态工具。身份/新native范围归报告83，UART增量与保留失败归报告84。

## 14. 逐操作适用性与实际授权面

报告85按实际五个StaticTask/ServiceIo、kernel重导出、SVC复制分派及固定后端复核第4节C01-C20；机器可读账见[逐操作表](../../runs/mpu-service-surface/20261026-v1/operations.json)与[调用来源表](../../runs/mpu-service-surface/20261026-v1/calls.json)。这是有限来源/适用性盘点，不是完整参数矩阵或普通固件运行验收，不额外勾选2.6门槛。

下表“授权”是正常Manifest的有效能力，“调用”是当前具体worker实际使用；两者不能互相替代。全部指命令/RX/TX/健康/Sender五角色，身份仍由启动动态绑定，不是固定pid。所有非空请求本身也需完整地址校验，即使业务载荷栏为“无”。

| 操作 | 请求B | 正常授权 | 当前调用与业务载荷/等待 |
|---|---|---|---|
| 1 ClockNow | 0 | 全部/CLOCK | 健康、Sender；标量ticks，无等待 |
| 2 ClockSleep | 4 | 全部/CLOCK | 全部；毫秒标量，走scheduler睡眠，不是WAITS的Poll/Forever |
| 3 ClockYield | 0 | 无 | 无正常调用；通用服务保留 |
| 4 SignalWait | 8 | 无Signal对象/授权 | 无正常调用；通用显式等待 |
| 5 SignalGive | 0 | 无Signal对象/授权 | 无正常调用；可裁决其他等待者，不是自身阻塞 |
| 6 QueueSend | 20 | RX/COMMANDS，命令及Sender/OUT | 同左；完整复制，受192/512 B通道上限约束 |
| 7 QueueReceive | 16 | 命令/COMMANDS，TX/OUT | 命令；8 B头及载荷，短缓冲保留队头 |
| 8 QueueInspect | 0 | 命令、健康/COMMANDS | 同左；仅队列长度标量 |
| 9 RpcSubmit | 20 | 命令/SREQ及RREQ，健康/RREQ | 同左；载荷受通道限制且≤192 B，提交截止独立 |
| 10 RpcAccept | 16 | Sender/SREQ，RX/RREQ | 同左Poll；12 B头及载荷，通用服务可等待 |
| 11 RpcReply | 12 | Sender/SREP，RX/RREP | 同左；不等客户端，但需裁决客户端回复截止 |
| 12 RpcWait | 20 | 命令/SREP及RREP，健康/RREP | 同左；8 B头及载荷，已提交超时结果未知，不盲重放 |
| 13 UartRead | 16 | RX/APP、Sender/CNC，仅Poll | 同左；输出1..64 B；阻塞另需WaitRx授权，正常无此授权 |
| 14 UartWrite | 16 | TX/APP，Sender/CNC仅Poll | 均Poll；输入APP≤512/CNC≤192 B，整条提交；阻塞另需WaitTx |
| 15 UartWaitRx | 8 | 无 | 无正常调用；level就绪不预留字节 |
| 16 UartWaitTx | 12 | TX/APP | TX有限等待；space标量，不预留空间 |
| 17 UartStats | 8 | 命令/RX/健康/Sender的APP，Sender的CNC | 同左；精确40 B复制快照 |
| 18 UartDrain | 4 | 无 | 无任务调用；正常排空由可信IRQ固定后端完成 |
| 19 LogSubmit | 8 | 命令/RX/健康/Sender的LOG | RX、健康；任务侧格式化，≤512 B，满可计数丢弃 |
| 20 LogDrain | 16 | TX/LOG | TX；纯载荷≤512 B，可等待 |
| 21 LogInspect | 8 | 无 | 无正常调用；专用验证可用精确24 B快照 |
| 22 QueueReceiveBytes | 16 | 命令/COMMANDS、TX/OUT，复用QueueReceive位 | TX；纯载荷≤512 B，可等待；命令也有能力但未调用 |
| 23 HeartbeatOwn | 0 | 全部/HEALTH | 全部；身份取current，不能传他人pid |
| 24 WatchdogFeed | 0 | 仅健康/HEALTH | 健康；内核检查全成员后固定feed，无start/reconfigure |
| 25 HealthRead | 8 | 命令、健康/HEALTH | 健康52 B或trace36 B复制，格式化在线程 |
| 26 TaskDiagnostics | 8 | 命令、健康/HEALTH | 任务64 B或列表32 B；缓存未知/陈旧另报，不给SP/TCB |
| 27 LedSet | 4 | 仅命令/CONTROLS | mode0/1/2标量，无业务闭包 |
| 28 PwmSet | 4 | 仅命令/CONTROLS | percent0..100标量，不承诺物理输出已测 |
| 29 StackSample | 8 | 命令、健康/HEALTH，复用TaskDiagnostics位 | 健康；32 B结果/至多32字读取，会更新采样元数据 |
| 240 ProbeScalar | 4 | 正常配置不支持 | probe-only；非probe二进制应在读请求前拒绝 |

新宿主别名测试将实际ABI的22/29与原独立角色预期表组合，遍历全部2520种五身份分配；命令可用22/29、TX不能借22读取LOG或RPC邮箱。未修改授权或给未用操作补权。Signal正常无对象时应按实际句柄得到WrongType/InvalidHandle等分类错误，不强迫所有拒绝都叫Denied；通用Signal正向场景与正常拒绝场景分开。

C01的旧kernel::sleep_ms/yield_now/now_ticks不是透明的新服务适配：其非特权旧调用走原型selector，正常分派拒绝；五个新ServiceIo只用显式句柄版本。C19旧锁/队列留可信兼容路径；C20没有创建/删除/改优先级/MPU/回调/raw-console系统调用。Public Rust符号不是提权能力，源码无调用也不等于控制流完整性证明。

### 14.1 当前二进制证据的范围

固定报告83原entry-layout双profile/各135输入，从已有stack-audit JSON读取已知可达集合，不改图、不补未知为零、不开发新分析器。五任务已知直接边没有命中app/cnc_sender/BSP/platform/log/锁/monitor/旧kernel/scheduler直调；已识别SVC站点均为svc1。它不把异常SVC边当普通BL，也不证明可写entry/state或任意Flash跳转受约束。

| protected_app根 | release已知函数/缺口站点 | debug已知函数/缺口站点 |
|---|---|---|
| command | 40 / 8 | 446 / 11 |
| rx | 12 / 0 | 166 / 0 |
| tx | 7 / 0 | 134 / 0 |
| health | 25 / 5 | 381 / 5 |
| sender | 36 / 16 | 409 / 8 |

命令/Sender的跳转表及core::fmt::write间接调用仍按当前PC/函数逐项保存在review-final.json。零命中不覆盖这些边；RX/TX的零缺口也只是当前入口的已知普通图，不签入口trampoline/异常现场/完整栈。旧条件预算或人工绑定合同不直接代替当前普通配置完整来源；whole_binary_reachability_verified仍false。

### 14.2 已确定的下一批缺项

本节保留报告85实施前的差异分析；报告86已交付下述非probe CPU子项，当前实现与剩余范围见第15节，不把整项完整矩阵视为已完成。

现有Q crate默认features同时启用mpu和mpu-probe。真实Manifest原型权限0只证明任务无该权限，不证明原型分派器已从二进制移除：操作240在此可能返回Denied，而正常非probe路径应返回UnsupportedOperation。必须单独取得真正关闭mpu-probe的受保护CPU证据，不用软件开关伪装cfg，也不把probe改名普通APP。

下一小批先设计/接入独立非probe Q配置，保持原12对象/七通道/授权、非特权/私有域，验证六个正常拒绝操作3/4/5/15/18/21、240及22/29别名边界；无Signal对象不为测试新增对象，拒绝须核对无副作用。结果由有界可信观察取得，不使用PROBE_RESULT或增加原型权限。若使用替代的恶意actor，必须明确不是五真实worker的普通运行验收。入口未交付前不发布虚构命令。

此后按逐操作表补适用的完整编码/地址/帧/等待矩阵。ClockSleep不套WAITS的Forever；SignalGive/RpcReply/UartDrain虽不自身阻塞，仍有对端裁决需要测。取消没有公共接口，不新增API填表；RPC提交截止不能借回复截止样本代替，CPU回绕不能借纯算术测试代替。资源、持续进度、实际F411与最终普通配置门槛不变。

## 15. 非probe正常授权CPU子项

QEMU-only `normal-abi`现选择独立`cortexos-qemu-normal-abi`二进制，明确`--no-default-features --features normal-abi`；构建脚本和该入口均拒绝混入mpu-probe，默认旧二进制保留原特征。它复用生产MPU/boot/PendSV/SVC/等待/monitor和既有测试设备，不复制分派器或提供伪回复。正常板卡模式、原编译守卫和12对象/七通道/两UART/两RPC/HealthSpec不变，不是新普通APP固件。

五个恶意actor在原五域/优先级和私有200 B测试状态中运行，身份按真实创建结果绑定，原型权限0、不加Signal对象或额外授权。每角色执行六正常拒绝操作、240和旧NOW，共40条；TX另测22不能读LOG/回复邮箱，共42条。非空被拒绝请求地址1要求先返回权限/不支持错误而非BadAddress，源码另核对检查先于复制；Signal使用真实CLOCK句柄返回WrongType，240非probe返回UnsupportedOperation=2。

固定可信SVC观察器仅在真实dispatch前后读取结果/指定不变量，不代写帧或替用户执行回调；检查等待/七队列占用、trace/PendSV、UART字节/占用、设备调用、全零COPIES/false信号令牌与drain调用数。actor核对私有缓冲不变并继续合法时钟/心跳。结果由可信SysTick收集，不用PROBE_RESULT；线程断言失败触发UDF后按FAIL退出，不绕回原型上报。

四个合法别名检查为命令/健康的29、命令/TX的22，alias_mask=15不是15次执行。命令真实阻塞等RX消息，解阻塞前核对保存帧结果，再经PendSV恢复核对5 B内容和尾部；TX消费另一条3 B输出。最终1 started/1 granted/0 pending、七队列空、CFSR0、测试watchdog启动/喂狗1/1。该设备不模拟IWDG倒计时，不能签物理复位、延迟或长稳。

正式debug/release各完整31组/103行通过，126输入；宿主337次/327不同体和Python80通过。错误默认特征组合的最终守卫样本明确拒绝并绑定126输入。证据见[报告86](MPU_NATIVE_VALIDATION.md#86-非probe正常授权cpu闭环-2026-10-26)和`runs/mpu-normal-abi/20261026-v1/`，对报告85工作表只新增coverage-delta，不改旧样本。

本项消除“只有probe特征Q、缺少非probe拒绝分支CPU证据”这一具体缺口，不签全部1-29参数/现场/等待矩阵。下一小批在同一入口补有授权操作的外层请求长度/地址错误及随后合法恢复，错误detail按实际ABI精确核对，不把当前越权错误优先级冒充有权坏地址覆盖。基本actor不是五真实worker、扩展/填充帧或完整二进制来源/资源证据；当前PSP/MSP余量、持续业务和F411仍待验收，2.6勾选与仅N01关闭不变。

## 16. 有权操作的外层请求边界

报告87沿第15节原入口新增23个有正常授权操作的两类错误，共46项。长度为期望+1且地址1，应先返回InvalidArgument及期望长度detail；正确长度且地址1，19个非空操作返回BadAddress/detail0，四个零请求操作按非零指针契约返回InvalidArgument/detail0。总计27 InvalidArgument/19 BadAddress，不能把四项无请求操作伪记为坏地址读取。来源代码另确认授权、长度、完整请求范围检查先于复制/解码，CPU结果不单独证明物理总线上无读。

宿主独立表核对实际ABI/正常Manifest的selector、请求长度、句柄和2520种动态身份；无新增授权。可信观察器仍只在实际dispatch前后核对指定状态，不代写结果，46份回复保存在可信测试静态存储。各角色原200 B私有状态/栈不扩容。RX新增工作在原5 B消息交付之后，不延长命令原20 tick等待；TX坏请求时OUT原3 B队头仍保留，随后合法接收验证。原四别名/阻塞恢复、各角色合法心跳/时钟/睡眠及最终守恒不变，不宣称23个操作的合法业务路径均已新增覆盖。

当前定向debug074747-8d87b7/release074806-d350e9各一执行通过，宿主339次/329不同Rust体及Python80通过；runner解析块2正向/28篡改拒绝控制通过。完整31组/103行未在本批新输入重跑，报告86保留旧快照范围。证据归`runs/mpu-abi-request/20261026-v1/`；无生产/权限/容量/截止或硬件变更，内层载荷/输出、全来源/帧/等待、当前资源余量、正常五任务与F411仍未签，只有N01关闭。

## 17. 正常授权队列内层子矩阵

报告88扩展同一入口，不增加正常对象/授权。五路径为命令OUT发送、RX命令发送、命令包接收、TX原始/包接收；62拒绝精确分为51 BadAddress、5 InvalidArgument、6 BufferTooSmall。有效外层请求携带非法内层地址；整段跨界/32位回绕、只读Flash输出、基本帧及保存前缀104 B均需拒绝，长度错误保留最大/所需字节detail。命令/RX/健康/Sender原200 B测试状态不变，仅TX镜像增加524 B私有记录；生产布局/栈/容量及资源报告不因此变更。

正向七项为两条不同Flash512 B发送、RX192 B发送、命令192 B包取回、TX原始512 B和带8 B头520 B取回，以及命令阻塞199 B短包收到BufferTooSmall/200后仍取回原队头。原5 B消息/20 tick成功等待先完成；新增Forever短等待先交付失败保存帧，再恢复任务，用户缓冲/未写尾部、消息标签/内容及FIFO顺序有断言。最终2 started/1 granted/1 failed/0 pending、队列空/CFSR0/watchdog1/1；七项mask127不是127次执行，失败等待不计成功grant。

首次采用旧probe同类MRS PSP构造，实际0xFFFFFFF8被新增真实帧匹配拦截；三个失败及诊断数值保留。改用SVC处R13并保证临时寄存器不与offset输入重叠后，五条frame+24、三条frame-104回执均匹配实际基本PSP/所属栈，不只检查BadAddress。旧probe.rs1144/1156未在本批修改/重跑，相关历史现场重叠声明保留证据缺口；其他旧测试不因此全盘失效。

最终定向debug080514-a6b27c/release080530-d1c365各一执行通过，host080412-2bc2e2为341次/331不同Rust体及Python80；解析2正向/38篡改拒绝通过。完整31组未在本批输入重跑。证据归`runs/mpu-normal-queue/20261026-v1/`；无生产src或硬件操作，普通APP/完整内层与帧矩阵、当前资源余量、持续业务及F411仍未签，只有N01关闭。

## 18. 旧probe目标证据修订与当前全量范围

报告89已修改第17节所列旧probe两MRS站点为SVC处R13，并对六个实际先执行queue_address_tests的Q用例记录两目标。拥有者原本获准FPU，实际为EXC_RETURN ED/104 B扩展帧；目标按硬件长度及xPSR填充计算，不复用基本帧+24。观察器只读实际请求/帧/回复，原200 B输出和4 B输入必须完整属于本域，再核对它们命中现场且返回7/0、等待/trace/PendSV不变。每profile六用例共12回执补齐旧两站点的当前Q证据，不改原权限，不签F411/强制填充或全帧矩阵。

完整回归同时发现第17节解析器使用 `$prefix` 覆盖全局WSL命令前缀，导致normal-abi后下一个case无法启动；两个各13 PASS的部分运行保留为FAILED，不归因环境故障或冒充全量。改为局部含义名称并以实际解析块复现旧冲突/确认新前缀，边界解析另有48控制。新完整debug082321-c77c90/release083135-2dc3a1各31组/103行/127输入PASS，原42/46/62/别名/八目标和真实worker专用矩阵保持；host341/331及Python80通过。它们仍不是普通APP开放、完整资源/持续业务或实机签收。

F411 probe core与entry-layout各双profile构建通过，后者双ELF与报告83完全相同，135输入中仅未编入正常镜像的probe.rs变化；不能据此继承完整预算/接受余量。无硬件操作；详细失败/当前样本见报告89及`runs/mpu-probe-frame/20261026-v1/`，下一项资源红线复核不降低剩余W/N/K门槛。

## 19. 正常Manifest构造的临时栈

报告90仅将policy内部十处固定表/动态身份数组改为借用遍历，避免owned-array迭代/复制临时对象；构造入口、12对象/七通道、全部grant及其顺序、返回错误、TaskIds和发布事务不变，无新API或静态scratch。宿主独立角色/2520身份检查及完整Q双profile通过，不能通过借用表引入额外权限或不同错误语义。

实际当前ARM debug policy本地2592→2000 B、完整policy软件3012→2232 B，仍驻留父帧2856 B不变，选定run子链5868→5088 B；release软件成本不变。新entry-layout双ELF不再与第18节候选相同，来源/完整子链/布局及保留范围见资源44和报告90。Q共享五worker的MSP痕迹仍debug7212/release3528 B，不能将子链780 B改善说成总峰值或余量已验收。

注册阶段SysTick停止/BASEPRI屏蔽，首SVC验证hook启钟后仍先丢弃旧MSP、装PSP/CONTROL再解屏蔽，故采样不叠加旧注册父链；正常UART/故障/NMI与所有其他启动/运行分支仍需当前完整合成。普通APP守卫、2.6勾选及仅N01关闭不变，无硬件操作。

## 20. 有限正常入口与预检返回账

报告101复核当前两份135输入的正常入口审计ELF，不重新提取栈或开发通用CFI工具。第14节C01-C20仍是调用清单，结合报告98当前五根的具体入口、有界表和格式化生产者/类型/接收者合同，形成[有限审查账](../../runs/mpu-entry-gates/20261026-v1/entry-review.json)。这是冻结正常源码/配置的离线前置，不是正常固件运行或任意程序的控制流完整性证明。

### 20.1 来源与权限边界

| 路径 | 当前有限结论 | 保留范围 |
|---|---|---|
| main/初始化/register | 正常mpu分支只进protected_startup，旧可信app创建仅在非mpu分支；五StaticTask固定entry，具体ServiceIo不注册特权业务回调 | entry-layout有隔离Reset和额外保留根，仍不可运行/烧录；发布正常模式后重查实际cfg/ELF |
| C01-C18 | 显式句柄、受检标量/复制数据；业务/格式化留Thread，SenderIo执行任务私有Engine；当前具体目标合同与调用源相符 | 优化描述字未全解码、任意外部写/可信重配置及任意Flash跳转不在此证明中 |
| C19-C20 | 旧锁/全局池仅可信兼容；旧无句柄原型调用在正常分派拒绝。没有创建/删除/提权/MPU/回调注册系统调用 | public Rust符号不是授权；完整旧兼容/混合上下文与异常矩阵仍独立 |
| SVC/首次启动/PendSV | PSP不能走MSP一次性启动；生产分派验证现场/SVC1，非probe拒绝原型/240；正常切换不接测试包装 | 首次FP/全部填充/故障/IRQ及F411继续按原矩阵验收 |
| 平台/BSP | F411单一current别名，固定UART/Controls/watchdog后端，IRQ通知内核；无用户闭包或测试peer | 软件ready不证明物理设备/波形/IWDG时限；DMA不受CPU MPU保证 |

`native-binding.json`记录两ELF/135输入、各五个正常入口及所列Q/probe/测试I/O符号0。符号排除与源码cfg审查相结合，不把符号零命中当成全二进制可达性证明。当前普通五任务的原型权限仍0，探针/审计配置不改名为正常模式。

### 20.2 可恢复错误与提交边界

审查账P01-P25按实际返回组列出图像布局、启动上下文/容量、TaskIds/Policy、身份重检、主体/服务安装、通道/日志/RPC/池、UART、Controls与Health/watchdog预检，以及提交后的fail-stop边界。每项注明H/CPU/固定配置不可达/可信兼容，不把一个代表性测试当作所有布尔参数组合的覆盖。

整体关键顺序为：在同一PRIMASK临界区，重新预览全部图像/身份，再执行所有只读服务预检；之后才初始化arena、发布TCB/就绪、安装通道/RPC/UART/Health并启动watchdog。初始化器是已冻结的类型化内核函数，不调用业务；trace只在提交完成后执行。后续内部不变量、硬件异常或最终arm停机不返回可重试的半配置结果，不宣称物理初始化可回滚。

现有core的10拒绝覆盖旧身份/主体、末图像/通道及独立字节/槽预算。APP回滚保留0-6，再补以下七项，每次完整14336字arena、发布/就绪/策略/等待/claim/控制/watchdog/时钟无残留，最终恢复原配置并运行真实五worker：

| case | 无效输入 | 精确错误 |
|---|---|---|
| 7 | LOG depth7而非冻结8 | InvalidResource |
| 8 | 最后RREP通道缺失 | InvalidResource |
| 9 | 最后通道指向Clock对象 | InvalidResource |
| 10 | 最后RPC server同时为client | InvalidResource |
| 11 | 最后UART重复App端口 | InvalidResource |
| 12 | COMMANDS载荷193使正常字节池多8 B | ResourceCapacity |
| 13 | 有Health对象但没有HealthSpec | InvalidResource |

另在MPU初始化前以完整五图像预览取得UnsupportedProtection，且所有arena不改；运行后由可信协调任务作零图像预览取得AlreadyStarted，状态保持。协调任务固定256字/64字告警阈值，最终独立检查无告警，不扩大栈。初版正式PASS但有告警的样本仍保留，不替代最终结果。

P05的非eabihf/FPU组合、P19的非F411后端在冻结配置不适用；P10原始install的SchedulerStarted不经正常register，P23预先启用watchdog在fresh正常启动不可达。它们明确不是本批CPU通过项，通用配置/可信兼容矩阵继续保留。有限离线门槛2/4/5就绪后，资源/完整服务及正常模式仍须按手册2.6完成，N02-N25不因本节关闭。实际执行、25握手修正及失败样本见报告101。

## 21. 逐操作证据与剩余缺格

报告108在第14节原30行操作账上增加[有限覆盖交叉表](../../runs/mpu-snapshot-buffers/20261026-v1/coverage.json)，109/110补正常授权内层，111补八操作标量及[有限适用性复核](../../runs/mpu-normal-scalar/20261027-v1/review.json)，不改写历史交叉表或重建调用图/C01-C20。原H/Q名称只是证据入口，不证明组内全部参数；下表保留增量证据及当时剩余重点，当前有限裁决以第22节/报告115为准。完整操作/正常APP验收位仍为false。

共同已有：报告86的正常Manifest拒绝/240与旧NOW拒绝；报告87的23个有权操作各两种外层请求错误；报告88的五条队列基本帧路径。报告102-107提供已列有限等待家族的实际CPU回绕，不再笼统记作回绕缺失。共同未签：各操作适用的调用者/句柄/方向、内层参数、支持现场及F411环境；无需把无权角色变成正向授权或枚举没有语义区别的全部笛卡尔积。

| 操作 | 当前具体证据增量 | 剩余重点 |
|---|---|---|
| 1 ClockNow | 正常外层；111四句柄/类型错误先拒绝地址1、合法返回实际tick | 无内层参数；共用调用现场复用限冻结路径，实际配置另验 |
| 2 ClockSleep | wait-wrap3有限睡眠/链成员/回绕；111零睡眠到期/返回及最大合法时长登记、超半范围拒绝 | 最大登记不等于等待完成；现场与实际配置，无Forever编码 |
| 3 ClockYield | 正常五角色拒绝；通用core | 正常无授权，不为补测新增grant；通用现场/参数 |
| 4 SignalWait | 正常拒绝；wait-wrap0-2三点/新等/旧票据 | 通用服务剩余模式/参数/现场；正常无Signal对象 |
| 5 SignalGive | 正常拒绝；wait-wrap二值合并/迟令牌 | 通用参数/句柄/现场；不是自身阻塞等待 |
| 6 QueueSend | 正常五路径中的发送；queue-wrap0-2 | 其余来源/长度/模式与复制守恒 |
| 7 QueueReceive | 原正常/回绕；113四现场Granted，114四现场即时/延后短Failed、原头保留/全量重试和第二次为空 | 正常配置及8.2完整模式/语义逐格裁决，不重复相同现场 |
| 8 QueueInspect | 111句柄/类型及同类OUT方向拒绝、合法COMMANDS空计数；原队列状态证据复用 | 无内层参数；不授权RPC邮箱，不据空队列证明任意对象状态 |
| 9 RpcSubmit | rpc-submit队满模式/回绕；报告109正常三路径地址/长度/等待编码拒绝、Flash最大输入及ID连续 | 相邻/支持现场及其余适用参数/状态；完整模式不外推 |
| 10 RpcAccept | 原模式/回绕；113 Granted与114短Failed均覆盖四现场，真实原请求保留/完整Accept/Reply及对端消费 | 诊断server不是正常授权；其余状态按8.2有限裁决 |
| 11 RpcReply | rpc-deadline/rpc-wrap精确回复截止；报告109正常两server的输入/长度/零ID及最大回复/重复拒绝 | 其他ID/状态、相邻/支持现场；不是所有迟到/损坏组合 |
| 12 RpcWait | 原截止/回绕；113 Granted、114短Failed四现场，原邮箱保留/完整Wait只消费一次/旧Wait为Stale | 其他错误现场按无复制discard/统一deliver源路径组合，不声称全部错误新CPU；语义/F另验 |
| 13 UartRead | 原范围/授权/回绕；113 Granted及114空Poll/For2实际TimedOut四现场，晚字节由新接收消费、再次Poll为空 | 物理IRQ/不可用后端未冒充执行；编码/模式及真实配置按8.2裁决 |
| 14 UartWrite | uart/uart-multi/uart-wrap3-5；报告110正常TX/Sender输入/512与192上限、空写与次级授权、逐字节测试I/O | 其余适用模式/不可用/现场，物理UART另验 |
| 15 UartWaitRx | 正常拒绝；uart-wrap6-8 | 通用模式/参数/现场；正常不能补grant |
| 16 UartWaitTx | uart-wrap9-11；111正常TX句柄/方向/0与513空间/模式/期限拒绝及就绪1/512的Poll/Forever/For1 | 既有有限阻塞与队列推进证据按路径复用；就绪不预留空间，物理TXE/不可用另验 |
| 17 UartStats | 108正常命令/健康快照；112独立诊断四现场、两合法相邻/两单字节重叠 | RX/Sender实际配置及物理统计另验，不签全部角色交叉组合 |
| 18 UartDrain | 正常拒绝；uart代表性通用调用 | 正常不开放；通用标量/句柄/现场 |
| 19 LogSubmit | 正常外层/output/worker；报告110四角色内层范围/512上限、空记录/满队列、完整统计及复制恢复 | 其余适用状态/现场；格式化/长期压力与业务另验 |
| 20 LogDrain | 原内层/回绕；113 Granted与114短Failed四现场、原日志头保留/全量重试及再次Poll为空 | 不是正常TX公平循环整体；模式/语义及F按8.2裁决 |
| 21 LogInspect | 正常拒绝；113统计四现场，114容量23/25错误先于地址检查，正确容量辅助恢复 | 正常仍不开放，非可阻塞；不以诊断授权签普通配置 |
| 22 QueueReceiveBytes | 正常别名/回绕；113 Granted与114短Failed四现场、纯载荷恢复只消费一次 | 其余模式/状态按8.2有限裁决，不重复现场积 |
| 23 HeartbeatOwn | 111句柄/类型拒绝保持全部心跳；实际仅current时间戳更新且睡眠后确实推进 | 无外部pid/阈值参数；现场复用限共同路径，实际配置另验 |
| 24 WatchdogFeed | 111 manager句柄/类型及四非manager拒绝；重跑health/health-worker真实1001 tick过期抑制/重新确认 | 无healthy输入；实际IWDG/reset及硬件异常另验，正常配置不开放reset/unbind |
| 25 HealthRead | 108正常52/36 B；112两形式四现场/相邻合法与单字节重叠 | 非任意健康配置，实际普通固件/F另验 |
| 26 TaskDiagnostics | 108正常64/32 B；112两形式四现场/相邻合法与单字节重叠 | 非本批pid条件、实际普通配置/F；list未使用ID完整核对 |
| 27 LedSet | 111正常句柄/类型/3与MAX拒绝，0/1/2三次真实测试设备状态及调用计数 | 固定后端启动检查复用，不声称通用运行期失败矩阵或物理GPIO输出 |
| 28 PwmSet | 111正常句柄/类型/101与MAX拒绝，0/100/0测试设备状态及调用计数 | 同上；不枚举每个等价百分比，实际PWM波形/设备安全另验 |
| 29 StackSample | 108正常输出/采样；112四现场相邻/单字节重叠、拒绝缓存不变/成功仅pid0可变 | 其他pid和实际时延/F，不把采样缓存当瞬时峰值 |
| 240 ProbeScalar | 正常五角色拒绝；通用probe现场拒绝 | 正式正常模式/身份重验，不开放原型 |

本批17/25/26/29以命令/健康六种输出形式检查144次拒绝、24个真实基本帧目标及24次合法对齐/非对齐恢复。观察器比较原等待/队列/设备/PendSV/副本状态及每个实际采样记录；成功StackSample仅允许目标pid0记录前进，其他输出只读。不是任意内核字节全等证明，也不外推全部角色/扩展帧。正常授权、五arena/栈/guard、优先级/时间片/截止和业务容量保持。

报告109以原十条正常RPC授权路径增加141拒绝/15真实基本帧目标及三次最大载荷事务。观察器只读真实Call元数据，连续ID1/2/3另证非法调用不消耗ID；不声称直接观察私有sequence或全部bank统计。两RX短Accept/两命令短Wait共四次保存帧失败交付，随后完整重试仅消费一次，重复Reply/Wait拒绝，最终RPC call/队列/等待/副本均空。Sender仅用208 B局部PSP缓冲接204 B最大请求，不增arena/栈。

报告110再补九条正常UART/日志路径123拒绝、十二真实基本现场及五次原始日志保存帧授予。拒绝比较实际驱动read/write次数和完整LOG统计；有效空输入/空记录与非法零读容量分开裁决。64字节双UART读、512/192字节测试TX及14记录/2066字节复制恢复已执行，满队列两合法丢弃可计数，不授予正常无权的15/18/21，也不混同物理I/O。初TX夹具栈故障及修正后的生命周期/静态名称表依据见报告，不扩大2 KiB或签收native余量。

报告111的48拒绝分16 InvalidHandle/16 WrongType/10 InvalidArgument/6 Denied，14合法恢复；拒绝核对全部实际心跳及原设备/等待/队列/副本观察。零睡眠至少一tick，最大i32MAX仅登记，Sleeping的has_timeout=false/in_timeout_queue=true沿用既有契约。测试最终LED off/PWM0、调用3/3，watchdog start/feed1/1；不冒充物理输出。八操作有限复核写明无内层请求、共享机制和固定后端前置，不从组PASS外推全矩阵。

报告112为17/25/26/29六固定输出补四种真实现场：基本32/扩展104 B及0/4填充，每形式两合法相邻边界、两单字节重叠拒绝。每profile四CPU进程共96次SVC，合法DTO解码/关键字段、完整拒绝输出和canary、除R0/R1结果外硬件字段及调用者GPR/CONTROL/FP/FPSCR检查通过。此为独立非probe诊断任务，不改变正常Manifest或五域FPU=false；只签立即输出，不声称已验证任务切走后的延后结果。

报告113为7/22/20/13/10/12的即时/阻塞成功及21即时统计补四现场，每场52调用、12真实TaskBlock/TaskUnblock/ContextSwitch。实际队列/日志/RPC Thread SVC及可信测试UART事件产生数据；逐字节头/ID/opcode/载荷、真实保存软件现场与用户恢复、错误观察状态和资源守恒均核对。诊断权限不进入正常Manifest，UART刺激不冒充物理IRQ。

报告114补56调用/场的失败族：24 BadAddress/24 BufferTooSmall/4 TimedOut/4 InvalidArgument，实际10短Failed与2等待超时，24完整数据恢复。四现场均检查错误先写保存帧、输出/尾部及GPR/CONTROL/EXC_RETURN/FP恢复。Poll空返回8不增加WaitTable超时；For2实际在D完成，生产者睡4 tick后的晚字节仅被新接收取走。LogInspect容量23/25先检查，不能错误期待重叠一律BadAddress。

[有限现场复核](../../runs/mpu-data-errors/20261027-v1/coverage.json)将其他复制前错误与统一R0/R1返回、channel discard/deliver的冻结路径明确组合；不是新执行所有NotReady/DeviceUnavailable状态。已列H/Q输出现场补项退出，K04.3必需F和完整服务矩阵未关闭。下一卡按1-29/240一次裁决8.2的正常授权/请求/模式/截止/资源与现有精确证据，不再反复追加同类全现场积。资源接受、正式模式、实际五任务/F411及N条目仍独立。

## 22. 有限服务裁决与集成边界

本节将第14节实际授权表、第21节增量证据和手册8.2组合成一次有限裁决。逐操作原始记录在[decisions.json](../../runs/mpu-service-disposition/20261027-v1/decisions.json)：生产1-29及probe240各一行，分别列编码、范围、等待模式、截止/副作用、资源、H/Q组和复用限制。它是人工源码复核，不是程序自动证明，也不是全部参数/现场组合的CPU执行记录。

### 22.1 共同路径只复核一次

| 维度 | 冻结合同与证据使用方式 |
|---|---|
| 身份与授权 | 正常Manifest按实际TaskIds装配；H遍历2520种绑定核对全部权限与22/29别名，normal-abi核对五角色正常拒绝/恢复。无授权的3/4/5/15/18/21及非probe240只验正常拒绝；通用正向证据另列，不能补grant充数 |
| 外层请求 | 有权23操作的normal-abi46项长度/读范围拒绝；标量也有受检请求。原ABI版本/selector、空请求非零指针及probe实际请求证据复用同一dispatch校验顺序，不为每个操作复制同一入口测试 |
| 内层范围 | normal_queue/RPC/IO/snapshot/scalar按各操作真实长度/方向验证；H统一补完整端点/整数溢出/Flash/guard/别域/内核/MMIO。输入可读与输出可写不同，下方保存前缀可读输入不能误记为BadAddress |
| 输出/现场 | 固定六形式和数据七形式已有基本/扩展及0/4填充四现场；成功/短失败/实际超时保存帧和真实调用者恢复均有直接证据。其余无复制错误按冻结返回/退订路径组合，不称每个错误都重新执行了四现场 |
| 零等待与模式 | For(0)包装与Poll逐字节相同，原始mode1/ticks0亦解码为Poll。核心信号及RPC接收/提交有实际零等待刺激，其他使用同一编解码/服务分支；ClockSleep是调度超时轮，无Poll/Forever编码；非阻塞操作不添加虚构等待模式 |
| 严格截止与所有权 | 信号、队列四形式、RPC提交/接收/回复、UART四类各有具体边界/回绕/晚恢复证据；相同WaitTable不抹去服务特有副作用。只有固定一任务一等待，COPIES/队头/邮箱/调用记录分别守恒；内部取消H不等于存在公开取消接口 |

正常UART能力必须按次级授权裁决：RX/APP与Sender/CNC读取只允许Poll，Sender/CNC写入也只允许Poll；TX/APP拥有WaitTx，允许阻塞写入/空间等待。测试服务支持阻塞读取，不代表正常Manifest开放WaitRx。相同的通用模式测试不能替代正常拒绝证据，也不需要为此扩大正常授权。

### 22.2 防御分支与真实缺测分开

正常启动在发布前安装全部已授权绑定、按静态身份预热缓存并检查固定后端；保护API不能删除任务、改授权、重置/解绑服务。当前F411 LED/PWM的Option不会在运行中移除，UART ready仅在初始化置true。故缺绑定/缺缓存的NotConfigured/NotReady和运行期解绑后的DeviceUnavailable是源码可定位的防御分支，不是该正常配置可由任务制造的状态。不能声称本批执行了这些错误，也不能为覆盖它们在正常任务中新增解绑能力。

RPC的Busy/NotReady/旧ID、短邮箱保留、提交前15与提交后17不同，已有实际调用及H耗尽/路由证据；真正reserve后可能消耗ID，拒绝不能一概要求ID连续。LogSubmit满返回0且计数丢弃，不当作可靠记录丢失；UartWaitRx/Tx是就绪提示，不预留字节/空间。这些是已有契约的适用性说明，不修改截止/容量/优先级。

仍独立的最终义务：实际正常固件身份/配置、F411物理IRQ与设备输出/故障/watchdog、当前native资源接受、分类CPU压力/微秒性能和一小时负载。QEMU测试镜像水位不签native栈余量，有限源路径组合不签全部N/K或任意可信回调/外部总线行为。

### 22.3 本批裁决结果

完整debug043117-1825ca/release044227-48dfc6各40组160/160、162输入、41 ELF通过；[逐格绑定结果](../../runs/mpu-service-disposition/20261027-v1/coverage.json)逐操作关联两profile的实际参数、原始日志/ELF哈希及当前匹配H来源。H040027-060af1的399次/385不同体/132输入和Python80仅匹配复用，正常双native135输入/原ELF也仅复用。当前源码无新增未定位正常服务语义路径，门槛6的有限集成前H/Q条件退出，不称每个参数/状态/现场CPU积或完整服务验收。

原完整debug042353-6adc66第55次在uart-multi汇总31/31而非32/32失败，原八UART场景均逐项通过，162源/固件/日志已保留。修正协调者初始屏障，等待四个真实SignalWait登记后才给token，并由可信trace及唯一UART_MULTI_STARTUP核对；不把32预期改成31。修正单debug043036-35165a及完整双profile均恢复32/32，混合终态仍48/46/2；18实际解析控制拒绝缺失/重复/字段错误及旧失败无屏障输出。无生产SVC/调度、正常授权、栈/arena/guard/容量/期限变更，详见报告115。

下一卡直接处理门槛3的支持条件/观测/接受依据并准备门槛8实际BSP/构建身份；不重复本次逐操作/现场裁决或未变六根。普通APP守卫与仅N01关闭保持。Q DebugMonitor使能刺激仍unsupported-required-F411，不能把完整Q通过解释为硬件最终签收。

报告116随后只改变任务侧RpcReply编码器，字节/验证/授权/分派/等待契约保持；新增H401/387/Python80及定向双profile15组42次覆盖变化和共享现场，有限服务适用性按影响复用，不把本节115的160次旧输入标作当前全套。新双native/RX根取资源52，旧MSP/其他根仍须按新ELF重绑；资源3/模式8与完整验收继续独立，守卫不变。

## 23. 静态账收口后的正常模式开发边界

报告117/资源53已将116双native的六根PSP、支持的16阶段MSP及域/池/owner重绑；无生产源码变化，不再要求重复求值。本节冻结门槛8的有限实施安排，不是已交付的正常模式，也不提前签收门槛3。2.6全部成立之前不删除main编译守卫，不用probe或link-only改名代替正常固件。

### 23.1 先裁决的资源问题

静态支持范围已经明确：正常五任务权限FPU=false、基本现场、固定四位F411优先级/两层普通异常、fresh无软定时器/trace回调、致命异常重基不返回。当前差额以资源53为准。下一卡只判定该范围内实验运行需要的观测及接受依据，不新增任意回调/全FP矩阵，不以余量为正、64字未告警或任意百分比自动接受。

当前双profile Q已有正常协议、背压/联合十窗、最大载荷和现场证据，但不是同一native ELF/实际BSP。native最终水位、物理IRQ、性能及F411必须另验。若预集成接受仍缺离线证据，应指定一个已有正式入口、具体刺激/断言及退出条件；若缺的是实际正常候选或物理观测，按阶段如实记录，不重复静态求值或将其泛化为新的服务CPU积。不能以本节消除2.6或2.10的原要求。

### 23.2 模式8的有限实现包

| 位置 | 已有实现与待做动作 | 本包退出条件 |
|---|---|---|
| main.rs / protected_startup.rs | 正常mpu分支已有protected_startup::run；实际初始化/装配无需重写。资源接受后才替换迁移拒绝守卫，保留非F411及互斥配置拒绝 | 正常分支只接同一生产run，不走probe/register或layout halt；默认可信APP不变 |
| board_profiles.json / build_board.ps1 | 正式Mode尚无protected-app；已有role7及F411实际BSP。新增显式模式/板支持，选择mpu而非probe/layout，不新增第二套BSP/启动编排 | F411 release成功；debug明确结果，资源不足不能标PASS。非F411、不兼容MpuCase及混合模式在构建前拒绝 |
| firmware_identity.rs / build.rs / firmware_identity.ps1 | PROTECTED_APP=7及flags=3已实现，复用而非再造新身份 | 正常ELF为role7/variant0/runnable，既有审计仍role5/6且不可烧录；从真实ELF核验，不仅信旁挂JSON |
| flash_board.ps1 /身份测试 | 复用已有身份/板型/文件lease检查和正式烧录入口，不新增直接探针调用 | 无硬件stub验证错误板/身份、改名审计镜像及无旁挂副本仍拒绝；这不产生真实烧录授权 |
| 正式Q/H与构建回归 | 依据实际修改范围执行，不为模式选择重新铺服务参数积；启动/ABI/联合进度/基本与FP/IRQ及旧调度契约保留 | 新候选源/ELF身份和每次实际结果可查；共用源码改变后旧源PASS不移植，正常授权/容量/优先级/截止不变 |
| README /架构/正式脚本说明 | 使用统一名称protected-app，写明显式实验模式、正常watchdog和CPU隔离边界 | 与实际可执行配置一致，不能把准备计划写成当前支持能力；仅编译与F411验收分开 |

### 23.3 执行与停止条件

资源决策和模式准备可并行，最终开放不越过2.6。先固定最小修改集合和预期拒绝，再改配置选择/身份边界；不顺手修改worker、SVC、授权、布局或调度。出现这些生产路径的新需求时先说明必要性和回归影响，避免再次让整个预算循环失效。

本包完成须有实际正常ELF和正式入口结果，文档/模式占位不算完成。开放后重新核对实际保留根与源输入，按变化复核，不盲目重做整套静态分析。任何未解释越权/资源超限/重复完成/无解释丢失都停止对应签收。实机操作仍须当次板/探针/串口及运动设备断开确认；本批未连接硬件，F411长稳/故障/watchdog及全部N/K验收不因此关闭。

## 24. 正常模式候选与联合负载停止点

报告118已按第23节交付真实正常模式候选：正式Mode protected-app只启用mpu，使用现有role7/真实BSP与protected_startup::run，两个profile均链接到正常Reset而非审计包装。五入口及必要服务/IRQ保留，无probe/审计/旧业务owner，布局仍64/8/56 KiB。该编译图与审计图不同，不自动继承资源53绝对地址/PSP/MSP值。

有限静态前置裁决见runs/mpu-normal-mode/20261027-v1/resource-disposition.md。它只允许进入实验构建，不是native运行余量或最终2.10验收。新构建主代码只改变模式守卫/选择，服务、worker、调度与授权均不变；构建wrapper改为等待Cargo进程句柄，保存/恢复环境与源漂移检查保持。

新debug Q160751-783c53在参数24第6窗失败，Sender Ready/心跳494/请求队列2，其他收发/喂狗仍进展。失败ELF与116旧PASS完全相同，证明不是这次模式源修改产生的新测试字节，但不证明内核正确或纯宿主问题。原ELF固定指令时钟诊断十窗有进度后又在原排空截止失败；不能以换时钟或一次PASS代替定位。

因此门槛7重新打开，正常发布守卫已恢复，161811_d74c17预期编译拒绝。模式选择/role7候选实现保留，普通配置当前仍不可用；成功候选135输入已先归档，不冒称恢复守卫后的HEAD正常构建通过，也不能将旧候选烧录为已验收固件。9个实际构建/49身份检查、H401/387/Python80与七类前置拒绝保持各自范围；未运行后续Q或release Q，无硬件操作。

下一卡按手册2.16只记录失败截止的等待/队列/副本/串口/解析及完成计数，用失败路径不内联辅助避免改变热路径驻留，不改变1000 tick窗口/2000 tick排空及业务截止/优先级/容量。诊断之后才依证据决定修复对象；不新建服务矩阵或静态分析工具，不直接宣布调度器bug、死锁或仅环境问题。

报告119已完成该诊断并修复排空每tick全副本扫描、合法健康诊断分类两个夹具问题。原生产135输入不变，有限同钟对照证明最后诊断可在原截止内排空；H403/389/Python80与release11次通过，debug同源分批10/11而默认窗口仍失败。当前下一卡仅解释默认时钟/负载下有限Sender RPC执行时间线，不能以固定时钟PASS或一次默认PASS签收窗口。普通守卫/正常发布与F待验收保持，不再把已修排空/分类列为未定位项。

报告120进一步修正第三项夹具完成阶段：Sender可在队列空、客户端超时后继续处理已接受请求，排空必须等到服务回复计数齐备，原2000 tick及所有精确守恒保持。有限16行RPC/10窗五角色记录已取得；最终默认debug失败窗健康9次SVC/12次选择却无feed，非完全未调度。H405/391/Python80、release定向11次及debug其余10次通过，最终debug联合仍FAIL；三组预先冻结指令时钟同ELF全过仅记诊断。135生产/构建输入未变，无实机操作；下一卡先裁决Q功能时钟/执行预算与宿主吞吐观察职责，不无限加观察器或按PASS shift修改验收。普通守卫、完整正常资源/运行/F和仅N01关闭保持。

报告121交付独立时钟合同和正式ClockMode：默认host不变，显式instruction固定shift0最小功能单位，不拟合目标板或选用历史PASS shift。17项离线检查、新模式双profile各40组160次及host core单项通过；22个可比执行ELF相同，debug联合重复stdout逐字节相同，访客/生产源码及原断言/容量/期限不变。此功能模型可能提供远多于F411的指令预算，不自动关闭旧host联合FAIL、门槛7、普通APP或F性能。下一包明确裁决是否允许显式正常实验入口，列功能/host/目标资源与性能各自依据和残余风险，不重复时钟开发或已有观察器；普通守卫和仅N01关闭保持，无实机操作。

## 当前参考配置增量 2026-10-28

报告158已接reference_app/reference_boot四实际入口、原全资源事务、单应用UART BSP及独立protected-reference/mpu-reference/role11双构建。报告159通过正式reference-app Q入口直接编译完整生产kernel/task/timer和同一protected_startup，不复制该启动流程；debug/release各普通/pending两进程检查四私有初始化、真实SVC/MPU映射、协议边界、双客户端RX RPC和健康。

pending在第四发布trace时预置，首切换没有新增调度请求或任务SVC且初始保存现场成立；host较高优先级SysTick可重挂，未以首切换必须≤1 tick作为生产保证。Q为实际8位优先级、可信测试I/O/观察器，F411正常4位策略及物理设备仍须另验。无新硬件操作，下一卡重绑定参考候选资源/必选覆盖，再适配正常验收工具；本节不重写下列原五任务历史或旧失败。

## 25. 显式实验配置开放

报告122在修改代码前记录gate-disposition：121完整指令模型的功能结果可满足实验构建前置，不证明F411指令预算/性能或关闭默认host联合FAIL。原目标release的100 us SVC、100 us掩码、20 ms可运行等待、分类压力和至少1小时负载保持；先要求不可构建固件的物理测量会阻止必要的后续验收，因此实验生成与最终验收分开。

仅将main全面停止改为已有F411-only限制，当前135生产/构建输入与118归档正常候选完全一致；未改实际初始化、MPU/调度、五worker/服务、授权或64/8/56 KiB布局/guard/容量/截止。正式release183517_ecf528/debug183647_23c1e4通过，ELF仍为8E489359.../AC89ABDB...，使用正常Reset/真实BSP/protected_startup::run及role7/variant0/flags3，不含probe、审计包装或旧业务owner。

既有normal_elf检查器仅替换两构建目录，对真实向量/五根/ALLOC与LOAD重新核对；Flash137228/392944 B、内核静态27872/27996 B均在原范围，不是PSP/MSP峰值或实际运行余量。没有移植旧审计地址/栈数字或重求静态框架。regression183839为7 PASS/0 FAIL/2明确SKIP；七个不支持输入在构建前拒绝；身份184221-bddf9c的49项含9实际镜像通过。九个新ELF全部与118对应候选相同。

121的完整Q双profile各40/160/163源、H405/391/Python80/132源及17模式检查/4源逐哈希复核复用，main不在消费清单，不新重跑。当前只开放显式实验构建，默认app/Bench仍可信；正常实际权限/协议/资源/压力、host稳健性和F未签，N02-N25未关闭。本批未接触硬件，不提供烧录批准。下一步按手册2.17接通模式/来源感知的正常验收工具；不能拿无模式PONG或旧mpu-probe实机样本签正常APP。
