# Idle 软定时器空路径修正

日期：2026-11-01。本批针对普通 Debug 的既有 Idle 栈健康告警修改实现，不扩大栈或降低告警线。当前结果是离线修正候选，不是 F411 告警关闭。

## 实现与兼容语义

`src/timer/soft_timer.rs` 增加私有原子非空提示。入队及提示更新使用原临界区；空队列的 `dispatch` 直接返回，非空处理保留在不可内联的独立函数。定时器和待执行队列容量仍各为 16，保持 FIFO、满队列后续重试、周期与取消语义，回调在本次出队临界区之外执行。调用者已有的外层掩码不由此接口解除。

提示为假后恰好到来的 tick 可推迟到下一次 dispatch 处理，和原空返回后的窗口一样；本改动不宣称提供原子入睡或新的唤醒协议。首轮仅拆分 `pop` 的候选未降低已知最大调用前缀，已保留但未采用。

## 当前证据

- 真实定时器源码的九个新增宿主测试覆盖空路径、取消、FIFO、容量、回绕、满队列重试、回调重入、宿主 unwind 后继续及初始化清理。完整宿主为 632 次执行通过，包含既有重复导入测试，不等于 632 项需求关闭。
- 调度 QEMU Debug/Release 均通过原 13 个确定性契约及真实 SVC/SysTick/PendSV 闭环；新增 32 回调 FIFO、两次重入回调和实际 SysTick 到线程 dispatch 的单次回调检查。未改生产调度或启动契约。
- 完整 MPU QEMU Debug/Release 各 42 组、171 个独立 CPU 运行通过，共 342 次；使用 instruction 时钟，每进程上限 120 秒，不作为实机时延。DebugMonitor-enable 刺激仍明确标记需 F411，不将不支持行为冒充通过。
- 五板可信 release APP、F411 debug APP 及 release Bench 共七格构建通过；两个 SKIP 为未启用的 F103 debug 及硬件 smoke，不计通过。Bench 仍是可信诊断配置。

新增 QEMU 测试最初误解了 cortex-m 0.7.7 的 `Primask::Active`：它表示可配置异常可响应，即 PRIMASK=0。两次失败分别发生在错误回调断言和错误掩码恢复后的首次启动检查；原失败固件与日志保留。修正仅限测试，不将其归因为 MPU 或放宽生产启动检查。

## 实际镜像与资源

| 项目 | Debug | Release |
| --- | --- | --- |
| 新 ELF SHA256 前缀 | `41B5901C` | `9214A18D` |
| 内核静态段 | 28572 B，增加 8 B | 28400 B，不变 |
| Flash load 字节 | 353724 B | 123492 B |

一字节提示的最终链接成本以整段变化为准，不将其简单记成只增加一字节。两镜像的编译输入与前基线相比均仅改变定时器源码。Idle 512 B、四任务可用栈 4064/2016/2016/4064 B、MSP 8192 B 及私有 arena 容量未改变。

Debug 空队列路径的已解析普通调用前缀由 240 B 变为 128 B；当前分析仍含原子加载分发表缺口，并排除了非空处理及 panic 路径，也未加入异常上下文。这不是完整 PSP 界或运行余量证明，不能复用旧 376 B Idle 界或旧镜像资源回执作为新候选验收。

## 实机与下一步

本批不访问探针或串口，不烧录、复位或重涂水位。板卡最后观察仍是原 `CBEACBC1` 普通 Debug 及其告警，不声明当前硬件健康，也没有恢复 Release。

下一步针对改动影响的 Idle、软定时器 tick 与初始化调用链更新匹配新镜像的资源依据，再通过正式入口重验原 Debug 负载与背压。空路径移除临界区会改变 Idle 的计时采样覆盖，零采样不能记为冻结性能通过；原 100 us/100 us/20 ms 契约和失败结论保留。Goal、架构文件及 N/K 签收不因本批局部通过而改写。

## 原始记录

- [本批计划、镜像存储对照与调用前缀](../../runs/mpu-idle-empty-path/20261101-v1/)
- [完整宿主](../../runs/host-tests/20261101-061048-922611/result.json)
- [调度 Debug](../../runs/qemu-scheduler/20261101-062223-contract-3cba09/result.json)及[Release](../../runs/qemu-scheduler/20261101-062258-contract-2d5c1c/result.json)
- [完整 MPU Debug](../../runs/qemu-mpu/20261101-062000-e0472f/result.json)
- [完整 MPU Release](../../runs/qemu-mpu/20261101-062624-2d77a7/result.json)及[七格兼容构建](../../runs/regression/20261101_063454/summary.json)
- [本批来源与字节索引](../../runs/mpu-idle-empty-path/20261101-v1/closeout.json)
- [原实机健康失败](MPU_PROGRESS_2026-11-01_DEBUG_IDLE_WARNING.md)
