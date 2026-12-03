# CortexOS 故障最小记录与有界输出 v1

日期：2026-10-25。范围：N19/K06/K14 与 W01/W03 的故障路径；不是完整栈预算、正常保护 APP 或 F411 验收结论。原记录/UART和固定文本样本归报告48/59，当前致命MSP重基与八场景结果归[报告60](MPU_NATIVE_VALIDATION.md#60-致命故障msp重基与限定预算)。

## 1. 路径与所有权

`fault.S -> 屏蔽普通IRQ/保存原帧地址与EXC_RETURN -> MSP重基到既有链接顶部 -> __cortexos_memory_fault -> 首故障claim -> 寄存器快照/安全可选现场 -> RAM发布 -> 故障输出 -> 停机`。

致命入口永不返回；重基丢弃旧MSP父链，不运行其析构，不保留旧MSP帧内容，不恢复原异常。R0/R1保留原帧指针/EXC_RETURN，PSP/CONTROL不改；从同一8 KiB区域顶部执行Rust诊断，没有扩大布局或增加应急区。若故障来自MSP，frame_sp仅为原始地址，PC保持未知，不解引用可能已被覆盖的帧。寄存器记录中的MSP仍是架构捕获函数执行时的采样值，现位于重基后；记录布局/版本及规范PSP安全读取不变。

该策略依赖全系统fail-stop，不支持故障域恢复、异常返回或展开旧栈。它也不能补救未能进入处理器的硬件压栈/lockup，不能承诺任意已耗尽MSP都能输出。正常故障不喂狗，专用无watchdog配置另验稳定停机；实际硬件边界仍待F411。故障根的当前Thumb指令另查无FP操作，不据此宣称支持lazy FP或任意诊断扩展。

- CPU 状态读取留在[架构后端](../../src/arch/cortex_m/mpu.rs)；帧类型/压栈错误纯规则见[fault_state](../../src/arch/cortex_m/fault_state.rs)。
- [fault::Store](../../src/task/fault.rs)只使用原子整数，不持有任务表、等待表、日志锁或驱动对象。它属于内核 RAM，不是任务业务状态，也没有受保护任务修改入口。
- 先屏蔽普通中断；仅第一个 claim 从0变为1。任务身份使用现有原子PID，域/栈信息只尝试借用；表被借用时保留PID与SCB快照，域及PC可为未知，不等待锁、不因诊断借用失败而panic。
- 全部记录字段写完后以Release发布状态2；读取先Acquire检查状态2。后续claim直接失败，不能覆盖首故障、重试或等待。写入中断/claim未发布时保持状态1，不能把部分字段当完整记录。嵌套故障直接停机；真实嵌套/lockup行为仍须另验。
- 最小记录在格式化及UART访问前已经发布。输出失败不影响已提交记录，不恢复业务调度或喂狗。

## 2. 固定 RAM 布局

`CortexOS::task::fault::RECORD`为`repr(C)` Store，19个32位字，共76 B；目标编译期断言与宿主共同检查尺寸，具体ARM地址/ELF归本批资源回执。它不使用堆、共享业务池或无初始化段；复位后的BSS初始化会清除记录，**不承诺跨watchdog/掉电保存**。

| Store字索引 | 字段 |
|---|---|
| 0 | 状态：0空、1写入中、2已发布 |
| 1-3 | magic=0x4358464C、版本1、有效位 |
| 4-8 | exception、CFSR、HFSR、EXC_RETURN、故障入口收到的frame SP |
| 9-13 | 原始CONTROL、PID、arena起点/容量/权限 |
| 14-16 | 有效MMFAR、有效BFAR、可安全取得的PC |
| 17-18 | 架构捕获函数执行时的MSP/PSP |

有效位：PID=1、域=2、MMFAR=4、BFAR=8、PC=16。无效地址/PC及未知域载荷为0，未知PID为u32::MAX；必须先看有效位，不能把0当作合法地址或身份。MSP是捕获点采样，不是完整异常峰值；Handler读取的原始CONTROL也不被包装成Thread的SPSEL意图。

## 3. 安全读现场

只在以下条件全满足时读取`frame SP + 24`的整数PC：

1. EXC_RETURN精确为Thread/PSP基本`0xFFFFFFFD`或扩展`0xFFFFFFED`；分别检查32/104 B完整范围。
2. CFSR中MUNSTKERR/MSTKERR/MLSPERR及对应BusFault压栈/退栈/浮点保存错误均未置位。
3. SP至少4字节对齐，整个帧位于当前TCB声明的可用栈内，检查使用checked_add；表不可借用直接视为未知。

MSP/Handler返回、非法返回编码、坏SP、越界帧或压栈错误不解引用。硬件帧的低地址是整数部分，扩展低FP部分随后；这与当前eager模型及既有FP用例一致，不因此承诺lazy支持。只读取所需PC，不因诊断去解引用无效MMFAR/BFAR指向的内存。

## 4. 故障 UART 总预算

[log::fault_write_record](../../src/log.rs)在MPU故障入口使用独立FaultWriter与[固定文本编码器](../../src/task/fault_text.rs)，不取得LOG_LOCK，也不走正常启动的无限等待输出。传入的是已在RAM发布的同一个本地Record和尝试取得的权限描述，不再使用通用format_args/Debug回调。原`MPU_FAULT`字段、Some/None、Trusted/Protected完整描述、十进制/紧凑小写十六进制及CRLF保持；未将业务闭包转移到特权层。探针结果等既有可信诊断的fault_write_fmt保留，不能称为用户格式化系统调用。

FaultWriter为整个固定文本操作持有**4,194,304次USART状态读取**预算，由所有片段共同消耗。编码器无堆、无完整行暂存，只使用20 B十进制或8 B十六进制临时数组和静态分派的内核Sink；整数循环最多20/8次。首个sink失败即返回，不再输出后续片段或重试；数字0和未知值分别编码，不因有效载荷为0或u32::MAX丢失有效位。每次TXE/TC读取先扣预算；耗尽或设备未启用立即失败，此后不重新给预算。F411仍先核对RCC的USART2时钟、UE/TE，不等待初始化，不借用驱动对象、TX环或锁，不更改外设配置。算法见[F411故障UART](../../src/bsp/f411_fault_uart.rs)，平台门面保持safe。

这是状态读取次数上限，不是100 us、毫秒超时或WCET证明。允许文本截断，完整现场仍在RAM；正常串口能否在此预算内输出完整行须F411验证。总线本身异常及故障嵌套另计；此预算不证明任何MMIO访问都有固定周期。非MPU可信兼容日志仍走原实现，未将新的故障策略混入正常TX/日志通道。

## 5. CPU 验证边界

`fault-matrix`每个参数启动新QEMU进程，复用真实MPU、异常入口、生产最小记录、生产log.rs/IrqMutex和F411故障UART轮询算法。设备可写/忙状态使用明确测试I/O；clock-disabled参数另读取实际QEMU RCC并调用原始F411输出函数。没有软件模拟MPU拒绝，也不执行物理HAL/串口验收。

| 参数 | 真实刺激与关键断言 |
|---|---|
| 0 usage | 非特权UDF，UsageFault/CFSR0x10000；地址无效、PC为精确UDF标签，任务/域可用 |
| 1 guard-stack | 非特权主动把PSP移到guard内再SVC，MSTKERR/CFSR0x10、MMFAR无效；frame SP=0x20015FF0，PC未知，不把旧MMFAR当本次地址 |
| 2 table-held | 可信任务持有实际TASKS可变借用时UDF，PRIMASK导致HardFault/FORCED；表确实仍被借用，PID保留，域/PC未知，记录及输出仍返回 |
| 3 logger-held | 可信任务持有生产LOG_LOCK实际RefCell借用时UDF，HardFault/FORCED；锁仍被借用而故障输出不等待它，PC精确 |
| 4 uart-disabled | 合法可取现场的真实UsageFault后，QEMU实际RCC显示USART2未开时钟；生产输出立即返回，0轮询/0写，RAM记录仍完整 |
| 5 uart-busy | 同样真实故障，测试设备永久TXE=0；生产算法恰消耗全部4,194,304次状态读取，0写且返回，不因下个格式化片段重置预算 |
| 6 thread-msp | 启动可信Thread在MSP=0x2001E100时UDF/FORCED HardFault；原帧0x2001E0E0、EXC_RETURN=F9、PID/域/PC未知，诊断采样MSP已重基，底部哨兵不变 |
| 7 handler-msp | 可信任务触发真实NVIC IRQ37，在Handler中把MSP移到同一深位置后UDF；HardFault/F1，原帧地址不变、活动IRQ37仍在，PID保留而PC未知，诊断已重基 |

八项均检查RAM先于输出发布、后续claim不能覆盖、有效标志、tick/feed无推进、捕获MSP在8 KiB区域及底部128 B测试哨兵未改。六种成功传输逐字节比较旧格式，并核对TXE/TC读取总数等于字节数加片段数；禁用/永久忙仍只尝试首片段。比较器、固定捕获区、参考formatter及深栈actor仅在Q夹具，不进入生产故障根。Q在观察后退出，不等于产品已运行10秒停机，也不签收完整MSP/PSP峰值或实际watchdog复位。

宿主另覆盖中断写入不发布、并发claim唯一性、无效地址清零、规范帧、设备禁用、TXE/TC永久失败、恰耗尽与多片段共享预算。新增六项固定文本测试覆盖原格式逐字节等价、全宽域地址、全部32种有效位、每个片段失败及每个轮询预算边界。新native故障普通链release148 B/debug1364 B，其中C入口局部80/400 B；仍需叠加驻留父帧和真实故障/升级/NMI硬件现场，不直接签收8 KiB。原跨域/guard/XN/FP/调度矩阵保留；真实BusFault/NMI嵌套、物理UART故障、完整资源以及F411正常/专用故障策略继续待验收。
