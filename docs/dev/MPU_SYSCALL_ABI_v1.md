# CortexOS SVC ABI v1

日期：2026-10-24。状态：时钟、信号、复制队列、RPC、UART、日志复制与控制/健康服务基础已接入；正常五任务 APP、完整输出及硬件看门狗验收仍未完成。QEMU 的 UART/输出/控制/看门狗设备使用测试 I/O，CPU 仍运行真实模拟 MPU；本文不是整体保护方案验收。

依据：[服务契约](MPU_SERVICE_CONTRACT_v1.md)、[架构基线](MPU_NATIVE_ARCHITECTURE.md)、[待办 N05/N06](MPU_IMPLEMENTATION_TODO.md)。生产编码与检查位于 `src/task/syscall_abi.rs`、`src/task/user_buffer.rs`、`src/task/protection.rs`。

## 1. 调用与返回

仅使用 PSP 的受保护 Thread 通过任务门面发出 `svc 1`。可信 Thread 和 Handler 调用该门面返回 `WrongContext`，不发 SVC；可信内核操作使用原内部入口，不假冒受保护调用者。

| 寄存器 | 调用 | 返回 |
|---|---|---|
| R0 | 选择字：高 16 位 `0x4358`，随后 8 位版本 `1`，低 8 位操作号 | status，`0` 唯一表示成功 |
| R1 | 对象句柄 | 成功值或错误 detail |
| R2 | 请求字节地址 | 不作为返回值使用 |
| R3 | 请求字节数 | 不作为返回值使用 |

例如 ClockNow 选择字为 `0x43580101`。版本不支持与操作不支持分别返回错误；非该 magic 的旧选择字不属于此 ABI。任务包装始终生成合法 magic；低层原始调用不应把旧选择字交给 v1 解码器。

R1 的全部 32 位都属于数据空间，`0xFFFFFFFF`、`0xFFFFFFFE` 等不是成功值中的错误哨兵。`Reply::decode` 依据 R0 判断，未知 status 安全映射为 Protocol，不通过整数转换构造无效 Rust 枚举。

无参数操作要求 `R2=0, R3=0`，不接受携带非零指针的空请求。请求是明确长度的小端字节序列，不是 Rust/C 结构体内存镜像；不得传借用、函数指针、闭包、隐式填充或原生 enum/bool 布局。

RpcReply任务侧编码器直接生成12 B的`id/address/length`，不经20 B的QueueSend请求或等待编码器；操作11没有等待字段。地址和长度仍先转为受检u32，二者同时超出宿主u32范围时仍先报BadAddress；ID/物理范围/授权验证仍由既有调用者与分派路径负责。本项只改变任务侧临时值/调用链，不改变ABI版本、字节布局或提交/回复截止契约。

## 2. 已实现操作

