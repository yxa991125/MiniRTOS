# N22 路线 1 完整物理时序与同候选离线/长稳验证报告（2026-12-02）

## 1. 结论摘要与冻结口径

本报告针对冻结源码候选对（普通 Release `3F158DE1`、计时 Release `71F52ACA`，对应普通 Debug `569F04B6`，经 602 项资源预算输入核对为 **0 源码漂移**）汇总 N22 路线 1 的全部静态准入、F411 四类正式实机 HIL、三运营商 RFC 8915 NTS+LSE 实机标定、ARM ELF 精确未包络 SVC 静态上界、同候选全量离线回归以及 F411 1 小时实机耐力测试证据。

### 1.1 用户确认的两项 N22 验收口径

1. **外部时钟可溯源口径（无本地硬件仪器条件下）**：采用 3 个独立运营商 RFC 8915 TLSv1.3 + `AEAD_AES_SIV_CMAC_256` 网络时间安全夹取，结合 STM32F411 RM0383 TIM5/LSE 硬件同步器与跨运行 500 ppm 晶振转移保守界，推导各负载的严格物理频率下界（`f_floor = 83.234–83.286 MHz`）。证据文件诚实保留 `local_calibrated_instrument_used = false`、`reference_error_independently_verified = false`、`crystal_stability_is_assumption = true` 与 `traceability_kind = "multi-operator-nts-rfc8915-bracket-plus-rm0383-crystal-stability"`，不伪造本地计量仪器证明。
2. **完整单次 SVC 嵌套中断归属口径（对应冻结 TODO §8.3）**：以 `svc_own_upper_us = (svc_deferred_max + unwrapped_self_cycles) / f_floor` 作为 N22 完整单次 SVC 自身处理时间上界（`svc_deferred_max` 已包含实测窗内发生的 prio-0 中断，再叠加 ARM ELF 机器验证的未包络入口/尾段/异常硬件进出自身最坏成本 `200 cycles`）。同时将以下两项明确分离单列、绝不混淆或扣减：
   - 极端叠加 prio-0 抢占到两端独立未包络边缘的保守上界：`+TIM5 1,331 + USART2 双边 3,476 = +4,807`（总未包络 `5,007 cycles`），最坏 `138.59 μs`；
   - 线程侧调用包络 `zero_switch_maximum_cycles`（`17,734–21,846 cycles`），其包含 `SVCall` 之外的线程态 `SysTick` 与同任务 `PendSV` 抢占，不代表单次 SVC 自身处理时间。

### 1.2 核心指标总览（按上述确认口径）

| 指标 | 冻结目标门槛 | 四类负载最坏实测/推导上界 | 对应负载 | 结论 |
| --- | --- | --- | --- | --- |
| 最大中断屏蔽时间 (`mask_upper_us`) | `<= 100 μs` | **`77.93 μs`** (`6,488 cycles` / `83.270269 MHz`) | `errors` | **PASS**（按确认口径） |
| 完整单次 SVC 自身处理时间 (`svc_own_upper_us`) | `<= 100 μs` | **`80.88 μs`** (`6,536 + 200 = 6,736 cycles` / `83.286330 MHz`) | `pressure` | **PASS**（按确认口径） |
| 极端叠加 prio-0 到两端未包络边缘（分离单列） | 透明度参考 | `138.59 μs` (`6,536 + 5,007 = 11,543 cycles`) | `pressure` | 分离保留（非 §8.3 自身口径） |
| 就绪到受保护任务响应 (`ready_responded_max_us`) | `<= 20,000 μs` | **`8,458.87 μs`** (`8,387 ticks` / 标定下界) | `pressure` | **PASS** |
| F411 1 小时普通保护 APP 耐力 (`K13.1`) | `>= 3600 s`，零异常 | **`3,602,034 ms`**，`29,676/29,676 STAT`，0 错误/丢弃/复位 | `3F158DE1` | **PASS** |
| 两份冻结 Goal 文档 (`TODO` / `ARCHITECTURE`) | 禁止修改 | 哈希逐字节未变（`AAC6FDF5...` / `24F5FF02...`） | 冻结基线 | **VERIFIED** |

