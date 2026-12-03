# CortexOS 受保护 Sender 正常循环 v1

日期：2026-10-24。本文是生产实现说明，不是普通五任务 APP 或实机验收声明。业务契约见 [Sender RPC v1](CNC_SENDER_RPC_v1.md)，结果见 [验证报告](MPU_NATIVE_VALIDATION.md)，剩余验收见 [实施手册](MPU_IMPLEMENTATION_TODO.md)。

## 1. 所有权与调用边界

[sender_worker](../../src/sender_worker.rs) 的 run/cycle 唯一借用 SenderPrivate；业务仍由共用 Engine/cnc_rpc::dispatch 实现，不访问可信兼容的 CORE/JOB、控制队列、原子模式变量或 Logger。SenderPrivate 布局及 32 KiB arena/8 KiB 栈不变。

[ServiceIo](../../src/sender_worker_services.rs) 在 Sender 的非特权 Thread 模式执行，只调用 kernel 门面。请求 204 B、回复 192 B、RX 64 B 和输出 192 B 是短生命周期 PSP 工作存储，不新增内核载荷池。业务 DTO、格式化和 Io 方法不会作为闭包注册到 SVC；旧可信 sender_task/LegacyIo 保持明确兼容边界。

## 2. 每轮工作

1. 刷新自身心跳，读取两个受授权 UART 的 ready 快照。
2. 以 Poll 接受最多四个请求，各自在任务侧 dispatch 后回复；每个请求之间刷新心跳。客户端已放弃匹配时接受 StaleRequest，继续下一个请求，不能重做或撤销已执行的业务。
3. UART 模式最多两次 64 B Poll 读取，按字节进入原响应组帧器；半行跨轮保存，过长行由原核心丢弃到换行恢复。Bridge 模式只从 RPC 注入响应，不消费 CNC UART 输入。
4. 依次执行原状态轮询、流送、ABORT 收尾及超时处理。流送仍受 32 在途和原字节窗口限制，不修改容量或成功记账点。
5. 核对必要输出服务错误，刷新自心跳，每轮 sleep 10 ms，包括持续请求/输入/工作路径。

四请求批次不是单 RPC 最坏执行时间证明；10 ms sleep 是有界轮询策略，不是端到端延迟或持续吞吐保证。它与旧可信循环仅空闲时 sleep 的行为有明确区别，须在完整五任务、真实串口/Fake Bridge 和既定性能门槛下补验，不以增加 sleep 推断无饥饿。

Sender 的业务计时仍是 wrapping u32 毫秒，服务适配静态要求冻结的 TICK_HZ=1000；不悄悄把其他频率 tick 当毫秒。轮内请求及输入使用当时读取的时钟，最后推进业务前再读时钟。

## 3. 输出提交与错误

| 路径 | 提交点 |
|---|---|
| CNC UART 行 | 私有输出区拼接行和 CR，使用一次 uart_write(Poll) 原子提交；禁止旧的行/CR 两次部分写 |
| CNC UART realtime | 一次单字节 uart_write(Poll) |
| Bridge 行/realtime | 复用现有 CNCOUT formatter，完成 LF 记录后 queue_send(Poll) 到可靠通道，由正常 TX 循环发送 |

WouldBlock 不推进序号、sent 或 inflight；Unavailable 沿用 Engine 业务故障/控制拒绝契约。Bridge 序号只在完整记录提交后递增，不因排队尝试、轮次或已放弃的回复重置。可靠通道不会套用诊断丢弃策略。

权限、协议等必要服务错误不能折叠为正常背压：SenderIo 的旧两种错误不能容纳完整 ServiceError，适配器保留 fatal latch，dispatch 后/业务推进后检查并应用级 fail-stop。UART ready 是可陈旧快照，真正提交仍由服务验证；DeviceUnavailable 可以暂时返回未就绪，不能通过用户缓存绕过内核检查。

## 4. 验证与未关闭项

宿主直接运行 production cycle、Engine 和 codec，验证批次/sleep、已放弃回复、背压、UART 有界组帧/恢复、部分 banner、ABORT 不续发、严格控制提交点、时钟回绕和错误停止。

专用 QEMU sender-worker 运行实际 Sender/TX run 与 ServiceIo，用固定 CNC UART 对端响应 reset、行和 ACK；随后切 Bridge，填满真实可靠通道再放行 TX，观察零提前记账及精确 144 B 输出，覆盖编号行、Pause/Resume、Abort/reset 和 banner 不自动续发。启动前暂停 Sender 可产生已提交但超时的业务，随后独立快照确认执行，不能重发原命令。门控信号、控制客户端、256 B 输出捕获和 120 B wire 组帧区均仅在 fixture，不是正常启动配置。

IRQ 观察 TX 的真实诊断通道等待（可靠记录累计超过八条后，优先通道为诊断，不是可靠）；最终高优先级栈采样可能让该有限等待到期，pending=0 是正常可运行状态，不能要求任意观察时刻必有一条等待。结束最多允许一条；若非零，可信观察器必须确认实际 pid3/slot1 的 QueueReceive 身份及当时 eligibility，不能允许任意残留。有限 20 ms 来自真实 ServiceIo 包装，不是测试伪造等待或改写 tick。

这些检查不替代 RX/命令真实循环、五任务授权/组合装配、完整 UART/RPC 截止与恶意矩阵、实际 USART/TXE、PC Fake Bridge 串口、watchdog、完整 MSP/任务栈/微秒性能及长稳。Native/HIL 仍只接受原专用九组；普通保护 APP 编译守卫保留，N10/N14/N21 不据专用运行关闭。