| 操作号 | 操作 | 请求 | 对象授权 | 成功 R1 |
|---|---|---|---|---|
| 1 | ClockNow | 0 B | ClockNow | 当前完整 u32 tick |
| 2 | ClockSleep | 4 B：`ms:u32` | ClockSleep | 0；睡眠结束后返回 |
| 3 | ClockYield | 0 B | ClockYield | 0 |
| 4 | SignalWait | 8 B：`mode:u32, ticks:u32` | SignalWait | 0；阻塞时恢复后返回 |
| 5 | SignalGive | 0 B | SignalGive | 0 |
| 6 | QueueSend | 20 B：`address, length, tag, mode, ticks`，均 u32 | QueueSend | 0，载荷已复制并提交 |
| 7 | QueueReceive | 16 B：`address, capacity, mode, ticks`，均 u32 | QueueReceive | 载荷字节数，不包含 8 B 输出头 |
| 8 | QueueInspect | 0 B | QueueInspect | 当前已入队条数，不包含等待发送者 |
| 9 | RpcSubmit | 20 B：`address, length, opcode, mode, ticks`，均 u32 | 请求句柄 RpcSubmit | 已提交的非零 RequestId |
| 10 | RpcAccept | 16 B：`address, capacity, mode, ticks`，均 u32 | 请求句柄 RpcAccept | 载荷字节数，不包含 12 B 请求头 |
| 11 | RpcReply | 12 B：`id, address, length`，均 u32 | 回复句柄 RpcReply | 0；非阻塞地交付回复 |
| 12 | RpcWait | 20 B：`id, address, capacity, mode, ticks`，均 u32 | 回复句柄 RpcWait | 载荷字节数，不包含 8 B 回复头 |
| 13 | UartRead | 16 B：`address, capacity, mode, ticks` | UartRead；非轮询另需 UartWaitRx | 实际复制字节数 |
| 14 | UartWrite | 16 B：`address, length, mode, ticks` | UartWrite；非轮询另需 UartWaitTx | 完整提交字节数 |
| 15 | UartWaitRx | 8 B：`mode, ticks` | UartWaitRx | 0；RX 非空的就绪提示 |
| 16 | UartWaitTx | 12 B：`space, mode, ticks` | UartWaitTx | 0；TX ring 空间足够的就绪提示 |
| 17 | UartStats | 8 B：`address, capacity` | UartStats | 40；一致快照已复制 |
| 18 | UartDrain | 4 B：`budget` | UartDrain | 本次写入外设 DR 的字节数 |
| 19 | LogSubmit | 8 B：`address, length` | LogSubmit | 1=已复制提交，0=诊断队满丢弃且已计数；不阻塞 |
| 20 | LogDrain | 16 B：`address, capacity, mode, ticks` | LogDrain | 实际载荷长度；输出无头 |
| 21 | LogInspect | 8 B：`address, capacity` | LogInspect | 24；统计副本已写入 |
| 22 | QueueReceiveBytes | 16 B：`address, capacity, mode, ticks` | QueueReceive | 实际载荷长度；输出无头 |
| 23 | HeartbeatOwn | 0 B；不接受 pid 或超时参数 | HeartbeatOwn | 0；仅更新当前任务 |
| 24 | WatchdogFeed | 0 B；不接受 healthy 参数 | WatchdogFeed | 1=驱动接受喂狗，0=未喂狗 |
| 25 | HealthRead | 8 B：`kind, address` | HealthRead | 固定输出字节数，kind=0 为 52 B 健康，1 为 36 B trace |
| 26 | TaskDiagnostics | 8 B：`pid, address` | TaskDiagnostics | 单项 64 B；pid=`u32::MAX` 时写 32 B 列表，R1 为任务数 |
| 27 | LedSet | 4 B：`action`，0 关/1 开/2 翻转 | LedSet | 0；设备不可用返回 DeviceUnavailable |
| 28 | PwmSet | 4 B：`percent`，0..100 | PwmSet | 0；设备不可用返回 DeviceUnavailable |
| 29 | StackSample | 8 B：`pid, address` | TaskDiagnostics | 32；一步采样状态，至多读取 32 个栈字 |
| 240 | ProbeScalar | 4 B：不透明 u32 | 仅 `mpu-probe` 且域有 PROBE，R1 输入必须为 0 | 原值；用于验证全数据空间与 Flash/arena 输入 |

正常保护配置拒绝操作 240，即使解码器识别其编号；它不是 APP 授权服务，不返回用户函数或执行用户回调。其余新服务必须增加明确操作/参数定义与测试，不能重载现有字段来暗中解释任意业务调用。