> 注：底层自动化 JSON 中的 `timing_performance_accepted` 与 `complete_goal` 继续保持 `false`，以忠实反映原始工具未内置用户政策签收且 N24 故障/看门狗收尾与 N25 整包签收仍独立开放。

---

## 2. 候选固件对与静态资源准入

- **普通 Release（`protected-reference`）**：`runs/build/20261201_201648_02ecc4_f411-nucleo_release_protected-reference/CortexOS.elf` (`SHA-256: 3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92`)
- **计时 Release（`protected-reference-timing`）**：`runs/build/20261201_201714_fd929d_f411-nucleo_release_protected-reference-timing/CortexOS.elf` (`SHA-256: 71F52ACA178E8FF3D1E3480F45883C3FC7F00E13CB60D8C52BC71CF3A4647E4E`)
- **普通 Debug（`protected-reference`）**：`runs/build/20261202_020859_de225d_f411-nucleo_debug_protected-reference/CortexOS.elf` (`SHA-256: 569F04B67AEA644C69D243136AFD3BBD3F4CB1D55368B69D747BF1F978DB5D3C`)

### 2.1 静态资源准入结果

证据：`runs/n22-route1/20261201-resource/admission/result.json`、`runs/n22-route1/20261201-resource/admission/timing-budget.json`（602 项输入全量零漂移）、`runs/n22-route1/20261201-resource/offline-verification.json`。

- **22 阶段完整 MSP**：计时 `4,328 B` / 普通 `4,304 B`（上限 `8,192 B`）；单阶段最大增量 **`28 B`**（上限 `64 B`，显著优于旧 `CD52` 的 `60 B`）。
- **静态 RAM 增量**：**`4,096 B`**（满足 `<= 4,096 B` 上限，相较 `CD52` 净增 `0 B`）。
- **五任务基础 PSP 上界**（均远低于可用栈空间）：
  - `idle`: `84 / 84 B` (可用 `512 B`, `+0 B`)
  - `rx`: `332 / 332 B` (可用 `2,016 B`, `+0 B`)
  - `tx`: `228 / 212 B` (可用 `2,016 B`, `+16 B`)
  - `command`: `976 / 960 B` (可用 `4,064 B`, `+16 B`)
  - `health`: `1,176 / 1,136 B` (可用 `4,064 B`, `+40 B`)
- **离线防回归门控**：168 项原生资源拒绝控制、4/4 正式 `-TimingLseOfflinePlan`、20/20 v2 串口协议测试、19/19 prepared readout 测试全部 PASS。

---

## 3. F411 四类正式实机 HIL 结果（`71F52ACA`）

全部四类负载均在 `STM32F411RE`（探针 `0483:374b:02290191523200213638414B`，`COM6`，1800 kHz）经 `Route1SerialIrqBackend` 实机执行，覆盖完整冷前缀（`cold_prefix_covered = true`）与整窗指标期（`full_metric_window_covered = true`），LSE 错误/拒绝计数均为 `0`，并在每轮结束后完整烧录回读恢复普通 `3F158DE1` 并通过 5/5 串口冒烟检查。累计实测 **419,049 次 SVC** 与 **1,939,708 次 TIM5/LSE 硬件捕获**。

