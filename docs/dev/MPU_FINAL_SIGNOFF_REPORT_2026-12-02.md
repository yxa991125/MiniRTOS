# CortexOS 原生 MPU 首版最终验收与 N25 终签报告（2026-12-02）

- **签收结论**：**满足本手册限定的原生 MPU 首版验收**（冻结手册 `docs/dev/MPU_IMPLEMENTATION_TODO.md` §10）
- **可选 CNC 状态**：**OPTIONAL**（按冻结手册 §0.0、§10，N14 及 CNC/Fake Bridge 专属子项显式单列可选，不作为首版必选阻断，亦不伪造关闭）
- **签署日期**：2026-12-02
- **机器可验证总账**：
  - §9.7 候选验收总账：`runs/n25-final-signoff/20261202-v1/candidate_acceptance_ledger.json`（SHA-256 `CDD6B093DD667C8B1241E1195C6FC4431A9242AAE6617D3419411976A349C548`）
  - §9.6 逐用例工作表：`runs/n25-final-signoff/20261202-v1/case_acceptance_worksheet.json`（SHA-256 `93EA2A2ED4C1158DCC4BB44DC76901A3071B90B82ACECAFD4C9E6DC591356875`）
  - 自动化核验脚本：`runs/n25-final-signoff/20261202-v1/assemble_n25_ledger.py`（SHA-256 `4808C4E1E7B2BA08E184E527C4AA768DEB75917D84C0B9472FED74A82CF25056`，全盘哈希核验 **1,605** 个实存证据文件，0 漂移）
- **冻结目标文档校验（全程零修改）**：
  - `docs/dev/MPU_IMPLEMENTATION_TODO.md`：`AAC6FDF5AB667808B582E00A122D1A7C8C75138DE1B732078CDDF7A6A0AA8885`
  - `docs/dev/MPU_NATIVE_ARCHITECTURE.md`：`24F5FF02A0FCB9CA506AF9C344BC78F34AA05F304B32C2A1D4802B0BE62227AC`

---

## 1. 冻结候选基线与零漂移证明

本终签绑定同一冻结源码基线（`src/**`、`Cargo.toml`、`Cargo.lock`、`build.rs`、`memory/**` 共 **168** 项生产构建输入，现行磁盘实时校验 **0 漂移**；参照基线提交 `af69b2bba1dd4aeed5a267cccc6c299ca7c24993` + 工作区实测快照）：

| 角色 / 模式 | Profile | 不可变构建目录 | ELF SHA-256 | PT_LOAD / 说明 |
|---|---|---|---|---|
| **普通受保护参考固件（交付主镜像）** | `release` (`protected-reference`) | `runs/build/20261201_201648_02ecc4_f411-nucleo_release_protected-reference/` | `3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92` | `123,592 B`；168 源零漂移；当前已烧录运行于 F411 |
| **普通受保护参考固件（Debug 伴随镜像）** | `debug` (`protected-reference`) | `runs/build/20261202_020859_de225d_f411-nucleo_debug_protected-reference/` | `569F04B67AEA644C69D243136AFD3BBD3F4CB1D55368B69D747BF1F978DB5D3C` | `357,720 B`；168 源零漂移；用于 Debug 静态栈与真实串口背压/MSP 实机验收 |
| **N22 路线 1 计时受保护固件** | `release` (`protected-reference-timing`) | `runs/build/20261201_201714_fd929d_f411-nucleo_release_protected-reference-timing/` | `71F52ACA178E8FF3D1E3480F45883C3FC7F00E13CB60D8C52BC71CF3A4647E4E` | `144,736 B`；同 168 源零漂移；用于四类 LSE+串口 HIL 与 NTS 标定 |
| **43 个专用故障隔离派生镜像** | `release` (`reference-fault-probe`) | `runs/n22-route1/20261202-closeout-v3/step5-matrix.json` | 43 个独立 SHA-256（全经 `production_pre_save_gate` 与全 Flash 回读核对） | 全部共享精确相同的 168 份生产源 + `tests/fixtures/app_isolation_probe/**`（12 份夹具源）；35 禁用看门狗停机 + 8 启用看门狗复位 |
| **1 个上下文/FP/嵌套中断派生镜像** | `release` (`context-probe`, `irq-fp-padded`) | `runs/build/20261202_181543_50a2b7_f411-nucleo_release_context-probe/` | `7748F09D651FA805CD85E9A7D3535E06940E27A3188C58B228AA0777488DCF99` | 共享精确相同的 168 份生产源 + `tests/fixtures/context_probe/**` 与 3 份共享测试汇编 |

