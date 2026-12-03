# CortexOS MPU 服务契约与源码盘点

版本：1.0；日期：2026-10-23；对应 [待办手册](MPU_IMPLEMENTATION_TODO.md) N01、N04-N13。

**范围补充 2026-10-28：** 用户确认CNC移出MPU首版必选，保留可选回归，当前适用性取[手册0.0节](MPU_IMPLEMENTATION_TODO.md#00-2026-10-28-批准的范围修订)。下文五任务数量、Sender业务/优先级、作业容量及Fake Bridge保留为原CNC配置契约；通用身份/授权、等待/严格截止、复制RPC、输出公平、可信边界与健康/watchdog语义仍为首版要求。参考配置清单、授权、资源、保留命令及构建身份已在第8节冻结，当前接线/构建进展见8.5；N01原契约关闭不扩展为新配置运行验收。本补充不改写历史D/C决策或旧失败。

本契约固定首版静态五任务架构的服务语义、状态所有者和资源上限，作为后续实现输入。**不是完整验收声明。** 当前服务与五个生产worker已有专用组合，静态对象/授权/通道/RPC/UART/健康已接整体预检；共享生产装配与动态身份来源账见[装配v1](PROTECTED_APP_BOOT_v1.md)。普通main/BSP/构建身份、完整矩阵/预算及F411仍缺，未完成的保护APP构建拒绝保留。下列D/C契约不因实现进度更新而改变。

## 1. 决策记录

| 决策 | 固定选择与理由 |
|---|---|
| D01 生命周期 | 启动代码创建静态任务、对象和授权；启动后不增删保护任务/对象，不复用槽位，不修改授权。不对用户开放创建可信任务、MPU 重配或回调注册 |
| D02 身份与句柄 | 句柄是公开对象编号，不是指针或秘密能力。身份取自内核当前 TCB，不能由调用参数声明；每个操作独立授权，知道别人的句柄不获得权限 |
| D03 不可变策略 | 构造器在可信启动期检查配置，消耗构造器得到只读策略，内核只安装一次。安装失败不能产生部分授权 |
| D04 等待 | API 区分 Poll、有限 ticks、Forever。有限时长 `0` 等价 Poll，超过 `i32::MAX` 拒绝；Forever 不占用超时轮。普通 sleep 保持至少一 tick 的既有约定，不把 sleep(0) 与资源轮询混为一谈 |
| D05 截止 | 成功授权必须在 D 之前完成；now==D 已到期，即便超时轮尚未扫描也不能授权。截止前已成功、截止后才恢复仍为成功 |
| D06 唯一完成 | 资源满足、超时和受支持的请求取消在临界区唯一裁决。旧 IRQ/回复不能覆写新等待；首版不以“取消请求”实现任务强制删除 |
| D07 复制 | 命令/请求/回复有效载荷最多 192 字节；UART/日志按下表单独限长。固定头独立核算且全范围受检，不把 ECHO 的 128 字节演示上限套用到命令协议 |
| D08 RPC | 串行命令客户端最多一个未完成 Sender RPC。提交成功不等于业务已执行；提交后回复超时不撤销效果、不自动重试 START/ABORT/LOAD 等操作。回复邮箱按请求者及关联 ID 路由 |
| D09 业务状态 | Sender 独占 CORE/JOB/transport/bridge 序号；RX 独占组帧与丢弃计数；内核只持有授权、等待、传输队列和驱动必需状态，不计算或接管业务状态机 |
| D10 输出分类 | 协议回复/CNCOUT 是可靠记录通道，提交前满队列可等待或返回未提交；诊断日志是独立最佳努力通道，轮询失败计数后丢弃，不阻塞健康管理 |
| D11 输出原子性 | 一条提交记录不交织、不部分入队。CNC STAT 当前连续输出的三行组成一条不超过 512 字节记录；一般 STAT/诊断逐行提交。长记录格式化在任务内完成，超长明确报错，不偷偷截断协议 |
| D12 调度 | F411 保留命令/RX/TX/健康/Sender 优先级 1/2/3/4/5 和当前时间片规则。保护路径增加有界批次与必要等待，禁止因高优先级持续可运行饿死 Sender |
| D13 默认与兼容 | 仍显式启用保护 APP。旧可信接口单独适配，不把严谨等待契约强塞给旧 Semaphore/Mutex；Bench 仍可信 |
| D14 诊断 | 普通参数/权限错误返回分类错误；CPU 越权或不可信异常现场安全记录后停止调度和喂狗。正常 watchdog 复位与专用禁用 watchdog 的稳定停机分别验收 |

这些决策变更时必须记录受影响的 N/K 条目与回归结果，不能为通过测试而扩映射、缩减作业容量或放宽截止。

当前启动接口增量：可信启动通过 `kernel::plan_protected_images` 取得候选 ID，用门面导出的 ServicePolicyBuilder/ServiceObjectKind/ServiceOperation 构造逐任务授权，再将候选 ID、镜像、策略和通道交给 `create_protected_system`。有RPC时使用 `create_protected_rpc_system`，全部设备/健康装配使用 `create_protected_health_system`，把通道、服务端点/身份/操作/回复深度、UART及HealthSpec纳入预检。提交重验 ID 和全部当前资源，失败无部分发布；预览不预占槽位，IdentityChanged 要重做身份绑定。该接口只处理固定配置，不执行传入业务闭包。旧分步创建/安装仍是独立事务，不能代替这个保证；正常main接线与完整失败矩阵仍待验收。

Controls预检现按实际操作授权要求已安装的软件后端：LedSet需要LED，PwmSet需要PWM，未授权能力非必需，重复Controls对象继续拒绝；正常五任务两者都需要。只读查询不操作GPIO/PWM，也不证明物理工作，已知缺失返回既有启动InvalidResource且不发布任务/资源。它补C07实际后端绑定，不改变D/C冻结容量、任务权限或SVC ABI；BSP先前物理配置仍不在内核事务回滚范围。

健康整批启动的内部提交顺序为：在同一外层PRIMASK临界区中预检全部配置、创建镜像、预采样所有已创建任务的栈、安装通道/UART及策略、安装健康/心跳并启动watchdog，最后退出临界区后trace。预采样和健康安装不在持有策略副本的深层`commit_services`帧内，且健康安装不持有SERVICES可变借用。普通IRQ/任务不得看到策略已发布但健康未就绪的中间状态；NMI/故障及提交后内部不变量失败不承诺回滚。没有HealthSpec的兼容入口不新增采样/watchdog操作，原错误分类、业务容量和服务授权不变。

RPC 实现限制：目前每任务全局最多一个未完成 RPC，而非每服务一个；服务数上限为 2。正常串行命令客户端符合 D08，RX 统计等跨服务调用也须串行化。RX 统计的任务侧 4 B 请求/16 B 回复与错误规则见 [协议 v1](RX_STATS_RPC_v1.md)，仍保留 16/32 B 冻结通道容量，正常循环尚未接入。传输操作、阶段错误和 12/8 B 输出头见 [ABI v1](MPU_SYSCALL_ABI_v1.md#22-复制-rpc-传输)；该实现状态补充不改变下列 C 表的目标业务容量或宣称业务迁移完成。提交前超时不迟到入队，回复到期则保留已提交业务的执行可能性；新 ID 不构成副作用重试去重。

Sender 业务实现见 [业务 RPC v1](CNC_SENDER_RPC_v1.md)：C11-C14 在 Sender 线程内处理，控制/装载回复 8 B、完整快照 140 B，仍在冻结上限内。WouldBlock 不推进发送记账，ABORT 后 banner 不自动续发；旧可信控制入队与新业务执行后回复的成功点分开。正常 APP 仍使用兼容全局状态/旧 I/O，不以专用路径替代生产迁移。

## 2. 当前可写状态与目标所有者

| 源码状态 | 当前访问者 | 迁移后的所有者与边界 |
|---|---|---|
| `app.rs::CMD_POOL/CMD_QUEUE` | RX 分配、命令取索引、健康查长度 | 删除保护路径 CMD_POOL；内核保存 8 深度完整复制队列，RX 发送、命令接收、健康/命令仅查传输统计 |
| `LINE_DROPS/CMD_DROPS` | RX 修改，命令/健康读取 | RX 私有累计计数；命令/健康通过 RX 统计请求取得复制快照，不读跨域原子变量 |
| `LineAssembler`、RX 错误历史 | RX 栈局部 | RX arena；不随请求交出借用 |
| 命令局部解析缓冲区 | 命令任务 | 命令 arena；解析返回的借用只在本域使用，RPC 复制后方可等待 |
| `cnc_sender.rs::CORE` | Sender、多个命令入口、状态查询 | Sender arena 的单所有者状态，不通过特权闭包访问 |
| `JOB`、载入标志、偏移/长度/字节池 | 命令直接写，Sender 读取 | 全部放入 Sender arena；LOAD 原文复制给 Sender，归一化与容量判断仍由 Sender 执行 |
| `CONTROL_QUEUE` | 命令写，Sender 读 | 替换成 8 深度带关联信息的请求队列；不存在“先在命令域改 JOB，再只通知 Sender”的路径 |
| `RUNTIME_ONLINE/TRANSPORT/BRIDGE_SEQ` | 命令与 Sender 共同访问 | Sender 私有，状态/切换经 RPC；每个 CNCOUT 记录只分配一次 bridge 序号 |
| `LOG_LOCK/Logger` | APP、Sender、内核诊断 | 保护任务不取得 LOG_LOCK；任务侧格式化，TX 收到副本；锁仅留于显式可信兼容/应急边界 |
| `kernel.rs` reset/watchdog 统计 | 启动、健康、命令诊断 | 内核所有；只提供受授权快照、自心跳与条件喂狗 |
| scheduler TASKS/ready/timeout/trace | 内核、诊断 | 内核所有；受保护任务不获得 TCB、就绪链表、SP 或回调访问 |
| F411 UART rings/events/ready/error counters | BSP、IRQ、设备门面、APP | 驱动/内核所有；对用户只复制数据、传输统计和等待结果 |
| F411 LED/PWM/WATCHDOG 对象 | BSP 和平台门面 | 驱动所有；只执行已授权且参数合法的固定操作 |
| soft timer 回调表 | 内核/Bench | 首版受保护 APP 不使用任意用户回调；现有五任务依赖用时钟/等待替代，不新增提权回调通道 |

Flash 常量和代码可共享只读。把某个业务全局变量改名为“服务状态”不能改变其所有者。

## 3. 跨域调用清单

以下长度为有效载荷上限，固定头及关联元数据另外预算；输出必须显式序列化已初始化字段，不能直接复制含填充/借用/指针的 Rust 结构体。一般错误为 Denied、InvalidHandle、WrongType、InvalidArgument、BadAddress、Capacity、TimeoutNotSubmitted；RPC 另有 OutcomeUnknown。正式编码和 Result 表由 N05 实现，不复用合法时钟值作为错误码。

| 编号与当前调用 | 新边界 / 调用者 | 输入 / 输出上限 | 阻塞、成功点与超时结果 |
|---|---|---|---|
| C01 `kernel::now_ticks/now_ms/yield_now/sleep_ms` | Clock / 五任务 | 标量 4 B / 4 B | now/yield 不等待；sleep 只登记时钟等待，由调度恢复，Handler 不经任务 SVC 包装 |
| C02 `register_current_heartbeat/task_heartbeat` | Health::HeartbeatOwn / 五任务 | 无外部 pid / 标量结果 | 启动时冻结超时；任务只更新自身，不开放替其他任务写心跳 |
| C03 `uart::wait_for_rx/clear_rx_event/read_byte` | AppUart / RX | 一次读量最多 64 B / 数据≤64 B | 原子检查条件并登记等待，完成后复制；不单独向用户暴露 clear 内部位产生丢失唤醒窗口 |
| C04 `uart::stats/is_ready` | AppUart / RX、命令、健康、Sender的Bridge就绪只读查询 | 0 / 固定统计≤64 B | 不阻塞；统计是单次一致快照，不返回 ring 引用；Sender无App输入/输出权限 |
| C05 `enqueue_command/take_command/CMD_QUEUE.len` | CommandQueue / RX 发送、命令接收、命令/健康查询 | 完整行≤192 B / 同上，统计≤16 B | RX 默认 Poll 入队，满队列累计 CMD_DROPS；命令可有限等待接收，短缓冲不移除队头 |
| C06 `LINE_DROPS/CMD_DROPS` 跨任务读取 | RxStats RPC / 命令、健康请求，RX 服务 | 固定请求≤16 B / 累计统计≤32 B | 请求/回复各有界；回复晚到不命中新请求。RX 高优先级按有界批次服务，不能靠共享原子变量捷径 |
| C07 `set_led/toggle_led/set_pwm_percent` | Controls / 命令 | 固定值≤8 B / 状态≤8 B | 不等待硬件忙状态；PWM 0..100，非法值无副作用；不返回设备引用 |
| C08 `system_health/reset_reason/trace_counters` | Health / 命令、健康 | 固定请求≤8 B / 单次≤128 B | 不阻塞；必要时多个有界快照，不跨调用持内核锁 |
| C09 `list_tasks/task_diagnostics` | Health::TaskDiagnostics / 命令、健康 | 一个 task id / 一项≤128 B；列表≤8个32位ID | 返回运行/栈使用/心跳等值，不返回 TCB、SP 或可变内存引用 |
| C10 `feed_watchdog_if_healthy` | Health::WatchdogFeed / 仅健康 | 0 / 状态≤8 B | 内核自行检查健康条件；普通任务和其他角色即便知道句柄也不能直接喂狗；start 只启动期允许 |
| C11 `begin_load/clear_job/load_line/end_load` | Sender RPC / 命令→Sender | 原文≤192 B / 结果≤16 B | Sender 验证并更新 JOB 后产生业务成功回复；原预处理行为不变，空注释行仍可忽略 |
| C12 `start/start_without_reset/pause/resume/abort` | Sender RPC / 命令→Sender | 固定操作≤16 B / 结果≤16 B | Sender 在其事件序列中处理控制并回复接受/拒绝；不把入队自动当成状态已经改变。异步运行结果继续由状态快照表达 |
| C13 `set_transport/inject_response_line` | Sender RPC / 命令→Sender | 模式标量或原文≤192 B / 结果≤16 B | 注入仍按 trim 后≤96 B 判断；不把较长带注释 LOAD 原文错当成 120 B 原始输入上限 |
| C14 `snapshot/status/current_*` 等 getter | Sender snapshot RPC / 命令→Sender | 固定请求≤16 B / 包含末响应的快照≤192 B | 一次取 state/machine/loading/runtime/link/计数，替代多个 getter 拼接的非原子组合 |
| C15 `cnc_uart::*`、`transport_ready` | CncUart / Sender | 读≤64 B、一次原子提交≤192 B / 统计≤64 B | 发送行+终止符一次完整入队，否则未提交；事件/定时等待使用统一完成记录；不把部分入队当成功 |
| C16 `uart_tx_task::wait/clear/drain` | AppUart / TX | 一次原子提交≤512 B，kick/drain预算≤64个就绪字节 / 计数 | 不在 SVC 等待 TXE；满 ring 时保留任务私有记录，等空间后重试未提交记录，不重复已提交记录 |
| C17 `app_log_line/emit_cnc_stat_report/emit_bridge_*` | OutputQueue / 命令、Sender 生产，TX 消费 | 完整记录≤512 B / 入队结果 | 有限等待或明确未提交；CNCOUT 只有整条记录提交才增加已发送记账，不允许诊断日志丢弃规则丢业务记录 |
| C18 `health` 日志、`kernel::log_diagnostics` 的任务侧呈现 | DiagnosticLog / 各任务生产，TX 消费 | 每条记录≤512 B / 提交结果 | 任务格式化；Poll 提交，满则计丢弃；诊断函数按记录拆分，不在特权态执行用户 fmt/闭包 |
| C19 当前全局共享队列/锁调用 | 无直接受保护入口 | 无 | 由 C05/C06/C11-C18 替代；旧 SyncMsgQueue/IrqMutex 仅可信适配，不能被映射给用户 |
| C20 创建/删除、set_priority、timer callback、raw_write/boot console | 无 APP 授权 | 无 | 启动/可信诊断或明确拒绝；不得以备用门面跳过 gate。用户 direct MMIO/内核 RAM 访问仍是 CPU 故障 |

### 3.1 UART 迁移的阻塞风险与实现增量

当前 [F411 drain_tx](../../src/bsp/f411_nucleo.rs) 在发送每字节前循环等待 TXE，一次可发送 64 字节；它是可信旧路径，**不能原样搬入关中断的 SVC**。N11 必须增加只处理就绪状态、以 TXE IRQ/事件推进的有界路径，并保留旧兼容行为。无数据或硬件不就绪必须退出，不允许等待外设后再返回。

受控 UART 已增加独立的 exact-write/ready-only drain、TXEIE 推进和 claim 后的旧入口拒绝；操作 13-18、读/写/就绪等待接入共用 WAITS。通过平台固定可信门面访问 F411 BSP，不复用旧 drain，也不执行用户回调。延后发送复用原 4096 B COPIES，不另建 UART 载荷池。QEMU 使用测试 I/O 复用 RingBuf 核心，不冒充 F411 USART IRQ；真实驱动、正常 APP 与实机仍待 N11 验收。详见 [ABI 2.3](MPU_SYSCALL_ABI_v1.md#23-受控-uart-契约)。

### 3.2 RPC 与取消

提交前：队列未获得槽位或在截止时未提交，返回 TimeoutNotSubmitted，不能迟到入队。提交后：请求已接受，若回复超时则 OutcomeUnknown，客户端不得据此盲重发；可查询独立快照观察结果。协议外不增加自动重试。

每个关联 ID 在当前静态启动周期唯一；计数耗尽明确拒绝新请求，不与仍可能到达的旧回复混淆。服务端收到回复票据才能完成，目标和调用者身份由内核填充，客户端不能伪造回复目标。服务器不能无限等待超时客户端取回复；旧票据完成被丢弃/拒绝并计数。

取消只适用于契约明确支持的未完成等待；已提交业务操作不承诺撤销。首版不支持保护任务删除/对象复用，不需要用动态任务代数掩盖悬挂引用。

## 4. 对象与权限草表

正常 APP 计划使用 12 个静态槽，最多 16；下列序号是启动清单编号，不是赋权凭据。实际 pid 由可信启动取得后绑定，不能硬编码假定五任务 pid。原型 probe 的对象表独立，不能复用其授权作为 APP 默认。

| 槽 | 对象类型/实例 | 授权 |
|---|---|---|
| 0 | Clock | 五任务分别 Now/Sleep/Yield |
| 1 | Uart / AppUart | RX Read/WaitRx/Stats；TX Write/WaitTx/Drain；命令和健康 Stats；Sender仅Stats判断Bridge链路ready |
| 2 | Uart / CncUart | Sender Read/Write/WaitRx/WaitTx/Drain/Stats；命令只通过 Sender 查询传输状态 |
| 3 | Controls | 仅命令 LedSet/PwmSet |
| 4 | Health | 五任务 HeartbeatOwn；命令/健康 HealthRead/TaskDiagnostics；仅健康 WatchdogFeed |
| 5 | MessageQueue / 完整命令 | RX Send；命令 Receive/Inspect；健康 Inspect |
| 6 | MessageQueue / Sender 请求 | 命令 Send；Sender Receive |
| 7 | MessageQueue / Sender 回复邮箱 | Sender 完成合法回复票据；命令 Receive；不得泛化为任意目标发送 |
| 8 | MessageQueue / 可靠输出 | 命令/Sender Send；TX Receive；健康 Inspect |
| 9 | Log / 最佳努力诊断 | 五任务 Submit；TX Drain；没有任意执行/格式化权限 |
| 10 | MessageQueue / RX 统计请求 | 命令/健康 Send；RX Receive |
| 11 | MessageQueue / RX 统计回复邮箱 | RX 完成合法票据；命令/健康仅接收各自回复，不互相取走 |

回复邮箱是按请求者路由的传输存储，不是可被所有 Receive 调用者竞争出队的普通队列；该差别必须由 N09/N10 的对象实现与操作验证落实。授权表本身不替代队列/设备实现。

### 4.1 已实现的策略模型

[service_policy.rs](../../src/task/service_policy.rs) 的句柄格式为 `0xC001_KKSS`：固定前缀/版本 `C001`，类型字节 KK，槽号 SS。静态对象不复用，无动态代数。格式中任何信息都不被当作调用者权限。

`PolicyBuilder::define/grant` 检查对象容量、重复定义、主体验证和操作类型；`finish` 消耗构造器，`Policy` 只有查询/授权。常规配置给 16 个对象、最多 8 个 task 表项，策略内容预算不超过 640 B，包装/运行状态另计入 N03。

早期信号原型要求域 SIGNAL 位及对象级授权，采用 `r1=handle`、`r2=timeout_ticks`，仅作为历史 probe 适配保留。当前时钟/信号/队列/RPC/UART 的版本化操作取 [ABI v1](MPU_SYSCALL_ABI_v1.md)，身份来自 current pid；其他声明的对象类型不因此自动拥有运行服务，日志/健康等仍待落实。

## 5. 容量与背压冻结值

实现增量：时钟/信号/队列/RPC/UART/日志复制使用 [SVC ABI v1](MPU_SYSCALL_ABI_v1.md)，逐操作授权、状态和值分离；原型编码不是当前正式门面。LogSubmit 为非阻塞提交/计丢弃，LogDrain 为纯载荷复制；新增 LogInspect 需独立授权，不因 Submit/Drain 自动获得，专用测试角色的 Inspect 权限不外推为正常 APP 授权。正常授权清单仍按 N04 落实。D01-D14/C01-C20 的所有权、容量及等待语义不因此改变，原 N01 盘点快照不改写。

控制/健康实现补充：C02/C07-C10 已有固定服务编码与静态 HealthSpec。心跳只更新当前任务，启动冻结 1000 ms；唯一 manager 受内核全成员新鲜检查后才能请求 feed。健康/trace/单任务/列表分别为 52/36/64/32 B，显式小端且无内部地址。watchdog 的正常 1500 ms 与专用显式禁用分别配置；QEMU 使用测试设备，不证明硬件复位、正常 APP 或时延已验收。精确字段与剩余 canary 扫描时延问题见 ABI 第 2.5 节。

C08/C09 的受保护实现现读取历史采样缓存，52/64 B 形状不变；新增 StackSample 在 TaskDiagnostics 授权下每次至多读取 32 字，32 B 返回进度/时间戳。静态启动预热，生命周期清理，未知缓存 NotReady，旧可信直接扫描另保留。差异见 ABI 第 2.6 节，不把缓存假称瞬时一致全栈读数或峰值证明；正常健康循环仍须有界推进及实机时延/栈预算验证。

| 资源 | 首版上限/选择 | 失败行为 |
|---|---|---|
| 任务/域 | 5 个业务任务 + Idle，内核最多 8 task；保留既定 64/56/8 KiB 布局 | 配置不满足拒绝，不扩 arena |
| 业务命令 | 192 B，8 条完整消息 | RX Poll 满队列计 CMD_DROPS，不截断；命令按有界批次处理 |
| Sender 请求 | 192 B，8 条，命令最多一个未完成请求 | 满时按 Wait 处理；队列超时不提交 |
| Sender 回复 | 192 B，最多一个命令客户端槽 | 完成有界，不等失效客户端；未知结果不能自动重试 |
| RX 统计 | 请求≤16 B，最多 2 个客户端；回复≤32 B/客户端 | 不把共享业务计数搬入特权状态；过期回复拒绝 |
| 可靠输出 | 512 B/记录，8 条 | 有限等待；没有部分记录提交或隐式丢弃 |
| 诊断日志 | 512 B/记录，8 条，独立队列 | Poll，满时明确丢弃计数；TX 采用最多 8 条可靠输出后允许 1 条诊断的有界服务策略 |
| UART | 保留每端 RX 256 B、TX 1024 B；读批次64 B；发送仅就绪处理 | 新提交要求完整接受或未提交；不忙等、不复用会丢尾部的旧 push_slice 语义 |
| G-code/JOB | 归一化行120 B，128行，8192 B字节池；控制队列8，在途32 | 维持原错误文本和容量；分别测试行数/字节池先耗尽 |
| 内核等待表 | 每 task 最多一个活动阻塞调用；对象/关联信息固定容量 | 耗尽拒绝且无部分登记；无限等待不占 timeout 项 |

512 B 是格式化完成记录的上限，不保证任意长度 Debug 输出能容纳；N12 对当前协议所有固定格式做上界测试。通道头/槽管理及工作缓冲区仍由 N03 逐项记账，表内不是已通过的真实 RAM 占用报告。

## 6. 负载与时限验收配置

- F411 release 正常保护 APP，115200 baud、原优先级与时间片；心跳超时1000 ms，健康周期250 ms，看门狗1500 ms，报告周期5000 ms。任务在每次有界业务批次和阻塞调用前后更新自心跳。
- UART/命令/日志事件轮询与等待按业务分别选择；常规 UART/输出/RPC 客户端有限等待默认200 ms，正常工作流不得依赖 Forever 掩盖饥饿。Sender 自身10 ms推进、100/1000 ms状态轮询及原 banner/abort时限保持。
- 新 RX 每批最多64 B，命令每批最多8条；积压时仍必须留出其他任务推进机会。有界批次本身不证明饥饿已解决，N22 以实际持续输入与 Sender 推进计数验收。
- 性能初始门槛：正常 release 验收负载下，SVC 不包含任务阻塞时间的观测处理最大值≤100 us，关中断段观测最大值≤100 us；可运行任务的观测调度等待≤20 ms。用实机周期计数/受控记录测量，不在关键区格式化日志；QEMU 不作为微秒性能依据。
- 压力包含至少10,000次可复现交错，以及 F411 至少1小时协议+Fake Bridge+诊断压力；每个诊断压力周期达到队满并验证丢弃统计，可靠输出拒绝/超时与输入输出计数守恒。禁止把可预期的普通拒绝计成成功业务执行。
- 以上是待测量门槛而非 WCET 证明。若目标不满足，保留失败样本和原因，先评审服务工作量/调度/负载契约，不在测量后无记录地提高门槛。

## 7. N01 验收与后续状态

N01 的状态所有者、跨域调用、长度、权限、等待/取消与提交语义已由本文 C01-C20 和 D01-D14 给出实现输入。运行实现/最终 wire 编码/资源占用/性能与实机验证仍按 N02-N25 单独关闭，不从契约文本推导为完成。

后续每新增一个直接内核/驱动/跨任务调用，必须先更新本清单；任何无法归入 C01-C20 的路径应被视为迁移缺口，而不是默许通过旧可信 API。

## 8. CNC 独立参考配置契约 2026-10-28

本节起于手册11.13第一卡，固定新参考配置实现输入，不修改原CNC五任务配置的D/C语义。清单实现为`src/reference_app_config.rs`；冻结时仅有宿主证据，当前接线/构建状态取8.5节。以下运行行为为验收契约，不据规范文本推导CPU或实机已通过。

2026-10-28命令增量：参考分派/有界循环在`command_worker`实现，Io与可选SenderIo分离，`ServiceIo<NoSender>`不保存Sender句柄；原五任务入口保留显式SenderEndpoint。下表旧源码依赖为改造起点，命令范围见[命令循环第5节](COMMAND_WORKER_v1.md#5-cnc-独立参考命令路径)及报告157；后续四任务发布/BSP/正式模式见8.5和报告158，不把H推导为CPU通过。

### 8.1 源码依赖与必要改动

| 路径 | 当前源码事实 | 新参考配置处理 |
|---|---|---|
| `command_worker::handle` 的普通STAT | 先RX统计/健康/UART/队列，再`cnc_report`，最后TASK行 | 保留STAT头和实际任务列表，移除参考模式的Sender查询/CNC行；可选CNC模式文本不变 |
| `CNC ...` 分派 | 所有合法CNC命令调用Sender；部分错误会进入未知输入协调 | 参考模式对以CNC为命令词的请求稳定返回`ERR unsupported\r\n`，不发RPC、不改业务状态；不含额外命令词的`CNC`也如此 |
| `unknown_fields` / `looks_like_grbl` | `ok`、`error:`、状态/启动文本可先查Sender transport，再注入回应 | 参考模式返回`ERR unknown\r\n`；不查Sender、不转发，不把这些行默默当已消费的设备回应 |
| `command_worker_services::ServiceIo` | 结构强制包含Sender请求/回复句柄 | 参考任务适配必须真实省略这两个端点，不能用无效哨兵句柄或伪造Sender服务填充 |
| `protected_boot` / `protected_app` | 五类型、五静态入口、五身份和两RPC固定装配 | 新入口只装配下述四类型；继续用生产全量预检/发布/首次SVC，不手工写TCB或MPU |
| RX/TX/健康生产循环 | 无Sender业务状态依赖；健康任务按实际task列表采样，RX统计已有两个客户端 | 复用循环与ServiceIo；不再写一个简化健康/串口应用；保持日志公平、批次、阻塞及心跳规则 |
| F411 `BoardContext::take` | 当前非Bench路径同时初始化USART1 CNC端、USART2应用端、控制与watchdog | 参考模式仅启用所需应用UART；同步调整实际中断策略与来源审查，不保留未声明USART1依赖；原CNC/可信/测量配置保持原行为 |

命令边界先识别首个命令词，再按现有大小写/空白规则分类；`CNCX`属于未知命令，不借前缀匹配误判为CNC。空行仍无回复；PING/ECHO、LED/PWM、解析错误及192/193字节组帧恢复沿用已声明契约，参数/权限错误不伪装成成功。普通STAT不再输出CNC字段是新配置的显式差异，不能让旧Fake Bridge解析器误认兼容。

### 8.2 任务、私有域与启动

角色顺序固定为命令、RX、TX、健康；TaskId由可信启动预览/提交取得，不等同于角色编号。每个任务为Protected，原型/PROBE/FPU权限为0；Idle可信且不加入应用心跳成员。

| 角色/私有类型 | 优先级 | arena | 栈保留/实际可用 |
|---|---|---|---|
| 命令 / CommandPrivate | 1 | `0x20018000`，8 KiB | 4 KiB / 4064 B |
| RX / RxPrivate | 2 | `0x2001C000`，4 KiB | 2 KiB / 2016 B |
| TX / TxPrivate | 3 | `0x2001D000`，4 KiB | 2 KiB / 2016 B |
| 健康 / HealthPrivate | 4 | `0x2001A000`，8 KiB | 4 KiB / 4064 B |

沿用现有四域物理分区与每栈底32 B guard，总arena为24 KiB；原Sender `0x20010000..0x20018000`的32 KiB不分配给任何参考任务，不借用、不回收，也不扩大其他域。链接USER仍保留原56 KiB，内核64 KiB、MSP8 KiB不变。共享Flash只读可执行，各arena读写不可执行，guard无访问；切换后旧域权限撤销。宿主布局通过不替代ARM链接、真实初始化、PSP/MSP或CPU权限证据。

正常启动仍整体预检镜像/对象/授权/通道/RPC/UART/HealthSpec，再在受控提交阶段发布；失败无半配置，末项错误修正后可重试。心跳1000 ms、watchdog1500 ms、健康周期250 ms、报告5000 ms保持；正常配置不能沿用专用探针的禁用watchdog策略。

### 8.3 对象、授权与容量

对象槽保持既有线级编号，只有0/1/3/4/5/8/9/10/11定义，2/6/7不定义、不重用：原CNC UART、Sender请求和回复的旧句柄必须InvalidHandle，不给其他对象别名。其余空槽同样无对象。

| 任务 | 授权的固定操作 |
|---|---|
| 全部四任务 | 自己的HeartbeatOwn、ClockSleep |
| 命令 | AppUart统计；LED/PWM；健康快照/任务诊断；命令Receive/Inspect；可靠输出Send；RX统计RpcSubmit/RpcWait |
| RX | AppUart Read/Stats；完整命令Send；诊断LogSubmit；RX统计RpcAccept/RpcReply |
| TX | AppUart Write/WaitTx；可靠输出Receive；诊断LogDrain |
| 健康 | ClockNow；AppUart统计；健康快照/任务诊断及受条件约束的WatchdogFeed；命令Inspect；诊断LogSubmit；RX统计RpcSubmit/RpcWait |

不授予Command/TX/RX未使用的ClockNow，也不授予命令未使用的LogSubmit。TaskDiagnostics包含现有StackSample别名权限，授权表和负向测试须如实覆盖。无Signal/PROBE、授权修改、设备MMIO、直接喂狗、跨域可写指针或任意特权业务闭包。

| 通道槽 | 深度 × 最大载荷 | 所有者/方向 |
|---|---|---|
| 5 完整命令 | 8 × 192 B | RX发送，命令接收；命令/健康可Inspect |
| 8 可靠输出 | 8 × 512 B | 命令发送，TX消费；提交失败不隐式丢弃 |
| 9 诊断 | 8 × 512 B | RX/健康提交，TX消费；满队列按契约计数 |
| 10 RX统计请求 | 2 × 16 B | 命令/健康为两个独立客户端，RX服务 |
| 11 RX统计回复 | 2 × 32 B | RX只回复本服务已接受ID，按客户端邮箱路由 |

一条RPC绑定request10/reply11，两个客户端身份动态绑定；单任务仍最多一个未完成RPC。五通道共28槽、9824 B有效载荷，原内核MessageBank仍为37槽/11552 B，COPIES、等待/授权/驱动驻留不因未用Sender自动消失，必须按新候选map记账。AppUart唯一绑定slot1，RX/TX rings为256/1024 B；原CNC静态缓冲区是否仍被链接，按实际ELF记账，不能先宣称已节省RAM。

严格截止、先复制后判断、唯一完成、旧回复拒绝、提交后未知和不盲重放保持。只读RX查询不覆盖有副作用RPC的通用机制验收；两服务/Signal/Yield/UartWaitRx/Drain/LogInspect等不由正常任务使用的内核能力仍按专用机制用例验收，不为了覆盖给普通任务增权。

### 8.4 配置身份与验收衔接

新正式模式为`protected-reference`，Cargo选择`mpu-reference`并要求F411/MPU；独立role11、variant0、flags3。入口/身份及双profile构建有独立检查，实际四任务CPU范围见报告159，不作实机签收。旧role7/8/10与默认可信app/Bench编码不变；新模式与probe/layout/timing/Bench/uart-probe互斥，不支持板型或保护能力时明确拒绝，不静默降级。

后续最小实现顺序：任务侧参考命令分派和无Sender端点适配，四类型静态入口/整批发布，F411所需UART/中断策略，正式模式/来源/固件身份。正常smoke/soak必须识别新参考协议，旧CNC工具继续仅用于可选配置；专用MPU HIL不得默认接受正常role11。测量能力按实际候选另绑定，不能直接继承role8的ELF合同。

H先验全部合法身份分配、逐操作精确授权、无CNC对象、两客户端绑定、健康成员及固定资源上限；Q/F仍需实际四个生产线程、真实MPU切换、全部角色边界和阻塞恢复。四域Q跨域矩阵为4×3×2=24个独立故障样本，不使用旧五域40项冒充新配置结果；通用机制、FP/IRQ、watchdog、性能和1小时负载门槛不减。旧host健康进度/151时基FAIL保留，不因CNC移出或配置宿主测试通过而解除。

### 8.5 正常入口接线增量

`reference_app`将四个既有私有类型静态绑定到实际生产worker；命令使用reference_run及ServiceIo<NoSender>，其他三任务使用原run/ServiceIo，每个入口确认非特权Thread。`reference_boot`用四个zeroed_static描述、动态身份、Manifest及原create_protected_health_system整批预检/提交。共享protected_startup按可信构建选择该boot，不增加可由运行任务选择的入口或SVC参数；原五任务模块在参考配置中不装配。

F411参考BSP不配置PA9/PA10串口、不初始化USART1；完整中断策略只允许USART2 IRQ38，保留应用UART/控制/健康watchdog和原核心时钟/异常策略。未用CNC驱动静态存储是否被链接按实际ELF记账，不因只有一个端点宣称RAM全已回收。

宿主四镜像描述/真实纯规划/发布参数与启动顺序已有证据，但该套提交和设备使用host doubles，不等于CPU。双profile实际role11 ELF保留四生产入口和原启动/SVC，未链接旧APP/Sender/probe入口，见报告158。报告159另取得共享四真实任务CPU：独立reference-app Q双profile各普通/pending两进程，真实初始化/MPU映射/SVC、双客户端RX RPC、协议边界和健康通过；测试设备/额外观察器不是目标性能、物理IRQ/watchdog或完整故障矩阵。报告160已绑原生布局/owner/四私有ABI与Idle/RX/TX/健康条件基本PSP；内核池不缩、CNC rings1312 B仍驻留、Sender32 KiB预留。下一卡补命令PSP/完整MSP，再汇合必选覆盖与正常验收工具。旧smoke/soak及默认专用HIL继续拒绝role11，不能假用CNC业务判据。

### 8.6 有序接收损坏边界（2026-10-29）

受保护AppUart的UartRead新增明确RxDiscontinuity错误21，保留原授权、请求布局、完整输出范围校验和唯一截止裁决。驱动从初始化起保留错误样本及队列丢失的位置；读取不得越过gap复制，gap完成时不写用户输出。RX取消当前部分行并丢弃到下一个可信LF，错误DR中的LF不能授权恢复；不据累计统计计数推断位置。详见[RX契约](RX_WORKER_v1.md#3-错误与计数)。

两端RX字节容量仍各256，u16槽仅增加元数据，不扩大映射/arena/命令容量；新map及受影响栈须另核对。RX保留既有UartStats诊断授权，但正常组帧路径不再调用两次统计服务。可信旧API及可选CncUart仍通过显式raw适配读取原DR字节，不自动取得新损坏行保证。此变更只解决错误传播/禁止残缺分派，不证明debug接收延迟或实机丢字节根因已经解决。
