# G3 混合隔离真实业务与独立负载实验预登记单（已冻结）

> **状态**：已冻结（于 2026-12-17 G3-A 任何固件改动与板测采数前锁定并提交至 `exp/hybrid-isolation` 分支）。
> **衔接基线**：`exp/hybrid-isolation @ 75ee567`（已推送至 `origin/exp/hybrid-isolation`；对照主线冻结于 `main @ b38de93`）。
> **推进节奏**：串联执行 —— 先完成 **G3-A（`P4` 有状态参考应用 + 双客户端 `RX` 争用 + 双板实测）**并执行中途复盘与机制预测锁定，再开展 **G3-B（独立留出负载 `AN336 TrafficLight` 改编周期系统）**检验预测与跨业务迁移性。无外部业务硬期限的指标一律标为探索观察项（`NA`），严禁事后倒填。

---

## 1. 问题与判定

### 1.1 目标场景、真实输入与受约束任务
- **G3-A（`P4` 有状态参考应用，第一与第二条业务链路）**：
  - **目标系统**：`apps/app-protected-ref`（STM32F411RE 84 MHz / 128 KiB SRAM；STM32F3DISCOVERY 72 MHz / 40 KiB SRAM + 8 KiB CCM），通过外部 `115200 8N1` UART 接收真实串口命令帧。
  - **真实输入**：主机端按固定随机种子与可控到达节拍注入的混合命令流，包含 `PING`、`ECHO`（短/中/长载荷）、`STAT`（触发 `Command -> RX` 统计 RPC）、非法命令（`CNC`、错误 `LED/PWM` 参数、未知词）以及串口组行边界输入（`191 / 192 / 193 B` 及超长行后紧跟合法恢复行）。
  - **受约束任务**：
    1. `Command`（`prio=1`）：接收已组行命令、调用解析适配器、分派输出与 `STAT` 查询；
    2. `RX`（`prio=2`）：独占 `LineAssembler` 与 `line_drops / command_drops` 状态，持续读取 UART 并在输入前后以 `Wait::Poll` 服务来自 `Command` 与 `Health` 的**双客户端并发 RPC**（空闲休眠 `20 ms`，活跃休眠 `1 ms`）；
    3. `TX`（`prio=3`）：负责 `OUT` 可靠输出与 `LOG` 诊断日志排空；
    4. `Health`（`prio=4`）：每 `250 ms` 采样栈高水位与执行看门狗喂狗，每 `5,000 ms` 发起 `Health -> RX` RPC 并输出 `health:` 摘要；
    5. `Parser`（`pid=5`，仅在选配 `H` 模式下存在）：独立非特权 MPU 解析服务任务。
- **G3-B（独立留出验证负载：`Arm AN336 TrafficLight` 改编周期系统）**：
  - **目标系统**：独立实验应用 `apps/app-an336-exp`（不触碰生产镜像与生产固件身份），脱离命令解析器，复现外部定义的周期采样-处理-校验-发布任务拓扑。
  - **真实输入**：带单调序号与时间戳的固定离线传感器/路口事件轨迹（含预设状态非法/超龄故障注入帧）。
  - **受约束任务**：`Sampler + Processor`（`L` 同任务 vs `H` 拆分为两个独立 MPU 任务经 RPC 通信）、**始终保持独立 MPU 任务的 `Verifier`**（周期校验状态不变量与数据年龄）、低优先级 UART `Publisher`（替代原例网络发布，支持关闭/正常/突发饱和三档）。

### 1.2 本轮只改变的因素
- **G3-A**：
  1. `Command` 解析点部署方式：`D0`（原 4 任务参考应用，零改动回归锚点）、`L`（`p4-parse-local`，同任务 `LocalDirectAdapter`）、`L-CPU`（`p4-parse-cpu-equiv`，同任务本地解析 + 与 `H` 等量的本地计算/忙等反例对照）、`H`（`p4-parse-remote`，第 5 独立 MPU 任务 `Parser` 经 `PARSE_REQ/PARSE_REP` 槽 `12/13` 调用）；
  2. 资源配置策略：`U`（原基线统一池与 `COPIES`）vs 路线 A `T`（`route-a-ref` / `route-a-ref-p4`，以及 F303 选配 `20K+20K` 5 域布局）；
  3. `H` 服务端优先级与队列深度对照：`Parser prio=0`（高于 `Command`，承接 G2 F03 直递快路径）vs `Parser prio=3`（低于 `Command`/`RX`，与 `TX` 同级并触发背靠背双拷贝与竞争）；`PARSE_REQ` 队列深度 `depth=2`（默认观测积压）vs `depth=1`（对照）；
  4. 外部输入到达率与输出模式：共同可持续速率的 `25% / 60% / 90% / 超载` 四档，以及“完整回显 vs 精简输出（解除串口带宽瓶颈）”对照。