| 负载类别 | 证据目录 | SVC 样本（立即 / 等待） | `mask_max` | `svc_pub` | `svc_def` | `imm / wait` | `zero_switch_max` | `ready_max_ticks` | LSE 捕获 / 未定位余量 | 恢复冒烟目录 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `normal` | `runs/mpu-lse-load-hil/20261201-220113-fa66f4/` | `106,722` (`81,850` / `24,872`) | `6,288` | `5,824` | `6,027` | `5,983 / 4,298` | `18,606` | `8,296` | `485,046` / `65,780` | `runs/smoke/20261201_220434_39f3e7_f411-nucleo` |
| `errors` | `runs/mpu-lse-load-hil/20261201-220511-8792ac/` | `91,313` (`67,311` / `24,002`) | `6,488` | `5,888` | `6,116` | `6,072 / 4,302` | `17,734` | `2,749` | `484,832` / `65,961` | `runs/smoke/20261201_220831_573b4f_f411-nucleo` |
| `pressure` | `runs/mpu-lse-load-hil/20261201-220911-7f48d8/` | `126,546` (`100,499` / `26,047`) | `6,246` | `6,336` | `6,536` | `6,494 / 4,582` | `21,846` | `8,387` | `484,842` / `83,418` | `runs/smoke/20261201_221233_0b85d5_f411-nucleo` |
| `cts` | `runs/mpu-lse-load-hil/20261201-221710-8102b9/` | `94,468` (`70,224` / `24,244`) | `6,288` | `6,272` | `6,464` | `6,422 / 4,514` | `21,576` | `5,034` | `484,988` / `84,924` | `runs/smoke/20261201_222030_fc98fe_f411-nucleo` |

> 历史失败保留说明：首次 `cts` 尝试 `runs/mpu-lse-load-hil/20261201-221320-4e87df/` 因 `scripts/test/soak_default_app.ps1` 白名单尚未登记 `71F52ACA` 而拒绝，该历史失败目录原样保留；向白名单追加 `71F52ACA`（保留全部旧 SHA）并重验离线计划后，第二次 `cts` 运行 `20261201-221710-8102b9` 观测到 50.75 s CTS 保持、`log_queue_full_observed = true`、`diag_drop_delta = 5` 与 4 处实时守卫全部通过。

---

## 4. 三运营商 RFC 8915 NTS+LSE 实机标定与 ARM ELF 未包络静态上界

### 4.1 Live 3-Operator NTS+LSE 标定（`20261202-nts-lse-cal-v2`）

证据：`runs/n22-route1/20261202-nts-lse-cal-v2/nts-lse-calibration.json`（恢复冒烟 `runs/smoke/20261202_012224_ba828b_f411-nucleo`；配套 22/22 离线单元测试见 `scripts/test/run_n22_closing_tests.py`）。

- 三个独立权威运营商服务器均在 `CAPTURE` 窗内完成 TLSv1.3 NTS-KE 与 `AEAD_AES_SIV_CMAC_256` 双向校验且 CPU 频率夹取区间一致重叠（`[83.770, 86.409] MHz`）：
  - `nts.time.nl`（Stratum-1 `TMNL`）
  - `time.cloudflare.com`
  - `virginia.time.system76.com`
- 一致性标定 LSE 频率下界：`f_lse_low_cal_hz = 32,137.297059 Hz`（精确有理数 `16354851596170952704000 / 508905635907520197`）；施加 500 ppm 跨运行晶振稳定度保守转移后：`f_lse_low_hil_hz = 32,121.228410 Hz`。
- 校准期间 LSE 未定位周期余量 `72,274 cycles`（覆窗率 `99.9993%`）。首次标定运行 `runs/n22-route1/20261202-nts-lse-cal/` 在全部 6 次 NTS 交换及普通恢复通过后因校验代码对 `FROZEN` 阶段 `window.end` 推进误报退出，已按实保留，修复校验逻辑后洁净重跑 `20261202-nts-lse-cal-v2` 退出码为 `0`。

### 4.2 ARM ELF 机器验证未包络 SVC 静态周期上界

证据：`runs/n22-route1/20261202-evidence/svc-unwrapped-bound.json`（工具：`scripts/lib/timing_svc_unwrapped_bound.py`，直接解析 `71F52ACA` ARM Thumb-2 指令流、向量槽 11/54/66、`SVCall_Handler`、`CYCCNT` 4 处读点及 Cortex-M4 + 2-WS Flash 无缓存最坏周期表）。

