# Debug FP 镜像的 SVC 与启动父链资源分项

## 结论与边界

2026-11-04，承接 [上一批 IRQ 表分支复用](MPU_NATIVE_FP_MSP_TABLE_REPLAY_2026-11-04.md)。校验上一批封存 SHA-256 `3E51A164D68CD646A080A73CE038099A3E41DC4B6EA8CE4FF2C0B7FD4E41CACB` 及其 690 个输入后，仅对同一实际 Debug ELF 复用既有完整 CFG / SP 检查。

镜像仍为 `0B4EEAB6F1CB3D6C93930E4FEBFD45CCE9BD5FC5B083AA09A6E30CFDDFD5D61A`。没有修改生产源码或冻结 Goal，没有构建、QEMU、烧录或访问板卡，没有改变容量、计时端点或阈值。

| 新闭合路径 | 普通软件栈上界 / B | 不包含 |
|---|---:|---|
| `__cortexos_syscall` 完整普通 C 调用链 | 4536 | 异常入口汇编、硬件异常帧、嵌套异常 |
| `__fp_trusted_start` 启动 Thread 软件调用链 | 1168 | main 父栈、之前的 FP 种子入口、首次 SVC 的硬件 / Handler 驻留 |

这不是 8192 B MSP 全生命周期预算通过，也不是实际水位或微秒性能。普通调用链不把异常转移当成普通 C 调用累加；首次 SVC 的实际硬件压栈和 MSP 重置前后阶段仍需另外组合。

## SVC 四处绑定及新暴露路径

- [四处复用结果](../../runs/mpu-native-fp-msp/20261104-v3/svc-result.json)：`dispatch_versioned` 闭包、`Request::decode`、ABI `Operation::permission` 和服务 `Operation::kind`。当前帧分别为 992、880、16、16 B，所有有效表索引均保留；没有复制旧镜像的根调用链总值。
- [类型及索引前置记录](../../runs/mpu-native-fp-msp/20261104-v3/preflight.json)：按当前 DWARF 检查 24 B Request、全部 30 个变体、Result 错误 niche 30、ABI Operation 的 1–29/240，以及服务 Operation 的 0–26。ABI 加 16 并截断的稀疏索引为 0、17–45，不能缩成连续 30 项。
- 核对旧源码快照哈希与原构建清单，确认 Operation 定义、Request 定义/解析、`dispatch_versioned` 的指定源文本区间未变；服务策略文件整体哈希未变。ABI 文件其他错误码和 RPC 编码的改动不据此宣称等价，全部当前可达 callee 仍按当前机器码计算。
- Request 私有副本/标签重载的索引指令逐字节匹配。其前方错误专用块已按实际分支验证：跳至完整恢复栈的公共 epilogue，不能回到表分派。该错误块的当前调用仍包含在完整 CFG 与资源计算中，并未因缩短索引绑定区间而删除。
- 四处表分支补全后，又暴露出 `native_wait_error` 与 RPC `rpc_error`；两者沿用已有 5/6 变体检查。[完整 SVC 结果](../../runs/mpu-native-fp-msp/20261104-v3/svc-completed-result.json)已无普通调用链缺口。

## 启动父链

- [原子操作结果](../../runs/mpu-native-fp-msp/20261104-v3/startup-atomic-result.json)：一个 1230 B 的 `atomic_compare_exchange` 实例，局部帧 136 B。仅增加其实际表数据偏移 76、栈槽 44、R3 Ordering 五值布局；CFG 算法不变。
- [父链结果](../../runs/mpu-native-fp-msp/20261104-v3/startup-parent-result.json)：复用原 `set_mask` 和 `start_prepared` 终止入口检查，只重绑定实际地址、固件 crate 身份及固定布局数据。保留 BASEPRI 指令、DSB/ISB、全部调用与 SP 写入检查；实际 `__start_first_task` 为 SVC 0 后自循环，无普通 ABI 返回、无软件 SP 写入。
- 两条完整普通链按当前代码/数据映射扫描，未发现浮点或协处理器指令。该结论不覆盖实际执行浮点指令的种子入口和 IRQ 噪声汇编。

## 控制与证据

本批 9 个具体函数的检查含 **35 个拒绝控制**。此外 [证据检查器](../../runs/mpu-native-fp-msp/20261104-v3/evidence-checks.json)的 **3 个测试方法通过，12 个拒绝控制通过**：缺失/重复函数、缩短普通或稀疏索引、漏掉错误变体、缺失扫描函数、伪造栈总值、错误 ELF、错误代码摘要及冒充完整预算均被拒绝。

实际根总值从当前完整调用边及调用前驻留量重新计算，并与回执核对。原始命令、stdout/stderr、工具输入和退出记录均位于本批目录；这批五个有界宿主阶段成功，不能将其称为新增 CPU / F411 样本。所有历史 FAIL 继续保留。

## 剩余工作

完整资源预算还缺 main 的构造/格式化链、零长度符号对应的实际汇编函数体、SysTick 测试包装器，以及基本/扩展硬件帧、启动父栈和 IRQ 嵌套的全阶段组合。其他 IRQ 专用镜像必须按各自 ELF 处理，不能转签本镜像数值。

当前没有新增 N 关闭；动态栈水位、完整性能、watchdog、长稳与整个 MPU Goal 均未据本批验收。新增屏蔽区间的微秒成本不能由栈上界推算，既有性能 FAIL 不改判。封存见 [本批清单](../../runs/mpu-native-fp-msp/20261104-v3/closeout.json)。
