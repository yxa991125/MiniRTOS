# 八份当前原生 IRQ 镜像

## 构建与比较

2026-11-09，在[首份重建](MPU_NATIVE_IRQ_REFRESH_2026-11-09.md)之后，按独立计划完成其余七份正式构建，不重复首份。四种 `irq-basic-aligned`、`irq-basic-padded`、`irq-fp-aligned`、`irq-fp-padded` 均具备 Debug/Release 当前来源镜像及完整预检。

| 范围 | 每份非零大小函数 | 指令/地址/大小变化 | 实际加载区变化 | 展开数据 |
|---|---:|---:|---|---|
| 四份 Debug | 2539 | 0 | 各 9 字节，全部为已验证 panic Location 行号 +2 | `.debug_frame` 相同 |
| 四份 Release | 170 | 0 | 0 字节，加载段逐字节相同 | `.debug_frame` 相同 |

全部加载段的地址、大小和权限相同，`.data`、`.bss` 与向量表相同。每一份都独立读取其新旧 ELF、全部函数、所有加载段及实际 DWARF 类型；没有把首份的数量或结论外推给其余七份。Release 的整个 ELF 仍不相同，不能把非加载调试信息差异说成完整文件相同。

每个 Debug 变化对象均有实际 `core::panic::Location` 布局、文件胖指针及新旧源码语句证明；文件指针/长度/列号未变。当前 IRQ/MPU/现场检查器对各自新旧镜像的检查结果相同。新构建来源、命令、原始输出、ELF/map 和比较记录保留在各自正式目录。

## 范围

本批新增七次构建、零次 CPU/实机执行。没有修改生产代码、源刺激、观察器、预算、两份冻结 Goal 或旧证据。所有构建进程已正常结束；板卡未操作。

这提供了按精确机器代码、展开数据和已解释诊断元数据为当前镜像建立资源证明的依据，但尚未接受 PSP/MSP 证明转签。旧证明中的 ELF 身份不能只改字段；后续必须保留原条件证明及其真实版本依赖，并为每个新 ELF 交付明确的等价性依据和拒绝检查。当前检查器的旧 IRQ PSP 路径仍固定绑定旧记录，不覆盖该历史文件。

本批不关闭 N18、完整资源或整个 MPU 目标。下一步为八份镜像准备精确的当前 PSP/MSP 绑定及正式预检，再执行未完成的八项资源 HIL。

## 证据

- [首份封存](../../runs/mpu-native-irq-refresh/20261109-v1/closeout.json)
- [剩余七份计划](../../runs/mpu-native-irq-refresh/20261109-v2/plan.json)
- [剩余七份结果与各自比较入口](../../runs/mpu-native-irq-refresh/20261109-v2/result.json)
- [本批封存](../../runs/mpu-native-irq-refresh/20261109-v2/closeout.json)
