# CortexOS v1.0 轻量决策级性能与 TCB 基线简报（Phase 1 收口）

- **制定日期**：2026-12-10
- **代码基线**：冻结锚点 `v1.0.0`（`main @ ef94f10`），增量基准分支 `feat/v2-p0-light-baseline`
- **目标硬件与工具链**：STM32F411RE Nucleo（Cortex-M4F，84 MHz HCLK，Flash 2 WS + ART，Release `opt-level=3, lto=true`）
- **生产零侵入校验**：增量加入 `mpu-bench` 后重编 `protected-reference`（Release），`text / data / bss` 与 `v1.0.0`（`3F158DE1`）**逐字节一致**（`107,804 / 15,788 / 12,616 B`）；实机采数完成后已将 F411 恢复回 `3F158DE1` 并通过 `PING / ECHO / STAT` 冒烟确认。
- **定位与止步边界**：本简报遵循 Phase 1 轻量摸底原则，仅用于证明 v1.0 内核初步有效、定位核心开销来源，并为 **Phase 2（6 层积木式 Workspace 拆包）** 与 **Phase 3 核心创新（`3B` TCB 瘦身与驱动下沉、`3D` 声明式配置与自动 MPU 布局）** 提供精确靶点；不扩展重型评测矩阵。

---

## 一、核心结论速览

1. **隔离可运行且高度确定**：`protected-bench` 在 F411 实机连续 3 轮 22 项指标**100% 比特级一致**（`bad_seq=0`，`DWT : TIM2 = 80,014 : 80,014` 精确 1:1），硬件 `TIM2` 中断到非特权高优任务唤醒的端到端延迟为 **`2,040 cy`（`24.29 μs`；扣除 bench 第 4 MPU 区域 `+79 cy` 后生产净值 `1,961 cy` / `23.35 μs`）**，全 500 样本零抖动。
2. **拷贝路径的瓶颈不是内存拷贝，而是固定管理壳子**：`QueueSend` 在 `0 B` 载荷时已耗 **`2,196 cy`**，而拷贝 `512 B` 仅增加 `+642 cy`（`1.25 cy/B`）——**512 B 发送中 77.4% 的周期花在固定 SVC/句柄/窗口校验与队列账本上**；同时无 `mpu-timing` 探针的真实 `QueueSend`（`2,196–2,838 cy`）比 N22 探针版 `B1`（`5,585–7,279 cy`）快 **2.5×**。
3. **MPU 切换与系统调用壳子存在明显降本空间**：生产 3 区域 `mpu::activate` 每次切换耗 **`202 cy`（`2.40 μs`）**（每次运行时都关 MPU、清 8 槽并重新编码 `RBAR/RASR`）；空载最小授权 SVC（`ClockNow`）耗 **`554 cy`（`6.60 μs`）**；跨非特权域 `64 B` RPC 往返耗 **`10,990 cy`（min）/ `11,608 cy`（p50）**（生产净值 **`129.0 / 136.3 μs`**），直接决定了 `3B` 非特权驱动下沉必须采用批处理或先压降固定 IPC 成本。
4. **TCB 静态体积高度集中且可大幅瘦身**：生产镜像 `123,592 B` Flash 中，运行期启动装配与校验占 **`19.0 KiB`（15.4%）**，是 **`3D` 编译期声明式生成**的直接靶点；`28,408 B` 内核静态 RAM 中，`services-ipc-wait` 占 **62.9%（`17,868 B`）**，仅 `channels::STATE` 就以 `.data` 形式双占 Flash 与 RAM 各 **`13,268 B`**，另有 `1,564 B` 旧 CNC 串口环残留死链。

---

## 二、表 1：运行时性能基线对照（84 MHz，cycles / 标称 μs）

> **口径说明**：所有 μs 按 `cycles / 84.0` 标称换算；`protected-bench` 为每项 500 样本 × 3 轮归档（`runs/v2-p0-baseline/protected-bench-clean/run_01..03.log`），`Trusted bench` 为每项 1,000 样本 × 3 轮归档（`runs/v2-p0-baseline/trusted-bench/20261210_161752/`）。`protected-bench` 映射了第 4 个只读 `TIM2` MPU 区域（实测单次切换增量 `+79 cy`），表中对含上下文切换的指标同时列出**实测值**与**生产净值（扣 `79 cy`/次切换）**。Track B 列预留给仓外 FreeRTOS 轻对照工程回填。