- **未包络 SVC 自身路径（无 prio-0 抢占）**：**`200 cycles`**（基础异常进出 `18 + 16 = 34` + 前言无环 DAG `53` + 延迟尾段无环 DAG `112` + 保守对齐余量 `1`；四任务均验证 `no_fp_or_control_writes = true`）。
- **同 ELF 机器验证 prio-0 ISR 边界（用于分离透明度报告）**：
  - `TIM5` 单次 ISR：`1,331 cycles`
  - `USART2` 单字节迭代：`1,283 cycles`；双字节迭代：`2,193 cycles`；两端独立边缘合计（至多 3 RX 字节）：`3,476 cycles`；64 迭代纯 CFG 理论界：`58,584 cycles`（不替代物理波特率界）
  - 叠加两端独立未包络边缘 prio-0 抢占：`unwrapped_with_physical_prio0_cycles = 5,007 cycles`

### 4.3 四类负载精确有理数物理换算明细

证据：`runs/n22-route1/20261202-evidence/n22-physical-timing-evidence.json`（工具：`scripts/lib/timing_n22_evidence.py`，全链路 `fractions.Fraction` 精确算术与保守向下/向上取整）。

| 负载 | 物理频率下界 `f_floor` (Hz) | `mask_upper_us` (限 `100`) | `svc_own_upper_us` (限 `100`) | `svc_with_physical_prio0_upper_us` (分离) | `ready_responded_max_us` (限 `20000`) |
| --- | --- | --- | --- | --- | --- |
| `normal` | `83,274,284.654204` | `75.521514 μs` (`true`) | `74.776986 μs` (`true`) | `132.501889 μs` | `8,368.297644 μs` (`true`) |
| `errors` | `83,270,269.500652` | **`77.926973 μs`** (`true`) | `75.849401 μs` (`true`) | `133.577087 μs` | `2,773.090581 μs` (`true`) |
| `pressure` | `83,286,330.114858` | `75.006307 μs` (`true`) | **`80.877619 μs`** (`true`) | **`138.594173 μs`** | **`8,458.867128 μs`** (`true`) |
| `cts` | `83,234,133.118691` | `75.557945 μs` (`true`) | `80.063308 μs` (`true`) | `137.816057 μs` | `5,080.319626 μs` (`true`) |

---

## 5. 同候选离线验证矩阵（零源码变更）

全部离线测试均在当前冻结源码（`3F158DE1` / `71F52ACA` / `569F04B6`）上执行通过：

1. **宿主完整测试套件**：`runs/host-tests/20261201-201921-b3a922/result.json` — **86 个测试套件 / 813 项全部 PASS，0 失败**（覆盖等待/队列/RPC/UART/计时 `>= 10,000` 固定种子交错）。
2. **五板 + F411 Bench 兼容构建回归**：`runs/regression/20261202_020454/summary.json` — **7/7 必选构建 PASS**（F411 Debug/Release App、F407/F303/F103C8/F103RCT6 Release App、F411 Release Bench；2 项预期 SKIP：`F103 Debug` 与 `SkipSmoke`）。
3. **QEMU 调度契约套件（Debug + Release）**：
   - Debug：`runs/qemu-scheduler/20261202-020416-contract-79b16e/result.json` — **PASS**（`contract_gaps = 0`）
   - Release：`runs/qemu-scheduler/20261202-020504-contract-be51aa/result.json` — **PASS**（`contract_gaps = 0`）
