# Debug FP main 与 SysTick 包装器普通调用链

## 结果与范围

2026-11-04，承接 [SVC 与启动父链分项](MPU_NATIVE_FP_MSP_SVC_STARTUP_2026-11-04.md)。本批只处理同一实际 Debug 混合 FP 镜像，SHA-256 为 `0B4EEAB6F1CB3D6C93930E4FEBFD45CCE9BD5FC5B083AA09A6E30CFDDFD5D61A`；前批封存清单及其 738 个输入重新核对。

| 已闭合的普通软件调用链 | 保守上界 / B | 可达函数数 |
|---|---:|---:|
| `cortexos_context_probe::__cortex_m_rt_main` | 6560 | 1286 |
| `__wrap_SysTick`，含生产 tick、测试观察和终态输出 | 2308 | 632 |
| `__fp_seed_and_start`，包括尾调用的可信启动链 | 1168 | 见前批启动链及本批尾调用绑定 |
| `__fp_irq_noise` 自身的软件栈增量 | 0 | 实际 14 B 汇编函数体 |

main 原有六处普通调用链缺口及一个缺失函数体、包装器原有两处缺口及一个缺失函数体均已补齐。上述数值按当前完整普通调用边和调用前驻留量计算，不沿用旧镜像总值。

**这仍不是 8192 B MSP 全生命周期验收。** 硬件基本/扩展异常帧、对齐填充、Reset 调用父栈、首次 SVC 重置 MSP 前后及实际可抢占阶段仍须分别组合，不能把本表或前批 IRQ 根简单相加。也不能将 `8192 - 6560` 当成已经接受的栈余量。

本批没有生产修改、构建、QEMU 或 F411 操作，没有改变冻结文件、容量、计时端点或阈值。没有新增 N 关闭。

## 具体依据

- [初始化结果](../../runs/mpu-native-fp-msp/20261104-v4/initializer-result.json)：复用已有 ResetReason、DMA 配置、停止位及 `backward_unchecked` 检查。前三项按当前 DWARF 验证一字节枚举及全部 8/4/4 个变体，核对完整原生索引前缀后，再执行既有完整 CFG/SP 检查；局部帧分别为 24/144/72 B。终末 UDF 路径保留预条件调用与硬件陷阱记录，局部帧 48 B；硬件陷阱成本不混入普通链。
- [汇编结果](../../runs/mpu-native-fp-msp/20261104-v4/assembly-result.json)：不把零长度符号当成零成本。实际核对 16/14 B 函数体、Thumb/data 映射、全部 SP 写入、FP 寄存器组、只读 literal、FPSCR 和完整 boot bank。两者自身均无软件 SP 写入；seed 的尾调用仍计入可信启动链 1168 B。FP 激活对硬件压栈的影响未据此豁免。
- main 和包装器的已登记直接 BL、调用前驻留 2320/136 B 均核对，原始其他调用及异常不删。只有与这两个真实汇编函数体对应的 `unresolved_entry` 被解除。
- [格式化结果](../../runs/mpu-native-fp-msp/20261104-v4/formatter-result.json)：实际 FaultWriter 为 4 B、对齐 4 B，不套用零大小 EmergencyWriter。核对只读 vtable 三个方法槽、具体 `SpecWriteFmt` 转发、三个原生 Argument 构造调用及固定两个可信源码生产者；u32/usize 使用同一实际 Display 回调。完整根内唯一到 `fmt::write` 的调用来自这个具体特化，不给整个 ELF 或其他 writer 赋予相同域。
- 复用已有显式回调 CFG 检查，完整检查当前 `fmt::write` 366 B、`write_prefix` 70 B 和 `pad_integral` 614 B。614 B 版本不冒充旧 488 B 版本：按当前完整函数体、四项 alignment 表及 UBFX 的 0–3 索引分别核对；恢复全部十条调用边，不只检查默认格式的短路径。保留前缀 R8 保存/恢复四处实际 SP writeback。

这些依据依赖正常 Rust 枚举/引用/格式参数 ABI、私有栈及可信代码正确性，不声称任意可信内存破坏下的控制流完整性。

## 检查与保留的停止

[路径清单](../../runs/mpu-native-fp-msp/20261104-v4/inventory.json)采用现有 `stack_audit.py` 的 section 级映射区间，允许函数继承前方 Thumb 映射，但不把 literal 解码为指令；缺段、重叠、歧义和 ARM 映射仍拒绝。没有扩展通用分析算法。

本批通过 7 项映射拒绝、26 项函数拒绝，以及证据检查器的 2 个测试方法和 12 项拒绝控制。缺失/重复节点、缩短枚举、错 ELF、漏 seed 子链、错误汇编摘要、错 writer/回调域、伪造根上界、冒充完整生命周期及 CPU 新执行均被拒绝。这些不是新增 CPU 故障实验。

原始停止及其源码、命令、stdout/stderr 均保留：

- 初版清单误要求每个函数各自有 `$t`，未考虑继承；后续只提取既有 section 映射算法。
- 初始化负向控制将调用目标变为不存在函数时，旧检查器发生 KeyError；后续先显式拒绝不存在的目标，原检查不放宽。
- 初版证据负向控制错误地按数组首项取 typed 合同；实际首项为保留的旧合同。后续按 `typed_index` 字段选择，原失败回执不覆盖，验证条件和数值不变。

以上均为离线观察/检查器问题，不重分类成产品 CPU FAIL 或 PASS。见 [本批封存清单](../../runs/mpu-native-fp-msp/20261104-v4/closeout.json)。

## 下一步

当前 main、SVC、启动父链、生产 IRQ 与测试 SysTick 包装器的普通链已有分项依据；下一步应按真实启动/中断使能及优先级阶段合成当前混合 FP 镜像的完整 MSP，而不是继续扩展格式化或通用分析器。其他 IRQ 专用 ELF 必须按各自实际函数体处理，不自动转签本表。

动态水位、新增屏蔽成本、完整性能、watchdog、压力、长稳、N18 和整个 MPU Goal 均未据本批通过；既有 FAIL 及实机候选恢复记录保持原样。