| 类别 / 编号 | 指标项（口径） | Trusted (`bench`) | Native MPU (`protected-bench`) | 隔离倍率 / 净差值 | Track B: FreeRTOS Std | Track B: FreeRTOS-MPU v2 |
|---|---|---:|---:|---:|---:|---:|
| **C0** | 空探针校准（`DWT` / `TIM2` 连续读） | `1 cy`（DWT） | DWT `1 cy`；TIM2 特权/非特权 `4 cy`（max `8 cy`） | 底噪 `4 cy`（`0.05 μs`） | _待填_ | _待填_ |
| **M1a/b** | `mpu::activate` 纯硬件重装（3 生产域 / 4 bench 域） | N/A | **`202 cy`**（`2.40 μs`） / `281 cy`（`+79 cy`/域） | `~80 cy`/区域 | N/A | _待填_ |
| **M1c** | 上下文切换 / 跨任务信号抢占唤醒 | `ctxsw p50=520 cy`（`6.19 μs`）<br>`sem_wake avg=1,045 cy`（`12.44 μs`） | `signal_wake min/p50=2,684 cy`（avg `2,763`, p95 `2,688`）<br>生产净值：**`2,605 cy`（`31.01 μs`）** | 相对 `sem_wake` **2.49×**（`+1,560 cy`） | _待填_ | _待填_ |
| **M2** | 最小授权 SVC 往返（`ClockNow`，0 拷贝、0 阻塞） | N/A（函数直调） | `min/p50/p95=554 cy`（`6.60 μs`），avg `566 cy` | 纯 SVC 校验与授权壳 **`554 cy`** | N/A | _待填_ |
| **M3-0B** | 受控消息队列 `Send / Recv`（`0 B`，`Wait::Poll`） | `queue_e2e 1,043 cy`（注 1） | Send `p50=2,196 cy`（`26.14 μs`）<br>Recv `min=2,250 cy`（`26.79 μs`） | 0 字节固定壳共 **`4,446 cy`** | _待填_ | _待填_ |
| **M3-64B** | 受控消息队列 `Send / Recv`（`64 B`，`Wait::Poll`） | — | Send `p50=2,334 cy`（`+138 cy`, `2.16 cy/B`）<br>Recv `min=2,472 cy`（`+222 cy`, `3.47 cy/B`） | 发送/接收净增 `138 / 222 cy` | _待填_ | _待填_ |
| **M3-192B** | 受控消息队列 `Send / Recv`（`192 B`，`Wait::Poll`） | — | Send `p50=2,478 cy`（`+282 cy`, `1.47 cy/B`）<br>Recv `min=2,712 cy`（`+462 cy`, `2.41 cy/B`） | 发送/接收净增 `282 / 462 cy` | _待填_ | _待填_ |
| **M3-512B** | 受控消息队列 `Send / Recv`（`512 B`，`Wait::Poll`） | — | Send `p50=2,838 cy`（`+642 cy`, `1.25 cy/B`）<br>Recv `min=3,312 cy`（`+1,062 cy`, `2.07 cy/B`） | **77.4%**（Send）/ **67.9%**（Recv）为固定非拷贝开销 | _待填_ | _待填_ |
| **M4** | **硬件 `TIM2` IRQ → 高优任务唤醒（4 段拆解）** | `ISR→Task`: min `847` / avg **`905 cy`**（`10.77 μs`，不含 ~34 cy 入中断） | ① 硬件入中断 **`34 cy`**（`0.40 μs`）<br>② ISR 解阻塞 **`836 cy`**（`9.95 μs`）<br>③ 退中断+PendSV+MPU **`1,170 cy`**（净 `1,091 cy`）<br>④ **端到端 E2E `2,040 cy`**（净 **`1,961 cy` / `23.35 μs`**） | 同口径（②+③ 净 `1,927 cy`）相对 Trusted **2.13×**（`+1,022 cy`） | _待填_ | _待填_ |
| **M5** | **跨非特权域 `64 B` RPC 完整 RTT**（4 SVC + 2 切域） | N/A | `min=10,990 cy` / `p50=11,608 cy` / `avg=11,914 cy`<br>生产净值：**`10,832 cy`（`128.95 μs`）** / `p50 136.31 μs` | 与 `4×Queue64B + 2×切域` 模型误差 `< 0.1%` | N/A | _待填_ |
| **M6** | 关中断 / 最坏 SVC / 背景中断成本汇总 | `SysTick`（从 M2/M1c `max-min` 观测）：`~530 cy`（Trusted） | N22 路线 1 物理上界（`71F52ACA`）：<br>• 连续关中断 **`77.93 μs`**（≤100 μs）<br>• 单次 SVC 自身 **`80.88 μs`**（≤100 μs）<br>• 可运行调度等待 **`8,458.87 μs`**（≤20 ms）<br>• 空 `1 kHz SysTick` 实测 **`~2,136 cy`（`25.4 μs`，占 2.54% CPU）**<br>• 单次 `USART2 TXE` ISR 实测 **`~746 cy`（`8.88 μs`）**（注 2） | 探针 `B1`（`5,585 cy`）相对无探针 `M3-0B`（`2,196 cy`）含 `~3,389 cy` 探针开销；3 项到期清理 `Q2` 实增 **`+4,609 cy`** | _待填_ | _待填_ |

