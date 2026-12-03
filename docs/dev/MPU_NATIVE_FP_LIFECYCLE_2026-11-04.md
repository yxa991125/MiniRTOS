# 当前 Debug 混合 FP 镜像的条件静态 MSP 生命周期

## 结论

2026-11-04，在 [main 与格式化普通链](MPU_NATIVE_FP_MAIN_FORMATTER_2026-11-04.md) 的同一实际 Debug ELF 上完成启动、首次 SVC、运行中断和致命停机阶段的条件静态合成。镜像 SHA-256 为 `0B4EEAB6F1CB3D6C93930E4FEBFD45CCE9BD5FC5B083AA09A6E30CFDDFD5D61A`，前批封存 SHA-256 为 `FFC7D5F779D9C2ADC8366720D3848F63A1D43C372562A2963E05E543FDC09B2B`，其 799 个文件输入重新核对。

**该镜像的支持条件下静态 MSP 上界为 7604 / 8192 B，静态差值 588 B。** 共有 22 个原有生命周期阶段。此结论不是实测峰值、动态安全余量、物理微秒成本或完整资源验收；不能移植到其他 ELF，也不关闭 N18 或整个 MPU Goal。

本批没有修改生产代码、冻结 Goal、分区容量、时钟、计时端点或阈值，没有构建、QEMU、串口、探针或烧录操作。普通参考 APP 的最后恢复记录仍见 [UART 实机报告](MPU_NATIVE_UART_F411_2026-11-03.md)，本批没有重新观测板上状态。

## 关键阶段

| 阶段 | 条件静态上界 / B | 组成与边界 |
|---|---:|---|
| 普通启动 | 6900 | 8 B main 包装器 + 6560 B 普通链 + 332 B 原故障/NMI 预留 |
| 启动与 UART capture | 7604 | 仍保守允许整个普通启动上界上叠加 108 B IRQ 帧与 596 B capture |
| 启动与 completion/capture 嵌套 | 7476 | 8 + 4072 + 2252 + 596 + 216 + 332 |
| 首次 SVC，丢弃 MSP 前 | 3404 | 全部父栈 2528 + 扩展硬件帧及填充 108 + 手工前缀 8 + 校验 428 + 332 |
| 首次 SVC，丢弃 MSP 前再被 capture 抢占 | 4108 | 上项再加 108 + 596 |
| 首次 SVC，丢弃 MSP 后仍被 capture 抢占 | 1036 | 旧父栈不再驻留，但仍有 108 + 596 + 332 |
| 运行 SysTick 包装器/EXTI0/USART2 嵌套 | 5704 | 2308 + 2252 + 596 + 两级硬件帧 216 + 332 |
| 运行 SVC/USART2 | 5572 | 4536 + 596 + 108 + 332 |
| 运行 PendSV/EXTI0/USART2 | 4368 | 972 + 2252 + 596 + 216 + 332；scratch 与 switch 临时栈不重复相加 |
| 致命路径重新定位 MSP 后 | 1620 | 实际故障包装器 1396 + 原 224 B 预留 |

完整结果采用 [lifecycle-corrected.json](../../runs/mpu-native-fp-lifecycle/20261104-v1/lifecycle-corrected.json)，不是初始中间合成文件。所有硬件帧取既有最大扩展帧加填充 108 B；普通 Thread 返回帧在 PSP 上，不重复算到运行期 MSP。

## 为什么启动峰值可以分开

- 当前 6560 B 普通链的最深路径是 BoardContext 内的 RCC/PLL 构造，不是持续运行任务。实际 BSP 的 `init_app_uart` BL 在偏移 336；其前方可达普通调用没有 NVIC unmask，后方实际分支不能返回 RCC 构造。只从该调用起保守允许 completion IRQ，**连整个 UART 初始化调用也纳入**，不只检查 unmask 后短尾部。该 BSP 剩余链为 1156 B。
- main 唯一 BoardContext BL 在偏移 38；后方原生分支不能重新进入它。Board 返回后普通 main 的最大可被 completion 打断的链为 4072 B，已经覆盖比 BSP 后半段更大的驻留。
- 服务安装的深层调用位于实际 `task::critical::free` 内。复用既有条件 MAX/saved Restore 检查，核对保存槽、等于 16 才跳过 MAX、无条件 DSB/ISB、全部内部 critical 实例及恢复来源。主体内没有 SVC、栈银行/CONTROL 写入或未经核对的 BASEPRI 写入；只有同一个已核对 Restore 可以放松 BASEPRI。
- 因而只为 completion 窗口排除该主体调用边；普通启动和 USART2 capture 的上界仍完整包含它。优先级零的 USART2 不被 BASEPRI=0x10 屏蔽，没有借此消去 capture。

