# Debug FP 镜像的 IRQ 父链既有检查复用

## 本批结论

2026-11-04，仅离线复用既有实际 ELF、完整调用图和已封存输入。没有修改生产源码、冻结 Goal、资源容量、计时端点或阈值；没有构建、CPU 仿真、烧录或访问板卡。

承接 [上一批 MSP 分项记录](MPU_NATIVE_FP_MSP_2026-11-04.md)及封存 SHA-256 `295C9BB34CCB1939951BC65EDE62B5104CBEA377B19BE0638B27102B632D8DC0`。重新校验其 640 个输入；当前 Debug 混合镜像身份仍为 `0B4EEAB6F1CB3D6C93930E4FEBFD45CCE9BD5FC5B083AA09A6E30CFDDFD5D61A`。

| 已闭合普通 C 父链 | 保守上界 / B |
|---|---:|
| EXTI0 | 2252 |
| 生产 SysTick | 2172 |
| USART2 | 596 |
| 首次启动校验 | 428 |
| 故障包装器 | 1396 |
| 故障处理 | 1364 |

表内数值不包含上层启动驻留、异常入口汇编、硬件基本 / 扩展帧、对齐填充及 IRQ 嵌套。故障处理已经包含在其包装器中，不能相加。生产 SysTick 不含测试包装器；后者实际调用浮点噪声代码，并有终态格式化输出。

## 实际复用与控制

- 第一组复用 UART `attempt`、`deliver`、`WaitTable::finish` 三个既有完整表分支检查，重新验证当前函数的栈深度和全部调用边，完整调用数分别为 20、10、18。只改检查输入中的固件 crate 身份，不改 CFG 算法或跳过未知边。[结果](../../runs/mpu-native-fp-msp/20261104-v2/debug-three-table-replay.json)
- 新暴露的 `deliver` 闭包、`atomic_load` 与 `atomic_compare_exchange` 复用已支持的布局；随后 EXTI0 普通 C 链闭合。[结果](../../runs/mpu-native-fp-msp/20261104-v2/debug-exti-result.json)
- 生产 SysTick 还依赖另一实例化的 204 B `atomic_store`。沿用已检查的表位置 52、栈槽 12、R2 Ordering 参数及全部五个枚举分支，补齐该实例后闭合。[结果](../../runs/mpu-native-fp-msp/20261104-v2/debug-tick-result.json)
- 七个具体函数各执行保存前缀改变、表目标跳入数据、增加未知边三个离线反例，合计 **21 个拒绝检查通过**。这些不是新增 CPU 故障样本。
- Outcome / Completion 按当前 ELF 的 DWARF 校验；Completion 为 24 B，outcome 字段偏移 20，四个枚举值完整。Ordering 沿用当前 ELF 的五值定义。假设仍为合法 Rust 枚举 / ABI、私有栈及可信代码正确性，不宣称任意程序控制流完整性。
- 已闭合普通 C 链按完整代码 / 数据映射扫描，未发现浮点或协处理器指令；不将这个结论扩展到含实际浮点指令的测试包装器。

## 停止与路线复核

直接复用曾因 reader 缺少 `profile`、适配哈希函数大小写不同而停止。连续接口问题后先核对完整 reader API，并使用旧检查器原有的哈希函数，再执行固定路径；[接口前置检查](../../runs/mpu-native-fp-msp/20261104-v2/retained-interface-preflight.json)通过。初始命令目录未创建、同名模块导入以及提取函数环境缺少 ROOT 的启动问题也保留说明；它们不是 CPU / 内核故障证据。

正式失败命令日志、停止回执及后续成功回执分别保留，没有覆盖或重分类。`complete_exti_first_stop.py` 是首次停止源码的逐字节快照；封存时按原调用记录核验，不把修改后的脚本冒充原版本。没有借这些接口问题扩展通用审计工具。

## 下一缺口

[后续前沿](../../runs/mpu-native-fp-msp/20261104-v2/next-frontier-after-tick.json)保留当前实际未闭合处：

- SVC 普通链：`dispatch_versioned` 闭包、`Request::decode`、服务 `Operation::kind`、ABI `Operation::permission` 四处表分支。
- 首次启动链仍有启动移交、掩码写入及另一原子操作实例；main 的构造 / 格式化链也未闭合。
- SysTick 测试包装器仍有两处未闭合函数与一个未登记原始函数体；不能用生产 SysTick 的 2172 B 替代包装器。
- 基本 / 扩展硬件帧、IRQ 嵌套、启动父栈组合、其他 IRQ 专用 ELF 及动态水位仍需各自证据。

下一批优先按现有完整检查处理这四处 SVC 前沿，再组合全生命周期预算；不能仅将本表相加签 8192 B MSP 预算。完整资源、性能、watchdog、长稳、N18 与整个 Goal 均未据本批关闭，既有 FAIL 保持。封存见 [本批清单](../../runs/mpu-native-fp-msp/20261104-v2/closeout.json)。
