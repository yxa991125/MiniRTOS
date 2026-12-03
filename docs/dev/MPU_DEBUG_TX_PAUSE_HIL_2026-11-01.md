# Debug TX 暂停正式接线与实机失败复核

## 当前结论

正式 HIL 和 soak 已接入显式 `DebugTxPause`，保留原四 STAT/20 B、3 秒回复期限、10 秒断点等待和零重试。一次 F411 采集命中原生阻塞断点，但被观察器的旧 guard 全零假设拒绝；原失败已封存，没有改判或重试。普通 Release 已恢复，完整 Flash 回读及暖运行通过。

随后修正观察器：当前保留 guard 的候选必须采集事前两遍基准并比较保持性，不再假定全零。修正后的离线检查通过，尚未重新上板；Debug 背压、完整资源余量、冻结性能及 N 整项均未新增通过。

## 正式接线

`run_mpu_hil.ps1 -ReferenceBackpressureObservation -DebugTxPause` 仅接受当前普通 Debug D9A7E8AF，与旧 512 B 刺激互斥。首个原始四 STAT 突发完成后，soak 最多等待 5 秒的本轮 token；门控仅延后原第二个突发，不增加输入或额外写事务，发送后原 3 秒期限不续期。

采集事务在禁用 EXTI0 前独占写入 `debug-tx-pause.owned`，保存 token、原两个 enable bank 和 FPB 状态。外部清理即使丢失 Tcl 回复/日志尾部，仍可核对该记录，拒绝未知进程树、外来 IRQ/调试状态及错误 token。仅恢复 ISER0 bit6，回读通过后再 resume；恢复失败不授权继续执行。USART2、SysTick、优先级和 pending 不修改，旧 512 B 刺激仍拒绝。

## 实机经过

端点核对为本次独立 F411 的 ST-Link/VCP。烧录当前既有 Debug 镜像，完整 353848 B Flash 比对、正常启动及五命令 smoke 通过；建立新启动周期的基线，不复用之前烧录前的 Debug epoch。

| 项目 | 结果 |
| --- | --- |
| [新 Debug 基线](../../runs/soak/20261101_170254_12ce81/health_summary.json) | 61693 ms，364 完整 STAT，12 健康/12 采样，failure=null |
| [正式采集](../../runs/mpu-reference-backpressure-hil/20261101-170417-328479/result.json) | FAIL：`TX initialized guard bytes changed` |
| 原始 IRQ enable | `0x40/0x40 → 0x00/0x40 → 0x40/0x40`，仅 EXTI0 暂停后恢复 |
| 断点现场 | PC `0x08022DBC`，MSP `0x2001F798`，PSP `0x2001DD30`，SVC/basic，BASEPRI `0x10`，PRIMASK/FAULTMASK 均 0 |
| 两遍 TX guard | 各 8 字均为 `0x47554152`；原事务报告 `ok/restored-resumed`，内容判定随后拒绝 |
| 清理 | 负载因观察器错误停止，不是完成 60 秒；负载与观察进程均退出，无未知进程树 |
| [Release 恢复](../../runs/smoke/20261101_170525_9e7bef_f411-nucleo/summary.json) | CFFDF5D4，新启动及五命令通过，123460 B 完整 Flash 匹配 |
| [Release 暖运行](../../runs/smoke/20261101_170545_2796d6_f411-nucleo/summary.json) | 无复位/烧录，五命令通过 |

失败执行的实际源码、原始数据及端点/清理记录在修改观察器前已[单独封存](../../runs/mpu-debug-tx-pause-hil/20261101-v1/execution-seal.json)。所有后续修正与其分开，不把“命中断点”“清理成功”或基线通过代替正式背压验收。

## Guard 假设修正

旧 `reference_backpressure_event.decode` 要求 TX guard 的 8 字全为零，来自旧整 arena 清零实现。当前 `BootImage::initialize` 按冻结 N02 要求保留 guard，不为它定义初始数值。因此，非零本身不能作为“任务改坏 guard”的判据；本次也没有事前读取，不能仅靠两遍相同的停核值证明整个运行期保持性。

新观察只对绑定的 D9/CFF 候选，在发布刺激门控/等待断点之前读取固定 guard 两次，各 8 字；要求完整、相等且顺序正确。两遍停核现场须与基准一致。旧候选仍保留全零模型；当前候选缺少基准的旧 transcript 明确拒绝，不从事后值补造基准。

离线新增非零保持成功、基准后变化拒绝，以及缺失/重复/不一致/重排基准拒绝；两遍停核值即使彼此相同，只要不同于事前基准也不能通过。该记录只证明观察区间内保持，不宣称初始化或硬件隔离。

## 验证与下一步

- 接线前的[33 项原生检查](../../runs/reference-backpressure-tests/20261101-165635-390c8e/result.json)、[55 项串口压力检查](../../runs/app-pressure-tests/20261101-165645-7200dc/result.json)和[8 项正式门控/外部清理检查](../../runs/reference-tx-pause-tests/20261101-165817-f728a4/result.json)通过；包含断线、无日志尾部、恢复失败不 resume 及不增加写事务。
- Guard 修正后的[36 项原生/采集检查](../../runs/reference-backpressure-tests/20261101-171012-b7c994/result.json)和[8 项接线回归](../../runs/reference-tx-pause-tests/20261101-171022-772cc4/result.json)通过。它们是离线检查，不是新的物理背压结果。
- 下一批仅验证修正后的正式采集；因板已恢复 Release，需要建立新的 Debug 启动周期证据，不能沿用本次失败前的 epoch。保留原输入、截止和失败样本，不重跑未变化的内核 H/Q 或静态预算。

本轮没有修改生产 Rust、ELF、冻结 TODO/架构、容量或性能契约。最终[离线复核与封存](../../runs/mpu-tx-guard-baseline/20261101-v1/closeout.json)分别记录执行失败和后续工具修正，整体 Goal 保持未完成。
