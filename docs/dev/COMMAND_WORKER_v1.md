# CortexOS 受保护命令循环 v1

日期：2026-10-24。本文是生产任务侧实现说明，不是普通保护 APP、完整矩阵或 F411 验收声明。业务请求见 [Sender RPC](CNC_SENDER_RPC_v1.md)、[RX 统计 RPC](RX_STATS_RPC_v1.md)，证据见 [验证报告](MPU_NATIVE_VALIDATION.md)，未关闭项见 [手册](MPU_IMPLEMENTATION_TODO.md)。

更新：2026-10-28。CNC已转可选回归；新增不要求SenderIo的参考命令路径及无Sender句柄的类型化适配，详第5节。下文CNC行为继续属于原五任务配置，不自动用于新参考协议；四任务启动和独立正式模式已接线并构建，CPU/实机运行仍待验收。

## 1. 所有权与服务

[command_worker](../../src/command_worker.rs) 运行真实解析/分派；[ServiceIo](../../src/command_worker_services.rs) 只调用 kernel 门面。CommandPrivate 仍为 ARM 908 B，在原8 KiB arena/4 KiB栈内：incoming200 B 接收完整命令或 RPC 回复，line192 B 保存当前命令，output512 B 保存已格式化记录。没有新业务静态状态、第二份输出缓冲、内核业务闭包或旧 CORE/JOB/CMD_POOL/Logger 访问。

收到 tag=0 的完整行后先复制到 line，再解析；后续 RPC 只复用 incoming。请求有效载荷编码在 incoming 的前192 B，提交已复制成功后才将同一空间用于接收回复。解析借用一直属于本域的 line，不依赖已复用的请求/回复数据。

每批最多8条，第一条有限等待20 ms，后续Poll；批次结束实际sleep1 ms，等待前后和处理期间刷新自身心跳。有限批次不是完整持续负载/无饥饿证明。

## 2. RPC 与背压

- Sender/RX调用分别完成提交和有限回复等待后才返回。每阶段100 ms，非整体端到端100 ms；实际调度和输出背压另计。请求ID只在当前同步调用栈内保留，不并行开启第二个服务。
- 提交前 TimeoutNotSubmitted 输出 ERR timeout_not_submitted；提交后 OutcomeUnknown 输出 ERR outcome_unknown，不重发 START/ABORT/LOAD 等业务，也不撤销已提交请求。独立的后续命令可以查询快照。
- 有限回复等待意外返回 NotReady 不是轮询完成：适配器按协议错误停止，不能丢弃活动ID后再开启另一服务。坏回复/类型、权限、配置等必要错误也不伪装业务成功。
- STAT先完成RX读取，再请求Sender；RX超时显示line_drop/cmd_drop=unknown，不填0。其他必要错误不被忽略，两个服务仍使用全局单活动RPC约束，不新增第三服务或私有路由。
- 可靠输出按完整记录有限等待100 ms。确定未提交的队满/超时只重试同一output记录并刷新心跳、sleep1 ms；不能重新执行业务或格式化下一记录覆盖它。永久背压会阻止后续命令继续消费，但不持内核/业务锁、不丢协议回复，也不无限占CPU。

request_sequence字段保留给原镜像布局，不作为本版RPC关联ID或业务去重凭据。重复外部命令仍是新的业务请求，不能把内部不重试承诺泛化为串口 exactly-once。

## 3. 串口兼容

PING/ECHO、LED/PWM、解析错误、所有CNC控制/加载/链路/注入与STAT走原解析器和共用Sender codec/Engine。控制只有固定LED/PWM操作；不将任务回调转移到特权态。设备不可用保留ERR led_unavailable/pwm_unavailable，权限失败不伪装设备不可用。

Bridge模式中，ok/error/status/banner等原始GRBL文本先查询Sender模式，再以复制请求注入；UART模式不会据此修改Sender。业务拒绝保留原ERR名称，LoadLine的Stored/Ignored都返回OK。

专用CNC STAT保留数字loading=0/1；普通STAT内的CNC头保留原布尔loading=false/true。在线三行/离线两行从同一个复制快照生成一条≤512 B完整记录，不能插入诊断。STAT首行保留健康/UART/队列/丢弃字段，随后逐项TASK输出；其不同服务采集时刻不相同，不宣称跨服务原子快照。诊断缓存NotReady显式输出TASK pid=... unavailable，不假造栈余量。

[command_output](../../src/command_output.rs) 分段构造STAT/TASK格式，缩短互斥格式化临时值生命周期。所有格式化都在线程私有缓冲中，超长/失败不可提交半条成功。计时使用冻结1 kHz逻辑tick；QEMU输出ms不是实机性能测量。

## 4. 专用五任务路径

