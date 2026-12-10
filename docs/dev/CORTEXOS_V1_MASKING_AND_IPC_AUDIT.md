# CortexOS v1.0 中断屏蔽根因与 IPC/等待服务优化方向审计

- **审计日期**：2026-12-10
- **代码基线**：`v1.0.0`（`main @ ef94f10`）及 N22 终签归档（`71F52ACA`、`3F158DE1`）
- **定位**：承接 [CORTEXOS_V1_BASELINE_AND_BOTTLENECK_BRIEF.md](CORTEXOS_V1_BASELINE_AND_BOTTLENECK_BRIEF.md)，从源码调用链、临界区边界、ELF `.data/.bss` 实际字节与 N22 原始直方图直接定性：① 实时中断屏蔽的真实来源；② IPC/等待服务的资源裁剪与热路径降本方案，为 Phase 2 拆包及 Phase 3（`3B`、`3D`、`3C`）提供可执行设计输入。

---

## 一、中断屏蔽时间的真正来源（源码 + N22 实据核对）

### 1.1 屏蔽机制与中断优先级层级（`mpu-reference`）

在 `mpu-reference` 生产/计时配置中，内核临界区 `critical::free(|cs| ...)`（`src/task/critical.rs:9-33`）使用的是 **`BASEPRI = 0x10`**（`basepri_max::write(0x10)` + `dsb/isb`），而**不是**全局关中断 `PRIMASK`（仅 `pendsv.S:34,39` 的 outgoing 帧校验保存极短区段使用 `cpsid i`；非 `mpu-reference` 可信模式才退回 `PRIMASK`）。

F411（4-bit NVIC）实际优先级层级（`src/bsp/f411_interrupt_policy.rs:4-14`、`src/arch/cortex_m/startup.rs:124-126`、`startup_config.rs:4`）：

| 异常 / IRQ | 配置优先级 | 是否被 `BASEPRI=0x10` 屏蔽 | 角色说明 |
|---|---:|---|---|
| `USART2` (IRQ 38) | `0x00` | **否（可抢占一切 `free()` 临界区）** | 仅原子写 `APP_RX_RING`、清 `TXEIE`、挂起 `EXTI0`（`f411_nucleo.rs:835-894`） |
| `TIM5` (IRQ 50，仅计时版) | `0x00` | **否（可抢占一切 `free()` 临界区）** | LSE 硬件捕获（每 ~3.9 ms 一次，`f411_lse.rs:46-56`） |
| `SVCall` (EXC 11) | `0x10` | **是** | 外层单一 `free(|cs| ...)` 包裹整次系统调用（`protection.rs:1163`） |
| `EXTI0` (IRQ 6) | `0x20` | **是** | UART 延迟完成（`role=completion`，`f411_nucleo.rs:937`） |
| `SysTick` (EXC 15) | `0xFE`（有效 `0xF0`） | **是** | 1 kHz 系统节拍，内部依次进入 **4 个独立 `free()` 临界区**（`context.rs:65-79`） |
| `PendSV` (EXC 14) | `0xFF`（有效 `0xF0`） | **是** | `cpsid i` 校验/保存旧现场 + `free()` 调度选任务（`pendsv.S`、`scheduler.rs:994`） |

### 1.2 五项逐条核对结论

1. **`QueueSend Q2` 是否处于 `BASEPRI` 屏蔽区间？**
   - **是，100% 处于 `BASEPRI = 0x10` 屏蔽区间。**
   - 调用链：`SVCall` → `protection::dispatch`（`protection.rs:1163` 外层 `free(|cs| ...)` 置 `BASEPRI=0x10`）→ `dispatch_versioned` → `channels::send_in` → `send_inner` → `expire(cs, &mut waits, now)`（即 `Q2` 区间，`channel.rs:494-496`）。
   - 该临界区屏蔽 `SVCall / EXTI0 / SysTick / PendSV`，但允许 prio-0 的 `USART2` 与 `TIM5` 抢占。
