# CortexOS 受保护浮点上下文 v1

日期：2026-10-24。状态：静态权限与初始化现场已接入；验证结果见 [MPU 报告](MPU_NATIVE_VALIDATION.md)。本文不是完整 N18、正常保护 APP 或 F411 实机验收结论。

## 1. 静态权限

可信启动通过 `Domain::FPU`（permissions 位 4，值 16）明确授予保护任务 FP 指令访问。它不是 SVC 操作权限，不能由 PROBE、时钟或其他句柄授权推导；任务运行期不能修改域描述。F411 五个正常 APP 域默认仍为 0，未因此获得 FPU 或测试权限。

| 任务策略 | 首次 CONTROL / EXC_RETURN | CP10/CP11 访问 |
|---|---|---|
| Trusted 兼容 | 2 / `0xFFFFFFFD` | 特权和非特权均允许；可信任务本身不作为隔离域 |
| Protected，无 FPU | 3 / `0xFFFFFFFD` | 仅特权允许，非特权 FP 指令产生 NOCP |
| Protected，有 FPU | 7 / `0xFFFFFFED` | 完全访问；从已初始化的扩展帧恢复 |

`Domain::valid` 检查描述位；实际创建及整批镜像预检还要求 FPU 授权使用 `eabihf` 目标，否则返回 UnsupportedProtection。无 MPU 配置仍拒绝 Protected。首版针对现有 M4F 目标，不因此承诺任意处理器、lazy stacking 或动态切换浮点策略。

必须考虑编译器生成的 FP 指令，不仅是业务源码中的浮点表达式。旧 high/low probe 函数含 FP 内联汇编，debug 函数序言会先执行 VPUSH；这些专用正负向样本的两个 actor 均显式授予 FPU，不能把提前 NOCP 当作目标内存故障通过。正常业务的授权须按实际指令路径审查。

## 2. 初始现场

架构纯逻辑 [task_frame.rs](../../src/arch/cortex_m/task_frame.rs) 构造以下布局；[scheduler](../../src/task/scheduler.rs) 在发布 TCB/就绪项前选择策略、初始化完整现场。单任务 TaskSpec 不再先发布可信任务后补权限。

| 从保存 SP 起的 word 索引 | 基本帧 | 扩展帧 |
|---|---|---|
| 0-7 | R4-R11，初值 0 | R4-R11，初值 0 |
| 8-9 | CONTROL / EXC_RETURN | CONTROL / EXC_RETURN |
| 10-25 | 10-17 为整数硬件帧 | S16-S31，全部 0 |
| 26-33 | 不占用 | 整数硬件帧 R0-R3/R12/LR/PC/xPSR |
| 34-51 | 不占用 | S0-S15/FPSCR/保留字，全部 0 |

基本共 18 words / 72 B，扩展共 52 words / 208 B，相差 136 B。整数帧含传入 R0、退出入口、任务 PC 和 Thumb xPSR，其余初值为 0；无未初始化 FP 字段。初始布局不含额外对齐填充，运行期硬件填充仍按 xPSR 检查。

授权任务首次返回即具有 FPCA/扩展现场，**不等第一次执行 FP 指令才建立私有状态**。因而可信 IRQ 在此前使用 FP 时，硬件已保存线程的低 FP 状态；异常返回恢复线程自己的值，而不是让新线程读到 IRQ 残留。

## 3. 启动与运行

- MPU 初始化保持 eager：ASPEN=1、LSPEN=0，FPDSCR=0；不延后旧任务 FP 压栈至换域之后。
- 首次启动和 PendSV 都按 EXC_RETURN 恢复可选 S16-S31，再交给异常返回恢复低 FP/整数帧。首次 PC 检查按基本/扩展软件前缀定位。
- PendSV 将 Handler 读取的 CONTROL.SPSEL 规范化为 PSP 意图后保存；返回格式固定为 Thread/PSP，不把 Handler 的 SPSEL 读值当作线程栈选择。
- 内核的保存现场检查与 SVC 分派校验静态 FP 帧形状；不允许有 FPU 的域变成基本帧，或无 FPU 的域变成扩展帧返回。
- MPU 安装在同一受屏蔽阶段设置 CPACR，随后执行 DSB/ISB。未授权域不能读取物理 FP 寄存器，即使寄存器中暂时保留着可信或旧任务值；可信异常始终保留特权 FP 访问。
- 延后服务输出仍排除硬件帧及下方最大 104 B 软件保存区，不因新增初始帧而放宽用户缓冲范围。IRQ 的高 FP 寄存器遵守 ABI 保存，不能依赖错误的测试 IRQ 破坏该约定。

来源为 [ST PM0214](https://www.st.com/resource/en/programming_manual/pm0214-stm32-cortexm4-mcus-and-mpus-programming-manual-stmicroelectronics.pdf) 的 CONTROL、异常帧与 CPACR/FPCCR/FPDSCR 定义；具体实现路径及保证边界以本仓库上述代码为准。

## 4. 验收与剩余工作

宿主检查全部初始帧字段、短缓冲拒绝无写入、权限/返回格式及默认授权。专用 QEMU 通过裸入口在 Rust 序言之前捕获完整 S0-S31/FPSCR：首任务面对可信启动模式，后续任务等待可信 SysTick 写入低 FP 模式，再执行首次捕获；另有 64 轮以上完整指定模式的阻塞/恢复和基本任务交替。

`fp-denied` 检查首任务无授权时的真实 NOCP；`fp-revoked` 先确认有授权任务已完成合法初始化，再验证换到无授权任务时 CPACR 已撤销用户权限、实际指令产生 NOCP。故障判据包括准确任务、CFSR 和 CPACR，不仅是一行 fault 文本。

这三个用例目前仅 QEMU，未加入 Native/HIL 的 MpuCase 列表。完整整数模式、所有对齐/坏现场、支持 IRQ 嵌套及 F411 寄存器/故障实测仍按待办 N18/K06 推进。额外 136 B 必须进入授权任务的静态和运行栈预算；现有五任务默认基本帧、arena/栈/guard、Sender 容量和调度策略不改变。源码变化后的完整回归、性能与实机证据不能由本说明代替。

## 5. 正常配置三个基本PSP子项 2026-10-25

[资源预算第30节](MPU_RESOURCE_BUDGET_v1.md#30-idlerxtx基本现场与静态psp合成)将Idle/RX/TX的基本现场支持条件绑定到当前native ELF：完整普通函数集合无FP/协处理器指令或CONTROL写入，初始为基本帧，Idle另有无注册空队列不变量。可信IRQ的FP使用属于Handler/MSP上下文，不直接把基本任务变成扩展任务；EXC_RETURN与FPCA规则参见[ARM DAI0298A](https://documentation-service.arm.com/static/5f0352c0cafe527e86f5bc66)。

只对这三个当前正常路径合成40 B软件、32 B硬件和最多4 B对齐，初始72 B不重复累加。新授FPU、加入FP指令/回调或修改入口必须重新审查；不能把这个合同用于其他可信任务、全部保护任务或恶意SP/控制流。完整PSP/MSP、峰值及F411仍未签收；本次双profile上下文四组的实际范围见[报告71](MPU_NATIVE_VALIDATION.md#71-基本现场与三个静态psp子项-2026-10-25)。
