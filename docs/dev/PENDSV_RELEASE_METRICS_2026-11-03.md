# PendSV 修复候选 Release 正常负载计时读出

## 结论先行

本批仅执行一次当前计时 Release 的正式正常负载采集。已观察样本均未超过名义门槛，
但 **Idle 掩码零样本、八类 SVC 操作未覆盖，不能签收完整性能**。
原 Idle 性能 FAIL 保留；没有改端点、阈值、覆盖要求或通过反复运行筛选样本。

计时候选为 `DB69CD5EC1BB78CFFA6442395574313D2696B433F3E4DA484D8E30B715D203B1`，
role13，独立于普通 role11。当前配对预算准入通过；174 项既有正式离线测试按其实际
输入校验复用，未重新执行。生产源码与冻结文档不变。

## 当前读数

| 指标 | 最大保守名义读数 | 原门槛 | 覆盖备注 |
|---|---:|---:|---|
| SVC 处理 | 100 us | 100 us | 操作 0/3/4/5/15/16/18/21 零样本 |
| SVC 来源掩码 | 93 us | 100 us | 106505 样本 |
| SysTick 来源掩码 | 76 us | 100 us | 479995 样本 |
| PendSV 来源掩码 | 60 us | 100 us | 189016 样本 |
| 完成中断来源掩码 | 13 us | 100 us | 311908 样本 |
| Idle 来源掩码 | 无读数 | 100 us | 0 样本，保持缺项 |

命令/RX/TX/健康的 `ready→selected` 最大值分别为 1157/4503/2443/3364 us，
`ready→恢复后的首个合法 SVC` 分别为 1202/6681/2491/3412 us，均有实际样本。
后者包含恢复后的业务执行，不是精确线程恢复时间。未观察槽 `capture-unobserved` 为空，
不把它误列为缺少实际来源覆盖。

以上保留探针和可发生的抢占成本，不扣除背景时间。PendSV 的 60 us 是本次整个来源库
已观察样本的最大值，**不是保存前校验自身的净增加值**，也不是所有输入的最坏执行时间。
名义读数不等于已完成外部物理校准或完整资源余量验收。

## 执行与原始记录

使用既有正式 `run_mpu_hil.ps1 -TimingMetrics -TimingMetricsLoad normal`，完整来源/身份、
Flash 读回、新 epoch、观察器和窗口规则未改。正常负载体仍为 60 秒、115200 baud、
零重试，332 条命令全部完成，无非预期错误。随后普通 Release 已恢复并通过新启动检查。

- [本批状态及摘要](../../runs/mpu-pendsv-metrics/20261103-v1/result.json)
- [正式采集状态](../../runs/mpu-timing-metrics-hil/20261103-010751-aab32d/result.json)
- [冻结计数器读出](../../runs/mpu-timing-metrics-hil/20261103-010751-aab32d/frozen-metrics.json)
- [原始事务日志](../../runs/mpu-timing-metrics-hil/20261103-010751-aab32d/observations.jsonl)
- [重放及封存](../../runs/mpu-pendsv-metrics/20261103-v1/closeout.json)

正式入口的 `frozen-metrics-readout-only` 和退出 0 只说明本次有效读出中没有名义超限，
不能用它覆盖 `workload_coverage_accepted=false` 和 `timing_performance_accepted=false`。

## 缺项与下一步

Idle 当前循环调用 `soft_timer::dispatch`；空队列提示为假时直接返回，不进入非空分支的
临界区。这与零 Idle 掩码样本相符，但单次采集并不能证明它是唯一原因或所有 Idle 路径
均不屏蔽中断。2026-11-01 的空路径修正记录已经明确指出该覆盖变化，本批没有把它豁免。

下一步按实际作用域核对 Idle 的可达路径与合法工作负载，以及当前 Debug 的独立测量。
不通过添加无业务意义的临界区、修改分类或删除必需上下文来补计数；错误/压力类别、
未覆盖操作和完整 FP/故障等验收仍分开记账。当前缺项不关闭 N22 或整个 Goal。
