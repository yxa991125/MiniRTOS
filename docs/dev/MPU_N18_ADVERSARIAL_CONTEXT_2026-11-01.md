# N18 不可信现场复核与当前实机诊断

日期：2026-11-01。范围：冻结 N18、2.11、K05/K06，关联 N19/K14.3。两个 Goal 参考文件、生产代码、容量与性能门槛均未修改。本记录不关闭 N18 或 N19。

## 结论

当前 Debug/Release QEMU 已包含六类损坏参数的故障采集测试，不需要重写。它们不证明所有 SVC/PendSV 入口安全。当前候选补验了四角色各一次真实压栈失败、一次无效地址标志，共八次 F411 新执行，全部通过；此前 43 格旧候选不整体转签。

另发现需要优先 CPU 复现的具体风险：**PendSV 在验证保存区之前，已经按 PSP 向下写软件现场。** 两个普通 ELF 的指令顺序和四角色实际域布局均支持构造域边界反例，但本轮未执行该反例，不能写成已实机复现的漏洞，也不能据本八格成功排除它。

## 四条路径不能混算

| 路径 | 当前实现与证据 | 本次判定 |
| --- | --- | --- |
| 故障采集器 | `__cortexos_memory_fault` 检查规范 PSP 返回值、压栈错误位、对齐和完整帧范围后才读取 PC；六类 QEMU 参数由可信包装器注入 | 当前 Q 双配置已有证据；不是任务自行伪造 EXC_RETURN，也不是 SVC/PendSV 写前检查 |
| 普通 SVC | `dispatch` 在解引用前检查基本范围，受保护任务检查静态 FP 形状、完整填充及实际 `SVC 1` 指令 | 已核对实现；不能用 collector 样本替代此路径的全部拒绝证明 |
| PendSV | `pendsv.S` 先写高 FP/CONTROL/EXC_RETURN/R4-R11，再调用调度器；`stack_pointer_is_sane` 在调度器中检查被选任务 | 定位校验顺序风险，需 CPU 反例与修复回归；不能只记作报告缺项 |
| 启动及 Handler 来源 | IRQ 夹具逐轮在受保护 PSP 执行 SVC0 并拒绝，再以 SVC1 阻塞恢复；Handler 任务包装和重复准备启动返回 WrongContext | Q 四布局及当前 F411 IRQ 样本已有证据；Handler 包装拒绝不等于在 Handler 内执行任意 SVC 指令 |

源码：[故障采集/SVC](../../src/task/protection.rs)、[保存现场与调度](../../src/task/scheduler.rs)、[PendSV](../../src/arch/cortex_m/pendsv.S)、[启动 SVC](../../src/arch/cortex_m/boot.S)。

## 已有 QEMU 与宿主证据

重新核对最终 QEMU Debug `203709-de0b47`、Release `204628-bab717` 的各 207 项消费输入、实际 ELF 及原始输出，以正式 runner 同一个 `Test-FaultMatrixOutput` 重放各 16 格，共 32 份既有 CPU 回执。六类为 SP 回绕、SP 错位、基本帧尾越界、扩展帧尾越界、两种损坏返回值。

六类从真实 UsageFault 进入生产故障入口，再由可信包装器改变 collector 参数；输出明确 `trusted_injection=true`、`pc_known=false`，记录只保留合法 PID/域，不追读供给的坏地址。原始压栈错误、MSP 重基、锁和串口失败等另外十格保留原范围。

每配置另核对四个 IRQ 回执：各 195 次嵌套、390 次 Handler 包装拒绝、一次可信 Thread 拒绝及零寄存器错误。独立可信线程 64 次裸保存/恢复的既有封存经 3813 项输入复核通过。完整宿主 192 项消费输入仍匹配，原 646 次只复用。

本轮未重跑上述 CPU 或完整宿主。正式故障回执检查器另执行 **326 项离线正反检查**，通过；不是 326 次 MPU 测试。索引：[结构化审查](../../runs/mpu-n18-context-audit/20261101-v1/result.json)。

