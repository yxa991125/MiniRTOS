# CortexOS 受保护健康任务 v1

日期：2026-10-24。本文描述生产任务侧工作循环及服务适配，不是五任务保护 APP 或实机验收声明。执行证据见 [MPU 验证报告](MPU_NATIVE_VALIDATION.md)，剩余工作见 [待办手册](MPU_IMPLEMENTATION_TODO.md)。

## 1. 边界与所有权

[工作循环](../../src/health_worker.rs) 和 [生产服务适配](../../src/health_worker_services.rs) 只在线程中执行，均禁止 unsafe。HealthPrivate 保存输出缓冲、报告时间、采样遍历/完成时间、分批诊断游标及日志计数；ARM 布局 624 B，仍位于健康 arena 非栈部分，栈保留 4 KiB（含 32 B guard）。

Io 是任务侧、静态分派的 I/O 适配，不传入 SVC。ServiceIo 只调用 kernel 门面，内核仍只处理固定操作、受检复制、等待和可信健康判定；不执行业务 fmt、用户闭包或 RX 计数逻辑。正常五任务装配尚未接入该入口，原可信 APP/Bench 身份和保护 APP 编译守卫不变。

## 2. 冻结的工作量

| 项目 | 首版循环策略 |
|---|---|
| 心跳/watchdog | 启动由 HealthSpec 注册 1000 ms/1500 ms；循环只写自身心跳，feed 必须由内核检查全部成员 |
| 周期 | 每轮工作后 sleep 250 ms，与旧循环一样不是绝对相位定时；实际轮间隔包含工作与调度时间 |
| 报告/告警节流 | wrapping_sub 检查至少 5000 ms；不追赶补发错过的周期，避免形成输出风暴 |
| 栈采样 | 每轮最多 8 步，每 SVC 至多 32 字，总计至多 256 次栈读取；完成当前任务一轮再移至下一任务，包括 Idle |
| 新鲜度 | 完成轮年龄大于 10000 ms 标陈旧，等于阈值仍不陈旧；未知与陈旧分开呈现。它不是即时 SP、瞬时全栈或峰值证明 |
| RX 统计等待 | 提交、回复各独立最多阻塞 100 ms，合计名义阻塞上限 200 ms；心跳在调用前后及两阶段之间刷新。不是包含处理/抢占时间的严格端到端 200 ms 截止 |
| 输出上限 | 单轮最多 4 条完整诊断记录，每条最多 512 B（含 CRLF）；仅 LogSubmit，不借可靠协议通道保送诊断 |

正常六个任务（五 APP 加 Idle）的全空闲前缀上界需要 164 次采样步，名义约 21 轮可遍历；实际前缀、工作耗时、RPC、调度和阶段对齐会改变间隔。10000 ms 是诊断陈旧判据，不是已有实机完成轮上界证明。K11.5/K13.3/N22 仍须实测采样间隔、新鲜度和服务时延。

## 3. 保留的正常行为

- 周期 `health:` 保留旧字段及单位：uptime/reset/watchdog、live/hb/stale/stack_warn、UART 收发/溢出/错误/恢复、line_drop/cmd_drop、命令队列积压。reset 文本与旧 ResetReason 一致。
- UART/队列统计通过固定快照，RX 业务丢弃统计通过 [RX RPC](RX_STATS_RPC_v1.md) 取得；不直接读 LINE_DROPS/CMD_DROPS 或驱动对象。多源查询不具有共同原子采集时刻。
- 队列有积压时分轮输出每任务 `health_task` 简报。存在 stale/stack warning 且达到节流周期时，分轮输出 diag health、trace 和各任务详细诊断；未完成的异常诊断不会被下一周期重置覆盖。
- 周期报告另有 `health_sample`：已知/未知/陈旧数量、最老完成轮年龄、采样步数和私有日志丢弃数。详细任务记录附采样完成 tick/年龄/陈旧标记；任务/健康服务没有缓存时明确 unavailable，不填零冒充空闲/健康。
- 周期报告 2 条、异常诊断阶段 1 条、积压简报 1 条构成单轮最多 4 条。分批记录可对应不同采集时刻，不将整个诊断批次描述为同一时刻快照。
- 任务列表身份/顺序变化时清除采样身份和待输出游标，避免把旧采样时间挂到新任务；首版受保护任务仍静态创建，不因此开放删除或动态复用。

## 4. 失败与背压

输入输出先在任务中完成有界格式化，再提交复制字节；格式化失败不提交半条记录。LogSubmit 返回 false 表示内核已计数的队满丢弃，任务另累计自己的丢弃数，二者不是要求相等的全局统计；累计值饱和不回绕。日志队满不会无限等待或阻断后续心跳/feed。

NotReady、TimedOut、TimeoutNotSubmitted、OutcomeUnknown 和 DeviceUnavailable 是可呈现的暂缺：RX/其他统计缺失显示 unknown，健康/任务/trace 缓存缺失显示 unavailable；不把过期回复当新数据，不盲重试已提交调用。RX 的业务 Rejected/InvalidResponse、权限/上下文/协议等配置错误、必要心跳/时钟失败和格式化错误返回明确 Error；run 采用应用级 fail-stop，不继续伪造正常循环。其 panic/故障诊断与实际 watchdog 复位仍按平台及 N19/N24 单独验收，不能由测试设备外推。

feed 的 false 是正常的“成员不健康，未喂狗”，不是服务异常。采样缓存陈旧本身不改变既有内核心跳喂狗条件；采样不是 watchdog 健康判定的替代品。日志丢失时诊断可能不完整，不承诺最佳努力日志具备可靠传输或 exactly-once 呈现。

## 5. 验证身份

宿主使用同一 cycle/格式化实现和真实 DTO，验证周期/回绕、完整字段、分批、未知/陈旧、丢弃、配置错误、任务身份及最大记录，不模拟 CPU 内存权限。

QEMU `health-worker` 运行实际 run + ServiceIo；命令/RX/TX 是控制及观察线程，不冒充正常业务循环。四个保护任务保持相应优先级 1/2/3/4；Sender 未装配。观察器额外 HealthRead/LogInspect 权限和三个控制信号仅用于验证，不是正常 APP 最小授权。

夹具先填满诊断通道，之后恢复消费；由实际已观察的报告驱动 RX 暂停/恢复服务，令一次复制统计超时再恢复；最后停命令心跳，验证管理者持续运行但停止实际 feed。命令私有 canary 标记仅用于触发 stack warning，不是栈峰值测量。设备 watchdog 只记调用，不模拟计时/复位，故允许在本用例观察超过产品复位窗口。

该 case 使用 80000-cycle reload 的真实 SysTick，不注入 TICKS；宿主执行超时默认改为 60 秒以容纳长循环，并非放宽 guest 等待截止。仍需正常五任务持续负载、真实 UART/PC Fake Bridge、F411 watchdog/性能/运行栈/1 小时长稳验收；Native/HIL 不新增 health-worker case。
