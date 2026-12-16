# G1 路线 A：容量核算与双板布局可行性报告（基线 `b38de93`）

- **依据**：[g0_baseline_manifest.md](g0_baseline_manifest.md) 中 `b38de93` 实测构建的 4 份 Release+LTO ELF 符号表、[config.rs](../../crates/cortexos-types/src/config.rs)、[f4_memory.rs](../../crates/cortexos-bsp/src/f4_memory.rs)、[f303_memory.rs](../../crates/cortexos-bsp/src/f303_memory.rs) 与 [reference_app_config.rs](../../apps/app-protected-ref/src/reference_app_config.rs)。
- **目标**：在不改写现有隔离语义的前提下，核算 **① 通信静态池与 `COPIES` 暂存** 及 **② F411RE / F303DISCOVERY 双板 PMSAv7 8 区布局** 对新增 `M6`（P3）与第 5 解析任务（P4）的可行性与调优上限，为后续 `{L, H} × {U, T}` 因子对照提供强基线（路线 A）。

---

## 1. 基线 ELF 静态内存占用实测（`b38de93`）

| 镜像 | Flash (B) | Kernel SRAM (B) | Kernel SRAM 区间 | 占 `kernel_ram` | 主要占比符号 |
| :--- | ---: | ---: | :--- | ---: | :--- |
| F411 `protected-reference` | 101,764 | 21,084 | `0x2000_0000..0x2000_5260` | 32.17% (of 64 KiB) | `channels::STATE` 11,528 B + `gate::COPIES` 4,100 B = **15,628 B (74.12%)** |
| F411 `protected-bench` | 87,464 | 21,064 | `0x2000_0000..0x2000_5248` | 32.14% (of 64 KiB) | 同上（复用统一生产池常量 `28 槽 / 9,824 B`） |
| F303 `protected-reference` | 96,956 | 21,060 | `0x2000_0000..0x2000_5248` | **85.69% (of 24 KiB)** | `channels::STATE` 11,528 B + `gate::COPIES` 4,100 B = **15,628 B (74.21%)** |
| F303 `protected-bench` | 82,836 | 21,032 | `0x2000_0000..0x2000_5228` | **85.58% (of 24 KiB)** | 同上（`MSP` 位于非连续 8 KiB CCM `0x1000_0000`） |

其余固定内核态大项（F411 / F303 均一致）：`scheduler::TASKS` `1,092 B`、`APP_TX_RING` `1,040 B`、`gate::SERVICES` `536 B`、`APP_RX_RING` `524 B`、`TIMEOUT_WHEEL` `520 B`、`IDLE_STACK` `512 B`、`gate::WAITS` `296 B`、`uarts::STATE` `292 B`、`STACK_SAMPLES` `196 B`。

---

## 2. ① 通信静态池与 `COPIES` 容量核算（U vs T）

### 2.1 消息载荷池（`channels::STATE`）
- 生产配置上限：[config.rs](../../crates/cortexos-types/src/config.rs) 已特化为 **`28 槽 / 9,824 B`**（`channels::STATE` 总计 `11,528 B`，其中 `1,704 B` 为通道/槽位/RPC/等待元数据）。
- 4 种配置的逻辑容量核算（与 `check.py --source .` 一致）：
  - `bench`（原有 M1–M5）：`11 槽 / 2,592 B` → **通过生产池**（基准镜像若按实际需求特化 `T`，载荷可减 **`-7,232 B`**）。
  - `bench_with_parser`（追加 M6 槽 8/9，关闭 `trace-counters`）：`14 槽 / 2,992 B` → **通过生产池**（特化 `T` 相对统一生产池可减 **`-6,832 B`**）。
  - `reference`（现有 4 任务）：`28 槽 / 9,824 B` → **刚好用满（0 余量）**。
  - `reference_with_parser`（P4 追加解析服务槽 12/13：`depth=2×192 + depth=1×16`）：**`31 槽 / 10,224 B`** → **超出生产池 `+3 槽 / +400 B`**，仅在实验/fixture 池（`37 槽 / 11,552 B`）或专配扩容池内可行。