QEMU command-worker创建五个真实run/ServiceIo，保留优先级1/2/3/4/5、五域和12个静态对象、37槽及原容量。固定UART串口peer经生产RX送命令，检查PONG/ECHO/控制/错误/LOAD、Bridge两行及ACK、CNC STAT/完整STAT/TASK和正常健康报告。LED/PWM/watchdog是测试设备计数，不是物理输出或倒计时复位；健康任务确实运行而非用控制线程替代。

Sender需要AppUart Stats来判断Bridge链路ready，授权为只读，与其CncUart读写权限分开。夹具信任启动代码根据已知分配验证pid；这不是普通APP可复用的动态身份绑定入口。诊断结束由固定可信IRQ观察器执行，无用户闭包注册进内核。

本例使用160,000-cycle SysTick，在宿主60秒预算内容纳多周期集成；不改变1 kHz逻辑、100 ms调用阶段、栈/映射或等待截止规则。其余17个独立用例仍执行自己的配置，不被新例替代。

普通保护APP编译守卫保留。还需生产启动/构建身份、去除测试依赖/PROBE、完整配置/授权/坏现场/截止矩阵、运行栈/MSP预算、持续负载/性能和F411协议/Fake Bridge/watchdog/故障/长稳。五任务测试I/O通过不关闭N17/N21或总体方案。

## 5. CNC 独立参考命令路径

`Io`只含命令收发、RX统计、控制、健康/任务/UART查询及自身心跳/睡眠；可选`SenderIo: Io`另含Sender请求。原`handle/cycle/run`要求SenderIo，新的`reference_handle/reference_cycle/reference_run`只要求Io，不能经该泛型边界调用Sender。共用有界循环以私有静态类型选择协议，没有运行期函数指针或用户闭包选择器，更没有把分派移入SVC。

`ServiceIo<S>`复用同一组内核门面；`SenderEndpoint`携带两个真实Sender句柄并实现SenderIo，`NoSender`为无字段类型，`ServiceIo<NoSender>`没有Sender请求/回复句柄，不用无效值或哨兵填充。原protected_app入口显式使用SenderEndpoint，保留CNC路径。参考适配由reference_app命令入口装配、role11双profile构建通过；报告159另有四真实任务QEMU双profile各普通/pending两进程的真实SVC/协议边界/统计/健康证据，不据类型定义或构建直接推导CPU通过。尚无参考F411实机/完整资源验收，测试I/O不代表物理设备。

类型分离用于减少错误接线，不是硬件安全边界；句柄不是秘密，非特权任务仍可能构造任意调用。真正的访问控制继续由MPU及内核当前身份/逐操作授权承担，不能用“正常代码没有调用Sender”代替越权拒绝测试。

参考行为按[服务契约第8节](MPU_SERVICE_CONTRACT_v1.md#8-cnc-独立参考配置契约-2026-10-28)：

- PING/ECHO、LED/PWM、设备不可用和解析错误继续共用原处理；空行无输出。
- 普通STAT只查询RX、健康/UART/队列和实际任务列表，不输出CNC行；RX提交前超时或提交后未知仍显示unknown，不填零。任务数/身份不写死为四个或五个。
- 首个完整命令词为CNC时，不论大小写、是否有子命令或子命令是否合法，输出一条`ERR unsupported\r\n`，无Sender请求或控制副作用。CNCX/SCNC不是CNC命令词。
- 未知GRBL类文本输出`ERR unknown\r\n`，不查询transport、不注入Sender。原CNC模式保留这些文本的Bridge协调路径。
- 两种协议共用先复制完整命令、每批最多8条、首条20 ms/后续Poll、心跳和批后sleep1 ms，以及只重试未提交输出记录的背压处理。参考STAT输出背压不重取RX统计，控制回复背压不重做LED/PWM。

本批宿主覆盖参考正常/错误、完整命令词/Unicode空白、STAT实际身份、未知RX、任务列表越界、背压、批次、192 B ECHO及坏长度/UTF-8；旧CNC测试保留。生产泛型/调用图已改变，旧固定ELF的栈合同不能自动继承；实际执行范围和后续门槛见验证报告157，不能以旧五任务QEMU通过替代新参考配置CPU验收。

报告159另有共享四真实任务CPU证据。报告161在实际role11双ELF上核查reference_run/NoSender的16个格式点/14族/36参数、四实际Display目标及Record接收者，并绑定reference_handle当前Result/ParseError五分支；基本PSP release960/debug3048 B，32项分析拒绝通过。源文件仍保留可选CNC格式函数，但不在参考可达域；不向任意Arguments或用户闭包扩展该证明。命令条件值不代表运行余量、完整MSP、F411性能或实机通过，见资源71。