- **G3-B**：仅改变 `Sampler/Processor` 部署边界（`L` 3 任务 vs `H` 4 任务 + `L-CPU` 等量计算对照）、采样周期以及 `Publisher` 饱和档位。
- **本轮严禁改动**：调度器核心算法、PendSV 上下文切换、MPU 硬件激活机制、SVC 掩码、全机故障停机策略；**默认 4 任务 `app-protected-ref` 与 `memory/f303-protected.x` 保持 100% 原样可一键构建回退**。

### 1.3 必须保持的性质（先于性能排名；任一违背即暂停排名并保存失败证据）
1. **业务与 CLI 语义等价**：`CNC -> ERR unsupported`、`PING -> PONG`、`ECHO` 精确原始字节偏移恢复、`STAT` 与全任务 `TASK` 行完整输出、非法 `LED/PWM` 拒收；`H` 新增的传输/超时失败必须显式区分（`ERR parse_timeout` / `ERR parse_service` 并单独计数），**严禁在解析传输失败时执行任何 `LED`/`PWM` 控制操作**。
2. **串口组行边界与恢复**：`191 B` 与 `192 B` 合法行正常应答；`193 B` 及更长行必须被 `LineAssembler` 截断丢弃（`line_drops +1`），且紧随其后的合法行必须无残留污染、正确恢复应答。
3. **请求生命周期与单客户单在途**：`Command` 必须完成或明确放弃当前解析 RPC 后，才能发起 `RX` 统计 RPC；完成或放弃前不得复用原行缓冲 `s.line`；过期回复（`StaleRequest`）不得匹配或完成后续请求。
4. **有状态服务真实性（严禁伪本地化）**：`RX` 统计快照在 `L` 与 `H` 中必须始终实时来自 `RX` 任务所有者，**禁止通过向 `Command`/`Health` 复制或缓存 `RX` 状态来伪造等价本地调用**。
5. **最小权限、活性与硬件边界**：
   - `Parser` 仅获授 `PARSE_REQ(RpcAccept)`、`PARSE_REP(RpcReply)`、`HEALTH(HeartbeatOwn)`、`CLOCK(ClockSleep)`，零外设/零通道越权；
   - `Health` 保持独占喂狗权；`Parser` 使用有限等待（`Wait::For(200)`）刷新自身心跳；正常可持续负载下 `stale_tasks == 0`、`stack_warning_tasks == 0`、无意外复位；
   - 双板实读 5 任务硬件 MPU `RBAR`/`RASR` 解码结果与清单推导的有效权限集逐区一致，无额外可写区放开。
6. **G3-B 独立校验正确性**：`Verifier` 对离线参考轨迹及注入故障保持 `0 漏检 / 0 误报`，完整记录每条样本的数据年龄与超期次数。