2. **`TIMEOUT_WHEEL` 到期处理是否占据主要屏蔽时间？**
   - **否，不是主要开销来源。**
   - `TIMEOUT_WHEEL`（`scheduler.rs:838-848, 1723-1782`）在受保护模式下**只服务 `ClockSleep`**（保护服务等待超时全部在 `WAITS` 而不在时间轮里）。生产配置仅 4 个 worker，每 tick 仅遍历 1 个桶的 0–4 节点链表，耗时仅数十周期。
3. **`WaitTable` 解绑与辅助复制（`COPIES` 清理）是否位于临界区？**
   - **是，全部位于 `BASEPRI = 0x10` 临界区内**，且在三类入口重复出现：
     - `SysTick` → `protection::on_tick`（`protection.rs:870-872`）：`expire()` → `complete()` → `channels::discard()`（`channel.rs:137`：`COPIES[pid][..sending.len].fill(0)`）/ `uarts::discard()`（`uart_runtime.rs:148`：`COPIES[pid][..len].fill(0)`）→ `deliver()` → `uarts::after_expire()`；
     - 每次 `QueueSend / QueueReceive / Rpc* / Uart* / Signal*` SVC 内部均调用 `expire()` + `pump()`（`channel.rs:337` 清零 `COPIES`，`message.rs:333` `pop()` 清零 `bytes[start..start+len]`）；
     - `EXTI0` (`uarts::on_irq`, `uart_runtime.rs:262, 291-292`) 同样在 `free()` 内执行 `expire()` + `pump()` + `COPIES.fill(0)`。
4. **`SysTick` 与临界区的关系是什么？**
   - `SysTick` 优先级 `0xF0` 低于 `BASEPRI=0x10`，因此**不能抢占**任何内核临界区；
   - 但 `SysTick()`（`context.rs:65-79`）**自身每 1 ms 依次进入 4 个独立 `free(|cs| ...)` 临界区**：
     1. `soft_timer::on_tick(now)`（`soft_timer.rs:62-90`）：扫描 16 个空软件定时器槽；
     2. `protection::on_tick(now)`（`protection.rs:858-875`）：`WAITS` 到期清理 + `discard` + `deliver` + `uarts::after_expire`；
     3. `scheduler::tick_at(now)`（`scheduler.rs:824-898`）：运行计数 + `TIMEOUT_WHEEL` + 时间片 +（计时版）`timing::tick_masked()`；
     4. `msp::on_tick(now)`（`msp.rs:82-96, 102`）：**每 1 ms 用内联汇编扫描 32 个 MSP 栈字**。
   - **实证印证**：N22 120 s（120,000 ticks）归档中 `mask[systick].count == 479,995`（精确 `4.000` 次/tick）；而在无 `mpu-timing` 的纯净 `protected-bench` 中，仅空载 `SysTick` 总开销已达 **`~2,136 cy`（`25.4 μs`，占 2.54% CPU）**。
5. **N22 `77.93 μs`（`6,488 cy`）最大样本的具体执行路径是什么？**
   - **关键纠偏：四类正式 N22 负载中，最大中断屏蔽时间全部来自 `role=systick`，而非 `QueueSend` 或 `SVC`！**
   - 来自四份冻结 `frozen-metrics.json`（`runs/mpu-lse-load-hil/20261201-*/frozen-metrics.json`）的各上下文最大屏蔽周期：