**硬件测试环境（全程实机确认，运动设备断开）**：
- 开发板：`STM32F411RE` Nucleo (`board-f411-nucleo`)，唯一探针 `0483:374b:02290191523200213638414B`（ST-Link `V2J48M35`，SWD 1800 kHz），串口 `COM6`（115200 baud）
- 工具链：Rust `1.92.0` (`thumbv7em-none-eabihf`)、Arm GCC `14.3 rel1`、OpenOCD `0.12.0-g91bd278`、probe-rs `0.30.0`、WSL QEMU `8.2.2` (`netduinoplus2`)、正式审计 Python `runs/tooling/stack-audit-py312/Scripts/python.exe`

---

## 2. 同候选全维度验收总览（离线 + 实机）

### 2.1 离线回归与构建矩阵

| 类别 | 结果 | 关键统计 | 证据路径 |
|---|---|---|---|
| **宿主生产纯逻辑与模型 (`H`)** | **PASS** | **86 套件 / 813 用例** 全通过，0 失败 | `runs/host-tests/20261201-201921-b3a922/` |
| **原可信调度契约 (`Q` 双 Profile)** | **PASS** | Debug + Release 各 **13 确定性 + 1 真实闭环** 通过，契约差异 0 | `runs/qemu-scheduler/20261202-020416-contract-79b16e/`、`runs/qemu-scheduler/20261202-020504-contract-be51aa/` |
| **真实 MPU QEMU 矩阵 (`Q` 双 Profile)** | **PASS（含 2 项保留记录）** | 执行 **466** 次，**464 通过**（含 Debug/Release 43 用例各 175、全部 14 项 10,000 次交错压力套件 Debug/Release 各 40、SvcEnvelope、Preflight/Authorization/Isolation(24)/RpcLate）；2 项失败保留不改判（见 §5） | `runs/qemu-mpu/20261202*/result.json`（见工作表逐项索引） |
| **多板兼容 + Bench 构建** | **PASS** | 五板 Release APP + F411 Bench + 保护参考共 **7/7 构建 PASS**（2 项非必选 `F103 debug`/`实体 smoke` 显式标 SKIP） | `runs/regression/20261202_020454/` |
| **双配置静态栈与生命周期资源预算** | **PASS** | **Debug `569F04B6`**：MSP `7,848 B`（≤ `8,192 B`）、PSP `idle=240 / rx=1,672 / tx=1,688 / command=3,048 / health=3,712 B`、静态内核 RAM `28,580 B`；**Release `3F158DE1`**：MSP `4,304 B`（≤ `8,192 B`）、PSP `84 / 332 / 212 / 960 / 1,136 B`、静态内核 RAM `28,408 B`；**Timing `71F52ACA`**：22 阶段 MSP `4,328 / 4,304 B`（最大单阶段差 `28 B ≤ 64 B`，静态 RAM 增量 `4,096 B ≤ 4,096 B`） | `runs/n22-route1/20261202-closeout-v2/normal-budget.json`（398 输入）、`runs/n22-route1/20261201-resource/admission/timing-budget.json`（602 输入） |
| **宿主机收尾工具与 OpenOCD-Jim 回归** | **PASS** | 看门狗 `91/91`、栈采样 `20/20`、背压 `40/40`、背压 HIL `30/30`、TX 暂停 `9/9`、控制引脚 `14/14`、N22 闭合 `22/22`、真实 43 计划故障观察器 `9/9`、固件身份 70+6+3 项全通过 | `runs/n22-route1/20261202-closeout/swd-fix-wd3/`、`swd-fix-samp/`、`runs/cp-test-1202b/`、`runs/reference-backpressure-tests/20261202-174058-1686c2/`、`runs/reference-backpressure-hil-tests/20261202-174215-dce984/`、`runs/reference-tx-pause-tests/20261202-174359-3066a2/`、`runs/n22-route1/20261202-closeout-v3/step5-offline/tests.log` |

### 2.2 STM32F411RE 实机验收矩阵 (`F`)

