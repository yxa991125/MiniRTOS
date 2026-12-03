# 当前 Release 混合 FP 镜像的条件静态 MSP 生命周期

## 结论与范围

2026-11-04，承接 [Debug 条件静态生命周期](MPU_NATIVE_FP_LIFECYCLE_2026-11-04.md)，独立核对当前 Release 混合 FP 专用镜像，SHA-256 `A3A6E51B0340D4E8B2A87EE1EB0B27CBB4CE3A68FBC5D5390626F0F99D4C9290`。前批封存 `15359E5FD0F60D820B7625C5F01CB9DE26C4D34F280B139A2E0E84865B1473F5` 及其 848 个文件输入重新核对。

**当前 Release 镜像的 22 阶段条件静态 MSP 上界为 1860 / 8192 B，静态差值 6332 B。** 此镜像为测试 FP/基本帧任务、Idle、可信线程及异常上下文的专用固件，不是普通四任务 APP。不能将该数值转签正常 APP、其他 IRQ ELF、动态水位或物理微秒验收。

本批不修改生产代码、两份冻结文档、容量、时钟、计时端点或阈值，没有构建、QEMU 或设备操作，新增 N 关闭数为 0。历史候选、失败和原始结果均保留。

## 当前实际分项

| 普通软件调用链或阶段 | Release 上界 / B |
|---|---:|
| main 普通调用链 | 1184 |
| 可信启动链 | 288 |
| 生产 SysTick | 556 |
| SysTick 测试包装器，含终态格式化 | 620 |
| SVC 普通链 | 996 |
| USART2 capture / EXTI0 completion | 56 / 8 |
| PendSV 返回路径的软件 MSP | 176 |
| 首次 SVC 丢弃 MSP 前再被 capture 抢占，含原故障/NMI预留 | 1860 |
| 首次 SVC 丢弃 MSP 后仍活动，再被 capture 抢占 | 496 |
| 运行 SysTick 包装器 / EXTI0 / USART2 嵌套 | 1232 |
| 故障包装器重新定位 MSP 后，含原预留 | 380 |

[完整阶段结果](../../runs/mpu-native-fp-release/20261104-v1/lifecycle-result.json)使用当前实际根值，不复制 Debug 数字。Release 普通链较小，因此对所有启动 IRQ 窗口直接保留完整 main 上界，无需任何屏蔽主体排除；首次 SVC 的父栈也保守取整个 main 上界加实际 8 B 包装器。

首 SVC 丢弃前按 `8 + 1184 + 108 + 8 + 56 = 1364 B` 计，capture 和原故障/NMI预留再加 `108 + 56 + 332`，得到 1860 B。丢弃后仍允许优先级零 capture，按 `108 + 56 + 332 = 496 B`，没有沿用早期漏计 capture 的阶段值。运行期初始 Thread 帧归 PSP，嵌套 Handler 帧按原 108 B 最大扩展帧及填充计算。

## 实际检查

- 复用既有完整 CFG/SP 与类型来源检查，重绑定当前 UART Action、Completion、Request 解码及两张 SVC 表。Request 保留全部 ABI 操作与稀疏索引，SVC 保留 30 个结果变体及错误 niche；Request 长度查表的全部有效稀疏索引位于实际只读范围，不将它按连续 30 项截短。
- 新暴露的 RPC 实例为 822 B，返回字节经 R0 转 R3，不能套用旧 814 B 布局。核对实际 producer、类型/成功 niche、两个支配点和全部七种有效结果，再复用同一完整 CFG；[结果](../../runs/mpu-native-fp-release/20261104-v1/RPC-result.json)。
- 可信启动的实际 386 B 函数仅有两处已核对 BASEPRI 写入，局部帧 40 B；全部调用、终末 prepared-start 及不可重入保存前缀均核对。旧错误偏移绑定曾被原检查拒绝，后续确认只有函数总长度变化，拒绝守卫的位置保持原值；旧源码/命令/停止回执不覆盖，不将其称为 CPU 缺陷。
- 当前 FaultWriter 大小/对齐均为 4 B。核对完整 log 转发、只读 vtable、main 的两项数字参数和 SysTick 的单项参数。实际 main 私有参数数组指针初始化支配其使用，R4 在相关路径保持不变；只在这两个可信生产者的域中绑定回调。
- 三个核心格式化函数的完整函数体与既有已检查字节一致，包含全部对齐分支和 R8 保存/恢复，不只检查默认格式短路径。32 位 usize 参数采用当前实际合并后的 u32 Display 回调，并不要求 ELF 必须保留独立 usize 别名。[普通链结果](../../runs/mpu-native-fp-release/20261104-v1/ordinary-result.json)
- 两个零长度 FP 符号按真实 16/14 B 函数体、映射、literal、完整寄存器组和只读 bank 检查，再接回真实调用边；不将缺失符号直接赋零。复用实际向量、eager 帧、MSP/PSP 切换及致命路径检查。初始栈绘制/Reset、策略和 PendSV 都按本 ELF 重放。

条件仍限于当前已验证策略、正常 Flash reset、可信 Rust/ABI 和私有帧正确性，无任意可信内存写入、Handler SVC、后续 IRQ 重配置、DMA 或故障恢复。静态策略检查不是新的寄存器采样；不承诺任意程序的控制流完整性。

本批 [4 个证据测试方法](../../runs/mpu-native-fp-release/20261104-v1/checks-result.json)通过 22 项拒绝控制；加上服务/启动、RPC、格式化的 20 项拒绝控制，**合计 42 项拒绝检查**。它们不是新增全量宿主或 CPU 回归。[封存清单](../../runs/mpu-native-fp-release/20261104-v1/closeout.json)保留全部实际输入和原始命令日志，包括首个错误绑定的停止。

## 其他 IRQ 镜像与下一步

[IRQ 候选索引](../../runs/mpu-native-fp-release/20261104-v1/irq-candidate-index.json)固定四种 IRQ 场景各双 profile 的八个既有镜像，核对 ELF/map/配置哈希并运行现有实际 ELF 审查，确认真实 MPU 保存前校验入口及 56 B scratch。没有构建或重跑 CPU，也没有继承历史实机 PASS 或接受这些镜像的资源预算。

下一步只对这八个确切镜像的测试 IRQ/包装器/启动路径补齐资源账；不能沿用本表或 Debug 表的根总值。动态栈水位、完整余量、新增屏蔽区间的物理成本、完整性能、watchdog、压力、长稳和整个 MPU Goal 仍分别待验收，既有性能 FAIL 不改判。