### 1.4 已经存在的预算、单位、来源与失败后果
| 预算项 | 数值与单位 | 来源 | 超限/失败后果 |
| :--- | :--- | :--- | :--- |
| 心跳超时 / 看门狗 | `1,000 ms` / `1,500 ms` | `reference_app_config.rs:113-114` | 任务失活触发 `stale_tasks > 0`，`Health` 拒绝喂狗并导致 IWDG 复位（**不作为解析时限**） |
| RPC 单阶段等待 | `100 ms` (`PHASE_MS`, `RPC_PHASE_MS`) | `command_worker.rs:14`, `health_worker.rs:23` | 提交超时返回 `TimeoutNotSubmitted`；等回复超时放弃匹配返回 `OutcomeUnknown`，留待后续 `StaleRequest` |
| `RX` 服务节拍 | 活跃 `1 ms` / 空闲 `20 ms` | `rx_worker.rs:8,63` | 决定 `Command`/`Health` 查询 `RX` 的服务唤醒延迟基线 |
| F411RE 内存预算 | Kernel `64 KiB` + User `56 KiB` + MSP `8 KiB` | `memory/f411-protected.x`, `f4_memory.rs` | `PROTECTED_DOMAINS[0]` 留有 `32 KiB` 未使用对齐区，可容纳第 5 域 |
| F303DISCOVERY 内存预算 | 主 SRAM 仅 `40 KiB` + CCM MSP `8 KiB` | `memory/f303-protected.x`, `f303_memory.rs` | 原 `24K+16K` 占满 4 任务；选配 `f303-protected-p4.x` 切为 `20K+20K`（5×4 KiB，单任务栈含 32 B guard 仅 `2,016 B`）；`U` 下超 `20K` 达 `+584 B` 必然链接失败，仅 `T`（`18,644 B`）可链接 |
| 通道静态池预算 | 4 任务 `28 / 9,824 B`；5 任务 `31 / 10,224 B` | `config.rs`, `check.py` | 5 任务超出生产池 `+3 槽 / +400 B`；F411 `H-U` 需 `message-fixture`（`37 / 11,552 B`），`H-T` 用 `route-a-ref-p4`（`31 / 10,224 B`） |
| 串口物理带宽 | `115200 bps 8N1 ≈ 11,520 B/s` (`86.8 μs/B`) | BSP USART 配置 | 过载时先触及串口发送/接收饱和而非 CPU 饱和，必须单独剥离 |
| 外部业务硬延迟 SLA | G3-A：`NA`（探索与临界拐点定位）；G3-B：待 G3-A 复盘后冻结 | 研究推进方案 §14、§18 | 暂不作产品级达标/不达标判定，仅作相对机制归因与临界点验证 |

### 1.5 主指标与最小有意义差异
- **G3-A 主指标**：
  - 延迟：主机侧端到端应答时间（末字节发完 → 完整响应收完，ms，报 `p50 / p95 / max`）及板端解析/回包计数；
  - 争用与可靠性：`Command` 解析 RPC 成功/超时/传输错分布、`Command` 与 `Health` 查询 `RX` 的 `OutcomeUnknown` / `TimeoutNotSubmitted` / `StaleRequest` 计数、`line_drop`、`cmd_drop`、`rxov`、`txov`、`stale_tasks`、`watchdog_feeds`；
  - 资源与边界：Flash、Kernel Static SRAM、User Arena 并集、5 任务实测 `min_stack_free_bytes`、最大对齐可用区、硬件 MPU 实读额外访问集。
- **G3-B 主指标**：`Sampler -> Processor` 处理周期（TIM2 cycles）、跳过样本数、`Verifier` 校验完成时间 / `data_age` / 截止期错失率 / 漏检误报、`Publisher` 队列高水位与丢弃计数。
- **最小有意义差异**：超过独立启动区组 95% 重采样置信区间，**且在解除串口输出饱和并对比 `L-CPU` 等量本地负载后依然稳定留存的差异**；或出现可复现的硬约束违约（链接失败、栈预警、丢行、超时、迟到挤压、截止期错失）。

### 1.6 最强现成方案与依赖条件
- **G3-A 同域强对照（`L-T`）**：`p4-parse-local + route-a-ref`（4 任务 + 路线 A `COPIES 1,232 B` 特化）。依赖条件：解析核心 `#![forbid(unsafe_code)]` 且零外部依赖（G1 已验）、可接受与 `Command` 共享私有可写区与故障连坐、无独立硬件写边界要求。
- **G3-A 硬件隔离强基线（`H-T`）**：`p4-parse-remote + route-a-ref-p4`（5 任务 + `COPIES 1,248 B` + `31 / 10,224 B` 池，F303 配合 `20K+20K` 5 域布局）。
- **G3-B 同域强对照（`L-T`）**：3 任务（`Sampler+Processor` 合并同域 + 独立 `Verifier` + 低优先级 `Publisher`）。