| 验收项 | 目标镜像 | 实测核心指标与结论 | 证据路径 |
|---|---|---|---|
| **N22 路线 1 物理时序（4 负载 + 三运营商 NTS + ARM ELF 未包络上界）** | `71F52ACA` | 4 类 HIL 负载（`normal`/`errors`/`pressure`/`cts`）共 **419,049** 次 SVC 调用、**1,939,708** 次 LSE 捕获、0 错误/拒收；三运营商 RFC 8915 NTS+LSE 标定 + RM0383 转移界得出 `f_floor = 83,234,133.12 Hz`；精确有理数物理上界：**关中断 `77.93 μs`（≤ `100 μs`）、单次 SVC 自身处理 `80.88 μs`（≤ `100 μs`）、可运行调度等待 `8,458.87 μs`（≤ `20,000 μs`）**，在用户确认的两项 N22 口径下全部达标 | `docs/dev/N22_ROUTE1_TIMING_REPORT_2026-12-02.md`、`runs/n22-route1/20261202-evidence/n22-physical-timing-evidence.json`、`runs/n22-route1/20261202-nts-lse-cal-v2/nts-lse-calibration.json` |
| **K13.1 1 小时受保护长稳耐力** | `3F158DE1` | 持续 **3,600 s**（独立逐字节重放 `observed_ms = 3,602,034`、`178,056` 行原始 `STAT`/`TASK`），`29,676 / 29,676` STAT、`7,419` 突发，0 错误/丢包/陈旧/栈告警；最低空闲栈字 `idle=108, command=812, rx=428, tx=458, health=760` | `runs/n22-route1/20261202-endurance/soak/session/summary.json`、`hour-content-replay.json`、`release-evidence.json` |
| **N03 / K11.1 Release 同周期 MSP 资源观测** | `3F158DE1` | 紧接 1 小时耐力后零复位采集（`current_tick = 56,300,838`，连续运行 ~15.64 h，`passes = 1,407,520`）：**`cached_used = raw_used = 3,096 B`**（≤ 静态上界 `4,304 B` ≤ `8,192 B`，余量 62.2%），`123,592 / 123,592 B` 全 Flash 回读匹配 | `runs/mpu-reference-resource-hil/20261202-164604-a9ea5d/` |
| **K03.3 控制引脚物理寄存器观测** | `3F158DE1` | 全量轮通过 `flash-before`/`baseline`/`led-on`(PA5 ODR/IDR=1)/`led-toggle`(PA5=0)，`pwm-half` 确证 TIM1 硬件 `CCR1=50, PSC=83, ARR=99` 且如实保留已知 16 采样相位混叠停机；随后 `-ControlEndpointsOnly -ControlPausedFlash` 通过 `pwm-full`(CCR1=100, PA8 IDR=1)/`pwm-invalid`(`ERR pwm` 无副作用)/`led-invalid`(`ERR led` 无副作用)/`safe`(CCR1=0, PA8=0) 及前后 `123,592 B` 双 Flash 回读一致 | `runs/smoke/20261202_164815_27265d_f411-nucleo/`、`runs/smoke/20261202_164914_17a9f4_f411-nucleo/` |
| **K12.1 组帧与 192 / 193 B 边界恢复** | `3F158DE1` | `-FramingValidation`（非法/空/粘拆包与错误恢复）及 `-MaxLineValidation`（精确 192 B 通过、193 B 返回 `ERR line_drop` 且后续命令洁净恢复）双双 PASS | `runs/smoke/20261202_165023_69454f_f411-nucleo/`、`runs/smoke/20261202_165030_a99450_f411-nucleo/` |
| **N13 / K14.2 正常看门狗双停喂与 IWDG 复位恢复** | `3F158DE1` | 成员心跳丢失（`member-heartbeat-loss`）与健康任务停滞（`health-worker-stall`）均实测停止喂狗 → 硬件 IWDG 复位（`reset=iwdg`）→ 复位后持续健康推进（`post_tick_span = 11,279 / 11,267`、`5` 组健康记录、`3` 组预热后采样）+ Flash 一致 + 温热 5 命令冒烟 PASS | `runs/mpu-reference-watchdog-hil/20261202-172150-553b32/`、`runs/mpu-reference-watchdog-hil/20261202-172259-2545cc/` |
| **N13 / K11.5 5 角色非暂停栈水印采样轮次** | `3F158DE1` | 捕获 9 次一致非暂停快照，全部 5 任务连续完成 4–5 轮、**0 遗漏轮次**，观测完整轮间隔 `2,750–2,770 ticks`、最大完成年龄 `2,700 ticks`；经 N22 `f_floor = 83,234,133.12 Hz` 与 SysTick 分频 `84,000` 条件物理换算：**最长轮 ≤ `2,795.49 ms`、最大陈旧年龄 ≤ `2,724.84 ms`**（远低于 `≤ 10,000 ms` 门槛） | `runs/mpu-reference-sampling-hil/20261202-172406-109d44/` |
| **N03 / K11.1 Debug 60 s 基线与真实串口背压 / MSP 观测** | `569F04B6` | 严格启动冒烟通过；60 s 基线压测 `404/404`（`observed_ms = 61,932`，0 错）签发 `debug-evidence.json`；真实 `-DebugTxPause` 捕获 `TxReady` 背压（`ticket = 107,457`、`pid = 3`、`tx_occupied = 904 B`、`requested = 203 B`、`IRQ 6 [64,64]→[0,64]→[64,64]`、`guard` 完好）：**Debug MSP 水印 `6,620 B`**（≤ 静态上界 `7,848 B` ≤ `8,192 B`）、**TX PSP 水印 `1,584 B`**（≤ 静态上界 `1,688 B` ≤ `2,016 B`）；完成后立即刷回 `3F158DE1` 并通过启动冒烟 | `runs/smoke/20261202_172618_77ef65_f411-nucleo/`、`runs/soak/20261202-closeout-debug-baseline/`、`runs/n22-route1/20261202-closeout-v2/debug-evidence.json`、`runs/mpu-reference-backpressure-hil/20261202-174436-5fc259/`、`runs/smoke/20261202_174659_364a2e_f411-nucleo/` |
| **N19 / N24 / K02 / K14 43 格全角色故障隔离、≥10 s 稳态停机、IWDG 复位与诊断失效边界** | 43 个同源 `reference-fault-probe` | **43 / 43 全通过**：4 角色 (`command`/`rx`/`tx`/`health`) × 6 类故障 (`peer-read`/`peer-write`/`kernel`/`peripheral`/`guard`/`execute`) 禁用看门狗 24 格 + 4 角色 × (`stale-addresses`/`guard-stack`) 8 格 + `command` × (`table-held`/`logger-held`/`uart-disabled`) 可信边界 3 格（全部 35 格非暂停稳定停机 `≥ 10 s`）+ 8 格启用看门狗 IWDG 复位恢复（`command`/`rx`/`tx`/`health` × `kernel` 与 `command` × 4 类诊断/可信边界）；每格均验满 Flash 回读、精确故障记录与自有进程终止 | `runs/n22-route1/20261202-closeout-v3/step5-physical-result-20261202T110701706765Z.json`（及 43 个 `runs/mpu-reference-fault-hil/20261202-*` 独立子目录） |
| **N18 / K05 / K06 实机上下文、FP 扩展帧与真实嵌套 IRQ** | 同源 `context-probe` (`irq-fp-padded`, `7748F09D`) | **1 / 1 PASS**：真实嵌套 IRQ 6 抢占 SysTick、104 B FP 扩展帧 + 4 B 对齐填充、全量 GPR/S0–S31/FPSCR 模式、64+ 轮、首指令前挂起尾链与 `≥ 10 s` 观察窗口全验证；随后无条件刷回普通 Release `3F158DE1` 并完成全 Flash 回读与严格启动 5 命令冒烟 | `runs/mpu-context-hil/20261202-190553-6da46e/`、`runs/smoke/20261202_190657_62867e_f411-nucleo/` |