条件仍包括：从正常 Flash reset 启动，初始 NVIC 未使能，当前绑定的可信 BSP/HAL 和 Rust ABI 正确，私有 Restore 不被任意可信写入破坏，无 Handler SVC、后续 IRQ 重配置、DMA 写入或故障恢复。不是任意启动状态或任意可信程序的全局证明。

## 入口与交接

复用既有原生入口、只读策略/DWARF、栈绘制、首次 SVC 和 MSP/PSP 转换检查，仅重绑定当前 crate、实际策略引用入口和故障包装器目标。旧指令读取仍要求可执行映射；既有数据读取检查通过单独的只读、文件承载范围适配，不放开 RAM 或任意地址读取。

实际 Reset 不驻留软件栈，main 包装器驻留 8 B；预初始化绘制不使用栈且先于 main 返回。首次 SVC 前的实际边逐条核对，包括 seed 的尾跳转、可信启动 48 B、kernel 8 B 和 scheduler 144 B，与 main 2320 B、包装器 8 B 合计 2528 B。首次 SVC 丢弃 MSP 之后不再叠加这些旧父栈。

只读策略验证四个有效优先级位：USART2=0、SVC=0x10、EXTI0=0x20、SysTick/PendSV=0xf0；因此 SVC 可被 capture 抢占，但不能被 completion 抢占。真实向量和重置/恢复指令分别核对，不把静态策略记录当成新硬件寄存器采样。

## 检查、修正与停止记录

- [原生边界及算术检查](../../runs/mpu-native-fp-lifecycle/20261104-v1/controls-result.json)：3 个方法通过，25 项拒绝控制通过。覆盖 fault/SVC MSP 重置、PSP 安装、mask 释放、NMI 前缀、Reset 向量、策略/优先级、主入口 BL、MAX、保存槽、Restore 以及开放中断后返回 RCC 的反例；另拒绝漏阶段、错误硬件帧/父栈、扩容、伪造上界及动态/完整资源声明。
- 交接复核发现沿用模型的一个**预算记账缺口**：初始 `first-SVC-after-discard` 只记 332 B，漏掉 SVC 仍活动时的 capture 软件链和硬件帧。旧合成及其检查结果原样保留，不把它说成 CPU 缺陷。新增 [交接检查](../../runs/mpu-native-fp-lifecycle/20261104-v1/handoff-controls.json) 明确拒绝该中间值，补为 1036 B；总体最大值仍为 7604 B。3 个方法、8 项拒绝控制通过。
- 初次清单脚本名为 `inspect.py`，与 Python 标准库重名，在正式 Backend 建立前失败。只重命名为 `lifecycle_inspection.py`，源码 SHA-256 不变；[补记](../../runs/mpu-native-fp-lifecycle/20261104-v1/import-stop.json)明确原始 stderr 仅在会话工具结果，没有伪造为磁盘原始日志。
- 首次正式合成遇到旧 helper 的 CortexOS crate 标签；原命令、源码和停止回执保留，后续只将调用目标标签规范化到当前固件 crate，检查条件未放宽。

本批总计 **6 个测试方法、33 项拒绝控制**，不计作新增宿主全量回归、CPU 或实机实验。[封存清单](../../runs/mpu-native-fp-lifecycle/20261104-v1/closeout.json)保存源/固件/配置/输入、原始命令输出、中间结果与最终修正结果的关联。

## 剩余范围

当前只闭合这个 Debug 混合 FP 镜像的条件静态 MSP 阶段；Release 混合 FP 镜像及其他 IRQ 专用 ELF 必须各自重放实际代码和包装器，不能转签 7604 B。动态水位及接受余量、新增屏蔽区间的物理成本、完整性能、watchdog、压力与长稳仍未据此通过。原性能 FAIL 保留，两份冻结文件不改，新增 N 关闭数为 0。