### 1.7 什么结果会推翻原解释（事前冻结的否证条件）
1. **串口饱和否证**：若 `H` 与 `L` 在 `app-protected-ref` 中的延迟/丢行/超时差异仅在 115200 串口输出饱和时出现，切换为精简输出（解除 `TX/OUT` 拥塞）后差距消失 → 优先归因为串口带宽与发布背压，**撤回**“混合隔离引起争用恶化”的解释。
2. **等量 CPU 负载否证（方案 §17）**：若 `L-CPU`（用本地计算补齐 `H` 的额外约 `121 μs` [F411] / `174 μs` [F303] 耗时，但不经跨域 RPC）复现出与 `H` 同幅度的 `RX` 超时、`line_drop`/`cmd_drop` 或 `Health` 迟滞 → 归因为纯 CPU 余量与优先级调度，**撤回**“跨 MPU 域 IPC/队列语义导致退化”的解释。
3. **旧请求挤压否证（方案 §17）**：若观测到 `Health` 查询 `RX` 超时并怀疑是“放弃的旧请求滞留队列占槽”，在错开 `Command`/`Health` 触发相位或切换 `depth=1` 对照后现象未按预测变化 → **撤回**“旧请求挤压”解释。
4. **F303 5 任务可行性否证（回检 G2 F02）**：若实装第 5 任务 `Parser` 后，F303 `H-T` 因非池静态状态突破 `0x2000_5000` 或在 `2 KiB` 任务栈下出现栈预警/溢出 → 修正 G2“路线 A 足以解锁 F303 第 5 个 4 KiB 域”的结论。
5. **跨负载迁移否证（G3-B，方案 §14）**：若 G3-A 观测到的拐点在 G3-B 关闭 `Publisher` 饱和后的独立周期 `Verifier` 上消失 → 限定结论仅适用于 UART 命令链，**不推广**至周期控制系统，且不进入 G4 外部系统复建。

### 1.8 独立留出验证负载
- `apps/app-an336-exp`（`Arm AN336 TrafficLight` 改编周期系统）严格留待 G3-A 复盘与预测冻结后使用，不参与任何 G3-A 调参。

---

## 2. 组件与权限契约

### 2.1 G3-A（`P4` 参考应用）主体契约
| 主体 | 调度主体与优先级 | 持有的状态 | 可见接口 | 硬件可写区 | 必须禁止的操作 | 可接受的失效影响 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **Command（调用者）** | 非特权任务 `pid=1, prio=1` | 原始行缓冲 `s.line`、收包/发包缓冲、请求序号 | `COMMANDS(Recv/Inspect)`、`OUT(Send)`、`RREQ/RREP`、`CONTROLS(Led/Pwm)`、`HEALTH(Heartbeat/Read/Diag)`、`APP(UartStats)`、`CLOCK(Sleep)` + `ParseService`（`H` 时含 `PREQ/PREP`） | 自身私有 MPU Arena（F411 8K / F303 4K） | 越界读写内核或其他任务 Arena；解析传输失败时触发 `CONTROLS` | 异常由内核故障停机；心跳超时触发看门狗复位 |
| **RX（有状态服务所有者）** | 非特权任务 `pid=2, prio=2` | `LineAssembler`、`input[64]`、`rx_gap_events`、`line_drops`、`command_drops` | `APP(Read/Stats)`、`COMMANDS(Send)`、`RREQ(Accept)`、`RREP(Reply)`、`LOG(Submit)`、`HEALTH(Heartbeat)`、`CLOCK(Sleep)` | 自身私有 MPU Arena（F411 4K / F303 4K） | 外部任务直接读取或复制 `RxPrivate`；未授权写 UART/控制外设 | 过载丢行/丢命令显式计数；`RREQ` 积压导致客户端超时 |
| **TX（输出排空）** | 非特权任务 `pid=3, prio=3` | `record[512]`、`len/sent` | `OUT(Recv)`、`LOG(Drain)`、`APP(Write/WaitTx)`、`HEALTH(Heartbeat)`、`CLOCK(Sleep)` | 自身私有 MPU Arena（F411 4K / F303 4K） | 读 UART、访问 `CONTROLS` 或其他任务数据 | 串口拥塞时阻塞 `OUT`，触发上游限流或 `LOG` 丢弃 |
| **Health（监控与看门狗）** | 非特权任务 `pid=4, prio=4` | `output[512]`、栈采样窗口、诊断状态机 | `HEALTH(Heartbeat/Feed/Read/Diag)`、`CLOCK(Now/Sleep)`、`APP(Stats)`、`COMMANDS(Inspect)`、`RREQ/RREP`、`LOG(Submit)` | 自身私有 MPU Arena（F411 8K / F303 4K） | 其他任何任务调用 `WatchdogFeed` | 成员失活时拒绝喂狗由硬件看门狗复位 |
| **Parser（`L` 本地安全 Rust）** | 沿用 `Command` 任务、栈与 `prio=1`（非特权） | 无持久化状态（纯函数） | `ParseService` 窄接口 `&[u8] -> ParseResult` | 硬件上共享 `Command` Arena（类型层仅见入参切片） | 任何 `unsafe`、内核/BSP/外设调用、访问宿主私有状态 | 长计算/panic 牵连 `Command`（依赖审查与有界输入） |
| **Parser（`H` 独立 MPU 任务）** | 独立非特权任务 `pid=5`，对照 `prio=0` 与 `prio=3` | 接收缓冲 `204 B`、回复缓冲 `16 B` | **仅限** `PREQ(RpcAccept)`、`PREP(RpcReply)`、`HEALTH(HeartbeatOwn)`、`CLOCK(ClockSleep)` | 独立私有 MPU Arena（F411 4K / F303 4K，栈 2 KiB 含 32 B guard） | 读写 `Command`/`RX`/`TX`/`Health` 内存；访问 UART/`CONTROLS`/`WatchdogFeed` | 硬件限制其写破坏范围；不保证时限或无连坐停机（受优先级/队列/全机故障策略影响） |