---

## 3. N01–N25 逐项 §9.3 关闭与同候选适用性总表

依据冻结手册 §9.3、§9.6、§9.7：既有 18 项已获单项验收记录的 N 条目已完成向当前冻结候选（`3F158DE1` / `569F04B6` / `71F52ACA`）的完整同源回归与适用性复核；其余 6 项原未关闭必选条目（`N03, N13, N16, N22, N24, N25`）在本轮取得全部必需离线与 F411 实机证据并正式关闭；`N14` 按冻结手册 §0.0 / §10 单列 **`OPTIONAL`**。完整逐项字段见 `candidate_acceptance_ledger.json` 的 `n_items` 数组。

| 编号 | 性质 | 终签状态 | 对应 K 组 | 既有单项验收档案 | 2026-12-02 同候选复核 / 新闭合核心证据 |
|---|---|---|---|---|---|
| **N01** | 必选 | **已关闭** | K16 | `docs/dev/MPU_SERVICE_CONTRACT_v1.md` | 168 生产源零漂移、22/22 N22 闭合测试、813 宿主用例、1,605 文件总账核验 |
| **N02** | 必选 | **已关闭** | K01, K02 | `docs/dev/N02_ACCEPTANCE_RECORD_2026-11-01.md` | 同候选 464 QEMU MPU + 43 格 F411 4 角色隔离矩阵（全通过） |
| **N03** | 必选 | **已关闭（本轮闭合）** | K01, K11 | `docs/dev/MPU_RESOURCE_MARGIN_ACCEPTANCE_2026-11-10.md` | 新版双配置静态预算 `normal-budget.json`（Debug MSP `7,848 B` / Release `4,304 B`）+ Release 实机同周期 MSP `3,096 B`（`20261202-164604-a9ea5d`）+ Debug 实机背压 MSP `6,620 B` / TX PSP `1,584 B`（`20261202-174436-5fc259`） |
| **N04** | 必选 | **已关闭** | K01, K03 | `docs/dev/MPU_N04_AUTHORIZATION_ACCEPTANCE_2026-11-10.md` | 同候选 813 宿主 + QEMU Authorization/Normal-ABI + F411 控制引脚与 4 角色隔离 |
| **N05** | 必选 | **已关闭** | K03, K04, K05 | `docs/dev/MPU_N05_CORE_MSP_AND_F411_2026-11-10.md` | 同候选 813 宿主 + 464 QEMU MPU（含 SvcEnvelope/缓冲区/帧尾）+ F411 43 格与 4 类 HIL |
| **N06** | 必选 | **已关闭** | K05, K06 | `docs/dev/MPU_N06_CALLER_ORIGIN_ACCEPTANCE_2026-11-10.md` | 同候选 QEMU 43 用例双 Profile + F411 `context-probe`（`20261202-190553-6da46e`）与 43 格故障矩阵 |
| **N07** | 必选 | **已关闭** | K07, K08 | `docs/dev/MPU_N07_WAIT_ACCEPTANCE_2026-11-10.md` | 同候选 813 宿主 + QEMU 14 项 10,000 次压力套件（双 Profile）+ F411 Debug 背压与 1 h 长稳 |
| **N08** | 必选 | **已关闭** | K08, K09 | `docs/dev/MPU_N08_DEADLINE_ACCEPTANCE_2026-11-11.md` | 同候选 QEMU 双 Profile 调度契约 + 14 项 10k 压力 + N22 物理时序（`ready ≤ 8.46 ms`） |
| **N09** | 必选 | **已关闭** | K04, K07, K10, K11 | `docs/dev/MPU_N09_MESSAGE_ACCEPTANCE_2026-11-11.md` | 同候选 813 宿主 + QEMU 消息/压力双 Profile + F411 1 h 耐力（29,676 STAT 零错） |
| **N10** | 必选 | **已关闭** | K08, K10, K12 | `docs/dev/MPU_N10_RPC_ACCEPTANCE_2026-11-11.md` | 同候选 813 宿主 + QEMU RpcLate/10k 压力双 Profile + F411 1 h 耐力与组帧恢复 |
| **N11** | 必选 | **已关闭** | K07, K08, K10, K11 | `docs/dev/MPU_N11_UART_ACCEPTANCE_2026-11-11.md` | 同候选 QEMU UART 压力 + F411 Debug 真实 `TxReady` 背压（`20261202-174436-5fc259`）+ 4 类 HIL + 1 h 耐力 |
| **N12** | 必选 | **已关闭** | K04, K11, K14 | `docs/dev/MPU_N12_LOG_ACCEPTANCE_2026-11-11.md` | 同候选 QEMU 日志/公平 + F411 CTS 日志饱和 HIL（`20261201-221710-8102b9`）+ 故障日志锁/UART 禁用边界（`35`/`36`/`43` 格） |
| **N13** | 必选 | **已关闭（本轮闭合）** | K03, K11, K13, K14 | `docs/dev/MPU_REFERENCE_WORKER_ACCEPTANCE_2026-11-10.md` | F411 `3F158DE1` 看门狗双停喂 IWDG 复位恢复（`20261202-172150-553b32` / `20261202-172259-2545cc`）+ 5 角色非暂停栈采样（`20261202-172406-109d44`，条件物理最长轮 `≤ 2,795.49 ms`）+ 控制引脚（`164815`/`164914`）+ 1 h 耐力 |
| **N14** | **可选** | **OPTIONAL** | K12 (可选) | `docs/dev/CNC_SENDER_RPC_v1.md` | 按冻结手册 §0.0 / §10 显式单列可选（不阻塞首版签收；未连接实体运动设备，未伪造关闭） |
| **N15** | 必选 | **已关闭** | K02, K04, K10, K12, K13 | `docs/dev/MPU_N15_RX_COMMAND_ACCEPTANCE_2026-11-11.md` | 同候选 F411 组帧与 192/193 B 边界（`165023`/`165030`）+ 1 h 耐力 + `command`/`rx` 故障隔离格 |
| **N16** | 必选 | **已关闭（本轮闭合）** | K02, K07, K11, K13 | `docs/dev/MPU_REFERENCE_WORKER_ACCEPTANCE_2026-11-10.md` | 同候选 F411 `tx`/`health` 全隔离格 + Debug 真实 TX 背压（`174436`）+ 5 角色栈采样（`172406`）+ 看门狗双停喂 + 1 h 耐力 |
| **N17** | 必选 | **已关闭** | K01, K02, K13 | `docs/dev/MPU_REFERENCE_ASSEMBLY_ACCEPTANCE_2026-11-10.md` | 同候选 3 组主镜像 + 44 派生镜像零漂移装配 + F411 严格启动横幅与 1 h 耐力 |
| **N18** | 必选 | **已关闭** | K05, K06 | `docs/dev/MPU_N18_CONTEXT_ACCEPTANCE_2026-11-10.md` | 同候选 QEMU 双 Profile 上下文/FP/IRQ + F411 同源 `context-probe` `irq-fp-padded`（`20261202-190553-6da46e`） |
| **N19** | 必选 | **已关闭** | K06, K14 | `docs/dev/MPU_N19_FAULT_ACCEPTANCE_2026-11-10.md` | 同候选 F411 全部 43 格故障隔离、诊断与可信边界矩阵（`closeout-v3`，43/43 PASS） |
| **N20** | 必选 | **已关闭** | K07, K09, K15 | `docs/dev/MPU_CONFIG_SCHEDULER_ACCEPTANCE_2026-11-10.md` | 同候选原调度双 Profile 契约（0 差异）+ 813 宿主 + 7/7 多板/Bench 兼容构建 |
| **N21** | 必选 | **已关闭** | K10, K12, K13 | `docs/dev/MPU_REFERENCE_ASSEMBLY_ACCEPTANCE_2026-11-10.md` | 同候选 464 QEMU MPU 集成 + F411 1 h 耐力 + 组帧/控制/看门狗/背压端到端闭环 |
| **N22** | 必选 | **已关闭（本轮闭合）** | K08, K09, K11, K13, K15 | `docs/dev/N22_ROUTE1_TIMING_REPORT_2026-12-02.md` | 路线 1 完整物理时序（`77.93 μs / 80.88 μs / 8,458.87 μs`，用户确认两项口径）+ 1 h 耐力 + 全离线矩阵 |
| **N23** | 必选 | **已关闭** | K01, K15, K16 | `docs/dev/MPU_CONFIG_SCHEDULER_ACCEPTANCE_2026-11-10.md` | 同候选 7/7 多板与 Bench 兼容构建（`20261202_020454`）+ 70+6+3 固件身份校验 |
| **N24** | 必选 | **已关闭（本轮闭合）** | K13, K14 | 本报告与 `candidate_acceptance_ledger.json` | 同一冻结候选的完整 F411 实机矩阵：1 h 耐力 + Release/Debug MSP 与背压 + 控制引脚 + 192/193 B 组帧 + 双停喂 IWDG + 5 角色栈采样 + 43 格故障矩阵 + `context-probe` + 最终恢复与在线冒烟 |
| **N25** | 必选 | **已关闭（本轮签署）** | K16 | 本报告与 `runs/n25-final-signoff/20261202-v1/` | §9.6/§9.7 机器可验证总账（1,605 实存文件核验，573 行工作表，53 必选子用例全覆盖）+ §10 十条逐条签署 + 全部文档同步 |

