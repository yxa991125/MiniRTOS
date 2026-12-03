# 当前 Debug 受控背压资源实机样本

## 结论

当前普通 Debug D9A7E8AF 已通过一次正式 F411 受控 TX 暂不可用采集，并完成关联的原 60 秒四 STAT 负载。事前 guard 基准、两遍停核现场、真实 TxReady 票据/保存帧、空间不足及 IRQ 恢复均满足采集协议。该样本补充冻结 K11.4/资源检查的有限实机证据，不是默认无注入背压、完整资源余量或性能验收，N 项不新增关闭。

此前[缺少事前 guard 基准的失败](MPU_DEBUG_TX_PAUSE_HIL_2026-11-01.md)保持 FAIL。本批没有修改生产源码、固件、容量、截止或冻结 Goal；36 项原生、55 项串口压力及 8 项接线检查仅按当前输入哈希复核复用，未重复执行。

## 执行与现场

重新核对唯一 F411 探针和 COM6 父关系后，烧录既有 Debug 镜像；353848 B Flash 比对、正常启动及五命令 smoke 通过。新启动周期基线完成 62096 ms、364 条完整 STAT、12 条周期健康及 12 条采样，failure=null。没有用前一批烧录前的运行记录替代新 epoch。

正式入口仍为 `ReferenceBackpressureObservation -DebugTxPause`。首个完成突发后，本轮 token 只释放原第二个四 STAT/20 B 突发，无额外串口写入或队列预填。该突发 start/deadline/completed 为 2008/5008/2929 ms，原 3 秒期限保持；没有重放。

| 现场 | 实际值与依据 |
| --- | --- |
| 原生断点 | UART block-return `0x08022DBC` |
| 等待 | pid3，TxReady，票据 12036，tick 149637，deadline 149657，剩余 20 tick |
| TX 空间 | 请求 201 B，已占用 899/1024 B，剩余 125 B，确实不足；不要求环全满才判背压 |
| 保存现场 | frame `0x2001DD30`，保存 PC `0x080207CA`；两遍固定 RAM/寄存器一致，原 PendSV/基本帧判据满足 |
| Guard | 事前两遍及停核两遍均为 8 字 `0x47554152`，只证明观察区间保持，不在本批重签初始化/隔离 |
| IRQ enable | `0x40/0x40 → 0x00/0x40 → 0x40/0x40`；仅 EXTI0 暂停，RX 保留，恢复先于 resume |
| TX PSP 水位 | 1584 B；已有条件静态界 1688 B，可用容量 2016 B |
| MSP 水位 | 6620 B；瞬时 SP 占用 2152 B，已有条件静态界 7824 B，容量 8192 B |

根级 `hardware_verified=true` 来自正式传输、镜像、所有权、原始现场与完成负载的关联。解码器内部 guard/availability 子记录仍保留 `hardware_verified=false` 的纯解码身份；不能将纯内容重放当成新的设备验收。

## 关联负载与恢复

正式关联负载完成 61853 ms、88 组突发、352 条完整 STAT，11 条周期健康及 11 条采样。命令全部通过，错误/故障/重试、UART 溢出/错误、损坏行、命令丢弃及失活计数为零，健康与正常 watchdog 持续推进。

STAT 采样的命令队列峰值为 3、TX pending 峰值为 481 B；独立停核瞬间的环占用为 899 B，两者不属于同一采样时刻。诊断丢弃增量为零，不能据此声明队列已满、日志饱和、完整公平矩阵或所有压力类别通过。

所属负载进程正常退出；OpenOCD 在采集结束后由所属管理器终止，记录退出码 1、`owned_process_stopped=true`，不是固件失败。断点、FPB enable、debug freeze、IRQ 和 CPU 状态已恢复，无未知进程树。

随后单独恢复普通 Release CFFDF5D4：新启动/五命令、123460 B 完整 Flash 比对，以及无烧录/无复位的暖运行五命令通过。最终板上不是 Debug 或专用故障固件。

## 证据与剩余范围

- [正式采集结果](../../runs/mpu-reference-backpressure-hil/20261101-171830-6c750a/result.json)、[现场及关联负载](../../runs/mpu-reference-backpressure-hil/20261101-171830-6c750a/backpressure-observation.json)。
- [独立批次与新基线索引](../../runs/mpu-debug-tx-pause-hil/20261101-v2/result.json)、[Release 完整 Flash](../../runs/mpu-debug-tx-pause-hil/20261101-v2/restore/flash-comparison.json)。
- [Release 新启动](../../runs/smoke/20261101_172046_d9e50e_f411-nucleo/summary.json)、[Release 暖运行](../../runs/smoke/20261101_172108_f80719_f411-nucleo/summary.json)。
- [原始内容重放及封存](../../runs/mpu-debug-tx-pause-hil/20261101-v2/closeout.json)保存实际源码/固件/配置/日志哈希，并复核冻结文件不变。

此样本明确包含 IRQ 可用性注入和调试器停核，不能用于微秒性能或将 Idle 原超限改判为通过。水位是本次运行的观测下界，不是最坏峰值或自动接受余量。永久 TXE 不就绪、完整输出公平/日志压力、当前最终候选 Release 一小时长稳、整体资源及冻结性能仍按原条目验收，不追加新的 Goal 条件。