### 2.2 G3-B（`AN336` 独立周期系统）主体契约
| 主体 | 调度主体与优先级 | 持有的状态 | 可见接口 | 硬件可写区 | 必须禁止的操作 | 可接受的失效影响 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **Sampler（采样驱动）** | 非特权任务（高优先级周期源） | 离线轨迹游标、时间戳与采样序号 | `CLOCK`/`TIM2(RO)` + 业务处理接口（`L` 直调 / `H` RPC）+ 向 `Verifier`/`Publisher` 投递摘要 | 私有 MPU Arena | 篡改 `Verifier` 私有校验状态或直接写串口 | 采样超期记入 `skipped_samples` |
| **Processor（状态更新）** | `L` 沿用 `Sampler`；`H` 独立非特权 MPU 任务 | 路口状态机（受控状态） | 仅窄接口/RPC 接收传感器帧并返回新状态与摘要 | `L` 共享 `Sampler` Arena；`H` 独立 MPU Arena | 访问 `Verifier` 状态或 `Publisher` 串口 | 错误状态输出必须被独立 `Verifier` 检出 |
| **Verifier（独立校验者）** | **始终独立非特权 MPU 任务**（`L`/`H` 均独立） | 校验不变量状态、历史时间戳、统计计数 | 仅接收 `(seq, in_digest, out_state)` 与记录校验结果 | 独立私有 MPU Arena | 与 `Sampler`/`Processor` 共享可写数据区 | 数据超龄或调度延迟触发显式 `deadline_miss` / `stale_data` 计数 |
| **Publisher（低优先级发布）** | 独立低优先级非特权 MPU 任务 | UART 格式化缓冲与发布队列 | 仅接收状态帧并写 UART | 独立私有 MPU Arena | 抢占或阻塞 `Verifier` 校验链路 | 饱和时丢弃发布帧并计 `pub_drops`，不得导致 `Verifier` 漏检 |

### 2.3 保障来源分层说明
- **类型与语言层保证**：`cortexos-command-parser` / `cortexos-parse-service` 的 `#![no_std]`、`#![forbid(unsafe_code)]`、零外部依赖闭包、原始切片借用生命周期与 `Echo` 偏移安全检查（G1 `boundary_check.py` 已验）。
- **内核策略层保证**：`ServicePolicy` 按 PID/对象槽/操作位掩码鉴权、`CopyStaging::fits` 启动预检、`RpcTable` 单客户单在途与 `StaleRequest` 代次校验、全有或全无启动事务。
- **硬件层保证**：Cortex-M PMSAv7 MPU 非特权读写域隔离、32 B 栈底 `NoAccess` 保护区与硬件故障捕获。
- **依赖代码审查与业务契约**：`L` 与宿主共享硬件可写区、同栈及无 panic 终止性；`Command` 侧对 `LED`/`PWM` 的可信执行授权；全机故障停机策略（本轮不提供独立任务热重启）。

---

## 3. 运行设计

