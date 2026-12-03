# 四任务迁移条款与证据复核

## 结论

普通 Debug `B50F1EC8...`、Release `43E00BF4...` 的 **N15 RX/命令迁移条款、N16 TX/健康迁移条款已有实现和对应 H/Q/F 证据**。本批确认这些功能子项，不把冻结手册中的旧“仍缺”进度文字当作当前缺陷，也不重复原实验。

这不是 N15/N16 全部依赖或所有关联 K 组的最终签收。尤其 N16 使用的 N13 健康服务仍有 K11.5 物理服务时延等未完成条件；N22 性能/覆盖及最终候选签收继续独立。本批不新增整项 N 关闭，不修改两份 Goal，不把“迁移可用”改称“整个 MPU 已验收”。

## 条款对照

| 冻结条款 | 当前实现与证据 | 本批结论 |
|---|---|---|
| N15 私有组帧、解析和完整复制 | `reference_app.rs` 的固定非特权入口；`RxPrivate` 私有 input/assembler，队列传整行；`command_worker.rs` 收到自己的 incoming 后再复制到自己的 line，RPC 复用 incoming 不破坏正在解析的行 | 迁移条款满足；保护路径不传 CMD_POOL 索引 |
| N15 分片/合并/换行/空行/错误/超长恢复 | 普通 F411 双 profile 各八场景；本次重数全部16场景的原始发送尝试/完成、精确有序回复及 line_drop，原3秒截止不变 | 无缺失、重复或乱序；不是新实机执行 |
| N15 队满、UART 错误 | 当前 H 实际 RX worker 与 RxStream 测试；真实 MPU Q 的 rx-worker 观察8条保留/2条整命令拒绝，错误 gap 丢弃损坏行后恢复、rx_errors=1 | 明确结果是计数/整行拒绝与恢复，不承诺队满时必回 ERR 或无损输入 |
| N15 至多一次与私有 RPC | 参考 H 背压测试确认 LED 副作用/RX查询各一次，只重试未提交的输出记录；Q RPC 超时/迟到与 RX 两客户端；真实四 worker 压力命令/回复及RPC守恒 | 不把输出重试变成命令重放；跨域保留的是复制包/请求标识，不是其他域引用 |
| N15 首版命令清单 | 当前四 worker Q 和普通串口 PING/ECHO/LED/PWM/STAT；参考命令路径使用 `NoSender`，CNC明确 ERR unsupported | Sender 仍是可选，不因旧五任务专用夹具存在而重新纳入首版 |
| N16 私有 TX/健康状态与非特权服务 | `reference_app.rs` 四个入口检查实际 Thread 权限；TX独占 record/Worker，健康在自己 output 中格式化，只经授权门面取得事件/复制快照；当前装配/隔离审查另行成立 | 不访问日志锁、驱动 ring 或内核同步对象，不将业务闭包移入 SVC |
| N16 空闲与背压 | H 有限接收等待/不可用退避/四提交后休眠/8:1机会；Q真实生产 TX 的单记录保留与慢UART；F双 profile实际 TxReady 等待现场 | 有限等待与退避，不以高优先级重复空轮询替代阻塞 |
| N16 持续压力下进度 | 四 worker Q 双 profile普通/pending各10窗，每窗四角色 SVC/心跳/选中/休眠推进；F普通Release原一小时30552条STAT、730组健康/采样 | 对列举负载成立，不称任意输入下的实时性或 WCET 证明 |
| N16 队满后的健康与恢复 | 既有43E CTS v3实际slot9=8/8、诊断丢弃增加4、可靠丢弃0，恢复后成员/feed和五命令通过 | 50秒阻塞阶段没有新命令；不冒充连续输入或微秒性能 |

源码入口：[四任务](../../src/reference_app.rs)、[RX](../../src/rx_worker.rs)、[命令](../../src/command_worker.rs)、[命令服务](../../src/command_worker_services.rs)、[TX](../../src/tx_worker.rs)、[输出状态机](../../src/output.rs)、[健康](../../src/health_worker.rs)。这些是已审查的现有实现，本批没有修改它们。

## 复用的边界

- 两普通完整 ELF 及各156项编译输入、最新完整宿主660次 Rust 执行的输入均核对一致。660是既有执行，不计为本批重跑；本批新CPU、构建和设备操作均为0。
- 当前完整 Q 双 profile中 RX/TX/健康/RPC/截止用例的原始输出、成功退出与保留ELF一致。旧 Q 全清单与当前有五个路径不同：`reference_main.rs`/`reference_fixture.rs` 的新功能条件分支、`health_io.rs` 的仅测试查询cfg、Cargo新增未启用feature，以及runner的显式选项/拒绝检查。逐项diff已审查；生产源及所用worker/协议/内核未变，不能宣称整个旧208项清单逐字未变。
- 新分支只在 `reference-preflight` 开启时进入；默认四任务控制在 `20261110-090413-f2f0d2` / `090450-47bfbe` 另有实际普通/pending通过。压力与专用用例按未启用该分支的实际消费输入复用，不将这两个控制扩写为全套新运行。
- F组帧发送日志是保留的解码行/发送记录，不是完整模拟线电压或独立逻辑分析仪捕获。另重放其同批全Flash字节对照：Release123624 B、Debug354840 B均匹配当前普通ELF。原 `runtime_image_attested=false` 不改写，不声称认证运行身份。
- UART错误恢复的确定性注入来自H/Q测试I/O；F验证实际串口、组帧及原生完成边界，不声称在硬件上注入了每一种PE/FE/ORE组合。长期样本也不代替这些错误断言。
- 现有内存容量/固定栈余量决定保持原范围；K11.5采样服务物理时延与N13完整健康服务验收仍开放。本批没有删掉这些要求，也没有把N22新增为迁移代码的前置条件。

## 证据入口

- 本批原始重数、来源差异及消费输入：[result.json](../../runs/mpu-worker-migration-review/20261110-v1/result.json)；封存：[closeout.json](../../runs/mpu-worker-migration-review/20261110-v1/closeout.json)。只索引消费的父证据，不复制展开其数千个封存条目。
- [装配/权限](MPU_REFERENCE_ASSEMBLY_ACCEPTANCE_2026-11-10.md)、[四任务与输出压力](MPU_OUTPUT_REFERENCE_PRESSURE_2026-11-10.md)、[普通实机八场景](MPU_CURRENT_F411_PRESSURE_2026-11-03.md)、[一小时](MPU_CURRENT_RELEASE_ENDURANCE_2026-11-03.md)。
- [Debug实际背压](MPU_N03_DEBUG_BACKPRESSURE_PASS_2026-11-10.md)、[Release实际背压](MPU_N03_RELEASE_RESOURCE_HIL_2026-11-10.md)、[CTS队满及恢复](MPU_N22_CTS_OFFLINE_PREPARATION_2026-11-10.md#容量预算与v3实机结果)、[内存余量](MPU_RESOURCE_MARGIN_ACCEPTANCE_2026-11-10.md)、[未完成的时延条件](MPU_TIMING_COVERAGE_2026-11-10.md#服务结果类别与剩余时间余量)。

旧120秒压力未完成、CTS两次失败、性能FAIL及其他异常均保留。本批没有设备查询；最后实际板态仍以 `runs/smoke/20261110_121055_383cf1_f411-nucleo` 为准，不把离线复核说成最新实时状态。