> **附：Trusted `bench` 其余参考项（F411 Release 3 轮）**：`mutex_lock_unlock = 40 cy`（`0.48 μs`），`mutex_waiter_wake = 1,573 cy`，`PI enter / exit = 1,773 / 2,543 cy`，`queue_wake = 843 cy`，`sleep_1tick_extra = 1,155 cy`，`soft_timer_to_task = 815 cy`，`scheduler_scale (2 / 8 / 32 tasks) = 496 / 497 / 497 cy/sw`（严格 O(1)，相比 4 月历史基线因内核演进上浮 ~150–240 cy 但常数复杂度保持完好）。
> **注 1**：Trusted `queue_end_to_end_latency` 测量的是 4 字节元素跨任务发送+唤醒+接收（含一次上下文切换）；`M3` 测量的是非阻塞有界复制与跨保护域校验的载荷梯度。
> **注 2**：`USART2 TXE` 单次 ISR 抢占成本（`~746 cy`）由首轮未加 `12 ms` 串口排空等待的对照组（`runs/v2-p0-baseline/protected-bench-v3/`）中 `c0_tim2_unpriv_pair max - p50 = 750 - 4` 与各项 `p95 - p50 = 744..766 cy` 一致互证得出。

---

## 三、表 2：静态 TCB、Flash/RAM 与 `unsafe` 耦合画像（Step 1.1 摘要）

完整 Top 15 符号与文件明细见 [CORTEXOS_V1_TCB_PROFILE.md](CORTEXOS_V1_TCB_PROFILE.md)（脚本 [analyze_tcb_profile.py](../../scripts/bench/analyze_tcb_profile.py)，单测 4/4 通过）。

### 3.1 镜像体量对照（`arm-none-eabi-size`）

| 镜像配置（F411 Release） | `.text` (B) | `.data` (B) | `.bss` (B) | Flash 加载量 (B) | 内核静态 RAM (B) | Track B 坐标 |
|---|---:|---:|---:|---:|---:|---:|
| `protected-reference`（`3F158DE1` 生产） | 107,804 | 15,788 | 12,616 | **123,592** | **28,404**（跨度 28,408） | _FreeRTOS-MPU v2 待填_ |
| `protected-bench`（`47EF31E2` 基准） | 96,420 | 15,792 | 12,616 | 112,212 | 28,408 | — |
| `bench`（`9d1c42` 可信基准） | 75,344 | 5,912 | 47,044 | **81,256** | 52,956（含 32 任务大栈） | _FreeRTOS Std 待填_ |

### 3.2 `protected-reference`（`3F158DE1`）分层资源与 `unsafe` 分布