- **版本与平台**：分支 `exp/hybrid-isolation`（每批次记录完整 `source_sha`、`elf_sha256`、输入轨迹 `input_sha256`）；工具链 `rustc 1.92.0 (ded5c06cf 2025-12-08)`、`Release + LTO + codegen-units=1`；双板同步验证：**STM32F411RE**（`84 MHz`，2 WS + ART，`COM6`）与 **STM32F3DISCOVERY**（`72 MHz`，2 WS 无 ART，`COM24`）。
- **G3-A 试验矩阵**：
  - **F411RE（6 构型）**：`D0`（原 4 任务）、`L-U`、`L-T`、`L-CPU`（等量 CPU 对照）、`H-U`（`message-fixture` 5 任务）、`H-T (prio 0)`、`H-T (prio 3)`（外加 `depth=1` 定点复核）；
  - **F303DISCOVERY（5 可运行构型 + 1 链接负例）**：`D0`、`L-U`、`L-T`、`L-CPU`、`H-T (prio 0)`、`H-T (prio 3)`（基于 `f303-protected-p4.x` `20K+20K`），以及 `H-U` 链接溢出负例留档。
- **区组、随机种子与停止规则**：
  - 宿主/QEMU 回归全绿且硬件 MPU 实读核对通过后方可进入实机压测；
  - 实机压测每核心条件至少 `5` 个独立冷复位区组（先测 191/192/193 B 边界恢复，再按固定随机种子 `20261217` 生成确定性命令轨迹并测定共同可持续速率，随后覆盖 `25% / 60% / 90% / 超载` 及“精简输出解除串口饱和”对照）；
  - **停止与异常规则**：任何意外硬件复位、HardFault/MemManage、栈哨兵告警或功能语义错判立即终止该构型性能排名，完整保存串口与诊断日志并登记至 `findings.csv`；超时/丢弃/迟到样本**永远保留在统计分母中**。
- **计时与观测口径**：
  - G3-A：PC 主机端使用 `.NET Stopwatch` 记录单条命令“末字节发送 → 完整应答行接收”的端到端延迟，并扣除已知串口传输时间估算板端处理下界；同步解析每次压测结束后的 `STAT` 与 `health:` 行（零额外热路径日志侵入，确认 `log_drop == 0` / 预期请求总和守恒）。
  - G3-B：板端使用 `TIM2` 32-bit 1:1 周期计数器记录采样到处理与校验完成周期，测量窗外分批导出，确认 `trace_lost == 0`。
- **实际 MPU 映射与授权验证方式**：
  - 模拟器层：在 `tests/qemu_mpu` 新增 `P4` 5 任务正/反清单夹具（验证越权授予、池不足、5 任务 ID 冲突、栈溢出均在发布前或硬件层拦截）；
  - 真机层：独立诊断读回 `MPU->RBAR`/`RASR`（及 `MPU->CTRL`）并解码 5 任务真实有效访问区间，与 `Manifest` 预期权限集逐项比对（按方案 §12 将夹具与正式镜像分开留档）。
- **人时与成本分账**：在 `gates.csv` 与 G3 报告中按 **路线 A 专属 / 路线 B（⑤）专属 / 共用基础工具** 三列独立记账，并单独统计为第二个组件（G3-B `AN336`）复用选择接口所需修改的文件数与代码行数。

---

## 4. 复盘（待实测后填写，严禁事前预填）

### 4.1 G3-A 中途复盘与 G3-B 预测锁定（待 G3-A 完成后回填）
- G3-A 原始证据目录与 ELF 哈希清单：待回填
- G3-A 最小复现与最小反例（串口饱和对照 / `L-CPU` 等量计算对照 / `prio 0 vs 3` / F303 `20K+20K` 实装栈高水位）：待回填
- 基于 G3-A 锁定给 G3-B 的定量预测与周期截止期目标（须在 G3-B 采数前提交）：待回填

### 4.2 G3 最终复盘与 G4 门控决定（待 G3-B 完成后回填）
- G3-B 原始证据目录与反例核验结果：待回填
- 常规修复（路线 A `T` + 优先级/队列调优）后仍存在的残余差异：待回填
- 可迁移范围与不可迁移范围（E0–E3 证据定级）：待回填
- 下一步正式决策（进入 G4 外部系统复建 / 优先路线 A / 扩大路线 B / 仅保留工程工具并收敛）：待回填