2026-10-29增加错误status=21/RxDiscontinuity（detail=0）：受保护AppUart的UartRead在有序接收gap处单独完成，不复制任何用户输出；此前可信字节前缀可以在更早的一次成功读取返回，之后字节必须在gap被消费后另读。该错误不是超时、无数据、权限拒绝或请求重放许可，不改变操作号/请求布局或截止唯一裁决。新RX循环必须取消当前部分行并丢弃到下一个可信LF。可信旧字节接口及可选CncUart仍为显式raw兼容，不承诺该保证；完整说明见[RX契约](RX_WORKER_v1.md#3-错误与计数)。

ClockSleep 的时长转换为 tick 后不得超过 `i32::MAX`；`ms=0` 保持至少一 tick 的既有睡眠语义，不等于资源轮询。ClockYield 保留原调度/时间片规则，不承诺低优先级任务立即运行。

SignalWait 的编码：

| mode | ticks | 语义 |
|---|---|---|
| 0 | 必须为 0 | Poll |
| 1 | `0..i32::MAX` | 有限等待；0 等价 Poll |
| 2 | 必须为 0 | Forever，不建立截止 |

其他 mode 或保留字段组合一律拒绝。有限时长 `0xFFFFFFFF` 不表示 Forever；任务 API `Wait::For(u32::MAX)` 明确失败，无限等待必须使用 `Wait::Forever`。

### 2.1 复制队列

收发沿用 SignalWait 的 mode/ticks 编码，超半范围拒绝。请求中的地址是待校验的用户缓冲区数值，不是可解引用的内核对象句柄；内核先复制请求，再校验并复制载荷。任务侧编码器拒绝超出 ARM u32 的地址/长度，不在宿主上静默截断。

- 最大载荷按静态通道配置，命令通道为 192 B/8 条；内核通用上限 512 B/8 条。零长度消息是有效消息，不等于队列为空。消息 tag 是不透明 u32，业务协议另行解析。
- 接收缓冲为 `tag:u32 LE, length:u32 LE, payload:[u8;length]`，容量包含 8 B 头，上限 520 B；192 B 命令需要 200 B 缓冲。成功只写头和实际载荷，不写尾部，不复制 Rust 填充。
- 发送在入队前复制输入；阻塞发送的副本留在内核，不保留输入切片。入队成功即服务提交点，之后发送者改写不影响消息。队满 Poll 或入队前到期均返回 TimeoutNotSubmitted，不会在后续腾出空间时补交。
- 接收校验完整可写容量，输出只能在当前 arena 且不覆盖 guard/活动异常帧。短缓冲返回 BufferTooSmall，detail 为所需完整容量；不弹出队头，不修改输出。空队列 Poll/到期返回 TimedOut，不登记或不残留同次等待。
- 每个通道的入队 FIFO 与等待者选择分开：等待者按当前有效优先级再按票据 FIFO。消息提交、出队与完成裁决在同一内核临界区；已到期等待不能消耗消息或迟到提交。
- 普通队列不是按请求者路由的 RPC 回复邮箱；这些操作不能代替 Sender RPC 的票据、去重与提交后 OutcomeUnknown 协议。

### 2.2 复制 RPC 传输

RpcSubmit/Accept/Wait 沿用上述 mode/ticks 编码。每个调用的有限等待从该次进入内核时计算截止；提交和等待回复是两个阶段，**不共用一个隐含总截止**。需要端到端预算的业务必须从自己的剩余预算显式计算第二次等待。

- `RpcSpec` 在可信启动期绑定请求槽、回复槽、唯一服务器及客户端掩码。两槽均为 MessageQueue 类型，但只能授予对应的 RpcSubmit/Accept/Reply/Wait 操作，不允许普通 QueueSend/Receive/Inspect 绕过 RPC 状态机。重复端点、额外/缺失操作、错误身份或缺失通道在整体发布前拒绝。
- 请求与回复有效载荷分别不超过 192 B，并进一步受各通道 max_payload 限制。零载荷有效；完整写容量要求分别为 12..204 B、8..200 B，包含固定头。超出上限返回 InvalidArgument，不按最大消息截断。
- `RpcAccept` 输出为 `id:u32 LE, opcode:u32 LE, length:u32 LE, payload`；`RpcRequest::payload` 只借用服务器自己的接收缓冲。`RpcWait` 输出为 `id:u32 LE, length:u32 LE, payload`；任务包装重新检查返回 ID 和长度。
- 所有输入载荷先校验并复制；请求/输出不能覆盖活动异常帧，输出只能在当前 arena。短缓冲返回 BufferTooSmall 和所需完整容量，不改输出、不取走队头或邮箱回复；增大本域缓冲后可重试。
- RequestId 为启动内全局单调非零 u32，耗尽返回 Capacity，不回绕复用。失败提交可能消耗编号，因此不保证连续。编号不是权限；当前任务和服务绑定决定可提交、接收或消费的对象。
- 当前实现最多 2 个 RPC 服务，每任务全局最多 1 个未完成 RPC；第二次提交返回 Busy，包括在另一服务上提交。它与每任务最多一个活动阻塞记录分别计账。等待回复不持有服务器需要的业务锁。

| 阶段/交错 | 返回与资源规则 |
|---|---|
| 请求已入队 | RpcSubmit 返回 ID；只表示复制提交，不保证服务器已消费或业务执行 |
| 队满 Poll 或有限提交到期 | TimeoutNotSubmitted；清理本次未提交副本/预留，不会在后续腾出空间时补交 |
| 队满后阻塞提交成功 | 通过同一等待表恢复，R1 返回本次预留的原 ID，不是临时占位值 0 |
| 尚无回复的 Poll/For(0) | NotReady；保留原调用和 ID，可再次等待，不解释为业务未执行 |
| 有限回复等待到期 | OutcomeUnknown，detail=ID；释放客户端匹配，不撤销已排队/已执行请求，不自动重发 |
| 截止前回复已完成，但任务晚恢复 | 仍返回成功；不以重新获得 CPU 的时间改判 |
| 正确回复与消费 | 服务器只传 ID；内核将已分派请求路由到原客户端固定槽。消费恰清理一次，零载荷回复也占有效槽 |
| 迟到/重复/他人 ID | StaleRequest；不写新请求的槽。服务器无须等待失效客户端取走旧结果，继续处理后续请求 |

回复槽按客户端在掩码中的序号分配，深度必须等于客户端数；不是共享 FIFO。一个客户端不消费自己的回复不能窃取或挡住另一个客户端的槽。正常 Sender 为一个客户端/一槽，专项使用两个客户端验证该边界；不改变正常容量。

RpcReply 不提供等待参数或目标 pid；仅允许已接收本服务请求的服务器回复。内核在临界区先处理到期，再验证路由、复制到固定邮箱并完成有效等待；已经到期的等待不能被回复重新授予。旧/重复回复拒绝计数在 u32::MAX 饱和，不回绕；不是无限精度审计计数。

RPC 内核只处理不透明 opcode/字节，不实现 LOAD/START 等业务，不承诺 exactly-once 业务语义。客户端结果未知后使用新 ID 重试可能重复产生副作用；操作幂等、状态确认和必要的去重由 N10/N14 的业务协议定义，不能由传输 ID 推导。

Sender 的任务内操作号、业务结果与完整快照见 [Sender 业务 RPC v1](CNC_SENDER_RPC_v1.md)。业务 8 B 结果/140 B 快照是 RPC 的有效载荷，不与本表 R0 status 或传输 8/12 B 头混淆；业务分派不在 SVC 内执行。

### 2.3 受控 UART 契约

可信启动通过 `create_protected_device_system` 额外传入 UartSpec，绑定对象槽到 App/Cnc 两个端口，不允许 BootConsole。每个端口/槽只能绑定一次，类型、漏绑定、不支持或未就绪的驱动在整个启动事务发布前拒绝；旧无设备入口不能安装有 UART 对象却没有绑定的策略。首次 claim 后 F411 旧读写/等待/清事件/drain 拒绝操作该端口，防止与受控服务竞争；未 claim 的可信配置保持旧路径。

- 一次 Read 为 1..64 B，输出无额外头，先校验完整可写容量，只复制实际读取部分；空 RX 可轮询/有限/无限等待。阻塞接收在完成时复制数据并写 R0/R1，任务不自己读取驱动对象。
- Write 先复制完整输入，App 最大 512 B、Cnc 最大 192 B；零长度有效。TX ring 一次完整接受或不接受，满时 Poll/到期返回 TimeoutNotSubmitted，绝不迟到补交。成功只表示已入 TX ring，不保证线缆/对端已收到。
- 阻塞 Write、队列和 RPC 共用每任务一份最多 512 B 待发送副本，总计仍为 4096 B，不另分配 UART 副本池。一个任务的唯一 WAITS 记录及匹配票据确定所有权；成功/超时/失败后清理副本。
- WaitRx/WaitTx 是不消耗资源的就绪提示，不预留数据/容量；恢复后应重新检查或使用组合 Read/Write。WaitTx 的 space 为 1..端口写上限，TX 空间不是 TC 物理发送完成。
- Stats 输出精确 40 B，按十个 u32 小端依次为 ready(0/1)、rx_bytes、tx_bytes、rx_overflows、tx_overflows、rx_errors、tx_errors、tx_recovers、rx_pending、tx_pending。计数沿用驱动 u32 口径，可能回绕，不冒充无限精度审计；pending 上限为 256/1024。
- Drain 的 budget 为 1..64，只处理已经就绪的 TXE 字节；不就绪立即退出且不弹出字节。F411 新路径由 TXEIE 继续推进，RX IRQ 每次也最多处理 64 次，SVC/IRQ 不循环等待硬件。旧可信 drain 的忙等不进入这条路径。
- 完成和超时共用同一 WAITS 严格截止裁决，IRQ 只调用可信固定完成入口，不触发任务 SVC、不传业务闭包。新 DeviceUnavailable 与普通未配置/超时分开。
- WaitRx/WaitTx只观察当前就绪条件，不为调用者预留字节或TX空间；同一条件可唤醒多个等待者，恢复后实际Read/Write仍需裁决。Read/Write才消费数据/提交空间。独立uart-multi验证同类等待者的有效优先级/票据FIFO，不据此保证混合操作/不同长度的队头绕过。
- UART IRQ通知没有请求票据，只触发对当前等待及当前设备条件的重新检查；若新等待的条件确实就绪，可以合法完成新等待。禁止的是旧票据/旧结果覆盖新等待，不能把“旧通知后新等待成功”一概判为陈旧完成。空条件和重复通知不应产生虚假交付或重复消费；其测试不替代旧票据身份验收。
- 当前已登记等待按端口/方向、有效优先级及票据顺序选择；选中项条件不足时停止该方向的本轮推进，不承诺跳过大请求去满足后继小请求。Read与WaitRx共用RX选择，Write与WaitTx共用TX选择。新调用先推进旧等待，再独立尝试立即操作，因此这里不是涵盖新旧调用的严格FIFO或禁止插队保证；观察型等待也不持有资源预约。混合操作测试须区分这两个入口，不把队头阻塞推导为全局公平性。
- 到期移除UART等待后，在同一临界区先清理本次全部到期记录/副本，再重新检查受影响端口的当前条件与有效后继；不能依赖未来未必发生的设备IRQ来解除已消失的队头阻塞。后继仍按自己的原截止和优先级/票据裁决，已到期者不得迟到授予；重新检查只做有界固定驱动操作，不递归超时扫描、等待硬件或调用业务闭包。

QEMU `uart` 专项只以测试 UART rings/sink 驱动实际 SysTick 和生产服务，CPU 权限仍由真实模拟 MPU 执行；不是 F411 UART 寄存器/TXE IRQ 验收。它只在 QEMU 接受该 case，不能给 build_board/run_mpu_hil 传入 `-MpuCase uart`。

### 2.4 可靠输出与诊断日志

可靠输出使用 MessageQueue 的 QueueSend；诊断使用 LogSubmit，二者不互相冒充。可信启动为 Log 对象配置 ChannelSpec，必须为 512 B/8 条，缺失绑定或缩小容量在发布任何任务前拒绝；存储从原 37 槽/11552 B 池分配，不新增载荷池。新 LogInspect 权限位追加在原操作表之后，不改变已有位号；Submit、Drain、Inspect 分别授权，不相互隐含。

- LogSubmit 先验证并复制 0..512 B，再在同一临界区尝试提交。成功返回 1；只有有效、授权且队满的提交返回 0 并增加 dropped。坏地址/超长/错误类型/权限不足返回分类错误，不记作队满丢弃。内核标签来自当前 pid，不接受调用者伪造标签。
- LogDrain 与 QueueReceiveBytes 都返回纯载荷，容量 0..512 B，不返回 tag/长度头；零长度消息仍可成功，空队列为 TimedOut。短缓冲报告所需载荷长度，保留队头和原输出，支持严格截止的 Poll/有限/Forever。原 QueueReceive 的 8 B 头与 520 B 上限保持不变。
- QueueReceiveBytes 复用 QueueReceive 授权，仅用于普通队列；不能读 Log 或绕过 RPC 端点/邮箱。它允许 TX 直接接收至现有私有 512 B 缓冲，不为 8 B 头额外创建 520 B 栈副本。
- LogInspect 要求精确 24 B 输出，六个 u32 LE 字段依次为 queued、high_water、sent、received、dropped、saturated(0/1)。三个累计计数饱和，尝试越过上限时置 saturated，不回绕；posted/consumed/drop 的口径不可混合，received 只表示任务已出队，不等于 UART/对端收到。
- 格式化和 fmt/Display 回调仅在任务侧执行；失败或超长整条不提交。可靠输出的满队列/超时仍为 TimeoutNotSubmitted，不采用诊断丢弃策略。超时队列发送不会迟到入队，复制完成后修改源缓冲不影响记录。
- 任务侧 `output::services::ServiceTx` 以纯载荷接收并整条提交到 AppUart；`TxState` 仅保存当前私有待发记录的元数据。UART 背压时不预取/覆盖下一条，不重发已提交记录；有诊断积压时最多连续提交 8 条可靠记录后服务一条诊断。计数按 UART 接受完整记录，而非重试次数；诊断为空不阻塞可靠输出。

这些 API 不自行运行正常 TX 循环、不保证物理发送成功，也未完成所有 CNC STAT/任务诊断格式迁移。`output` 专项仅在 QEMU 接受，使用生产任务侧门面与 SVC、真实 MPU/调度和测试 UART I/O；不能传给 Native build_board/run_mpu_hil，不等于 F411 串口、正常五任务或长稳验收。

### 2.5 控制、健康与看门狗

可信启动通过 `create_protected_health_system`/`create_boot_system_with_health` 额外提供 HealthSpec，与镜像、授权、通道、RPC、UART 一起预检提交。Health 对象必须且只能有一个绑定；成员掩码恰好覆盖全部受保护任务，不含 Idle，每个成员有 HeartbeatOwn，唯一 manager 才能有 WatchdogFeed。重复 Health、漏绑定、漏成员/心跳权限、多喂狗角色及不匹配的 manager 在发布前拒绝。Controls 为平台固定设备，最多一个逻辑对象；无用户驱动指针或回调。

本版冻结 heartbeat_ms=1000、watchdog_ms=Some(1500) 或显式 None。正常保护 APP 必须使用 Some；None 留给从启动禁用 watchdog 的专用配置，不是正常 APP 降级策略。提交时为所有成员登记 TCB 心跳，然后按配置启动 watchdog；后台启动失败属于提交期硬件故障并停止启动，不返回半配置成功。旧无健康配置的创建入口遇到 Health 对象必须拒绝。

- HeartbeatOwn 只从内核 current pid 取身份，不能改超时或更新他人。心跳沿用旧契约：age<=1000 tick 为新鲜，age>1000 为 stale；这是健康年龄阈值，不把严格等待 D 当 tick 规则套用于它。年龄使用 wrapping_sub，硬件复位/长期回绕边界仍需实机验收。
- WatchdogFeed 除逐操作授权外再检查当前 manager。内核在同一临界区确认每个必需成员仍存在、已注册且心跳新鲜，再访问驱动；普通任务不能传一个 healthy=true 绕过判定。该检查至多遍历 8 个 TCB，不扫描任务栈、不格式化日志。禁用、成员异常或驱动未接受时返回 0；feed 计数沿用已有 u32 回绕口径，不冒充无限精度审计。
- HealthRead kind=0 的 13 个 u32 LE：uptime_ticks、live_tasks、registered_heartbeats、stale_tasks、stack_warning_tasks、reset_reason、watchdog_enabled(0/1)、watchdog_feeds、uart_rx_bytes、uart_tx_bytes、uart_rx_overflows、uart_tx_overflows、uart_rx_errors。reset_reason 固定为 Unknown/PowerOn/PinReset/Software/IWDG/WWDG/Brownout/LowPower 的 0..7，不复制原生枚举。
- kind=1 的 9 个 u32 LE：task_creates、context_switches、task_sleeps、task_blocks、task_unblocks、task_deletes、timeout_expirations、priority_updates、pendsv_requests。Idle 可在任务列表中出现，但不因此计为 APP 的创建 trace。
- 单任务的 16 个 u32 LE：pid、state、protected、base_priority、priority、remaining_slice、wake_tick、has_timeout、runtime_ticks、stack_size_words、stack_free_low_water_words、stack_used_high_water_words、heartbeat_registered、heartbeat_timeout_ticks、heartbeat_age_ticks、heartbeat_stale。state=0 Ready/1 Running/2 Blocked/3 Sleeping，布尔只能为 0/1；不输出 TCB/SP/arena 地址或引用。has_timeout沿用[生命周期基线S7](TASK_LIFECYCLE_BASELINE.md)：它不是所有超时轮成员的统一标志；普通Sleeping保持false，实际成员由内核in_timeout_queue表示，后者不在本DTO输出。本说明澄清既有语义，不改变线格式或睡眠契约。
- 列表输出固定 8 个 u32 ID，R1 为有效数量，未使用项填 u32::MAX。未知 pid/选择号返回 InvalidArgument；所有输出按固定格式长度验证完整可写范围，保留未使用尾部，仍拒绝活动硬件帧与未来软件保存区。任务门面重新验证长度/布尔/枚举/列表与栈记账。
- LED 使用任务侧 LedAction 类型；非法原始 action 和 PWM 101/256/u32::MAX 不调用驱动，不截断成 u8 后再检查。设备返回值不能代替物理输出观测。

受保护 HealthRead/TaskDiagnostics 改为只读取内核采样缓存，不再触发全栈扫描；52/64 B 布局不变，栈字段表示历史已观测低水位，不是实时 SP 或瞬时全栈值。缓存未知返回 NotReady，不伪装空闲；可信旧接口保留原直接扫描语义。单项任务包装遇到列表专用编号 u32::MAX 现明确返回 InvalidArgument。

### 2.6 分步栈采样与新鲜度

StackSample 只接受任务编号和固定输出地址，不接受栈地址、预算、回调或自定义 reader。内核从 TCB 取得排除 guard 的已初始化栈范围；每次最多 32 次 u32 volatile 读取，不修改任务内存或调度。任务侧必须按有界批次/周期推进，不得以高优先级无限重试饿死其他任务。

32 B 输出为八个 u32 LE：pid、total（可用栈字数）、free（历史已观测空闲前缀最小值）、cursor（本轮下次检查位置）、tick（最近一轮完成的 tick）、passes（完成轮数）、words_read（本次实际读取数，0..32）、flags。flags bit0=VALID、bit1=本次 COMPLETE、bit2=轮数饱和，其余位拒绝。VALID 尚未成立时 free=0 只是占位，tick/轮数为 0；不得当作真实已用满。门面校验长度、标志、编号、范围和计数。

- HealthSpec 在可信启动提交阶段、任务运行/心跳计时/watchdog 启动前，用同一采样器分步完成初次缓存。配置错误仍在此之前拒绝；启动完整预热不属于运行期 SVC 单步上限，也没有运行期触发预热的旁路。
- 后续 free 只减不增，不因任务写回 sentinel 而增加；轮数饱和，tick 按 u32 回绕。初始化、创建、删除和槽位复用清理旧记录，同地址/大小的新任务也不能继承旧低水位。
- 一轮跨多个调用/执行时刻；已检查区域后来被写入，可能下一轮才发现。tick 是完成轮时间，不保证所有字来自同一时刻或已经包含刚发生的峰值。硬件 guard 和喂狗心跳判定不依赖此诊断估计。
- 未采样的新槽位返回 NotReady，不在快照中隐式全扫。正常静态启动已预热，未来增加可信诊断任务仍按新记录处理；52 B 健康快照本身不含采样年龄，不能由它推断栈数据新鲜度。

这移除了受保护快照按整个栈长度线性处理的路径，但 **32 次读取的结构上限不等于 F411 100 us 时限已验收**。运行期时延、采样周期/峰值覆盖、正常健康循环、设备错误及真实 watchdog 仍归 N03/N13/N16/N22/N24。QEMU 使用生产逻辑和测试设备，不模拟物理 watchdog 倒计时/复位。

## 3. 权限与输入检查

调用者身份来自当前 TCB；句柄只标识对象，不携带权限。时钟、信号与队列逐操作检查已安装策略，不因域拥有原型 CLOCK/SIGNAL 位就自动取得 v1 授权。

处理顺序为：验证调用现场与 `svc 1` 指令、解码版本/操作、验证对象与授权、检查准确请求长度/保留字段、检查整个输入范围、复制到内核小缓冲区、解析副本、执行固定操作。

当前固定请求上限为 20 B；消息载荷由请求指向并独立校验/复制，不包含在此上限中。不能据此缩减 192 B 命令或套用旧 ECHO 的 128 B 演示限制。

- 输入允许完整位于共享只读 Flash 或当前私有 arena；拒绝内核、外设、其他域和 guard。
- 检查地址加长度溢出、末端跨界、调用所需对齐，以及与活动基本/扩展异常帧和对齐填充重叠。
- 输出额外拒绝硬件帧下方 104 B 的最大 PendSV 软件保存前缀（R4-R11、CONTROL、EXC_RETURN、S16-S31），不能让延后复制破坏恢复现场。保存的 live.start 仍指硬件帧，不改变结果交付指针。
- 本版请求按字节复制，因此不要求地址按 u32 对齐；多字节字段从已复制字节中按小端解析，不解引用不对齐的 `u32`。
- `user_buffer` 的写方向检查已接入队列立即接收与阻塞接收；阻塞登记保存内核验证过的输出范围和活动帧，完成时重新校验不可变域。完整恶意缓冲区矩阵及设备服务仍待验收。
- 输入字段非法返回分类错误；无法信任的异常栈属于故障，不将它伪装成普通 BadAddress 请求错误。

## 4. 错误编码

| status | 错误 | 当前 detail |
|---|---|---|
| 1 | UnsupportedVersion | 收到的版本 |
| 2 | UnsupportedOperation | 0 |
| 3 | Denied | 0 |
| 4 | InvalidHandle | 0 |
| 5 | WrongType | 0 |
| 6 | InvalidArgument | 请求长度错误为预期长度；载荷/容量超过上限时为上限，其他情况 0 |
| 7 | BadAddress | 0 |
| 8 | TimedOut | 0 |
| 9 | Busy | 0 |
| 10 | Capacity | 0，包含等待票据耗尽 |
| 11 | Cancelled | 0；仅预留给共用完成协议，未开放取消 SVC |
| 12 | WrongContext | 0 |
| 13 | Protocol | 客户端解码未知 status 时记录该 status |
| 14 | BufferTooSmall | 所需完整输出容量，含队列/回复 8 B 头或 RPC 请求 12 B 头 |
| 15 | TimeoutNotSubmitted | 0；队列未提交，不允许迟到入队 |
| 16 | NotConfigured | 0；对象尚未绑定实际通道 |
| 17 | OutcomeUnknown | 请求 ID；已提交后有限回复等待到期，不代表业务未执行 |
| 18 | StaleRequest | 0；本客户端/本服务无可匹配的活动请求，或重复回复 |
| 19 | NotReady | 0；RPC 回复轮询未就绪，原请求保持有效 |
| 20 | DeviceUnavailable | 0；受控设备当前不可用 |

所有返回字段都显式初始化。普通错误不会通过任务侧包装中的无条件断言转为内核停机。RpcAccept 空队列的 Poll/到期为 TimedOut，与 RpcWait 的 NotReady/OutcomeUnknown 分开；提交后结果未知不能混用 TimedOut/TimeoutNotSubmitted。

## 5. 阻塞完成与兼容边界

信号、队列和 RPC 阻塞使用唯一服务等待表，保存内核验证过的帧地址和交付格式。地址低位由内核标记 v1 交付，实际帧保持 8 字节对齐；任务不能通过请求选择或篡改该标记。完成前重新检查不可变域中的帧范围，先写输出和 R0/R1，再进入就绪队列。到期、授予、短缓冲失败及受支持的内部取消仍由共用核心唯一裁决；短缓冲失败计入 Failed，不能伪装为成功授权。超时/取消会清除匹配票据的通道等待元数据及待发送副本。RPC 回复超时另清理活动匹配并返回 OutcomeUnknown，但不清除已提交请求。

`mpu-probe` 为原有浮点/错误/权限测试保留旧寄存器适配；旧 ECHO、无句柄时钟和原型信号选择字仅在该专用配置中执行。正常保护分派不提供这条绕开 v1 对象授权的路径。原型等待与 v1 等待可共用同一表，交付时各按自己的格式返回，不混用错误哨兵。

专用配置另有固定 SysTick 截止验证控制（原型选择字 10/11/12）：只选择六种预定义时点/方向并查询验证元数据，不接收用户函数指针、不设置 TICKS、不作为 APP 服务或新的 v1 操作。只有固定控制任务可 arm/finish，非法角色或阶段返回拒绝；固定 trace 观察器只在验证期间安装，验证完成后移除。普通保护分派仍不编译这些入口，不能把验证配置的能力当作生产授权。

受保护业务使用 `kernel::{clock_now, clock_sleep, clock_yield, wait_signal, give_signal, queue_send, queue_receive, queue_inspect, rpc_submit, rpc_accept, rpc_reply, rpc_wait_reply}`，显式传入句柄并处理 `ServiceError { code, detail }`。`queue_receive` 成功返回 tag/长度元数据，payload 只能借用调用者自己的输出缓冲。RPC 返回 `RequestId`、`RpcRequest` 或受检回复元数据，不暴露传输池引用。旧无句柄时钟/休眠门面暂保留可信兼容或 probe 适配，不是迁移后 APP 的受保护服务契约；N06 仍须审查全部旧入口。

## 6. 尚未验收

队列、RPC、Sender 专用业务及 UART 基础有实现和局部验证；完整恶意/实际截止矩阵、正常 Sender/五任务集成、真实 USART IRQ、其他设备/日志/健康、新版 F411 和性能仍未完成，N05/N06/N09-N11 不因此关闭。源码/原始日志/固件证据见 [验证报告](MPU_NATIVE_VALIDATION.md)，历史样本不可替代新版本验收。

## 7. 启动 API 边界

`kernel::plan_protected_images/create_protected_system` 是可信启动 API，不是新 SVC 操作，也不新增任务侧创建/授权/回调能力。组合调用先重验候选 ID、镜像、授权主体和通道，再统一提交；非特权调用返回 `BootError::Images(ImageError::PermissionDenied)`。BootError 是启动期 Rust Result，不复用本表 wire status。原分步创建和安装不提供该组合保证，生产 APP 迁移使用组合入口后仍须完成实际业务和实机验收。

有 RPC 的启动配置使用 `kernel::create_protected_rpc_system`，额外传入静态 RpcSpec；预检把端点/主体/逐操作授权/回复深度一并纳入组合事务。旧 `create_protected_system` 等价于无 RPC 绑定，不能接受有 RPC 授权却没有绑定的半配置。