---

## 4. K01–K16 工作表聚合统计

来自 `runs/n25-final-signoff/20261202-v1/case_acceptance_worksheet.json`（总计 **573** 计划行、**570** 已执行、**563** 通过、**7** 保留非通过行对应 **6** 次保留历史尝试、**1** 可选跳过 `N14/CNC`、**2** 非必选多板跳过；同一测试行可同时归属多个 K 组，故分组合计大于总行数）：

| K 组 | 计划 | 已执行 | 通过 | 保留非通过（均有替代通过或说明） | 可选跳过 | 非必选跳过 |
|---|---:|---:|---:|---:|---:|---:|
| K01 配置与资源拒绝 | 106 | 106 | 105 | 1 | 0 | 0 |
| K02 域间内存边界 | 168 | 168 | 167 | 1 | 0 | 0 |
| K03 授权 | 63 | 63 | 60 | 3 | 0 | 0 |
| K04 缓冲区 | 29 | 29 | 29 | 0 | 0 | 0 |
| K05 启动与来源 | 65 | 65 | 65 | 0 | 0 | 0 |
| K06 现场与诊断 | 96 | 96 | 96 | 0 | 0 | 0 |
| K07 等待基础 | 32 | 32 | 31 | 1 | 0 | 0 |
| K08 截止与旧完成 | 160 | 160 | 159 | 1 | 0 | 0 |
| K09 调度契约 | 6 | 6 | 6 | 0 | 0 | 0 |
| K10 通信与 RPC | 136 | 136 | 135 | 1 | 0 | 0 |
| K11 容量与背压 | 29 | 29 | 29 | 0 | 0 | 0 |
| K12 协议与可选 CNC | 12 | 11 | 11 | 0 | 1 (`N14`) | 0 |
| K13 综合任务与压力 | 56 | 56 | 55 | 1 | 0 | 0 |
| K14 故障与看门狗 | 98 | 98 | 95 | 3 | 0 | 0 |
| K15 兼容性 | 12 | 10 | 10 | 0 | 0 | 2 (`F103 debug`/`实体 smoke`) |
| K16 证据与复现 | 13 | 13 | 13 | 0 | 0 | 0 |

