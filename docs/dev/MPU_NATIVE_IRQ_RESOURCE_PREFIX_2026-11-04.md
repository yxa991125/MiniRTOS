# 原生 IRQ 镜像的保存前缀与观察器资源

## 本批范围

2026-11-04，承接 [Release 混合 FP 生命周期记录](MPU_NATIVE_FP_RELEASE_LIFECYCLE_2026-11-04.md)中已锁定的八个原生 IRQ ELF，分别提取实际调用图，核对测试汇编及观察器的普通软件调用链。仍使用原 F411 栈、arena、IRQ 策略及容量，没有修改生产代码、冻结 Goal、计时端点或阈值，没有构建、QEMU 或设备操作。

本批不是完整 IRQ 生命周期 MSP 验收，也不新增 N 条目关闭。原实机实验、普通 APP 恢复记录和历史 FAIL 保留；没有重新执行或转签它们。

## 新增事实

- 八个实际 ELF 的原生 MPU 保存前校验入口仍在，MSP scratch 为 56 B。既有构建的 ELF/map/配置及当前消费源码按封存输入核对，不使用另一个镜像的资源总值。
- 复用现有 `stack_audit.Audit`，Debug 每镜像提取 2532 个有界函数，Release 每镜像提取 168 个。未解调用仍为未知，不按零处理；Release 被内联移除的辅助符号不伪装成独立根。
- 完整核对实际 136 B `__nested_exercise`：唯一条件栈减量为 4 B，返回前匹配恢复；循环位于减量之后，不会重复扣栈。CONTROL 保存/恢复、两组 FP 操作、IRQ6 挂起地址及掩码、resume 区间和 literal 均核对。
- 完整核对实际 40 B `EXTI0`：手工压栈 8 B，只调用实际 `__nested_irq_observe`，随后恢复并返回。这里 EXTI0 是测试嵌套 IRQ，不是普通 APP 的完成处理器。
- Debug 观察器的 Ordering 表与 BASEPRI 包装，Release 观察器的准备/清理及断言终止路径，使用既有完整 CFG、固定栈及 no-return 检查重新绑定实际 ELF。没有复制旧根总值；八个观察器的完整普通 C 调用链均检查无 FP 指令。

| 场景 | Debug 观察器普通链 / B | Debug 嵌套增量 / B | Release 观察器普通链 / B | Release 嵌套增量 / B |
|---|---:|---:|---:|---:|
| basic-aligned | 2056 | 2096 | 288 | 328 |
| basic-padded | 2056 | 2104 | 288 | 336 |
| fp-aligned | 2056 | 2168 | 304 | 416 |
| fp-padded | 2056 | 2176 | 304 | 424 |

嵌套增量是**活跃 SysTick 调用者之上**的局部增量，公式为：

`测试助手 SP 偏移 + IRQ 硬件帧 + 硬件对齐填充 + IRQ 手工 8 B + 观察器普通链`

其中硬件帧为 32/104 B；padded 场景的助手偏移和硬件填充各为 4 B，不能只计算其中一项。表内不含 SysTick 父链、UART capture、启动父栈或故障/NMI 预留，也不是测得峰值或动态余量。Release 基本/浮点场景的实际观察器普通链不同，不能以一个值覆盖四个 ELF。

之前同一 ELF 的 actor PSP 依据按身份复用；本批没有重跑 actor 或物理观察。

## 检查与保留的停止

新 [证据检查结果](../../runs/mpu-native-irq-resource/20261104-v1/checks-result.json)包括四个测试方法，重放八个实际观察器 CFG、核对函数增量和资源算术，并拒绝 14 种缺项、身份错误、漏计或扩大结论的回执。加上实际汇编的 48 项变异拒绝和 Release 准备/清理的 28 项拒绝，本批共 90 项拒绝检查。它们不是全量宿主、CPU 或实机测试数量。

原始停止及命令日志原样保留：

1. 第一版比较自动调用记录时漏写 `noreturn_contract=false` 字段；第二版只修复读取接口和原变异辅助函数的依赖，未放宽汇编/SP 条件。
2. Release 第一版未提供复用断言检查器所需的 `ast` 依赖；第二版提供原依赖后，四镜像检查及 28 项拒绝均已完成，但末尾误查不存在的 `src/task/context/startup.rs` 而以 1 退出。
3. 实际源位置由 `src/task/context.rs` 明确指向 `src/arch/cortex_m/startup.rs`。不改写失败命令为成功，而由独立检查重新核对正确源位置，并重放八个实际观察器检查。四份已经产生的 Release 结果与停止记录逐项一致。

这些是审查辅助的接口/路径问题，不是 CPU 运行缺陷，也不以此改判旧固件结果。

## 剩余工作

本批封存的 [剩余调用边界](../../runs/mpu-native-irq-resource/20261104-v1/remaining-frontier.json)继续按八个确切 ELF 分列。下一批补齐 SysTick 包装器、启动、SVC、切换及故障根的实际普通调用链，再按真实测试 IRQ 拓扑合成生命周期；不能直接采用普通完成 IRQ 或混合 FP 镜像的总值。

完整 MSP、运行水位/余量、物理屏蔽成本、完整性能、watchdog、压力、长稳及整个冻结目标仍分别待验收。不能用表中局部增量减去 8192 B 来宣称全系统余量。

证据与封存入口：[本批目录](../../runs/mpu-native-irq-resource/20261104-v1/)、[closeout](../../runs/mpu-native-irq-resource/20261104-v1/closeout.json)。