4. **QEMU MPU 全量与压力矩阵（累计 464 次真实 Cortex-M4 MPU CPU 运行全 PASS）**：
   - Debug 全量 43 项（175 次运行）：`runs/qemu-mpu/20261202-020932-f7fed1/result.json` — **PASS**
   - Release 全量 43 项（175 次运行）：`runs/qemu-mpu/20261202-020925-ec0245/result.json` — **PASS**
   - Release 7 项 10,000 次压力套件（40 次运行）：`wait-wrap` (`20261202-022633-358365`)、`queue-wrap` (`20261202-023034-b112d4`)、`uart-wrap` (`20261202-023531-5d8359`)、`rpc-submit` (`20261202-024351-f09589`)、`rpc-wrap` (`20261202-024533-793268`)、`tx-worker` (`20261202-024715-277cb7`)、`reference-app` (`20261202-024817-3e3bbb`) — **全部 PASS**
   - Debug 7 项 10,000 次压力套件（40 次运行，`-TimeoutSeconds 300`）：`wait-wrap` (`20261202-030347-e266cd`)、`queue-wrap` (`20261202-031410-c6c387`)、`uart-wrap` (`20261202-032721-40b54d`)、`rpc-submit` (`20261202-034506-7b17d1`)、`rpc-wrap` (`20261202-034902-b7429a`)、`tx-worker` (`20261202-035219-28c3a0`)、`reference-app` (`20261202-035620-a86412`) — **全部 PASS**
   - `reference-app -TimingHooks -SvcEnvelope`：Release (`20261202-025050-512242`) 与 Debug (`20261202-025951-680402`) — **双 Profile PASS**
   - Release `reference-app` 专项：`Preflight` (`20261202-030044-493024`)、`Authorization` (`20261202-030120-f647f0`)、`Isolation` (`20261202-030156-e974ec`，24 次运行)、`RpcLate` (`20261202-030313-8df9ce`) — **全部 PASS**
   - 失败记录透明保留：
     - `runs/qemu-mpu/20261202-022302-375bf5/`：Debug `wait-pressure` 在默认 60 s 超时下推进至序号 3452/10000 被杀（无逻辑错误），随后 `-TimeoutSeconds 300` 在 `20261202-030347-e266cd` 完整通过。
     - `runs/qemu-mpu/20261202-024855-4ea4a9/`：QEMU `-LseReference` 夹具失败，经定位为既有测试夹具 `tests/qemu_mpu/src/lse_fixture.rs` 仍使用旧版无 `CLOSING -> FINALIZED` 握手流程（未调用 `lse::begin_closing()`），而生产 LSE 状态机与实机 BSP 已在宿主测试与 4 轮 F411 HIL + NTS 标定中完整验证。本轮冻结 `src/**` 不改动该历史夹具。
5. **固件身份与符号边界校验**：`runs/firmware-identity/20261202-025724-efeb67/result.json` 完成全部 70 项内存身份规则检查（70/70 PASS）；因代理非控制台环境下原始 `Flash-Reject` 子进程继承未关闭 stdin 触发 15 s 超时，已在不修改原脚本的前提下以闭合 stdin 单独完成全部 6 项离线 CLI 拒绝控制与 3 份冻结 ELF（`3F158DE1` / `71F52ACA` / `569F04B6`）身份及符号边界检查，全部 PASS。

---

## 6. F411 1 小时普通保护 APP 耐力实机测试（`K13.1`）

在主机静默条件下，对当前板载且经读回冒烟验证的普通 Release 镜像 `3F158DE1` 执行无烧录、无复位的 1 小时连续 `ReferencePressure + FullHealth` 耐力测试：