---

## 5. 如实保留的历史失败与停止记录（零删改、零改判）

按冻结手册 §9.2 / §9.5 / §9.7，以下 6 次非通过样本原样保留于 `runs/`，绝不覆盖或改判为 PASS：

1. `runs/qemu-mpu/20261202-022302-375bf5/result.json`（`FAIL`）：Debug 10,000 次交错压力套件在默认超时内跑到 `3,452/10,000` 超时；在 300 s 超时重跑 `runs/qemu-mpu/20261202-030347-e266cd/result.json` 全数 PASS。
2. `runs/qemu-mpu/20261202-024855-4ea4a9/result.json`（`FAIL`）：历史 QEMU `LseReference` 测试夹具（`tests/qemu_mpu/src/lse_fixture.rs`）早于 `f411_lse_state.rs` 的 `CLOSING -> FINALIZED` 握手协议；按零改源码原则未修改夹具亦不改判，生产 LSE 路径已由 F411 四类 HIL（1,939,708 次实采）与 NTS 标定覆盖。
3. `runs/smoke/20261202_164815_27265d_f411-nucleo/control-pins-result.json`（`STOPPED-RETAINED`）：`pwm-half` 命中已知 16 采样 OpenOCD 相位混叠停止（TIM1 寄存器已确证 `CCR1=50, PSC=83, ARR=99`）；端点控制由 `runs/smoke/20261202_164914_17a9f4_f411-nucleo/` 完整闭合（注：寄存器读不替代示波器物理波形/光学观测）。
4. `runs/mpu-reference-watchdog-hil/20261202-165059-11f318/result.json` 与 `runs/mpu-reference-watchdog-hil/20261202-171403-c26924/result.json`（`STOPPED-RETAINED`）：升级后的 ST-Link 固件 `V2J48M35 (API v2)` 在运行态 STM32F411RE `WFI`（`DBGMCU_CR = 0`）下对非暂停多字突发 `read_memory` 稳定返回 `SWD_AP_WAIT (0x10)`；将非暂停观察命令展开为等价单元素读后，两项看门狗停喂（`20261202-172150-553b32`、`20261202-172259-2545cc`）及 5 角色栈采样（`20261202-172406-109d44`）一次全过。
5. `runs/mpu-reference-fault-hil/20261202-181758-233717/result.json`（`STOPPED-RETAINED`）：`closeout-v2` 中 `02-command-kernel-enabled` 硬件与固件行为 100% 正常（已触发 `MPU_FAULT` → IWDG 复位 → 输出 5 组健康记录与 10.91 s RAM 观测），仅因 11-10 旧版校验器 `reference_fault_observation.py` 未适配 11-12 新增的 `boot_banner::RECORD_BOUNDARY` 单 LF 分隔符而拒收；适配后于新建 `closeout-v3` 目录执行全部 43+1 格全数通过（替代样本 `runs/mpu-reference-fault-hil/20261202-183043-d51775/` 等）。

