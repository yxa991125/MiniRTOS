# 当前 RPC 提交压力

## 当前候选结果

2026-11-09，继[回复阶段压力](MPU_RPC_REPLY_PRESSURE_REFRESH_2026-11-09.md)后，完成独立的提交阶段压力。正式 QEMU 入口使用当前内核和真实 MPU，Debug/Release 各六选择器，共十二次新 CPU 执行全部通过，无自动重试。

原种子 4294967285、cycles=160000、每选择器 1000 恢复对、instruction 时钟和全部截止断言保持不变。使用已批准的单次 300 秒主机上限，不改变默认 60 秒或 F411 的 100 us / 100 us / 20 ms 门槛。

| 每个 profile 分别计数 | 实际值 |
|---|---:|
| 主请求提交记录 | 10000 |
| 主请求成功 / TimeoutNotSubmitted（状态 15） | 8000 / 2000 |
| 填充请求等待，另计 | 20000 |
| 内核 started / granted / timed_out | 30000 / 28000 / 2000 |
| 恢复对 / 跨旧轮次检查 | 6000 / 5994 |
| 陈旧回复拒绝 / 截止当天延迟裁决 | 42994 / 1000 |

四个有限/无限阻塞变体各 2000 条主记录，两种轮询/零超时变体各 1000 条；不宣称每个选择器都达到 10000。填充等待不混入主请求计数，两个 profile 也不相加签单个 profile。

每个恢复对均核对 pending、请求、邮箱和内核复制清空，三个屏障参与者保持精确 parked=26。失败预留仍消耗全局请求 ID，旧 ID 拒绝、满队列轮询/零超时、D 延迟、无限等待及其后恢复均保留原断言。状态 15 与提交后 `OutcomeUnknown`（17）不同，不能混为同一种超时。

## 复用与边界

旧提交压力早于共同 PendSV 修复，不能作为当前内核结果。当前完整 QEMU 的普通六选择器各 profile 只重放解析器，复用十二次既有 CPU 执行；193 项宿主输入保持匹配，未重复宿主执行。上述源码适用性及唯一旧 runner 版本绑定沿用已封存的回复批次，没有任意忽略源哈希变化。

普通/压力解析器四次共 80 项日志损坏拒绝和 8 项非法选择器拒绝。两个正式 QEMU 批次与四个解析器阶段均已正常终止，无未知进程树。源码快照、ELF、原始日志、参数和退出记录保留。生产、夹具、正式脚本和冻结 Goal 均未修改，本轮无设备操作。

本批不关闭 N22、性能或整个 MPU Goal。UART/队列每操作类既有 6000 条等待记录仍不足原 10000 门槛，需要补足压力工作量；其他分类压力和 F411 门槛仍独立验收，旧失败不抹去。

## 证据

- [固定批次与计数](../../runs/mpu-rpc-submit-pressure-refresh/20261109-v1/plan.json)
- [当前执行与原始 QEMU 目录](../../runs/mpu-rpc-submit-pressure-refresh/20261109-v1/result.json)
- [Debug 独立计数](../../runs/mpu-rpc-submit-pressure-refresh/20261109-v1/debug-accepted.json)
- [Release 独立计数](../../runs/mpu-rpc-submit-pressure-refresh/20261109-v1/release-accepted.json)
- [封存](../../runs/mpu-rpc-submit-pressure-refresh/20261109-v1/closeout.json)
