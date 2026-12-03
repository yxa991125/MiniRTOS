# 原生 IRQ 矩阵来源审查与首份重建

## 本批结论

剩余八项原生 IRQ 资源 HIL 尚未执行；既有四种 IRQ × 两 profile 的镜像仍保留，但均不能通过当前正式镜像预检。每份有三项夹具来源不同：共享 `fp_fixture.S`、context probe 的 `build.rs` 和 `src/main.rs`。旧四份静态证明另有检查器版本差异，不是发现了新的内核缺陷。

源码差异分别受 `CORTEXOS_FP_IDLE_WINDOW`、`case.0 == 1` 和 `context_trusted_mixed` 限制，针对 FP/Idle 夹具；这只是检查方向，不能代替实际 IRQ 二进制验证。本批按事前计划只重建一份 Debug `irq-basic-aligned`，不烧录、不复位、不执行 QEMU 或重复已完成的两份 FP/Idle 实机。

## 首份实际结果

- 正式构建成功，当前完整镜像预检通过，全部记录来源与当前一致。
- 原 ELF：`21690835B1C3EC51CF93F5E0A84945434EAB81E3BB9FA2E42B98B92BE3BB39FB`。
- 新 ELF：`4D4A6186A97234C14BD59366D3C4D6497E2E69D4F30B4900284CE6D9B6E040FA`。
- 2539 个非零大小函数的名称、地址、大小和指令哈希逐一相同；当前 IRQ/MPU/现场检查器对两个 ELF 的检查结果也相同。
- 所有加载段的地址、容量和权限相同；完整 ELF 与加载段字节不相同，不能写成“镜像相同”。
- 加载区仅 9 个字节变化，全部位于 16 字节 `core::panic::Location` 对象的 `line` 字段。实际 DWARF 明确给出字段偏移，文件名通过 `NonNull<str>::pointer` 的实际胖指针布局验证；文件指针、长度、列号及 Windows 标签 `src\main.rs` 原样保留。
- 这九个行号均增加 2，逐项对应归档旧源码与当前源码中的同一条语句，没有未解释的加载字节差异。
- `.debug_frame`、`.data`、`.bss` 和向量表原样相同；两个 ELF 均没有 `.eh_frame`/`.ARM.exidx`/`.ARM.extab`，不将缺席写成已比较的非空数据。

这支持为该精确镜像重新绑定原条件静态分析的路线，但本批尚未接受资源证明转签，也未执行新镜像的 CPU 或实机验收。函数相同不自动等于全部数据相同，更不等于其余七项已经通过。

## 保留与边界

原八份镜像、四份静态证明、失败与原始日志均保留。旧证明的四个变化来源仍能逐项解析到已有 `before/` 字节版本；旧正式入口使用原显式历史绑定。哈希不忽略，旧路径内容不改写。

两次诊断辅助脚本停止也保留：先纠正实际 `NonNull<str>` DWARF 包装，再纠正 Windows 文件名分隔符。均未触发新的构建、CPU 或设备动作，未通过跳过布局检查解决。

生产代码、正式观察器、预算与两份冻结 Goal 未改。板上最后已知状态仍是上一批恢复的普通保护 APP，本批不重新认证该运行状态。

## 后续顺序

1. 对其余七份执行当前来源构建和逐镜像比较，不外推本次结论。
2. 为新 ELF 交付对应的 PSP/MSP 记录与来源绑定；旧 IRQ PSP 入口固定指向旧哈希记录，不能覆盖旧 JSON 或只改新清单的 ELF 哈希冒充证明。
3. 仅在当前候选完整预检、精确资源证明和原拒绝检查就绪后，执行八项正式 HIL，首错停止，结束恢复普通 APP。

以上是落实原矩阵的工程步骤，不新增 Goal 条件。本批不关闭 N18、完整资源或整个目标。

## 证据

- [八项适用性清单](../../runs/mpu-native-irq-applicability/20261109-v1/applicability.json)
- [单份事前计划](../../runs/mpu-native-irq-refresh/20261109-v1/plan.json)
- [正式构建结果](../../runs/mpu-native-irq-refresh/20261109-v1/build-result.json)
- [函数与加载段比较](../../runs/mpu-native-irq-refresh/20261109-v1/binary-comparison.json)
- [全部加载差异与展开数据](../../runs/mpu-native-irq-refresh/20261109-v1/load-differences.json)
- [类型与行号证据](../../runs/mpu-native-irq-refresh/20261109-v1/panic-location-witnesses.json)
- [本批封存](../../runs/mpu-native-irq-refresh/20261109-v1/closeout.json)