## 八格当前 F411 补验

旧实机代表镜像有九项输入变化，涉及构建/身份/启动/BSP、`image.rs`、`scheduler.rs` 和软定时器，不能沿用其“历史当前候选”标签。仅补本次需要的已有八格，不重跑全部 43 格或整个 MPU 矩阵。

| 角色 | 无效 MMFAR/BFAR 标志 | 真实压栈失败 |
| --- | --- | --- |
| 命令 | [214832-32c3b0](../../runs/mpu-reference-fault-hil/20261101-214832-32c3b0/result.json) | [214908-feaa52](../../runs/mpu-reference-fault-hil/20261101-214908-feaa52/result.json) |
| RX | [214944-6c08ae](../../runs/mpu-reference-fault-hil/20261101-214944-6c08ae/result.json) | [215020-b53013](../../runs/mpu-reference-fault-hil/20261101-215020-b53013/result.json) |
| TX | [215056-5931d6](../../runs/mpu-reference-fault-hil/20261101-215056-5931d6/result.json) | [215132-eca645](../../runs/mpu-reference-fault-hil/20261101-215132-eca645/result.json) |
| 健康 | [215208-566b01](../../runs/mpu-reference-fault-hil/20261101-215208-566b01/result.json) | [215244-3fee5b](../../runs/mpu-reference-fault-hil/20261101-215244-3fee5b/result.json) |

八份正式 Release 构建各绑定 168 项输入，ELF/描述检查通过；既有观察器五个适用方法及两个描述测试方法通过，没有声称重跑要求 69 镜像的完整工具套件。八份 Flash/绑定均变化，全部新执行、零复用、零重试。

每格正式 HIL 核对端点、烧录/完整 Flash、独立复位、串口及三次非停核 RAM，最短保守稳定跨度 **10.9849919 个 PC 秒**。压栈失败为真实 MemManage `CFSR=0x10`，PID/域保留且 PC 未知；无效地址样本保留原始非零 MMFAR/BFAR，但发布记录不当作有效地址。专用固件从启动禁用 watchdog；本轮不补签正常 IWDG 复位矩阵。

成功后恢复普通 Release `CFFDF5D4...`，[新启动](../../runs/smoke/20261101_215320_89149a_f411-nucleo/summary.json)、完整 123460 B Flash 和[不复位暖运行](../../runs/smoke/20261101_215340_cbaf14_f411-nucleo/summary.json)各五命令通过，所属进程终态退出、串口释放。没有额外整片擦除或 Option Bytes 修改。

## 保存前缀风险与下一步

以健康域为例，任务将 Thread SP 改为本域数据起点加 32 B：`0x2001A020`。基本硬件帧为 `0x2001A000..0x2001A020`，在本域可写区，未碰 `0x2001B000` 的栈 guard；当前 PendSV 的 40 B 整数软件前缀目标却是 `0x20019FD8..0x2001A000`，落到命令域末端。

此地址不符合登记栈范围，但当前指令先保存，后校验。基本型已有此静态反例，无须先授予 FP 权限。两个实际普通 ELF 和四个真实域描述的分析见 [prefix-review.json](../../runs/mpu-n18-context-audit/20261101-v1/prefix-review.json)。它只证明机器码顺序及地址算术，**不是 CPU 已执行越域写的样本**。

下一步优先用真实 MPU CPU 复现这条路径，再决定写前验证实现，回归合法基本/扩展/填充/混合及既有调度行为。这属于既有 K06.2，不是新增 Goal 范围。N18 的 2.11 扩展现场资源边界和其他原条款仍须分别判定，普通零 FP 预算不能替代。冻结 Idle 性能 FAIL 与 100 us / 100 us / 20 ms 不变；不增加 N 关闭或提高百分比。

首版离线审查因误用 PowerShell 只读 `$Host` 变量退出，原脚本/错误保留，后继仅改本地变量名并完成，无设备重试。所有记录置于独立文件，不回写冻结 Goal。
