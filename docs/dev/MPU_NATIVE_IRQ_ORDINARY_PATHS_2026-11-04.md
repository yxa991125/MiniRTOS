# 八个原生 IRQ 镜像的普通调用链

## 范围与结果

2026-11-04，承接 [保存前缀与观察器资源](MPU_NATIVE_IRQ_RESOURCE_PREFIX_2026-11-04.md)及其 1049 输入封存，对同一八个实际 ELF 补齐普通调用链。复用既有完整 CFG/SP、类型来源、固定栈、no-return 及格式化检查，不修改通用分析算法、生产代码、冻结 Goal、栈/arena 容量、计时端点或阈值。

本批没有构建、QEMU、设备或新 CPU 运行。旧候选、失败与实机观察保持原样；不因这些静态结果关闭 N18 或整个 MPU Goal。

**八个镜像的 14 个指定普通根均已闭合，共 112 个根记录。** 完整生命周期 MSP、动态余量和物理成本仍未签收。

| 普通软件根 | Debug / B | Release / B |
|---|---:|---:|
| Rust main | 4996 | 1268 |
| IRQ 测试启动 `irq::run` | 4924 | 916 |
| 生产 SysTick | 2172 | 556 |
| 含实际测试逻辑的 SysTick 包装器 | 3356，fp-padded 为 3364 | basic 为 1396，FP 为 1404 |
| USART2 capture | 596 | 56 |
| 保存前校验 C 链 | 412 | 24 |
| 未加混合任务包装的切换 C 链 | 764 | 152 |
| 首次 SVC 校验 C 链 | 428 | 56 |
| 运行 SVC C 链 | 4536 | 996 |
| 故障 C 包装器 / 生产故障 C 链 | 1396 / 1364 | 156 / 148 |
| 首任务入口普通软件栈 | 0 | 0 |

观察器与 EXTI0 的分项继续使用上批同一 ELF 的实际证明。不能将其当作普通 APP 的完成 IRQ，不能将混合 FP 专用镜像的切换包装器总值转签到这里。

本批逐 ELF 重核完整实际 PendSV 汇编、向量、拒绝路径 MSP literal、保存/恢复与真实未包装 C 目标。返回路径的软件 MSP 为：

- Debug：`max(56 + 412, 8 + 764) = 772 B`。
- Release：`max(56 + 24, 8 + 152) = 160 B`。

56 B 校验 scratch 与 8 B 切换前缀属于不同阶段，不相加；任务硬件帧和 R0 指向的 PSP 保存也不计入这两个软件数值。它们尚未包含首次 MSP 启动、嵌套 IRQ、故障/NMI 预留或实际屏蔽时间。

## 具体核对

- Debug 原子与 trace 枚举复用既有有限 spill 布局，逐镜像检查实际 Ordering/TraceEventKind、所有有效分支及完整调用；新鲜 BSS 的未注册 trace hook 约束覆盖当前 IRQ 源。
- Completion/Outcome、UART Action、六个 Debug SVC 表及 Release Request/SVC/RPC 表核对当前 DWARF、私有字段/参数来源、全部有效判别值和实际 CFG。Release Request 仅重绑定实际只读长度表地址，不改寄存器、稀疏索引或分支范围。
- 初始化枚举和终末入口使用原有固定帧、终止及完整 CFG 检查；实际源、向量和配置不被检查工具改写。
- Debug 数字参数与常量日志分别核对构造器和实际 producer；Release 只有一个运行到通用格式化器的启动数字日志 producer，逐例检查实际 callback、只读 VARIANT、私有参数数组及 FaultWriter vtable。
- 核心格式化器保留所有对齐分支和完整寄存器栈处理，不只走默认格式短路径。闭合根内进入通用格式化器的调用者必须属于已核对的实际接收者；不宣称任意可信内存破坏下的全局 callback 域。

Debug 与 Release、四种场景分别计算。fp-padded 的 Debug 包装器比其他场景多 8 B，Release FP 包装器比 basic 多 8 B，均按当前 ELF 保留。

## 检查与失败保留

[独立证据检查](../../runs/mpu-native-irq-resource/20261104-v2/checks-result.json)的四个测试方法通过：完整根矩阵、实际 producer/根字节身份、真实 PendSV 指令/向量变异，以及缺失、错绑或扩大结论的台账拒绝。

分项拒绝检查为：公共路径 248、Debug 格式化 32、Debug SVC 72、Release 运行期 24、Release SVC 36、Release 格式化 24、独立检查 52，**合计 488 项**。这是静态证据检查数，不是全量宿主、QEMU 或实机用例数。

三个原始停止及其源码/日志均保留，不改退出码：

1. Debug SVC 绑定命名空间缺少原检查器所需 `Path`；补回依赖后四镜像通过。
2. Release 绑定记录器缺少 `ROOT`；补回原依赖后四镜像通过。
3. Release RPC 的变异控制将 BL 目标改为不存在的函数，旧检查器查表时抛出 `KeyError`。补充显式“实际 producer callee 必须存在”拒绝，再调用原检查器；不放宽 CFG、帧或索引条件。相同变异随后被正常拒绝，四镜像通过。

这些停止发生在离线辅助检查，不是新 CPU 缺陷证据。

## 下一步与边界

下一批在这些实际普通根之上验证启动、首次 SVC 丢弃 MSP 前后、IRQ 嵌套及故障/NMI 阶段，再合成完整生命周期。对 Debug 启动若粗略把整个 main 上界、两个 IRQ 与原 332 B 预留同时相加，得到 `8 + 4996 + 2064 + 596 + 216 + 332 = 8212 B`，尚不能由此证明 8192 B 栈合格。

这不是实测越界，也不是要求扩大栈的理由：该粗组合尚未区分 IRQ 开放时点和 BASEPRI 屏蔽的主体。下一步应按当前实际启动/屏蔽路径核对可同时存在的父帧，不能删减硬件帧、改预留或以名义差值代替动态余量。测试底部 128 B 哨兵的保持也仍须与阶段/运行证据分开核对。

正常四任务 APP、这些专用 IRQ 固件以及混合 FP 固件仍分别验收。物理性能、watchdog、压力、至少一小时联合负载与整个冻结目标继续保持待验收，旧 FAIL 不改判。

证据：[本批封存](../../runs/mpu-native-irq-resource/20261104-v2/closeout.json)；[完整普通根与 PendSV 记录](../../runs/mpu-native-irq-resource/20261104-v2/checks-result.json)。