| 负载 | `role=systick`（冠军） | `role=pendsv`（亚军） | `role=svc`（季军） | `role=completion` | 最高单次 SVC (`svc.largest`) |
|---|---:|---:|---:|---:|---|
| `normal` | **`6,288 cy`** (`75.52 μs`) | `5,350 cy` | `4,744 cy` | `1,176 cy` | `HealthRead` (`5,384 cy` / `66 μs`) |
| **`errors`** | **`6,488 cy` (`77.93 μs`)** | **`5,918 cy`** | `4,904 cy` | `1,170 cy` | `UartRead` (`5,542 cy` / `68 μs`) |
| `pressure` | **`6,246 cy`** (`75.01 μs`) | `5,724 cy` | `5,284 cy` | `2,714 cy` | `QueueReceiveBytes` (`5,956 cy` / `73 μs`) |
| `cts` | **`6,288 cy`** (`75.56 μs`) | `5,314 cy` | `5,270 cy` | `2,602 cy` | `QueueReceiveBytes` (`5,906 cy` / `72 μs`) |

   - **完整归因链条（解释为何 `systick` 飙至 `6,488 cy` 且常数时间 `pendsv` 也飙至 `5,918 cy`）**：
     1. `errors` 负载中，`mask[systick]` 的 `p99` 仅在 `[16, 31] μs`（479,995 样本里仅 **1 次**落在 `[64, 127] μs`），且常数时间 O(1) 的 `mask[pendsv]`（`p95 = [8, 15] μs`，完全不碰 `WAITS` / `TIMEOUT_WHEEL` / `COPIES`）也出现 **1 次** `5,918 cy`（`pressure` 中出现 26 次 `5,724 cy`）。
     2. `timing_mask_reference.S` 统计的是 `PRIMASK | BASEPRI` 并集区间的 `CYCCNT` 墙钟跨度；由于 `free()` 仅置 `BASEPRI = 0x10`，**未被屏蔽的 prio-0 `USART2`（ELF 静态界 `1,283–2,193+ cy`，`errors` 中还会触发 `record_rx_error` + `mark_gap_from_isr`）与 prio-0 `TIM5`（ELF 静态界 `1,331 cy`）会在 `SysTick` / `PendSV` / `SVC` 的临界区中段抢占执行，其耗时全部计入外层 `mask` 跨度**。
     3. 因此，`77.93 μs`（`6,488 cy`）样本的真实构成为：
        - **`SysTick` 最重临界区本体（`CS #2 protection::expire` / `CS #3 tick_at + tick_masked()` / `CS #4 msp::step` + `timing_mask_reference.S` 观测器）**：约 **`1,500–2,400 cy`**；
        - **中段叠加未屏蔽 prio-0 中断抢占（`USART2` 字节/错误突发 + `TIM5` LSE 捕获）**：约 **`+4,000–4,800 cy`**（与常数时间 `PendSV` 从 `~1,000 cy` 飙升至 `5,918 cy` 的 `+4,900 cy` 增量高度吻合）。
     4. **与 11-30 `QueueSend Q2`（`10,878 cy`）的区别**：生产四任务配置中只有 `command` 一个阻塞大载荷发送者，实际运行从未触发“3 个 512 B 发送者同 tick 到期”；但 11-30 合成实验证明，若未来多任务应用存在多个阻塞发送者，临界区内 `Q2` 的 `COPIES.fill(0)` 清理（`+4,609 cy`）仍会构成独立的真实屏蔽风险，必须与 `SysTick` 优化一并治理。

---

## 二、IPC 与等待服务的资源与性能优化方向

### 2.1 静态资源逐项审计：必需 vs 可裁剪 vs 结构浪费

通过 `arm-none-eabi-nm` 与 `arm-none-eabi-objdump -s -j .data` 核对 `3F158DE1` 镜像，发现三大决定性事实：

