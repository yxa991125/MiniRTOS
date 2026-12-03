# CortexOS IRQ 嵌套现场验证 v1

日期：2026-10-24。归属 W01/W03、N03/N06/N18/N20/N23、K06/K16。本文件定义专用 CPU 验证的实现与判据，不是普通保护 APP、完整栈预算或 F411 签收。

## 1. 执行路径

正式入口：`scripts/test/run_qemu_mpu.ps1 -Case irq-context`，release 增加 `-Release`。默认全套也包含本组。四个规范 selector 在可信启动阶段读取，分别选择基本/扩展 MSP 异常帧与 0/4 B 对齐填充；每个参数启动独立 QEMU 进程，共用该 profile 的同一 ELF。

使用生产 SysTick、SVC、PendSV、MPU 和任务调度实现。测试仅增加 SysTick 内的固定观察 hook，不替换生产异常入口。SysTick 内的叶汇编通过真实 NVIC ISPR1 挂起 IRQ37；IRQ37 优先级为 0，实际抢占运行中的 SysTick，经向量表进入强符号 `DefaultHandler`。没有直接调用该 Handler 或软件模拟权限的替代路径。

QEMU 板必须实际回读八位中断优先级，采用明确的测试策略；不支持时失败。IRQ37 仅是软件挂起的真实外部中断，不表示 USART 收到物理字节，也不复用 F411 的四位优先级策略。

## 2. 任务和现场

两个显式受保护裸汇编任务分别使用 Sender/Command arena，优先级均为 1。Sender 域测试 actor 显式获得 FPU 权限，Command actor 不获得 FPU 权限；两者只获得时钟睡眠服务授权，没有 prototype 权限。这些 actor 不是五个生产业务 worker。

| 检查 | 断言 |
|---|---|
| 初始任务现场 | R4-R11 全零，入口参数为自身 arena；CONTROL 分别为 7/3，FP actor 初始 S0-S31/FPSCR 全零 |
| 持续切换 | 两任务各至少 64 个逐轮检查的真实 IRQ、阻塞睡眠 SVC、恢复循环；不能跳过未检查轮次 |
| 整数现场 | 两任务分别保留不同的完整 R4-R11 模式 |
| 浮点现场 | FP actor 全部 S0-S31/FPSCR 保留；嵌套 Handler 故意改写低浮点寄存器及 FPSCR 后，SysTick 的不同模式仍正确恢复 |
| MSP 硬件帧 | EXC_RETURN 为 FFFFFFF1/FFFFFFE1；栈帧 xPSR 的异常号为 15、填充位符合 selector，R0/R1/PC 对应被打断的汇编窗口 |
| 实际活动 IRQ | IPSR=53，NVIC IABR1 bit5=1；返回后活动位清除，MSP 恢复，CFSR=0 |
| 调用来源 | 可信启动 Thread 和活动 IRQ 调用任务包装均返回 WrongContext；IRQ 内重复准备启动也拒绝，掩码及既有 PendSV/SysTick pending 不变 |
| 启动 SVC 隔离 | 每轮从受保护 PSP 执行 SVC0 返回拒绝，再用同样合法参数执行 SVC1 并实际阻塞/恢复 |

在已准备、尚未启动时挂起真实 SysTick，确保第一次任务指令前的尾链确实发生。该时刻任务使用构造的初始帧，尚未执行运行期 PSP 的 4 B 调整。观察器先验证基本范围、读取有效 xPSR 推导实际填充，再依据 actor 的初始化标志判断是否要求运行期填充；没有执行入口的帧不作为已完成运行轮次。

## 3. PSP 与 MSP 分账

| selector | IRQ 硬件压入 MSP | 手工 IRQ 前缀 | 被打断任务的硬件帧 |
|---|---|---|---|
| basic-aligned | 32 B | 8 B | FP actor 104 B；basic actor 32 B |
| basic-padded | 36 B | 8 B | 运行期分别再含 4 B；初始帧无该填充 |
| fp-aligned | 104 B | 8 B | FP actor 104 B；basic actor 32 B |
| fp-padded | 108 B | 8 B | 运行期分别再含 4 B；初始帧无该填充 |

手工前缀为进入 Rust observer 前的 `push {r3,lr}`，不含 observer/被调链。表中不包含 SysTick 已驻留的 MSP 父链、完整 IRQ 软件帧、NMI/HardFault 嵌套或任务 PendSV 软件保存区。不能把 32/36/104/108 B 当作总 MSP 成本。

汇编共享结构固定为 State 360 B、Packet 120 B；宿主检查完整字段偏移，目标编译期断言核对关键偏移。它们只存在于测试固件，不增加生产 APP 的静态 RAM 账。底部 128 B 测试哨兵未损坏，只能说明对应短样本未触及该区，不能当作硬件 guard 或测得的峰值。

## 4. 回执与局限

runner 独立核对 ARMED/FRAME/RESULT 的唯一性、身份、计数、地址差、异常返回与填充位；缺失、冲突、业务输出或故障文本不能被当作通过。开发回执进一步读取相同 ELF 的 IRQ53 向量、入口指令和五组寄存器模式，并对真实日志做负向转录检查。这些转录检查不是新增 CPU 执行。

保留第一次测试假设失败：运行期要求的填充曾被错误应用于尚未执行入口的初始帧，导致正常尾链观察误报。原失败源码/ELF/原始日志不改写；修正初始/运行期分类后重跑，不能删除范围检查或把所有异常帧都接受为合法。

报告52保留另一夹具反例：观察Handler拒绝期间真实SysTick可以新增pending，不能要求前后全部pending位完全相等。夹具现先主动挂起PendSV并检查非零，在拒绝后要求快照中的全部旧位仍存在，允许新SysTick到达；不把“旧请求不丢失”放宽成无检查。PendSV不能抢占此高优先级IRQ，CPU真实pending刺激与生产调度策略分开。

本组只覆盖冻结的 eager FP 策略、上述两任务和耦合的四种 PSP/MSP 填充场景，不是所有交叉组合、全部调用来源/坏帧、NMI/BusFault/lockup、完整服务矩阵、完整 PSP/MSP 上界或物理 UART/IWDG/F411 验收。普通保护 APP 编译守卫仍保留。

实际执行和不可变证据入口见[验证报告第49节](MPU_NATIVE_VALIDATION.md#49-真实-irq-嵌套与完整寄存器恢复-2026-10-24)；未完成项仍按[待办手册](MPU_IMPLEMENTATION_TODO.md)签收。
