# 当前候选队列与日志完成压力回归

## 结果

2026-11-09，使用正式 `run_qemu_mpu.ps1 -Case queue-wrap -QueuePressure -ClockMode instruction -TimeoutSeconds 120` 完成 Debug/Release 回归，两个 profile 各 12 个 selector，合计 24 次真实 MPU QEMU CPU 执行通过。未修改固件、刺激、截止断言或预算，未访问 F411。

| 每 profile 的实际数量 | Debug | Release |
|---|---:|---:|
| 等待完成 | 24000 | 24000 |
| 授权 | 16000 | 16000 |
| 超时 | 8000 | 8000 |
| 清空检查点 | 12000 | 12000 |
| send/packet/raw/log 各类完成 | 各 6000 | 各 6000 |
| 解析器篡改拒绝 | 24 | 24 |
| 非法 selector 拒绝 | 2 | 2 |

每个 selector 保持种子 `4294967280`、1000 对/2000 阶段、原真实 SysTick 和 tick 回绕。原检查器核对 D-1/D/D+1、D 时延后扫描、晚恢复、重复和旧 ticket、载荷及副作用、计数与资源清空；独立重计全部完成状态与每类统计。每次 CPU 输出都有最终汇总和 PASS，不使用部分进度代替完成。

两个新结果各自的 208 项来源及快照、实际 ELF 和原始日志均已核对。新解析检查在各自真实输出上拒绝缺失/重复阶段、错误截止、残留副本、伪造计数及旧身份等篡改。指令时钟仍是功能模型，不换算 F411 微秒。

## 范围与未完成项

此前信号压力的 6968/10000 不完整结果保持，未重试；本批没有改变 120 秒执行预算。队列/日志的确定性前置来自已封存且输入未变的默认 MPU QEMU 双 profile，不重新执行它们或宿主套件。

本批每类只有 6000 次，不能作为每类一万次的独立证据，也不将跨 profile 相加冒充单 profile 数量。其他压力族、资源、实机与性能验收仍独立；未新增 N 关闭，不宣布 N22 或整体 Goal 完成。两份冻结参考文件未变。

## 证据

- [前置适用性与信号失败](MPU_PRESSURE_REFRESH_2026-11-09.md)
- [事前计划](../../runs/mpu-queue-pressure-refresh/20261109-v1/plan.json)
- [本批结果](../../runs/mpu-queue-pressure-refresh/20261109-v1/result.json)
- [Debug 实际 CPU](../../runs/qemu-mpu/20261109-205511-6adc9f/result.json)
- [Release 实际 CPU](../../runs/qemu-mpu/20261109-210211-184982/result.json)
- [封存](../../runs/mpu-queue-pressure-refresh/20261109-v1/closeout.json)