1. **`channels::STATE`（`13,268 B`，竟位于 `.data` 而非 `.bss`！）**
   - **惊人根因（`.data` 膨胀主凶）**：`objdump` 证实 `13,268 B` 中超过 **90%（`11,996 B`：`bytes[11552]` + `tags/extra/lengths`）全是 `0x00`**！仅仅因为 `Option<Channel>`（`bool` niche = `0x02`）、`Option<Sending>`（`0x02`）、`Option<Receiving>`（`0x04`）、`Option<Call>`（`Phase` niche = `0x04`）共约 **40 个非零 niche 字节**与 `11,552 B` 全零池合在同一个 `static STATE` 里，导致整块 **`13,268 B` 被迫落入 `.data`（白白双占 13.3 KiB Flash 并在每次复位拷贝 13.3 KiB）**！
   - **注**：同原因也把 `TASKS`（`1,060 B`）、`SERVICES`（`532 B`）、`TIMERS`（`324 B`）、`WAITS`（`256 B`）、`uarts::STATE`（`244 B`）全部拖入 `.data`，全镜像 **`15,788 B` `.data` 几乎全由 Rust `Option<T>` niche 导致**。
   - **容量冗余（遗留 CNC 尺寸）**：`message.rs:7-8` 硬编码 `POOL_BYTES = 11,552 B`、`POOL_SLOTS = 37` 是按旧 7 通道 CNC（`protected_app_config.rs:72-106`）算死的；生产 `protected-reference`（`reference_app_config.rs:65-91`）仅用 5 通道 **`9,824 B` / `28` 槽**（`1,728 B` / `9` 槽永不可达）；且 `MAX_SERVICE_OBJECTS = 16` 中仅定义 9 个对象（其中仅 5 个通道），`MessageBank.channels` 额外浪费 `11 × 52 B = 572 B`。
2. **`COPIES`（`4,100 B .bss`）**
   - `static COPIES: [[u8; 512]; MAX_TASKS=8]`（`protection.rs:94-95`）仅在任务**阻塞发送**时暂存载荷。
   - 核对四个生产 worker 源码（`rx_worker_services.rs:32`、`output_services.rs:62`、`tx_worker_services.rs:51`、`command_worker_services.rs:57`）：
     - `rx` 全部 `Wait::Poll`（从不阻塞发送）；`tx` 用 `Wait::Poll` + `UartWaitTx`（从不阻塞 `UartWrite`）；`health` 仅提交 `RREQ`（`depth=2` 对 2 客户端永不满）和 `LogSubmit`（`Wait::Poll`）；`Idle` 及 PID 5–7 不存在/不发送。
     - **全系统仅 `command` 1 个任务可能阻塞发送 `512 B`（实际需求 `512 B`，`3,584 B` / 87.5% 永不可达）**。
     - **架构级结论**：在无用户态 DMA 的静态 MPU 隔离模型下，**阻塞中的任务不可能执行任何指令，其私有 arena 在等待期间天然不可被任何其他任务篡改**（这正是 `Receiving` 不设 4 KiB 接收暂存池而直接保存 `(address, capacity, live)` 的前提，`channel.rs:30-37`）。因此 `COPIES` 可在两种策略间二选一：
       - **方案 A（零暂存，最激进）**：阻塞发送改为像 `Receiving` 一样保存 `(address, len, live)`，由 `pump()` 直接从阻塞发送者的私有 arena 拷贝到队列/接收者 → **`COPIES` 归零（立省 `4,100 B` RAM）**，并**彻底消除 `discard()` / `pump()` 中的 `COPIES.fill(0)`（直接消灭 `11-30 Q2` `+4,609 cy` 尖峰）**；
       - **方案 B（按应用裁剪暂存槽）**：若保留“提交即快照”语义，改为仅给声明为阻塞发送者的任务分配 `const` 槽位（`protected-reference` 仅 `1 × 512 B = 512 B`，立省 `3,584 B` RAM）。
3. **`TIMEOUT_WHEEL`（`4,104 B .bss`）**
   - **惊人根因**：`heads / tails: [Option<usize>; 256]`（`scheduler.rs:78-79`）在 32 位 ARM 上每个 `Option<usize>` 占 **`8 B`**（4 B tag + 4 B value，无 niche），`256 × 2 × 8 B = 4,096 B`！
   - 而任务 PID 在 `MAX_TASKS ≤ 255` 时仅需 **`1 B`（`u8`，`0xFF` 为空）**！仅改 `Option<usize>` → `u8` 就在保持 256 桶不变的前提下**立缩 8×（`4,104 B → 520 B`，省 `3,584 B` RAM）**；若进一步按 `3D` 声明式配置裁剪桶数至 `32/64` 桶（或 `MAX_TASKS ≤ 8` 时用扁平 8 项数组），可缩至 **`72–136 B`（-97%）**。

