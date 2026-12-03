# 当前 IRQ 配置的 Idle 资源证明

## 结果与范围

2026-11-09，补齐[八项 IRQ 资源实机观测](MPU_NATIVE_IRQ_RESOURCE_F411_2026-11-09.md)所缺的、同一八份当前 ELF 的 Idle 条件 PSP 证明。没有修改生产代码、正式读取器、固件或冻结 Goal；没有构建、QEMU CPU 执行、烧录或其他设备操作。

| 配置，各四份 ELF | 完整剩余普通调用链 | 基本现场合成 | 保守扩展现场合成 | 原实机水位下界 | 容量 |
|---|---:|---:|---:|---:|---:|
| Debug | 164 B | 240 B | 376 B | 72 B | 512 B |
| Release | 8 B | 84 B | 220 B | 80 B | 512 B |

扩展合成保留 212 B 完整软件/硬件现场及最大填充，不假设 Idle 的 FPCA 必为零；基本合成保留 76 B。既有普通图依据逐镜像完整指令/CFI 等价性绑定当前 ELF，随后重新核对实际 ELF 的 opcode、DWARF、BSS、原子 Acquire 路径和全部剩余直接调用成本，并用原独立算法重算。

这里的定时器排除有明确前提：新启动的专用 IRQ 夹具、私有 BSS 标志初始 false、内核定时器初始化、没有链接或源码可达的注册入口。该前提依赖受信内核、编译器/ABI及被调用者内存正确性，无 DMA 破坏；不是把任意用户回调成本设为零，也不适用于 Bench 或任意已注册定时器。

## 保留的停止与适配

首批完成四份 Debug 证明及 52 项拒绝检查后，在第一份 Release 地址生产形式上停止，退出码 1，未超时、无未知进程树。原检查器假设私有标志地址按 16 B 基址拆分；实际编译器使用另一组 MOVW/MOVT 基址与 LDRB 偏移。

第二批只处理四份未完成 Release，复用四份 Debug，不重复其分析。仅把该拆分假设改为结构化操作数验证：固定寄存器、立即数字段、无索引/负偏移、无算术回绕，最终有效地址必须精确等于唯一 DWARF/BSS 标志地址。整个函数的 opcode 顺序、宽度、屏障、false 分支、排除调用、WFI、栈帧和其他 AST 均保持；实际四份 Release 均通过，另有九项错误地址生产形式被拒绝。

八份证明合计 96 项已有 opcode/初值/注册/预算拒绝检查；四份 Debug 的 52 项只计原执行，四份 Release 新执行 44 项。该检查计数不是 Rust、CPU 或硬件实验数。

## 原始实机数据复用

独立离线重解码此前八份完整原始栈块，先确认仍与原结果一致，再按同一 ELF 的新证明补充 Idle 静态比较。八项全部在界内；除 Idle 静态界、比较可用标志及缺项标志外，全部字节、寄存器、tick、MSP/其他 PSP 结果和验收标志完全一致。24 项错误 ELF/profile/case 证明绑定被拒绝。

原实机结果中的 `Idle_static_bound_missing=true` 保持不改；新结论仅记于独立离线重解释文件，没有把旧硬件结果改写成新执行。至此八份当前 IRQ 夹具的 Idle 静态界缺项已补齐，但不签整个 N18、N22、完整资源或 MPU Goal；其他配置和路径仍须各自取证，水位也不等于最坏使用量或 WCET。既有性能 FAIL 和原门槛保留。

本轮未操作板卡；最后已验证状态仍见[普通 APP 恢复 smoke](../../runs/smoke/20261109_230034_41b7fc_f411-nucleo/summary.json)。

## 证据

- [首批部分证明及原停止](../../runs/mpu-native-irq-idle/20261109-v1/stop.json)
- [后续固定适配范围](../../runs/mpu-native-irq-idle/20261109-v2/plan.json)
- [八份完整条件证明](../../runs/mpu-native-irq-idle/20261109-v2/result.json)
- [结构化地址检查](../../runs/mpu-native-irq-idle/20261109-v2/address-checks.json)
- [八份原始数据的离线重解释](../../runs/mpu-native-irq-idle/20261109-v2/replay-result.json)
- [本批封存](../../runs/mpu-native-irq-idle/20261109-v2/closeout.json)