### 2.2 阻塞发送暂存区（`gate::COPIES`）
- 当前固定配置：`NORMAL_MAX_TASKS (8) × 512 B = 4,096 B`（加 `4 B` RefCell 标记共 `4,100 B`）。
- **零语义变化强基线（路线 A 调优 `T`）**：由于 [wait.rs](../../crates/cortexos-types/src/wait.rs) 限制单 PID 同时至多 1 个阻塞等待，且各任务仅能向已授权通道/UART 发送，按任务实际最大阻塞发送尺寸特化可得：
  - **参考应用 4 任务**：`Command 512 B + RX 192 B + TX 512 B + Health 16 B = 1,232 B`（Log 仅轮询不阻塞），**无需引入任何借用即可净省 `2,864 B`（`-69.9%`）**；若 P4 增加第 5 解析任务（仅回复 16 B），总暂存为 `1,248 B`（仍省 **`2,848 B`**）。
  - **受保护基准 2 任务**：`Driver 512 B + Peer 512 B = 1,024 B`（若只计 M6 最大 192 B 则更小），净省 **`3,072 B`**。

---

## 3. ② 双板 PMSAv7 8 区布局可行性检查

当前生产受保护任务仅使用 **3 个 MPU 槽**（Flash RO + 私有 Arena RW + 栈底 Guard 无访问；`protected-bench` 另用第 4 槽映射 `TIM2` RO），仍有 **4–5 个空闲 MPU 槽**。真正的硬瓶颈不在 MPU 槽数，而在 **F303 40 KiB 主 SRAM 上的 2 的幂次对齐与空间切分**：

| 维度 | STM32F411RE（128 KiB SRAM） | STM32F3DISCOVERY（40 KiB SRAM + 8 KiB CCM） |
| :--- | :--- | :--- |
| **既有划分** | `kernel 64 KiB` + `user 56 KiB` + `MSP 8 KiB` | `kernel 24 KiB` + `user 16 KiB` + `CCM MSP 8 KiB` |
| **现有 4 任务布局** | `8K + 4K + 4K + 8K = 24 KiB`，另留 **`32 KiB` 未使用保留区** (`PROTECTED_DOMAINS[0]`) | `4 × 4 KiB = 16 KiB`（`0x2000_6000..0x2000_A000` **100% 占满，0 B 空闲**） |
| **P3（M6 复用 Peer）** | **直接可行**（`2 × 8 KiB`） | **直接可行**（`2 × 8 KiB`） |
| **P4 第 5 任务（`U` 未调优）** | **直接可行**（启用 `32 KiB` 保留区即可放 4K/8K 解析任务） | **4 KiB 域不可行**：`kernel_ram` 止于 `0x2000_5248`，再加 `+400 B` 池达 `~0x2000_53D8`，击穿 `0x2000_5000` 4 KiB 边界；剩余 `0x2000_5800..0x2000_6000` 最大仅能放下 1 个对齐 `2 KiB` 域 |
| **P4 第 5 任务（`T` 路线 A 调优后）** | 直接可行且内核静态 RAM 降至 `~18.6 KiB` | **4 KiB 域变为可行**：特化 `COPIES`（`-2,848 B`）后，`kernel_ram` 从 `21,060 B` 降至 **`~18,650 B < 20,480 B (0x5000)`**，精确释放对齐区间 `0x2000_5000..0x2000_6000`（完整 `4 KiB`）供第 5 MPU 任务使用（余量 `~1,830 B`） |

---

## 4. 对后续实验的直接结论（路线 A 阶段性交付）

1. **G2（P3 / M6）在双板上均无布局阻塞**：F411 与 F303 均可在当前生产池（`28 / 9,824`）和现有 `BENCH_DOMAINS` 下直接跑通 `D0 / L / W / H` 对照（前提是关闭占用槽 8 的 `trace-counters`）。
2. **F303 构成了路线 A 与路线 B 的天然交汇点**：在 F411 上增加第 5 MPU 任务很容易被宽裕 SRAM 掩盖；但在 F303 上，**如果不先做路线 A 的 `COPIES` 特化（常规优化 `T`），第 5 个标准 4 KiB MPU 任务在物理上无法对齐放入**。因此后续 P4 必须同时报告 `U` 与 `T`，严禁把未调优的静态预留当成硬件隔离的必然不可行性。