#### 资源裁剪汇总表（面向 `protected-reference`）

| 静态对象 | 现状 (RAM / Flash) | 生产真实必需 | 建议裁剪与重构方案 | 预期节省 |
|---|---|---|---|---|
| `channels::STATE` | `13,268 B` RAM + **`13,268 B` Flash (`.data`)** | 5 通道 `9,824 B` / `28` 槽（`OUT`/`LOG` 深度可按需配） | ① 拆分纯零 `POOL_BYTES` 到 `.bss`（或消去 `Option` niche）<br>② 按应用 `3D` 清单生成精确 `SLOTS/BYTES/CHANNELS` | **Flash -13.3 KiB**<br>**RAM -2.3 KiB+**（若 `LOG` 缩至 4×512 B 再省 2 KiB） |
| `COPIES` | `4,100 B` (`.bss`) | 仅 `command` 1×512 B（或 0 B） | 方案 A：改为 `(address, len, live)` 零拷贝暂存；或方案 B：按阻塞发送者精确配槽 | **RAM -3.6 ~ -4.1 KiB**（且消去 `Q2` 清零尖峰） |
| `TIMEOUT_WHEEL` | `4,104 B` (`.bss`) | 仅 4 worker `ClockSleep` | `Option<usize>` (`8 B`) → `u8` (`1 B`) + 按应用配置桶数（32/64 桶） | **RAM -3.6 ~ -4.0 KiB** |
| `CNC_TX/RX_RING` | `1,564 B` (`.bss`) | **0 B（死链残留）** | Phase 2 BSP 按板/应用裁剪 | **RAM -1.56 KiB** |
| 其余 `.data` 元数据 | `~2,520 B` RAM + Flash | 必需（但可压缩 `MAX_TASKS/OBJECTS`） | 消去 `Option` niche 迁回 `.bss` + `MAX_TASKS=5` / `OBJECTS=10` | **Flash -2.5 KiB**<br>**RAM -0.8 KiB** |
| **合计可释放** | `28.4 KiB` RAM / `123.6 KiB` Flash | — | 结合 `3D` 启动装配代码消除（`-19 KiB` Flash） | **Flash -34+ KiB (-28%)**<br>**RAM -11.9 ~ -14.5 KiB (-42%~-51%)** |

---

### 2.2 重复状态检查与冗余内存写清理（`M2` `554 cy` / `M3-0B` `2,196 cy` / `M5` `10,990 cy` 的源码根因）

源码逐行审计直接解释了为何 0 字节 `QueueSend` 高达 `2,196 cy`（`4×` 于 `ClockNow` `554 cy`）且 `QueueReceive` 字节斜率（`2.07 cy/B`）几乎是发送（`1.25 cy/B`）的两倍：