| 架构分层 | Flash (B) | Flash 占比 | 静态 RAM (B) | RAM 占比 | Rust LOC | ASM LOC | `unsafe` 处 | 关键发现 |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| `isolation-svc` | 32,148 | **26.0%** | 608 | 2.1% | 3,029 | 0 | 26 | `create_boot_system_with_health` 占 `11,658 B`、`__cortexos_memory_fault` 占 `6,154 B` |
| `services-ipc-wait` | 30,546 | **24.7%** | 17,868 | **62.9%** | 3,770 | 0 | 12 | `channels::STATE`（**`13,268 B .data`** 双占 Flash+RAM）+ `COPIES`（`4,100 B .bss`） |
| `workers-reference` | 25,090 | 20.3% | 0 | 0.0% | 3,422 | 0 | 1 | `protected_startup::initialize` 占 **`7,340 B`**（启动装配） |
| `core-sched` | 10,340 | 8.4% | 6,586 | **23.2%** | 4,024 | 0 | 48 | `TIMEOUT_WHEEL`（`4,104 B`）+ `TASKS`（`1,060 B`） |
| `core-std-panic` | 9,852 | 8.0% | 0 | 0.0% | 0 | 0 | 0 | `core::fmt` 格式化开销（`Formatter::pad` `1,610 B` 等） |
| `bsp-platform-drv` | 9,076 | 7.3% | 1,760 | 6.2% | 4,565 | 0 | 83 | F411 自身仅 14 处 `unsafe`；其余 66 处来自 F103/F303/F407 |
| `services-health-diag` | 3,986 | 3.2% | 0 | 0.0% | 966 | 0 | 0 | 纯 Safe Rust |
| `arch-cm-mpu` | 1,018 | 0.8% | 8 | 0.0% | 1,002 | 291 | 40 | 核心硬件层极其精悍，仅 `1.0 KiB` Flash |
| `cnc-legacy-residue` | 14 | 0.0% | **1,564** | **5.5%** | 2,382 | 0 | 1 | **死链残留**：`CNC_TX_RING`（1,040 B）+ `CNC_RX_RING`（524 B） |
| `probes-timing-bench` | **0** | 0.0% | **0** | 0.0% | **9,556** | 144 | **219** | 占全仓 **50.5%** `unsafe` 与 28.9% LOC，生产镜像零链接 |
| `other` | 1,522 | 1.2% | 10 | 0.0% | 387 | 0 | 4 | 启动胶水与元数据 |
| **合计** | **123,592** | 100% | **28,404** | 100% | **33,103** | **435** | **434** | `Cargo.toml` 含 **23** 个 feature；`src/main.rs` 42 模块中 **41** 个靠 `#[cfg]` 门控 |

---

## 四、定量瓶颈归因与 Phase 2 / Phase 3（聚焦 `3B` / `3D`）精准靶点

### 4.1 Phase 2（积木式 6 层单向 Workspace 拆包）Top 3 靶点

1. **剥离探针与基准巨石**：将 `probes-timing-bench`（`9,556 LOC`、`219` 处 `unsafe`）与 `workers-reference` / `cnc-legacy-residue` 移出内核 crate 迁至 `apps/`，使生产核心仓库的 `unsafe` 审计面立即从 `434` 处腰斩至 F411 实际生产的 **~140 处**，并彻底清除 `1,564 B` CNC 串口环死链。
2. **用编译期依赖边界替代 23 个 feature / 41 处 `#[cfg]`**：按 `cortexos-core` → `cortexos-arch-cm` → `cortexos-isolation` → `cortexos-services` → `cortexos-bsp` → `apps/` 冻结 6 层单向依赖，并抽离 `IsolationPolicy` Trait，为同一套调度核上可插拔对比 `Trusted` / `StaticMpu` / `Subregion/DynamicMpu` 铺平道路。
3. **隔离测试与生产通道编译边界**：拆包过程中保持 86 套件 `host_tests`、双 Profile QEMU、多板构建与 F411 `protected-reference` 全绿，零语义回归。

### 4.2 Phase 3 核心突破口一：`3B`（TCB 最小化与非特权驱动下沉）

实测数据给出了极其清晰的工程边界：
- **内核 RAM 瘦身可立省 ~18 KiB+（> 63%）**：
  1. 将 `channels::STATE`（`13,268 B`）由非零初始化 `.data` 改为零初始化 `.bss`（加按需 init）并按应用配置裁剪通道数，**单点即可同时削减 13.3 KiB Flash 与大幅压缩 RAM**；
  2. `COPIES`（`4,100 B`）与 `TIMEOUT_WHEEL`（`4,104 B`）改为按工作负载参数化生成（小系统可从 256 槽时间轮缩至 32/64 槽）；
  3. 移除 `CNC_TX/RX_RING` 死链（立省 `1,564 B` RAM）；
  4. 生产核心代码可审计 TCB 聚焦到 `core-sched + arch-cm-mpu + isolation-svc`（当前约 `43.5 KiB` Flash、`7.2 KiB` RAM、`114` 处 `unsafe`）。