---

## 6. 冻结手册 §10 最终签收清单逐条核验

- [x] **条款 1**：N01–N24 全部 24 项适用必选交付与 53 项必需 K 子用例均有关闭记录与同候选复核；N14 及 CNC 专属项明确 `OPTIONAL`；N25 总账与复核满足签署条件。
- [x] **条款 2**：不依赖 CNC 业务的正常受保护参考固件（`3F158DE1` / `569F04B6`）运行冻结的 4 个非特权生产工作任务（`command`/`rx`/`tx`/`health`）+ Idle，逐任务确认 `CONTROL.nPRIV` 与私有域，全部跨域依赖均通过受控 SVC 服务。
- [x] **条款 3**：新等待协议严格截止（D-1/D/D+1）、唯一完成、无丢失唤醒与旧完成免疫；原可信同步与调度语义在双 Profile 独立回归通过（0 差异）。
- [x] **条款 4**：必选串口组帧/192–193 B 命令边界、复制消息/RPC、日志背压/公平（CTS 饱和与 Debug `TxReady` 背压）及健康契约全部通过，零容量缩减、零共享可写内存规避；Sender 容量 / Fake Bridge 单列 `OPTIONAL`。
- [x] **条款 5**：正常健康与看门狗、双停喂与故障后停止喂狗触发硬件 IWDG 复位恢复（`member-heartbeat-loss`、`health-worker-stall` + 8 格故障复位），以及 35 格专用故障非暂停 ≥10 s 稳定停机均具备同源 F411 实机证据。
- [x] **条款 6**：QEMU（464/466 + 双调度）、宿主（813）、多板与 Bench 构建（7/7）、F411 保护 APP 全套实机与 1 小时连续长稳（`K13.1`）均满足矩阵，全部失败与跳过如实计数留痕。
- [x] **条款 7**：延迟与临界区预算预先冻结（100 μs / 100 μs / 20 ms），在用户确认的两项 N22 路线 1 验收口径下全部达标关闭（`77.93 μs / 80.88 μs / 8,458.87 μs`）；无未经解释的死锁、复位、故障或数据丢失。
- [x] **条款 8**：正常健康循环、RX 统计复制、5 角色栈采样轮次/陈旧度（实测 `≤ 2,795.49 ms` / `≤ 2,724.84 ms`）与双配置静态+实机运行栈预算（Release MSP `3,096 / 4,304 B`，Debug MSP `6,620 / 7,848 B`、TX PSP `1,584 / 1,688 B`）分别独立给出证据，未混淆缓存值、预热或步长上限与峰值/微秒验收。
- [x] **条款 9**：配置、168 份生产源码、47 个不可变 ELF 快照、1,605 份原始日志均哈希可追溯；文档明确板上最终镜像、无 MPU 兼容模式、Bench 独立身份与残余保证边界。
- [x] **条款 10**：严格声明首版保证限定于已验证的 Cortex-M4 CPU 内存权限、静态多任务与受控服务边界，**未将 DMA、故障域恢复、设备安全停机、真实 CNC 运动、光学 LED / 外部示波器 PWM 波形或形式化证明宣称为完成**。