| 热点位置 | 源码位置 | 发现的重复检查 / 冗余操作 | 估算周期浪费 | 优化方向 |
|---|---|---|---|---|
| **1. `domain.valid()` 重复 4+ 次/SVC** | `user_buffer.rs:33,39`<br>`domain.rs:82,92`<br>`protection.rs:1012,1205` | `Domain` 在启动时已冻结验证，但 `validate()` 先调 `domain.valid()`，紧接着 `domain.writable()` 又调一次 `self.valid()`；每次带载荷 SVC 检 request+payload+stack 共执行 **5 次** `domain.valid()` | `~120–200 cy`/SVC | 启动冻结后用类型保证 `ValidatedDomain`，运行期仅做 `arena.contains` + `guard` 边界比较 |
| **2. 立即路径二次 `copy_packet_in` 重复校验** | `channel.rs:172-198, 755→772`<br>`rpc_runtime.rs:153→177`<br>`uart_runtime.rs:449→475` | 调用方刚执行完 `user_buffer::validate`，同一临界区内又调 `copy_packet_in` 重新查 `TASKS` 取 `Domain` 并**重跑一遍 `user_buffer::validate`** | `~150–250 cy`/次 | 区分“当前任务立即写（已验，直接 `copy_validated`）”与“延迟唤醒写（`pump` 中用已校验描述符）” |
| **3. `send_inner` / `receive_format` 多次借用 `STATE`/`WAITS` + 重复检验** | `channel.rs:456-588`<br>`channel.rs:635-719` | ① `send_inner` 2 次借 `STATE`、2 次借 `WAITS`、2 次查 `waits.ticket(pid)`（第 2 次在单核掩码下恒为 false）、`bank.send` 复查 `limit`/`mailbox`；<br>② `receive_format` **3 次借 `STATE`**，且**无条件调用 `pump()` 两次**（进入一次 + `consume()` 内一次）；<br>③ 两者无论是否唤醒他人都**无条件调用 `request_preemption_if_needed_in(cs)`**（再次借 `TASKS`） | `~400–650 cy`/次 | 合并为单次 `STATE`/`WAITS` 借用；将 `channel.rpc_bound` 与 `limit` 缓存在对象表；仅在确实唤醒了更高优任务时才触发 `request_preemption` |
| **4. 每次 `pop()` / `mailbox_take()` / `discard()` 全载荷 `.fill(0)`** | `message.rs:333, 424`<br>`channel.rs:137, 337`<br>`uart_runtime.rs:148` | 每次 `QueueReceive` 除拷贝外还对 `bytes[start..start+len].fill(0)`（直接把 512 B 接收斜率从 `1.25` 拉高到 `2.07 cy/B`）；`discard()` 在临界区内清零 `COPIES` 造成 `Q2` `+4,609 cy` | 512 B Recv **`~420 cy`**；3×512 B 到期 **`~3,500+ cy`** | `MessageBank` 槽位受内核隔离不暴露给用户态，接收出队时只需重置 `len=0/tag=0`（下次写入前用户无法读到残留）；或仅在显式安全擦除模式下开启 `.fill(0)` |
| **5. `rpc::submit` 缺少直通交付 + `pump_replies` 线性扫描** | `rpc_runtime.rs:97-103, 259-300` | `send_inner` 已有空队列直通接收者（省去 `bank` 中转），但 `rpc::submit` 仍固定“拷贝入 bank → `pump` 拷贝出 bank → `pop` 清零”（单次 64 B RPC 往返经历 **4 拷贝 + 2 清零 = 6 遍内存遍历**）；`pump_replies` 遍历 `0..MAX_TASKS` | `~600–1,000 cy`/RPC RTT | 为 `rpc::submit` / `rpc::reply` 补齐直通交付（类似 `send_inner:511-533`），并用位掩码 `reply_wait_mask` 替代全任务循环 |
| **6. 请求参数 20 B 栈结构体二次解码 + `SVC` Flash 指令回读** | `protection.rs:1010-1026, 1210-1214` | 每次 SVC 都在 Flash 读 `*(pc-2)==0xDF01` 并从用户栈拷贝 16–20 B 请求结构再 `Request::decode`（4 个寄存器 `r0..r3` 未充分利用；常用调用如 `ClockNow`、`SignalGive`、`QueueInspect` 甚至可以零内存拷贝直传寄存器） | `~150–300 cy`/SVC | 在 Phase 3 演进 ABI v2 时，将高频热路径（`ClockNow` / `Signal` / `QueueSend(ptr,len,tag)`）直接塞入 `r0..r3`（或 `r4/r5`），免去请求结构拷贝与 `validate` |

### 2.3 哪些清理操作可以调整执行位置（压低最坏中断屏蔽时间）