- **非特权驱动下沉（User-space Driver Offloading）的可行性与前置条件**：
  - 当前跨保护域单次 `64 B` RPC RTT 为 **`129–136 μs`**（最大吞吐约 `7.3 kRPC/s`），若直接将逐字节中断驱动下沉为用户态 RPC，高速串口/SPI 会触顶；
  - **正确演进路径**：先将 `QueueSend/Recv` 的 `~1,650 cy` 固定非拷贝开销（`channels::send_inner` / `pump` / 窗口校验）与 `mpu::activate` 的 `202 cy` 压降 50%+，再结合**基于私有 MMIO 区域映射 + 轻量事件通知（`M4` 唤醒仅 `23.35 μs`，可压至 `< 12 μs`）+ 批量环缓冲**，把 `UART` / `LED` / `PWM` 驱动移出特权核（可再从特权 TCB 剔除 `bsp-platform-drv` 中 `~5–8 KiB` 驱动与 `14` 处板级 `unsafe`）。

### 4.3 Phase 3 核心突破口二：`3D`（声明式积木配置与自动 MPU 布局生成）

实测数据直接证明 `3D` 兼具**学术创新性**与**显著硬指标收益**：
- **编译期消除 `19.0 KiB` 运行期装配与校验代码（Flash -15.4%）**：`create_boot_system_with_health`（`11,658 B`）+ `protected_startup::initialize`（`7,340 B`）+ `plan_boot_locked`（`2,104 B`）合计 **`21.1 KiB` Flash** 全部用于运行期拼接和校验静态不变的域、对象、权限矩阵与栈布局；改为声明式清单 + `const` / proc-macro / `build.rs` 代码生成后，可编译期静默验算 2 的幂对齐、重叠、越界与授权闭环，运行期近乎零代码。
- **预计算 `(RBAR, RASR)` 寄存器表直降 MPU 切换成本 ~75%**：实测 `mpu::activate` 每次切换耗 **`202 cy`**（`~80 cy`/区域），根因是运行期反复调用 `mpu_region::encode` 与全 8 槽清空；由 `3D` 布局生成器在编译期直接输出静态 `[ (u32, u32); 3 ]` 寄存器表并采用“差量覆写”策略，预期可将单次 MPU 切域压至 **`~35–50 cy`（`-150+ cy`/切）**，同步惠及 `M1c`、`M4` 与 `M5`。
- **同步收益（`3C` 关中断瘦身辅助项）**：实测空 `1 kHz SysTick` 耗 **`~2,136 cy`（`2.54%` CPU）**、`M4` ISR 内 `bench_signal_give_from_irq` 解阻塞耗 **`836 cy`**、多等待者到期清理 `Q2` 耗 **`+4,609 cy`**，在 Phase 2 拆包后可将超时清理挪出 `QueueSend` 临界区并精简 `SysTick` 快路径，将最坏连续关中断从 `77.93 μs` 压降至 `< 30 μs`。

---

## 五、证据索引

- 静态 TCB / Flash / RAM / `unsafe` 完整报表：[docs/dev/CORTEXOS_V1_TCB_PROFILE.md](CORTEXOS_V1_TCB_PROFILE.md)（JSON：`runs/v2-p0-baseline/tcb_profile_3F158DE1.json`）
- Trusted F411 `bench` Release 3 轮归档：`runs/v2-p0-baseline/trusted-bench/20261210_161752/baseline_summary.csv`
- Native MPU `protected-bench` Release 零串口干扰 3 轮归档：`runs/v2-p0-baseline/protected-bench-clean/run_01..03.log`（及未排空对照组 `protected-bench-v3/`）
- v1.0 终签参考文档：[docs/dev/CORTEXOS_V1_ARCHITECTURE_AND_STATUS.md](CORTEXOS_V1_ARCHITECTURE_AND_STATUS.md) 与 [docs/dev/QUEUE_COST_EXPERIMENT_REPORT_2026-11-30.md](QUEUE_COST_EXPERIMENT_REPORT_2026-11-30.md)