---

## 7. 最终板上状态（已现场在线核验）

- **当前板上固件**：普通受保护参考固件 Release `3F158DE122D3191DA617557B756A6AF5EE2F2E6B139530F64A51ED2BA7047F92`（`runs/build/20261201_201648_02ecc4_f411-nucleo_release_protected-reference/CortexOS.elf`）
- **烧录回读与启动复核**：Step 5 结束后全 `PT_LOAD` Flash 回读 `123,592 / 123,592 B` 精确匹配，严格启动冒烟通过（`runs/smoke/20261202_190657_62867e_f411-nucleo`，`boot_seen = true`，`5/5` 命令通过）。
- **收尾现场在线温热复核**：`runs/smoke/20261202_193321_bb566f_f411-nucleo`（5/5 命令 PASS，零残留 `openocd`/`probe-rs` 进程）：
  ```text
  STAT uptime=1610252ms reset=software wd=true feeds=6415 live=5 hb=4 stale=0 stack_warn=0 rx=178 tx=82600 rxov=0 txov=0 rxerr=0 txerr=0 txrec=0 rx_pending=0 tx_pending=0 line_drop=0 cmd_drop=0 queue=0
  ```
- **后续演进（不阻塞首版签收）**：F411 默认模式切换、动态受保护任务创建/删除、通用协作退出、故障域恢复及可选 CNC/Fake Bridge 扩展均按冻结手册 §10 另立后续计划；现有配置拒绝与安全边界保持有效。