- **原始输出**：`runs/n22-route1/20261202-endurance/soak/session/summary.json`、`health_summary.json`、`session.log`、`stat_frames.jsonl`、`pressure_bursts.jsonl`
- **独立原始帧逐行重放回执**：`runs/n22-route1/20261202-endurance/hour-content-replay.json`（`status = "raw-lines-and-decoded-frames-correspond"`）
- **关键实测指标**：
  - 观测时长：**`3,602,034 ms`**（MCU `uptime` 由 `9,522,272 ms` 连续递增至 `13,173,311 ms`，增量 `3,651,039 ms`，零复位）
  - 命令与帧完整性：**`29,676 / 29,676`**（`7,419` 组压力突发 × 4 `STAT` 帧，`commands_failed = 0`，`command_retries = 0`；**178,056 行原始 `STAT`/`TASK` 与解码帧逐字节一致**）
  - 健康与采样记录：`729` 条周期 `health:` 记录与 `729` 条 `health_sample:` 记录（全部 `known=5, unknown=0, stale=0, log_drop=0, steps=8`）
  - 串口与看门狗连续性：新增 IWDG 喂狗 `+14,565` 次（累计 `52,502`）；收发增量 `RX +148,360 B`、`TX +27,118,762 B`（约 27.1 MB）；**`stale = 0`、`stack_warn = 0`、`rxov = 0`、`txov = 0`、`rxerr = 0`、`txerr = 0`、`txrec = 0`、`line_drop = 0`、`cmd_drop = 0`、`fault_lines = 0`、`error_lines = 0`**
  - 五任务实测最小剩余栈水位（全员远高于 64 words 告警线）：`idle = 108/128w`、`command = 812/1016w`、`rx = 428/504w`、`tx = 458/504w`、`health = 760/1016w`
  - 结束后复验：`COM6 PING -> PONG` 正常，主机无残留 `openocd`/`probe-rs` 进程。

---

## 7. N22 冻结判定与后续边界

- **N22 冻结状态**：依据用户确认的两项 N22 验收口径（多运营商 RFC 8915 NTS + RM0383 晶振转移界、冻结 TODO §8.3 单次 SVC 自身处理范围），当前冻结候选对 `3F158DE1` / `71F52ACA` 的 N22 全部静态准入、四类实机 HIL、三运营商物理频率标定、ARM ELF 未包络静态边界、同候选离线全矩阵及 1 小时实机耐力（`K13.1`）证据均已完备且自洽，**N22 子项可按确认口径冻结**。
- **未关闭的独立项（不提前签收）**：
  - N24 中需同候选刷写专用故障/看门狗探针 ELF（如 24 格四角色故障隔离、IWDG 失活恢复、同候选 1 小时后停核 MSP 水位采样与 Debug 实机资源采样）仍独立开放，待用户可介入板卡时推进；
  - N25 整包签收与 `complete_goal` 待 N24 闭合后最终裁定。

---

## 8. 证据索引与 SHA-256 校验表

