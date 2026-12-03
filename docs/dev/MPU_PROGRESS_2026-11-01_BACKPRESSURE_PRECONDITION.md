# 背压前提复核与普通 Release 恢复

日期：2026-11-01。本轮没有重测 Debug 背压、改动生产代码或修改冻结手册，只比较已有数据、复核源码条件，并单独恢复普通 Release。

## 冻结要求与夹具前提

手册 K11.1/K11.4 要求 UART 暂时或永久不可用时有界等待、记录不丢失/交织、恢复后完整输出，并保留 2 KiB TX 栈。N22 的性能门槛明确针对 F411 release/115200 baud；K 记录仍需区分 profile 和环境。本次不据此豁免 Debug 或将任何未测项记 PASS。

“发四条 STAT 后，某个原生断点必须在 10 秒内命中”是当前夹具选取的前提与停止条件，不是业务协议保证。未观察到目标路径必须保留失败，但不能直接推断内核调度、等待或内存保护有故障，也不应把反复刷到命中增加为新的交付条件。

实际生产路径为：`ServiceTx::submit` 使用 `uart_write(..., Wait::Poll)`；只有 `WouldBlock` 才使 `TxState::step` 返回 Pending，TX worker 才调用 `wait_space`。UART `begin` 会再次尝试条件；若 IRQ 已腾出空间，立即成功返回，仍不会到 `block_current` 后的采集点。需要真实尚未满足的等待条件，单纯“调用过等待接口”不够。

依据：`src/output_services.rs:62`、`src/output.rs:197`、`src/tx_worker.rs:87`、`src/tx_worker_services.rs:50`、`src/task/uart_runtime.rs:186/289/321`。当前参考协议也没有 HELP 命令，不能凭印象引入新命令充当刺激。

## 已有原始记录对照

| 样本 | 完整 STAT / 完整四条突发 | 采样 TX pending 最大值 | 采样 TX 状态 |
| --- | --- | --- | --- |
| 当前 Release 背压成功样本 | 516 / 129 | 1019 B | Blocked、Ready |
| 当前 Debug 新周期基线 | 364 / 91 | 0 | Ready |
| 当前 Debug MSP 负载 | 364 / 91 | 0 | Ready |
| 当前 Debug 未命中部分记录 | 71 / 17 | 0 | Ready |

Release 另有两遍一致的实际 TxReady pending 现场；后三份 Debug 数据没有这个证据。它们与“该 Debug 负载未形成可捕获背压”的解释相容，但采样零值不是连续区间无阻塞证明，不能据此确定生产速率、断点有效性或未命中根因。部分记录不能与完整负载合并成一次 PASS。

下一步若补 Debug 背压，先选择能证明刺激已发生的既有服务或明确标识的专用刺激，并在执行前固定负载、预期和停止条件；不能添加未经批准的生产命令、降低波特率掩盖问题、延长旧截止或改判旧样本。原 Debug 项保持未验收，不通过缩小 profile 范围解决。

## 单独恢复结果

确认前次所属清理已完成后，重新核对唯一 ST-Link/COM6 与当前来源、工具和预算，使用正式 `run_app_smoke.ps1 -Flash -ResetBeforeCapture -RequireBootBanner` 恢复普通 Release。完整启动横幅及五命令通过；随后 123492 B Flash load 全部匹配，再执行无烧录/无复位暖运行五命令，通过。

板上当前为普通 Release `9214A18D20A5069E4D4A4BF1D5D8727FED56736F0692D580C7A581B6EB282D0C`。通用后端的 `new-epoch-required` 仍只是回读阶段标签，实际收尾状态由之后的暖运行回执确认。本次恢复不是新一小时、Debug 背压、完整资源或性能验收。

两份冻结文档及生产消费源码的 365 个 pin 未变；前次失败/成功 MSP/所属清理产物保持原字节。没有重跑 Rust 宿主、QEMU、兼容构建或微秒测量，也未新增 N 整项关闭。资源余量、冻结性能与最终签收继续开放。

## 证据入口

- [负载对照及输入哈希](../../runs/mpu-backpressure-precondition/20261101-v1/analysis.json)
- [恢复回执](../../runs/mpu-backpressure-precondition/20261101-v1/result.json)与[Flash 对照](../../runs/mpu-backpressure-precondition/20261101-v1/hardware/flash-comparison.json)
- [独立启动](../../runs/smoke/20261101_090050_c2d0f5_f411-nucleo/summary.json)与[暖运行](../../runs/smoke/20261101_090110_eaa06e_f411-nucleo/summary.json)
- [原 Debug 停止与清理记录](MPU_PROGRESS_2026-11-01_CURRENT_DEBUG_RESOURCE.md)
