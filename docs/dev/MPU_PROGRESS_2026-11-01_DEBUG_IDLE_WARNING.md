# Debug 基线的 Idle 栈告警

日期：2026-11-01。本轮原定补普通 Debug 背压资源样本，但在进入断点采集之前，原 60 秒负载已触发真实健康失败。本轮没有修改生产 Rust、栈容量、告警阈值或冻结目标；Debug 背压验收仍未取得通过样本。

## 已执行与停止位置

- Debug 对应的原生入口/布局/Tcl 清理等离线检查扩展后，共 20 组通过。旧 Release 证据索引复核通过；唯一 ST-Link/COM6 及当前普通 Release 镜像匹配。
- 通过正式入口烧录已有普通 Debug `CBEACBC1E6C980FAF5F6D6A500CA3BB375B575C223E8F53F52CBFF09DEF58666`，353596 B Flash load 全部回读一致；独立启动和五命令 smoke 通过。
- 原 `ReferencePressure` 负载在 12678 ms、19 组完整突发/76 条完整 STAT 后，遇到 `APP_HEALTH: Unhealthy counter: stack_warn`。测试按原标准失败即停，进程已退出；没有生成新 60 秒前置证据，没有进入正式背压断点采集，也没有自动重跑或换镜像刷到通过。

## 已确认的告警来源

另用既有普通串口入口执行一次 5 秒、不复位不烧录、非 FullHealth 的协议诊断。在新随机通道准入后，三组完整 TASK 记录一致指向 Idle：

| 对象 | 观察值 | 含义 |
| --- | --- | --- |
| Idle 栈容量 | 128 words / 512 B | 未调整 |
| 观察使用量 | 68 words / 272 B | canary 水位，不是最坏峰值 |
| 剩余量 | 60 words / 240 B | 触发原 `<=64 words` 告警 |
| 既有条件静态界 | 376 B | 观察值未超过该界，不因此签收余量 |

这不是“测试器把非零误读成错误”，也不能直接称为栈越界。它说明当前 Debug 的 Idle 已越过既有健康告警线。不能忽略可信 Idle、降低阈值或清零单调水位来完成验收。

诊断的 `protocol_passed=true` 只表示六条基本命令收到回复，`full_stat_observation_passed=false`；它没有推翻先前健康失败。原始未同步残行和告警均保留。

## 源码线索与下一步

实际 Debug 指令显示 Idle 经软定时器 dispatch、临界区和借用访问检查队列。`PendingQueue::pop` 在检查空队列前，已分配 56 B 局部栈帧。空队列路径的临时值与调用深度是下一步优化对象；允许的优先级零 UART IRQ 可能在更深线程调用点增加硬件现场，但当前没有具体中断 PC 证据，不能宣布这一推测就是根因。

下一步先比较空/非空出队路径拆分后的实际 Debug 机器栈帧与既有完整 PSP 界，再选择局部实现修正。保持 Idle 512 B、64-word 告警线及其他容量/冻结性能标准；可信定时器回调兼容语义不能删除。选定生产改动后，再执行受影响的宿主、QEMU、兼容构建、资源及 F411 回归，而不是反复重刷原固件碰运气。

## 记录与板卡

- [失败批次报告及命令](../../runs/mpu-reference-backpressure/20261101-v3/REPORT.md)
- [失败负载原始健康记录](../../runs/soak/20261101_054712_7efd7e/health_summary.json)
- [不复位的后续串口诊断](../../runs/soak/20261101_055014_25fa28/serial.jsonl)
- [20 组离线结果](../../runs/reference-backpressure-hil-tests/20261101-054259-ca256e/result.json)
- [失败重放与 745 文件索引](../../runs/mpu-reference-backpressure/20261101-v3/closeout.json)，SHA256 `347BEA03DF9C9FD2AF651240D438DE0AD10766DDA52F549FF5D542DCDE90C370`。

最后观察时板上仍为普通 Debug，watchdog 启用、喂狗及串口诊断持续推进；未恢复 Release，未安装专用故障/计时固件或背压断点。本轮不能签 Debug 健康或资源通过。原 Release 有限样本保留；整体余量、支持异常动态资源、Idle 原性能 FAIL 和最终 N/K 签收继续开放。冻结 Goal/架构文件保持原哈希，不新增 N 关闭或提高完成百分比。