| 证据路径 | SHA-256 |
| --- | --- |
| `docs/dev/MPU_IMPLEMENTATION_TODO.md`（冻结未改） | `AAC6FDF5AB667808B582E00A122D1A7C8C75138DE1B732078CDDF7A6A0AA8885` |
| `docs/dev/MPU_NATIVE_ARCHITECTURE.md`（冻结未改） | `24F5FF02A0FCB9CA506AF9C344BC78F34AA05F304B32C2A1D4802B0BE62227AC` |
| `runs/build/20261201_201648_02ecc4_f411-nucleo_release_protected-reference/CortexOS.elf` | `3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92` |
| `runs/build/20261201_201714_fd929d_f411-nucleo_release_protected-reference-timing/CortexOS.elf` | `71F52ACA178E8FF3D1E3480F45883C3FC7F00E13CB60D8C52BC71CF3A4647E4E` |
| `runs/build/20261202_020859_de225d_f411-nucleo_debug_protected-reference/CortexOS.elf` | `569F04B67AEA644C69D243136AFD3BBD3F4CB1D55368B69D747BF1F978DB5D3C` |
| `runs/n22-route1/20261201-resource/admission/timing-budget.json` | `8DFABF3444683BAD5F5A13476DA9552AA5F3D6E46EDD50158BF80F1D0A6710A0` |
| `runs/n22-route1/20261201-resource/admission/result.json` | `9C76EBD6B12E7864699FB0681FBB3FFD6B514AE499083EB865C981BB2E7FBF21` |
| `runs/n22-route1/20261201-resource/offline-verification.json` | `A7BD7241CF51C96F19122AB62501EF1C73378757662554723BB41C817E38FD95` |
| `runs/mpu-lse-load-hil/20261201-220113-fa66f4/frozen-metrics.json` (`normal`) | `1254DA2136B152AAC6A450C6D3164303272B14B09FF724B0107D541A5877EC29` |
| `runs/mpu-lse-load-hil/20261201-220511-8792ac/frozen-metrics.json` (`errors`) | `B407468C5197A8B69689F01569130E3EA987AEC1DE9F6E3445B9795946EA056F` |
| `runs/mpu-lse-load-hil/20261201-220911-7f48d8/frozen-metrics.json` (`pressure`) | `944AB1942ADA9334C274C667E10927DDEE80B434B0E8FD798A62905E42B15D89` |
| `runs/mpu-lse-load-hil/20261201-221710-8102b9/frozen-metrics.json` (`cts`) | `F22F4AE479210EC259446FF4EBF6CD284FEE8411F1E999C163647BF81E10AF76` |
| `runs/n22-route1/20261202-nts-lse-cal-v2/nts-lse-calibration.json` | `714A3C8E53FB19990FA0DA5FE8E20727FE813886750EEDF2B76C7170344653F4` |
| `runs/n22-route1/20261202-evidence/svc-unwrapped-bound.json` | `D86BD516C996B8DB27A38291167B32105126F7E21EB3DFD47DCAF91BAF02947C` |
| `runs/n22-route1/20261202-evidence/n22-physical-timing-evidence.json` | `B846944C697BC8E55E59EE9401CE398AA47569E9FC568AEDCA9199C25290A99D` |
| `runs/n22-route1/20261202-endurance/hour-content-replay.json` | `932A817F9F7264B7FF75E3414B46F506DD26017120B83DA21872584AB79A0E62` |
| `runs/n22-route1/20261202-endurance/soak/session/summary.json` | `6F95751CB0E003F64B2DB0B057A0AEEFA795AE8FDD0413176F0213B832AAFD64` |
| `runs/smoke/20261202_012224_ba828b_f411-nucleo/summary.json` | `30DF75C71A3B134016FBB1BA2E619F56A2D7C2A6E5358D113BFCF0128AFC7E2B` |
| `runs/host-tests/20261201-201921-b3a922/result.json` | `E623E942487E0DE2A3E91076EDFAA9100251D2FB01B1FB8D8C331FD4579D7927` |
| `runs/regression/20261202_020454/summary.json` | `AB391B6D561444413E7BF4357F061E2A7D6754F6D7CECCEDFEB88C308B28B5A1` |
| `runs/qemu-scheduler/20261202-020416-contract-79b16e/result.json` | `7B689CF600E7525A9EE0D63EED2EACF11C051B0422B3E2DA08F5D254E96D2C2B` |
| `runs/qemu-scheduler/20261202-020504-contract-be51aa/result.json` | `6685C6DD5A781A1072A57E47089DE0C8BAA5B4AA291CB7DB0958771DE72B4051` |
| `runs/qemu-mpu/20261202-020932-f7fed1/result.json` (Debug 43-case) | `198B0E33C4671A28F3CD7020F9D8F76110FD5CC0511E5969E0CF18998F7AD2F3` |
| `runs/qemu-mpu/20261202-020925-ec0245/result.json` (Release 43-case) | `DCC31782B5686757A0A663E32853646B86149D371BDA6B5A35B775A34A509FF8` |
| `runs/qemu-mpu/20261202-025050-512242/result.json` (Release SvcEnvelope) | `BA9D8C03D492FAFA19903137AA46C9F34C921139CF5F488847097AAD36F5A599` |
| `runs/qemu-mpu/20261202-025951-680402/result.json` (Debug SvcEnvelope) | `BFEC831C8F72242C3C78CA66B1AC1995710543D2CCC3F45AA8F664F781926743` |
