# 当前 Debug MSP 与背压停止记录

日期：2026-11-01。本轮取得当前 Debug 的正常负载 MSP 证据，但背压采集失败，按原停止条件没有继续恢复 Release。原始失败保留，后续只修正并验证所属调试状态清理，未重试测量。

## 已取得的 Debug 证据

镜像为普通 Debug `41B5901CAFD5737F60537A56B09491F10274E5478DBA034E71F692F9B17B59D2`。离线核对既有来源、预算和原生触发点后，重新核对唯一 ST-Link/COM6，正式烧录并逐字节回读 353724 B Flash load，独立复位、完整启动横幅和五命令通过。未将烧录前的旧 Debug 负载用作新周期证据。

| 项目 | 实际结果 |
| --- | --- |
| 新周期首负载 | 62112 ms，364 条完整 STAT，健康/采样各 11 |
| 正式资源 HIL 负载 | 62132 ms，364 条完整 STAT，健康/采样各 11 |
| 两次完整负载 | 零错误、重试、丢行或告警；Idle 剩余 88 words，原 64-word 线不变 |
| MSP 缓存 / 原始扫描 | 6620 / 6620 B，两遍暂停读取一致 |
| 条件界 / 容量 | 7824 / 8192 B，不自动接受余量 |
| 年龄 / 负载关联 | 1 / 3182 tick，满足原限制 |

资源观察后 freeze 已撤销，CPU 恢复运行。该结果属于普通基本现场、既定 IRQ/空定时器支持条件；不是所有异常峰值或完整资源验收。

## 背压失败与清理

新返回点 `0x08022DBC` 的硬件断点已登记，但原 10 秒等待内未命中。HIL 原日志为 `timed out while waiting for target halted`；当时 CPU 未停止，清理脚本却无条件调用 `resume`，OpenOCD 因 `target not halted` 拒绝，后续所属清理同样失败。最终原回执错误为 `stage failed: failure-cleanup`，不能把这个次级错误当作唯一失败原因。

原负载随后被所属进程管理停止，未完成 60 秒，不能记 PASS。保留了 17 个完整四 STAT 突发及 71 条完整 STAT，采样 `tx_pending` 最大为 0，RX 错误与栈告警均为 0。这仅支持下一步检查 Debug 下的背压刺激前提，不能证明整个区间从未阻塞、触发点运行正确或 OS 存在缺陷。

本轮只修正清理：依据 DHCSR 决定是否需要 `resume`，最终仍验证 CPU 已运行；所属清理拒绝不属于原零值/0x1800 的 freeze。宿主 Tcl 目标同步改为拒绝对运行 CPU 重复 resume。双 profile 的 23 组离线检查通过，覆盖原事务/清理/拒绝以及等待超时、已运行 CPU 和外来 freeze。

离线通过后，使用原 Backend 的所属清理方法，在新目录绑定失败计划/原始日志并重新核对端点，完成一次清理；没有重新采集、停核、烧录或复位。清理回读确认 comparator 清零、原 FPB enable/freeze 恢复、CPU 运行。随后无复位基础五命令诊断通过，**板上保留普通 Debug，不是 Release**。此诊断不代替 FullHealth、背压或资源验收。

## 后续与边界

下一步先检查 Debug 的 UART 写入/阻塞路径及原四 STAT 刺激是否产生可捕获背压，再决定独立新批次的刺激和观测方式，不延长原截止或把失败重复刷到通过。当前 Debug 背压、整体资源余量、冻结性能与最终 N/K 签收保持开放。

没有修改 Rust、固件、栈/arena、告警线或 `100 us / 100 us / 20 ms`；两份冻结文档保持原哈希。生产消费源码的 365 个 pin 未变，未重跑 Rust 宿主、完整 QEMU、兼容构建或性能。新增运行编排复用既有正式入口；本轮来源变化仅在清理脚本及测试，原失败消费版本已单独保留，不追溯重写旧记录。未新增 N 整项关闭。

## 证据入口

- [新 Debug 批次及停止回执](../../runs/mpu-current-debug-resource/20261101-v1/result.json)
- [成功 MSP 观察](../../runs/mpu-reference-resource-hil/20261101-084257-ac0920/resource-observation.json)
- [原背压失败](../../runs/mpu-reference-backpressure-hil/20261101-084446-aee9e6/result.json)与[原始回复](../../runs/mpu-reference-backpressure-hil/20261101-084446-aee9e6/capture-response.bin)
- [新清理及基础诊断回执](../../runs/mpu-debug-backpressure-cleanup/20261101-v1/result.json)与[基础诊断](../../runs/smoke/20261101_085216_192780_f411-nucleo/summary.json)
- [23 组离线结果](../../runs/reference-backpressure-hil-tests/20261101-084933-47d4bc/result.json)
- [封存、版本映射及重放](../../runs/mpu-debug-backpressure-cleanup/20261101-v1/)