1. **消除 `SysTick` 的 4 次割裂临界区与每毫秒 32 字 MSP 扫描**：
   - `msp::on_tick(now)` 根本不需要每 1 ms 跑一次（全栈 2,048 字 64 ms 就能扫完一轮，而健康报告周期是 5,000 ms、门槛是 10,000 ms！）；改为**每 16–32 ms 推进 1 步**或移至 **Idle 线程 / Health 任务**按需采样，立即把常规 `SysTick` 屏蔽次数从 4 次减至 2 次、空载 CPU 占比从 `2.54%` 压至 `< 0.8%`；
   - `soft_timer::on_tick` 增加原子 `ACTIVE_COUNT == 0` 快路径（无软定时器直接跳过 `free()`，在 `protected-reference` 零成本）。
2. **拆分 `expire()` 调用时机（避免每次 `QueueSend/Recv` 热路径全表扫描）**：
   - 在 `WaitTable` 中维护 `earliest_deadline: Option<u32>`（一个 `u32` 标量！）：仅当 `has_pending() && earliest_deadline.is_some_and(|d| reached(now, d))` 时才进入 `expire()` 扫描循环；99.9% 的正常 `QueueSend/Recv` 与 `SysTick` 只需 **1 次整数比较**即可跳过整段 `expire()`！
3. **消除临界区内的 `COPIES.fill(0)` 与 `MessageBank::pop().fill(0)`**：
   - 按 2.1 方案 A 取消阻塞发送暂存拷贝后，`Q2` 到期解绑退化为纯元数据修改（几十字周期），彻底根除 `11-30` 中 `+4,609 cy` 的到期清理尖峰；即便保留安全擦除需求，也可以改为槽位归还前的惰性清零或后台零化。
4. **控制 `BASEPRI=0x10` 与 prio-0 抢占叠加**：
   - 明确 `USART2` prio-0 ISR 仅做极简单字节收发（单次 `record_rx_error` 的 8 次 `fetch_update` 原子循环 [`f411_rx_errors.rs:26-64`] 可改为单次 `fetch_add` / 非原子单写者普通读写，因仅 `USART2` ISR 写该结构体，可大幅压缩 `errors` 场景下的 prio-0 抢占耗时）；
   - 将 `mpu::activate` 改为编译期预计算 `(RBAR, RASR)` 差量写入（`3D`），将切域从 `202 cy` 压至 `~40 cy`，进一步缩短 `PendSV` 路径。

---

## 三、综合预期收益（Phase 2 → Phase 3 量化目标）

| 指标 | v1.0 实测基线 | 落地上述优化后预期目标 | 主要依托阶段 |
|---|---:|---:|---|
| 生产 Flash 加载量 | `123.6 KiB` | **`~80–90 KiB`**（-27%~-35%） | `3B`（`.data→.bss` `-15 KiB`）+ `3D`（启动装配 `-19 KiB`） |
| 内核静态 RAM | `28.4 KiB` | **`~14–16 KiB`**（-45%~-50%） | `3B`（`TIMEOUT_WHEEL`/`COPIES`/`CNC`/`STATE` 裁剪） |
| `mpu::activate` (3 域) | `202 cy` (`2.40 μs`) | **`~35–50 cy`** (`~0.5 μs`) | `3D` 编译期 `(RBAR, RASR)` 表 |
| `QueueSend / Recv` (0 B) | `2,196 / 2,250 cy` | **`~900–1,200 cy`**（-50%） | 去重复校验 + 合并借用 + `earliest_deadline` + 去 `.fill(0)` |
| 跨域 64 B RPC RTT | `10,832 cy` (`129 μs`) | **`~4,500–6,000 cy`** (`~55–70 μs`) | RPC 直通交付 + 上述 SVC/MPU 减负 |
| 空 `1 kHz SysTick` 开销 | `~2,136 cy` (`2.54%` CPU) | **`< 600 cy`** (`< 0.7%` CPU) | 跳过空 `soft_timer` + 降频 `msp::step` + `earliest_deadline` |
| 最坏 `SysTick` / 临界区屏蔽 | `77.93 μs`（含 prio-0 叠加） | 自身屏蔽 **`< 25 μs`**（含叠加 `< 45 μs`） | 消去 `Q2` 擦除 + 精简 `SysTick` + 轻量化 `record_rx_error` |
