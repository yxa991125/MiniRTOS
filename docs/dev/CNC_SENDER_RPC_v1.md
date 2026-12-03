# Sender 业务 RPC v1

日期：2026-10-23。状态：业务核心/编解码已有实现，专用保护任务使用测试 I/O；**正常五任务 APP、受控 UART/输出与 F411 实机未完成迁移**。本文定义 Sender 任务内的业务处理，不增加内核业务 SVC。

依据：[服务契约 C11-C17](MPU_SERVICE_CONTRACT_v1.md)、[传输 ABI](MPU_SYSCALL_ABI_v1.md#22-复制-rpc-传输)、[待办 R2/N10/N14](MPU_IMPLEMENTATION_TODO.md)。实现为 `cnc_engine.rs`、`cnc_rpc.rs`；旧可信 `cnc_sender.rs` 和域内 `SenderPrivate` 复用同一个 Engine，不维护第二份理想状态机。

## 1. 所有权与调用顺序

```text
命令任务自己的解析/请求缓冲
  -> RpcSubmit：复制入内核请求队列，返回传输 ID
  -> Sender RpcAccept：复制到 Sender 自己的接收区
  -> Request::decode -> dispatch(SenderPrivate, SenderIo)
  -> Sender 任务内校验/修改 CORE、JOB、transport、sequence
  -> 显式序列化业务响应 -> RpcReply
  -> 客户端取得自己的回复；超时则 OutcomeUnknown
```

`SenderPrivate` 唯一持有业务可写状态；Engine 是对该状态的短生命周期借用视图。SenderIo 的方法在调用者任务的普通权限/栈上执行，不在 SVC 中执行，不注册特权回调，也不交出 JOB 或缓冲区引用。生产受保护 ServiceIo 通过有界复制服务访问 UART/可靠输出；原 sender 专项的独立适配器仍只记录测试输出，不接触外设。

请求 FIFO 提交、业务执行、回复消费是三个不同事件。请求提交不自动执行；客户端放弃等待后，已提交请求仍可能执行。服务器不能因 RpcReply 返回 StaleRequest 而重做业务。所有有副作用命令均禁止因为 OutcomeUnknown 自动重发；新 ID 不是业务去重证明。通过独立快照确认状态，不承诺通用业务 exactly-once。

## 2. 请求

业务操作号位于 RPC envelope 的 opcode，不挤占 192 B 有效载荷。部署在同一静态固件中的此服务端点采用 v1；不是动态协议协商。编码器和解码器都检查长度；文本必须完整有效 UTF-8，所有其他输入为明确字节，不复制 Rust enum/bool/指针布局。

| opcode | 请求 | payload | 业务成功点 |
|---|---|---|---|
| 1 | BeginLoad | 空 | 拒绝 busy；清空旧作业/进度并进入 loading 后回复 |
| 2 | Clear | 空 | 拒绝 busy；清空作业及进度后回复 |
| 3 | LoadLine | UTF-8 原文 0..192 B | 在 Sender 内预处理；归一化不超过 120 B，写 JOB 成功后回复 Stored；纯注释/空行回复 Ignored |
| 4 | EndLoad | 空 | 要求正在 loading，结束装载后回复 |
| 5 | Start | 空 | 要求在线、链路可用、非 loading、有作业、非 busy；reset 输出提交后重置运行计数并进入 AwaitBanner |
| 6 | StartNoReset | 空 | 同样检查；不发 reset，重置运行计数并进入 Streaming 后回复 |
| 7 | Pause | 空 | 仅 Streaming；hold 输出提交后进入 Hold |
| 8 | Resume | 空 | 仅 Hold；resume 输出提交后进入 Streaming |
| 9 | Abort | 空 | AwaitBanner 直接返回 Idle；Streaming/Hold/Faulted 提交 hold 后进入 Aborting |
| 10 | SetTransport | 精确 1 B：0 UART，1 Bridge | Sender 修改自己的模式后回复；保持原命令允许的切换范围 |
| 11 | InjectResponse | UTF-8 原文 0..192 B | trim 后最多 96 B；空串忽略，其余通过同一响应状态机处理后回复 |
| 12 | Snapshot | 空 | 在 Sender 单一事件序列中取得状态、计数及链路快照，无可变借用 |

无效操作、无参数请求携带尾部数据、非法传输枚举、非法 UTF-8 或超限输入均返回 InvalidRequest，不修改状态或触碰输出。LoadLine 保留旧预处理顺序：纯注释可在非 loading 状态返回 Ignored；非空行则要求 loading。128 行、8192 B 池、32 在途及原小于 127 B 的在途字节窗分别保留，行数/字节先耗尽独立报错。

## 3. 回复

固定 8 B 前缀，所有多字节字段小端：`version:u16=1, kind:u8, error:u8, value:u32`。这不是 SVC 的 R0 status；传输成功只说明收到业务响应，还需检查业务 kind/error。

| kind | 长度与字段 | 含义 |
|---|---|---|
| 0 Unit | 8 B，error=0，value=0 | 业务操作成功 |
| 1 Load | 8 B，error=0；value=0 Stored，1 Ignored | 装载结果 |
| 2 Snapshot | 140 B，error=0，value=132 | 下述固定快照 |
| 3 Rejected | 8 B，value=0；error 非零 | 明确业务/编码拒绝，不等同于传输未提交 |

错误字节固定为：1 Busy、2 NotLoading、3 NoJob、4 SenderOffline、5 UartUnavailable、6 ControlQueueFull（可信兼容错误保留）、7 JobFull、8 JobArenaFull、9 LineTooLong、10 OutputBackpressure、255 InvalidRequest。其他值拒绝解码，不把任意整数转换为 Rust 枚举。原 JobFull/JobArenaFull 对外文本均仍为 `job_full`。

快照字段的绝对字节偏移：

| 偏移 | 内容 |
|---|---|
| 0..8 | 回复前缀 |
| 8、9 | SenderState 0..7、MachineState 0..9 |
| 10、11 | loading、runtime_online，均为 0/1 |
| 12、13 | transport 0/1、link_ready 0/1 |
| 14..16 | 最后响应的有效长度 u16，0..96 |
| 16..36 | job_lines、sent_lines、acked_lines、inflight_bytes、inflight_lines，各 u32 |
| 36..40 | error_count u32 |
| 40..42 | last_error_code u16 |
| 42..44 | 保留，必须为 0 |
| 44..140 | last_response，前 length B 有效，其余全零 |

只序列化已初始化的显式字段；旧响应留下的尾部内容不写入快照。解码器拒绝错误版本/长度、非法枚举/布尔、保留位和非零响应尾部。副本来自同一次 Sender 操作，不用多个跨域 getter 拼接快照。140 B 业务快照加传输 8 B 回复头为 148 B，不超过命令域当前 200 B 接收区。

## 4. 输出、状态和兼容边界

- 新受保护 I/O 必须完整提交记录或报告 WouldBlock/Unavailable，不保留传入切片。WouldBlock 时不推进 sent/inflight/bridge 序号，不把暂时背压判为业务故障；重试原未提交输出不会重复记账。
- Bridge 序号由 Sender 独占，第一次成功输出为 1，仅在完整提交后递增，u32 耗尽不回绕。控制 realtime 输出失败前不改变状态；参数合法但输出背压返回 OutputBackpressure，链路不可用返回 UartUnavailable。
- reset 后只有先前处于 AwaitBanner 的显式 Start 才允许 banner 启动 Streaming。ABORT 或非预期 banner 清理在途并返回 Idle，保留已装载作业，不自动续发。此处修正旧逻辑“有 JOB 就自动流送”的问题。
- 串行 ACK、error、Pgm End、Bridge 的终止 Idle/Check 以及 UART 必须等尾部 ACK 的差别由同一核心处理。banner/abort 超时保持 2000 ms，abort 强制 reset 保持 1000 ms；状态轮询仍为 UART 100 ms/Bridge 1000 ms。这些数值须在真实任务/服务集成后复验，不以模拟 tick 推导实机微秒时延。
- 旧可信 API 继续用控制队列返回“已入旧队列”，由真实 sender_task 再处理；新业务 RPC 在 Sender 内实际接受/拒绝后回复，两者不能混称为同一成功点。排队的重复 Start 在消费时重新检查，不能重置正在推进的作业。
- 旧 LegacyIo 的部分 UART 写入、实时输出失败不可观察和日志锁仍是显式可信兼容行为，不满足新受保护 I/O 保证；不能直接把 LegacyIo 暴露给受保护任务。N11/N12 负责替换，不在此处谎称旧驱动已原子化。

## 5. 验证与剩余工作

宿主使用真实命令解析、Engine/codec 和真实旧 sender_task 源码配合测试 I/O；保护专用 `sender` 用例在 Sender arena 中处理真实业务，通过生产 RPC SVC 传输。它验证请求已提交但执行前超时、业务执行后回复超时两种 OutcomeUnknown，以及随后的独立快照；不执行重发或业务撤销。

原始失败/修正及最新样本见 [验证报告](MPU_NATIVE_VALIDATION.md)。[Sender 正常循环 v1](SENDER_WORKER_v1.md) 已有生产 run/受控 UART/可靠输出适配和专用保护路径；它与旧 sender 专项各自保留，不替换原提交前/后超时断言。仍须真实五任务装配和授权清单、完整容量/截止/恶意现场及 F411 协议/Fake Bridge/看门狗/性能/长稳。固定 UART peer 不是 PC Fake Bridge 串口工作流，也不是 CNC 实体运动验收；N10/N14/N21 继续未关闭。
