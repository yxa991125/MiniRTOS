# 八个原生 IRQ 镜像的条件静态 MSP 生命周期

## 范围与结论

2026-11-04，承接[同一八个镜像的完整普通调用链](MPU_NATIVE_IRQ_ORDINARY_PATHS_2026-11-04.md)，将实际启动、首次 SVC 丢弃 MSP 前后、运行 IRQ 嵌套及故障/NMI 预留合成为每镜像 22 个阶段。前批封存 SHA-256 为 `650692C12635D26ACEAB6587030D74ECE22BE049A1F08F7D753F24B830978EDD`，其 1165 个文件输入重新核对。

本批仅新增离线证据检查和本文，不改生产代码、两份冻结 Goal、容量、计时端点或阈值。不构建、不运行 QEMU、不访问设备，不重复旧实机实验。既有候选、失败和原始结果全部保留。

| 实际专用 IRQ 配置 | 条件静态 MSP 上界 / B | 原容量 / B | 静态差值 / B | 扣除底部 128 B 哨兵后的差值 / B |
|---|---:|---:|---:|---:|
| Debug，四种 basic/FP、aligned/padded 场景 | 7528 | 8192 | 664 | 536 |
| Release，basic 两场景 | 2296 | 8192 | 5896 | 5768 |
| Release，FP 两场景 | 2320 | 8192 | 5872 | 5744 |

这些是当前确切 ELF 的条件静态上界，不是实测峰值，也不等于运行余量接受。正常四任务 APP、混合 FP 固件与这些 IRQ 固件分别验收，不能互相转签总值。没有因此关闭 N18 或整个 MPU Goal。

## Debug 的实际屏蔽窗口

原粗组合 `8 + 4996 + 2064 + 596 + 216 + 332 = 8212 B` 保持原样；它不是 CPU 越界证据。新检查只排除一个实际不可被优先级 32 IRQ 抢占的 install-services 临界区主体调用边：

- 核对进入 BASEPRI 的实际保存、等于 16 时跳过 MAX 的分支，以及其余路径设置 MAX=16；两个路径均经过 DSB/ISB。
- 核对私有保存槽、嵌套临界区、完整 Restore 等值/非等值路径，且只有已检查 Restore 可放松该主体内的 BASEPRI。
- 核对主体内没有 SVC、CONTROL 或栈银行切换；沿用可信 Rust/ABI、私有帧和无任意可信写入的既有条件。
- 只对优先级 32 的 EXTI0 排除此主体。优先级 0 USART2 capture 仍保守允许在完整 main 上界上发生。
- 不排除 Board 初始化，不依赖 UART 何时开启；其他启动代码一律保守允许测试 IRQ。

既有完整调用图/SP 计算器在仅排除该边后，得到可被 EXTI0 抢占的 main 上界 4312 B。因此启动双 IRQ 阶段为：

`8 + 4312 + 2064 + 596 + 2 * 108 + 332 = 7528 B`

这是对可同时存在路径的区分，没有减少硬件帧、故障/NMI 预留或扩大栈。四个 Debug 已完成记录直接按原文件哈希复用，没有重写或重复执行。

## Release 引用与完整阶段

四个 Release 镜像实际使用 `MOVW r1; ADD r0,sp,#96; MOVT r1; BL prepare_checked`。旧策略检查器只识别紧邻 MOVW/MOVT，因此原组合停在 `Current production launch lacks policy reference`，不是新的 CPU 缺陷。

新检查仅替换这个引用识别：验证实际策略地址的两个半字、同一 R1 参数、中间指令只构造私有返回缓冲区、不改 R1、四条指令连续、没有分支从中间进入，以及实际直接调用目标和已闭合调用图一致。原只读策略/DWARF schema、IRQ 数组、向量、实现位数和优先级断言全部保留。Release 不需要任何屏蔽窗口排除，整个 main 上界 1268 B 均允许 IRQ 抢占。

两 profile 的首次 SVC 父链由当前实际调用边及调用点驻留重新求和，分别为 Debug 2688 B、Release 1088 B，不采用旧混合 FP 值。核对 Reset/main/pre-init、首次 SVC 手工 8 B、MSP 丢弃、PSP 安装、释放启动掩码以及实际 SysTick 包装器向量。

22 阶段包括启动与 capture、启动双 IRQ、首次 SVC 丢弃前后、Thread-PSP、13 条优先级兼容运行链和故障重新定位 MSP 后阶段。嵌套硬件帧仍保守取 108 B，故障升级/NMI 预留 332 B，重新定位后预留 224 B。

首次 SVC 丢弃 MSP 后仍活动时，capture 阶段分别为 `108 + 596 + 332 = 1036 B` 和 `108 + 56 + 332 = 496 B`，没有漏掉 capture。Release 最大值来自真实 SysTick 测试包装器、EXTI0 与 USART2 嵌套，不以生产 SysTick 替代包装器。Thread 运行的首个硬件帧归 PSP，不重复计入 MSP。

## 检查、停止与边界

[独立证据检查](../../runs/mpu-native-irq-resource/20261104-v3/checks-result.json)包含 5 个测试方法，核对八个镜像全部 176 个阶段；80 项拒绝控制包括四个 Debug 镜像的 20 项屏蔽指令变异、四个 Release 镜像的 24 项实际策略 producer 变异、两个代表 profile 的 16 项入口/策略字节变异，以及 20 项缺失、漏计、错绑或扩大结论的台账变异。入口负例仅使用两个代表 ELF，不冒充八镜像入口负例全积。这些都是静态证据检查，不计为新宿主全量、CPU 或实机回归。

三次原始辅助停止保留：缺少 SimpleNamespace 依赖、原 Restore 命名空间适配，以及 Release 紧邻加载假设。前两次没有新增有效组合结果后，已停止继续增加 Board/UART 时间窗口适配，改为仅证明一个屏蔽主体的保守路线。后继四个 Debug 记录和四个 Release 记录均有精确输入及原始命令回执，失败未改写为成功。

条件仍限当前实际策略、Flash reset、可信 Rust/ABI 与私有帧正确性、无 Handler SVC、无后续 IRQ 重配置、无任意可信内存破坏、无 DMA 或故障恢复。策略源码/ELF 绑定不是新的寄存器测量，不宣称通用 CFI 或形式化证明。

运行水位/接受余量、物理屏蔽成本、完整性能、日志队满/压力、watchdog 和长稳适用性仍须按冻结条款分别核对。已有有效实机记录按确切 ELF 和消费输入复用，不能因新增静态证据就重复实验或冒充整体签收。原性能 FAIL、计时准确度限制和未覆盖项保持原判。

证据：[本批结果索引](../../runs/mpu-native-irq-resource/20261104-v3/release-binding-result.json)、[封存清单](../../runs/mpu-native-irq-resource/20261104-v3/closeout.json)。本批新增 N 关闭数为 0。
