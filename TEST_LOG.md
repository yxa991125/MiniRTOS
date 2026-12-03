# 测试日志

## 2026-12-02 原生 MPU 首版 F411 实机收尾全矩阵与 N25 终签验证

- **冻结候选与总账核验**（`runs/n25-final-signoff/20261202-v1/candidate_acceptance_ledger.json`、`case_acceptance_worksheet.json`）：`assemble_n25_ledger.py` 全盘核验 **1,605** 个实存证据文件、**47** 份同源构建（`3F158DE1`/`569F04B6`/`71F52ACA` + 43 故障探针 + 1 上下文探针，168 份生产源 **0 漂移**），工作表 **573** 计划 / **570** 已执行 / **563** 通过 / **7** 保留非通过（6 次独立尝试，均如实留痕） / **1** 可选跳过（`N14/CNC`） / **2** 非必选跳过；24/24 必选 N 条目关闭，§10 十条全满足。
- **宿主机收尾脚本 OpenOCD-Jim 回归**：看门狗 `91/91`（`runs/n22-route1/20261202-closeout/swd-fix-wd3`）、5 角色采样 `20/20`（`swd-fix-samp`）、控制引脚 `14/14`（`runs/cp-test-1202b`）、背压 `40/40`（`runs/reference-backpressure-tests/20261202-174058-1686c2`）、背压 HIL `30/30`（`runs/reference-backpressure-hil-tests/20261202-174215-dce984`）、TX 暂停 `9/9`（`runs/reference-tx-pause-tests/20261202-174359-3066a2`）、43 真实故障计划观察器 `9/9`（`runs/n22-route1/20261202-closeout-v3/step5-offline/tests.log`）与 PowerShell AST 检查全部 PASS。
- **双配置静态预算与 Release/Debug 实机 MSP+背压 (`N03`/`K11.1`)**：`runs/n22-route1/20261202-closeout-v2/normal-budget.json`（398 输入，Debug MSP `7,848 B` / PSP `240/1672/1688/3048/3712 B`，Release MSP `4,304 B` / PSP `84/332/212/960/1136 B`）；Release 同周期 MSP 观测 `runs/mpu-reference-resource-hil/20261202-164604-a9ea5d`（15.64 h 零复位，实测 `cached_used = raw_used = 3,096 B <= 4,304 B`，`123,592 B` Flash 匹配）；Debug `569F04B6` 严格启动（`20261202_172618_77ef65`）+ 60 s 基线压测 `404/404`（`runs/soak/20261202-closeout-debug-baseline`，`observed_ms=61,932`）+ 真实 `-DebugTxPause` 背压观测 `runs/mpu-reference-backpressure-hil/20261202-174436-5fc259`（`ticket=107,457`、Debug MSP `6,620 B <= 7,848 B`、TX PSP `1,584 B <= 1,688 B`、IRQ6 恢复、guard 完好），随后刷回 `3F158DE1` 并通过启动冒烟（`20261202_174659_364a2e`）。
- **控制引脚、帧界、双停喂看门狗与 5 角色栈采样 (`N13`/`N16`/`K03.3`/`K11.5`/`K12.1`/`K14.2`)**：控制引脚全量轮 `20261202_164815_27265d`（`baseline`/`led-on`/`led-toggle` 通过，`pwm-half` 确证 TIM1 `CCR1=50` 并保留已知相位混叠停机）+ 端点轮 `20261202_164914_17a9f4` 全通过；组帧 `-FramingValidation`（`20261202_165023_69454f`）与 `-MaxLineValidation` 192/193 B（`20261202_165030_a99450`）通过；看门狗双停喂 `member-heartbeat-loss`（`runs/mpu-reference-watchdog-hil/20261202-172150-553b32`）与 `health-worker-stall`（`runs/mpu-reference-watchdog-hil/20261202-172259-2545cc`）均实测 IWDG 复位恢复通过（保留前期 ST-Link `V2J48M35` 多字读停机记录 `165059`/`171403`）；5 角色非暂停栈采样 `runs/mpu-reference-sampling-hil/20261202-172406-109d44` 通过（9 次一致观测、0 遗漏轮次、2,750–2,770 ticks，经 N22 `f_floor` 条件物理换算最长轮 `<= 2,795.49 ms` / 最大年龄 `<= 2,724.84 ms <= 10,000 ms`）。
- **43 格故障隔离、>=10 s 停机、IWDG 复位、诊断边界与上下文/FP/嵌套中断 (`N18`/`N19`/`N24`/`K02`/`K05`/`K06`/`K14`)**：`runs/n22-route1/20261202-closeout-v3/step5-physical-result-20261202T110701706765Z.json` 一次性 **44/44 全通过**（35 格禁用看门狗非暂停稳定停机 `>= 10 s` + 8 格启用看门狗 IWDG 复位恢复 + 1 格 `context-probe` `irq-fp-padded` `runs/mpu-context-hil/20261202-190553-6da46e`；保留前期 `boot_record_boundary` 解析停止样本 `20261202-181758-233717`）。
- **最终板上状态**：已恢复普通 Release `3F158DE1` 并通过全 Flash 回读（`123,592/123,592 B`）、严格启动冒烟（`runs/smoke/20261202_190657_62867e_f411-nucleo`）与收尾现场在线温热 5 命令冒烟（`runs/smoke/20261202_193321_bb566f_f411-nucleo`，`uptime=1610252ms`, `feeds=6415`, 0 错，0 残留调试进程）。详见 `docs/dev/MPU_FINAL_SIGNOFF_REPORT_2026-12-02.md`。

## 2026-12-02 N22 路线 1 完整物理时序、同候选离线全矩阵与 F411 1 小时耐力验证

- 静态资源准入（`runs/n22-route1/20261201-resource/admission/result.json`、`timing-budget.json`，602 项输入零漂移）：冻结候选对 `3F158DE1`（普通 Release）/ `71F52ACA`（计时 Release）22 阶段完整 MSP 4,328 / 4,304 B（<= 8,192 B），单阶段最大增量 28 B（<= 64 B），静态 RAM 增量 4,096 B（<= 4,096 B），五任务基础 PSP 全在界内；168 项原生拒绝控制、4/4 `-TimingLseOfflinePlan`、20/20 v2 协议测试、19/19 prepared readout 测试全部通过。
- F411 四类正式实机 HIL（`71F52ACA`，1800 kHz，探针 `0483:374b:02290191523200213638414B`，`COM6`）：`normal`（`runs/mpu-lse-load-hil/20261201-220113-fa66f4/`）、`errors`（`20261201-220511-8792ac/`）、`pressure`（`20261201-220911-7f48d8/`）、`cts`（`20261201-221710-8102b9/`，50.75 s CTS 保持、`log_queue_full_observed=true`、`diag_drop_delta=5`）全部完成，累计 419,049 次 SVC、1,939,708 次 LSE 捕获（错误/拒绝均为 0，`cold_prefix_covered=true`、`full_metric_window_covered=true`），每轮均恢复普通 `3F158DE1` 并通过 5/5 冒烟检查。首次 CTS 白名单拒绝目录 `20261201-221320-4e87df/` 原样保留。
- 三运营商 RFC 8915 NTS+LSE 实机标定与静态未包络边界：22/22 离线单元测试通过；实机 `runs/n22-route1/20261202-nts-lse-cal-v2/nts-lse-calibration.json` 经 `nts.time.nl`（Stratum-1 `TMNL`）、`time.cloudflare.com`、`virginia.time.system76.com` 独立 TLSv1.3+AEAD 校验且频率区间重叠，得出 `f_lse_low_cal_hz=32,137.297059 Hz`、500 ppm 转移后 `f_lse_low_hil_hz=32,121.228410 Hz`、各负载物理频率下界 `83.234–83.286 MHz`（普通 APP 恢复冒烟 `runs/smoke/20261202_012224_ba828b_f411-nucleo`）。ARM ELF 静态分析（`runs/n22-route1/20261202-evidence/svc-unwrapped-bound.json`）给出未包络自身 `200 cycles`（含 prio-0 两端抢占 `5,007 cycles`）。精确有理数换算（`n22-physical-timing-evidence.json`）：按用户确认的两项 N22 口径，最坏 `mask_upper_us=77.93 us <= 100 us`、`svc_own_upper_us=80.88 us <= 100 us`、`ready_responded_max_us=8,458.87 us <= 20,000 us` 全部达标；极端 prio-0 双边叠加 `138.59 us` 与线程包络 `zero_switch_max`（`17,734–21,846 cycles`）明确分离保留；首次标定因 FROZEN `window.end` 误报的 `20261202-nts-lse-cal/` 原样保留。
- 同候选离线全矩阵（0 源码变更）：宿主 86 套件 / 813 项全 PASS（`runs/host-tests/20261201-201921-b3a922/`）；五板+Bench 兼容回归 7/7 PASS（`runs/regression/20261202_020454/`）；QEMU 调度契约 Debug（`20261202-020416-contract-79b16e`）与 Release（`20261202-020504-contract-be51aa`）双 PASS；QEMU MPU Debug/Release 各 43 项（各 175 次运行）、双 Profile 全部 14 项 10,000 次压力套件（各 40 次运行）、双 Profile `SvcEnvelope` 及 Release `Preflight/Authorization/Isolation/RpcLate` 累计 464 次 CPU 运行全 PASS；固件身份 70 项内存规则 + 6 项离线 CLI 拒绝 + 3 份冻结 ELF 符号边界全 PASS。Debug 60 s 超时记录 `20261202-022302-375bf5`（已以 300 s 在 `20261202-030347-e266cd` 通过）及旧夹具 `lse_fixture.rs` 失败记录 `20261202-024855-4ea4a9` 均原样保留。
- F411 1 小时普通保护 APP 耐力实机测试（`K13.1`，`3F158DE1`，`-NoFlash -NoReset -FullHealth -ReferencePressure -DurationSec 3600`）：`runs/n22-route1/20261202-endurance/soak/session/summary.json` 与独立逐行重放回执 `runs/n22-route1/20261202-endurance/hour-content-replay.json` 全 PASS：实测 3,602,034 ms（MCU uptime 增量 3,651,039 ms、零复位），29,676/29,676 `STAT` 帧与 178,056 行原始输出逐字节一致，729 组周期健康与采样全通过，IWDG 新增喂狗 14,565 次，RX +148,360 B / TX +27,118,762 B，全错误/丢弃/告警计数为 0，五任务最小栈余量 `108/812/428/458/760 words` 均高于 64w 门槛；结束后 `COM6 PING -> PONG` 正常，无残留调试进程。详细汇总见 `docs/dev/N22_ROUTE1_TIMING_REPORT_2026-12-02.md`。

## 2026-11-30 QueueSend A/B 实验交付复核

- A1/A2/B1 共 768 次目标调用及 B2 普通、错误、压力、CTS 四类负载已完成。最终审计核对 4630 个文件，报告的 10 个证据链接均可用，报告与回执哈希一致。交付回执：`runs/queue-cost/20261130-final-delivery/result.json`。
- 普通 APP 已恢复，加载段回读、新鲜启动和五命令检查通过。完整 SVC 与屏蔽段的物理 100 us 判定均为未能判定。本次完成既定实验及结论交付，不是整个 MPU 验收。汇总见 `docs/dev/QUEUE_COST_EXPERIMENT_REPORT_2026-11-30.md`。

## 2026-11-30 F446 探针对 F411 的交叉连接

- 19:25 至 19:30（北京时间）恢复正式 CTS 批次：离线入口 `runs/mpu-lse-load-hil/20261130-192541-03727c/` 通过后，原 1800 kHz 正式流程 `runs/mpu-lse-load-hil/20261130-192641-c3b6cf/` 完成。保留 CD52 计时候选、原四处运行中检查、50 s hold / 55 s release gate、原 CAPTURE 和 750 ms 停核限制。四处检查分别耗时 20.6359、28.6156、25.2242、20.8727 ms，均通过；hold 期间无输入、无重试，负载在 CAPTURE 内完成。FROZEN 后 SRAM 双副本一致，含恢复运行的停核时间 360.3021 ms；LSE 采集 484959 次，释放状态检查通过。随后恢复原正式配对普通 692F 镜像，加载段回读一致，新鲜启动横幅及五条命令全部通过，见 `runs/smoke/20261130_193008_4e835d_f411-nucleo/`。本次正式读回成功不能回写此前失败，也不能由此断言 WFI 故障根因已完全确定。
- 新批次独立复核及哈希索引：`runs/queue-cost/20261130-cts-review/result.json`。SVC 完整包络最大 568448 cycles / 6768 ticks，见证含 3 次切换；配对发布区间最大 8343 cycles，不含完整异常端点。屏蔽段原始最大 7230 cycles，原名义上界 88 us，对应原规则缩放计数 7392 cycles；满足 100 us 需可信频率下界至少 73.92 MHz。当前物理频率下界仍为空，SVC 和屏蔽段独立判定均为未能判定；没有扣除调度时间、改阈值或宣布物理性能 PASS。冻结文件哈希匹配，工具进程正常结束。原 A1/A2/B1 768 次实验未重跑。

- 19:21（北京时间）用户批准的一次短暂停核对照已完成：`runs/queue-cost/20261130-original-probe-control/halt-control-20261130-112132-969670/`。原 CN2 通路、原探针 V2J48M35、1800 kHz，F411 IDCODE=10006431；先确认目标非 halted/lockup/reset 状态，再请求 halt，读取同一 Flash 256 B，随后 resume。数据与普通 0082 ELF 加载段逐字节相同，READ_CODE=0、RESUME_CODE=0；从 halt 请求前至 resume 返回的服务端时间为 41 ms，低于本次 250 ms 目标。恢复后 DHCSR=01010001；DBGMCU 两个 freeze 寄存器前后均为 0，未冻结看门狗，未复位、烧录或修改配置寄存器。OpenOCD 报告停在 SysTick Handler，不能把此项当作直接观测到 WFI 根因。工具退出 0、进程已结束、冻结文档与镜像基线匹配；一次性调用标记防止脚本误重复执行。结论：1800 kHz 并非在所有目标状态下均无法块读取，停核状态已出现正确读取；运行中失败与停核成功的状态相关对照成立，但单次跨时刻实验不能唯一归因于 WFI，也不证明正式 SRAM 全量读回已满足 750 ms。未运行 CTS，未改正式采集器。

- 等待短暂停核对照确认期间，完成一次离线包络计数交叉检查，无硬件访问。`runs/queue-cost/20261130-error-envelope-review/result.json` 核对已封存 calls.json 的 SHA-256、768 个唯一调用及 96 个立即错误样本。B1 条件 10 首次包络为 5397 cycles / 65 ticks，后七次为 12313 / 147；条件 30 首次为 6129 / 73，后七次为 13029 / 155。两个条件的计时器包络均多 82 ticks，包络减配对 handler 的差额均由 165 增至 7081 cycles（增加 6916）。长包络不只出现在 DWT cycles 字段；但两个计数器不能单独确认中断来源或独立物理频率。B1 没有逐调用 IRQ 轨迹及两侧边界时间戳，因此本次仍不把差额归因为 SysTick、MPU 或复制操作，不扣减样本、不修改验收结果。

- 17:46 至 17:47（北京时间）950 kHz 传输预算与分层计时：`runs/queue-cost/20261130-original-probe-control/transport-budget-20261130-094559-999475/` 在原 CN2 通路读取 8016 B，全部匹配，耗时 1236.4483 ms，超过 750 ms；该 PASS 仅指读取正确。随后 `transport-budget-20261130-094710-700537/` 用独立诊断 Reader 在每条原 read_memory 周围加入 Tcl 毫秒时间戳，保持地址、分块、双副本不变。8016 B 全部匹配，总耗时 1198.2964 ms；48 个载荷请求的服务端读取时间之和为 907 ms，主机 exchange 时间之和为 1189.3012 ms。服务端毫秒分辨率和新增命令存在观测开销，不把差额作为精确 USB/TCP 成本，也不从正式指标扣除；结果表明仅消除 Python/TCP 往返不足以解释或消除本次全部延迟。两批均未停核、复位或烧录，前后 DHCSR=01010001，基线不变，进程已结束。此处运行中 Flash 与正式停核 SRAM 不同，不能据此证明正式停核状态必然同样超时；尚未修改正式 collector 或运行 CTS。

- 17:45（北京时间）中间速率单次对照：原 CN2 通路、OpenOCD 950 kHz，读取 0x08000000 的 64 words 成功。证据 `runs/queue-cost/20261130-original-probe-control/read-current-20261130-094504-489219/`：256 B 与普通 APP ELF 加载段一致，READ_CODE=0，F411 IDCODE=10006431，前后 DHCSR=01010001，V2J48M35，exit=0、未超时。仅诊断脚本增加 950 kHz 选项；正式采集配置未变，无复位、停核或烧录请求，冻结及镜像基线匹配。单块成功尚不代表连续读取稳定或完整采集满足 750 ms。
- 17:40 官方工具同速率对照：`runs/queue-cost/20261130-original-probe-control/read-current-20261130-094031-395014/` 在 CN2、480 kHz 下读取同一 256 B，逐字节匹配，CubeProgrammer 报告读取耗时 51 ms，exit=0。与上一 OpenOCD 约 48 ms 观测接近，但工具计时端点及日志开销不同，不作精确相减；现有证据不支持把延迟全部归因于 Python/TCP。无复位、停核或烧录请求。

- 17:38（北京时间）单块诊断：`runs/queue-cost/20261130-original-probe-control/read-current-20261130-093847-424404/` 在 CN2 原通路、480 kHz、OpenOCD -d3 下读取同一 256 B，数据匹配、前后 DHCSR=01010001，PASS；无复位/停核/烧录请求。原始日志直接显示 adapter_read_memory(0x08000000,4,64)，从该行时间戳 580 ms 到结果 echo 命令 628 ms 约 48 ms。本轮通过启动 Tcl 文件执行，未使用 Python Tcl TCP 往返，因此该单块延迟不能全部解释为 Python 解析或 TCP 往返；调试输出本身影响耗时，不把 48 ms 当正式无扰动基准。日志没有出现 WAIT 重试报告，但不能排除探针内部等待。检查对应 91bd278 源码 target.c / stlink_usb.c，可见批量 target_read_memory 和 READMEM_32BIT 路径，不支持“每个 word 必然单独一次 USB”的猜测。来源：https://raw.githubusercontent.com/zephyrproject-rtos/openocd/91bd278/src/target/target.c 与 https://raw.githubusercontent.com/zephyrproject-rtos/openocd/91bd278/src/jtag/drivers/stlink_usb.c 。只作为与报告版本对应的源码分析，不声称独立证明本地二进制的完整构建来源。

- 17:34 至 17:35（北京时间），原 CN2 通路 480 kHz 同块读取 PASS，256 B 与普通 APP 一致，证据 `runs/queue-cost/20261130-original-probe-control/read-current-20261130-093430-697529/`。随后独立只读传输诊断 `transport-budget-20261130-093546-618876/` 复用正式 Reader 的九组数据大小、双副本、256 B 分块及 1 KiB 边界，把地址映射到普通固件的已知 Flash（不是实际指标 SRAM，也未停核），8016 B 全部匹配，耗时 1779.520 ms。诊断功能 PASS，但 payload_only_below_halt_limit=false，不能满足正式完整读回的 750 ms 限制。18 条分组记录与原始 Tcl 回包已保存，所有进程已结束、镜像及冻结基线不变；无烧录、复位、停核或寄存器写入请求。未因此运行正式 CTS 或改变时限。
- 同批离线预算从当前计划/Reader 得到单副本 4008 B、双副本 8016 B。依据 Arm ADIv5 IHI0031 的 8-bit request 与 32-bit read data，仅计这 40 个时钟/word，100 kHz 的最低耗时已为 801.6 ms（未计 ACK、parity、turnaround、AP 设置、USB/主机和时钟审计）；因此不能直接将既有 750 ms 协议改用 100 kHz。来源与排除项写入 transport-budget 批次 budget.json；该推导不提供 CPU/SVC 延迟结论。初次离线构造 Reader 未提供本地连接描述而报 AttributeError，未访问设备；随后用仅含 getpeername 的离线对象取得区域大小。

- 17:32（北京时间），用户要求下一步后，保持 CN2 原通路，先确认无调试工具进程，再执行一次 OpenOCD 100 kHz、同地址 0x08000000、同长度 64 words 的读取。`runs/queue-cost/20261130-original-probe-control/read-current-20261130-093232-359614/` 为 PASS：256 B 与普通 0082 ELF 加载段逐字节相同，READ_CODE=0、exit=0、未超时，前后 DHCSR=01010001，探针 V2J48M35、F411 IDCODE=10006431。没有请求复位、停核、烧录或寄存器写入，镜像及冻结基线匹配。与 17:15 同通路 1800 kHz 失败形成速率对照；两次非同时观测，不据此证明唯一根因。正式 CTS observer 的 1800 kHz 配置尚未调整，100 kHz 单块读取成功不等于整场正式采集通过。

- 17:15（北京时间），用户确认移除 CN4 回接四线、恢复两个 CN2、BOOT0/PB2 保持低电平并重新接回 F411 USB。执行前未发现调试工具进程；一次原板内通路 OpenOCD 1800 kHz read_memory 对照仍失败，证据 `runs/queue-cost/20261130-original-probe-control/read-current-20261130-091543-227089/`。探针仍为 V2J48M35，F411 IDCODE=10006431，电压约 3.277 V；读取 0x08000000 的 64 个 32-bit words 返回 READ_CODE=1、没有数据。前后 DHCSR=01010001；工具进程 exit=0（错误由 Tcl catch 捕获），检查器正确判 FAIL。没有请求复位、停核、烧录或寄存器写入，冻结及镜像基线匹配，没有重复该次读取。该失败不依赖外部回接线，但未确定高速读取失败的具体原因，也没有在本次原 CN2 通路追加低速实验。

- 17:12 离线补验：新增集成断言检查全部计划输入实际文件哈希、历史工具与当前执行工具的分别绑定、默认来源漂移拒绝及错误镜像拒绝。`runs/queue-cost/20261130-retained-source/cts-tests-v2/` 的 21 项中一项发现缺少当前工具输入条目，失败保留；补入两项条目后 `cts-tests-v3/` 21 项全部通过。正式 CTS 离线入口再次通过，证据 `runs/mpu-lse-load-hil/20261130-171222-6b5a85/`，hardware_access=false、hardware_entry_executed=false。50 秒 hold、55 秒释放门、四处 live guards、原压力负载及普通恢复镜像的断言继续通过。本批没有访问板卡，等待用户恢复 CN2 接线。

- 17:06 至 17:08，原探针 V2J48M35、CN4 同板回接条件下的读取检查保存在 `runs/queue-cost/20261130-original-probe-control/`：`read-current-20261130-090647-185431` 官方 CLI 100 kHz 256 B 与原普通 ELF 向量区一致，工具 exit=0；脚本仅在封存后控制台输出遇到 GBK 编码异常，后续改为 ASCII JSON 输出，没有因此重跑。`read-current-20261130-090748-383683` 原 OpenOCD observer 1800 kHz dump_image 失败，进程 exit=1、无超时，缺少末次 DHCSR。`read-current-20261130-090833-467149` 同配置 read_memory 64 words 返回明确失败，catch 后进程 exit=0 仍正确判 FAIL。`read-current-20261130-090851-547011` 仅诊断速率改为 100 kHz，64 words 全部匹配，PASS。后两批 DHCSR 前后均 01010001，没有观测到 halt/lockup。原 observer、固件、阈值和冻结文件不变；诊断低速成功不计正式 CTS 通过，不重跑已完成 A 矩阵。

- 用户完成 USB 拔插后，`runs/queue-cost/20261130-original-probe-control/persistence-20261130-084320-412600/after-replug/` 枚举同一原探针为 V2J48M35，版本保持、基线校验通过，仅枚举，没有目标操作。随后 17:04 单次 100 kHz HOTPLUG 在已确认 CN2 取下及同板 CN4 回接条件下成功：Device ID=0x431、Rev A、512 KiB、3.28 V，exit=0、无超时，冻结文件不变。原始命令及输出位于 `runs/queue-cost/20261130-original-probe-control/attempt-20261130-090440-754615/`。命令未请求复位、停核、擦写；输出中的 Reset mode: Software reset 是工具报告的模式字段，不是本次发送复位命令的证据。本次只证明原探针在该接线和速率下的身份连接恢复，不代表 CN2 通路、运行中读取或 CTS 已通过。

- 保留候选来源绑定的 11 项单测通过（`runs/queue-cost/20261130-retained-source/tests-v1/`），既有 CTS 离线测试 18 项通过（`runs/queue-cost/20261130-retained-source/cts-tests-v1/`）。正式离线计划 `runs/mpu-lse-load-hil/20261130-165845-7a454e/` 通过，硬件访问为 false；采用四项固定原源码哈希及两项历史资源工具绑定，未重建固件或改动门槛。此前 `20261130-165551-7bc8a3` 的历史资源工具不匹配失败保留。

- 16:46 至 16:47（北京时间），等待用户完成探针 USB 拔插期间，通过正式 `run_mpu_hil.ps1` 的 TimingLseOfflinePlan 模式核对原 CD52/692F、原资源预算及 CTS 压力配置，没有枚举或连接板卡。结果 `runs/mpu-lse-load-hil/20261130-164657-b2c996/result.json` 为 failed / source drift: build.rs，hardware_access=false。后续逐项比对 168 项构建来源，仅 build.rs、Cargo.toml、scripts/build/build_board.ps1、src/task/scheduler.rs 四项变化，均为后来新增的可选 awake/WFI 诊断支持；对应历史 inputs 快照四项哈希均匹配原候选。详见同批 source-drift-review.json。本轮没有删除诊断功能、改写旧哈希、绕过来源检查或重建固件。正式 CTS 运行前还需解决原候选来源与当前工作区的明确绑定，不能把恢复探针后直接重跑视为已具备全部前置条件。

- 16:43（北京时间），用户单独批准原探针一次官方升级及断电保持检查。新批 `runs/queue-cost/20261130-original-probe-control/persistence-20261130-084320-412600/` 核对工具、两镜像、冻结文件和唯一原探针后，执行官方 `java -jar STLinkUpgrade.jar -sn 02290191523200213638414B`，未使用强制或类型变更参数。升级器报告 V2J28M18 -> 2.48.35、成功并退出 0；随后 CubeProgrammer 仅枚举，报告同序列号 V2J48M35。全程没有目标连接、下载、复位或 Option Bytes 命令，升级进程正常结束。当前等待用户仅拔插 USB 后做独立版本枚举，不计 SWD 修复或 CTS 通过。
- 本批离线复核 11 月 25 日升级 review 的 38 个引用哈希全部匹配，原始升级成功、新版本枚举与重连旧版本记录确实同时存在，不能据此解释其机制。首次 PowerShell 汇总序列化消耗异常，已确认本轮只读进程 PID 35256 后停止，未生成汇总文件、未访问 USB；随后 Python 结构化审查保存于本批 historical-checks.json。当前工具、两镜像、冻结文件共 8 项与历史 baseline 一致。版本解析离线 5 项检查通过，不计板卡验证。

- 用户随后确认 16:34 回接检查对应的两个 CN2 跳线帽已取下、CN4 到同板 CN7 四线连接完成。确认另存于该批 `wiring-confirmation.json`，原命令、结果和完整性清单不改写，未重新访问板卡。按用户确认的接线，本次是绕过 CN2 跳接路径后原探针仍失败；CN2 接触不良作为唯一原因的解释受到削弱，重点转向原 ST-Link 及其仍共用的输出电路/连接、固件或主机访问因素，尚不能确定具体元件损坏。

- 16:34（北京时间），按用户指定执行 CN4 回接场景下的原探针单次 100 kHz HOTPLUG 身份检查。执行前无相关调试进程；命令明确选择 `02290191523200213638414B`。输出 V2J28M18、3.28 V、`Unable to get core ID` / `No STM32 target found!`，退出码 1，无超时，进程已结束，冻结哈希不变；无复位、停核、擦写或追加重试请求。记录：`runs/queue-cost/20261130-original-probe-control/attempt-20261130-083445-447249/`。用户要求执行此前所述回接测试，但未单独提供完成接线确认或照片，脚本明确记录物理接线未独立核实；因此本次可确认原探针连接仍失败，暂不将其作为已证明绕过 CN2 后仍失败的硬件结论。

- 16:25（北京时间），用户确认移除外接四线、恢复 F411 两个 CN2、BOOT0 接 GND 且仅连接 F411 USB。PnP 识别 ST-Link Debug/COM6，执行前未见相关调试进程。唯一一次官方 `-c port=SWD sn=02290191523200213638414B mode=HOTPLUG freq=100` 返回 `Unable to get core ID` / `No STM32 target found!`，探针 V2J28M18、电压 3.28 V；退出码 1、未超时，进程已结束，冻结哈希不变。没有请求复位、停核、擦写、升级或 Option Bytes 修改，未追加重试。原始输出、命令和校验清单：`runs/queue-cost/20261130-original-probe-control/attempt-20261130-082528-063370/`。原板载通路在普通 APP 恢复后、100 kHz 下仍失败；外接探针成功不等于原通路修复，且两组同时改变探针及信号路径，不能直接确定具体损坏元件。工具此次并未输出 probe-rs 的 JtagNoDeviceConnected 字面错误。

- 16:04（北京时间），用户确认 BOOT0 接 GND 后人工复位，普通 APP 无烧录、无自动复位的 warm smoke 通过新鲜串口入场及五命令 5/5：`runs/smoke/20261130_160403_3e7c4d_f411-nucleo/`。使用普通 0082 元数据、COM6 和外接探针选择；本次未操作 SWD。STAT 为 `wd=true feeds=163 live=5 stale=0 stack_warn=0`，RX/TX 错误、溢出和丢弃计数均为 0。采集含 `boot ok (F411)`，但 warm smoke 未包围复位，不能作为新鲜启动时延证据。此前人工启动观察 `runs/queue-cost/20261130-cross-probe/manual-startup-20261130-075412-5512858/` 已在 180 秒窗口内未见横幅而失败，用户复位确认在窗口结束后到达；原失败保留。结合此前完整 Flash 比较，普通 APP 已恢复运行；原探针故障、CTS 和性能验收不因此关闭。两份冻结 Goal SHA256 复核仍与基线一致。

- 等待用户确认 BOOT0 改低期间，既有人工启动采集器新增显式 ExternalProbeRestore 选择，绑定本次普通 0082 镜像、完整读回文件和成功回执，输出写入本次 cross-probe 目录；历史默认路径不变。OfflineTests 六项横幅检查通过；RecoveryPreflightOnly 实际核对新恢复状态、512 KiB 回读哈希与 ELF 哈希通过，两者均未枚举/打开串口或操作板卡。此为采集准备，不计启动或五命令通过。

- 固定 CubeProgrammer/同外接探针/Flash 首 256 B 的速率对照：`small-read-20261130-071508-880889/` 在 1800 kHz 失败，`small-read-20261130-071519-538640/` 在 100 kHz 成功读回 256 B 全 FF。没有复位、擦写或修改保护设置。此对照表明当前配置的读取结果随速率变化，不能单凭此认定具体电气元件故障。
- 15:15:44 至 15:18:57（北京时间），获批恢复的 `restore-20261130-071544-854672/` 全程选择 F446 探针、100 kHz：完整 512 KiB 擦前读回全 FF，Option Bytes 与原备份匹配后，调用既有 `scripts/build/flash_board.ps1` 恢复普通 0082 ELF（未使用 SkipVerify 或 ResetAfter）。正式下载和校验成功，独立 CubeProgrammer 再次完整读取 524288 B，与该 ELF 所有 Flash 加载段及其余 FF 区域逐字节一致，SHA256=`08BA988F32CF5143449A0EF13189788D91436F001C477632B0432BD0C173BDFE`。Option Bytes 前后相同，冻结文件哈希未变，全部子进程正常退出、未超时。该整片哈希对应本次空白底图加普通 ELF，不沿用上次保留其他区域数据的整片哈希。没有更改 F446 固件或升级探针。此时结果为 flash-verified-awaiting-boot，尚未证明普通 APP 启动；已请用户将 F411 BOOT0 改为低电平，先不复位，等待准备 COM6 采集。所有新目录位于 `runs/queue-cost/20261130-cross-probe/`，旧高速失败不改写，100 kHz 恢复不作为原 CTS 或性能验收通过。

- 15:10 至 15:13（北京时间）的小读/传输对照：`small-read-20261130-071022-707476/flash-result.json` 证明 Flash 首 16 B 成功读回全 FF，工具当时报告 Core is running；随后主机打印非 UTF-8 进度条的替换字符触发 GBK UnicodeEncodeError，未执行该脚本剩余两项。原始日志和单项成功回执保留，不能把包装器异常算作芯片读取失败。修正为仅打印 ASCII JSON 后，独立 `small-read-20261130-071108-966840/` 只补读 SRAM/Option Bytes 各 16 B，两项成功，Option Bytes 为 `EF AA 10 55 EF AA 10 55 FF 3F 00 C0 FF 3F 00 C0`，与原备份一致。
- `restore-20261130-071156-438789/` 尝试将完整核对拆成 8 个 64 KiB 块，首块停核上传即报 Data read failed，因此未读取余块或烧录。随后 `restore-20261130-071322-685018/` 复用既有正式 OpenOCD readback_config（每块 64 个 32 位字）：成功检测 Cortex-M4，停核 PC=0x1FFF1C18，首个 256 B Flash 块读取失败；DEBUG_FREEZE 原值 0 已恢复为 0，输出恢复并 resume 回执，进程退出码 1、未超时。此时最后观察更新为 ROM 区停核后已请求并报告恢复运行，不再沿用上一组持续停核状态。两批均 flash_attempted=false、冻结哈希不变，没有擦写或 Option Bytes 修改。16 B 可读、256 B/64 KiB/512 KiB 在对应工具路径下失败，不足以区分长度、访问宽度、探针固件或电气信号原因；不将小读成功当作完整恢复通过。所有路径均位于 `runs/queue-cost/20261130-cross-probe/`，没有继续扩大读数扫描。

- 用户批准结束空白诊断并恢复普通 APP 后，复核普通 0082 和计时 CD52 ELF 哈希、COM6 父设备身份。15:07:37 的 `runs/queue-cost/20261130-cross-probe/restore-20261130-070737-331202/` 在烧录前 512 KiB Flash 上传时报 Data read failed；F411 身份识别成功，未调用正式 flash 入口。15:08:24 的独立停核对照 `restore-20261130-070824-988104/` 输出 Core halted / Core is halted，但同一范围上传仍报 Data read failed。两批均正常退出码 1、无超时、flash_attempted=false、冻结哈希不变；没有擦写、升级或 Option Bytes 修改，也未自动复位或恢复运行。第二批结束时最后观察为核心已停机，不能沿用此前 ROM 正在执行的状态。当前只证实身份读取及停核可用，完整 Flash 读取和普通 APP 恢复尚未通过；尚不能判断原因在传输大小、地址访问、工具实现或连接质量。两批原件及脚本快照保留。

- 用户报告两板四线连接完成；PnP 同时识别原 F411 探针 `02290191523200213638414B` 与 F446 探针 `066CFF535550755187035323`，状态 OK，执行前未见 CubeProgrammer/probe-rs/OpenOCD 进程。15:00:13（北京时间）开始唯一一次明确指定 F446 探针的 `mode=HOTPLUG freq=1800` 连接，成功读取 Device ID=0x431、STM32F411xC/E、Rev A、512 KiB、Cortex-M4。探针 V2J37M26，电压 3.25 V；退出码 0，未超时，冻结文件哈希不变。证据：`runs/queue-cost/20261130-cross-probe/attempt-20261130-070013-165340/`。
- 此次证明外接 F446 探针可以连接 F411 的 SWD，原 F411 目标调试接口并非完全无法工作，当前电脑至少能完成这一探针/目标组合的连接。故障范围收敛至原探针及其板内连接/配置等组合相关因素，不能仅凭该次成功断言原探针芯片损坏；新板自连接失败的原因仍未确定。没有擦除、烧录、升级或显式复位请求；工具输出的 Reset mode: Software reset 为配置字段，不单独作为发生复位的证据。本次没有读取整片 Flash 或重跑 CTS/性能测试，不宣称普通 APP 恢复。

## 2026-11-27 用户 Flash 全部擦除

- 16:55:36（北京时间），新 F446 探针同速、同序列号的 probe-rs info 对照已终止，未超时。原始输出为 `Failed to identify target using protocol SWD`、`JtagGetIdcodeError`，未取得目标身份。工具进程退出码虽为 0，不能据此判断连接通过。未请求复位、擦除、编程或升级；移除子进程 PROBE_RS_* 环境覆盖并显式指定 SWD/1800 kHz/序列号，冻结哈希不变。证据：`runs/queue-cost/20261127-f446-probe-control/attempt-20261127-085536-368199/`，含探针调试日志。此结果说明新板自连接问题不只表现于 CubeProgrammer 的超时，尚未区分共同主机环境、新探针或 F446 目标状态，也不证明新探针已知正常；没有进行两板交叉接线。

- 16:18:29 至 16:18:44（北京时间），用户确认 F446 CN2 正常、旧程序未知，并明确允许一次 Under Reset。重新核对新探针在线、无现存相关调试进程后，按序列号 `066CFF535550755187035323` 执行唯一一次 `-c port=SWD sn=066CFF535550755187035323 mode=UR reset=HWrst freq=1800`。输出仍止于 V2J37M26、NUCLEO-F446RE、3.24 V，15 秒到期由包装器终止，未取得目标芯片 ID，未输出原 F411 的 No STM32 target found。无擦除、烧录、Option Bytes 修改或升级，冻结哈希不变。证据：`runs/queue-cost/20261127-f446-probe-control/attempt-20261127-081829-852293/`。本次包含复位/可能停核的连接请求，但未观察目标状态，不能断言复位已实际生效或旧程序已恢复运行；未重复尝试。新板自连接仍未建立，尚不能将其作为已知正常探针用于归因。

- 15:44:29 至 15:44:44（北京时间），用户接入另一块 NUCLEO-F446RE 后，PnP 识别唯一 ST-Link 序列号 `066CFF535550755187035323`、COM26，未见原 F411 或 CH340 端点。单次按新序列号指定的官方 1800 kHz HOTPLUG 输出 V2J37M26、NUCLEO-F446RE、3.24 V，但在 15 秒上限内未取得目标芯片识别；包装器终止本次子进程并记录超时，没有追加重试。未输出 JtagNoDeviceConnected 或 No STM32 target found，不能合并为原 F411 的同类失败，也不能以 Board 字段视为目标识别成功。无擦除、烧录、复位或升级请求，冻结哈希不变。证据：`runs/queue-cost/20261127-f446-probe-control/attempt-20261127-074429-091533/`。下一步需核对新板 CN2 和原有运行固件，尚未交叉接线。

- 15:10:04 至 15:10:09（北京时间），空白 Flash 状态下完成 UART Get ID -> 单次 1800 kHz SWD HOTPLUG -> UART Get ID 对照。前后 UART 均成功识别 0431；SWD 退出码 1，报告 Unable to get core ID / No STM32 target found，同序列号探针 V2J28M18、3.28 V。各阶段均正常终止、未超时，冻结哈希不变；没有重新同步、复位、写入或追加重试。证据：`runs/queue-cost/20261127-user-flash-erase/blank-swd-20261127-071003-448858/`。清空用户 Flash 没有恢复 SWD，当前继续保留空白状态。下文“擦除后未再尝试 SWD”是 15:04 时的历史状态。

- 用户明确要求清空 F411 用户 Flash，并在 BOOT0 高、PB2 低的串口接线下报告复位。15:01:03 至 15:04:01（北京时间），COM14 单次同步 ACK、Get ID=0431、协议 3.1；读取 16 B Option Bytes 与原备份一致，RDP=AA；完整读取 524288 B Flash，SHA256 与最后普通 APP 恢复后镜像 `50E2C779F2E688DF54C4DF2B9C73E07ED0190BFC2F8E28A9517189B84AF9E189` 一致，并核验已落盘备份后才擦除。
- Extended Erase 仅指定扇区 0-7，参数包 `00 07 00 00 00 01 00 02 00 03 00 04 00 05 00 06 00 07 07`；收到完成 ACK 后再次完整读取 512 KiB，全部为 FF，SHA256 `043E238A765F7CFBC62596A50E53C8FFB6B188A99357B0EBEDE251725D67589F`。擦后 Option Bytes 与擦前逐字节一致。没有 Write Memory、GO、解除保护、Option Bytes 写入、探针升级或自动复位；零重试，串口关闭，进程退出码 0、未超时、冻结哈希不变。
- 证据：`runs/queue-cost/20261127-user-flash-erase/attempt-20261127-070102-248457/`，含前后完整 Flash、前后 Option Bytes、原始逐阶段轨迹、脚本快照、校验清单、独立 review 和进程回执。独立核对 4098 个 Read Memory 命令及唯一擦除命令；两个旧完整备份保留。旧通用字段 flash_read_complete/option_bytes_read_complete 属于其他模式，当前结果以 erase_user_complete/full_flash_verified/options_unchanged 和 review.json 为准。
- 执行前擦除专用离线检查 80 项通过，原恢复协调器 66 项模拟回归通过，均未打开串口。官方 AN3155 与 RM0383 核对命令编码及八扇区范围。当前板上无 CortexOS 用户固件，仍保持 ROM 启动；擦除后未再尝试 SWD，不能宣称连接已恢复。本次是用户明确要求的空白状态，不自动恢复 APP 或计为 MPU 实验完成。

## 2026-11-26 ROM 完整 Flash 导出与最后下载镜像核对

- 20:08 至 20:09（北京时间），用户报告完成整板断电、移除 CH340 接线并仅接回 ST-Link。核对同序列号 COM6，无相关调试进程；普通 warm smoke `runs/smoke/20261126_200844_03e4c4_f411-nucleo/` 新鲜入场及五命令 5/5 通过，STAT 为 `wd=true feeds=111 live=5 stale=0 stack_warn=0`，本次未捕获启动横幅。随后唯一一次 1800 kHz HOTPLUG 仍返回 Unable to get core ID / No STM32 target found，V2J28M18、3.28 V，退出码 1、未超时、进程结束、冻结哈希不变。记录 `runs/queue-cost/20261126-ordinary-hotplug/attempt-20261126-120900-855421/`；`cold-reconnect-context.json` 关联本批新鲜 smoke，包装器原 command.json 的 prior_smoke 保留为旧恢复引用。未复位、停核、烧录或重试。断电操作为用户报告，未独立采集掉电电压；串口 reset=pin_reset，不凭此声称已经证明所有电源域彻底放电。该次重连未恢复 SWD。

- 19:57:24（北京时间），按用户批准执行恢复普通 APP 后的唯一一次官方 `-c port=SWD mode=HOTPLUG freq=1800` 对照。执行前未发现 CubeProgrammer/probe-rs/OpenOCD/ST-LINK GDB 调试进程，端点仍为同序列号。工具报告 ST-Link `02290191523200213638414B`、`V2J28M18`、3.28 V，返回 `Unable to get core ID` / `No STM32 target found`。退出码 1、未超时、进程已终止，冻结哈希不变；无复位、停核、烧录、擦除或升级请求，未追加重试。原始输出与命令见 `runs/queue-cost/20261126-ordinary-hotplug/attempt-20261126-115724-992492/`。普通 APP 先前五命令成功与此结果构成新的运行状态对照；本次连接后未再访问串口，不能声称同时采集了后置健康状态。CTS 前置仍未恢复。

- 离线核对精确 CD52 B2 ELF 的 SVCall、marker 和调用包装器，四份相关当前源码与构建来源哈希一致。反汇编及端点索引保存在 `runs/queue-cost/20261126-b2-endpoint-map/20261126-115112-6305996/`，没有板卡操作。首轮检查因清单使用反斜杠而未找到路径，在硬件访问前失败；统一路径分隔符后通过。静态端点定位不作为异常硬件成本或存储等待周期的上界。

- 普通 APP 运行后，`runs/queue-cost/20261126-restoration-closeout/review.ps1` 离线复核退出码 0：恢复清单 25 项文件大小/哈希全部一致，原普通 smoke 镜像与成功回执匹配，六项选定历史证据及冻结文件匹配旧审计哈希。新回执 `review-20261126-114758-8564782.json` 关联整片恢复与新鲜五命令，关闭普通 APP 恢复分支；不复写历史失败，不代表新 CTS 或性能测量。未新增板卡访问。

- 用户随后确认已按 RESET。19:45:18（北京时间）执行既有 `scripts/test/run_app_smoke.ps1`，使用 COM6、普通 protected-reference 模式与原 0082 镜像元数据，无 Flash/ResetBeforeCapture/RequireBootBanner 参数。`runs/smoke/20261126_194518_2727ef_f411-nucleo/` 记录退出码 0、新鲜随机 ECHO 入场成功、PING/ECHO/LED/PWM/STAT 五命令全部通过。接收日志包含 `boot ok (F411)`、`reset=pin_reset`；STAT 为 `wd=true feeds=124 live=5 hb=4 stale=0 stack_warn=0`。证明普通 APP 恢复运行；横幅在手动复位后打开端口时读到，不作为复位到横幅延迟测量，也不宣称执行了 RequireBootBanner 冷启动验收。两份冻结 Goal 哈希复核不变，未再次烧录或连接 SWD，CTS 与性能判定未改变。

- 19:41:40 至 19:44:40（北京时间），用户确认 BOOT0 已恢复低电平、PB2 保持低电平后，`manual-startup-20261126-114140-2861645/` 核对 COM6 的 ST-Link 父设备身份并打开 115200/8N1 接收窗口。窗口内未收到字节（`rx.bin` 为 0 B），未观察到启动横幅；等待 180 秒后退出码 1，串口已关闭、发送命令数为 0。已提示用户在采集就绪后手动 RESET，但本次窗口结束时未收到复位确认，因此仅记为人工启动观察未完成，不判断普通 APP 启动失败。未复位、烧录或运行五命令检查，之前的完整 Flash 回读通过结论不变。

- 19:34:38 至 19:38:41（北京时间），`ordinary-recovery-20261126-113433-074300/` 完成普通 0082 ELF 的 ROM 串口恢复。66 项离线检查通过；Get ID=0431，协议 3.1；恢复前 512 KiB 与原备份完全一致。扇区 0-4 擦除 ACK 后，128 KiB 全部读回 FF；随后写入 512 个 256 B 块，再读回全部 512 KiB，与预期普通镜像加原非镜像数据逐字节一致。16 B Option Bytes 前后及原备份一致，未修改保护设置。进程退出码 0、串口关闭、冻结哈希不变，`review.json` 与 `integrity.json` 保存独立回执。此时仍为 ROM 启动，普通 APP 的启动及五命令待执行，不宣称 SWD 恢复或 CTS 完成。
- 前一批 `ordinary-recovery-20261126-113138-398320/` 在用户重新固定启动脚并复位后取得同步 ACK、正确 ID 和完整 Flash 备份匹配，证明串口通信恢复；随后擦除参数包末字节错误为 04，整包 XOR 非零，ROM 返回 1F，未发送写入命令。错误来自本轮主机脚本，初版测试重复了同一错误常量，未独立核对 XOR。修正为计算校验（该包为 00），增加逐字节破坏、历史错误包和校验正确但扇区错误的拒绝测试。原批次及错误计划保留；后继成功批次先完整重读 Flash，确认 NACK 后内容未变，才执行正确擦除。

- 后续用户更正：BOOT0、PB2 接线曾松脱，现已重新接好。这是新的启动条件线索，取消尚未执行的 CH340 回环测试；不能沿用此前“接线未改动”的假设解释两次 UART 超时。尚未收到接好后的复位确认，未新增同步、擦除或烧录。上一恢复进程终止回执仍有效；接好后复位并重新取得 ROM ACK/ID 才能验证通信恢复。

- 用户按 RESET 后，`ordinary-recovery-20261126-112648-883177/` 执行一次显式同步，50 项离线检查通过；原始轨迹只有 7F 发送意图及写出完成，等待 ACK 超时，未发送 Get ID、Read Memory、擦除或写入命令。进程退出码 1、已结束，串口关闭，冻结哈希不变。串口 115200/8E1、无流控、DTR/RTS false、1500 ms 超时与此前成功握手一致。当前已不能复现先前 ROM 串口通信，停止连续尝试，待核对重新连接后的启动脚和 TX/RX/GND 实际接线；不将未收到 ACK 推断为 Flash 损坏。

- 用户接回后，COM14/CH340 原实例与 ST-Link/COM6 均识别。`ordinary-recovery-20261126-111925-694899/` 的 42 项离线检查通过后，直接 Get ID 在 ACK 阶段超时，尚未进入擦除，写入块数 0，串口关闭。外层打印中文错误时另发生 GBK `UnicodeEncodeError`；随后核对 PID 38816 对应命令已不存在、底层 `result.json` 已落盘，独立 `termination-review.json` 保留事实，未推定未知的底层退出码。没有再次硬件尝试。
- 修正控制台编码并加入显式同步后的 50 项模拟检查通过（退出码 0），未打开串口。已请求用户保持 ROM 启动电平按一次 RESET；收到后才执行一次同步及后续恢复前校验。该次超时原因尚未确定，不把它直接归因于用户曾复位。

- 恢复准备与首次入场：`ordinary-input-20261126-105423-979777/result.json` 核对原批准普通 ELF 0082，四段 124392 B、MSP/Reset 范围与镜像哈希正确。`recovery-plan-20261126-105756-115178/` 规划扇区 0-4 共 131072 B，保留其中 6680 B 非镜像内容及其余 393216 B Flash。未生成全片擦除或 Option Bytes 写入。
- `ordinary-recovery-20261126-105936-237064/tests.json` 及输出记录 42 项离线检查通过。随后入场因 `COM14 identity mismatch` 在串口打开前停止，`erase_requested=false`、`written_blocks=0`；进程退出码 1、已终止，无硬件重试。现存端点枚举为 COM10/12/11/6，仅找到同序列号 ST-Link，没有 CH340；已请求接回模块并说明是否发生过复位。所有上述路径均在 `runs/queue-cost/20261126-rom-swd-chain/` 下，普通 APP 尚未恢复。

- 后续只读复核：重新核对本批 `integrity.json` 中 17 个文件的大小及 SHA256，全部匹配；两份冻结 Goal 哈希与既有基线一致。没有新增硬件操作或性能结果。恢复信息定位时，历史失败 smoke 目录下不存在 `smoke_meta.json`；未据此推定恢复状态，当前普通 APP 未恢复仍以连接失败与 WFI 全量读回为依据。

- E2 读取成功后，继续当前 COM14 ROM 会话，18:34:42 至 18:36:15（北京时间）按 256 B/块顺序读取 `0x08000000..0x0807FFFF`，完成 2048 块、524288 B；另读取 Option Bytes 16 B。无复位、重新同步、烧录、擦除、保护修改、NACK、超时或重试，串口关闭、进程正常退出。
- 导出目录：`runs/queue-cost/20261126-rom-swd-chain/full-export-20261126-103441-326835/`。`data/` 内保存 `F411_FLASH_BEFORE_RECOVERY.bin`、`F411_OPTION_BYTES.bin`、`F411_ROM_READ_TRACE.json`；独立校验逐块地址顺序、地址/长度校验字节、6147 个 ACK、20490 个事件及所有读回数据与二进制的一致性，结果见 `trace-validation.json`。
- Flash SHA256：`9DEEB66BFC4FCD66ECA83C948740EBFF8812176C7EAF6188C21EF7008F370535`。Option Bytes 与 E2 相同：`EF AA 10 55 EF AA 10 55 FF 3F 00 C0 FF 3F 00 C0`，RDP=`AA`。
- 对照最后成功下载的 WFI ELF（SHA256 `248BD3DEBD5E45BD9A58B26413E9F8855291184C21454E6C2235B4C54AA76AEC`），按 PT_LOAD 的物理加载地址逐字节比较，而非 ELF 文件整体。四段为 `0x08000000/408 B`、`0x08000198/123260 B`、`0x0801E314/3680 B`、`0x0801F174/15784 B`，共 143132 B 全匹配、零差异；最后一段为 RAM 初始化镜像。其余 381156 B 已导出，不当作 ELF 内容或默认擦除态参与判定。
- `0x08000294` 实读 `30 BF 70 47`，与 WFI 候选一致。历史下载记录 `runs/flash/20261125_162801_f411-nucleo/flash_meta.json` 绑定同一 ELF 哈希，开启 verify；原日志下载 Finished 后独立 reset 连接失败。当前独立 UART 读回确认该候选全部 Flash 加载内容正确，不再仅依赖 ST-Link 的下载成功报告。
- `comparison.json` 保存逐段地址、大小、哈希、差异数；`integrity.json` 索引本批文件大小与 SHA256，包含脚本快照和原始回执。冻结文件哈希不变。结论为 Flash 中固件内容与最后下载镜像一致，不等同于固件运行正确或 SWD 恢复；普通 APP 尚未恢复。

## 2026-11-26 ROM Get、Flash 向量前缀及 Option Bytes 读取

- 18:09（北京时间），保持当前启动与供电状态，扩展既有 COM14 串口脚本执行 Get `00 FF`、Read Memory `11 EE`。未发送 `7F` 或 Get Version `01 FE`，未操作 ST-Link，未复位、擦除、烧录、修改 Option Bytes 或解除保护。进程退出码 0，无超时、NACK 或重试，串口已关闭。
- Get 实读协议版本 `0x31`（3.1），支持命令 `00 01 02 11 21 31 44 63 73 82 92`，其中仅 Get 和 Read Memory 在本次被执行。所有地址/长度阶段 ACK 完整。
- `0x08000000` 实读 256 字节，与 SHA256 `248BD3DEBD5E45BD9A58B26413E9F8855291184C21454E6C2235B4C54AA76AEC` 的 WFI 诊断 ELF 对应 PT_LOAD 字节完全一致，无全 FF/全 00。初始 MSP `0x20020000` 为 128 KiB SRAM 的栈顶边界，8 字节对齐；Reset 向量 `0x08000199` 的 Thumb 位为 1，目标 `0x08000198` 位于该候选可执行 Flash 段。仅比较前 256 字节，不代表完整 Flash 校验，也不足以区分差异在 0x08000294 的 WFI/NOP 镜像。
- `0x1FFFC000` 实读 16 字节为 `EF AA 10 55 EF AA 10 55 FF 3F 00 C0 FF 3F 00 C0`。按 RM0383 Table 9 从偏移 1 读取 RDP=`0xAA`，解码为 Level 0；没有使用 Get Version 的兼容性字节推断 RDP。该结果不支持把本次 SWD 失联归因于 RDP Level 1/2。
- 证据：`runs/queue-cost/20261126-rom-swd-chain/memory-20261126-100945-545326/`，含逐阶段原始字节、两份二进制读回、候选预期前缀、脚本快照/哈希、比对结果及进程回执。冻结文件前后哈希不变；普通 APP 恢复及 SWD 连接仍未完成。

## 2026-11-26 ROM UART / SWD HOTPLUG / ROM UART 对照

- 按用户指定顺序，保持 BOOT0/PB2 与既有供电，不请求复位、停核或烧录。前置 UART 成功样本为 `20261126-uart-rom/attempt-20261126-095051-584`；18:05（北京时间）执行官方 CLI `-c port=SWD mode=HOTPLUG freq=1800`，随后 `freq=100`，最后 COM14 仅发送 `02 FD`，没有重新发送 `7F`。
- 两次 SWD 均报告序列号 `02290191523200213638414B`、固件 `V2J28M18`、Board `--`、3.28 V，以及 `Unable to get core ID` / `No STM32 target found`；均退出码 1，未超时。末次 UART GET ID 收到完整 `79 01 04 31 79`，再次取得 `0x0431`，退出码 0，零重试，端口已关闭。
- 形成 UART PASS -> SWD 1800 FAIL -> SWD 100 FAIL -> UART PASS 的证据链。该窗口中 ROM 串口协议前后正常响应，而 SWD 仍无法识别目标；CortexOS 的 WFI、MPU 和异常处理不是解释本次 ROM 条件下 SWD 失败所必需的运行因素。未据此定位到探针固件、SWD 电气路径或芯片调试端口中的某一项，也未宣称波形级证明完全没有瞬态复位。
- 完整原始输出、参数、进程回执、直接 GET ID 字节及前置样本哈希保存在 `runs/queue-cost/20261126-rom-swd-chain/attempt-20261126-100535-541188/`。所有子进程结束，两份冻结文件哈希不变。未擦除、写入 Flash、修改 Option Bytes 或恢复普通 APP。

## 2026-11-26 COM14 ROM USART 握手及芯片识别成功

- 用户恢复 CH340 TX->PA10、RX->PA9、GND 共地，未连接电源输出，保持 BOOT0 高/PB2 低并报告复位。模块独立供电测试的 TX/3V3/VCC 约 3.74 V 属于已记录实验条件；本次通信成功不构成电气规格认证。
- 17:50（北京时间），对已核对 VID_1A86/PID_7523 的 COM14 执行一次 115200/8E1、无流控、DTR/RTS false 的有限握手。发送 `7F`，收到 `79`；发送 GET ID `02 FD`，收到 `79 01 04 31 79`。产品 ID `0x0431` 与 ST AN2606 的 STM32F411xx 对应，所有 ACK 完整，零重试、无异常，端口已关闭。
- 回执与逐字节日志：`runs/queue-cost/20261126-uart-rom/attempt-20261126-095051-584/`。未擦除、写 Flash、修改 Option Bytes、发送 GO 或执行新的 SWD 连接。普通 APP 未恢复，SWD 状态未改变；本次直接证明 ROM 协议响应与 USART1 双向通信可用，不再仅依据启动脚静态电平推测。
- 主机准备阶段发现既有 Python 环境无 pyserial，改用 .NET SerialPort；首次脚本入口被 PowerShell 执行策略阻止，未打开端口。采用单进程 ExecutionPolicy Bypass 后执行了上述唯一一次硬件尝试，未修改持久执行策略。

## 2026-11-26 用户确认启动引脚电平

- 用户在 ROM 启动接线保持期间测得 BOOT0 为 3.3 V、PB2 为 0 V，符合 F411 的系统存储器启动选择。此前用户已报告完成接线与复位；本次未新增目标连接或复位操作。
- 静态电平测量支持启动接线正确，不等同于读取了复位采样状态或实际 PC。上一条单次 HOTPLUG 检查仍未取得内核 ID；不能仅归因于 CortexOS 的 WFI、MPU 或看门狗，也不能据此判定板卡损坏。普通 APP 恢复状态不变。

## 2026-11-26 用户配置 ROM 启动后的单次连接检查

- 用户报告已按说明连接 BOOT0 高、BOOT1 低并复位。核对同一 ST-Link 序列号与 COM6，未发现正在运行的相关调试工具；使用官方 CubeProgrammer 2.23.0 执行一次 HOTPLUG、1800 kHz、AP0 连接，不请求复位或停核，不烧录、擦除或修改 Option Bytes。
- 工具仍报告 V2J28M18、3.28 V，返回 `Unable to get core ID` / `No STM32 target found`。进程退出码 1，未触及 12 秒上限，未追加重试。原始命令、输出、基线与终止回执位于 `runs/queue-cost/20261126-rom-boot-connect/attempt1/`。
- 本次未恢复目标识别。BOOT 引脚电平和实际执行地址未独立测得，不能把用户接线报告等同于已证明 ROM 执行，也不能据此断言 MCU 或探针损坏。两份冻结文件哈希不变；普通 APP 恢复和 CTS 仍未完成。

## 2026-11-26 主机工具与 USB 驱动只读核对

- `runs/queue-cost/20261126-host-driver-audit/result.json` 记录注册表绑定、INF/目录签名、现存 SetupAPI 对应记录及升级基线哈希。调试 MI_00 为 WinUSB/oem357.inf，串口 MI_02 为 usbser/oem358.inf，均为 ST 2.2.0.0；安装 INF 与当前 CubeProgrammer 自带文件逐字节哈希相同，匹配驱动仓库的 CAT 签名为 Valid。
- WMI 的 IsSigned 字段曾返回 false，不据此断言驱动未签名：CAT 签名结果单独记录，未把该检查扩大为完整目录成员校验。现存 SetupAPI 中相关 WinUSB 更新记录属于 11 月 11 日区段，未找到本次 11 月 25 日升级附近的对应驱动重绑定记录；不声称日志涵盖全部系统历史。
- CLI、Java、升级 JAR、升级 DLL、普通/计时候选及冻结文件共八项哈希与升级前基线相同。PATH 查询仅解析到既有 cargo/bin/probe-rs.exe。既有原始日志仍分别报告升级前 V2J31M21、紧接升级后 V2J48M35、重新插拔后 V2J28M18；本轮未重新查询探针固件。
- 未发现支持重装驱动或再次升级的证据，版本变化原因仍未知。只读核对进程正常退出；无目标连接、驱动变更、烧录或新增性能采样，普通恢复和 CTS 仍未完成。

## 2026-11-26 用户 CN2 跳线帽电阻记录

- 用户报告表笔短接 0.1、跳线帽一 0.7、跳线帽二 0.2，按前述电阻档测量暂按欧姆记录；未取得量程与精度。扣除表笔基线的名义差值分别为 0.6 和 0.1 欧姆，不视为精确接触电阻。
- 两只帽子在本次测量中均导通，无明显开路；两者差异不足以判定帽子一故障。帽子内部触点探测接触及仪表分辨率均可能影响低阻读数。
- 尚未测量帽子装回排针后的接触和整条 SWD 通路。本轮没有工具连接或板卡操作，不据此宣布 SWD 链路正常。

## 2026-11-26 用户万用表静态电压记录

- 用户报告：3V3 对 GND 为 3.311 V；NRST 松开为 3.298 V，按住 RESET 为 0 V，再松开为 3.298 V。记录为用户读数，未取得仪表型号、精度或波形。
- 测点的静态供电和手动 RESET 高低转换符合预期，未观察到持续低电平复位。不能由万用表读数排除短时掉压或复位脉冲，也不能证明探针驱动 NRST 和 SWD 通信正常。
- 本轮没有连接、烧录或复位工具操作；下一步转向断电后的 CN2 接触与 SWD 连通性检查，不重复相同 RESET 连接。

## 2026-11-26 手动保持 RESET 的单次连接检查

- 用户回复“已按住”后，执行一次官方 CubeProgrammer UR/HWrst 连接，固定原序列号、1800 kHz、AP0，主机上限 10 秒；命令正常结束，退出码 1，未超时。立即提示用户松开 RESET，未追加重试。
- 工具报告 V2J28M18、3.28 V，返回 `Unable to get core ID` 和 `No STM32 target found`。本次未取得目标识别，未执行下载、擦除、Option Bytes 修改或性能实验。
- 原始命令、输出、进程回执和基线保存于 `runs/queue-cost/20261126-manual-reset/attempt1/`。两份冻结文件哈希不变。手动按键条件来自用户报告，没有测量 NRST 电平或释放时机；不能据此判定芯片损坏，也不能当作已成功捕获复位向量。普通 APP 恢复及 CTS 仍未完成。

## 2026-11-25 复位、睡眠与看门狗源码核对

- `runs/queue-cost/20261125-session-lifecycle/source-review.json` 保存十份已核对源码的哈希，全部匹配最后下载 WFI 候选的构建清单。检查仅限明确列出的函数，不代替运行时寄存器记录。
- Idle 诊断叶函数仅 WFI/NOP 后返回，未在该路径设置 SCR/DBGMCU；板级初始化没有显式改用 PA13/PA14。LSE 准备协议操作 PWR 的 DBP、APB1 门控/复位和 TIM5 等已登记资源，Sleep/Freeze 只读检查。
- 参考配置请求启动 1500 ms 看门狗，健康心跳决定喂狗。Fault 路径关中断、记录后循环，不喂狗；这给出可能的间接复位路径，但当前没有故障现场或复位标志证明它实际发生。
- 未得到支持修改普通候选、关闭看门狗或替换 WFI 的证据。无新增板卡操作；检查时未发现列出的 probe-rs/OpenOCD/CubeCLI/ST-Link/GDB/升级工具进程，两份冻结文件不变。普通恢复和 CTS 继续受目标连接阻塞。

## 2026-11-25 下载与复位会话离线对照

- `runs/queue-cost/20261125-session-lifecycle/result.json` 对照 16:08 WFI、16:10 常醒成功批次与 16:28 WFI 失败批次的元数据、原始日志和终止回执；两次 WFI 记录的镜像 SHA 相同，均为默认速率、校验下载后单独启动 reset 进程。
- 当前入口等待 download 返回零后才启动 reset。失败日志位于第二个进程的连接阶段，不能视为目标已经执行复位。上游 probe-rs 0.30.0 `cmd/reset.rs` 也先 attach，再调用 core.reset；当前工具报告版本为 0.30.0。上游源码解释命令顺序，不等于实测到了内部每个站点。
- 上游 Session 析构会尝试清理断点并调用 debug_core_stop，错误仅记警告；进程退出不能独立证明目标调试状态清理成功。现有记录没有覆盖下载退出至重连之间的目标状态。
- 官方 Under Reset 后续仍失败，因此不能仅以两进程间隔解释整个连接故障。未修改入口、未连接板卡、未重跑性能；原始输入哈希和两份冻结文件复核通过。普通 APP 恢复、CTS 仍未完成。

## 2026-11-25 官方 Under Reset 单次连接诊断

- 用户明确批准后，仅执行一次 CubeProgrammer 2.23.0 `-c port=SWD sn=02290191523200213638414B mode=UR reset=HWrst freq=1800 ap=0`。事前端点唯一、无调试进程；30 秒主机上限，实际正常退出且未超时，退出码 1。
- 工具报告探针 V2J28M18、电压 3.28 V，随后返回 `Unable to get core ID`、`No STM32 target found`，没有取得有效目标识别。电压为探针报告值，不证明目标供电和 SWD/NRST 链路全部正常；工具通用 Debug Authentication 提示不作为本板启用该机制的证据。
- 原始输出、精确命令、进程回执和前后哈希位于 `runs/queue-cost/20261125-stlink-upgrade/under-reset/`。未发出下载、擦除、解保护或 Option Bytes 写入命令；Under Reset 连接本身允许驱动 NRST 和尝试停核，不称为完全不影响运行状态。
- 工具进程已退出，后续枚举无调试进程。基线哈希不变；失败即停止，没有追加连接或恢复。普通 APP 仍未确认恢复，本次不产生性能样本。

## 2026-11-25 USB 虚拟磁盘版本交叉核对

- 仅通过 Windows 存储枚举及文件读取核对探针：磁盘 1 的序列号为 `02290191523200213638414B`，关联可移动卷 E:、卷名 UNDEFINED；其 `DETAILS.TXT` 为 54 字节，报告 `Version: V2J28M18` 和 `Build: Apr 8 2026 13:15:59`，与之前 CubeProgrammer 枚举一致。不能仅将版本异常归因于 CLI 显示。
- 原文件副本、磁盘关联、哈希和归一化回执位于 `runs/queue-cost/20261125-stlink-upgrade/usb-version/`。Java/JAR/CLI/DLL、普通与计时候选、冻结文件均与升级前保存的基线哈希一致。没有执行目标 SWD 访问、升级、复位或烧录。
- 初版 JSON 序列化携带了 PowerShell 文件提供器属性；原回执保留，离线 `normalize-usb-record.py` 核对 54 字节副本与 SHA-256 后输出小型 `summary.json`，不重新读取硬件、不改原始内容。文件中的构建时间仅按原文记录，不据此判断探针真伪或故障成因。
- 升级后曾读到 V2J48M35 与当前两个接口报告旧版本之间的原因仍未知，普通 APP 未恢复。请求一次官方 Under Reset 只读连接诊断，尚未执行。

## 2026-11-25 物理 RESET 后单次普通 APP 恢复

- 用户确认按过一次黑色 RESET、未改其他设置后，核对唯一探针及 COM6 父节点，探针仍报告 V2J28M18，无调试进程占用。使用既有 0082 普通镜像、默认探针速率及正式 `run_app_smoke.ps1 -Flash -RequireBootBanner` 入口尝试一次恢复。
- `runs/flash/20261125_164743_f411-nucleo/flash.stderr.log` 仍为 `JtagNoDeviceConnected`，在目标连接阶段失败；没有成功下载、软件复位或串口五命令回执。`runs/smoke/20261125_164742_2f82d6_f411-nucleo/` 保留该次失败，不标为普通 APP 已恢复。
- 命令、端点、原始输出及退出码位于 `runs/queue-cost/20261125-stlink-upgrade/restore-after-button-reset/`。退出码 1，执行进程已终止，结束后调试进程枚举为空；普通镜像和冻结文件基线未变。未重新升级、修改 BOOT0 或执行实验。此次物理复位没有恢复 SWD 可用性，停止原样重试。

## 2026-11-25 原实验范围完成性核对

- `runs/queue-cost/20261125-completion-audit/result.json` 只读核对矩阵 25 项最终清单和 B2 693 项归档输入，校验通过；确认 768 个唯一调用键覆盖三候选、32 条件、每条件八次。未重跑实验，未建立目标连接。
- 完成性结论为 `goal-not-complete`：B2 普通、错误、压力已采集；CTS 未完成，最后普通 APP 恢复失败。SVC 与屏蔽段物理判定各自保持未能判定，不把误差不足改写为性能通过，也不为了通过增加验收条件。
- 冻结文件哈希不变；当前调试进程枚举为空。连续连接故障后保持停止，已请求一次物理 RESET，之后先恢复普通 APP，不自动重试升级或实验。

## 2026-11-25 重连后普通恢复失败与逐调用口径复核

- 用户确认只重新插拔同一块板，未执行其他升级、降级或换板。随后单次正式普通 APP 恢复使用已绑定的 0082 镜像、默认探针速率和 COM6；`runs/smoke/20261125_163851_a83e07_f411-nucleo/` 在下载连接阶段停止，`runs/flash/20261125_163853_f411-nucleo/flash.stderr.log` 为 `JtagNoDeviceConnected`。没有成功下载回执，未进入复位和串口五命令检查。普通 APP 仍未确认恢复，未继续对照或升级。
- 恢复命令、端点及退出码保存在 `runs/queue-cost/20261125-stlink-upgrade/restore-after-reconnect/`。本次退出码为 1，执行进程已结束；该恢复失败与之前下载成功后复位失败分别保留。
- `runs/queue-cost/20261125-call-pairing/result.json` 离线核对 B1 的 256 个记录身份及 32 个立即错误样本，绑定实际 B1 ELF、构建源码哈希与历史调用文件。两份相关源码与构建时一致；未重新采样。14 条差额 7081 cycles 均为条件 10、30 的第 2–8 次调用，其余立即错误记录差额为 165，均无任务切换。
- 源码确认 `handler_cycles` 是同一活动记录的首次服务读数，不是跨调用最大值；读点在原 Handler 统计发布之后。因此其含义是该配对发布区间，不是纯服务或完整异常时间。此次排除“跨调用最大值相减”的解释，未证明 7081 的具体执行来源，不扣除固定差额、不更改任何验收判定。

## 2026-11-25 探针升级及重新连接版本异常

- 经用户批准，官方 STLinkUpgrade 对指定序列号执行一次升级，输出成功及 `2.48.35`；随后 CubeProgrammer 枚举为 `V2J48M35`。升级前为 `V2J31M21`。记录位于 `runs/queue-cost/20261125-stlink-upgrade/attempt4/`。前三次主机预检分别因串口父节点识别、进程返回码和哈希参数处理停止，均未调用升级操作。
- 升级后首次 WFI 对照 `runs/mpu-lse-load-hil/20261125-162752-b5e54c/` 在烧录步骤失败：正式入口已通过下载校验并进入复位分支，复位返回 `JtagNoDeviceConnected`。未取得读取样本，普通 APP 未恢复；不能用此前的恢复记录表示当前板卡状态。
- 用户重新插拔后，同一序列号及 COM6 正常枚举，无调试进程占用，但官方工具两次报告 `V2J28M18`，与升级后版本不一致。第二次原始输出及端点记录保存在 `reconnect-check/`，没有建立目标连接、烧录或再次升级。版本差异原因尚待核实，后续对照暂停。
- `review.json` 复核升级和首次失败的原始记录及基线哈希通过；该文件的等待重连描述对应重连之前，最新状态以 `reconnect-check/result.json` 为准。冻结文件及原正式候选未改动，没有新增性能验收结果。

## 2026-11-25 CubeProgrammer HOTPLUG 睡眠读取对照

- 本机 STM32CubeProgrammer 2.23.0；原探针固件 V2J31M21。十项新增宿主测试通过，WFI 离线准入为 `runs/mpu-lse-load-hil/20261125-160749-bfa0f3/`。首次测试日志中 PowerShell 将 unittest 的 stderr 转成 NativeCommandError；测试本身十项通过，后续改由 stdout 输出并取得退出码 0，保留两份日志。
- WFI 实机 `20261125-160842-432da6` 联合有效读取 0/8，前后睡眠标志各 8/8；常醒实机 `20261125-161046-901c46` 有效读取 8/8，睡眠标志均为零。两组均为同一探针、1800 kHz、HOTPLUG，DBGMCU_CR=7；无观察停核。厂商工具在两组均输出低功耗调试不受支持提示，不能仅以该提示解释组间差异。
- `runs/queue-cost/20261125-vendor-sleep-read/review.json` 重放十六包原文、核对地址与命令、重比对诊断及恢复 Flash，复核 662 个绑定文件。该结果排除了“仅换成厂商读取工具便可解决”的方案，未定位到具体探针或芯片故障。
- 两批普通 APP 均恢复；最新 `runs/smoke/20261125_161142_8c5657_f411-nucleo/summary.json` 新鲜启动和五命令通过。冻结 Goal 校验不变；未执行正式 CTS 保持负载，无新增 100 us 验收样本。

## 2026-11-25 Idle WFI / 保持唤醒实机对照

- `runs/queue-cost/20261125-sleep-read-diagnostic/review.json` 完成原始回执重解码和恢复复核。两份 Release ELF 的五个可加载段布局相同，仅 `0x08000294` 一个字节不同：`WFI; BX LR` 与 `NOP; BX LR`。初版不同 feature 引起的额外布局变化候选未用于实机。
- 当前资源准入：静态 RAM 增量 4096/4096 B，MSP 4304/8192 B，阶段增量最大 60/64 B；Idle/RX/TX/命令/健康基本 PSP 上界为 84/332/228/976/1176 B，均在登记范围内。84 项原生拒绝检查、9 项 ELF/源码测试和 11 项采集器测试通过。
- WFI 批次 `runs/mpu-lse-load-hil/20261125-154101-f55ed4/`：运行中 Flash/时钟联合有效读取 0/8；读取前、后分别有 6/8、7/8 次 S_SLEEP=1。保持唤醒批次 `20261125-154256-bf2a91/`：联合有效读取 8/8，前后 S_SLEEP 均为 0。两批 DBGMCU_CR 均为 7，端点及默认调试速率一致，停核对照的 Flash 与时钟记录均有效。
- WFI 原汇总把停核记录按运行中规则校验，最初标为无效；已用原 Tcl 字节按显式停核规则复核并补回归。原结果及采集器版本保留，未重跑该组。该修正不改变 0/8 与 8/8 的运行中结果。
- 两批均完成普通 APP 全部 Flash 回读、新鲜启动和五命令检查；最后恢复为 `runs/smoke/20261125_154344_f519bf_f411-nucleo/`。原 CD52/692F 候选及冻结 Goal 哈希不变。本诊断证明当前组合下 Idle 等待选择影响后台读取可用性；尚不区分探针、传输或总线层的具体原因，不计 CTS 或 100 us 验收。

## 2026-11-25 同版本矩阵与 B2 条件性判定复核

- `runs/queue-cost/20261125-experiment-conclusions/result.json`：核对 768 个唯一调用键、三候选实际资源镜像、全部条件的原包络样本与中位数、Q 段和段外差额，以及 B2 三类负载的原记录，绑定 28 项输入。没有重跑实验或访问板卡。
- 24 个立即成功条件中，A1/B1 包络中位差为 1110–1246 cycles，A2/A1 为 93–223 cycles。两个立即错误条件（10、30）中，B1 各有 7/8 条记录的同次包络减 Handler 为 7081 cycles，第一条均为 165；32 条立即错误记录的其余条件没有这一差额。该现象不是单条异常，但原因尚未确定，不按常数扣除。
- 三类 B2 原屏蔽统计连同原取整裕量，对应 CPU 频率需求为 72.24、68.88、73.92 MHz。压力配对发布区间 8305 cycles 单独需要 83.05 MHz；若完整端点另有 200 cycles，则需 85.05 MHz。以本批 85.182432 MHz 标称最小窗口平均值作假设基准，后者允许总向下误差约 1555 ppm；该平均值不是实测瞬时下界，端点 200 cycles 也不是已测得的成本。
- 汇总状态为 `partial-experiment-conclusions`；CTS、完整 Handler 端点和物理频率保证仍未齐备，未将名义超限改为通过。普通 APP 恢复沿用上一批实机回执，冻结 Goal 校验一致。

## 2026-11-25 CTS 原始读取重放与睡眠状态核对

- `runs/queue-cost/20261125-cts-read-path-review/result.json`：纯离线重放通过，绑定 19 项输入，没有编译、烧录或访问板卡。相同 CD52 ELF、相同符号地址及同一 Tcl 命令的原始字节能逐字还原 CTS 失败现场；另一个成功负载批次的两份停核时钟记录也由相同解析器还原。丢字、加字及非数字回复三个负例均拒绝。
- 对历史 HLA 与直接 DAP 的六个静态 Flash 对照重新核对：全部 `matches_elf=false`，每次读取前后 DHCSR 的 S_SLEEP 位均为 1；当前 CTS before-arm 样本也为 S_SLEEP=1、S_HALT=0。端点标志不能证明整个事务始终处于睡眠，更不能直接判定 WFI 是根因。
- 本轮缩小了下一次实验的变量：保持唤醒与允许 WFI 的独立诊断，而不是继续重复块读、单字和字节模式。诊断尚未实施，已请求用户选择；现有普通 APP 状态不变，两项性能判定不变。

## 2026-11-25 CTS 接入回归与首次寄存器检查失败

- `runs/queue-cost/20261125-b2-cts-admission/tests-v2/`：18 项离线测试通过，覆盖真实负载脚本准入、原四次检查、50/55 秒事务、错误窗口、外来所有权、丢失回执及失败恢复；`serial-regression/` 的 53 项回归通过。正式离线准入为 `runs/mpu-lse-load-hil/20261125-002544-476796/`。
- 首批 `20261125-002611-eb2e08` 在 PowerShell 负载脚本镜像白名单处退出，未开始 CTS 寄存器事务。补齐精确白名单和实际脚本测试后，第二批 `20261125-002838-c992f7` 取得有效 START，但首次 before-arm SWD 时钟检查返回 `clock startup not successful`。原始 boot、epoch、TIM2 等字段为零，与串口见证不一致；14.94 ms 读取未超过原 100 ms 检查预算。该错误不单独证明固件实际启动失败。
- 两批均未完成 CTS 保持与饱和负载，未取得 CTS 性能样本；第二批在 GPIO/USART 查询和写入前停止，没有所有权日志。负载进程已退出、进程树状态明确，普通 APP 均完成恢复。最新恢复为 `runs/smoke/20261125_002948_e2568a_f411-nucleo/`，新鲜启动及五命令通过，完整 Flash 比较保存在对应 HIL 目录。
- 独立复核 `runs/queue-cost/20261125-b2-cts-admission/review.json` 绑定 1081 项源码与证据；两份冻结 Goal、既有三类负载复核记录及资源预算哈希不变。CTS 实机结果保持 FAIL；不重复相同批次，不移除寄存器检查，不将普通压力采集作为 CTS 完成。

## 2026-11-25 B2 三类正式负载实机采集

- `runs/queue-cost/20261125-b2-serial-capture/tests-v3/`：53 项离线回归通过，包括原负载进程生命周期、串口交接、失败即停止、截止和会话、双份银行及原恢复约束。`tests-v2/` 的一项测试夹具缺少新增 LSE 银行，修正夹具后通过；原 FAIL 保留。PowerShell 串口脚本 AST 检查通过。正式入口离线准入见 `runs/mpu-lse-load-hil/20261125-000417-19b963/`。
- 普通负载 `20261125-000451-34e828`：339 条命令、169 个 STAT 帧通过；错误负载 `20261125-000806-9dbf8e`：8 类组帧/错误用例通过；压力负载 `20261125-001111-cee5fd`：132 组突发、528 条命令通过，窗口内记录到 2262 次 UART 空间等待。三批均取得同次会话 START/END/FROZEN、原窗口后的双份完整银行及同批 LSE 记录。
- 三批的完整非阻塞服务包络最大值分别为 **279124 / 249556 / 889072 cycles**，对应最大值见证的上下文切换计数分别为 **5 / 2 / 9**。Handler 软件区间最大值为 **8261 / 7936 / 8261 cycles**；配对发布区间为 **8303 / 7980 / 8305 cycles**。这些指标端点不同，不相减、不拼接成单次调用，也不把包络中的恢复等待解释成 Handler 执行。
- 有记录的屏蔽上下文中，最大原始 cycles 为 **7084 / 6780 / 7260**；按原计数公式得到的最大标称上界为 **86 / 82 / 88 us**。Idle 无记录单列保留。物理频率下界仍为空，因此未签两项 100 us 通过；完整包络的原标称判定均为超限。压力批次没有观测到日志队列满，不算 CTS 饱和完成。
- 三批均完成普通 APP 烧录、全部 Flash 回读、新鲜入场及五命令检查；最终恢复为 `runs/smoke/20261125_001407_b4feae_f411-nucleo/`。`runs/queue-cost/20261125-b2-serial-capture/review.json` 从原始银行重新解码、复核串口回执与负载结果、重新比较三批计时/普通 Flash，共绑定 699 项输入。冻结 Goal 校验一致，没有重跑 768 次队列矩阵。

## 2026-11-24 B2 串口窗口见证离线准入

- 全量宿主 807 项通过，见 `runs/host-tests/20261124-220007-856e19/`。带计时配置的会话及真实命令处理专项 37 项通过，见 `runs/host-tests/20261124-220153-99b3c7/`；主机严格串口解析及会话测试 13 项通过，见 `runs/queue-cost/20261124-b2-serial-witness/host-wire-v2-final/`。覆盖复位、顺序、错误随机数、截止、剩余容量、低位回绕、非零高位、时钟错误和输出背压；不是板卡串口采集结果。
- 新 Release 计时 ELF `CD52CC5277AEE25647634F1923460095348158CEEFAD66A82C4DF2EE11180CAB` 完成原生资源准入：内核静态增量 **4096/4096 B**，生命周期 MSP **4304/8192 B**，22 阶段最大增量 **60/64 B**；Idle/RX/TX/命令/健康栈上界分别为 **84/332/228/976/1176 B**。命令任务相比上一计时候选增加 8 B 栈上界，私有数据增加 44 B；原 arena 和栈容量不变。
- 实际 ELF 的布局、格式化调用链、TIM5 嵌套及 84 项拒绝检查通过，准入入口为 `runs/queue-cost/20261124-b2-serial-witness/resource-v2/admission/`。普通候选全部可加载节的地址、大小、标志和内容与原 `7CF02EAB…` 一致；未将此结论表述为完整 ELF 哈希相同。
- 初版串口格式触及旧格式目录、第二版 CommandPrivate 改变触及旧布局断言，相关拒绝回执保留。最终按实际格式类型和 DWARF 完成适配，预算和拒绝条件没有放宽。
- 本轮没有烧录、复位或板卡访问，没有新增正式性能样本。正式采集器尚未切换至串口见证流程，B2 四类负载、同批频率下界和两项 100 us 判定仍待完成；板上状态沿用 `runs/smoke/20261124_212226_113c3d_f411-nucleo/` 的普通 APP 恢复记录。

## 2026-11-24 B2 窗口见证契约原型

- `runs/queue-cost/20261124-b2-window-design/result.json`：19 项离线模型测试通过，涵盖 START/END/FROZEN 顺序、复位丢失会话、随机数不匹配、重复回执、原 90 秒剩余容量边界、截止当点拒绝、窗口变化、计数回退、64 位范围、低 32 位回绕、时钟失效及负载进程失败。
- 重要反例：仅将主机随机数原样回显不能证明同次启动；设备必须保存会话状态，复位后 END/FROZEN 应拒绝。phase=CAPTURE 也不充分，now 必须严格小于原 deadline，避免 SysTick 尚未更新 phase 时误接纳到期样本。
- 该测试证明的是拟议协议的状态约束，不是固件、串口传输、CTS 或实机性能通过。输入清单绑定当前相关代码；本轮没有板卡操作、构建或新增性能样本，普通 APP 状态沿用上一批恢复记录。

## 2026-11-24 B2 借用 LSE 准入及停核对照

- 全量宿主测试 791 项通过，见 `runs/host-tests/20261124-210157-6f0e0e/`；新旧准备记录解析 6 项、旧记录 8 项、旧读回 19 项通过。最终当前读回回归 21 项及停核对照检查 4 项通过，见 `runs/queue-cost/20261124-b2-borrowed/readout-tests-v2/`、`observation-tests-v2/`。原生资源准入含 84 项拒绝检查，结果在 `resource/admission/`。
- 实机负载尝试 `runs/mpu-lse-load-hil/20261124-211252-d01bd5/` 在运行中时钟读取检查处停止，未发送性能负载。该次准备记录和多个时钟寄存器读成零；保留失败，不认定为新的固件启动故障。
- 独立对照 `runs/mpu-lse-load-hil/20261124-211916-fa0699/` 完成：运行中读取校验失败，原窗口结束后的停核读取校验通过；窗口为 FROZEN、invalid=0，两份记录一致。准备记录完成且初始 BDCR=3，LSE 记录包含 484271 次捕获、3783 个完整参考窗口、error=0，证明本次借用路径运行到了结束。
- 该对照没有执行正式串口负载，有效性能样本记为零。完整统计银行未在该诊断中采集；参考时间戳排除了计数器隐含整圈，但未覆盖完整指标窗口的冷启动前缀，频率下界仍为空。不据此判定两项 100 us 指标。
- 最终普通 APP 恢复、新鲜启动及五命令通过：`runs/smoke/20261124_212226_113c3d_f411-nucleo/`。768 次队列矩阵未重复；下一步解决正式负载入场对运行中读取的依赖，继续保留时钟和窗口完整性检查。

## 2026-11-24 B2 读回回归与启动占用定位

- 新采集器最终 19 项离线测试通过，覆盖实际 ELF 记录布局、原解码器、两份银行比较、负载完成后才停核、超时退出、错误传输、硬件释放和默认运行态路径；原时钟检查 61 项回归通过。记录分别为 `runs/queue-cost/20261124-b2-readout/tests-v3/`、`runs/timing-calibration-tests/20261124-204424-f1dc06/`。正式入口离线准入通过，见 `runs/mpu-lse-load-hil/20261124-204415-5226ac/`。
- 两批实机分别为 `20261124-204533-baf501` 和 `20261124-204915-985223`，均在启动时钟检查处停止，尚未启动串口负载，没有有效性能样本。没有将首批失败改为通过。第二批补充只读诊断：准备记录两份均为 `publication=0x80000001`、`stage=0`，对应 `InUse`；`BDCR=3`，TIM5 使能、复位、待决、活动位及调试冻结检查均无冲突。现有准备逻辑要求 `BDCR=0`，因此在初始化 TIM2 前拒绝已有 LSE 状态。
- 寄存器诊断是运行中读取，不是停核现场。烧录后启动、Flash 回读、再次复位的序列可能留下此前启动的 LSE；该来源仍需单独确认，不能用此次记录宣称已证明复位因果关系。先处理启动重入与 LSE 所有权，再扩展普通、错误、压力和 CTS 负载。
- 两批均通过普通 APP 恢复、新鲜启动和五命令检查，最后为 `runs/smoke/20261124_205012_e3d1b4_f411-nucleo/`。新采集器的冻结后实机读回尚未到达，100 us 判定仍未完成；没有重跑已完成的 768 次队列矩阵。

## 2026-11-24 B2 窗口前准备的离线测试与资源准入

- 正式宿主测试 `runs/host-tests/20261124-200231-fe7842/`：786 项通过，其中新增 16 项 LSE 准备/停止协议测试。六项正式构建入口错误配置拒绝通过；新候选的 ELF/DWARF 32 B 记录绑定和八项读回解析测试通过，见 `runs/queue-cost/20261124-b2-prepared/config-tests/`、`record-tests/`。
- 首次构建 `20261124_200306_5224ea` 因寄存器地址表达式默认推导为 i32 失败，显式改为 u32 后构建成功。第一版 `9978E8B3…` 静态 RAM 增量 4088 B、MSP 总上界 4304 B，但 SysTick 清理代码内联使最大阶段增量为 96 B，未满足原 64 B 预算。该候选、源码归档及 `resource-v1/stage-comparison.json` 的 FAIL 保留。
- 结束处理独立调用后的 Release `2E3E4A9D6CF6D3ECDA57AC5D963640C79568F2AB138E9B46BADA74AB282BA9E2` 通过完整静态资源准入：内核静态增量 **4088/4096 B**，生命周期 MSP **4304/8192 B**，最大阶段增量 **60/64 B**。Idle/RX/TX/命令/健康任务栈上界分别为 84/332/228/968/1176 B；84 项原生拒绝检查通过。结果位于 `resource-v2/timing-budget.json`、`budget-result.json`。
- 主机资源合成曾因同一进程残留计时入口适配而在普通候选上查找不存在的 marker，保留 `composition-driver-failure.json`。两次普通 ELF 均为 `7CF02EAB…`，最终按完整 ELF 哈希复用已完成的普通生命周期，并用本次重新提取的普通根及独立进程任务栈检查交叉核对；没有修改模型或放宽预算。
- 本次只执行宿主、构建和原生静态分析，没有烧录、复位或重新运行 768 次矩阵。B2 的正式负载、同批 LSE 读回和两项 100 us 判定尚未执行，板上保持此前已恢复并检查通过的普通 APP。

## 2026-11-24 同版本 768 次 QueueCost 实机矩阵

- 先复核上一轮封存的 63 项索引，再由正式入口运行每个共同截止候选尚未采集的 29 个条件，原每条件 135 秒窗口不变，不重跑已采集的 22、23、29。
- A1 `runs/queue-cost-hil/20261124-162124-a56387/`、A2 `20261124-172907-ad9437/`、B1 `20261124-183630-5b63cb/` 各新增 232 次有效调用，三个批次全部通过且普通 APP 恢复成功。本轮新增 696 次，结合此前 72 次，共同截止版本的 **768/768 次、96/96 组**全部齐备。
- 六个原始批次重新核对后，每候选均为立即成功 192 次、立即错误 32 次、阻塞后恢复 32 次；没有观察到非阻塞且发生任务切换的调用。阻塞包络单独保存，不算 Handler 时间。历史旧版本 376 条原样保留，不用于凑本次同版本矩阵。
- 全量复核 `runs/queue-cost/20261124-deadline-matrix/review-full/` 通过，含逐调用 JSON、六批普通恢复依据及 165 份固件源码归档。`analysis-full/` 独立重解码 96 组并输出 768 行 CSV、32 条同次最大服务见证、分类三候选对照和受控差异。
- B1 立即成功包络最高 12030 cycles，来自条件 29；立即错误最高 13029 cycles，来自条件 30 第 2 次，该次 Handler 为 5948、切换数为 0。条件 17 阻塞样本包络 8399602 cycles 单列为等待恢复过程，不作 SVC 服务超时结论。
- 最后普通 APP 新鲜启动和五命令检查位于 `runs/smoke/20261124_194339_cf7602_f411-nucleo/`。本轮三个长批均未出现旧 WinUSB 错误；完整矩阵采集完成不等同于 B2 或两项 100 us 验收完成。

## 2026-11-24 共同截止准入及三项到期实机补验

- `runs/queue-cost/20261124-deadline-resource/` 三候选完整静态资源检查通过，17 项负例拒绝通过。A1/A2 MSP 为 7868/8192 B，B1 为 7764/8192 B；五任务总栈上界为 492/388/388/388/268 B，三个辅助任务较原候选各增加 8 B；Idle 220/512 B，静态内核 RAM 34716/34716/33724 B。
- 主机最终回归 `runs/queue-cost/20261124-deadline-host/regression-final/`：66 项 Python 测试、四项探针速率检查及三个新候选正式离线计划全部通过，无板卡访问。此前 `regression/` 的 65 项版本记录保留。
- F411 新 A1 `20261124-155232-f68ce5`、A2 `20261124-160021-2b466b`、B1 `20261124-160810-87a4ee` 均完成条件 22、23、29，每条件八次，共 72 次。每条件保留原 135 秒连续运行窗口，批次内复用自有调试连接；全部调用 due=expired=3、占用=4、立即成功、任务切换数为零。
- 三批均成功恢复普通 43BA，并通过新鲜启动及五命令检查；最后恢复证据为 `runs/smoke/20261124_161538_692b1f_f411-nucleo/`。本批未发生旧 WinUSB 错误；旧失败记录不变。
- 原始银行重解码、回执及源码封存见 `runs/queue-cost/20261124-deadline-host/review-three/`。逐调用分析见 `analysis-three/`：A2 到期处理 Q2 为 4808/4809 cycles；B1 三个条件的包络最大值分别为 10892、10898、12030 cycles。没有扣除固定观察成本，也未将该专用夹具当作 B2 正式负载或 100 us 验收通过。
- 新旧数据按候选版本分列；新候选目前完成三个条件，历史 376 条仍保留。B2 窗口前 LSE/TIM5 准备、对应资源准入和正式性能测量待实施。

## 2026-11-24 持续会话小批与共同截止离线回归

- 主机回归 `runs/queue-cost/20261124-persistent-session/regression/`：65 项 Python 测试、探针速率参数检查及三个原候选的正式离线计划通过。新增 12 项持续会话测试覆盖双条件、失败拒绝及唯一收尾，模拟测试不计实机调用。
- 显式持续会话离线计划 `20261124-151921-c02e0f` 通过。实机 `runs/queue-cost-hil/20261124-151934-dea69d/` 使用原 A1，条件 16、18 各八条通过；第二个条件复用原进程并记录明确复位回执、刷新后的 Reset PC/Thread 状态。每条件原 135 秒窗口保留，随后普通 APP 恢复及 `runs/smoke/20261124_152445_9db254_f411-nucleo/` 新鲜五命令通过。
- 原候选累计 **376/768（49.0%）**，数据复核在 `runs/queue-cost/20261124-persistent-session/review-small/`。本次仅证明一个跨条件交接成功，未确认旧 USB 根因或长批可靠性。
- 共同截止修正首轮宿主 `20261124-152810-f555ae` 因测试直接访问私有字段而编译失败，改用既有 `outcome()` 后，正式 `runs/host-tests/20261124-152826-bc9286/` 共 770 项通过。首轮 QEMU `20261124-152928-debug-589e1e` 因新增切片的隐式原始指针引用被编译器拒绝，改为显式引用后再测试；失败原件均保留，无 CPU 运行结论。
- 最终真实 MPU QEMU：`20261124-153044-debug-1a8b73`、`20261124-153240-release-d5cd50` 各 32 条件、每条件八次功能调用通过，包含 22、23、29 的三项同时到期。QEMU 512 次功能调用不计入 F411 性能样本。
- 新 A1/A2/B1 Release 构建及 ELF 结构检查通过，内核静态 RAM 分别 34716/34716/33724 B；各提取 23 个栈分析根，完整栈合成及新候选实机准入仍待完成，未烧录新候选。新结果和源码封存 `runs/queue-cost/20261124-deadline-fix/`；旧证据 1757 文件原位核对、三个变更源码通过修改前归档核对，两份冻结 Goal 哈希保持。B2 准备方案已确认，尚未实施；100 us 判定未完成。

## 2026-11-24 A1 条件 8–15 与第二次 USB 重连恢复

- 离线计划 `20261124-144651-e3a5ca` 通过；实机批次 `runs/queue-cost-hil/20261124-144653-67f108/` 完成 A1 条件 8–15，各八条，共新增 64 条有效调用。进入条件 16 时出现 `reset not supported by WinUSB`，未完成目标连接或条件选择；后续条件未执行。
- 本批自动恢复普通 APP 失败，原始失败保留于 `runs/flash/20261124_150615_f411-nucleo/`。用户再次插拔 USB 后，独立恢复 `runs/flash/20261124_151003_f411-nucleo/` 下载校验及复位成功；`runs/smoke/20261124_151310_ffab18_f411-nucleo/` 新鲜启动和五命令通过。
- 原始调用重新解码、汇总及校验索引为 `runs/queue-cost/20261124-a1-matrix/`：累计 **360/768（46.875%）**，A1 18 个条件、A2 4 个、B1 23 个，剩余 408 条。该比例仅为本组实验采样覆盖率。
- 独立恢复复核 `runs/queue-cost/20261124-normal-recovery-2/` 通过，两份冻结 Goal 哈希未变；不改写失败批次的恢复状态。当前普通 APP 已恢复，USB 根因仍未确定，暂不重复原样长批次；B2 和两项 100 us 判定尚未完成。

## 2026-11-24 USB 重连后恢复普通 APP

- 用户完成同一块 F411 的 USB 重连后，核对原 ST-Link 序列号和 COM6，无其他调试进程占用。正式 `flash_board.ps1` 使用默认速率恢复普通 `43BA`，下载校验及复位成功；记录在 `runs/flash/20261124_142654_f411-nucleo/`。
- `run_app_smoke.ps1 -ResetBeforeCapture -RequireBootBanner` 通过，新鲜启动、串口同步及五命令均成功；记录在 `runs/smoke/20261124_142716_5b8816_f411-nucleo/`。普通 APP 已恢复，昨日失败回执保持不变，尚未确定 USB 错误根因。
- 恢复索引和冻结文件校验在 `runs/queue-cost/20261124-normal-recovery/`。本轮未重跑实验矩阵，没有新增性能样本，仍为 296/768。

## 2026-11-23 已有调用成本分解复核

- `runs/queue-cost/20261123-cost-attribution/` 核对来源清单和解码器版本，并从 37 组原始银行重新解码全部 296 条已接受调用；无重复或数据不一致。未新增 CPU 运行，样本覆盖率仍为 296/768。
- 基础组 128 条 A1/B1 调用状态匹配：无等待者、空队列、无到期项，均立即成功且未切换。0 到 512 B 时，B1 包络中位增加 1720 cycles，A1 增加 1714 cycles；四种载荷下 For(100) 相比 Poll 的包络中位均增加 10 cycles。
- 32 条 A2 调用逐条满足 Q 段之和加段外差额等于本次 P4–P5。条件 0 与 6 的最大服务见证分别为 2820、4533 cycles，差额 1713 cycles 在这两个实际调用中由 Q1/Q4/Q6 的 743/613/357 cycles 增量构成，其余段相同。未将阶段极值相加。
- 条件 28 的 B1 包络最大为 8953 cycles，对应原始包络在 100 us 内所需频率至少 89.53 MHz，未包含原规则额外裕量。该记录属于专用夹具，不作为 B2 结论；本批没有建立频率下界。普通 APP 恢复状态仍为上一批失败，等待 USB 重连。

## 2026-11-23 A1 后续采集与 USB 连接中止

- 正式离线计划 `20261123-224509-ec9d3c` 通过；实机 `runs/queue-cost-hil/20261123-224518-e9248a/` 计划条件 7–16、18–21，仅完成条件 7 的八条有效调用，冻结窗口及恢复运行命令确认通过。
- 条件 8 的探针服务报告 `Failed to open the debug probe`、`USB error`、`reset not supported by WinUSB`；MI 无法建立目标连接，未写入条件选择、未采集条件 8。首错停止，后续条件均未执行。该错误不同于此前 ARM 操作超时，不能据此合并根因。
- 普通 APP 恢复下载也返回同一 USB 错误，`runs/flash/20261123_224816_f411-nucleo/` 保留失败回执；没有随后五命令通过记录。此时普通 APP **未确认恢复**。自有调试进程已结束；Windows 仍枚举出原 ST-Link 和 COM6。已请求重新连接 USB，未自动重试、未修改 BOOT0 或跳线。
- 从原始银行重新解码并核对旧清单后，累计 **296/768** 条，剩余 472 条；A1 10 个条件、A2 4 个、B1 23 个。数据和校验索引在 `runs/queue-cost/20261123-a1-continuation/`，批次仍标记 FAIL，恢复失败与有效调用分别记录。

## 2026-11-23 条件间交接与 A1 条件 4、5

- `runs/queue-cost/20261123-case-transition-review/test-result.json`：32 项离线测试通过、无跳过，覆盖采集、恢复回执及首次错误停止。正式离线计划 `20261123-223902-e9d938` 通过。
- 实机 `runs/queue-cost-hil/20261123-223913-498fc7/` 完成原 A1 条件 4、5，共 16 条；两次冻结窗口、逐调用检查及恢复运行命令确认通过。条件 4 到条件 5 的连接完成，未复现上一批超时；这不证明旧故障原因已经确定。
- 普通 `43BA` 恢复，新鲜串口 `runs/smoke/20261123_224425_ba3ab1_f411-nucleo/` 五命令通过。累计 **288/768**，剩余 480 条。
- 原证据按原版本源码副本核验通过。首版汇总在生成最终索引时未处理项目外工具路径，保留脚本和已生成输出；修正路径表示后在 `runs/queue-cost/20261123-case-transition-review/review-v2/` 完成独立复核和封存，没有重复实机运行。

## 2026-11-23 A1 新增 24 条有效调用

- A1 扩展批次正式离线计划 `runs/queue-cost-hil/20261123-221804-18f334/` 通过。实机批次 `20261123-221815-0cf8cd/` 完成条件 1、2、3，各 8 次目标调用，状态及原窗口检查通过。
- 条件 4 的 probe-rs GDB 服务在连接阶段退出，日志为 `Core is running, but we expected it to be halted` 及 ARM 操作超时。该目录只有服务日志和进程记录，没有 MI 会话、条件选择或调用采集；有效样本为零，后续条件未执行。批次保留 FAIL，不推断该条件的 QueueSend 行为。
- 正式恢复普通 `43BA`；`runs/smoke/20261123_222550_c6138f_f411-nucleo/` 新鲜五命令通过。未立即重试连接。
- 复核旧清单并重新解码新增数据后，累计 **272/768** 条，新增 24 条，剩余 496 条。A1/B1 条件 1、2、3 的包络中位差分别为 1139、1129、1129 cycles。汇总首轮缺少测试模块搜索路径，补齐后完成复核；原实验结果未修改。索引在 `runs/queue-cost/20261123-a1-matrix/`。

## 2026-11-23 B2 直接 DAP 对照

- `runs/queue-cost/20261123-read-transport-review/tests-fixed/` 合计 50 项通过、无跳过。首轮新增测试夹具缺少工具路径，两个测试报错，原日志和输入保留于 `tests/`；补齐测试参数后未改生产逻辑。正式离线计划 `runs/mpu-lse-load-hil/20261123-221416-513516/` 通过。
- 实机 `runs/mpu-lse-load-hil/20261123-221447-a98e3e/` 确认使用直接 DAP、ST-Link V2J31M21、DPIDR `0x2ba01477`，完成固定九次读取。三种方式的 Flash 向量均不匹配 ELF；前后原时钟检查分别拒绝 `runtime clock not active` 和 `clock startup not successful`。采集没有 CPU 停核命令，各次 DHCSR 首尾未见 S_HALT，性能新增样本为零。
- 结果表明从 HLA 块读换为直接 DAP/AP 寄存器读仍未解决运行中读回问题，不能继续自动扩展性能批次。普通 `457A` 恢复、完整 Flash 核对及 `runs/smoke/20261123_221536_7c1dda_f411-nucleo/` 五命令通过。原始回执重解码及封存复核通过，索引在 `runs/queue-cost/20261123-read-transport-review/`。

## 2026-11-23 B2 三种运行中传输对照

- 离线回归 `runs/queue-cost/20261123-b2-transfer-observation/tests/` 共 43 项通过、无跳过。正式离线计划 `runs/mpu-lse-load-hil/20261123-215918-03d2dc/` 通过。
- 实机 `runs/mpu-lse-load-hil/20261123-215958-f4e1bc/` 完成九次预定读取：整块 32 位、逐字 32 位、整块字节三种方式分别读取固定向量表、启动记录、计数源。三种向量读回均与本批已核对的 ELF/Flash 参考不符；计数源依次为 0、`0x40000024`、0。所有读取前后 DHCSR 均未报告停核，采集没有 halt 或配置写入。
- 该结果表明当前运行中读回不可靠，改变传输宽度或拆为单字不能直接解决；尚未确定 OpenOCD、探针、睡眠或调试总线中的具体原因。两项 100 us 判定没有新增有效数据，矩阵保持 248/768。
- 普通 `457A` 恢复及完整 Flash 核对通过；`runs/smoke/20261123_220047_56d751_f411-nucleo/` 新鲜五命令通过。九次原始回执重解码复核通过，源码快照及校验清单位于上述独立目录，既有失败不变。

## 2026-11-23 B2 同固件读回对照

- `runs/queue-cost/20261123-b2-read-observation/tests/` 离线回归 36 项全部通过、无跳过；正式诊断离线计划 `runs/mpu-lse-load-hil/20261123-214602-bd245a/` 通过。
- 实机 `runs/mpu-lse-load-hil/20261123-214751-968363/` 完成同一 B2 的运行/停核对照。运行时 DHCSR=`0x50001`、boot=0、RCC 全零；短暂停核后 DHCSR=`0x30003`、boot=2、epoch 前后均为 1、计数源为 TIM2，时钟树和定时器配置均通过原检查器在 halt 检查之前的校验。DBGMCU_CR 前后均为 7，本轮没有修改该寄存器。
- 原完整检查器仍明确拒绝停核样本（`target halted`），没有把暂停后的数据改判为正常性能通过。该结果证明此轮存在运行/停核读回差异，并确认初始化完成记录可读；底层传输或硬件原因仍待区分。
- 普通 `457A` 下载、完整 Flash 核对及 `runs/smoke/20261123_214839_c93620_f411-nucleo/` 新鲜五命令 5/5 通过。性能样本新增 0，矩阵保持 248/768。复核、宿主源码快照及校验索引在 `runs/queue-cost/20261123-b2-read-observation/`，冻结 Goal 哈希不变。

## 2026-11-23 首次停机现场与 B2 首次读取失败

- 完整宿主回归 `runs/host-tests/20261123-212935-fb479a/` **768 项通过**。新增交错测试使用真实 WaitTable，确认不同登记 tick 可使三个相对等待无法同时到期，覆盖 54 组偏移与回绕组合。首轮因测试误用 Ticket 私有字段未编译通过，日志保留在 `20261123-212925-4c9da9`，改用已有访问方法后通过。
- B2 正常负载首批 `runs/mpu-lse-load-hil/20261123-212833-eacf00/` 下载及完整 Flash 核对通过，但首次时钟读取被拒绝：boot、RCC 等读回为零，epoch 状态前后为 1/0，不构成一致时钟现场。未开始有效性能/LSE 采集，也不是原生启动错误码。普通 `457A` 全 Flash 恢复及新鲜五命令通过。未重试错误、压力或 CTS 负载。
- 首次停机离线回归 `runs/queue-cost/20261123-first-stop-regression/` 通过：原 43 项加新增 7 项 Python 测试、速率检查及三份正式计划；另有诊断专用正式离线计划 `runs/queue-cost-hil/20261123-213455-c4af15/` 通过。
- 首次停机实机诊断 `runs/queue-cost-hil/20261123-213510-366048/` 捕获条件 22 的 panic 入口，选择值仍为 22，夹具已完成一次调用、第二次目标调用尚未记录。实际帧链指向 caller_task 的 unwrap 失败；等待表未借用，全部槽为空，累计 8 次登记、1 次授予、7 次超时。辅助槽残留截止为 424/425/424 tick，与离线交错风险吻合，但不将空槽残留解释为实时等待。优化后的共用 panic 尾部不能单独定位到某一行 unwrap。
- 诊断恢复普通 `43BA`，`runs/smoke/20261123_213549_8bd318_f411-nucleo/` 新鲜五命令 5/5 通过。诊断有效性能样本为零，矩阵仍为 248/768。原批次 FAIL 不变，复核及校验清单在 `runs/queue-cost/20261123-followup-review/`。

## 2026-11-23 B1 扩展采集与 B2 离线准入

- `runs/queue-cost-hil/20261123-203210-f84bf0/` 新完成 19 个 B1 条件、152 条有效调用，在条件 22 因原计时窗口未正常冻结而停止，批次保留 FAIL。普通 APP `43BA` 下载恢复及 `runs/smoke/20261123_211921_6e0039_f411-nucleo/` 新鲜串口检查通过，未自动重跑。
- 条件 22 读回窗口为 BUILDING、invalid=0，选择值由恢复执行前已核对的 22 变为 `0xffffffff`，任务登记和调用银行均为空；PC `0x08018684` 对应该 ELF 的 panic-halt，CFSR/HFSR 为 0。现场符合重新初始化后启动失败的表现，但未记录首个失败现场或该次复位原因，不能确定为看门狗或 QueueSend 内核缺陷，也不是有效超时样本。
- `runs/queue-cost/20261123-partial-matrix/` 复核既有封存输入，重解码原 96 条及新增 152 条，合计 **248/768** 条有效调用；B1 为 23 个条件，A1/A2 各 4 个条件。剩余 520 条，条件 22 未纳入有效集合。
- 当前 B2 与新普通参考 Release 构建资源核算通过：MSP 4304/8192 B；最大阶段栈增量 60/64 B；内核静态增量 4056/4096 B；Idle/RX/TX/命令/健康 PSP 基本现场上界为 84/332/228/968/1176 B，均在登记范围内。84 项原生拒绝检查通过。证据：`runs/queue-cost/20261123-b2-resource/budget-result.json`。本次核算范围为 Release，不沿用旧双 profile 测试数。
- B2 入口最终 29 项离线测试通过、无跳过，CTS 合成事务及九种外来镜像拒绝通过。四种正式离线计划（正常、错误、压力、CTS 压力）通过，均无硬件访问；记录位于 `runs/queue-cost/20261123-b2-integration/` 和 `runs/mpu-lse-load-hil/20261123-211704-ec04c8`、`211750-49ba64`、`211803-0fe203`、`211817-047aaa`。B2 正式实机性能尚未执行。

## 2026-11-23 修正候选资源复核与首个有效实机条件

- 新 A1/A2/B1 各 22 个调用图根、Idle 条件、六类汇编入口和 IRQ 生命周期重新检查通过；17 项资源负向检查通过。MSP 上界分别为 7868/7868/7764 B，容量保持 8192 B。记录：`runs/queue-cost/20261123-clock-fix/`。
- 正式离线回归 `20261123-clock-fixed-regression-v3` 通过：43 项 Python 测试、复位速率参数检查、三个正式入口计划。首次回归因测试 mock 仍指向旧模块而失败，原日志保留；修正 mock 指向后通过，未修改运行规则。
- 实机 `runs/queue-cost-hil/20261123-195639-e665c5/`：新 B1 条件 0 完成 8 次目标调用，全部为立即成功；初始化前 DEMCR=0，原计时窗口正常冻结，普通 APP 恢复及新鲜五命令检查通过。该结果验证修正候选的启动和一个队列条件，不替代完整矩阵或 100 us 判定。
- 继续完成 B1 剩余代表条件（`20261123-200008-308e7b`）、A1 四条件（`20261123-200755-d1359e`）和 A2 四条件（`20261123-201803-e1f129`），分别取得 24/32/32 条有效调用；加首批共 96 条。所有状态与 P/Q 关联通过，各批普通 APP 恢复通过。
- `runs/queue-cost/20261123-representatives/` 重新解码全部原始银行并导出逐调用 JSON/CSV、分组统计和校验索引。24 条阻塞恢复调用单独分类；其余 72 条为立即成功。剩余矩阵 672 次及 B2 正式性能待做，本批未判定 100 us。
- 采集及汇总结束后，722 个保留输入和产物的大小、SHA-256 复核通过，两份冻结 Goal 与原哈希一致。

## 2026-11-23 时基启动观察与修正后离线回归

- 启动观察入口新增四项离线检查，结合原有测试共 42 项 Python 测试通过；零速率参数检查和三份正式离线计划通过。记录：`runs/queue-cost/20261123-startup-regression/`。
- 实机 `runs/queue-cost-hil/20261123-193513-fac6a2/` 完成旧 B1 短启动观察：DEMCR 始终为 0，CPU 从 DWT_CTRL 读得 `0xD7F6C626`，经移位与条件分支进入 Missing 返回，CFSR/HFSR 均为 0。观察成功不等于计时成功，目标 QueueSend 样本为 0。
- 普通 APP 恢复下载校验通过，`runs/smoke/20261123_193551_9a0cc3_f411-nucleo/` 新鲜入场及五命令 5/5 通过。
- 修正初始化顺序后，新 A1/A2/B1/B2 Release 构建全部通过。四份实际初始化函数完整指令规则及 16 项负向检查通过；各构建清单只有 `timing_clock.rs` 与修改前不同。记录：`runs/queue-cost/20261123-clock-fix/native-result.json`。
- 完整宿主测试 `runs/host-tests/20261123-193846-d00860/` 通过，共 765 项；不覆盖物理 DWT。新固件尚未烧录，资源重新准入、修复后实机启动及 A/B/B2 测量继续待做。两份冻结 Goal 保持原哈希。

## 2026-11-23 QueueCost 首轮实机与启动失败定位

- 初版采集入口离线 37 项测试、三份正式计划通过；补充 GDB 映射与零速率修正后，38 项 Python 测试、四种复位速率参数及范围检查、三份正式离线计划通过。记录分别位于 `runs/queue-cost/20261123-transport/`、`20261123-transport-v2/`。
- 首批 `runs/queue-cost-hil/20261123-181913-f37f3b/`：B1 条件 0 已下载校验，但 GDB 手工区域缺少 FPB，采样前失败。普通镜像恢复下载成功，后续烟雾复位因 `--speed 0` 失败。原 FAIL 保留；修正脚本后的独立恢复 `runs/smoke/20261123_182132_837767_f411-nucleo/` 通过新鲜横幅、串口入场和五命令，不改写首批结果。
- 第二批 `runs/queue-cost-hil/20261123-182229-8c2a9e/`：在 main 写入专用条件选择，移除自有断点并恢复 FPB 控制后连续运行 135 秒。原始时钟记录为 `0x8000000B`（CoreMissing），计时窗口 OFF、夹具未登记、目标调用 0；CFSR/HFSR 为 0，停止 PC 在 panic 函数内。批次 FAIL，未扩大条件矩阵。
- 第二批恢复普通 APP 的下载校验及独立新鲜串口入场全部通过，五命令 5/5。恢复证据为 `runs/flash/20261123_182509_f411-nucleo/`、`runs/smoke/20261123_182521_01299d_f411-nucleo/`。
- 离线复核确认实际 B1 指令先读 DWT 能力、后启用 TRCENA；当次未采集 DEMCR/DWT 原始值，根因尚需短启动观察。三候选各 165 项来源、ELF 和两份冻结 Goal 保持原哈希。汇总与封存索引：`runs/queue-cost/20261123-first-hil-review/`。本批没有有效 QueueSend 周期结论或新的 100 us 判定。

## 2026-11-23 QueueCost 准入与正式离线入口检查

- `irq_lifetime.py` 核对 A1/A2/B1 原生启用站点、当前源码和固定策略，三份均通过；外部 IRQ 集为 6/38/50。
- `run_checks.py` 执行准入/入口 11 项、队列记录解码 7 项、SVC 分段解码 5 项，23 项全部通过。三个候选各经正式 PowerShell 入口生成条件 0/6/17/28 的离线计划。
- 初次普通恢复身份检查因使用旧 role7 常量被拒绝；读取实际 ELF 并核对正式身份表后按 role11/flags3 校正，后续检查通过。原固件没有变化。
- 三候选仅取得诊断静态资源准入，硬件执行尚未开放；没有新的 CPU 运行、周期采集、烧录或串口测试。日志位于 `runs/queue-cost/20261123-hil-preflight/`。

## 2026-11-23 Idle 与异常入口静态检查

- 执行 `runs/queue-cost/20261123-idle-resource/check_idle.py`：A1/A2/B1 源码与原生空定时器契约通过，Idle 为 220/512 B；六项负向检查全部拒绝。
- 执行同目录 `check_wrappers.py`：三镜像各六个异常入口及 IRQ 策略绑定通过；PendSV 自身 56 B、连同软件调用链 188 B；两项负向检查全部拒绝。
- 执行同目录 `compose.py`：条件静态 MSP 合成为 7868/7868/7764 B，容量均为 8192 B；九项资源负向检查全部拒绝。正式 HIL 准入仍保持关闭，后续复核启用生命周期与入口接入。
- 各候选 165 项当前来源及两份冻结文件哈希复核通过。未构建、运行 QEMU、烧录或采集新周期数据。

## 2026-11-23 RPC 全路径及三候选资源工作表

- `check_rpc.py` 对旧诊断和 B1 的全路径、返回值类型、索引、七项分支表及 22 个静态调用站点检查通过；八项负向对照被拒绝。`check_restores.py` 补验两候选五处正常退出的准确恢复寄存器，两候选各五处不返回调用单列。
- B1 首次全根重算因旧启动模板 598/26 与实际 594/25 不符而 FAIL，原结果保留；独立原生适配后 22 根均无缺项，SVC 软件链 1068 B，启动链 2872 B。记录在 `resolved-b1-all-v2.json`，未推导完整 MSP 或微秒结论。
- 三候选各 165 项当前来源及实际 BootImage 布局检查通过，五任务含保守上下文空间后为 492/380/380/380/268 B。Idle 仍有未解析回调，资源工作表保持 `stack_budget_admitted=false`。
- 只执行宿主静态检查，未编译、运行 QEMU、烧录或访问 F411。证据与中间失败说明见 `runs/queue-cost/20261123-rpc-closure/`。

## 2026-11-23 RPC 第 13 步入口栈帧检查

- 执行 `runs/tooling/svc-stage-audit-py312/Scripts/python.exe runs/queue-cost/20261123-step13/verify_frame.py`，旧诊断、B1、A1 三份 ELF 的哈希、符号及入口字节检查通过；入口帧均为 36 B 寄存器保存加 68 B 局部分配，共 104 B。
- 两份冻结 Goal 哈希匹配。结果在同目录 `result.json`；本次仅静态检查，未编译、运行 QEMU 或访问板卡，尚未检查全部返回路径或完整调用链预算。

## 2026-11-23 B1 RPC 调用者等待校验离线检查

- 精确 B1 ELF 直接调用扫描与 dispatch 控制流检查通过：唯一 RPC accept 直接调用点必经等待参数解码段；核对合法值分支、参数槽与 Wait 标签。A1 同源码对照保留重复入口检查。
- 63 组模式/时长边界及 16 组短长度宿主指令重放通过；4 项内存内负向对照均被检查器拒绝。结果和脚本哈希见 `runs/queue-cost/20261123-wait-entry/result.json`，没有生成或运行修改后的固件。
- 两份候选 ELF、165 项当前源码及冻结 Goal 校验通过，回执见同目录 `evidence-receipt.json`。本批不运行 QEMU、不烧录或访问 F411，不新增硬件性能结论。

## 2026-11-20 SVC 四服务分段采集

- 诊断 Release 构建、EXC_RETURN 入口检查、5 项分段状态/5 项解码/3 项 GDB 解析测试通过。具体资源根全部解析，诊断 MSP 保守合成 7132/8192 B。
- 同一 F411 完成四组、每组八条、各 10 秒的真实 DWT 记录；原窗口均为 CAPTURE 且 invalid=0。P1-P7 范围：ClockNow 3417-3479、QueueSend 5859-8696、UartWrite 6065-7073、StackSample 5125-5499 cycles。最大队列调用服务为 4965 cycles，130 字节，三次 pump 迭代；到期完成数零。没有扣除观察成本或拼接不同调用的最大值。
- 原候选及采集失败样本保留。普通 43BA35 固件已验证下载、复位恢复；170250-7b4c3e 的新鲜入场和五命令通过。证据 runs/svc-stage-hil/20261120-v2/summary.json；完整异常端点、同批频率下界及容量/到期压力仍为后续项。

## 2026-11-14 发布观察器资源与入口回归

- 新测量双profile八核心/三额外根、22阶段与五任务PSP闭合。MSP7824/4296 B，最大支持阶段增量16/60 B，静态增量4092/4096 B，均满足原限额；143项拒绝与八组屏蔽包装器比较通过。Release初始分析拒绝原件保留，后续按既有绑定闭合。
- 正式计时入口双profile178项、新字段专项12项及实际PS回执11组通过，两个历史ELF ABI重放通过。普通Debug重建匹配033E，普通双ELF相等核对通过。本批未重跑原711宿主/QEMU/实机矩阵/长稳，无板卡操作或新物理时延结果，75%保持。证据 runs/mpu-svc-publication-resource/20261114-v1/。

## 2026-11-14 发布阶段观察器离线检查

- 完整宿主711项通过；真实MPU QEMU Debug/Release各两个reference-app选择器通过，真实汇编七边界/五非法输入及最大值/owner核对，逻辑窗口原588、新上界704。双ELF读回12项及实际PS回执11组通过。
- 测量双profile构建成功，局部ELF证明静态RAM增量0、包装器峰值16 B及新增叶函数0 B；普通Release重建仍为D459。首次构建参数入口拒绝及局部检查器bls误判完整保留；完整生命周期预算、新实机负载和物理时延尚待验。本轮设备操作0，75%保持。证据 runs/mpu-svc-publication-observer/20261114-v1/。

## 2026-11-14 F411独立参考双标记

- 正式031812-5df437完成四份原42词审查/四次同CAPTURE检查/两次原始NTP交换，零重试；审查外扩括号37.3911至39.4628主机ms，网络230.1334/233.3714主机ms。计数夹取得当次条件平均CPU84.778644至85.876177 MHz，未签瞬时频率或历史窗口校准。
- 原始Tcl/窗口/请求回执重放与全部在线结果一致，六个损坏副本拒绝；测量132440 B及普通124160 B完整Flash一致。观察器样本外受控退出1，普通D459已恢复，031954-4cad81默认五命令通过。无新构建/Q/八格/小时/四类负载；见 runs/mpu-network-reference-f411/20261114-v1/NOTE.md，75%保持。

## 2026-11-14 网络参考入口离线回归

- 新采集组件16项、编排8项及实际PowerShell守卫19组合通过；原CTS21项、原计时双profile178项通过。首次7项中2失败完整保留，分别为AST条件提取与恢复失败退出码0；修正后8项通过。
- 正式准入绑定当前39FBFD/D459及现有预算，原始请求/回复保全、所有读取首错、输入变化、CAPTURE、截止和单次恢复拒绝均有离线控制。无新网络、板卡、构建或CPU执行，不签物理校准或N关闭，75%保持。证据 runs/mpu-network-reference-integration/20261114-v1/NOTE.md。

## 2026-11-14 计数夹取契约离线检查

- 新套件先9项中1项失败，发现新主机模型会接受伪造整圈coarse；引入与既有F411运行范围的一致性检查后10项通过，补交换区间内停止拒绝后最终11项通过，实际记录为 runs/timing-network-reference-tests/20261114-025029-c97880/。合成回绕/错误记录与两份既有原始NTP包分别标识，不冒充新CPU或网络实验。
- 当前完整ELF、来源及资源准入核对通过；原始日志缺少参考两侧计数，未追认旧性能校准。无生产/固件/板卡/原端点/阈值/冻结Goal变更，正式入口待接通，75%保持。见 runs/mpu-network-counter-contract/20261114-v1/NOTE.md。

## 2026-11-14 网络独立参考的有限试验

- 只读Windows状态显示同步记录已过期；NIST两次原生查询取得正常主参考回复。固定同端点原始两包相隔至少60秒、RTT221.6861/222.4387 ms，无重试；原始请求/回复及QPC括号保留。16项合成拒绝控制、字段解码与精确区间算术通过。
- 基于服务器报告误差的本次QPC秒/参考秒条件区间0.9962884457至1.0037310047；未接受MCU尺度或历史性能样本。无系统调时、板卡访问、固件/端点/门槛变化，结果见 runs/mpu-network-clock-feasibility/20261114-v1/NOTE.md。整体75%保持。

## 2026-11-14 SVC计时证据与冻结闸门对照

- 四类同ELF原始统计复核：正常高值为LogSubmit19，错误为QueueSend6，四STAT为6/19/22，CTS为6/19；独立8052周期无操作标签，未作同调用拼接。仅该跨度按原端点量化达到100 us所需频率下界80.53 MHz，尚未包含范围外成本，也未认证物理尺度。
- 原误差模块拒绝四种缺失边界：物理频率、范围外成本、PC尺度、跨时段漂移；无新Host/CPU/设备运行。结果 runs/mpu-timing-gate-reconciliation/20261114-v1/result.json。不以条件上界超限判定真实CPU超时，不改旧FAIL或端点，N22及75%保持。

## 2026-11-14 当前Idle空桶适用性复核

- 两个当前完整ELF及各156项输入核对一致，实际32 B Idle、初始化存储和登记引用核对通过；相关14源未变，scheduler仅新增只读has_trace_hook。当前四类冻结记录的Idle桶均为空、已排空且无异常计数。
- 未变组件的九项历史宿主用例复用，两个ELF共八个损坏控制拒绝；无新Host/CPU/设备运行。证据 runs/mpu-current-idle-applicability/20261114-v1/，见[当前Idle适用性](docs/dev/MPU_CURRENT_IDLE_APPLICABILITY_2026-11-14.md)。未改历史FAIL、覆盖标志或冻结Goal，75%保持。

## 2026-11-14 日志队满冻结统计完成

- 014600-626e77完成21批/84命令、诊断丢弃0→3、健康/采样11/10，保持50834 ms无新输入；负载exit0且在CAPTURE内完成，窗口冻结成功。95484次SVC，原最大93名义us、独立8052周期、屏蔽88名义us、就绪相关6263名义us，原名义门槛内。
- 463指标读/3时钟审查/4窗口检查、504内容行、CTS回执、全指标字段及双Flash重放一致；三个损坏副本拒绝。观察器采样后受控退出1保留，普通D459完整124160 B/014841-cd3609默认5/5恢复。四份相同完整ELF累计424847次SVC；无生产/新构建/Q/八格/小时。见[冻结采集结果](docs/dev/MPU_TIMING_CTS_F411_2026-11-14.md)，物理性能和完整签收仍开放，75%保持。

## 2026-11-14 CTS完整串口负载与类型修复

- 013430-1a8b66门控字节正确，子进程exit0、20批/80命令通过、诊断允许丢弃0→3，健康/采样11/10，保持50921 ms且无新请求。父校验把reset=software当uint而失败，未取得冻结银行；普通D459全124160 B及013634-34b0f3默认5/5恢复。原failed不改写，修复后本轮未重采。
- 实际记录回归先20项中1错误复现，再21项全通过，增加七种文本原因及错误类型/原因变化拒绝；原共享负载/压力/阶段校验另作离线重放。见[CTS字段类型修复](docs/dev/MPU_TIMING_CTS_RESET_REASON_2026-11-14.md)，计时分布及最终签收仍缺，75%保持。

## 2026-11-14 运行中CTS接线与字节修复

- 新集成最终19项、原双profile178项、实际PS守卫30组合和原/新门控各9项通过。原178初版reset继承失败保留，未放宽断言；Windows字节回归先18项中1失败，再19项全通过，包含实际.NET消费与CRLF拒绝。
- 实机012148-519b46完成132440 B测量Flash核对、四个CAPTURE检查及50.203秒主机arm/release记录；在门控CRLF处失败，未冻结或验收队满统计。观察器与负载终止、CTS恢复；普通D459全124160 B一致，012342-57b50b默认5/5通过。失败原件保留，修复后本轮无再次烧录；见[正式接线与字节修复](docs/dev/MPU_TIMING_CTS_INTEGRATION_2026-11-14.md)，75%保持。

## 2026-11-14 运行中CTS离线事务

- 新事务15项通过，执行真实生成Tcl，含四步建立和五步恢复的拒绝/丢回执、外部配置、唯一所有权与错误回执；固定OpenOCD noinit无接口解释器通过。原CTS规则19项及事务14项通过，原状态清除1024/3072组合保留。
- 原始目录分别为 runs/timing-cts-tests/20261114-005012-8d64b8/、runs/reference-cts-tests/20261114-005014-44fdc8/、runs/reference-cts-transaction-tests/20261114-004830-35a1f1/。早期版本不覆盖；本批硬件/Q/构建次数为0，正式采集尚未接入，75%不变。见[测量CTS事务](docs/dev/MPU_TIMING_CTS_TRANSACTION_2026-11-14.md)。

## 2026-11-14 当前Debug真实UART背压资源

- 离线当前双profile40项、正式后端30项均通过，实际负载守卫20组合通过。初版正式测试一个缺失033E站点表KeyError保留；最终均绑定实际新PC，未知候选/profile/旧PC仍拒绝。
- 正式001857-3c18a8完整356360 B匹配后，单次08023288命中pid3/ticket12313：请求201、已占899、可用125 B；tick149696/截止149716/剩余20；双快照一致，TX PSP1584/1688 B、MSP水位6620/7824 B、当时MSP2080 B。原60秒新基线376 STAT、正式负载372 STAT分别94/93批，各11健康/采样，零错误/重试；门控55 ms未放宽5000 ms。
- 原始内容/事件/负载/双Flash重放一致，四个损坏副本拒绝。observer退出1明确为采样后受控停止，不改写；IRQ、FPB、freeze及CPU恢复。002059-c8b781恢复普通D459，124160 B读回一致，002120-8ef513独立默认5/5通过。新构建/Q/八格/小时均0，旧严格横幅/性能FAIL保持；见[当前Debug背压](docs/dev/MPU_CURRENT_DEBUG_BACKPRESSURE_2026-11-14.md)，18/24（75%）不变。

## 2026-11-13 PWM端点和错误后输出保持

- 14项离线通过，覆盖九条完整/子项模型轨迹；完整默认AST和八状态计划不变，remaining-endpoints-v1不会置完整专项通过。
- 234821-fa0e43补验五命令/四状态全部通过：PA5保持0，PA8依次1/1/1/0，CCR1依次100/100/100/0，共64组；PWM101精确ERR pwm、LED BLINK精确ERR led后输出不改。首尾124160 B读回与候选一致并恢复freeze，原始回复/四转录重放一致，四个损坏IDR副本拒绝。
- 234850-326ae9独立默认5/5通过；八项原生及两串口父进程终止，无新烧录/复位/构建。与上批累计112组引脚样本，原PWM50/完整专项FAIL保留。见[控制剩余边界](docs/dev/MPU_CONTROL_ENDPOINTS_2026-11-13.md)，证据 runs/mpu-control-endpoints-f411/20261113-v1/；N13整体及18/24（75%）不变。

## 2026-11-13 暂停来源核对与数字引脚实测

- 232726既有暂停读回124160 B逐字节匹配候选及原成功读回，冻结位恢复/继续运行；232921-bef3ab独立默认5/5通过。新显式修饰选项14项离线通过，默认函数/命令AST不变，两个模式与无恢复回执/失败不回退覆盖。
- 233536-ba51d1起始完整Flash通过，baseline/LED ON/TOGGLE各16组GPIO/TIM1运行中采样通过，PA5=0/1/0、PA8=0。PWM50的16组IDR仅高电平，保持原FAIL并停止；PSC83/ARR99/CCR50通过，CNT为99/36/90后13次36，不推断相位或硬件失效。
- 七项原生操作已终止；三份正样本原始重放一致，损坏IDR字段拒绝，PWM50仍拒绝。未执行后续四状态、结束Flash或warm；无烧录/复位/生产变更。证据 runs/mpu-control-pads-f411/20261113-v3/，见[读回对照与引脚结果](docs/dev/MPU_CONTROL_READBACK_2026-11-13.md)。K03.3剩余0/100及非法参数保持待补，不新增50双电平Goal门槛，18/24（75%）保持。

## 2026-11-13 正常控制引脚补验停止点

- 最终离线13项通过：八状态、IDR/ODR区分、PWM50双电平、非法配置/转录、完整Flash损坏、原生无设备Jim、PS失败停止、入口互斥与默认AST。最后来源准入与156项/冻结哈希通过。
- 231525-ca77e5在dump_image返回1/零字节停止；231930-463bba固定word读回124160 B/485块完整，8 B在0x0800769C和0x08010EC8不符，检查器拒绝。两轮专项均0命令/0状态，原四条基本回复不计五命令通过；未执行后续warm，无烧录/复位/停核请求，所有原生进程终止。
- 原始失败/重建读回和比对封存 runs/mpu-control-pads-f411/20261113-v2/，见[控制引脚补验](docs/dev/MPU_CONTROL_PAD_F411_2026-11-13.md)。读取异常先单独定位，不签N13或物理输出，18/24（75%）保持。

## 2026-11-13 同调用独立周期F411观察

- 正式223544-99a88c一次四站：入口39/独立跨度2804/发布后缀27/返回10，合计2880，独立范围外76周期。R4/R1为21135090/21137894，最大值4347未变但同调用可还原；8 B/MSP+4/Thread R4及唯一HeartbeatOwn增量通过，停核间隔24/40/23/29 ms。
- 原始转录/双Flash132440及124160 B重放一致，十项损坏副本拒绝。严格223629-a1b88f因1 NUL横幅失败、零业务命令，原FAIL保留；独立223745-6326ad默认五命令无烧录/复位通过，最后普通D459，原进程均终止。
- 证据 runs/mpu-svc-samecall-f411/20261113-v1/，见[同调用实机结果](docs/dev/MPU_SVC_SAMECALL_F411_2026-11-13.md)。同调用取证缺口退出；76非通用上界，不重跑三类基本负载或长稳，物理换算及原剩余项继续，18/24（75%）保持。

## 2026-11-13 同调用独立周期离线准入

- 新模式11项、默认span11项、正式后端8项，共30项通过，零失败/错误。覆盖冷/暖最大值精确发布、合法填充、DWT回绕、R4恢复、四站超时、MMIO前后失败、原生无设备Jim和显式参数转发。当前实际后端来源准入通过，没有CPU或设备运行。
- 历史C28/6F8B/39FBFD三份原协议实机转录全部字段重放一致；独立协议不捏造未保存的原End精确样本。证据 runs/mpu-svc-samecall-admission/20261113-v1/，见[同调用准入](docs/dev/MPU_SVC_SAMECALL_ADMISSION_2026-11-13.md)，新模式实机待执行，18/24（75%）保持。

## 2026-11-13 新观察器四站点F411现场

- 正式221017-765df2一次到达新四站点：入口105/原周期2510/尾段255/硬件返回10，合计2880守恒；52 B End现场、基本PSP/权限及原SVC唯一增量通过。四次停核DWT稳定27/32/24/29 ms，原始转录重放一致，十项损坏副本拒绝；初版说明中间两项误写已更正，原封存前像保留。
- 两镜像132440/124160 B完整回读匹配；严格恢复221104-101017因1 NUL横幅失败、零业务命令，整轮FAIL保持。独立221148-f339a5默认五命令无烧录/复位通过，最后普通D459；所有操作终止，不重试原观察。
- 独立聚合最大值4347未变化，本次同调用独立跨度仍不可恢复；370只属原端点外，未加到三类最大值。未入最大见证的1周期编辑可落在同桶的检查限制及初始辅助脚本失败保留。证据 runs/mpu-svc-observer-f411/20261113-v1/，见[新候选实机现场](docs/dev/MPU_SVC_OBSERVER_F411_2026-11-13.md)，18/24（75%）保持。

## 2026-11-13 新观察器诊断离线准入

- 最终tail20、事务14、span11、tail后端18、span后端8，共71项通过；实际ELF/52 B帧/新窗口最大值、合法填充、逐站超时、MMIO前后失败、所有权和正式恢复准入覆盖。原生Jim仅为无接口/目标的宿主模型，零CPU/设备运行。
- 历史C28/6F8B两份span原始转录全部字段重放一致；旧44 B合同/历史源漂移拒绝保留。初次旧线程地址拒绝及当前恢复回执拒绝未被覆盖；辅助搜索的多匹配通过health运行符号范围消歧，不改生产。
- 证据 runs/mpu-svc-observer-admission/20261113-v1/，见[精确诊断准入](docs/dev/MPU_SVC_OBSERVER_ADMISSION_2026-11-13.md)。新候选实机边界待执行，原性能FAIL及冻结Goal保持，18/24（75%）。

## 2026-11-13 新观察器链接边界离线核对

- 实际0091299B/39FBFD00的指令与保留链接清单一致，各五条发布器路径均有输入覆盖，两profile共16组离线语义控制通过；最大值/饱和/无owner及DMB后最后释放的结果匹配。不是新CPU或微秒测试。
- 原三类实机封存输入复核匹配，旧诊断精确候选表不接纳新镜像；未套用旧44 B现场或跨候选尾段周期。新证据 runs/mpu-svc-cost-boundary/20261113-v1/，见[观察边界](docs/dev/MPU_SVC_OBSERVER_BOUNDARY_2026-11-13.md)。无生产/正式工具/冻结Goal修改，无设备操作，18/24（75%）保持。

## 2026-11-13 独立SVC观察器三类F411负载

- 正常/错误/压力共329363次SVC，原最大93/92/93名义us，独立观察8020/7893/7964周期即96/94/95名义us；mask最大86/84/85，就绪响应最大5314/3320/6291，原名义门槛内。三个132440 B Flash回读及原始指标/负载重放一致，正常批六项损坏副本拒绝。
- 正常364命令，错误八场景/两行丢弃/四解析拒绝符合预期，压力135批540命令、2370次UART空间阻塞；日志队满未观察到，保留正式pressure-observed-log-full-pending，不签完整日志饱和。
- 两次D459烧录校验完成，但严格横幅均因14 NUL前缀失败且未发送业务命令；随后两次独立默认五命令无烧录/复位通过，最终 runs/smoke/20261113_213526_239d35_f411-nucleo/。原失败不改判。
- 证据 runs/mpu-svc-cost-f411/20261113-v1/ 及 runs/mpu-svc-cost-loads/20261113-v1/；见[三类实机结果](docs/dev/MPU_SVC_COST_F411_2026-11-13.md)。物理换算/完整前后缀成本未签，18/24（75%）保持，冻结Goal未改。

## 2026-11-13 独立SVC观察器资源准入通过

- 新测量0091299B/39FBFD00双profile的完整受支持MSP上界7824/4296 B，22阶段相对普通版最大差16/60 B，均满足原8192/64 B限制；五角色基本PSP未增加，静态RAM增量4092/4096 B满足原4 KiB限制。
- 当前四镜像范围/权限/IRQ及五角色PSP核对通过，143项资源拒绝控制通过；正式计时双profile178项全部通过，零失败/错误，实际消费者接受新预算。八组固定屏蔽包装器链接指令比较通过，未将指令数或未新增掩码写推为微秒/零开销结论。
- 初始Release的Completion/分派/启动分析拒绝与后续既有合同闭合分别保留，无内核修复或通用算法放宽。新证据 runs/mpu-svc-cost-resource/20261113-v1/，正式178项 runs/timing-metrics-tests/20261113-205436-15a155/，见[独立观察器资源准入](docs/dev/MPU_SVC_COST_RESOURCE_2026-11-13.md)。
- 本批无生产修改/新构建/QEMU/设备操作，两个冻结Goal与原统计/门槛不变，旧FAIL不改。静态/离线子项交付，实机性能未签；18/24（75%）保持。

## 2026-11-13 SVC成本集成的离线回归

- 完整宿主20261113-200639-e9f2a2的710项及stack-audit通过，实际消费来源匹配复用；真实MPU QEMU参考配置及原五任务正常/挂起启动双profile共8次CPU通过，每次10个汇编发布场景，原栈余量/挂起请求断言保持。
- 新旧布局数据模型四组各23项共92项通过，正式runner实际AST语句12控制通过；三类既有实机326954次SVC指标字段重放一致，未重跑硬件。四构建通过，普通两ELF与旧033E/D459相同。
- 新计时窗口32 B/字段30，内核RAM增量4092/4096 B仍在原限内；原生包装器局部16 B、调用驻留16/8/8/8 B，发布器0 B且owner最后释放。完整MSP/callee和正式资源准入尚未完成，不签物理性能。
- 证据 runs/mpu-svc-cost-integration/20261113-v1/，见[成本集成](docs/dev/MPU_SVC_COST_INTEGRATION_2026-11-13.md)。开发辅助的三次初始拒绝保留，源码、旧证据与冻结Goal边界分列；本批无烧录/复位、无BOOT0调整，18/24（75%）保持。

## 2026-11-13 SVC成本布局原型检查

- 宿主11项（7新模型/4既有窗口）通过；ARM未链接对象DWARF为32 B/对齐8/新字段30，当前699F/6F8B旧字段偏移一致。5条局部路径平衡，调用者本地最大16 B、三callee处16/8/8 B；外部callee未解析，完整MSP和链接增量未签。
- BL局部跳转初次拒绝保留，仅修正已验证调用分类。无ARM CPU、固件构建、设备或生产修改；不计N关闭。证据 runs/mpu-svc-cost-layout/20261113-v1/，见[成本布局原型](docs/dev/MPU_SVC_COST_LAYOUT_2026-11-13.md)，18/24（75%）。

## 2026-11-13 当前内存余量子项审查

- 当前033E/D459完整ELF/map、各156来源、静态预算及44阶段NMI/致命包络复核，两个原始资源读取按未改检查器重放一致，当前实机MSP下界6620/3096 B；十PSP观测均在界内。独立接受内存容量/已支持栈包络/保留余量，不签N03整体或时间条件。
- 当前699F/6F8B七跟踪对象4088 B，但内核静态增量4092/4096 B；原预算仅余4/0 B，不能直接增加普通20 B观察器。几何tuple/list初次拒绝保留，仅JSON标准化后核对全字段。
- 证据 runs/mpu-current-memory-reserve/20261113-v1/；无新CPU/设备/测试/构建，原false和性能FAIL保留。见[当前内存余量](docs/dev/MPU_CURRENT_MEMORY_RESERVE_2026-11-13.md)，18/24（75%）保持。

## 2026-11-13 严格启动字节诊断与默认回归

- 索引同一D459今日19份既有记录，六次严格复位三通过/三NUL失败；旧失败不改。新入口10/准入3/字节器8共21检查通过，初版测试原生命令stderr中断保留，非设备失败。
- 185931-0d9b48一次复位、零烧录/重试：51原块394 B与11行对应，9 B未完成TASK尾部保留，本次NUL为0，严格横幅与诊断五命令成功。原始重放及7损坏副本拒绝，diagnostic_only/普通protocol_passed=false保持，不签原因消失。
- 共享入口变化后的190225-e7914f默认无复位/烧录五命令通过，无字节器；当前普通D459。证据 runs/mpu-startup-byte-diagnostic/20261113-v1/，见[启动字节诊断](docs/dev/MPU_STARTUP_BYTE_DIAGNOSTIC_2026-11-13.md)。无新固件/QEMU/长稳，冻结目标18/24（75%）。

## 2026-11-13 当前四站点SVC实机观察

- 正式184510-8e6117一次到达四站点：入口100/原周期区间2511/尾段226/最终返回10，总2847周期，分段守恒；原统计精确增加一次HeartbeatOwn，非冷库。四停点DWT稳定25/24/25/24 ms，基本帧/PSP/MSP/权限匹配，原生成Tcl及原始解析重放一致，10损坏副本拒绝。
- 计时132344 B和普通124160 B完整回读匹配；严格恢复因NUL启动行失败，无业务命令，整轮FAIL保持。独立184615-97ac48默认五命令无烧录/复位通过，当前普通D459。原冷尾段220和本暖尾段213分列，不择优。
- 证据 runs/mpu-current-span-f411/20261113-v1/；见[当前四站点实机](docs/dev/MPU_CURRENT_SPAN_F411_2026-11-13.md)。336周期只属于本次读点外分段，未签全服务成本/物理时延，未重跑QEMU/长稳；冻结目标18/24（75%）不变。

## 2026-11-13 当前四站点诊断离线准入

- 当前6F8B/D459的现场/解析/Tcl9项及后端8项通过，42共享项实际sources匹配复用。C28原始四站点转录重放一致，不重跑旧CPU。
- 原C28现场准入因src/task/channel.rs来源漂移拒绝（184215-4f41e9），原失败与旧工具前像保留；不把历史转录重放冒充新准入。证据 runs/mpu-current-span-admission/20261113-v1/，尚未执行本批实机。

## 2026-11-13 当前6F8B冷SVC尾段与Idle适用性

- 既有19/14/17/42共92项按真实inputs/sources和工具配置复核，199个去重输入匹配；未重跑。初版计数呈现及漏读sources的记录保留，设备前已补齐复核。
- 单次原流程取得当前6F8B的220活动周期：08018BBA至08018C1E、首个HeartbeatOwn/结果0，统计从空至一次；DWT停核31/29 ms不前进，MSP撤44 B且PSP不变，Handler CONTROL1/零掩码与EXC_RETURN匹配。原始记录重放及10损坏副本拒绝通过。
- 计时/普通承载范围132344/124160 B匹配，但严格普通恢复因一个NUL前缀缺合法横幅，未发业务命令，整轮FAIL保留。独立默认通道无烧录/复位五命令通过，当前为普通D459；没有重试诊断或放宽严格恢复。
- 复用封存原生检查器重新核对当前D459/6F8B Idle，八个不变量来源和11处注册引用相同；三类原捕获空桶与无回调配置一致，4损坏记录拒绝。无新CPU/硬件负载，不修改空桶或旧Idle FAIL。
- 证据 runs/mpu-current-tail-f411/20261113-v1/，实机 runs/mpu-svc-tail-hil/20261113-181659-4ccef2/；见[当前尾段与Idle范围](docs/dev/MPU_CURRENT_SVC_TAIL_F411_2026-11-13.md)。220周期仅单个冷路径，名义84 MHz换算不签物理微秒；源码/候选/冻结Goal/端点/阈值不变，无新构建/QEMU/长稳，18/24（75%）保持。


## 2026-11-13 D459 CTS队满实机通过

- 复核最终50项及16守卫组合消费源码，暖运行STAT与真实基线epoch一致；未重复基线/小时，无烧录/复位或代码修改。正式单次CTS运行通过，arm/finish均命中08014308，原50秒保持及55秒无请求门控不变。
- 诊断队列达到8/8，成功发送/取出增量16/8、丢弃增量4；可靠丢弃0。全轮61878 ms、20批80命令（保持前4、恢复后76）零重试通过，feed由8413增至8619，四成员心跳新鲜。原GPIO/USART、FPB/freeze恢复，前后各124160 B匹配，无复位五命令通过。
- 原完整验收函数与三份Tcl响应重放一致；559条原始流水/514接收行、480条STAT/TASK/80帧、40写阶段及20批截止账对应，10损坏/反事实副本拒绝。观察器采样后管理退出1原样保留；助手固定目录预检拒绝修正后只重放。
- 实机 runs/mpu-reference-cts-hil/20261113-175700-5d9aad/，独立索引 runs/mpu-current-cts-f411/20261113-v1/；见[当前CTS实机](docs/dev/MPU_CURRENT_CTS_F411_2026-11-13.md)。旧失败/候选/冻结Goal不变，无新构建/QEMU。日志队满子项补证，整体18/24（75%）；后继转当前SVC成本与时基，不重复本负载。


## 2026-11-13 D459 CTS离线适配与实机前置拒绝

- 实际ELF/DWARF确认Idle08014308、WFI08019024及原channel/tick布局；新站点下半字比较器48014309。初版49项的2 FAIL/3 ERROR定位上半字假设；修正后50项通过，三个候选站点及4选择器拒绝对照通过，无设备CPU执行。
- 新普通D459基线61735 ms/129批516命令通过，12健康/12采样和3096条STAT/TASK原始行重放一致；原同镜像小时复用，不重复长稳。新实际v3证据与历史离线夹具分别保存。
- 正式CTS初次流程全Flash124160 B匹配，但负载子进程在开串口前因PowerShell未列入D459拒绝；未创建CTS owner或发送arm/query，观察进程已退出，未施加CTS。随后同镜像无烧录/复位五命令通过；原失败不改判、不重做本批实机。
- 同步漏项后50项再次通过，实际守卫覆盖16组合；完整soak文本差异仅为该CTS白名单常量。最终结果 runs/reference-current-cts-tests/20261113-174640-0ee74c/，实机拒绝 runs/mpu-reference-cts-hil/20261113-174348-11f07e/；总索引 runs/mpu-deferred-cts-admission/20261113-v1/，详见[CTS当前候选准入](docs/dev/MPU_DEFERRED_CTS_ADMISSION_2026-11-13.md)。无生产/固件/冻结Goal/阈值变更，无新构建/QEMU；日志队满仍待实机，18/24（75%）保持。


## 2026-11-13 修复后Debug Idle单次实机资源

- 复核固定源码/工具、父封存及冻结Goal，复用34项离线结果；普通033E新启动及五命令通过。新基线61817 ms/368命令、正式负载61705 ms/364命令通过，Debug承载范围356360 B读回匹配。
- 单次1000 ms等待准确命中0803B1B2，可信Thread/CONTROL2/零掩码；MSP原始及缓存6620 B，静态界7824 B，缓存年龄5 tick、负载关联3513 tick，双读一致。所有权记录规范609，自有比较器、FPB enable、freeze均恢复；无重采。
- 五角色PSP已用为Idle160、命令2904、RX1528、TX1584、健康3352 B，均低于当前基本现场条件静态界。4822条原始流水/370个写阶段/183批732命令与帧和截止账一致，8个采集损坏副本拒绝。离线重放漏计Base64压力阶段的初版断言保留，修正后仅重放。
- 普通D459正式恢复，五命令及192字节最大合法输入通过；默认boot_seen=false、隔离1行，旧严格失败不改判。证据 runs/mpu-debug-idle-f411/20261113-v1/，详见[Debug实机资源](docs/dev/MPU_DEBUG_IDLE_F411_2026-11-13.md)。无生产/工具变更、新构建/QEMU或小时长稳，冻结Goal和阈值不变，18/24（75%）保持。


## 2026-11-13 Debug Idle采集的格式拒绝与离线修复

- 修复后的原Debug/Release资源回归22项再次通过，27个非法预算控制保持拒绝；与新增12项合计34项离线测试通过，无设备Tcl执行不是实机采集结果。

- 精确033E的五命令和192字节边界通过，新基线62052 ms/368命令及正式资源负载61671 ms/364命令通过；镜像承载段读回匹配。
- 单次资源尝试在首次调试寄存器写入前因owner文本格式拒绝：实际FPB返回0x261，journal检查仅接纳609。没有命中Idle或取得MSP样本，外部清理同样拒绝，原件保留且未重采。普通D459正式恢复并通过五命令；默认boot_seen=false、隔离1行，不转签严格横幅失败。
- 无设备夹具新增0x260/0x261格式，两负例在修复前复现且模拟写入/等待均为0；规范整数转换后12项/23次noinit进程通过。原初始解析和夹具地址失败分别保留；旧缓存忙仍按原解码器拒绝。
- 证据 runs/mpu-debug-idle-resource/20261113-v1/，实机拒绝 runs/mpu-reference-resource-hil/20261113-170651-ebbe59/；见[确定性资源停点](docs/dev/MPU_DEBUG_IDLE_RESOURCE_2026-11-13.md)。生产源码、候选、冻结Goal和阈值未变，无新构建/QEMU/小时长稳；修复后的实机采集待下一独立批，18/24（75%）保持。


## 2026-11-13 当前Debug默认通道与缓存忙现场

- 复核033E的156项编译来源及503项静态预算。严格Debug/Release横幅分别因11/15个NUL前缀失败；下载校验完成但未发业务命令，原严格失败和未执行阶段保留。
- 按冻结1.164至1.165的独立默认通道合同另建批次：新随机ECHO/五命令、192字节最大合法输入及62172 ms/368命令Debug基线通过。boot_seen=false、隔离1行，不以默认通道改判严格失败。消费者固定根下只存两个同哈希摘要别名，原始负载目录完整保留。
- 原资源入口另一个60秒/368命令及Debug承载段读回通过；halt捕获SysTick15、PC08005FEA、MSP RefCell borrow=FFFFFFFF，两份STATE相同。原解码器重放拒绝MSP cache busy，冻结恢复并继续运行；无采集重试，Debug水位不签收。
- 已恢复普通D459并通过默认新ECHO/五命令，仍报告boot_seen=false、隔离1行；未追加Release最大行。证据 `runs/mpu-deferred-debug-channel/20261113-v1/`，严格批 `runs/mpu-deferred-debug-resources/20261113-v1/`；详见 [Debug采集拒绝](docs/dev/MPU_DEFERRED_DEBUG_RESOURCES_2026-11-13.md)。原源码/固件/冻结Goal/阈值不变，无新构建或QEMU，18/24（75%）保持。

## 2026-11-13 D459一小时与同周期资源

- 先复核156项编译来源和503项资源预算，沿原普通四STAT压力、115200/3000 ms共用截止/零重试运行一次小时负载，无烧录/复位。3601776 ms、7691批、30764条STAT全部通过，周期健康/采样各729条，无记录到命令失败、故障、错误或丢弃。
- 原始201685条串口流水、15382条发送两阶段记录、184584条STAT/TASK原始行与会话、解析帧和压力批次分别重放一致。目录枚举的0字节判断曾误导停止准备；真正停止前的直接检查拒绝终止，原PID一直运行到退出0。误判及脚本保留，没有中断/重启或改串口模式。
- 原资源入口接受当前小时证据，同周期61973 ms/512命令负载通过，124160 B承载段匹配；MSP原始/缓存3096 B，低于条件静态界4264 B。双份原始采集重放一致，冻结恢复；后继无复位五命令通过，最后普通D459运行。
- HSI宽温表征不能单独签100 us的离线核查另存，不把条件推算当实测FAIL。证据 `runs/mpu-deferred-endurance/20261113-v1/`，说明 [当前普通候选长稳与资源](docs/dev/MPU_DEFERRED_ENDURANCE_2026-11-13.md)。无生产/固件/端点/阈值/冻结Goal变更，新QEMU/构建为0，18/24（75%）保持。

## 2026-11-13 当前候选错误与背压计时

- 同一6F8B计时Release新增错误输入和四STAT背压各一次120秒采集，原正常样本按封存哈希复用。三类共326954次SVC，名义最大93/91/93 us，已观测mask最大86/84/92 us，四任务响应最大6697/3299/7480 us。
- 错误8场景及原192/193字节恢复通过，预期整行丢弃2次；背压129批/516 STAT通过，UART空间阻塞2239次。日志丢弃增量0，原结果明确保留log-full-pending，不签日志饱和。
- 两次新增原始传输、冻结统计、各132344 B承载段及原负载账重放一致，10损坏副本拒绝。观察/负载进程已终止；普通D459正式恢复，启动横幅与五命令通过。
- 入口 `runs/mpu-deferred-load-metrics/20261113-v1/`，说明 [三类负载计时](docs/dev/MPU_DEFERRED_LOAD_METRICS_2026-11-13.md)。无生产变更、新构建或QEMU，冻结端点/阈值、旧失败和两份Goal不变；物理时基/Idle/日志饱和/完整资源继续开放，18/24（75%）不新增关闭。

## 2026-11-13 当前候选正常时延与健康服务实机

- 普通D459正式烧录/新启动横幅/五命令通过，6F8B单次120秒计时正常负载完成后恢复D459，横幅/五命令再次通过。未要求调整BOOT0，不改固件、端点或门槛。
- 107515次SVC、23种操作有样本，名义最大93 us；已观测mask最大86 us，四任务响应最大6697 us。353命令、176组STAT及各12条周期健康/采样记录通过。Idle mask、绝对时基及其他负载尚待验收。
- D459两种独立失活均证明停止feed、IWDG复位和普通恢复；五任务非停核采样55个一致观察通过，完整轮次2750至2770 tick，最大年龄2753 tick，43个不一致观察保留。前后完整Flash及无复位五命令分别核对，最后为普通D459。
- 原始计时传输/Flash、两种事务/读数/串口及采样经既有解码器重放一致，五个计时损坏副本拒绝。离线汇总文件名/所有权字段误判保留，修正后只重放，不重跑硬件。
- 证据 `runs/mpu-deferred-f411-results/20261113-v1/`，说明 [当前候选F411实测](docs/dev/MPU_DEFERRED_F411_RESULTS_2026-11-13.md)。冻结Goal、旧失败保持；无生产变更、新构建或QEMU，18/24（75%）不新增关闭。

## 2026-11-13 14:36 复位期间单次 SWD 连接诊断

- 用户确认 LD3、CN2 和 RESET 三项正常后，复用正式 `run_mpu_hil.ps1 -TimingMetrics -TargetConnectDiagnostic`，绑定现有 6F8B 计时镜像和506输入预算，核对同一探针及COM6。未要求调整BOOT0，未更改固件、源代码、阈值或冻结文件。
- 唯一目标操作为 `probe-rs info --chip STM32F411RETx --protocol swd --probe 0483:374b:02290191523200213638414B --speed 1800 --connect-under-reset --non-interactive`，原30秒上限。进程退出0，读到ARM DPv1、MemoryAP及ST ROM表，本次未再出现JtagNoDeviceConnected。
- stderr保留0xe0001000、0xe0000000和0xe0040000组件的CIDR preamble警告。诊断仅支持本次复位连接有读出结果；原结果的 `target_connection_verified=false`、运行身份及性能未验收保持，不据退出0认定连接稳定、警告无害或普通APP正常。
- 该操作会拉住复位线；没有烧录、擦除、修改Option Bytes、串口打开、负载或计时采集，没有后续自动重试。实际BOOT0电平未测量，不能从SWD结果推断当前启动模式。
- 原始命令、唯一端点、stdout/stderr和结果位于 `runs/mpu-target-connection/20261113-143549-117e7f/`。旧失败保留，18/24（75%）不新增关闭。后续先核对正常Flash启动状态，再按原候选验收流程推进。

## 2026-11-12 D459看门狗与采样离线准入

- D459实际双失活计划及固定采样银行通过原生ELF/DWARF和156项来源检查；RX选定0801489A，另一个相同前缀08014876明确拒绝。首轮提取误判前缀唯一及首次共享TCB前置拒绝保留，生产检查没有放宽。
- 稳定源看门狗90项、采样19项共109项全部通过，无跳过；真实布局、旧策略/事务/观察、所有权和复位恢复模型保留。新warm-smoke明确为合成，不记D459上板成功；旧资源epoch及CTS对当前镜像仍拒绝。
- 两个CLI包装测试的30秒超时失败保留，仅将测试进程策略改为RemoteSigned后通过；不改系统设置、断言或截止。汇总路径KeyError及原件另存，Path.as_posix修正后复核通过，无测试重跑。
- 旧174项/190输入、尾段92项及预算506输入按实际输入复核复用，未重复执行。无端点枚举、串口、烧录、复位或ARM CPU，SWD失败及N13/完整资源/性能缺口保持。
- 证据 runs/mpu-deferred-service-admission/20261112-v1/，说明 MPU_DEFERRED_HEALTH_ADMISSION_2026-11-12.md。冻结Goal/生产源码/固件不变，18/24（75%）不新增关闭。

## 2026-11-12 最新候选尾段离线准入

- 实际6F8B ELF的四函数原生账及156项来源核对通过；svc_begin/end相对C28移动0x320且指令字节相同，实际路由/11签名/44 B撤栈与固定指标范围重新核对。起点08018BBA、返回08018C1E，四CFG反例拒绝，不将指令槽换算周期。
- 新配对稳定源布局19项、事务14项、后端17项、共享HIL42项共92项通过，无跳过；旧6DA/C28的219/220周期原始记录均重放，新D459恢复记录仅为明确标记的合成测试。三对混配拒绝、所有权及原清理约束保持。
- 旧计时174项/190输入与预算506输入复核匹配，未重复运行。没有构建、ARM CPU、端点枚举、串口、烧录、复位或实机周期采集；上次SWD失败未解除，D459实际启动仍待验。
- 证据 runs/mpu-deferred-boundary-budget/20261112-v1/；详见 MPU_DEFERRED_TAIL_ADMISSION_2026-11-12.md。冻结Goal、生产源码、四候选及旧失败保持，必选18/24（75%）不新增关闭。

## 2026-11-12 19:01 用户授权的单次 SWD 重试

- 按用户“重试一次”，重新核对唯一探针/COM6、190 项准入输入、原生工具与冻结文件，沿用普通 Release D459、原探针和 1800 kHz，仅调用一次正式烧录 smoke。
- runs/flash/20261112_190107_f411-nucleo/ 仍在打开探针/设置 SWD 速率时返回 JtagNoDeviceConnected；调用退出 1，未进入 Flash 下载或串口阶段。runs/smoke/20261112_190105_00e69c_f411-nucleo/serial.jsonl 为 0 B，无复位或计时采集；结束时无 probe-rs/OpenOCD 进程。
- 本次不再重试，不修改 BOOT0/Option Bytes、连接参数、生产源码或冻结 Goal。原失败及本次命令/端点/退出记录分别保留；重试入口与结果在 runs/mpu-deferred-f411-retry/20261112-v1/，18/24（75%）保持。

## 2026-11-12 计时准入通过与 SWD 连接失败

- 共享离线 CLI 辅助函数仅改用更严格的进程级 RemoteSigned；前后字节证明为一个参数替换，测试内容/断言/守卫/超时不变。稳定源 runs/timing-metrics-tests/20261112-175743-7af89c 双 profile 共 174 项全部通过，190 项测试输入及 506 项计时预算输入复核匹配；原 174 项中 14 项失败保留。
- 自动核对同一探针与 COM6 后，仅执行计划中的普通 Release D459 正式烧录 smoke。runs/flash/20261112_180322_f411-nucleo/ 在设置 SWD 速率、打开探针时返回 JtagNoDeviceConnected，未进入下载/校验；runs/smoke/20261112_180320_0d84af_f411-nucleo/ 未取得启动横幅或串口数据。
- 烧录调用已终止，当前无 probe-rs/OpenOCD 进程；停止且不重试，没有复位、打开串口、启动计时固件或测量。板上原镜像本轮未读回确认，不据旧记录断言当前运行身份；已请求核对 LD3/CN2/RESET，未改 BOOT0 或 Option Bytes。
- 独立准入与失败记录在 runs/mpu-deferred-f411-admission/20261112-v1/。生产源码、四候选、既有封存和冻结 Goal 不变，18/24（75%）不新增关闭。

## 2026-11-12 新候选计时准入与端点恢复

- 四镜像资源摘要转换为原计时预算格式，Debug/Release 实际 ELF 预检查分别核对 160 项输入。首次无探针/串口的记录保留；用户接回同一板后，唯一 ST-Link 与 COM6 的父设备序列号匹配，未打开串口或连接 SWD。
- runs/timing-metrics-tests/20261112-173940-2041c1 执行 174 项离线检查，160 项通过、14 项失败。失败集中在 PowerShell 子进程启动，返回 4294967295、标准输出及错误均为空；不归因于固件。
- 固定文本启动对照中，无执行策略参数的普通/编码命令及 RemoteSigned 编码命令成功；Bypass 编码命令复现空输出退出。尚未确定环境原因，不修改安全设置、不替换正式测试参数或将失败计为通过；本轮停止在烧录前。
- 后续仅查询原 17:39–17:51 系统事件：成功编码启动有 PowerShell 400 记录，失败组合未找到对应引擎启动记录；Defender/AppLocker 无窗口内事件，CodeIntegrity 无 PowerShell 相关记录。记录缺失不证明被拦截或具体失败阶段，已询问用户是否见到安全软件提示，未重新执行测试或设备步骤。原始事件及独立复核在同批 startup-system-events.json/startup-event-review.json。
- 证据 runs/mpu-deferred-f411-admission/20261112-v1/。未烧录、复位、采集实机指标或重复旧 MPU/QEMU 矩阵；候选、既有封存、冻结文件与原失败保留，18/24（75%）不新增关闭。

## 2026-11-12 通道快照优化离线回归

- 稳定输入完整宿主 706 项通过；真实 MPU QEMU 双 profile 各 43 组 / 175 次 CPU，三类压力 30 次、计时钩子 4 次，共 384 次 MPU CPU 执行通过。输出夹具确认无 Hook，原 Hook 观察回归保持；交付回调改优先级由宿主模型覆盖。
- 调度双 profile 各 13 确定性 / 12 可信同步场景、七项兼容构建通过。首轮调度未指定 WSL，找不到 Windows QEMU，在构建/执行前停止；选择既有 Ubuntu-24.04 后继续，失败和命令保留，未重跑已通过 MPU 矩阵。
- 四候选普通 MSP 7824/4264 B、计时 MSP 7824/4296 B，支持增量 16/60 B、静态 RAM 增量 4092/4096 B；五 PSP 上界保持，255 项资源拒绝控制通过。只读 Hook 引用导致的首次资源拒绝及未采用尝试保留。
- 证据 runs/mpu-lazy-channel-priorities/20261112-v1/，说明 MPU_DEFERRED_CHANNEL_PRIORITIES_2026-11-12.md。未操作板卡、不转签旧实机结果；原端点/阈值/FAIL/冻结 Goal 保持，18/24（75%）不新增关闭。

## 2026-11-11 B8F单次字节级诊断

- 稳定源字节读取8项、重放/互斥/资格5项、健康87项、压力55项、资源22项共177项聚焦检查通过；原预算501/503输入、生产156输入及冻结Goal匹配。初版测试超时假设、资源来源拒绝保留，资源检查器逐字恢复，没有放宽原契约。
- 唯一端点/完整Flash123360 B核对后，一次60秒诊断观察61882 ms、126批/504完整STAT、13组健康采样；462621 B/9827块/3070完成行逐字节重放一致，残片0。四子命令均确认退出0，无烧录/复位/MSP采集或重试，普通B8F保持运行。
- 本次未出现畸形行，但不是原ReadLine路径，也未定位原损失；protocol_passed=false、独立诊断观察true，原FAIL/普通资源/小时/时延缺口保持。停止扩展串口诊断，下一步转回SVC入口/返回成本补证；详见MPU_SERIAL_BYTE_DIAGNOSTIC_2026-11-11.md及runs/mpu-serial-byte-capture/20261111-v1，基线仍18/24（75%）。

## 2026-11-11 串口损坏离线边界核对

- 原坏行已存在于ReadLine完成记录；单段删除/健康字段假设下缺口为64至67 B，未证明恰好64 B或USB丢包。原始样本及失败保持，不接管设备。
- 直接编译生产TxState/RingBuf的1项宿主测试通过：8192组合、16384提交、26624满缓冲拒绝、7073792字节精确一致；不覆盖SVC/BSP/IRQ/USB/.NET运行。已安装System.dll 4.8.9340.0只读IL显示ReadLine调用ReadTo，异常段有缓存恢复相关调用，不据此认定超时为根因。
- 初版分析长度预期与本地IL双字节opcode常量错误保留原脚本及拒绝，修正后完成离线提取；没有生产/正式工具变更、设备或ARM CPU实验。详见MPU_SERIAL_LOSS_ANALYSIS_2026-11-11.md及runs/mpu-serial-loss-analysis/20261111-v1；根因及剩余验收未关闭，18/24（75%）不变。

## 2026-11-11 B8F 小时记录与后续资源负载失败

- 普通B8F一小时观测3601784 ms，29728完整STAT/命令、7432压力批、728健康/采样；178368原始STAT/TASK行与结构化帧一致，156生产输入/10工具快照匹配。小时独立写入流水为空且同批端点枚举晚于启动，保留来源边界，不签完整长稳/实机验收。
- 正式资源批次的新鲜端点/全Flash123360 B匹配；后续60秒负载在51595 ms、第108批第二条STAT出现tx_pendrio混接，原解析器严格拒绝，429完整帧和107完整批保留。负载退出1、其余三个子命令退出0，均终止；未进入MSP采集，无烧录/复位/重试，原调试冻结已恢复。
- 当前仅确认完成行内容破坏，未定位损失段；tx_errors/tx_recovers为固定零不作为下游完整性依据。离线初版解析中断/诊断分类拒绝原样保留，未重复设备实验；详见MPU_CURRENT_RELEASE_ENDURANCE_2026-11-11.md及runs/mpu-current-release-endurance/20261111-v1。必选18/24（75%）不新增关闭。

## 2026-11-11 C28实机尾段与B8F恢复

- 唯一端点/156当前来源/工具、软件狗选项与全部Flash核对后，仅一次冷SVC23 Returned取得两站点现场；原样本wall30 us/cycles2527/upper31 us，末墙钟后至BX前220活动周期，End周期见证至BX前233，同次Start周期至BX前2760。MSP精确撤销44 B、PSP及优先级/CONTROL/掩码符合原约定。
- 原始现场、首写journal、清理和全部10个子进程终止结果复核一致；八损坏回执拒绝通过。C28/B8F全部131544/123360 B Flash数值传输重放一致，B8F新启动五命令通过，未测量重试；当前板态普通B8F运行。
- 首次离线重放因CRLF journal字节结尾拒绝，原源/原因保留，按实际规范结尾复核通过，不重采硬件。当前220不继承旧219，也不含入口/BX/硬件退栈或代表所有操作上界；绝对时基、完整性能及其余验收保持，18/24（75%）不变。证据runs/mpu-current-tail-f411/20261111-v1与独立说明。

## 2026-11-11 当前尾段接入离线回归

- C28现场18项、事务14项、后端17项、共享HIL42项最终稳定源检查通过，共91项；含13写点/26副作用前后失败、6个noinit无接口Jim进程。新精确站点/恢复配对、原始字段、过程所有权、未知树停止、清理及不重试保持。
- 旧6DA真实回执在新解析器下重放一致，219周期不转签C28。CRLF token测试初版FAIL保留并修正；一轮13项运行期间发生源码修改，原输出留存但不计，通过稳定源17项替代，中间通过不重复累计。
- 实际preflight绑定C28/B8F及156当前来源，503项原计时预算输入仍匹配。没有设备枚举/串口/烧录/复位或新ARM CPU/固件构建；新尾段实际周期、绝对时基、完整性能仍待验，18/24（75%）不变。证据runs/mpu-current-tail-admission/20261111-v1及对应说明。

## 2026-11-11 当前边界原生复核及固定入口拒绝

- 当前C28完整ELF/map/156来源匹配；svc_begin/end的336/706 B指令字节与旧候选相同但地址移动，SVCall/包装器分支目标按新镜像核对。原CFG检查得起始墙钟前40软件槽、末读后至BX 140至163槽，四项结构拒绝通过；不换算周期或转签旧219周期采集。
- 既有尾段、CTS及普通恢复三个实际离线入口均正确拒绝新候选，未接触设备。新B8F owner仍20000404/13268 B，实际Idle站点08013FE6而非旧080140EE；完整CTS类型和同镜像小时前置保持。
- 97 us与旧参考比例的零误差假设仅给约4.400 us条件余量，BOM初始20 ppm不充当总误差。新CPU/固件/实机执行0，原三类结果及失败不改，必选仍18/24（75%）；证据runs/mpu-coalesced-boundary-budget/20261111-v1及独立边界记录。

## 2026-11-11 合并候选错误与背压计时

- 同一C28计时Release新增错误/背压两次正式F411采集；91416/125545次SVC名义最大95/97 us，既有正常106809次/96 us按原始数据复用。三类共323770次，已观测mask最大89 us、四任务响应最大8859 us，保持原100/100/20000 us门槛。
- 错误八场景与原始写入/回复/两次预期行丢弃通过；背压120批/480 STAT、13组健康采样、2078次UART空间阻塞登记，队列峰值3/TX待发1013 B。日志丢弃增量0、日志队满未出现，正式pressure-observed-log-full-pending保留，不将进程0退出当饱和通过。
- 旧策略复用因rpc.rs来源变化拒绝，原脚本保留；仅原十模块宿主程序重新编译/执行一次，840分配通过。23实际授权操作并集均有返回或阻塞；原始数值/三份Flash与ELF/负载账重放一致，新增10项损坏回执拒绝通过。Idle与未授权类别仍缺样。
- 普通B8F正式恢复及五命令通过；没有生产修改、QEMU/完整宿主/兼容或小时重跑。物理换算、端点外成本、日志饱和和最终资源/长稳仍待验，基线18/24（75%）不新增关闭；证据runs/mpu-coalesced-load-metrics/20261111-v1及MPU_COALESCED_LOAD_METRICS_2026-11-11.md。

## 2026-11-11 合并候选 F411 资源与正常时延

- 普通 Debug 86B 正式烧录/smoke通过，61711/61843 ms 两段压力各356命令、11组健康/采样通过，无故障或重试。完整Flash回读后读得MSP原始/缓存均6620 B，静态界7824 B、容量8192 B；缓存年龄5 tick、负载关联4070 tick，读取后恢复并运行。
- 计时 Release C28 正式正常负载记录106809次SVC，339命令/169 STAT/13组健康采样通过；QueueSend 1525次名义最大87 us、LogSubmit 46次96 us，最大见证wall95 us/cycles7905。已观测mask最大88/63/41/13 us，四任务响应最大1174/2690/2421/3345 us，均在原名义预算内；Idle mask与8操作仍未观测。
- 原始数值传输与冻结指标、资源解码及两份完整Flash/ELF重放一致。正式恢复普通 Release B8F，新启动及五命令通过；错误/背压新数据、绝对时基、端点外成本和新Release小时资源仍待验，不新增N关闭，基线18/24（75%）。本批不改生产、不重跑H/Q/兼容或小时，旧FAIL保留；证据runs/mpu-coalesced-f411-admission/20261111-v1及对应独立说明。

## 2026-11-11 合并候选资源与三类压力复核

- 四实际ELF的MSP/PSP、故障/NMI和范围重新核对；普通MSP Debug/Release仍7824/4264 B，计时7824/4296 B，各22阶段最大支持增量16/60 B，静态增量4092/4096 B。普通故障/NMI包络8048/4488 B、三帧保守界8156/4596 B；五上下文PSP上界保持，255项拒绝控制通过。
- 队列双profile共24次CPU通过，各profile四操作分别12000阶段、合计48000阶段。输出双profile各512 epoch、12288条提交记录及6291456 B通过；参考配置双profile各normal/pending共40窗口通过。共30次真实MPU CPU，221来源、原始输出及实际ELF匹配，300秒上限、种子和断言未变。
- 本批仅新增缺少的计时Debug构建；完整H/Q、调度和兼容矩阵按未变消费输入复用，不重跑。原计时Release解析拒绝保留，沿用已有精确绑定完成。控制适配器AST层级错误的源码与stderr保留，修正后仅补计时23项拒绝控制，未重复已完成正常22项或CPU。
- 本批未操作设备；normal-budget是新候选条件静态预算，不是运行余量或微秒性能签收。基线18/24（75%）不新增关闭，旧实机及性能FAIL保留。证据runs/mpu-coalesced-resource-pressure/20261111-v1及MPU_COALESCED_RESOURCE_PRESSURE_2026-11-11.md。

## 2026-11-11 发送临界区合并离线回归

- 完整宿主152229-8e44a3共702项/202来源通过；真实MPU QEMU instruction模式Debug 43组175次CPU通过。Release首段79次通过后wslpath失败，原FAIL保留；只补未执行十组96次，221来源一致、两段无重复且覆盖全部175选择，不将原运行改成PASS。
- 计时钩子双profile各normal/pending，共4次CPU通过；掩码嵌套/恢复、快速IRQ、既有PendSV及四角色就绪守恒保持。调度contract双profile、五板可信release/F411可信debug/Bench七项兼容及三个新参考候选构建通过。
- 计时Release的send_inner原生函数1272→986 B、函数内静态指令440→338；只计本函数代码，不换算实机周期。普通Debug SVC条件调用栈4536→4576 B，Release维持996 B；新ELF各22阶段普通MSP上界仍7824/4264 B，实际余量及完整资源不据此签收。
- Release原生首轮旧870 B Completion绑定拒绝保留，复用已有876 B绑定及启动收口完成新分析。输入核对器首轮Windows路径分隔符误判的脚本副本保留，改用PureWindowsPath；没有修改内核断言或预算。
- 本批未操作板卡。前序336项与官方X1资料15项按当前/保留版本核对；旧候选和性能FAIL保持。基线18/24（75%）不新增关闭，新86B/B8F/C28候选仍待资源、适用压力和F411验收。证据runs/mpu-send-critical-coalescing/20261111-v1及MPU_SEND_CRITICAL_COALESCING_2026-11-11.md。

## 2026-11-11 重复就绪采集的行为反例

- 正式完整宿主150016-33c368共702项/202来源通过，新增4项定向测试；真实Clock的中间反向计数采集产生Interrupted并使后续保持Failed，省略该采集的对照可接受后继正常值。ReadyBank完成后忽略时间参数，但仍检查身份；不将两者混同。
- 按engine源码实际调用顺序拒绝“直接省略采集”为等价优化，没有实现该候选。普通B50/43E、计时6DA及各156项编译来源一致，新CPU/设备动作0；原80项栈审计未重跑，旧性能FAIL保留。
- 初始基线哈希进程让出后，两份测试before副本实际在编辑后生成；不作为旧源使用。已按已知逆补丁恢复并核对H698封存的精确旧哈希，原始基线与副本保留。前序N21的1164项经相应版本关联一致。
- 必选仍18/24（75%），N13/N16/N22及整体开放。证据runs/mpu-svc-readiness-capture-review/20261111-v1，未修改冻结文件、计时端点或阈值。

## 2026-11-11 N21真实参考APP集成签收

- 完整宿主698项/202来源通过，新增8项回执状态机测试；110项输出/入口控制通过。既有80项栈审计未重跑，本批不新增生产路径。
- Debug/Release各normal/pending共4次真实MPU CPU完成原17步和新迟到阶段；命令/健康各Unknown1、Stale1、新成功1，130 tick后实际拒绝旧回复，四角色继续推进、队列/复制清空、等待守恒。没有重复已完成CPU或设备动作。
- 首个Debug CPU完整成功，但runner错误要求未知cmd_drop为0，原FAIL保留；按生产格式修正为unknown配对并重放原始输出，后续仅补3格。原4格压力有效源码复核，8份CPU输出重放及66损坏/错类拒绝通过。首轮控制误断言及健康I/O条件差异审查拒绝原件保留。
- N21签收，必选18/24（75%）；普通B50/43E各156来源保持，冻结文件与性能FAIL不变，N03/N13/N16/N22/N24/N25开放。证据runs/mpu-n21-reference-integration/20261111-v1。

## 2026-11-11 N15 RX与命令迁移签收

- 当前H690/审计80及200来源复用，直接核对17个RX/7个参考命令成功测试体；NoSender、整条复制、192/193、队满/gap/损坏LF及背压不重执行等条款按源码和原结果复核。
- 双profile共10份RX/参考/四worker压力原CPU回执重新绑定原始输出/ELF/相关源码；原有纯组帧重放对双profile共16场景及各完整Flash核算一致，无新CPU或设备动作。
- N09/N10/N11/N12分别526/1884/1007/442消费输入精确复核；当前普通双镜像及各156来源保持。旧worker汇总未定位中间wrapper，改从实际原始证据独立派生，不将旧整包标为当前通过；两拒绝版本保留。
- N15接受，必选17/24（70.83%），379项直接输入归runs/mpu-n15-reference-command-review/20261111-v1。N13/N16/N21/N22/整体继续开放；旧性能FAIL和冻结文件保持。

## 2026-11-11 LogSubmit实际CPU分段

- 阶段采集器36项、正式后端9项、共享HIL42项通过；原导入名称错误在设备前拒绝，源和原因保留。当前H690/栈审计80的200来源复用，无新构建/QEMU/长稳。
- 正式F411 050650-eda2cf一次三停点：PID4/操作19/167 B，BASEPRI16/16/0及owner释放原样保留；前1825、调用/体2800、后744，合计5369活动周期，End后13另列。调用后r0为16，结果通过原MSP指针读取Ok(1)；不扣调试恢复或IRQ，不换算为性能PASS。
- 原始输出重放一致，12损坏副本拒绝；计时131828 B/普通123624 B全Flash匹配，10工具实际退出，无外部清理或重试，新启动050750_039325五命令恢复通过。首调用数据不解释旧最大值；原SVC/mask墙钟受停核污染，不签N13/N22。
- 证据runs/mpu-svc-channel-gated-transaction/20261111-v1；原FAIL、冻结Goal、候选及阈值保持，必选16/24不变。

## 2026-11-11 SVC外层gate离线复核

- 精确6DA/156编译来源及原生dispatch0801075C、BASEPRI读取/提高/恢复、LogSubmit调用绑定；两个合成反例确认旧采集模型与生产gate阶段不符，未据此补写实机寄存器。
- 新阶段模型15项通过，调用与返回要求BASEPRI16/owner1，End要求释放；私有范围、原生结果、回绕及原始副本不变控制保留。新增Tcl/解析器尚未接入，无新CPU/设备动作；原分析器四次拒绝源码单列，不当固件结果。
- 上一三站点封存6996文件及7外部工具独立复核零差异；原FAIL和普通APP恢复保持。两冻结Goal/候选/性能FAIL不变，必选仍16/24。证据runs/mpu-svc-channel-gate/20261111-v1。

## 2026-11-11 LogSubmit三站点首轮实机

- 局部格式/事务26项、正式后端最终9项、共享HIL42项通过；16次MMIO写入前后32失败子场景、三点超时及外部清理均有控制。后端首轮6个长路径错误及第二轮1个夹具独占回执错误保留，短目录/逐个回执后通过。
- 正式F411批次043733-b8e5f1仅执行一次：到达0800E25E，实际Handler SVCall、MSP2001FF28/xPSR4100000B，但首次通用现场准入拒绝，原结果FAIL。完整PSP/CONTROL/mask现场没有输出，不能定位不符谓词；无周期分段，不归因内核，也不重试或签性能。
- 原事务清理/令牌日志及真实进程终止成立；计时6DA的131828 B、恢复普通43E的123624 B Flash完整匹配，新启动043833_0736cb五命令通过。补充拒绝寄存器回执后27离线项通过，未再次接板，不补写原失败。
- 新源码快照/原始输出归runs/mpu-svc-channel-transaction/20261111-v1；N13/N22及整体仍开放，必选16/24不变，两冻结文件和旧性能FAIL保留。

## 2026-11-11 首个LogSubmit成本归属离线准备

- 正式计时Release构建035816_c3c7d2通过，156项来源匹配，完整ELF仍等于6DA；仅build.rs/RPC测试cfg来源不同，不新增原生行为。共享HIL 040854-159e4b的42项通过，无设备动作。
- 按ARM映射核对send_inner 1272 B/自身软件帧88 B，LogSubmit调用/返回0800E25E/0800E262、QueueSend08010404/08010408；具体Result为8 B。没有把静态槽数当周期或认定瓶颈。
- 合成三点分区最终13项通过，覆盖完整现场/私有范围/原生结果/寄存器/同一owner/计数回绕。首轮3个错误来自End的44 B帧只保证4 B对齐，纠正后调用边界仍需8 B；合并全局符号首拒及原源/日志均保留。
- 本批未运行QEMU、烧录、复位或读取板卡，未取得实际周期分区，三站点事务/HIL未就绪。N13/N22保持开放，16/24不变，旧性能FAIL保留。证据runs/mpu-svc-channel-body/20261111-v1。

## 2026-11-11 N13逐任务采样表实机

- 新采样观察19项离线控制及原看门狗HIL19项控制通过，原测试仅重绑当前同43E的正式回执，不改断言；设备前核对156编译来源、当前H690的200项输入和既有普通内存/栈余量依据。
- 正式F411批次20261111-034301-28d6a2通过：175份原始非停核回执，126份表一致、49份变化未接受；预热后53份一致记录覆盖10031 tick。五任务实际相邻完成轮2750-2770 tick，各观察3或4个相邻间隔，未跨未见完成轮；最大年龄2740 tick，Idle仅见cursor0，其余角色有部分游标推进。
- 唯一software启动、5组健康和3组预热后采样通过；前后全部Flash各123624 B匹配，观察器受控终止且实际退出，串口正常关闭。无复位五命令034401_9fe516通过，普通43E运行；本批没有烧录、任务写入、失活或新固件构建。
- 原始回执/串口/Flash/暖运行独立重放一致，6损坏副本拒绝；逻辑轮次不算物理微秒。N13完整服务时延和N22仍开放，必选16/24不变。证据runs/mpu-n13-sampling-hil-preparation/20261111-v1，旧失败/冻结Goal/原性能FAIL保留。

## 2026-11-11 N13扫描轮转与采样年龄

- 新两项回归连接真实health worker与Sample：100次调用/13周期冷缓存轮、每次最多32字/每周期最多256字、tick回绕、游标经过后变化的后续发现及低水位不回升。首轮032022-b366f8因新断言漏算周期报告两次心跳失败，原源/日志保留；纠正记账后032109-c69747完整Rust690/栈审计80通过。
- 从原一小时串口重新配对730组健康/采样：报告间隔5001-5026逻辑ms，完成轮聚合最大年龄1750-2505逻辑ms，known5且unknown/stale/log_drop均0。8个损坏副本拒绝，接受前9条记录另列；不是新实机或SI时延。
- 普通双ELF/各156源保持；DWARF绑定196 B采样表（Release20005CBC/Debug20005DF4），旧Debug背压读回不包含该表。未取得逐任务真实完成轮时间，不由聚合年龄补推cursor/passes。
- 只有host_tests/tests/health_worker.rs一个宿主输入变化；N12旧源和Root日志用本批before关联。新固件构建/QEMU/设备动作均0，N13/N16/N22继续开放，必选仍16/24。证据runs/mpu-n13-sampling-review/20261111-v1。

## 2026-11-11 N12任务日志签收

- 当前H688/审计80及200来源复用，直接核对33个已有成功测试体（含1个可选Bridge格式测试）；普通B50/43E和各156来源保持。没有新构建或业务宿主执行。
- 正式纯检查器重放12份既有CPU输出（6压力/6普通），36个损坏进度副本及6个普通冒充压力均拒绝。每profile原输出压力512 epoch/12288完整记录、最大连续可靠8，四worker四格逐窗进度原样复用，无新CPU。
- 复核原F411 CTS诊断8/8、丢弃增4/可靠丢弃0及恢复72命令/11组周期健康；hold无新输入的边界保持。N11/N09/压力/CTS四父清单1007/526/4826/6701项均核对，无未解版本；不将旧源清单冒称当前一致。
- 本批标记名误写和历史版本关联拒绝连同原脚本/日志保留，纠正后审查通过；没有设备查询或实机重跑。N12签收，必选16/24（66.67%），N03/N13/N15/N16/N21/N22/N24/N25仍开放，旧性能FAIL与冻结Goal不变。证据runs/mpu-n12-log-acceptance/20261111-v1。

## 2026-11-11 N11 UART服务复核

- 当前H688/栈审计80及200项来源复用，直接核对66个UART/等待/RX流及授权测试名的成功记录；没有新宿主执行。普通B50/43E及各156来源与原镜像一致。
- 当前正式纯检查器重放旧Q双profile各15份UART/回绕/多等待者/正常I/O回执，共30份，90个缺失/重复/伪进度副本拒绝；保留208清单中九处实际差异，UART/驱动/等待及相关夹具源未变，不计新CPU。
- 复核N05/N07/N08签收输入，N08的7007项清单及十二格原物理镜像、RAM/串口/Flash关联仍有效；普通实际组帧和CTS背压/恢复按原范围复用。确定性UART错误来自H/Q，不称F逐位硬件错误注入或微秒验收。
- N11条款通过，关闭15/24（62.5%）；新构建/CPU/设备动作均0，板态仍取上一批普通43E恢复记录。冻结文件、性能FAIL与其他未完成项保持。证据runs/mpu-n11-uart-acceptance/20261111-v1。

## 2026-11-11 N10 RPC实机三阶段记录与签收

- 离线入口最终19项通过，当前结果rpc-probe-hil-tests/20261111-022238-9369d9；RAM/串口替身明确为模型。首轮测试替身错误及尺寸修正前版本、实际原始结果均保留。
- 第一轮F411 022008-38dbd4返回MPU_PROBE_RESULT 0，采集器错误要求table_bytes252而实际内部248，未读取RAM。修正为DWARF内层尺寸后纯重放通过，原HIL仍FAIL；普通恢复全Flash和五命令完成。
- 补采022423-85b4d9正式HIL通过：请求提交/分派17，服务器私有执行17，回复发送/消费7，私有主包ID19/17和第二客户端ID6/peer。两份非停机RAM快照一致，序号19、陈旧拒绝26、21=9+11+1完成守恒，pending0/副本清空、切换50，与串口一致。
- 两轮CD25的130680 B及普通43E的123624 B Flash分别完整核对；补采后新epoch五命令通过，板上普通APP已恢复。没有新固件构建、QEMU或长稳；不是物理微秒验收。
- 复核前序501项输入、当前H688/审计80及ID边界、专项资源与本次F，854项消费输入和7项外部工具另存。N10必选条款接受，关闭14/24（58.33%），N03/N22及整体仍开放；冻结哈希和旧FAIL保持。证据runs/mpu-n10-rpc-hil/20261111-v1。

## 2026-11-11 CD25原生RPC栈预算

- 精确CD25/role4 variant8的156编译来源、ELF/map和130680 B Flash布局核对；内核可写段28796 B。普通43E/B50完整ELF未变，没有构建、QEMU、设备查询、烧录或复位。
- 完整MSP软件6512 B加十组扩展帧/填充1080 B，总7592/8192 B，剩600 B；五保护PSP为500/644/348/268/268 B，可信Idle保守284/512 B。190个相关普通函数无未解释路径；不称物理水位或任意可信回调上界。
- 19项原生正向/内存变异检查最终通过。从原始图重新执行具体表/格式化/初始化/完整SVC/RPC/异常合成，各阶段及最终图一致；359项实际读取输入哈希单列。
- 首轮控制1失败2错误、旧boot帧/Idle源假设及compose模块碰撞等分析错误连同原脚本/日志保留，见本批ATTEMPTS.md；未放宽容量或断言。新CPU/宿主业务测试/物理执行均0，不把离线检查累加为前批H/Q结果。
- RPC专项资源子项接受；正式物理采集与三阶段观察仍待接入，N03总账/N10/N22/整体未关闭，必选13/24（54.17%）。证据runs/mpu-n10-rpc-native/20261111-v1，技术记录MPU_RPC_NATIVE_RESOURCE_2026-11-11.md。

## 2026-11-11 RPC末值与耗尽CPU补验

- 完整宿主005715-9d537a为688次Rust、栈审计80/200当前来源通过；新增Busy优先及跨服务/客户端全局耗尽两个测试。Q首次005856-f4ddea在编译期因ipsr模块不存在拒绝，零CPU；其源码/错误保留。
- Q Debug010104-d547ec、Release010230-aa6a47各四组五CPU/218来源通过：新ID用例各1，RPC/普通ABI/参考正常与pending控制各4。MAX=4294967295完整提交/执行/消费；Busy与三次Capacity、四阶段ID一致、队列/邮箱/调用/等待0及副本清零；均tick1/切换5。不是默认43组全量重跑。
- 最终输出检查010408-b4f710为78项（4正向/74拒绝），包含实际两份CPU的缺失/重复/伪进度副本。初版泛型List发布失败与派生来源数/保存函数错误另存，不累计为CPU或固件失败，不覆盖原日志。
- 三次F411正式构建：RPC010411-92db4f、普通Release010550-a5b5fd、普通Debug010728-539a16，各156来源匹配；完整ELF分别等于原CD25/43E/B50，未含测试seed或标记。本批无设备查询、烧录、复位或实机实验。
- CPU_ID_boundary接受，471输入另存runs/mpu-rpc-id-boundary/20261111-v1。RPC专项MSP/PSP、F411背压/迟到与阶段观察仍开放，N10/性能/整体不签；必选13/24（54.17%），冻结哈希及旧FAIL不变。

## 2026-11-11 N10当前RPC证据与原生构建

- H686/审计80及200来源复用，直接定位31项RPC/RX/ABI/副作用与串行化测试。当前正式纯检查器重放双profile各20份RPC相关原CPU输出，合计40份/120内存损坏拒绝；六处历史夹具差异依N05逐项版本审查，不称整个旧清单当前一致。
- 一次正式mpu-probe/rpc Release构建CD25A943...，156来源匹配；role4/variant8、Flash载荷130680 B、内核可写段28796 B核对。没有执行固件或查询/烧录/复位设备，MSP/PSP及物理准入不签。
- 明确宿主ID耗尽已有、所查CPU路径缺末值SVC回执；既有普通/core物理样本不代替RPC迟到/两客户端背压专项。N10未关闭，13/24（54.17%）保持；新证据501输入归runs/mpu-n10-rpc-review/20261111-v1，冻结哈希和旧FAIL不变。

## 2026-11-11 N09复制消息条款复核

- 复核当前宿主686次Rust/审计80及200项来源，直接定位12消息池、3邮箱隔离及RX整命令队满测试；普通Debug/Release和core各156编译来源及完整ELF一致。旧typed账绑定各自map；首次错误map同一性断言的拒绝记录保留，不算固件FAIL。
- 双profile各三份core/output/RX原始输出新检查，18份内存损坏副本拒绝；各12份queue-wrap沿N07当前纯检查器重放复用，共30份原CPU回执。N05的26现场/ABI回执及1056原输出调用保持原范围，不累加为新执行。
- 当前633D专用core最终串口0及144160 B完整Flash重对照；原guard采集器FAIL不改写。普通参考双profile16组帧场景从原日志重数，原完整Flash123624/354840 B匹配；CTS v3实际诊断8/8及drop+4、可靠drop0/恢复沿原件绑定，hold期间无请求的边界保持。
- N09六条交付/验收对照接受，526项消费输入另存；本批CPU/构建/设备动作均0。冻结Goal及旧性能FAIL保持，关闭13/24（54.17%）；N03完整资源、N10/N22和整体仍开放。证据runs/mpu-n09-message-acceptance/20261111-v1。

## 2026-11-11 N08当前UART镜像与截止证据复核

- 十二个有效Release UART正式构建各163当前来源，完整ELF均与11月3日原生保存前校验实机镜像相同；首个错误StackAuditPython参数在Cargo前拒绝的原命令/日志保留，不计CPU或有效构建。
- 当前检查器重放原十二格D-1/D/D+1：36份RAM、12套完整Flash、串口载荷与单次输入归属一致；96份内存损坏副本拒绝，原6 B RX/6148 B TX及10秒稳定要求保留。没有新设备查询、串口、烧录/复位或QEMU。
- H686/80及N07的88份CPU回执按实际来源复用；另外定位八个原宿主测试。调度两profile各25来源当前匹配，原13+1、六主动唤醒、十二可信同步分别核对；旧宽松语义不改为严格等待。
- N08四条交付/验收及第7节十条时间线接受，7007输入绑定另存。H/Q的u32实际CPU回绕与F的真实UART tick边界分列，不称物理u32回绕或微秒精度；N03/N22及整体继续开放，关闭率12/24。证据runs/mpu-n08-deadline-acceptance/20261110-v1，冻结哈希与旧FAIL保持。

## 2026-11-10 N07现有等待证据复核

- 当前H686/审计80按200项来源复用；核对17个直接等待测试及内部序号耗尽测试，均属于原执行结果。保护记录/私有元数据/登记和交付顺序按当前源码复核，没有新生产改动。
- 既有真实MPU Q Debug044342-7951f6/Release045549-5a6ed8各44份等待相关回执与原始日志/完整ELF/退出码匹配；使用当前正式纯检查器全部重放，264份缺失/重复/伪进度内存副本拒绝。六处既有夹具/入口差异沿N05版本审查，不新增CPU或扩大旧清单适用范围。
- 复用上一批633D实机的10000阻塞握手、10024=10016+7+1完成守恒、六IRQ/六重复/五旧完成拒绝；不将原采集器FAIL改写或虚构物理取消。N05支持输出现场按有效输入复用；本批无构建、QEMU、设备查询/串口/烧录/复位。
- N07四条交付/验收对照通过，独立记录733项输入；N08/设备整体/N22及Goal继续开放。两冻结哈希不变，原性能FAIL保持。证据runs/mpu-n07-wait-acceptance/20261110-v1。

## 2026-11-10 core资源、一次实机与N05独立签收

- 固定633D原生资源合成为MSP7744/8192 B；保存前校验56+24 B，切换8+192 B，五PSP2152/428/292/624/276 B。13项内存副本分析控制通过；没有新构建或QEMU，前期未知扫描及检查器拒绝保留。
- 正式HIL231942-032aa0执行一次F411：唯一端点、core144160 B全Flash、受检复位及1283 B原始串口取得，固件唯一MPU_PROBE_RESULT 0。采集器错误比较guard前后栈大小，原正式结果FAIL保持；普通43E恢复123624 B全Flash及232054_b56563新epoch五命令通过，所属进程结束。
- 纠正后的入口232429-37edb6为13项通过，含16种串口损坏副本；独立重放原token/PID/停止、复位、两套Flash及恢复一致，另8损坏副本拒绝。没有再次接板、烧录、复位或CPU执行。
- 原N05消费清单469项当前匹配，复用H686/80、双profile26份CPU回执与1056原输出调用；相同普通ELF的16格组帧结果保留。新acceptance.json独立签收N05，原HIL FAIL不改写；N22/性能及整体仍开放，两冻结哈希不变。证据runs/mpu-n05-core-msp/20261110-v1和runs/mpu-n05-core-replay/20261110-v1。

## 2026-11-10 core离线准备与设备前拒绝

- 既有Release core正式213709_ec5a0e构建成功，156当前来源；完整ELF633D9671...，Flash144160 B，布局未越入arena/MSP。244个唯一非零长度函数的通用扫描保持未闭合，不当作资源通过；原302是含零长度/别名的符号数量，封存计数纠正前版本保留。
- 精确OUTLINED尾跳及不返回目标补充后，五PSP包络为2152/428/292/624/276 B，均在原guard后容量内；原MOV假设拒绝及扫描保留。完整MSP尚未闭合，不沿用普通43E的绝对值。
- 最终新工具215549-6016cf为12项通过，包含15种串口损坏、资源边界/输入、所有权与四种正式冲突拒绝。首轮214940的参数冲突错误与中间11项通过保留，不累计；合成串口/资源不是CPU或实机。
- 正式新入口215645-79dcde实际在MSP审查缺失处拒绝，设备访问false、板态untouched；无探针查询、串口、烧录、复位、QEMU或长稳。证据runs/mpu-n05-core-hil/20261110-v1；N05实机、MSP及物理性能保持开放，冻结文件不变。

## 2026-11-10 N05现有H/Q缓冲区回执复核

- 当前完整宿主686项/原栈审计80项按200项实际来源复用，并定位14个直接边界/编码测试名；普通双ELF及各156源匹配，没有新构建或CPU运行。
- 双profile各13份既有normal-abi/snapshot-context/data-context/data-errors回执重放通过，原始stdout/stderr、完整ELF、退出/超时匹配；输出现场共1056次原调用，11种输出操作及基本/扩展/填充四布局逐项关联。78份内存损坏副本全部拒绝，不计CPU。
- 原清单6个夹具/选择路径变化另存，未把旧全清单称为当前；health_io按具体函数限定cfg差异。初次过宽属性替换及其日志/脚本保留，未修改CPU样本换绿。
- 原普通组帧最大行可复用，但不替代非法指针服务返回；10月23日core源码不同，拒绝直接转签。当前默认core的完整读回与资源准入先明确，未进行设备查询、烧录或复位。证据runs/mpu-n05-buffer-review/20261110-v1，N05整项、物理性能和Goal保持开放。

## 2026-11-10 N06可信入口与调用来源通过

- 四份原上下文选择正式重建，各169当前来源；混合FP双profile、扩展IRQ Debug完整ELF等于原实机，irq-policy Release等于既有N18别名，与最初物理镜像的全部加载字节/几何、CFI及绑定一致。旧哈希不改写。
- 重放四份原串口、三次RAM和Flash一致；真实扩展IRQ为259次嵌套/518次来源拒绝，混合双profile各64轮完整银行，策略项18准备/2晚期拒绝单列。没有新实机/H/Q运行或小时重跑，既有54次相关Q与686/80 H按实际生产输入复用。
- 普通双ELF的原生启动检查通过，确认PSP路径不经MSP重置、启动校验先于MSR MSP；这是静态检查，不计CPU执行。首次完整ELF过严比较、IrqMutex路径错误和IRQ选择纠正均保留，没有为审查纠正重跑CPU。
- N06独立签收于runs/mpu-n06-acceptance/20261110-v1；不签全部K05/K06、N05缓冲区或物理性能。四构建已结束，普通候选/冻结文件不变，无设备动作，旧性能FAIL保持。

## 2026-11-10 N04静态句柄与逐任务授权通过

- 复用上一批686/80宿主、四角色80拒绝及双profile既有kernel/normal-abi/health实际输入，逐条核对冻结N04；本批不新增H/Q或硬件执行。
- 四个原peer-read/disabled选择正式重建成功，各168当前来源；完整ELF、全部Flash与观察绑定均等于原四份F411样本。重新解码原串口、三次RAM及Flash文本一致，稳定跨度均大于10.981秒，没有重跑物理矩阵或小时样本。
- 原生四段前置检查的四个调用/返回比较均支配实际LDR故障点；52个纯分析反例拒绝，不计CPU。由真实故障PC和机器码推导权限检查已通过，不伪造逐次SVC回执。旧五个工具/选择来源均有精确保留版本。
- N04签收另存runs/mpu-n04-acceptance/20261110-v1/acceptance.json；冻结复选框不改，不签全部K03/N13/N22或整体。构建参数、IT初始拒绝和Debug tick审查拒绝均保留，四构建进程结束；无设备动作，普通候选和原性能FAIL不变。

## 2026-11-10 四角色授权拒绝及正常恢复

- 最终完整宿主200314-4bb864为686项、原栈审计80项通过；新增1个实际授权计划测试体覆盖840身份分配。首轮195611保留，补登Case输入后重跑，不累计两轮。输出检查器195920-b3f29c为86项，正式CLI八种错误组合在Cargo/WSL前拒绝。
- 新ReferenceAuthorization Debug195922-b82663、Release200001-b73a99各正常/pending两次CPU通过，共80个正确拒绝、16个原HeartbeatOwn成功；帧/观测状态保持，500逻辑tick后心跳及sleep/block推进。是可信请求寄存器注入，不称新增用户指令或F411/微秒验收。
- 默认参考Debug200105-e31bc9、Release200148-171859各两次CPU通过，无插桩回执。首轮195655-7ecff2已有20拒绝及四原请求正确，错误恢复断言要求空闲TX增加sleep导致FAIL；原源/ELF/日志保留，后继只纠正测试为真实让出事件，没有改TX或调度。
- 三候选各156源/完整ELF及冻结哈希复核；无生产或设备动作、全故障/小时重跑。汇总旧总数和CFI存在假设的拒绝保留；默认函数字节/地址/尺寸相同，PT_LOAD不同不冒充同ELF。证据runs/mpu-reference-authorization/20261110-v1；N04整项、K11.5/N22及整体保持开放。

## 2026-11-10 首个完整F411返回尾段配对

- 前置185项当前消费输入及15/14/13/42/19回执逐项匹配，复用未变离线结果。正式HIL191538-64f939一次通过：原B6/A1A两站点、Handler CONTROL1、实际优先级16/240/240/32/0、两次DWT暂停稳定及44 B撤销全部成立；单次首冷HeartbeatOwn/Returned提交并释放owner。
- 实际首/末DWT125002/125221，墙钟后尾段219活动周期；End CYCCNT见证124989至首断点13周期，至BX前232周期。同一样本CPU处理记录2553周期，Start CYCCNT至BX前2785；名义记录31 us不当绝对精度或完整SVC时延。本次不补造入口/BX/退栈或其它操作的上界。
- 独立原始配对、131828 B测量Flash/123624 B普通Flash及恢复重放一致；8损坏副本检查拒绝，不计CPU。正式普通43E恢复及新epoch五命令191633_c9abd0通过，最后普通APP运行，全部所属进程退出，未知进程树false。
- 无新固件构建、QEMU、八格或小时重跑；两个原采集器FAIL保留。首冷路径不转签旧LogSubmit/QueueSend近100 us样本，未将数据手册非焊接25摄氏度精度冒充本板误差。证据runs/mpu-svc-tail-native/20261110-v1；物理换算/完整边界成本、旧性能FAIL与N22仍开放，冻结文件不变。

## 2026-11-10 Handler实时CONTROL实机回执与纠正

- 本批前复核185项实际测试输入，原15/14/13/42/19均匹配；未重跑完整H/Q、八格或长稳。新独立HIL为185245-9bca5e：端点、6DA完整131828 B Flash及预定SVC首站点通过，取得12寄存器；实际CONTROL=1而采集器要求3，本批按首错停止，未采第二端或DWT周期。
- 原生MSP2001FFD4/PSP20019F08/LRFFFFFFFD/xPSR6100000B、三掩码0；官方PM0214与实际6DA PendSV的MRS/ORR #2证明应区分Handler读值1与保存上下文3。独立复核12项真实寄存器前缀条件通过，没有构造Window、SvcBank或第二端现场。原物理FAIL及当时输入保留。
- 调试清理和全部自有进程终止通过；正式普通43E恢复123624 B全Flash、新epoch五命令185341_3e59e9通过。最后普通APP运行，本轮不重试纠正后的采集器。
- 纠正后现场15项190136-bd1747、事务14项190152-d5a1fa、HIL13项190331-2d83ef通过；26写点失败控制/六个无接口Jim进程为主机模型，不计CPU。共享42/恢复19按未变消费输入复用。审查器首次遗漏MCLASS的拒绝说明与原源保留，修正后按M-profile解码取得真实指令。
- 证据runs/mpu-svc-tail-followup/20261110-v1；官方PDF/回执重放/现有条件预审及封存已分列。仍缺完整尾段配对和物理总误差/端点成本，旧性能FAIL、N22及冻结Goal保持。

## 2026-11-10 SVC事务首轮实机拒绝与离线纠正

- 首轮真实F411为mpu-svc-tail-hil/20261110-183912-c101bf：唯一端点、软件狗选项及6DA全部131828 B Flash通过；实际命中SVC的080189B6，xPSR6100000B/MSP2001FFD4，因采集器错误的20010000..20012000范围拒绝。无两端配对或周期结果，原FAIL及当时来源保留，不重试实机。
- 独占调试清理及原进程终止通过；正式普通43E恢复123624 B全Flash一致，新epoch五命令184010_ed1f81通过。最后普通APP运行，未知进程树false。未重做八格/小时或新QEMU；恢复不改判测量失败。
- 实际ELF及链接脚本证明MSP为2001E000..20020000，复位栈顶与运行区上界相同；纠正先前口径并绑定符号。最终现场15项184250-596a60、事务14项184410-9eaa89、HIL13项184458-ee0b74通过，含13写点前后26失败控制及六个无接口Jim进程。共享42项183414-77628a和参考恢复19项183802-1b09c3按当前消费输入复核保留；合成540周期不计实测。
- 初始Tcl赋值遗漏、测试参数重名及未到达目标分支的测试初始化失败均保留当时输入与日志；中间套件不累计。证据runs/mpu-svc-tail-transaction/20261110-v1，说明MPU_SVC_TAIL_OBSERVATION_2026-11-10.md。物理总误差、端点外成本、旧性能FAIL及N22保持，冻结文件不变。

## 2026-11-10 返回尾段准备及余量敏感性

- 最终svc-tail-tests/20261110-174035-3b33bd为15项离线通过；实际6DA可执行边界、44 B保存/撤销及DWARF核对，29操作/三结果合成配对及错误状态拒绝通过。173603中间结果保留不累计；未运行CPU，540周期是合成数据，不作实际尾段或WCET。
- 原始内部参考两记录及旧LogSubmit wall99/cycles8297/upper100见证用于条件敏感性，5项有理数控制通过。零总误差/漂移且允许跨样本应用的假设下仅余约1.4433 us；0.1%/1%/2%假设余量为1.3446/0.4478/-0.5681 us，均不是本板误差结论，也不改判旧性能。
- 当前参考源码SVC0x10、IRQ38为0、IRQ6为0x20，后续现场需核对；不假定SVC不可抢占或扣IRQ时间。本批无构建、QEMU、设备枚举/连接、串口、烧录、复位或旧实机重跑。两冻结文件保持，证据runs/mpu-svc-tail-offline/20261110-v1；硬件事务/正式入口、真实周期及N22未验收。

## 2026-11-10 内部参考首轮实机及普通恢复

- 专用资源提取Reset/main2432 B、故障处理器8 B且无可达缺口；诊断无NVIC/SysTick配置下加两层108 B现场及处理器，共2664 B，顶部8 KiB无其他对象。该固定ELF准入不签正常RTOS完整资源/动态峰值。
- 最终HIL离线164950-0599e9为19项、原四用例165302-199f6f为24项、共享后端165121-823f29为42项、解码165436-236760为16项通过。最初16项/24项保留不累计；五个noinit Jim进程无接口/无设备，仅解释器控制。28项Rust按未变实际输入复用；另三旧用例只构建，不重跑旧实机/故障矩阵/QEMU/小时。
- 正式首轮165514-b530e1通过唯一端点、选项、未占用debug及复位向量/参考13444 B全部Flash。两次稳定原始发布、16捕获/15间隔39632 tick、3720参考周期及40067周期窗口通过；主/恢复错误0，所有RCC还原，HSI源不变。
- 普通43E恢复123624 B全Flash相同；165550_7263e7新epoch启动横幅及五命令通过。最后普通43E Release运行，全部自有进程退出，无自动重试或新增实机故障注入。原性能FAIL保留；一次诊断频率比不转签历史6DA性能，完整参考/量化/漂移界和N22仍未关闭。
- 两原始记录及两套Flash转录重放一致，频率比4954/465；85.2301 MHz/1.014644 MHz仅为“参考恰8 MHz”的条件换算，不是已接受绝对频率。证据runs/mpu-reference-capture-hil/20261110-v1，冻结文件与阈值保持。

## 2026-11-10 专用参考用例及独立解码验证

- 最终TimingReference 161738-e1d89b为28项Rust检查通过（4身份/17契约/7结果包）；正式参考Release 161747_027d71构建通过，独立解码161800-bae267为16项通过，实际消费Rust生成的合成二进制及当前ELF/DWARF。旧27项两次结果、初次16项解码与修正前源码保留；不当作CPU/实机样本或累计数量。
- 正式重建普通Release 161138_4f845f、Debug 161330_fc4309、计时Release 161501_1e8ac0，完整ELF分别仍为43E/B50/6DA且与旧文件逐字节相同。三个新156项清单相对旧清单只变构建选择器、PS身份、Rust身份；明确以新回执/别名表关联，不宣称旧清单当前匹配。原WFI 161808_13188e正文及全部8032 B加载字节/几何不变。
- 旧TimingProbe离线准入拒绝variant5通过，新检查器拒绝旧WFI/普通APP。新HIL读出/准入/清理及专用资源边界仍未接入；本批无设备枚举/连接、串口、烧录、复位、CPU/QEMU执行，也未重跑旧故障或长稳。
- 证据runs/mpu-reference-capture-fixture/20261110-v1；前后源码、原包/日志、ELF/map与新旧来源回执保留。未修改两份冻结Goal、计时端点或100/100/20000 us阈值，物理时基/性能和整体Goal仍未验收。

## 2026-11-10 参考捕获组件离线验证

- 正式TimingReference最终20261110-155105-c18311为17项通过，覆盖原有时钟占用/上下文/配置拒绝、捕获宽度/缺失/重复/过捕获、整个窗口的回绕界、DWT/TIM2读括号及恢复字段所有权；最初16项中间结果154804-a39928保留，不累计。寄存器事务未执行，不能据此签收实际恢复或精度。
- 正式WFI Release最终构建20261110_155425_d04621通过ARM类型检查；全部8032 B文件支撑的PT_LOAD、地址/权限/内存几何与10月28日原WFI相同，无新采集函数链接，原四case正文未改。两次中间构建154814/155114保留；未将这些构建计作CPU执行或参考测量固件。
- 新审查首轮因旧封存JSON字段名误读KeyError失败，转录记录保留；修正新审查器后核对普通Debug/Release/计时Release各156源与ELF/map、冻结文件及前一批文档快照一致。旧封存不改写，未重跑原660/80、QEMU、八格或长稳。
- 证据runs/mpu-reference-capture-component/20261110-v1。无设备枚举/连接、串口、烧录或复位；硬件入口、物理采集/误差、性能及整个Goal仍未验收，旧FAIL保留。

## 2026-11-10 独立参考资料与条件区间核查

- ST官方BOM中F411 C03/C04实际X1行均为HongKongCrystal 9SL8000012AFXHF0-SJ28、8 MHz/12 pF/20 ppm/Fitted；X2为ABS25-32.768KHZ-6-T/Fitted，X3未装。按结构化ZIP/XML提取，不当成本板子版或完整总误差认证。
- 原UM/DS/C04三PDF与10月28日归档字节相同，属于重复取回、不是新增实验；新BOM及RM原件、URL/时间/哈希保留。没有采用第三方相近后缀补误差界；用户印字8.0000CECIGL仍仅作实装频率线索。
- 条件捕获算术8项控制通过，覆盖16位回绕/歧义、缺事件/过捕获、类型/宽度/截止及未知误差拒绝；假定2604 tick/e2/20 ppm的例子明确非实测，不当作8个内核测试。既有timing_error_budget未改；未重跑H/Q/F或构建、连接、串口、烧录、复位。
- 新候选路径为TIM11内部捕获独立HSE参考；当前HSI派生PLL兼容、实装器件/路由/完整误差及实际捕获仍未认证，正式模式未接入。旧43E板态未查询，硬件入口保持未就绪，不签物理时基/性能或整体；冻结Goal不变，证据runs/mpu-board-clock-reference/20261110-v1。

## 2026-11-10 SVC未包围路径离线核对

- 同一完整6DA/156项当前来源及原指令账匹配；PSP入口至Start墙钟前40个必经槽，End墙钟后至返回140-163槽，End CYCCNT后145-170槽。后两者要求经过真实直方图提交/owner释放，拒绝早退；抽象路径非CPU执行，条件槽/内存/屏障成本未转成微秒。
- 局部分析器6项控制通过，不计新增内核测试。没有构建、QEMU、设备枚举/连接/串口/烧录/复位；前一批普通43E板态本批未重查。大量尾部是探针自身，不直接加到普通业务耗时或据100 us桶断言真实超限。
- 用户提供MB1136 rev C及X1字样8.0000CECIGL，当前源码仍RccConfig::hsi；ST手册MCO固定8 MHz仅作候选参考，不证明实际路由/频率/ppm，未切源或要求改焊桥。物理频率及端点外时间仍未签，旧FAIL/冻结文件不变；证据runs/mpu-svc-boundary-ledger/20261110-v1。

## 2026-11-10 N13两类独立失活实机补验

- 当前非停核观察器144545-c9cc5f为12项、正式HIL144732-dfde23为19项离线通过；旧13项刺激及20项事务按实际未变输入复用，不把中间套件相加。早期主机粗时钟失败、首次脚本加载拒绝和首次硬件拒绝均保留，不以模型冒充硬件。
- 首个正式144254-2d3821已核对端点/完整Flash/初始复位并命中真实RX SVC，但DFSR10不符而在写参数前FAIL；清理恢复回执与原始LF串口保留，没有失活或IWDG结论。后端修正已知DFSR调试粘滞位及原生LF匹配，CFSR/HFSR/生产及原DFSR2要求不改，未自动重放原失败。
- 新独立批次144833-d6c172成员失活、144951-449b52管理者停运均通过：分别25/11份有效失活读、各3份边界读不计有效；其他角色推进、feed停止、真实IWDG、普通四心跳/feed恢复及5条健康/3条warmup采样一致。恢复非停核保守主机跨度11.043933/11.044854秒，不当SI精度。
- 两批前后各123624 B完整Flash一致；无复位五命令144936_d1f15d/145056_0e991b通过，最后普通43E Release运行。首次FAIL仍保留；本批无固件构建/烧录、新Q或原43格/一小时重跑，全部所属进程终止。三次初始软件复位与两次真实IWDG分开记录。
- 证据runs/mpu-watchdog-hil-offline/20261110-v1，技术入口MPU_N13_WATCHDOG_VALIDATION_2026-11-10.md。两普通各156源和冻结文件复核；独立失活功能补齐不等于N13物理时延/精度、完整资源/性能、N22或整体Goal关闭，旧性能FAIL不变。

## 2026-11-10 N13独占事务离线通过

- 当前43E原生TCB/域/心跳/借用DWARF及两个生产SVC站点核对；最终reference-watchdog-transaction-tests/20261110-135342-1e2c5b为20项通过。第二份快照的等值错误类型、元数据/MPU/身份/边界变化、旧授权及外来所有权均拒绝，不把模型快照称CPU现场。
- 26个脚本写点各副作用前/后失败的52负例与1正常对照通过；5个独占停核下的外部清理模型回滚/恢复，resume已发生但链路失联则拒绝旧RAM回写。实际Jim/noinit六子进程两正常/四预期失败通过，无接口或目标配置；仅主机解释器，不是QEMU/F411或硬件看门狗模拟。
- 首轮12项因Jim min表达式不兼容失败，原源/原始输出保留；后继用等价有界分支通过，中间16/18/19不累计。全部所属执行已退出，没有设备枚举、串口、烧录、复位、新构建或ARM CPU运行；旧H/Q/F/一小时/性能FAIL不改。
- 封存入口runs/mpu-watchdog-transaction/20261110-v1；两次封存辅助拒绝分别为CRLF字面比较、外部绝对工具路径被误作项目快照，原脚本/原因保留；后继仍核对同四个noinit/禁用端口指令和全部原字节哈希，未重跑测试。两普通/各156源和冻结文件保持。正式HIL和非停核的失活→IWDG→恢复尚未接入，hardware_entry_ready/watchdog_reset_verified仍false，不关闭N13或整体Goal。

## 2026-11-10 N13两个失活站点离线验证

- 精确普通43E完整ELF、实际生产RX/健康函数、登记PSP和ClockSleep六指令前缀核对通过。计划站点08014680/08001B22，原私有参数20/250 ms仅导出单4字节10000 ms替换；未在板上执行。
- 最终reference-watchdog-tests/20261110-132417-54b9ec为13项通过，覆盖原生布局/边界与合成快照错误类型、权限、参数、现场/调试状态拒绝；初版12项及源码保留，不相加。没有新CPU、构建、枚举、串口、烧录或复位，普通板态未查询。
- 既有Q health-worker的成员陈旧拒绝和F八个故障IWDG复位按原范围复用；独立成员停心跳、健康线程停运的普通实机复位证据未发现，不能转签。正式HIL事务/所有权/双读/清理和非停核采集尚未接入，hardware_entry_ready/watchdog_reset_verified仍false。
- 两份冻结Goal、各156项普通输入及原ELF保持；旧FAIL和八格/43格/一小时结果不改。证据runs/mpu-health-watchdog-preparation/20261110-v1，技术记录MPU_N13_WATCHDOG_VALIDATION_2026-11-10.md；N13/K11.5物理时延与整体仍未关闭。

## 2026-11-10 N15/N16迁移条款与16场景重数

- 两普通完整ELF/各156项来源与既有完整宿主660次Rust执行的输入一致；复核双profile RX/TX/健康/RPC/截止的10次既有CPU结果及对应原始输出/ELF，不计新执行。五项后续Q夹具差异均为显式preflight增量并逐项审查，不宣称旧完整清单全部未变。
- 原实机双profile全部16个组帧场景逐条重数通过：发送尝试/完成、分片前不得业务回复、精确有序回复、line_drop与原3秒期限一致；同批123624/354840 B完整Flash重新与实际ELF一致。保留原无运行身份认证的范围，不把解码串口日志称电气线缆采样。
- N15私有复制/分派和N16私有TX/健康进度迁移条款已有对应证据；队满/gap/迟到RPC/输出仅重试不重复业务、有限等待/8:1公平与既有压力/背压/CTS/一小时各守原范围。完整依赖与N13/K11.5物理时延、N22及最终签收未完成，不新增整项N关闭。
- 本批新CPU/构建/设备操作为0，无生产修改、不重烧或重跑原实验；证据runs/mpu-worker-migration-review/20261110-v1。旧失败、当前候选及冻结文件保留；本次是来源/原始记录复核，不累计为新的宿主或实机测试次数。

## 2026-11-10 当前服务时延与结果类别离线复核

- 当前6DA计时Release完整ELF/156项编译输入及三份保留原始数值快照重放一致，没有新CPU/实机/构建。23/24/25/26/29每类均只含立即返回，StackSample三类名义最大54/54/55 us、HealthRead66/65/66 us，不把TaskDiagnostics49/48/47 us误称采样操作。
- QueueSend正常类1487次全部返回仍达100 us；压力类2119返回/1411阻塞，只能分别使用100 us共享上界，不虚构分结果实测最大值。LogSubmit压力51/正常46次全部返回也达100 us；这些事实不证明某个内部callee是根因，也不把Returned等同日志成功入队。
- 实际SVCall/包装器/起止观察器指令账保存，静态槽数27/7/119/254不作动态周期。结果分类的同聚合/异分支最大值对照通过，只作数学辨识检查，不计新增内核测试；缺样、物理频率界和未包围成本不补零。
- 证据runs/mpu-service-latency-review/20261110-v1，现有计时覆盖记录追加本批结论。旧100/125 us等原始样本、CTS/资源结果和两份Goal不变；K11.5物理时延、N03整项/N22/整体仍未关闭。无设备枚举、串口、烧录、复位、QEMU或长稳执行。

## 2026-11-10 普通内存余量及十份上下文栈审查

- 当前普通Debug B50/Release43E的完整ELF/map、各156项编译输入和实际链接分区核对通过；内核静态28572/28400 B包含4 B paint cookie，Flash354840/123624 B均在原容量内。五角色PSP及22个MSP阶段与既有物理水位交叉一致。
- 普通MSP界7824/4264 B、声明致命/NMI包络8048/4488 B，剩余144/3704 B；三帧过近似8156/4596 B也能容纳。按完整支持成本、固定源/ABI/拓扑和实机不矛盾共同接受当前普通内存包络及保留余量，不以减法或历史低水位单独签收、不允许将差额花在未审查变更上。
- 十份已验收FP/IRQ的保留完整栈块重解码一致，Idle独立依据及IRQ128 B哨兵扣除不变；接受仅对应各专用工作负载，不给普通APP追加FP授权或签任意配置。涂色仍只称观测下界，不是WCET/实测最坏峰值。
- 新CPU/构建/设备操作均0，未重跑宿主/QEMU/八格/长稳；仅本次只读审查与原始重放。结果、范围及封存位于runs/mpu-resource-margin-review/20261110-v1，详见独立资源余量记录。N03整体、K11.5时间预算、N22/物理校准/性能和整体Goal仍未关闭，旧FAIL及冻结文件不改。

## 2026-11-10 CTS实机队满与恢复通过

- 完整宿主20261110-115958-5f0375为660次Rust检查、栈审计80项通过；新增三项容量控制明确30秒不保证队满，50秒正常输出在报告相位/回绕对照下可队满，快照不可用仍可能不满。门控120424-3be3b4为9项、HIL120440-689729为11项、原压力120428-198197为55项通过；未变字段19/事务14项按输入哈希复用。
- 唯一正式F411批次20261110-120721-6e0447核对唯一端点及43E全部123624 B Flash。arm/finish均为Idle Thread PC080140EE，原一致性与所有权检查通过；50秒阶段后slot9 len/high_water均8，新增成功入队16、出队8、允许丢弃4，可靠slot8无丢弃。目标tick差50877，主机门控50431 ms；不是物理微秒验收。
- 总61837 ms观察（含阻塞阶段）完成18批/72条原STAT及11组周期健康/采样，零命令失败、重试或故障；恢复后原3秒回复截止、实际成员新鲜心跳/PID与watchdog feeds推进均通过。阻塞阶段无新命令，不能称为持续60秒输入或所有负载已覆盖。
- 原配置/比较器/freeze恢复后完整Flash再次匹配；正式无复位暖运行20261110_121055_383cf1五命令通过，普通43E Release保留运行。没有烧录、复位或重试，所有所属进程终止、未知进程树false；两次既有CTS失败、八格/小时证据和原性能FAIL不改。
- 原始回执、字节账及正式验证器重放/封存入口为runs/mpu-cts-stimulus-budget/20261110-v1；现有CTS技术记录追加范围。仅补实际有限队满/恢复子项，不新增N关闭，不签完整资源、物理时基、性能或整体Goal。

## 2026-11-10 CTS确定性采集通过、队满刺激未命中

- 新事务14项、HIL编排11项离线通过，包含真实OpenOCD Jim无接口/noinit合成事务；固定字段19项、门控9项和原压力55项按未变消费输入复用，不计作本批重跑。最终离线目录分别为reference-cts-transaction-tests/20261110-113704-018405和reference-cts-hil-tests/20261110-113714-425089。
- 正式实机20261110-114312-a33777在唯一端点和123624 B完整Flash匹配43E后，首批四STAT在743 ms完成；arm/finish均命中Thread PC=080140EE，零掩码/无借用/双读通过。CTS阶段实际运行，首末tick差30540；这是逻辑tick推进，不是校准后的物理微秒验收。
- 诊断slot9由len0/高水位3变为len4/高水位4，发送增加12、接收增加8、丢弃仍0；可靠slot8无丢弃。检查器正确判为FAIL diagnostic full/drop not observed，不能签收满队列，也不能据此断言内核缺陷。
- finish报告原寄存器、比较器/freeze恢复并resume；所属worker/observer/外层均已终止、未知进程树为false。未发布继续压力输入的release门，未完成原60秒负载、后续完整Flash或暖运行验收；不能将恢复回执当作最终健康确认。未烧录、复位或自动重试，首次SysTick FAIL原样保留。
- 封存和重放入口：runs/mpu-cts-idle-boundary/20261110-v1；独立技术记录追加本批结论。下一步仅先核算周期日志产量、TX私有暂存及1024 B下游缓冲预算，再设计足够且有界的刺激，不暗改本次30/45秒配置或回复截止。无新增N关闭，资源、物理时基与性能门槛不变。

## 2026-11-10 CTS正式入口离线通过、首次实机未到达目标

- 固定字段19项、事务10项（含无接口/noinit的实际OpenOCD Jim正常/失败清理）、门控9项、HIL编排11项及原压力55项通过；合成结果不作CPU/F411。早期Jim不兼容、native包装换行拒绝及假串口异常包装失败均保留原源/输出，不累计为当前通过项。
- 正式 `runs/mpu-reference-cts-hil/20261110-105639-8cb264/` 唯一探针/COM6及123624 B完整Flash匹配43E，首批原四STAT按截止完成；首次停核实际为Handler SysTick，xPSR=6100000F、PC=0800021A、MSP=20020000，被Thread边界检查拒绝。PA0/CTSE安装及30秒阶段尚未开始，不是队满PASS或内核故障证据。
- Tcl报告restored-resumed；串口worker/observer及外层进程均终止、未知进程树为false。未烧录、复位、重试CTS或做后续Flash/暖运行验收，最终健康不冒充已确认。旧八格/一小时/性能FAIL及两份冻结Goal保持。
- 原始observer日志定位上述异常模式，实际ELF另确认Idle调用点080140EE及共享__wfi=08018E0C；确定性断点方案仅待实现，不降低原快照条件。证据 `runs/mpu-cts-formal-hil/20261110-v1/`，既有CTS技术记录追加本批范围；无新增N关闭。

## 2026-11-10 CTS状态清除与一致性采集离线回归

- 最终 `runs/reference-cts-tests/20261110-100151-3c6073/` 19项通过：精确ELF/DWARF、部分恢复/所有权、1024种SR状态和3072种后到标志组合，以及本地Tcl固定双读与严格回执拒绝；均合成接口，不是USART仿真或实机证据。中间开发结果保留但不相加。
- 完整RM0383 Rev4/ES0287 Rev6规则与普通43E ELF/map/156项当前来源复核通过；首次审查辅助语法错误及版本保留。无CPU、设备、烧录、复位或长稳；HIL尚未就绪、性能和整体Goal未通过。见 `runs/mpu-cts-register-review/20261110-v1/` 及既有CTS技术记录追加节。

## 2026-11-10 N22 固定channel与CTS所有权模型

- 精确43E Release ELF/DWARF提取通过：channel owner13268 B、16格/stride44 B，slot8/9固定标量及Some/None元数据有依据。合成满队列解码和四字段所有权/部分恢复共33项通过，截断、计数/类型/镜像、token、外来修改及DMA/CTS IRQ冲突均拒绝。
- 未访问设备、串口、寄存器，未运行CPU、构建或长稳；模型不是正式HIL就绪，更不证明物理队满/可靠性/时延。既有计时样本仅复用范围，不改FAIL、端点或门槛；见 `runs/mpu-n22-cts-design/20261110-v1/` 及独立技术记录。

## 2026-11-10 N03 四任务启动事务CPU补验

- 正式ReferencePreflight双profile各2次、默认reference双profile各2次通过，共8次CPU PASS；最终32份拒绝/4份合法提交回执后仍完成原17步协议和待决请求检查。完整宿主657/195项来源、栈审计80、严格输出52及正式工具前拒绝7项通过。
- 首版编译cfg失败无CPU；随后首个CPU在8次正确拒绝后合法提交UsageFault，原帧低于MSP底72 B，原FAIL保留。反汇编证实夹具run驻留1416 B；独立函数缩短生命周期后为112 B，新ELF重新验证，不放宽容量/阈值或将旧FAIL改PASS。
- 两普通ELF/map/各156源、现有PSP/22阶段MSP和致命/NMI包络与历史实机水位交叉核对通过，差额不当作接受余量。未访问F411、未重烧/八格/长稳；N03及性能/整体仍未关闭。详见 `docs/dev/MPU_N03_FOUR_TASK_PREFLIGHT_2026-11-10.md` 和 `runs/mpu-n03-four-task-preflight/20261110-v1/`。

## 2026-11-10 N03 当前Release资源与真实背压通过

- 核对唯一端点/43E完整Flash后，新启动、合法192 B输入和三份原60秒健康压力负载通过：61822/61653/61788 ms、500/500/492条STAT，各12组周期健康/采样，零失败/重试/错误/故障。未烧录、未重复一小时/八格/QEMU/构建，98项工具回归只按未变输入复用。
- 正式普通MSP `083130-7a1ff6` 缓存/原始3096≤4264 B，原8788≤10000 tick关联通过；历史同ELF3096 B结果保留，本次另验显式epoch集成。正式背压 `083429-b907d5` 获得TX请求202 B/ring占864 B/剩余20 tick，双快照一致；TX PSP184≤212 B、MSP水位3096/当时280≤4264 B，IRQ/FPB/freeze/resume及完整来源核对通过。
- 四份完整123624 B Flash、MSP/背压原始转录和三份压力字节账重放通过；全量5843 pin在负载前准备、热路径201项保留，接受前全量复核。最后完整Flash及 `runs/smoke/20261110_083833_bcb051_f411-nucleo` 无复位暖运行通过，所属进程退出、普通Release保持运行。
- 原3601599 ms小时资格保留，不伪造跨复位连续，不放宽截止或签收最坏余量/性能。N03及整体仍未关闭；见 `runs/mpu-n03-release-resource-hil/20261110-v1/` 和独立技术记录。

## 2026-11-10 N03 Release独立资源epoch离线回归

- 新协议 `runs/reference-resource-epoch-tests/20261110-080137-2dfb95` 6项通过，27具名拒绝子场景另计；原资源接口22项、背压正式离线编排 `20261110-081234-f53128` 30项、原生事件/布局 `20261110-081734-fe2e1b` 40项通过，共98项执行、零失败/错误，所属进程均退出。
- 真实历史短负载与原3601599 ms小时资格仅供离线格式/来源复核；隔离变异明确使用已验证父计划缓存，未作为CPU或物理证据。无烧录、复位、串口、新构建、QEMU或长稳执行，原120秒QEMU失败等历史结果不改。
- 两份冻结Goal哈希不变，N03/完整余量/性能仍未关闭。独立结果和封存入口在 `runs/mpu-n03-release-epoch/20261110-v1/`，详见 `docs/dev/MPU_N03_RELEASE_RESOURCE_EPOCH_2026-11-10.md`。

## 2026-11-10 N03 当前Debug真实背压补验通过

- 独立v2先核对端点/现有B50 Debug完整354840 B Flash，再复位/五命令及同epoch最大行资源刺激。普通61717 ms为88批/352条STAT，正式背压61868 ms为87批/348条，均11组健康/采样、零失败/重试/错误/故障，watchdog正常；未重烧Debug、未重做八格或一小时。
- 正式 `20261110-073854-044e25` 取得真实pid3 TxReady：202 B请求/901 B已占/123 B空闲，剩余20 tick，固定双快照一致。TX PSP1584≤1688 B、MSP水位6620/当时2080≤7824 B；全部来源/所有权及IRQ/FPB/freeze/resume核对，原生解码标志不冒充硬件认证或峰值上界。
- 5410项完整pin准备在负载前完成、热路径200项仍检查，arm实际162 ms，原5秒/3秒/10秒/零重试不改；接受前历史全量复核。原首批FAIL保留，30/40离线按未变输入复用，未计新执行。三份Flash、原始寄存器/二进制双快照及两组完整字节账重放通过。
- 已正式恢复普通43E Release，全123624 B Flash和 `runs/smoke/20261110_074327_520bc7_f411-nucleo` 新启动/五命令通过，所属进程均退出。完整余量、Release当前资源补样、时基/性能及N03/整体Goal仍未签；证据 `runs/mpu-n03-debug-resource-hil/20261110-v2/`，报告 `docs/dev/MPU_N03_DEBUG_BACKPRESSURE_PASS_2026-11-10.md`。

## 2026-11-10 N03 当前Debug基线、门控FAIL及离线修复回归

- 当前B50 Debug正式烧录、两次完整354840 B Flash、新启动/五命令与同epoch最大行资源刺激通过；61651 ms正常基线为88批/352条STAT、11组健康/采样、零失败/重试/错误/故障，四心跳和Idle均进步。分步缓存观察不代替峰值签收。
- 正式背压 `20261110-070235-ac50e2` FAIL：5秒arm超时，第二批未发出，无IRQ_CAPTURED或有效CPU双快照。命令至gate文件5545.9635 ms、错误早于gate235.4941 ms仅是主机诊断。清理报告IRQ/FPB/freeze恢复及resume，所属进程退出；首错即停，未再烧录/恢复Release，失败后epoch与健康未知，不判内核保存缺陷。
- 调整主机准备顺序后，正式HIL离线 `071230-19281c` 30项、原生 `071700-032124` 40项通过（后者0跳过），新增虚拟慢历史及来源/计划/清单/命令变化拒绝控制。原25/40条件保留，全部期限不变；修复后未上板，不把原FAIL改PASS。
- 部分基线/原始Flash/字节账及失败记录审查通过；首版清单封套解析拒绝保留。证据 `runs/mpu-n03-debug-resource-hil/20261110-v1/` 与 `runs/mpu-n03-gate-preparation/20261110-v1/`，报告 `docs/dev/MPU_N03_DEBUG_RESOURCE_GATE_2026-11-10.md`；N03/完整余量/性能/整体Goal仍未签收。

## 2026-11-10 N03 资源准入视图与正式离线回归

- 23项原哈希保留来源、双普通完整ELF相等及当前各156编译输入通过；新预算/历史证据视图的实际prepare通过，不再将历史Root路径变化误当作缺失原始文件。5729项发布输入核对，旧预算/时长/tick/reset均未改。
- 正式资源测试22项通过；背压HIL离线 `20261110-064442-990672` 25项通过，含当前双profile实际Backend preflight、Tcl清理和正式入口拒绝。两组0失败/错误，均无设备访问；非新宿主Rust/QEMU/F411结果。
- 已有组帧两样本原始max-192发送/精确回复复核通过，原用时190/222 ms；不存在独立MaxLine请求不等于没有最大行功能覆盖。原runtime_image_attested=false及资源峰值未验证保持，不新增物理PASS或复位epoch结论。
- 证据 `runs/mpu-n03-resource-admission/20261110-v1/`，技术记录 `docs/dev/MPU_N03_RESOURCE_ADMISSION_2026-11-10.md`；N03/完整余量/性能/整体Goal未签收。无新硬件、构建或QEMU，旧失败与冻结Goal保留。

## 2026-11-10 N03 当前静态账与背压离线回归

- 当前普通 B50/43E 双 ELF 的类型/零有效性、静态所有者/map 与原 34 项拒绝控制通过，Flash 354840/123624 B、内核静态 RAM 28572/28400 B；173 项输入固定，未构建或执行新固件。
- 正式 `reference-backpressure-tests/20261110-062526-dc8d73` 40 项通过、0 跳过，含 8 个实际指令变异、132 个现场拒绝控制及当前镜像 Tcl 所有权/清理；PowerShell AST 解析通过，未运行 soak。前次062336脚本版本不同，仅保留原范围，不混作最终当前回执。
- 修改后实际资源准入仍对双候选报历史输入变化；明确核查未绕过拒绝。旧预算23项输入变化、独立最大行/精确背压当前物理样本及复位epoch关联待闭合；N03/运行余量/性能/整体Goal不接受。
- 无新 QEMU/硬件、未重复八格或一小时；根文档旧版本与两次路径编排失败保留。详见 `docs/dev/MPU_N03_CURRENT_RESOURCE_PROGRESS_2026-11-10.md` 及 `runs/mpu-n03-resource-acceptance/20261110-v1/`。

## 2026-11-10 N18 当前上下文与首次FP使用签收

- 五份旧Release上下文镜像因三项夹具来源变化，不直接转签；正式重建pendsv-legal/outside-stack、fp-denied/revoked及irq-policy各一次通过。完整ELF不同，但每份全部Flash加载字节、分配/权限、CFI及完整观察绑定均相同，据此复用旧实机，不重新烧录。
- 当前混合FP/Idle双profile两份、IRQ双profile八份与上述五份，共15份实际样本的原始串口/寄存器/Flash重放通过，十份完整栈及八份Idle补充核对一致；新CPU/硬件执行0。完整宿主656/分析器80及Q双profile各42组174次按未变消费输入复用，未重跑八格或一小时。
- 资源证明全部依赖已核对，历史读取器61504A36的精确保留版本与当前F9366C0A分列；三完整解码/传输函数AST相同。原库存选择拒绝、168/169计数拒绝及未登记历史版本拒绝保留，不改为原样本通过。
- 24,665项审查输入通过，N18及2.11首次FP使用按冻结当前支持策略单项签收；不签lazy模式、通用受保护删除、完整资源/运行余量、物理性能或整体Goal。详见 `docs/dev/MPU_N18_CONTEXT_ACCEPTANCE_2026-11-10.md` 与 `runs/mpu-n18-acceptance/20261110-v1/`。板卡未操作，最后实际恢复记录仍为普通43E00BF4。

## 2026-11-10 N19 NMI 嵌套、完整离线回归及原始实机复核

- 新真实NMI定向Debug `043530-aa72c0`、Release `043733-f8dede` 各一次通过：实际父UsageFault、PRIMASK=1下进入NMI，18字首记录不变/再次claim拒绝、哨兵和tick/feed保持，从专用可信观察器退出，不冒充生产NMI或物理停机。
- 完整宿主 `044306-04fccd` 为656项、既有Python栈审计80项通过；回执检查器 `043459-f652ec` 439项通过。完整QEMU Debug `044342-7951f6`、Release `045549-5a6ed8` 各42组/174次/208来源全通过；显式主机上限300秒，原CPU断言和旧120秒未完成样本不变。
- 复核普通双ELF原生NMI的8 B非返回软件栈及完整故障入口；当前固定参考拓扑的保守MSP为8048/4488 B，不区分阶段的过近似8156/4596 B均在8192 B内；不签完整资源/运行余量或物理性能。
- 同日已完成的修正后43格实机按当前原生来源/实际ELF绑定、原始串口/RAM和完整Flash重新核对通过，复用35停机/8实际IWDG复位，新增设备动作0。最后恢复记录仍为普通43E00BF4的03:49新启动/五命令，不重做八格上下文、一小时或微秒测试。
- 初次PS编排解析失败及tuple/JSON数组比较拒绝原样保留，后继比较不删字段/放宽标量或Flash。新增 `runs/mpu-n19-nmi/20261110-v1/`，13,442项审查输入通过，313来源快照及旧根文档版本保留；N19按冻结当前参考配置条款单项签收，其他N/完整资源/性能及整体Goal仍未关闭。两份冻结文档未改。

## 2026-11-10 普通入口、当前四域矩阵及启动对照

- 原199项入口测试有六个消费输入变化；新正式207项均通过，但首轮外层审查发现两个名称重复而拒绝。保留 `runs/mpu-assembly-acceptance/20261110-v1/` 和正式 `033255-b12c53`，仅改名后新 `033949-2f955a` 为207个唯一标识全过，原199条件保留，两项仅显式改名；无真实设备动作。
- 四任务全有向读写旧Q仅11月1日样本、18项来源变化，未转签。正式当前Debug `035524-f1da43`、Release `035757-9ca427` 各24次新CPU通过，共48格；全部先跑真实四worker基线，原2000 tick注入截止、精确故障/地址/现场断言不变，单进程主机上限300秒。
- 当前StartupProbe normal `034724-ac4e5b`、late-basepri `034821-b4d7f8` 各一次正式F411通过：前者四角色/tick64/切换23，后者reason1/tick0/切换0，原头/初始帧/pending保留；最短非停核跨度10.9177793秒。旧Flash/观察绑定不同，物理复用0；未改Option Bytes或自动重试。
- 恢复普通43E00BF4，完整123624 B Flash回读与 `runs/smoke/20261110_034938_8a2ee9_f411-nucleo` 新启动/五命令通过，所属进程退出。其后仅QEMU，无新硬件动作；不重跑一小时或性能负载。
- 依据当前源码、普通双ELF运行时权限检查、上述新证据及同一普通候选既有运行记录，N17装配与N23配置条款单项签收，N20保持；不接受完整资源/性能、其他N或整体Goal。证据 `runs/mpu-assembly-acceptance/20261110-v2/` 与 `runs/mpu-reference-isolation-refresh/20261110-v1/`，冻结Goal及全部旧FAIL保留。

## 2026-11-10 当前配置身份与 N20 契约签收

- 正式身份入口 `runs/firmware-identity/20261110-031451-750943` 退出0、completed/passed=true；76个schema/拒绝检查及51个实际ELF检查通过。六可信兼容、两普通保护、43故障镜像均复核实际来源/ELF/map，168项合并来源无漂移；无新构建或CPU运行。
- 六项正式构建拒绝新执行通过：四个非F411平台拒绝protected-reference、两个F103拒绝mpu-probe；受限子进程未启动Cargo/设备进程。初次审查脚本JSON数组捕获失败保留，未进入正式测试，修正后另有成功回执。
- N20独立审查复用当前双profile调度原13确定性+1闭环、六主动唤醒及十二可信同步；完整保护Q双profile各42组/173次、当前193来源宿主、同一普通Release一小时30552命令及十二格真实UART恢复。11728项输入/产物核对通过，未重新执行这些CPU/实机实验；N20明确契约范围签收，不代替N07/N08全部服务验收或N22性能。
- 新证据见 `runs/mpu-config-acceptance/20261110-v1/` 和同名技术记录。N23构建/身份子范围通过，正常验收入口拒绝及N17装配签收仍需独立核对。旧120秒不完整QEMU样本、旧调度及性能FAIL保留；本批无探针、串口、烧录或复位，最后已记录恢复镜像仍为普通43E00BF4。两份冻结Goal未修改，不宣布整体完成。

## 2026-11-01 当前八格压栈及无效地址诊断

- 当前八份Release/各168输入及既有观察器五适用方法、两描述方法通过；正式F411四角色各stale-addresses/guard-stack共8次新执行通过，最短非停核稳定10.9849919 PC秒，无自动重试。旧43格不整体转签。
- 恢复普通CFFDF5D4，215320_89149a启动/完整123460 B Flash及215340_cbaf14暖运行各五命令通过；所属进程终态、串口释放。未补签IWDG复位、完整N18/N19、资源或性能。
- 当前Q双profile各207来源、32份既有故障及8份IRQ原始回执复核，H192来源/646执行仅复用；回执检查器326离线检查通过，无新QCPU执行。混合现场3813项封存复核通过。
- 两普通ELF/四域布局确认PendSV写前缺少栈校验的静态候选风险，尚未CPU复现，不与八格成功混算。首审查脚本Host变量冲突离线失败保留，后继通过。详见docs/dev/MPU_N18_ADVERSARIAL_CONTEXT_2026-11-01.md。

## 2026-11-01 可信/受保护混合现场闭环

- 原八变体双profile16构建、Mixed6及原20观察器检查通过；新bank82/控制进度24/ELF8变更拒绝。最终完整QEMU Debug203709-de0b47、Release204628-bab717各42组171 CPU/207来源通过，初版双局部PASS不与之相加。
- F411新混合210637-6644eb：tick768，Trusted64轮/64裸保存/64裸恢复，CONTROL2→6、基本→扩展返回，全8 GPR/33 FP/FPSCR模式保持；三Protected至少127轮，零故障，三非停核RAM稳定10.8830892 PC秒。可信栈水位观察280/2048 B，不签最坏或余量。
- 原八格7次新F、irq-policy按完整Flash/绑定/旧原始验证复用1；真实字节变化不追溯改成复用。全部通过后恢复CFFDF5D4，211033_db1ac8新启动/全123460 B Flash及211052_abcd3a暖运行各五命令通过，所属进程退出。
- 两次原生离线绑定适配拒绝及旧源码保留，无设备失败重放。只补N18混合子项，恶意现场/资源/性能及N整项仍待验收，H646按未变192来源复用。证据docs/dev/MPU_TRUSTED_MIXED_CONTEXT_2026-11-01.md。

## 2026-11-01 现场复用修复离线回归

- 新比较9项通过：八份实际Release绑定双向匹配，旧比较八次假阴性复现；283标量/108结构变更拒绝，后继编排一行替换及原Flash/原始样本/失败停止守卫保持。
- 同一16 ELF执行修复后FP9、策略5、IRQ6共20项通过，无新构建或设备操作。context166、宿主192及Q双profile各205消费输入仍匹配，原H646/Q各171仅复用；原八次F411计数不追溯修改，v2的2504输入封存复核通过。
- 工具修复不关闭N18/完整资源/冻结性能；板仍上一批已恢复的普通CFFDF5D4。证据docs/dev/MPU_CONTEXT_REUSE_FIX_2026-11-01.md与runs/mpu-context-reuse-fix/20261101-v1。

## 2026-11-01 当前八类FP/IRQ现场

- 现行166输入的八类ContextCase双profile16构建及FP9/策略5/IRQ6观察器检查通过；Release八格经正式ContextProbe均通过，三次非停核RAM与串口/完整Flash一致，最短保守跨度10.9158918 PC秒。
- 三FP格验证首次全bank零值/完整模式/真实NOCP及撤权；策略格18+2硬件拒绝；四IRQ格各195嵌套/390Handler拒绝、至少64轮基本/扩展现场恢复及0/4 B填充，原断言未删。
- 八格实际Flash未变，旧比较受tuple/list表示差异误判而触发重验，非功能退化；原执行如实保留，修复另记。全部通过后恢复CFFDF5D4，194035_04e0cf新启动/全Flash及194054_826866暖运行各五命令通过，所属进程退出。N18、完整资源与冻结性能仍未签。证据docs/dev/MPU_CURRENT_CONTEXT_2026-11-01.md。

## 2026-11-01 当前双配置最大输入/恢复与资源

- CFFDF5D4沿用原一小时epoch，192字节合法输入后正式资源负载61884 ms/520 STAT通过，MSP原始两遍/缓存3096 B，条件界4264/容量8192 B，缓存年龄32tick、负载关联3976tick。之后原八项组帧通过，无重跑一小时。
- D9A7E8AF新烧录/全Flash/新启动192字节通过，基线62116 ms/364 STAT及资源负载61639 ms/360 STAT通过；MSP原始两遍/缓存6620 B，界7824/容量8192 B，年龄5tick、关联3771tick。之后八项组帧通过。
- 每完整组帧为12分片写/14业务回复/2预期line_drop，末尾STAT其余错误与告警0；三份60秒负载各12健康/12采样、全部任务进展且无错误/重试。193错误路径在MSP读取后，不能宣称测到该路径峰值。
- 最后恢复普通Release，完整123460 B Flash、192134_205482新启动及192139_ac345b暖运行各五命令通过，所属进程退出。58/55离线按输入复用，不签完整余量/性能/N关闭；冻结文件不变。证据docs/dev/MPU_CURRENT_INPUT_RESOURCE_2026-11-01.md。

## 2026-11-01 当前普通双镜像静态拆账

- 当前Debug/Release实际ELF、map和各156项编译输入核对；Flash加载353848/123460 B，内核静态28572/28400 B。选定owner26400 B，其他owner2144/1985 B，链接填充28/15 B，逐项对应，无重叠或超限。
- 两实际账/34损坏账目拒绝检查通过，首次范围适配KeyError与原脚本保留。宿主646执行/192输入按哈希复用，三项池/邮箱/等待容量测试确实执行，不计新生产测试或Q/F运行。
- 仅接受冻结2.10静态子范围；完整余量、动态/异常/FP、冻结性能及N仍未关闭。无设备操作，冻结文件不变。证据docs/dev/MPU_CURRENT_STATIC_RESOURCE_2026-11-01.md。

## 2026-11-01 当前Release默认背压实机通过

- 复用当前CFFDF5D4整小时证据，在同epoch正式184707-25819e采集；无烧录/复位、IRQ暂停或重试。pid3票据583728，TxReady请求208 B/环占用879 B，剩余20 tick，guard事前基准保持，原帧/等待/PendSV检查通过。
- TX PSP184 B、MSP3096 B/瞬时288 B在212/4264 B条件界内；关联61755 ms、128突发/512完整STAT、12健康/12采样，零错误/重试/诊断丢弃，调试恢复且所属进程退出。
- 184852_d385aa无复位/无烧录暖smoke五命令通过，板仍普通Release。旧FAIL不改，不新增N关闭/完整余量/性能签收。证据runs/mpu-current-release-backpressure/20261101-v1/REPORT.md。

## 2026-11-01 当前Release整小时与关联MSP

- 当前CFFDF5D4的156项编译输入、固定端点及123460 B Flash核对后，173154_485a63独立复位smoke取得一行完整横幅、零隔离行和五命令通过；没有烧录。61,966 ms短负载528 STAT通过后执行独立一小时，期间无调试/复位/重试。
- 整小时3,601,928 ms、7777组四STAT/31108完整回复、155540 B输入逐次配对；729健康/729采样，五角色运行计数均增，feeds435至15011，未记录故障、复位、UART错误/溢出、丢行/命令或失活，诊断丢弃增量0。
- 五角色缓存PSP观测Idle80/命令816/RX304/TX184/健康1000 B在原条件界内。正式183356-9b44c7执行其附加60秒后两遍MSP原始/缓存均3096 B，条件界4264/容量8192 B，缓存年龄8tick、负载关联3836tick；无复位/重涂，debug freeze恢复、CPU resume。
- 最终183539_008082暖运行五命令通过，板仍普通Release，所有所属进程退出。既有H/Q/55项压力按输入复核复用，不计新执行；不签最坏峰值/完整余量/性能或N整项。证据docs/dev/MPU_CURRENT_RELEASE_ENDURANCE_2026-11-01.md与runs/mpu-current-release-endurance/20261101-v1。

## 2026-11-01 当前Debug受控背压实机通过

- 36/55/8项离线按输入哈希复核复用，未重跑；唯一F411端点核对后新Debug启动/353848 B Flash/五命令通过，新基线62096 ms、364 STAT、12健康/12采样通过。
- 正式171830-6c750a捕获pid3票据12036，TxReady请求201 B、环占用899 B、剩余20 tick；事前及两遍停核guard一致，原PendSV/帧/截止满足。TX PSP水位1584 B、MSP6620 B及瞬时2152 B在原1688/7824 B条件界内，非最坏或完整余量。
- 关联负载61853 ms、88突发/352 STAT、11健康/11采样通过，零错误/重试；仅IRQ6暂停后恢复，调试状态恢复且所属进程退出。普通Release CFFDF5D4恢复，172046_d9e50e新启动及172108_f80719暖运行各五命令通过，123460 B Flash匹配。
- 原guard失败不改判；无生产/阈值/冻结Goal变更，不签完整背压/资源/性能或N整项。证据docs/dev/MPU_CURRENT_DEBUG_BACKPRESSURE_2026-11-01.md与runs/mpu-debug-tx-pause-hil/20261101-v2。
- 离线后处理首次提前检查了尚未写出的自身封存链接；异常另存，调整该单一链接的检查顺序后续行，不重做设备采集或负载。

## 2026-11-01 正式TX暂停实机与Guard观察器修正

- 接线33/55/8项离线通过后核对唯一F411端点，当前Debug新启动/353848 B Flash及五命令smoke通过；新基线61693 ms、364 STAT、12健康/12采样通过。
- 正式170417-328479命中0x08022DBC，但旧全零guard断言拒绝两遍0x47554152现场。IRQ仅6位暂停/恢复、事务restored-resumed成立，负载随错误停止，两个所属进程均退出；原FAIL在修改观察器前封存，无重试。
- 已恢复Release CFFDF5D4：170525_9e7bef新启动及170545_2796d6暖运行各五命令通过，123460 B Flash匹配。Guard改用事前两遍基准后36项原生/采集及8项接线回归通过，未重新上板，不记背压/完整余量/性能或N整项通过。记录docs/dev/MPU_DEBUG_TX_PAUSE_HIL_2026-11-01.md。

## 2026-11-01 Debug TX暂停离线回归

- 当前普通双ELF原生/事件/门控及新增TX暂停共32项通过；首轮因预期地址表未登记当前候选出现1 error，原结果和源码保留，不放宽断言。
- 既有默认采集/Tcl清理/拒绝及当前Debug正式preflight定向13项通过、0 skip；两构建各156项生产输入核对一致。仅离线解释与准入，未连接设备、烧录、复位或发串口数据。
- IRQ暂停写入前后、回读/等待/快照失败能恢复所拥有位；恢复失败时拒绝resume。正式串口门控和传输中断外部清理仍待接线，不记Debug背压或N整项关闭。证据见docs/dev/MPU_DEBUG_TX_AVAILABILITY_2026-11-01.md及runs/mpu-tx-pause-offline/20261101-v1。

## 2026-11-01 当前Debug资源准入与实际水位

- 原普通预算缺严格消费者元数据，五项检查中的两个正向拒绝；补已证实定时器稳定标记/原profile假设的新视图后五项通过，未改消费者/旧预算/数值。负向最终版本使用有效候选校验字段拒绝，原失败保留。
- 当前Debug D9A7E8AF基线162616_85bb34完成61770 ms、364完整STAT/12健康/12采样。随后11项离线有一项适配失败：Release模拟4592 B误绑定Debug7824 B界，正确接受却被错误要求拒绝；批次停止，尚未资源采集/背压。独立continuation-v2纠正纯解码profile后11项通过，未重跑基线或修改阈值。
- 正式Debug资源163042-31dc0b追加原62145 ms负载、364STAT/12健康/12采样；两遍原始/缓存MSP均6620 B，条件界7824/容量8192 B，缓存年龄3tick、负载到停核3499tick。五角色PSP最小缓存空闲88/280/128/108/178字，均在对应基本条件界内，非原始PSP峰值证明或完整余量接受。
- 已恢复普通Release CFFDF5D4，163234_7d6789新启动及163255_c231a8无复位暖运行各五命令、123460 B完整Flash回读通过，所属进程退出且调试恢复。无生产/固件、冻结文档或容量/阈值改动；N01/N02关闭不变，N03/N22/背压/性能/整体Goal不新增关闭。证据runs/mpu-current-resource-admission/20261101-v1及独立当前Debug资源报告。

## 2026-11-01 当前K01启动对照与N02单项验收

- 当前release startup-probe normal/late-basepri两镜像与旧样本完整Flash及观察绑定不同；156共同生产输入核对一致，原四项适用离线断言和两个实际ELF正式preflight通过，不计完整20 ELF套件或十种刺激通过。
- 正式F normal160811-f128c3四角色实际启动，tick64/切换23；late-basepri160853-640f7c reason1拒绝、tick0/切换0、未arm，四头和初始帧保持且既有pending保留。完整Flash、精确串口与三次RAM一致，保守10.9412067/10.9440738秒，watchdog禁用/无调试停核。
- 恢复普通Release CFFDF5D4，新启动160935_3e0fe4、完整Flash回读及无复位暖运行160954_d31e5e各五命令通过，所有所属进程已退出。无生产/固件源码、容量/阈值或冻结文档改动。
- 将当前H646、Q双profile171及各24有向格、ARM布局/条件预算、普通F八入口/guard与本批和前批K01/K02逐条关联，N02首版必选四任务范围单项关闭；旧待验报告不回写，不关闭N03/N18/N22/N25或整体Goal。证据runs/mpu-n02-current-startup/20261101-v1及独立N02关闭记录。

## 2026-11-01 当前四角色K02 F411最小矩阵

- 新构建当前release四角色各peer-read/peer-write八份role14镜像，156项共同生产输入与当前普通候选一致。既有适用五项离线用例零失败/错误、八个实际正式preflight通过；不宣称完整九项或启用watchdog/诊断边界通过。
- 正式F八格155636-92212e至160045-551381全部新执行通过，精确串口、完整Flash、三次RAM及CFSR0x82任务/域/别域地址一致，watchdog禁用/不喂、非调试停核且状态在保守10.985至10.987秒保持。前置非特权自有scratch/栈/Flash访问成功；非F全24有向矩阵或全部故障验收。
- 恢复当前普通Release CFFDF5D4，新启动160121_379782及无复位暖运行160140_45caa9各五命令通过，完整Flash回读匹配；所属串口/观察器/父进程退出，板上非故障固件。
- N02逐条复核明确还需K01当前F启动拒绝适用性：旧late-basepri样本image/scheduler源码与当前不同，未证明等价前不冒充当前通过。无生产代码、冻结文件、容量/阈值改动，无新Rust宿主/Q或N关闭；证据runs/mpu-n02-current-peers/20261101-v1与独立条款复核。

## 2026-11-01 Guard 候选 F411 初始化与首次入口

- v2工具离线154241-e6ceec的13项通过；追加seed原始顺序拒绝后154346-c57416的14项零失败/错误，包含真实Tcl种子读回、guard损坏首坏停止及原清理控制。最终14项及固定候选来源守卫用于实机，未将合成目标当硬件权限证明。
- 正式Debug154505-1f46ff/Release154553-ebd14f各四真实入口通过，完整Flash分别353848/123460 B匹配。四私有状态先实写非零哨兵再确认908/276/516/624 B全零；四个32 B guard每镜像均保留0x47554152，CONTROL3、所属PSP、MSP0x20020000和零故障关联齐备。
- 当前普通Release CFFDF5D4新启动154614_40fb4c及无复位暖运行154619_c72c1c各五命令通过、未重复烧录。探针与COM6父设备匹配，所有所属观察/烧录/父批次终止、调试恢复且CPU运行，板上不是故障固件。
- 无生产/固件改动或Rust宿主/Q/兼容重跑；前批1420证据/156当前源核验通过。本批不接受完整余量/性能/长稳/故障矩阵或N整项；证据runs/mpu-guard-first-entry/20261101-v1及独立N02当前实机报告，冻结目标哈希保持。

## 2026-11-01 Guard 候选完整基本 PSP 条件预算

- 四份当前ELF五基本根重新检查：普通/计时Debug均Idle240、RX1672、TX1688、命令3048、健康3712 B；Release均84/332/212/960/1136 B。容量512/2016/2016/4064/4064 B及配对增量限64 B未改，不把条件界差额签成运行余量。
- 本批134次任务栈既有拒绝、12项实际配置正向及46次内存ELF配置拒绝通过；四镜像权限/eager/IRQ和28条Handler链检查通过。上一批MSP40拒绝仅复用，不重复计新执行。
- 生成当前普通/计时条件预算，重绑前批原22阶段MSP结果；静态增量4092/4096 B仍在原4096 B限内。正式metrics离线20261101-153456-f9c812双profile174项零失败/错误，实际新ELF和新预算被严格接受，非设备性能或压力验收。
- 短名/命名空间/无关常量及模块适配失败保留；普通Idle前两控制目录排除，最终idle-v3独立通过。无新H/Q/构建/设备执行或N关闭，板上旧普通Release未重新观察。证据runs/mpu-guard-psp/20261101-v1及独立PSP报告，冻结文件哈希保持。

## 2026-11-01 Guard 候选普通根与生命周期 MSP

- 四个当前ELF的八普通根全部关闭原生检查前沿；每份前七根只检查一次，后续同镜像续算启动。Debug普通/计时启动链6604 B，Release两者3096 B；Release较早检查器的368 B常量不是当前父候选成本，实际事务帧仍856 B，Debug初始化器112 B。
- 原22阶段模型重算后，普通/计时MSP为Debug7824/7824、Release4264/4296 B，容量8192 B及配对阶段限64 B不改，最大增量16/60 B。4正向/40次内存损坏拒绝通过，均为离线原生检查，不计CPU或实机执行。
- 初版旧模板/序言字节序/detail负数格式拒绝原样保留；timing-release-v2因执行中脚本CLI选项改变而排除，最终v3从原始v1稳定重放，不继承其启动依据。Release普通事务提取29927步/pending0，语义模型不变，不填未知为零。
- 本批无H/Q/兼容构建重跑、设备访问或N关闭，基本PSP/完整预算与F411仍待绑定；证据runs/mpu-guard-budget/20261101-v1及独立MSP报告。冻结目标、生产源码及四固件未变。

## 2026-11-01 Guard 初始化契约回归

- 修复前宿主141042-cc3c95新增两项guard哨兵均失败，原源码/日志/元数据保留before；修复后141141-a7af80为75套件646次执行通过。覆盖五静态类型、guard逐字节保持、外arena不变、其他可写字节清零及内部栈后的尾部。
- 新完整QEMU Debug141329-6e4ee3/Release142119-10f7e1各42组171独立CPU通过；当前四角色全有向读写Debug143038-7382ef/Release143235-d2f2bd各24 CPU通过，均含真实生产启动及四guard哨兵，共390次CPU，不当F411时序或物理负载。
- 新普通D9A7E8AF/CFFDF5D4与计时31541301/36A358F9四构建及实际ARM布局通过；156编译输入与前候选仅image.rs有差异，布局/内核静态跨度不变，未接受启动MSP及配对栈预算。可信兼容20261101_142219七PASS/两既定SKIP，未串口/烧录。
- 本轮无设备访问或N关闭，板上普通8E78F24B未更换/重新观察；旧八入口实机保持历史范围，新候选F411仍待验。证据runs/mpu-n02-guard-init/20261101-v1及独立N02修复复核，冻结目标哈希不变。

## 2026-11-01 普通 F411 双配置首次入口关联

- 初离线135621-6aa5e2因测试猜错src数量137/实际138出现两处失败；改为核对完整集合。135738-161804的10项及135912-f3efe3的11项通过，但尚未模拟OpenOCD缺失断点的非异常Error输出。
- 首次正式Debug140044-8f4c38采到四入口，因收尾重复rbp输出四Error而拒绝，父v1停止、未继续Release；比较器/debug恢复及CPU运行、所属进程终止已确认。原失败保留，不追溯改判。
- 加入真实错误行为后140215-26bb56的11项出现1错误；修复仅移除尚存的本批断点后140255-3696ba的11项全通过，包括双ELF、真实Tcl清理、首坏停止、来源/范围/权限及正式分派拒绝，无设备访问。
- 独立v2正式Debug140404-bbeabe/Release140453-67b709各四真实入口通过，完整Flash353724/123492 B匹配。R0均为各域状态，908/276/516/624 B完整状态全零、bootstrap头合法，CONTROL3、各自PSP、MSP0x20020000、故障状态0；恢复调试状态及CPU，所属进程退出。
- 最终普通Release8E78F24B...新启动140514_f7905a与无复位暖运行140519_f8139c各五命令通过，不重复烧录。无新Rust宿主/QEMU/兼容构建或N整项关闭，不签运行期余量/性能；证据runs/mpu-reference-first-entry/20261101-v2及独立N02入口报告，冻结目标哈希不变。

## 2026-11-01 N02 当前布局与域间矩阵复核

- 普通3273134A.../8E78F24B...的四个ARM私有类型逐字段核对；状态大小908/276/516/624 B、对齐4/4/2/4、头均8 B、填充0。没有指针/引用/枚举业务字段；头部函数/状态指针另由可信初始化构造，不能当零值合法T。
- 正式重建四角色各peer-read/peer-write共八个当前release故障镜像，全部Flash装载字节、已分配符号和观察绑定与对应早前F样本完全一致；串口及三次RAM原始现场重放通过，各原停机保守跨度超过10秒。八格仅复用，不计新实机/新停机观察；初版第二份进度写入FileExists停止保留，完成两份重核后仅追加其余六份构建。
- 既有正式ReferenceIsolation入口新执行133536-4f558b Debug及133658-9842ec Release，各24独立CPU全有向读写通过，共48；每格有真实四worker基线、非特权自身访问和跨域故障/内存保持断言，不替代F或性能。既有普通双profile各两参数及宿主644仅核对消费来源复用，不计新运行。
- 无生产改动、设备访问或N整项关闭；普通F候选四入口的状态地址/PSP/权限/初始值关联仍待验收，其他资源/性能缺口不豁免。证据runs/mpu-n02-audit/20261101-v1，2626输入封存，详独立N02复核。

## 2026-11-01 容量解析拒绝修正及输入接纳验证

- 先新增回归：健康130846-65fa6a为78通过/1失败，压力130849-3cb608为45通过/1失败，均因旧解析器接受RX257 B；旧源码/日志/哈希保留。原77/44项仍通过，修正后130936-c521f1健康87项、130939-c21231压力48项全通过，旧编号/断言未删改。
- 完整宿主130949-90f396共644次执行通过，新增空缓冲下8条STAT/40 B经生产ring与RX worker完整入8槽、零丢弃；不能外推回复截止或TX满。既有参考配置池回归同时核对真实命令深度8。
- 共享解析器修改后的正式控制器131259-bd6dba为20项、双profile完整离线metrics131249-88fe2c为174执行通过，零失败/错误。未重跑QEMU/构建/实机，四原生镜像及编译来源均不变。
- 364条既有Debug完整STAT头按新容量重放通过，RX/TX/命令峰值11/0/3；历史帧885..899 B，八份最小体积7080 B不作瞬时背压或3秒完成证明。默认四STAT及暂停刺激保持，未开新硬件入口。
- 封存runs/mpu-pressure-capacity/20261101-v1共1499输入；无设备访问、新N关闭、整体资源余量或性能签收。板上状态沿用前批普通Release恢复结果，本批未重新观察。

## 2026-11-01 固定 RX 只读诊断与独立 Release 恢复

- 目标适配的13项离线检查125549-43210c通过，涵盖固定范围/命令拒绝、来源漂移、首错停止、传输不可重试和正式分派。首版沿用旧151清单数量，在实际156项清单处拒绝，125531-0f3beb及原适配保留，未访问硬件。
- 正式只读125626-0e3b8f通过，两次各13字一致：rxerr0、rxov192、rx2339，PE/FE/NE/ORE等八项全零；CPU未观察到停核、debug freeze0，未开串口/发送/烧录/复位，采集仅执行固定读命令，不作无扰动性能证据。唯一探针/COM父关系及观察器退出确认。与旧失败前rx2019/rxov0对照，条件差额320+192=512；支持软件溢出方向，不证明同epoch、唯一根因或性能。
- 另行正式恢复8E78F24B...普通Release，123492 B完整Flash、新启动130046_87f45d及不烧录/不复位暖smoke130051_4eeadf均通过；两次各五命令，原失败未改判，未重放压力或执行新长稳。
- runs/mpu-burst-rx-diagnostic/20261101-v1封存833输入；无生产改动、完整H/Q/多板重跑或N整项关闭。Debug背压/完整余量/冻结性能继续开放；末态为普通Release基本串口通过，详既有DEBUG_GATED_STOP追加节。

## 2026-11-01 Debug 门控实机失败及恢复路径回归

- runs/mpu-debug-gated-hil/20261101-v1正式烧录普通Debug3273134A...，353724 B完整Flash对照及启动/五命令通过；原60秒负载61882 ms、364完整STAT和11周期健康通过。主Debug控制器122209-3ca35a的20项离线通过后执行一次门控实机。
- 实机子批次122318-f4a0ad确认FPB安装和本轮token，只写一次512 B；八条ERR unknown后出现ERR line_drop，负载1656 ms停止，原10秒wait_halt超时，无可接受快照。调试状态清理/CPU恢复运行及观察器/负载退出已确认；未恢复Release、未重试。没有错误后的rxov/PE/FE/NE/ORE计数，不能唯一归因RX溢出。
- 准入防护后原生123744-0371f3的24项、控制器123518-86a6dc的20项、压力123754-e4be43的44项及metrics123805-9b02a1的174项通过；此前控制器因宿主清单漂移拒绝的123409-26f3ec保留。真实RX恢复新增三用例后，完整宿主124555-d732ab共643次执行通过，含重复导入内部测试，不是643独立需求。
- 后续预算视图仅更新非编译宿主测试输入，普通Debug和双profile计时正式离线准入另行复核；174套件未因宿主测试扩展再次执行。无新的设备操作或N整项关闭，不签Debug背压/整体余量/性能；封存与边界见同名独立技术记录。

## 2026-11-01 Debug 背压重放与显式门控离线回归

- 原Debug失败17完整突发/71帧重放，主机耗时中位538 ms、相邻头部中位86 ticks、pending采样全零；Release129突发/516帧为338 ms/20 ticks，最大pending1019。主机日志不是线时间，部分末尾三帧不算完整突发，原失败不改判。
- PowerShell压力44项120326-dfd02b通过；新双ELF原生23项120829-520c48通过（原17+新门控6，不是完整耐久绑定HIL控制器套件）。修改共享入口后的完整双profile离线metrics174项120337-ebc44f通过，零失败/错误；PowerShell四文件语法通过。
- 新测试的固定假时钟导致缺尾用例不能越过截止，停止已确认所属进程后修正；原CLI错误捕获及门控回执白名单拒绝均保留旧样本/源码。修正限于明确的新契约和夹具，不删除原断言或将旧失败改成通过。
- 无设备访问/固件改动/新实机、资源余量、性能或N整项签收；冻结哈希和当前Rust保持。证据runs/mpu-debug-pressure-analysis/20261101-v1；新门控须在当前Debug健康前置和正式控制器验证后才允许实机执行，原10秒/3000 ms/20 ticks均不放宽。

## 2026-11-01 主动唤醒候选的资源预算绑定

- 原四镜像对照和诊断差异分类重新执行，Release装载字节全等、Debug只读源码位置43/45处行号+4，其余指令/布局一致。原生八根/22阶段和79拒绝控制仅复用原字节证据，未重跑或算作本批新用例；五角色基本PSP及全部预算数值不变。
- 新普通/计时条件预算绑定实际新ELF/map/源码；计时MSP Release4296/Debug7824 B，原8192 B容量不变；最大阶段增加60/16 B，静态增加4096/4092 B。没有接受运行余量或FP完整包络。
- 正式离线metrics双profile完整174执行通过，零失败/错误，样本113710-be9f7f；原计时准入对新预算通过，对旧预算仍拒绝新候选。普通静态选择及错误镜像拒绝通过，未执行普通资源完整HIL准入或转记旧耐久样本。
- 无设备访问、固件修改、H/Q/多板/实机重跑或N整项新增关闭。证据runs/mpu-wakeup-budget/20261101-v1；冻结哈希不变，Debug背压/资源余量/Idle覆盖/性能仍开放。

## 2026-11-01 可信主动唤醒修复回归

- 修复前110458-contract-7082e1完成全部执行，新六格中五格失败，gaps=5，入口因新增强制PASS检查退出2；原始失败保留，不归为QEMU启动失败。修复后Debug/Release的contract/characterize四CPU均通过原13项、真实闭环、定时器、12可信同步及六主动唤醒，gaps=0。
- 完整宿主111242-e83548的632次执行、七格可信构建111247通过（两项SKIP仍单列）；完整默认MPU QEMU Debug111415-6955a6/Release112109-613adc各42组171 CPU通过，原用例ID逐项保留。
- 四份普通/计时正式构建通过：Release全部装载字节/布局一致，Debug仅43/45个只读诊断位置行号+4，其余装载字节和符号布局一致。四镜像全等假设被拒绝，原结果保留；旧预算对旧镜像来源漂移及新候选不匹配的四项拒绝均确认，未重绑预算或修改正式守卫。
- 本批未访问设备，无新F411/一小时/性能或N整项关闭；冻结目标哈希不变。1673输入封存见runs/mpu-trusted-wakeup/20261101-v1/closeout.json，原封存文件名假设错误及修正另存，实际ELF按QEMU命令参数核验。详独立技术记录，资源余量/Debug背压/Idle覆盖/性能仍开放。

## 2026-11-01 当前候选 F411 八格浮点与 IRQ 复验

- 当前16份专用Debug/Release构建及实际ELF/类型/指令检查通过，原FP9/策略5/IRQ6共20项离线观察器通过；八格release全部新F411执行，无物理复用/重试。完整FP首用/保留、NOCP、撤权及真实策略18+2拒绝通过，不把MON_EN配置拒绝当DebugMonitor投递。
- 四个基本/扩展帧×0/4 B填充嵌套格分别195次真实IRQ6、390次Handler拒绝，R4-R11/完整FP银行、首次pending尾链及线程现场通过；硬件MSP差值32/36/104/108 B不代替完整栈峰值。八格最短保守PC跨度10.9167628 s，不签微秒性能。
- 正式恢复普通9214A18D...，105601_534b5b完整启动/五命令、123492 B全Flash及105620_afb613无烧录/复位暖smoke通过，所属进程退出。封存初版结构类型比较拒绝保留，完整JSON规范化后2501输入复核通过，无硬件补样。
- 无生产策略/容量/端点/阈值或冻结文档修改，无完整H/Q/多板/一小时重跑，无N整项新增关闭。证据runs/mpu-current-context-refresh/20261101-v1，详独立说明；整体余量/性能/Debug背压及最终签收继续开放。

## 2026-11-01 当前候选 F411 43 格故障复验

- 相对10月31日168项来源清单，七项修改、无增删；43个当前release专用镜像正式构建，原九项离线观察器测试通过。实际Flash/观察绑定不满足复用条件，43格全部新实机执行，无物理复用或重试，未扩充既定选择。
- 35个无watchdog稳定停机、八个真实IWDG复位通过；最短保守PC跨度分别10.984244/10.9477752 s。覆盖四角色内核/外设/guard/XN、循环跨域、无效地址/压栈及可信表借用/日志锁/UART禁用边界，非完整peer或watchdog笛卡尔积，不签微秒性能。
- 全部通过后正式恢复普通9214A18D...；103935_afa043完整启动/五命令、123492 B Flash load对照及103953_d4d8c0无烧录/复位暖smoke通过，所属进程退出/COM6释放。没有新一小时/FullHealth或物理输出验证。
- 封存首轮读错reset_before_capture所在记录而停止，改读smoke_meta.json后11671输入复核通过，原错误保留，无硬件补样。证据runs/mpu-current-fault-refresh/20261101-v1，详独立说明。冻结文档、旧失败及整体余量/性能/Debug背压/完整N签收状态不变，无N整项新增关闭。

## 2026-11-01 Idle 范围与旧可信同步 CPU 回归

- 当前双计时ELF的正常Idle路径在既有空定时器/无注册条件下没有可达掩码写入；按IPSR分银行，IRQ活动不补Idle计数。不把静态范围结论当实机零样本或冻结性能通过，见runs/mpu-idle-mask-scope/20261101-v1。
- QEMU contract Debug094821-8f76c9/Release094930-ea48c8、characterize Debug095103-7515bd/Release095257-9a66c4四CPU通过。各保留13确定性/真实闭环/定时器检查、gaps=0；新增12可信同步场景各一次，共48场景执行。实际验证宽松迟到授予、清理/守恒及锁继承，不修改新受保护严格截止。
- 原Debug094453-cd3a8f、094703-307908在第一场景后超时保留；两份源码缺少low_step调用，轮询调整未解决，补调用后通过。不是生产内核修复。后续仅注释澄清的源版本分别按哈希留存。
- 原普通/计时编译来源及模型输入不变，两个旧测试源精确归档后当前预算视图通过原双profile准入；未映射的原预算仍拒绝测试路径漂移。1196输入封存，复核入口runs/mpu-trusted-sync/20261101-v1/finish.py --verify。无设备访问/产品固件构建、完整H/Q/多板/物理性能重跑或N整项新增关闭；结果与边界见独立说明。

## 2026-11-01 当前配对条件栈前置与完整离线 metrics

- 当前计时B98C2E00.../02488C38...各八根及22阶段条件MSP检查通过：Release4296 B、Debug7824 B，原8192 B容量不变；对应普通镜像的最大阶段增加60/16 B，五在场角色基本PSP均增加0 B，满足原64 B插桩限额。静态段增加4096/4092 B；实际字节/类型/来源绑定，非旧镜像数值替代。
- 启动12、Idle19、命令32、健康16共79项原生拒绝控制及两个Idle正向通过。初次Release普通启动模板拒绝后复用既有计时模板，完整初始化器31132步/零pending；原拒绝保留。首版汇总活动日志哈希漂移被正式metrics准入拒绝092917-d414ed，后续summary-v2独立修正，不放宽守卫。
- 正式run_timing_metrics_tests.py匹配新双镜像和summary-v2，093005-bdf004完整174执行PASS，零失败/错误；实际离线preflight/布局/预算拒绝/解码/传输与负载、错误、压力编排覆盖通过，不是CPU或硬件执行。封存复核校验所有登记输入，见runs/mpu-current-timing-stack/20261101-v1及独立说明。
- 无探针/串口/烧录/复位、新Rust宿主/QEMU/兼容或物理性能测试；板态沿用最后确认普通Release9214A18D...。冻结文档不变，零Idle样本不算性能PASS，旧性能/Debug背压FAIL、完整余量及最终N/K签收开放，无N新增关闭。

## 2026-11-01 当前计时候选离线布局与覆盖控制

- 正式计时Release090700_a255e6（B98C2E00...）及Debug090736_593f9c（02488C38...）构建通过；与普通候选实际来源清单一致。计时内核静态32496/32664 B，较普通增加4096/4092 B，在原4096 B内；Flash load131296/371620 B。实际身份/时基与4008 B计数ABI、DWARF字段和不重叠检查通过，不签配对PSP/MSP或64 B差额。
- 两份实际新布局各11个纯解码用例共22执行PASS，含新增仅Idle缺样本、其他全部阈值内样本不掩盖覆盖不足，以及原超标/损坏拒绝。四次实际准入分别拒绝普通-only和旧配对预算。不是完整metrics/传输/负载套件、CPU或物理性能。
- 初次误传link-only的StackAuditPython被正式构建入口拒绝；首轮离线适配器捕获异常模块错误导致AttributeError，原结果与栈保留v1，v2只改命名空间后通过，不改判旧FAIL。
- 本轮无设备访问/烧录/复位、H/Q/兼容或实机性能重跑。生产源码365 pins/冻结文档不变；最后板卡确认沿用090110普通Release。计时栈前置、Idle覆盖、原性能/Debug背压FAIL、完整资源和最终签收开放，无N新增关闭。详docs/dev/MPU_PROGRESS_2026-11-01_CURRENT_METRICS_LAYOUT.md。

## 2026-11-01 背压样本前提复核及普通 Release 恢复

- 对照已封存原始STAT：Release成功样本516帧/129突发、采样TX pending最高1019 B及Blocked/Ready；Debug基线364帧、MSP负载364帧、失败部分71帧均采样最高0/Ready。仅为已有数据重放，不证明连续不阻塞、断点有效性或根因，不改判原FAIL或豁免Debug。
- 重新核对唯一ST-Link/COM6和来源/工具后，正式smoke -Flash独立恢复9214A18D...普通Release，090050_c2d0f5完整横幅/五命令PASS；123492 B Flash load逐字节匹配，090110_eaa06e无烧录/复位暖smoke五命令PASS。当前板上为Release，不是上一批停止时的Debug。
- 没有重测Debug背压、执行新一小时/全H/Q/兼容/性能；前次原始样本及生产源码365 pins/冻结文档不变。Debug未验、整体余量/冻结性能/最终签收仍开放，无N新增关闭。证据runs/mpu-backpressure-precondition/20261101-v1，详独立说明。

## 2026-11-01 当前 Debug MSP、背压失败及所属清理

- 当前41B5901C...正式烧录/353724 B Flash/独立启动通过；084115_07e312新周期原负载62112 ms/364完整STAT、健康/采样各11，零错误/重试/告警。084257-ac0920正式资源HIL追加62132 ms/364完整STAT负载通过，MSP缓存/原始6620 B、条件界7824/8192 B，年龄1 tick/负载关联3182 tick、两遍读取一致并恢复运行。
- 背压084446-aee9e6未在原10秒命中08022DBC；CPU仍运行时两条清理无条件resume报target not halted，最终回执failure-cleanup失败。所属负载停止，17完整突发/71完整STAT只是部分记录，采样TX pending最大0，不记原60秒PASS或根因已证。原批次停止，Release恢复未执行。
- 084933-47d4bc双profile离线23组PASS，补真实resume拒绝语义、等待超时/已运行清理与外来freeze拒绝。随后单独重核端点，在新目录通过原Backend完成所属清理，freeze/FPB恢复、CPU运行；不重测、不停核/烧录/复位。085216_192780基础五命令诊断PASS，不代替FullHealth或背压验收。
- 板上当前保留普通Debug41B5901C...，不是Release；原FAIL不改判，生产源码365 pins与冻结文档不变。不新增N关闭，整体余量/性能/签收开放。证据runs/mpu-debug-backpressure-cleanup/20261101-v1，详docs/dev/MPU_PROGRESS_2026-11-01_CURRENT_DEBUG_RESOURCE.md。

## 2026-11-01 当前 Release 背压现场

- 实际双ELF解码083043-4420c0为17组PASS，含8指令修改、132登记现场拒绝及旧镜像布局控制；事务/编排083129-f39018为21组PASS，含真实Tcl成功/部分失败/清理、错误镜像/PC/profile、原负载与实际CLI。均无设备操作，不与Rust/Q计数相加。
- 正式背压HIL083232-3b5c8c核对唯一端点和123492 B Flash匹配9214A18D...；新返回点0800C11C现场为TX/TxReady票据665191，请求211 B、ring占用1018 B、剩余20 tick。两份12912 B快照一致，TX水位184/条件界212 B，MSP水位3096/条件界4264 B、瞬时288 B。
- 原61762 ms负载129突发/516完整STAT、健康/采样各13，零错误/重试/告警；原3秒截止、零重试、100 ms节奏不变。断点/原FPB enable/freeze恢复、CPU继续，所属负载退出0。观察服务在样本结束后由原后端主动终止，退出1且owned_process_stopped=true，原记录保留；不是采集失败重试或自然退出0。
- 083423_066018无烧录/复位暖smoke五命令PASS。原始串口/帧/突发/快照另行重放；无新固件、全H/Q/多板/性能重跑。当前Debug对应实机、整体余量、冻结性能及最终签收开放，不新增N关闭。冻结文档不变，证据runs/mpu-current-backpressure/20261101-v1。

## 2026-11-01 当前 Release 普通负载 MSP

- 正式资源离线入口20261101-ordinary-v1为22组PASS，含双profile实际ELF/DWARF、原快照/清理/CLI检查、27坏预算子例、旧配对预算选择及普通Release健康负载拒绝；未操作设备。首次新输出父目录不存在的启动错误保留说明，不计固件失败。
- 正式资源HIL 082351-098bcb核对唯一ST-Link/COM6及123492 B Flash匹配当前9214A18D...。无烧录/复位/重涂，原61946 ms负载完成132突发/528完整STAT、健康/采样各12，零错误/重试/告警；MSP缓存/原始均3096 B，条件界4264/8192 B，两份读取一致、年龄18 tick、负载关联2927 tick。
- freeze零值恢复并继续CPU，所有所属进程退出；082537_712b35暖smoke无复位五命令PASS。原始串口/帧/突发及资源解码另行重放，不重复计实机执行。
- 此前848索引及365当前源码pin复核不变；未重跑Rust宿主、全Q/兼容、Debug实机、原生背压或性能。不自动签资源余量，冻结100us/100us/20ms及Goal/架构不变，不新增N关闭。证据runs/mpu-idle-resource-observation/20261101-v1，详docs/dev/MPU_PROGRESS_2026-11-01_CURRENT_MSP.md。

## 2026-11-01 Idle 修正候选资源及 F411 长稳

- 当前Debug41B5901C.../Release9214A18D...实际普通调用链与既有22阶段组合通过，MSP仍7824/4264 B。五角色基本PSP为Debug Idle240/命令3048/RX1672/TX1688/健康3712 B，Release84/960/332/212/1136 B；保留panic、原栈容量及封闭普通配置前提，不自动接受余量。
- 新Idle检查器两个正向及19反例通过；零权限域/eager/IRQ共六配置检查、14条普通Handler无SVC/FP/CONTROL检查通过。Release初初始化器拒绝、标签缺失、原始/已审查记录、优化DWARF碎片及检查器输入类型修正均保留，未改生产实现或弱化未解析前沿。
- 唯一端点核对后，正式双固件分别353724/123492 B load回读匹配；070149_789092与070338_9424c2独立启动/五命令PASS。原固定负载070154_84d8e5与070343_7cb28b分别62116/61779 ms、364/528完整STAT，零错误/重试/告警；Debug Idle使用160 B、剩余88w，高于原64w线，旧272 B/60w失败不改判。两阶段暖运行通过。
- Release原样继续070710_3e9a76一小时3601599 ms，7819突发/31276完整STAT、周期健康/采样各730，零错误/重试/丢行、五角色持续推进，watchdog喂狗前进。无烧录/复位、窗口内未停核，080739_5cec7f无复位暖运行五命令通过；最终保留新普通Release9214A18D...。
- 缓存水位不是峰值；当前未采新动态MSP/原生背压，未重跑上一批H/Q/兼容或微秒性能。冻结Goal/架构及100us/100us/20ms不变，零Idle计时样本不算通过，整体余量/性能/最终签收保持开放。证据runs/mpu-idle-resource/20261101-v1，详docs/dev/MPU_PROGRESS_2026-11-01_IDLE_RESOURCE_HIL.md。

## 2026-11-01 Idle 空路径修正候选离线回归

- 正式宿主061048-922611为632次执行PASS，含九个真实soft_timer源码测试；不是632项需求关闭。调度contract Debug062223-3cba09/Release062258-2d5c1c均通过原13场景、真实切换闭环及新增FIFO/重入/真实SysTick回调检查。新增Q夹具早期的反向Primask断言与错误恢复两次FAIL保留，未改生产启动检查。
- 完整默认MPU instruction Q Debug062000-e0472f/Release062624-2d77a7各42组/171个CPU运行PASS，合计342；每进程上限120秒。DebugMonitor-enable仍明确需F411，不计为QEMU硬件支持；未增加压力/profile组合。正式兼容20261101_063454七构建PASS、两个非必选SKIP，无硬件smoke。
- 新普通Debug41B5901C.../Release9214A18D...正式构建通过，完整编译来源相比旧基线仅soft_timer改变。实际内核静态28572/28400 B，变化+8/0 B；Flash load353724/123492 B。Idle512 B、其他栈/arena/MSP未改；已知空路径前缀240到128 B尚有分发表缺口，不是新完整PSP界或余量接受。
- 本批无设备访问、烧录/复位或重涂，最后板卡观察仍为旧CBEACBC1...普通Debug及告警，不沿用旧镜像资源回执验新固件。冻结Goal/架构及100us/100us/20ms不变；空路径无临界区采样不能记性能PASS，原健康/性能FAIL与最终签收保持开放。证据runs/mpu-idle-empty-path/20261101-v1，范围见docs/dev/MPU_PROGRESS_2026-11-01_IDLE_EMPTY_PATH.md。

## 2026-11-01 Debug 基线 Idle 栈告警

- 背压离线20261101-054259-ca256e共20组PASS，包含原15组及Debug五组；没有新生产源码或固件构建。先复核原Release索引和唯一端点，经正式烧录及353596 B Flash回读，054705_1c8f90普通Debug独立启动/五命令PASS。
- 原60秒负载054712_7efd7e在12678 ms、19完整突发/76完整STAT后因stack_warn=1失败，原标准未放宽，所属进程exit1且终止确认。尚未生成新Debug负载证据或进入背压断点阶段；批次停止，未自动恢复Release。
- 后续055014_25fa28单次既有串口基本诊断5秒、无烧录/复位，新通道后3组TASK记录指出Idle68/128w使用、60w剩余、warn=true，其他记录角色高于64w。基本六命令协议完成不是FullHealth通过；初始残行和原FAIL保留。观察272 B未超过既有376 B条件界，但越过原健康告警线，不能签余量或断言栈越界。
- 同ELF调用/序言检查显示PendingQueue::pop空判断前已有56 B局部帧；未观测具体中断PC，不把调用深度推测宣称动态根因。失败重放及745文件索引位于runs/mpu-reference-backpressure/20261101-v3，SHA256为347BEA03DF9C9FD2AF651240D438DE0AD10766DDA52F549FF5D542DCDE90C370。
- 板卡最后观察为普通Debug、watchdog/feed/诊断推进，无背压断点或专用故障固件；Release未恢复。冻结文档/阈值/栈容量及N关闭状态不变，Debug对应样本、整体资源/性能/最终签收保持开放。详docs/dev/MPU_PROGRESS_2026-11-01_DEBUG_IDLE_WARNING.md。

## 2026-11-01 普通 Release 背压现场与恢复

- 最终解码20261101-053237-093390为15组PASS，新HIL离线053337-23c68a为15组PASS，原资源入口双profile回归17组PASS。实际Tcl部分失败/既有状态、所属清理、传输与原压力参数均有拒绝检查；不与Rust宿主623执行相加。
- 首次正式HIL052944-45ef93被错误TCB/guard假设拒绝，CPU调试状态已恢复且负载进程终止，原FAIL保留。按源码修正夹具/判据后另开053455-f706bc，未改固件或追溯转签旧负载。
- 新实机批次唯一ST-Link/COM6及123416 B Flash匹配F1AB9BAC...；原生PC0800C104处TxReady票据1046443，请求141 B、ring占用1018 B、剩余20 tick，两份12912 B读取一致。TX水位184/条件界212 B，MSP水位3096 B/条件界4264 B，瞬时SP占用288 B；不自动接受余量或最坏峰值。
- 原60秒负载61644 ms、129突发/516完整STAT、健康/采样各12条，零错误/重试；3秒突发截止及100 ms节奏未变。断点/FPB/freeze撤销，CPU恢复，所属负载exit0、观察器终止；053732_fc48cf暖smoke无烧录/复位五命令PASS。主机调用区间含来源哈希/读出，不是停核时延或性能样本。
- 有限原始重放及1206文件索引复核见runs/mpu-reference-backpressure/20261101-v2，closeout SHA256为360AAEB5A5AFA7DEEAEE2676AC000AE80DECAA765CC023ADFAA8C4FCB5C34B81。无生产Rust修改、固件构建/烧录/复位/重涂；Debug对应样本、支持异常动态资源、整体余量、Idle原FAIL和最终签收仍开放，冻结文档不变、不新增N关闭。

## 2026-11-01 背压事件离线判据

- 最终reference-backpressure-tests/20261101-051451-74ea24共15组PASS，绑定当前F1AB9BAC.../CBEACBC1...双ELF及完整编译来源。包含8处实际ELF内存指令修改拒绝、结果登记的130个寄存器/记录/保存帧损坏拒绝，另验重复快照、ring空间边界、tick回绕和栈尾对齐；均为离线判据，不是实机采样。
- 中间7组与14组成功记录保留不累加；三个早期预检失败涉及优化符号、Option判别成员、Debug闭包定位，保留原目录，不当成固件失败。结果SHA256为038122C43FC796B5735E680AEDCE8BEEE767908482CA0A44700494B4EF5363FE。
- 未操作硬件、重建固件或重跑完整H/Q/兼容/性能；正式HIL采集未接入。冻结文档保持，F411背压关联与既有资源/性能/签收缺口不关闭，进度不因新增用例上涨。详docs/dev/MPU_PROGRESS_2026-11-01_BACKPRESSURE_DECODER.md。

## 2026-11-01 池、等待与背压资源账

- 最终正式宿主044459-3404df为623次执行PASS，三个新测试分别覆盖通用37格/11552 B满载与复用、840种参考任务绑定下的FIFO/实际RPC邮箱、八等待槽跨回绕混合唯一完成及旧票据拒绝。043037和043251的模型PASS/源码保留；前者请求生命周期独立推进、后者等待时点15/16交替不能当单调轨迹，最终分别加强，不累加次数或改写成固件失败。
- 当前普通双ELF/map与完整编译来源核对，ARM DWARF确认channels STATE13268 B含bank12704/RPC172/发送160/接收224/计数与借用8；COPIES4100、WAITS252、UART等待244、RX/TX ring各524/1040 B。配置28格/9824 B与后备37格/11552 B分列，CNC保留存储不记回收；完整静态内核28400/28564 B不变。
- 正式Q pressure Debug043645-27700f/Release043727-8cf274各普通与pending两CPU共4格PASS，沿原v2刺激/期限。合计877命令、1977可靠输出、928日志接受/61明确拒绝、228 RPC；可靠/日志队列高水位8，最终队列0/副本清零、合法空闲等待2，112原始损坏拒绝PASS。最终仅宿主时点修正，Q/普通镜像消费源重核后复用，不再重跑同四CPU。
- 最终封存800文件核对通过，SHA256为576F62AEBEF548B9DC1838A10F49F33D78DF2F1DAFF7D7C752B33BDD4811AF63。无硬件操作、普通固件构建/烧录、全默认Q/兼容/性能重跑；冻结Goal/架构不变，F411背压状态与栈关联、支持异常动态资源、整体余量、Idle原FAIL/最终签收仍开放，不新增N关闭。详runs/mpu-reference-pool-accounting/20261101-v2/REPORT.md。

## 2026-11-01 普通参考资源支持条件

- 当前F1AB9BAC.../CBEACBC1...双ELF及完整编译来源核对通过。Release四权限字实际零值存储（含STRD首/次字），Debug实际80 B域字面量及构造输入复制核对通过；已有五角色普通调用集合重扫无FP/CONTROL变化。没有新栈根计算或CPU运行。
- 实际eager配置、typed四位IRQ策略USART2=0/EXTI0=0x20及与原22阶段模型的对应成立；14行普通Handler集合无SVC或FP/CONTROL指令。保留原空软定时器与全部panic成本。普通FP/lazy未启用不豁免通用内核FP/异常验收。
- 6实际配置正向、23内存ELF修改拒绝、28合成Handler指令拒绝通过。初版单STR假设导致的检查器失败保留，修正对STRD逐word核对并覆盖反例；不是固件失败。无硬件操作、构建、全H/Q或性能重跑，板卡最后认证状态沿用前批普通Release暖运行。
- 源码、实际镜像、类型/指令工具及原始分析固定，封存4687文件复核通过，closeout SHA256为B922A21642A567A698B68F6B702E729428CCE959CBBB865F264A3C07733E47CC。
- 冻结文档不变，不新增N关闭；池/等待/背压归并、支持异常动态资源、整体余量、Idle原FAIL与最终签收仍开放。详runs/mpu-reference-resource-scope/20261101-v1/REPORT.md。

## 2026-11-01 Release最大合法行后一小时资源观察

- 前批5713个固定文件及当前普通F1AB9BAC...完整编译来源/工具核对通过；唯一ST-Link/COM6匹配。现有123416 B Flash load逐字节相同，未重新构建或烧录。030144_ce5c77正式独立复位，启动横幅/五命令/最大合法192 B行通过；一次194 B写入、187 B精确回复、零丢行，单场景172 ms。
- 本批soak/session原参数无复位一小时3601959 ms，7781个四STAT突发/31124条完整回复、729条周期健康及采样，零错误/重试/丢行/失活。独立原始重放核对身份/进度/守恒；队列峰值3、TX待发送峰值1020 B，不声称恰满队列或全部背压覆盖。
- 正式资源HIL 040254-776e14另做完整Flash对照及原60秒负载61631 ms/516条STAT；MSP缓存/原始3096 B，条件界4264/8192 B，年龄0 tick、95985轮、负载关联5141 tick、两读取相同，freeze零值恢复并继续CPU。PSP观察Idle/命令/RX/TX/健康80/816/304/184/1000 B，均在原条件界内，不自动签余量。
- 040456_a050bd不烧录/复位暖运行五命令通过。最大行原始重放及6项损坏记录拒绝通过；封存复核5129文件，closeout SHA256为73F59463E7469CF775FB36494D92AF7CBD7D420AAA4E606F44541EB865BC2289，进程均结束。
- 无全H/Q/多板/故障或性能重跑，不新增N关闭；冻结Goal/架构不变，完整余量/其他支持路径/Idle原FAIL/最终签收开放。详runs/mpu-normal-resource-acceptance/20261101-v2/REPORT.md。

## 2026-11-01 Debug最大合法行后的资源观察

- 组帧/独立最大行离线20261101-022419-0a7afb共58项PASS，含默认八场景和新模式正反/设备前检查；原资源观察17项PASS。仅为旧role7实际CLI源预检新增一个正式protected-app构建，未烧录CNC；普通双镜像复用原字节。
- 当前普通Debug CBEACBC1...正式烧录与353596 B load回读后，023840_723ca4独立启动/五命令及合法192 B行PASS，一次194 B输入/187 B精确回复/零line_drop。随后023848_2b0e2e与024059_cf6e8c两份原固定负载62078/62021 ms、各364完整STAT、零错误/重试，未复位或重涂栈。
- 正式MSP观察20261101-024015-88f4ed取得缓存/原始6620 B、条件界7824/8192 B，年龄1 tick、15722轮、最后负载关联4985 tick，两份读取一致并恢复freeze/运行。两负载合并观察PSP为236/2944/1504/1584/3352 B，均在现有条件界内，不自动签余量。
- 成功后恢复普通Release F1AB9BAC...，123416 B load回读及024253_be85c7启动/五命令、024349_b0416e无复位暖运行五命令PASS。原始最大行重放另6项损坏记录拒绝；源归档定位初两次失败保留，不是固件失败。
- 本批不重跑全H/Q/兼容/一小时，不改冻结Goal/架构/性能合同或N关闭状态。只补Debug最大合法输入后的资源关联；Release对应项、其他负载/支持条件及整体余量仍开放，Idle性能原FAIL保留。详runs/mpu-normal-resource-acceptance/20261101-v1/REPORT.md。

## 2026-11-01 原生 UART 十二格有限矩阵通过

- 新批 `runs/mpu-uart-deadline-matrix/20261101-v2/` 九格资源复核通过：各条件 MSP 4820/8192 B，write/RX-ready/TX-ready actor 基本 PSP 分别240/216/248 B，可信 Idle/blocker160/232 B；各24拒绝、9数据流及7容量拒绝/2合法边界检查。首 write-before 旧124 B普通链等式拒绝保留，后按实际描述符/当前CFG计算，不扩大容量。
- 正式离线 HIL 十二格各十组通过，索引 `offline/result.json`；TX零输入/无intent-sent、有界512 B journal及RX输入所有权分别核对。早期read-before `20261101-014156-a3bb4b`是中间白名单回归，不与最终十二格重复相加。
- 正式F411九格 `015701-7e6346` 至 `020223-84fdfc` 全部PASS，见 `physical/result.json`：每格独立端点/烧录/全load回读/复位，三次非停核快照跨度均>10.96秒，唯一完成/实际IPSR/串口RAM一致，所属进程退出。write-before线上1028 B，其余TX情形1024 B，无超时后追加；RX-ready晚到字节可新轮询读取。
- 全九格成功后恢复普通 F1AB9BAC...：`20261101_020348_bf3166`启动/五命令、123416 B load全回读、`20261101_020428_607c03`无烧录/复位暖运行五命令通过。读取三格仅重放原数据，合计十二格release有限矩阵，不声称四任务全部验收或debug实机通过。
- 没有本批Rust修改/新构建/全H-Q-兼容重跑/一小时或性能重测；普通余量、冻结Idle失败与最终N/K保持开放。来源、原始结果和恢复见 `runs/mpu-uart-deadline-matrix/20261101-v2/REPORT.md`，冻结文档不变，不新增N关闭。

## 2026-11-01 原生 UART 截止当刻及之后实机通过

- 当前 24 镜像构建矩阵收齐：22 新构建、2 repaired read-before 复用；观察器八组绑定 24 实际 ELF、身份另测通过。资源 read-at/read-after 各重新得到条件生命周期 MSP 4820/8192 B、运行期 1884 B、基本 PSP 200/160/232 B，各 24 拒绝与 9 数据流检查通过。静态容量内不等于余量或性能接受。
- 正式 HIL 离线接口 `011416-7acd76`、`011450-a3d752`、`011520-9c3366` 分别为 at/after/before 十组 PASS；RAM/串口/子进程均为模拟。初回调分析、原始 CFG 登记和控制测试选择错误的失败保留；一次错误 CLI 参数在脚本执行前拒绝，未访问硬件。
- F411 `20261101-011621-c00ef0` read-at PASS：登记80、截止/事件/超时交付100、恢复105，IPSR22；`20261101-011720-5b5a58` read-after PASS：登记79、截止/交付99、事件100、恢复104，IPSR15。每格单次0xD3、唯一完成、超时后恢复读取，串口/RAM一致；各119688 B load回读匹配，稳定窗10.968541/10.9669482秒，所属串口/observer退出。
- 两格成功后单独恢复普通 F1AB9BAC...：smoke `20261101_011831_3fc43f` 启动横幅/五命令，123416 B load回读，再以 `20261101_011904_2ef37f` 无烧录/无复位五命令确认暖运行。未重跑全宿主/全Q/一小时/性能；九个物理格、debug资源适用性、普通余量/Idle性能失败/N-K仍开放。
- 首轮离线重放漏计原观察器双端时钟分辨率，稳定窗比较相差200 ns而拒绝；保留失败后按原100 ns分辨率重放，不改十秒门槛或实机结果。原始重放、源码/固件固定及失败边界见 `runs/mpu-uart-deadline-matrix/20261101-v1/REPORT.md`；冻结文档不变，不新增N关闭。

## 2026-11-01 原生 UART read-before 实机通过

- 当前 `895B7B01...` release 候选静态生命周期 MSP 4820/8192 B，运行期 1884 B，三个 PSP 200/160/232 B；priming 普通链 212 B、启动主链 2604 B。新事务原模型 27160 步完成，25 个损坏输入拒绝通过；范围仅此镜像，非余量/性能签收。
- 正式离线接口 `20261101-001125-aba0f2` 十组 PASS。初次 `000757-48fcea` 在未访问硬件前因历史快照复制路径过长失败；改为既有历史证据 pin/index 模式后重验，原 FAIL 保留。
- 正式 F411 HIL `20261101-001340-d16712` PASS：单次 0xD3，登记/截止/事件交付/恢复分别 tick 58/78/77/83；IPSR 22，RAM/串口一致且唯一授权，三次非停核稳定窗保守 10.9689202 s。119468 B load 字节回读匹配，owned serial/observer 全部退出。
- 仅本格成功后单独恢复普通 F1AB9BAC...参考 APP；smoke `20261101_001532_011cb8` 五命令及启动横幅 PASS，随后 123416 B load 字节全回读一致并恢复 debug freeze/继续运行。本轮未重跑全宿主/全 Q/一小时或性能。
- 回读后的不烧录/不复位 smoke `20261101_002228_5caadc` 再次完成新通道准入及五命令，确认恢复运行后的协议可用；不冒充新启动横幅。
- 十二物理场景仅 read-before 本格通过，其他十一格及 debug/矩阵适用性仍待验；两个旧失败不改，冻结性能失败、余量和 N/K 保持。报告 `runs/mpu-uart-deadline-acceptance/20261101-v1/REPORT.md`。

## 2026-10-31 原生 UART 冷缓存失败与启动修正

- 正式 `runs/mpu-uart-deadline-hil/20261031-232051-57a1d3/` 端点、烧录、完整 load 字节回读、独立复位与单次 0xD3 输入完成；整体 FAIL。首个固定样本为 fixture 状态 3/行 376，两个 block/零 unblock、私有缓冲仍 0xCC、无首 MPU fault/CFSR/HFSR。源码表明 cached diagnostics 未 priming 导致 None 解包；未直接读取缓存本体，不判内核截止胜负。
- 失败后停止，无后续设备操作或普通 APP 恢复；serial/observer 均已退出，板仍旧 `78F0D075...` 专用夹具。其十秒稳定停机未验。
- 修正后完整宿主 `232658-a36af2` 为 620 次执行 PASS；只重建 read-before release/debug 两镜像为 `895B7B01...`/`53C72EA3...`，实际 main 均在 prepare 前调用 priming 一次，内核静态 RAM 仍 30748/30912 B。八组模拟传输/CLI 定向控制 PASS，不冒充完整 HIL 正向准入或 24 镜像新矩阵。
- 当前 release 原始资源提取已完成，main 局部帧 888 B、priming 局部帧 72 B；普通主链/MSP 仍未知。旧镜像来源拒绝、新镜像资源拒绝均核对，不复用旧 4828 B 证明。新固件未烧录，冻结性能失败/N/K 保持；详 `runs/mpu-uart-deadline-cache/20261031-v1/REPORT.md`。

## 2026-10-31 原生 UART 正式 HIL 首批停止与离线修正

- `runs/mpu-uart-deadline-hil/20261031-231135-390128/`：唯一端点核对、正式烧录、119472 B Flash load 字节回读及独立 PC/SP/debug 复位校验通过；整体 FAIL。原始 204 B capture 显示 BSP 横幅为 LF、ARMED 为 CRLF，观察器此前错误地要求横幅 CRLF，collector 在输入前拒绝。无 intent/sent、未发 0xD3、未开始 RAM 样本，不能据此评判内核截止胜负。
- serial/observer 均已停止，进程树明确；本批失败后无自动重试、设备操作或普通 APP 恢复。板保留专用 watchdog-off 镜像，失败后最终运行/停机状态未继续观测。失败数据原样保留。
- 修正解析后的 `runs/uart-deadline-hil-tests/20261031-231455-2eef17/` 十组 PASS，包含真实前缀原字节回归；附加终端/RAM 均为模拟，不改原 FAIL。`runs/uart-deadline-observation-tests/20261031-231505-d19237/` 八组/24 ELF PASS，PS 2427 切分/96 拒绝/85 写入检查；旧共享串口五组回归通过。初 CLI 测试漏进程级 ExecutionPolicy 的失败保留，修正只限测试启动命令。
- 无生产/夹具 Rust 修改或新构建，未重跑全宿主/全 Q。修正后未再次上板，完整物理矩阵、余量与冻结性能失败仍开放，不新增 N/K 关闭。范围与证据见 `runs/mpu-uart-deadline-integration/20261031-v1/REPORT.md`。

## 2026-10-31 UART 夹具生命周期静态界

- `runs/mpu-uart-fixture-budget/20261031-v4/lifecycle-release-v2/`：精确 `78F0D075...` release read-before 镜像的条件性生命周期 MSP 界为 4828/8192 B，运行期包络 1884 B；actor/Idle/blocker 基本 PSP 分别 200/160/232 B，未扩大原容量。
- PendSV 诊断格式化完整计入后普通 C 链为 380 B；启动普通 main 为 2612 B。启动事务 32193 步后分析队列清空；18 个损坏输入拒绝及独立正向组合对照通过，证据见同批 `controls-v1/`。
- 结果依赖绑定的可信启动、只读 IRQ 策略和 ABI 等条件，不是实测峰值、WCET 或余量接受。无设备操作、构建、完整宿主/QEMU；未新增 N/K 关闭，冻结性能失败继续保留。

## 2026-10-31 UART 夹具 Idle 与七条普通调用链

- `runs/mpu-uart-fixture-budget/20261031-v3/runtime-release-v4/`：同一 `78F0D075...` release read-before 镜像的条件性 Idle 普通链 84 B，另计基本上下文/对齐 76 B，共 160 B，小于实际可信 Idle 栈 512 B；Blocker 仍 232 B。两条可信任务链已扫描无 FP/CONTROL/栈银行切换；依赖冷 init、无软定时器注册、固定 boot hook、可信 ABI/内存正确性等明确条件。
- 七条 C/Rust 普通调用链上界：SVC 包装 1284 B、实际 SVC 1076 B、SysTick 660 B、EXTI0 612 B、USART2 64 B、致命故障 C 入口 148 B、bootstrap 校验 100 B。它们不是完整 MSP：尚未组合汇编驻留、嵌套硬件帧、启动和 PendSV 格式化诊断；未知仍保持未知，不用局部相加宣布验收。
- `controls-v2/` 的 14 个拒绝控制及七条正向上界对照通过，覆盖 Idle 帧/间隙/正文/定时器注册、四类表帧、三个 hook 驻留帧及 assert 对齐/间隙/不返回尾。SVC 隐藏回调核对保留实际 trace 目标及 152 B 驻留。初 Idle 审查因复用图函数不接受未解析 BLX 而失败，原结果保留；后续仅在证明不可达后关闭该边，不改变硬件权限或计时契约。
- 本轮无固件构建、CPU/QEMU、设备探测、烧录或复位；不新增 N/K 关闭。冻结文档哈希保持。完整夹具资源、正式 HIL 及普通参考配置的性能/余量签收仍未完成。

## 2026-10-31 UART 夹具输入与 blocker 离线检查

- `runs/uart-deadline-observation-tests/20261031-220327-3becd3/`：8 组通过，绑定当前 24 个实际 ELF；RAM、串口和时钟输入均为合成数据。PowerShell 前缀检查覆盖 2487 个切分位置及 84 个拒绝；新增假串口写入测试 85 项，包含意图/写入/完成记录故障、禁止重试、TX 零输入及捕获门控。
- `runs/mpu-uart-fixture-budget/20261031-v2/legacy-v1/`：复用既有 owned-process 测试的 5 组通过，覆盖成功、未 arm、启动失败、超时、不可终止、句柄清理及脚本白名单。仅使用旧 plan 生成模拟串口文本，不宣称旧固件在当前源码下重新验收。
- 同批 `blocker-release-v2/`：代表性 release read-before 的可信 blocker 普通调用链含入口为 156 B，基本上下文及最坏对齐另计 76 B，总界 232 B，小于专属栈 2048 B；5 个拒绝控制通过。保留固定 boot hook、AAPCS、无内存破坏等条件，不能外推 Idle/MSP 或其他变体。
- 初次直接运行新增 PS 测试时，数组内减法缺少括号导致宿主报错，随后修正并按正式离线入口重验；不是目标板失败。未构建新固件、未访问/烧录/复位硬件、未重跑全宿主或全 Q 矩阵。冻结文档哈希保持；Idle 时延失败、夹具剩余资源及正式 HIL 接入仍开放，不新增 N/K 关闭。

## 2026-10-29 F411 错误记录离线回归

- H034454-aa9a6e退出0，563执行/545不同名称PASS；新增5测试覆盖30种错误/RXNE组合、清洁状态、首末SR、饱和及端口/字段独立性。
- F411 reference双profile及旧protected-app/app release共4构建PASS，各151输入。实际ARM符号/DWARF确认两错误对象各32 B、字段0..28/初始零；参考内核28448/28580 B、各+64 B，Flash125172/350960 B。固定13词App读取布局仅离线准备，不签栈/时延。
- 169双Q各19行按全部184消费输入复核复用、未重跑；不把Q测试I/O当新BSP错误分支执行。无本轮设备操作，板仍169 E7E0CB14...debug未认证；新46E43BFC...未上板。正式诊断适配、具体错误类型/根因/不可服务区间仍待验，原FAIL保持；报告170/手册1.175及本批summary封存。

## 2026-10-29 UART 空等待优化及 debug 实机停止

- H031801-96af70为558执行/540不同名称PASS；Q instruction debug031928-43a5d5/release032157-9b2a05各19行PASS，UART各skipped546/serviced340且空IRQ保持等待统计/既有PendSV。真实等待截止/回绕/重等/多等待者断言保留，非目标时延。
- F411 reference双profile及旧protected-app release三构建PASS；150输入，参考Flash122816/348944 B、内核静态28384/28516 B，测试IRQ计数未链接。不是完整栈/资源签收。
- 唯一端点匹配后正式smoke032950_532589烧录verify新debug E7E0CB14...并独立复位；仅一次新nonce ECHO，收到ERR line_drop，退出1立即停止。业务五项0、debug组帧/健康未执行，无重试/再烧录；旧health/rxerr14属启动前后残留，不作为本nonce错误数或当前喂狗证据。板为该新普通debug、运行未认证。
- 失败说明空路径优化不足，不确认具体PE/FE/NE/ORE或临界区根因；旧FAIL保持。报告169/手册1.174及runs/mpu-uart-idle-irq/20261029-v1封存；原N关闭率仍约4.2%，整体未完成。

## 2026-10-29 有序 RX 最终离线回归

- 最终full-host025957-41ac7a退出0，558执行/540不同名称。新环10测试及worker覆盖空/部分/多行/重复gap、满队列/无后续字节、接管前错误样本、错误LF与raw兼容；三个小环各10000步只是模型操作，不计调度竞争验收。
- 最终instruction Q release030108-4ffcf5/debug030502-6b15b4各5行通过：rx-worker、四任务reference普通/pending、uart、normal-abi。UART新断言验证前缀、错误21无输出写入和独立tail；真实CPU/MPU/SVC、测试设备，不签物理IRQ/时延或完整Q矩阵。
- 最终5正式构建通过：F411 reference双profile、app/protected-app release与F103C8 app release。新参考150输入，内核静态28384/28516 B、各+520 B；RX私有仍276 B，Flash122968/348696 B。layout-final只签存储/类型，旧受影响栈界不直接继承。
- 初H024613旧未知错误码21断言失败、两轮Q独立bin漏接模块的编译失败及中间候选均保留；最终结果不与中间555执行/初Q相加。未进行本轮硬件操作，板仍旧debug未认证；原166/165及旧FAIL保持，接收延迟与完整验收未签。详报告168/手册1.173；原N台账关闭率约4.2%，不是代码完成度。

## 2026-10-29 参考失败只读诊断

- 原正式HIL离线入口的参考分支023434-bc7e86为15测试通过，无设备访问、未运行原时基套件；先前12测试结果保留、不相加。初023247-12428d的旧role8回执因build.rs漂移在设备前拒绝，未改清单或重建无关固件。
- 正式ReferenceReadDiagnostic 023540-8b66ca核对当前唯一ST-Link/COM6后退出0；仅两次固定读取，未打开串口/重发/烧录/复位/停核/冻结狗。两次UART错误14/软件溢出0/入环16，tag0/len15消息EC m-5367d261ed与line一致且稳定，但不等于原完整ECHO。DHCSR=0x01010001、freeze=0；所属OpenOCD主动终止/已wait，退出1如实保留。
- 现场将排查重点前移至接收/损坏行分派，不证明具体PE/FE/NE/ORE、原失败错误增量、同一epoch或丢字节根因。板仍普通debug、运行/喂狗未认证，166准入及旧FAIL不改判；无生产修改/构建/内核H/Q/静态重分析，完整验收仍未签。见报告167/手册1.172。

## 2026-10-29 参考 release 短测与 debug 准入停止

- 新批重新核对唯一ST-Link/COM6及原双ELF/149生产输入。正式release smoke020723_7e8613经flash020725校验下载/复位，五命令5/5；独立复位的framing020741_bcba67为五命令及八组帧通过，12片/14回复/2 line_drop，192合法与193拒绝恢复保持。启动横幅可见、隔离0行，不能证明损坏启动行的实机恢复分支。
- 清洁复位的release-health为FullHealth 31579 ms、165/165命令、零重试、82完整STAT、7周期健康/7样本，五角色/四心跳、wd=true及feeds80到200；错误/溢出/丢弃/告警均零。最小缓存空闲字为Idle108/command818/RX408/TX458/health778，仅本负载采样。离线重放serial.jsonl核对完整回复所有权及82/7/7，主机UTC不作目标频率或时延证据。
- debug经flash020844正式校验下载/复位后，smoke020842_57934d唯一写入ECHO admit-dc5663056eb74b9daa2366f81eeebed2，收到ERR unknown，退出1；五基本命令未写入，后两阶段未执行，无自动重试或失败后设备操作。MCU接收字节/错误计数未取得，根因未证实。仅离线生成实际ELF的UART计数/命令私有缓冲固定捕获计划。
- 原显式横幅FAIL及全部旧FAIL保留；板现为普通参考debug，实际运行/喂狗未认证，不能沿用release状态。无生产改动/新构建/内核H/Q/静态重分析；完整权限/FP/资源余量/压力/性能/故障/watchdog复位/1小时未签，仅N01原契约关闭。索引runs/mpu-reference-f411-channel/20261029-v1，详报告166/手册1.171。

## 2026-10-29 首参考 F411 停止与启动准入回归

- 当前唯一ST-Link/COM6正常父关系核验后，正式smoke014008_8abcf9以role11 release及1800 kHz执行Flash/RequireBootBanner；flash014010完成--verify下载，随后独立复位。首ReadLine为14 NUL+boot ok (F411)，严格字节检查失败、进程退出1、业务写入0；五后续阶段未执行，无自动复试。原样本归runs/mpu-reference-f411/20261029-v1，未据此归因MPU或调度。
- 随后仅离线修启动/业务边界，正式protocol020207-5031a7为108、health015045-51c5ca为77、framing015050-9c5246为46、image015112-21ac26为199检查通过，四套整数退出0且无硬件。协议初014942同样108通过，后只补两份实际AST输入的来源清单并重验，不相加成216种检查。新控制验证原始NUL不伪造横幅、一次性新ECHO/旧回复拒绝、关闭后与业务仍严格；RequireBootBanner及原期限不放宽。
- 初预检误读UTF-16 BOM日志的失败/初源保留，按BOM严格读取后复用原设备清单；未改原日志或重做设备探测。当前149生产输入和双ELF保持，未新构建/内核H/Q或静态重分析；离线套件仅为宿主夹具生成调用rustc。
- 板现为普通参考release，配置健康/watchdog启用，但本轮运行/喂狗未认证，已不是154旧无狗镜像。原横幅FAIL不改判，新工具未实机复验；旧FAIL和完整资源/权限/FP/压力/性能/故障/watchdog复位/1小时仍待验收。详报告165/手册1.170。

## 2026-10-29 正式参考验收工具离线验证

- image011821-5b4ce3为199项通过，八实际ELF及额外probe/audit、参考双profile用途互拒/坏回执/哈希与两个正式CLI的设备前拒绝/串口/正式flash stub边界；没有真实设备动作。health011518-2c56a4为77项通过，原六角色及新五角色/无CNC完整STAT、样本/截止/喂狗进展和拒绝均保留。
- framing012239-728502为46项通过，原八场景/192/193和失败停止、参考ERR unsupported/模式/完整编排及正式smoke设备stub；protocol013331-9f7adb为104项通过，参考严格串口边界及原可选Fake Bridge工具兼容。均是主机工具检查，协议仅调用rustc生成宿主夹具，不是内核H/Q/固件运行。
- 初image的Check.Name作用域、初framing依赖英文错误文本，以及初protocol传入不存在TrustedBuildMeta的失败均保留；前二修测试，后者实际worker退出后终止仍等待的外层wrapper并记录未知退出码，再用实际矩阵回执执行。坏初矩阵形状未用于成功执行。
- 协议012604的104检查虽完成，Start-Process对象ExitCode为null使归档初核拒绝；该结果/缺码记录保留，改用直接Diagnostics.Process句柄重验同一正式套件并取得整数退出码，不拼成208个不同检查。
- 当前参考双ELF/149源逐hash未变，163静态账复用，未新构建/执行内核H/Q/枚举/COM/烧录/复位；板仍154旧无watchdog故障镜像。旧FAIL、完整资源/权限/FP/压力/测量/性能/watchdog故障/1小时与N关闭状态不变，详报告164/手册1.169。

## 2026-10-29 四任务静态启动生命周期

- ordinary-release005713/debug005726通过当前run普通链2576/6812 B和首SVC校验56/428 B；lifecycle-release005950/debug010006核对实际父链/首SVC/debug窗口，13阶段MSP包络3636/7176 B，静态差额4556/1016 B不签运行余量。
- controls-release010252/debug010313共79模型拒绝通过（28/51），最终正向模型同值；含四image来源/回调/额外未知、表/BASEPRI/SP、父链/涂色、首SVC重基、错误硬件/NMI/预算/双UART及debug恢复/禁中断辅助。645屏蔽节点、19嵌套恢复分支有当前依据，非CPU/压力次数。
- 初ordinary-release005644的survey模块名冲突和controls-release010238括号语法失败原入口/stderr保留，未运行固件。原双ELF/149输入不变，无新生产/构建/Rust H/Q/F；板仍154旧故障固件、watchdog关闭，全部旧FAIL及完整N/K保持。详报告163/资源73/手册1.168。

## 2026-10-29 参考运行期MSP与启动前沿

- runs/mpu-reference-msp/20261029-v1的runtime-release003038/debug003120通过当前六普通C根；entries-release003832/debug003905通过当前异常汇编/向量/单UART策略及七阶段条件运行期MSP1800/5372 B。21+62+10+10=103项分析拒绝通过，不是CPU竞争或实机执行。
- frontier-release004427用同一分析器/100000工作限额，在21333步、pending=0收敛；旧111调用均保留并增加至114、解码3855增至4082地址，局部368 B且初始化间接调用仍未闭合。原20000步图保持，debug九前沿另存。完整启动/MSP/运行余量未接受，不用旧生命周期替代。
- 未新执行生产构建/Rust H/Q/设备操作；149输入和实际双ELF复核复用，160-161基本PSP不重分析。板仍154旧无watchdog故障镜像，所有旧FAIL保留；必选覆盖/参考测量/性能/压力/watchdog/1小时及完整N/K仍未签。详报告162/资源72/手册1.167。

## 2026-10-29 新参考命令PSP与枚举复核

- runs/mpu-reference-command/20261029-v1/review-20261029-001559在未变role11原生双ELF/149输入上通过：16点/14族/36参数，debug实际16构造/36参数，release13个Display常量站点/六个Record调用；实际四Display目标、默认格式和全部普通链成立。
- reference_handle的debug+168表由当前12 B Result的Err标签17/错误字段偏移1、parse_command真实调用/栈结果与相等分支/索引投影重新核对，五个ParseError变体全收费；不直接用旧handle+174或把未知填0。命令普通884/2972 B，基本PSP960/3048 B，4064 B可用量内的差额3104/1016 B非余量接受。
- controls-20261029-001952的28当前命令控制及4枚举来源控制通过，共32模型拒绝，不是CPU交错。原001247已核对生产者却仍因旧五目标formatter断言失败，原输出/源码保留；当前四目标精确域由实际生产者决定，不放宽参数/编译字节/默认格式。
- 160其余四基本根及布局/owner按同ELF/原始100产物和当前来源复核复用，未新分析或新执行构建/Rust H/Q/F。完整MSP/运行余量、测量身份/性能/准确度/真实压力/watchdog/1小时及必选N/K未签；板仍为154旧专用无watchdog故障镜像，旧FAIL保持，详报告161/资源71/手册1.166。

## 2026-10-29 参考原生资源复核

- 批次runs/mpu-reference-resource/20261028-v1沿报告158双role11实际ELF/149输入，未新构建。原生图每profile20根，release218/debug3163函数；survey223157的布局/14 owner/四状态ABI/实际PendSV/RX-TX通过。Flash123156/347756 B，内核静态27864/27996 B，owner25972 B，其余1892/2024 B；CNC rings1312 B及Sender32 KiB预留保持。
- direct223501取得Idle基本PSP116/376 B与六反例拒绝；原生RX428/1736、TX212/1688 B。health20261029-000004重新核对十点/72参数，健康基本PSP1136/3712 B；health-controls000138原十六拒绝通过。均为有条件静态链，不计CPU交错、运行峰值或接受余量；命令/完整MSP仍未知。
- 初survey223109因误要求每T Bootstrap DIE保留而拒绝；健康223733/223828依赖旧无用CNC构造清单/绑定而拒绝，235719/235836漏收new_display，后者诊断13参数而pending为空。最终从当前ELF完整收集构造器并保留原严格类型/指令/字面量/接收者判据，未放宽参数/容量；五失败回执、源码与stderr保持，不当固件运行失败。
- 159的399输入/94产物逐hash复核复用，未新跑Rust H/Q、Python通用栈套件、兼容矩阵或设备操作。板仍为154旧专用故障镜像/watchdog关闭，旧FAIL/资源余量/性能/参考测量身份/实际权限/故障/watchdog/长稳及完整N/K未签；详报告160/资源70/手册1.165。

## 2026-10-28 四真实任务参考CPU验证

- Q reference-app host时钟debug20261028-221922-b867a7/release20261028-222004-1f2a6c各两个独立进程通过；完整ELF B3273AE592E9E1B97025F18F8A9B30856E500A804E42805E757D034EBCD4AA05及5F4B87263A405B41099F3B0F9EA326071C0793EB59165C157414B118A025F946。四实际生产worker/共享生产启动、kernel/task、真实SVC/PendSV/MPU及测试设备，17步/23可靠记录，基础/错误/边界/双客户端RX统计/健康及pending已取得有限证据。
- host20261028-221940-a5784f为544执行/526不同名称、151输入通过；新增reference_cases四纯用例。实际正式解析函数144控制通过（四原文接受/140拒绝），见runs/mpu-reference-cpu/20261028-v1/parser-controls.json。首次直接调用被ExecutionPolicy阻止，未启动测试；Bypass子进程单次执行上述控制，不算两次测试。
- 原配置定向Q debug20261028-222103-7124e6为command-worker及protected-startup0/6三进程通过；默认完整矩阵、调度、多板及Python栈审计未重跑。参考F411报告158双构建149输入/实际ELF逐项匹配复用，未新构建或烧录；当前399不同来源及94产物摘要在同批summary.json。
- 原失败221617-4432f8：Handler观察器读取当前guard触发实际MemManage/MMFAR20019000，改读实际MPU区域并恢复RNR，不关闭保护。221803-05f667：普通0通过而pending1被自加≤1 tick假设拒绝；最终pending首tick2，以零新请求/零任务SVC/初始现场证明既有PendSV执行，生产调度/阶段期限不改。两原始失败、ELF和源码快照保留，不改判。
- 本轮无硬件枚举、串口、烧录/复位。Q测试I/O和额外观察器不签目标栈/微秒性能、物理IRQ/LED/PWM/watchdog复位；无参考F411/故障矩阵/长稳证据。板仍为154旧专用无watchdog故障镜像，旧host健康进度/151回绕/首格UDF FAIL及完整N/K未签保持，详报告159。

## 2026-10-28 四任务参考构建与离线验证

- 首次host214403-a21220因新测试将泛型N数组与固定4数组直接比较而编译失败，原日志/源hash保留；改为切片比较后，正式214505-052d4a为540执行/522不同名称通过。新增reference_boot套件7执行含五项发布/规划测试与两核心内联项；共享参考启动214611-f1a169另10项host doubles通过，不作ARM内存原子性或CPU证据。
- 新protected-reference release214354-c20a71/debug214516-9eee4d正式构建通过，完整ELF为A5E7C381DB83682519593DDEBAF21ABD77B77F93E4421425CD8CCD4EA332856D、7482515B6925229E30EB7347E38B263C25A83839B030F89742FB4A76C6E244AD。旧protected-app release214700-57a397兼容构建通过，ELF1C3BB576A015FB05603BC8EEBE9CF8E44BD7357D826669910B8CA31610EE3601。
- 身份214821-6c872d为59检查/两个实际参考ELF通过；包括58种合成合法组合、参考错误板型/flags/variant/用途拒绝，实际四入口/启动/SVC存在、无旧APP/Sender/probe入口。首次子进程命令缺ExecutionPolicy时脚本未启动，不计测试执行；正确正式调用结果另存。
- runs/mpu-reference-build/20261028-v1/boundaries-20261028-214954-39198f的5项拒绝通过：不支持板、probe参数、旧CNC smoke和默认专用HIL均拒绝参考配置，设备启动tripwire未触发。没有新QEMU或硬件枚举/串口/烧录/复位，板仍是154旧专用故障镜像/watchdog关闭；CPU权限、栈/性能、实际watchdog及长稳未签。
- 旧host健康进度、151时基和首格UDF FAIL保持。当前是四任务配置编译/生产纯规划/host doubles与静态ELF证据，不关闭完整N/K；详报告158。

## 2026-10-28 无Sender参考命令与旧配置回归

- 正式host20261028-212907-8582d2为532执行/516不同名称通过；命令套件19执行，原12保留，新增七个参考行为测试。Io-only测试类型没有SenderIo，验证保留命令、完整CNC词/未知GRBL拒绝、实际任务列表STAT、RX未知/权限错误、列表越界、背压不重执、8条批次/休眠、192 B ECHO及坏长度/UTF-8。
- 正式QEMU command-worker的host时钟debug20261028-213003-55def2与release20261028-213119-e4e803各一个CPU进程通过；真实MPU/生产SVC、五真实worker/原授权/动态pid2-6、16步旧CNC测试I/O协议和健康执行。不是新四任务、完整Q矩阵、物理UART/watchdog或微秒指标；旧host联合健康进度FAIL保持。
- F411原protected-app release20261028_212918_87b908及debug20261028_213013_68ac54仅构建通过，完整ELF为6716664D5CFB1C6B451415F9227098EEF5C1D0D82F6116B3382775DF27965FB8和B3BCBDFFF9CFA7FC9FEA04123325A59EA716B2CAFED10F302D8F8F31D21BE28D。不是protected-reference入口或实机运行，旧固定ELF栈合同不自动继承。
- 无新设备枚举、串口、烧录/复位或多板/性能/长稳。板仍保留154旧专用故障镜像/watchdog关闭；旧三十格只保留原输入适用性，不标当前候选通过。完整N/K仍未签，151时基FAIL及外部准确度限制保持，详报告157。

## 2026-10-28 四任务参考清单宿主验证

- 正式run_host_tests.ps1执行runs/host-tests/20261028-211413-8b9b10，525执行/509不同名称通过、exit0，146项来源哈希。新reference_app_config套件8执行，其中六个清单测试、两个复用核心内联测试；旧CNC宿主测试未删除或改为跳过。
- 独立预期表遍历全部840种合法四TaskId分配，核对每角色/全部对象/27种权限、未分配任务零授权、旧CNC三个句柄InvalidHandle；另核对单UART、两客户端RX统计RPC、健康成员/唯一manager、无效/重复身份拒绝。
- 五通道28槽/9824 B有效载荷在原MessageBank中分别填满并拒绝额外提交，四域地址/栈/32 B guard/零原型权限与host ImageLayout核对。host类型布局不是ARM链接、真实初始化或PSP/MSP水位证据。
- 未执行新native/QEMU/设备枚举/串口/烧录/复位。配置尚未接正常入口/BSP/固件身份，不能记新保护APP运行通过；板仍为154旧专用故障镜像/watchdog关闭，旧host健康进度与151时基FAIL保持，N25未关闭，详报告156。

## 2026-10-28 修正版隔离矩阵完整离线复验

- 正式build-20261028-203932-0463e7完成34构建：活动SP修正版30专用release及normal/timing双profile4个；后4个完整ELF仍与原基线相同。未新执行Rust宿主、QEMU或运行栈审计，不把构建算硬件执行。
- 观察20261028-205435-ef0bc9为13模型/30实际ELF，matrix_complete=true；用途20261028-205445-5b5a6f为2模型/30实际ELF/7拒绝；编排20261028-205455-b44184为11项，均通过且hardware_access=false。共享38项仅按未变源复用原样本。
- 独立Capstone/ELF审查20261028-205644-a228c4核对34回执/完整消费源/固件，30入口均在MRS CONTROL/IPSR后用MOV活动SP，无MRS PSP；4普通/测量ELF保持原哈希。summary SHA256 45AD2C6350E01E65A1DDE2A0470E2EE33E1351EBED42367E46FF01DA7DC34F7B，原始反汇编保留。
- 无新枚举/开串口/烧录/复位；板仍保留报告154旧专用故障镜像、watchdog关闭，首格UDF FAIL不改判。实际隔离/10秒停机、资源/性能/FP/压力/watchdog/1小时未签。
- 用户批准CNC转可选是范围决定，不是新增PASS。仅N01原契约关闭；新参考配置尚待冻结，旧host健康进度与151自然回绕FAIL不自动豁免，详手册0.0/11.13和报告155。

## 2026-10-28 五角色隔离正式HIL首格失败与离线修正

- 初版最终离线202308-52f28b为13模型/30实际ELF、202318-efb735为11编排、201831-63bdc9共享HIL38项、202131-c2db4c为2模型/30 ELF/7拒绝通过；不计CPU。早期解析器结构类型、测试run名称/AST白名单/外层PS退出码错误样本保留；旧连续SCB字段与DHCSR完全相等版本不作为最终观察合同依据。
- 用户确认独立板无外接设备及测试授权后，run-20261028-202552-085092仅执行command/peer-read。HIL202559-e39c81核对唯一ST-Link/COM6父关系、正式verify、137640 B全Flash匹配、独立软件复位/向量/debug恢复；RAM与406 B串口均为exception6/CFSR0x10000、PC0x0801bfe6的UDF前置失败点。不是目标LDR的MemManage，整批FAIL停止，后29格未执行、未自动恢复普通APP。
- 首记录trace创建5；源码Idle独立初始化后trace清零，不产生第六个APP创建事件。夹具MRS PSP改MOV活动SP，协议v2计五次APP创建，未更改生产内核或放宽故障类型/地址/PC/时限。新202942-90c2ff代表镜像正式构建通过，ELF A6BD04901E24724664C982AC6E042E445F2F0647B8C70A75B291F319CCB614E7；源清单只变stimulus.rs。独立复核203217-b7c963确认UDF现场、串口、退出及新旧指令；前置MRS返回值未直接采样。
- 当前v2离线203058-710d14为13模型/30合成变体/1实际ELF，203108-688cdb为11编排通过；完整矩阵false，新镜像未烧录。全部所属进程已退出，未知进程树false，板保留旧专用故障固件停机、watchdog未启用。完整30格须重建并另开批次，原FAIL不改判。
- 无新Rust宿主/QEMU/普通native重建；当前改动限定专用夹具与HIL，旧原生产源按哈希范围复用，不宣称完整1.2、K02/K03/K14或任何新N关闭。151时基及旧host联合FAIL保持，仅N01关闭，详报告154。

## 2026-10-28 五角色隔离专用镜像离线检查

- 正式批次build-20261028-191945-fa6352共34构建通过：30专用release及normal/timing双profile4个。后4个完整ELF与E9969561/67E66C3A/FDA87385/0A617F62原全哈希相同。首次191220-f4ff45因Sender scratch层级错误编译失败，日志/回执/源hash保留；初始锁归档，最终47 registry项与根锁版本/source/checksum一致。
- host191541-8ac2c7为517执行/503不同名称通过；身份192505-801b50为54检查/1真实专用ELF通过，含57合成合法组合。app-isolation-tests/20261028-193406-371c5c为2模型测试、30实际ELF的描述/布局/DWARF/真实指令和7用途拒绝通过；CLI设备stub未触发。不把离线故障预期计硬件结果。
- 索引runs/mpu-app-isolation-offline/20261028-193825-fea436/summary.json，259当前输入/400产物及原始构建/测试记录。新夹具未烧录、未枚举设备/开串口/复位；未新执行Q或Python栈审计。板态沿152普通role7结束未认证状态。
- 仅交专用固件离线前置，30格hardware_access/isolation/stable_halt均false；正式HIL显式适配、当次专用故障确认和至少10秒非停核观察尚待完成，默认HIL仍拒绝role10。完整K02/K03/K14、资源/性能/FP/压力/watchdog/1小时及完整1.2未签，旧host联合FAIL及时基FAIL保持，仅N01关闭，详报告153。

## 2026-10-28 正常保护APP组帧与错误恢复

- 当前组帧离线184902-395ec1为41项，镜像/实际CLI184939-c01037为79项，均通过。初版nonce大小写、旧C#编译器、Cli别名冲突三个工具FAIL保留；40项旧版本及源修改重叠的镜像旧79 PASS不作当前冻结源依据。无新Rust H/Q/native构建。
- 本轮确认普通APP连接/安全与烧录复位后，185537-270856复核唯一ST-Link/COM6在线父关系，正式smoke/flash --verify恢复正常role7 E9969561682D4F09F4A245AD9B4B67C0486620E3510648EA3090A02B0E1CF77D。正常smoke20261028_185541_ba456c_f411-nucleo五命令及八场景一次通过，无重试。
- 八场景192/193 B、分合片、空行/CR、00/7f/80既有过滤、四解析错误和溢出恢复，实际12片段/14业务回复/2次line_drop；残行PING无PONG。末STAT头部line_drop=2/cmd_drop=0，不签完整健康。启动首行混有复位前残片，原样保留、不冒充干净启动或权限证据。
- 独立重放索引runs/mpu-app-framing-review/20261028-185828-9b546b/summary.json，174输入/920产物，绑定当前源码、授权/端点、正式flash及实际字节/接收行；不调用产品validator。全部子进程已退出，未知进程树false，板保留普通role7，结束运行态未另认证。
- 仅退出本批正常组帧F子项；完整协议/五任务权限/跨域拒绝、资源/性能/压力/watchdog故障/1小时与完整1.2未签，旧host联合FAIL和151自然回绕FAIL保持，仅N01关闭，详报告152。

## 2026-10-28 受控复位拒绝与自然回绕观察失败

- 边界离线172800-d66a4e为13项、误差预算173555-ff43f6为10项，原编排release172936-9f2956/debug173024-909225各38项通过。无新Rust H/Q/native构建，生产和实际ELF未变；运行绑定输入未被编辑。
- 正式F411两轮均核对当前唯一探针/COM6、正式烧录、145492 B全Flash匹配及独立新epoch。173220-8c4ae3 controlled-reset-v1通过：旧CNT2750429、新CNT107465，两侧配置有效，普通连续性拒绝区间。仅签此次受控复位拒绝。
- 173317-89445c natural-wrap-v1失败：前276次有效，index276第277次完整读取104.7922 ms超过100 ms；前有效最大70.1627 ms，跨度2771.7889614秒，末CNT2817926429/coarse2687。未到TIM2回绕、无补样/重试/改阈值。主机读取时效不符不是内核故障证明，55次原始CYCCNT下降不替代TIM2或性能验收。
- 原始词/配置/时效/Flash/失败停止独立重放，索引runs/mpu-timing-boundary-review/20261028-183257-3c5eb2/summary.json，177输入/886产物共1063哈希复核；首版离线review外部路径错误183240-950fbe保留，修正后通过，不涉及硬件重跑。两observer退出，未知进程树false，板保留role8，最终运行态未另认证。
- 用户无外部计时；10项条件误差预算不签物理准确度。自然回绕、完整校准/性能/资源/权限/FP/压力/watchdog故障/正常1小时与旧host联合FAIL均保持，完整1.2未签，仅N01关闭，详报告151/目标测量27-28。

## 2026-10-28 四种时基刺激实机与复位边界

- 当前24项夹具离线170851-5a2b17、原编排release170936-4c3c8f/debug171009-c21550各38通过；无新Rust H/Q/native构建。初版错误文案回归FAIL165831-412cd6、硬件观察地址错误170112-a33feb及调试干扰stopped失败170518-22aa66均保留；旧170454 WFI原程序成功不改写，但最终WFI接受暂停后由受控复位新批次取代。
- 修正后正式固定四case各一次：171056-206630 WFI16窗均1000 TIM2 tick/1个睡眠差；171119-23ad86 stopped2 tick/CNT差0；171146-9bea0a PSC84/CNT差1997且capture Failed；171220-5a826f sleep-gate16窗CNT差1..2/16睡眠差且Failed。每case两份稳定原始结果、实际向量/调试恢复和全Flash匹配；独立逐词/逐样本重放通过，不把8位Sleep差当完整时长。
- 正式恢复五任务role8测量固件171248-2f59f3，145492 B Flash全匹配、新epoch及17端点/34审查粗频率通过，区间约1014528.658..1014986.987 Hz。所有observer已退出，未知进程树false；板上保留测量固件，结束运行态未额外认证。
- 索引runs/mpu-timing-fixture-review/20261028-171457-fefa96/summary.json，180当前输入/2305产物哈希及独立replay，详报告150/目标测量26。仅退出这四具体硬件刺激，不签正常APP睡眠、回绕/复位/PC准确度/完整校准、性能/资源/权限/FP/压力/watchdog故障/1小时或旧host联合FAIL；完整1.2未签，仅N01关闭。

## 2026-10-28 四种时基刺激的离线交付

- 四种timing-probe release和正常/测量双profile共八个正式构建通过；四正常/测量完整ELF与139逐字节相同，夹具44项共享依赖版本/来源/checksum与根锁文件一致。中间锁/解码器回执保留，当前采用报告149最终八构建。
- host160737-665a82为515执行/501不同名称；身份162700-ed53b4为56检查/八实际ELF，配置163055-7ca38f为9检查；当前核心release162816-633183/debug162934-4ca3dd各66、编排release163216-136982/debug163404-6f01ff各38，全部离线通过。未新执行Q、Python80静态审计或硬件。
- 初版元数据复核误设身份55项而实际56项，原review-failure保留，不算固件故障。最终索引runs/mpu-timing-probe-offline/20261028-163751-9fcab5/summary.json，253当前输入/785产物哈希，详报告149。
- 本卡无端点枚举/串口/烧录/复位；四夹具未烧录，WFI/硬件拒绝及完整校准/性能仍false。现有HIL有意拒绝role9，下一卡先交正式执行/独立结果判定。148粗频率和旧full-v1失败、完整1.2及旧host联合FAIL保持，仅N01关闭。

## 2026-10-28 endpoint-v2首次有效粗频率观测

- 先冻结目标测量24的显式新协议，当前核心release153546-9a454c/debug153801-043cf7各66、编排release153641-acfa9c/debug153904-21274f各38项通过；包括旧v1原界、两侧坏字段/预算/顺序/夹取/量化/快慢停止/复位和51请求不重试，六个真实PS设备前拒绝，非132/76种CPU用例。
- 单次runs/mpu-timing-endpoint-v2/20261028-154013-775ee5完成端点/来源核对、正式verify烧录、145492 B Flash一致、freeze恢复和新epoch后，17端点/34审查/1445词全部通过新协议。P括号1.2704..2.8895 ms、审查最大37.2688 ms、整轮最大76.1376 ms、总窗口8.067242秒；相对PC频率区间约1014981.880..1015505.967 Hz完整在2%内。
- 原始Tcl词到结构记录、51读取到17轮关联、16相邻区间和首末Fraction已独立重放；索引runs/mpu-timing-endpoint-v2-review/20261028-154245-e71cca/summary.json及independent-replay.json，详报告148。observer退出，板上保留测量固件，结束运行态未额外认证。
- full_v1_accepted、完整校准/WFI/硬件拒绝/PC准确度、性能/资源/complete_goal仍false；旧v1失败、完整1.2及旧host联合FAIL保持，只有N01关闭。无生产修改、新Rust H/Q/native构建；下一卡转剩余校准刺激，不重做读取优化。

## 2026-10-28 固定只读诊断与合并后实机拒绝

- 先冻结目标测量22节，再执行runs/mpu-timing-diagnostic/20261028-151913-c83f36：63 RPC/303目标词，请求跨度0.3334821秒，无烧录/复位或counter-rate接受。传输基线0.3361..0.7642 ms、单CNT1.9045..2.9916 ms、原完整42.9457..46.6098 ms；不据此精确归因USB/驱动/调度内部成本。
- 合并前核心各48/编排各36项归档；按23节有序相邻合并后，当前核心release152302-2ca353/debug152329-abf2b7各50、编排release152409-8cd5c8/debug152436-a2ed35各36项通过。独立重放当前ELF有序42地址不变，17->16底层读，不计物理速度提升。
- 单次正式runs/mpu-timing-hil/20261028-152514-57d664重新核对端点、正式verify烧录、145492 B Flash一致、恢复freeze/resume和独立reset后，index0读回53.8429 ms按原50 ms拒绝，余16轮未读；observer已退出，没有重试挑样。测量ELF未变，结束运行态未认证。
- 当前索引runs/mpu-timing-coalesced/20261028-152712-b54031/summary.json及诊断父索引，详报告147。无生产修改/新Rust H/Q/native，尚无接受频率；完整1.2、校准/WFI/硬件拒绝/性能/资源/权限/FP/压力/watchdog/1小时及旧host联合FAIL保持，仅N01关闭。

## 2026-10-28 首次时基实机与读回超限

- 当次授权后唯一ST-Link与COM6在线父绑定成立。144913-d3c6fe在PnP查询20秒超时停止，未烧录/复位，所属进程树已终止；原失败保留。
- 145742-dc1e0f烧录、145492 B全Flash匹配及17轮程序退出0；复核发现GetTickCount64的15.625 ms分辨率未计入区间，撤回频率接受，原样本不改写。复核runs/mpu-timing-clock-review/20261028-150142-6ae60d。
- 最终核心release150222-b7e7e6/debug150305-a827a6各41项、编排release150316-473cf0/debug150345-3ce88b各33项通过；含实际归档ELF与模拟协议/进程，不计不同CPU用例；无新Rust H/Q/native构建。
- QPC100 ns修正后的150421-a9086c正式烧录/全Flash匹配、恢复freeze/resume和独立reset成立；index0-13读回33.1776..37.7261 ms，index14为52.9187 ms，按原50 ms停止，15/16未读，无接受频率。observer已退出，无新附着/重试挑样；板上保留测量固件，最终运行态未另认证。
- 本批索引runs/mpu-timing-hil-validation/20261028-150626-c5f31a/summary.json，详报告146。完整物理校准/性能/资源/权限/FP/压力/watchdog故障/1小时及旧host联合FAIL保持，只有N01关闭；不能把主机读回超限推断成内核性能失败。

## 2026-10-28 HIL进程失败回归

- 先在103259-158b6e复现25项中2错误：Popen启动失败与taskkill超时路径缺少阶段回执；属于主机编排模型，不是固件故障。旧源/日志保留。
- 最终release103556-3910e1、debug103715-7190e6各29项通过，0失败/错误；28项中间版103440-de6da8保留原范围。含模拟终止/存活/未知树禁止后续命令及原正式PS前置拒绝，不执行真实taskkill或设备动作。
- 无生产/H/Q/native/硬件执行；核心35项未重跑，不能拼全量通过。实际模式仍待当次安全确认后首次运行，完整1.2及原未验项/旧host联合FAIL保持，仅N01关闭。证据runs/timing-hil-tests对应目录，详报告145。

## 2026-10-28 正式时基HIL编排离线验证

- 测量release/debug各23项编排离线检查通过，产物runs/timing-hil-tests/20261028-102236-611e7e及102431-3aa88e。含实际ELF/源/工具预检、正式PS三个无设备拒绝分支，以及模拟阶段/命令/清理/进程/socket行为；不是46种CPU或实际硬件用例。
- 原14/21测试样本保留，不回填最终版本；本机OpenOCD help及PS语法仅有终端观察，不冒称持久化原始日志/实机执行。143父seal176输入复核在文档更新前通过，不递归签N25。
- 无生产/固件构建/H/Q/板卡访问。正式模式尚未首次实机，安全/端点确认后执行；物理校准/性能/资源/权限/FP/分类压力/watchdog故障/1小时与旧host联合FAIL保持，只有N01关闭。范围详报告144/目标测量20。

## 2026-10-28 有界只读时基核心离线验证

- 142静态前置封存及独立验证319输入/409产物通过，发生在本批文档修改前；不递归签N25。
- 当前测量release/debug各35项离线检查通过：30协议/区间/模拟采集，5实际ELF/变异；跨profile重复不算70种CPU用例。最终两读计划各152输入通过，普通role7准备退出1拒绝。
- 证据runs/timing-calibration-tests/20261028-095933-e25bb5、100010-8d895c及preparation/100053-95093e、100058-8edc71、100108-0dab6b。一次Windows路径规范化前置拒绝保留，不是固件故障，范围见报告143。
- 无新Rust H/Q/固件构建/硬件执行；相对PC的2%粗核查不等完整校准或性能。实际频率/WFI/硬件拒绝、完整资源/压力/性能/watchdog故障/1小时和旧host联合FAIL未签，只有N01关闭。

## 2026-10-28 当前启动生命周期及支持静态预算

- 当前正常/测量四ELF普通run均release2768/debug7156 B，debug可中断5088 B，首SVC校验56/428 B；16阶段MSP生命周期均3828/7576 B。原8192 B内差额不等于接受余量。
- 最终正常生命周期092700-cdc29f、测量092839-cb6e86及092404-54eed0测量控制通过；31原启动/48当前模型拒绝，不是CPU执行。四次适配拒绝和一次未检出前缀变异保留原源码/原始日志，补前缀检查后重验，不判固件故障。
- 与141基本PSP/140运行及实际四ELF几何汇合，冻结支持包络上界差<=64 B，七状态4088 B、静态净增debug4092/release4096 B；只签原具体模型的静态测量前置，不签精确动态差、运行余量或完整资源。
- 141父seal在文档更新前复核356输入/513产物通过；本批无生产修改/H/Q/native/F。证据runs/mpu-timing-startup/20261028-v1，详报告142/资源69/目标测量18；下一卡物理校准先冻结协议与当次安全，完整1.2及全部原未验项/旧host联合FAIL保持，仅N01关闭。

## 2026-10-28 六基本PSP与当前启动前沿

- 当前四个既有正常/测量ELF各六基本PSP经八个正向离线进程重验；release测量仅Idle116->144 B，其他五任务428/212/1136/1216/1624 B不变；debug两版均376/1736/1688/3712/3472/3952 B。不改512 B Idle/原guard/容量。
- 测量版direct/health/command/Sender分别52/16/28/37拒绝及Sender3正向模型控制通过；正常版未新跑拒绝。三次适配失败及各实际源码版本/原始日志保留，不签统一最后分析器全量通过。
- 启动前沿进程退出0：正常release/debug1/9、测量2/10个未解析函数，新增计时配置枚举；debug各一初始化器间接边，run局部56/112 B未变不是整链证明。启动16阶段/完整新增预算/余量未签。
- 140父seal在文档更新前复核193输入/268产物通过；无生产修改、新构建/H/Q/硬件。证据runs/mpu-timing-lifecycle/20261028-v1，详报告141/资源68/目标测量17；完整1.2及全部原未验项/旧host联合FAIL保持，仅N01关闭。

## 2026-10-28 当前运行父链与实际入口的条件预算

- runs/mpu-timing-parents/20261028-v1最终四分析入口退出0，队列/debug运行/release运行/入口分别30/124/44/32次模型拒绝执行，套件有重叠，不计为不同CPU用例。原适配拒绝与入口变异控制失败保留源码/终端观察摘录，最终执行有原始stdout/stderr及回执。
- debug入队188->236、选取276->300 B；SVC两profile普通上界均增加16 B。release SysTick620->668、切换136->200 B，含内联捕获；其余列明运行根无变化，不表示逐动态路径无新增开销。
- 四实际ELF入口/向量/PendSV与生产支持IRQ策略重验，九正常链加致命重基共十阶段的条件上界差均<=64 B；运行包络debug5372->5388、release1800->1816 B。启动16阶段、六PSP、完整新增64 B及运行余量未签。
- 未改生产源/构建，无新H/Q/native/硬件执行；139原记录及父seal保留，四构建消费源逐hash核对，未重跑其H511/Q0/6。不关闭完整1.2、权限/FP/压力/性能/watchdog故障/1小时或旧host联合FAIL，仅N01关闭。详报告140/资源67/目标测量16。

## 2026-10-28 有限观察子链上限与父帧筛查

- H/065105-2059b4：511执行/497不同名、140输入/Python80，独立启动065408-3c638c的10项及四个当前native通过。四项新纯检查不算CPU竞争/实机时间；正常ALLOC与138相同。
- 测量Q/065202-e6dd7d、065358-e2dff3两profile各正常0/待决6、174当前输入通过，五worker/原16步/既有pending/冻结/守恒/零待决/full_scans=0保留；缓存最小69/108字、MSP缓存7284/3560 B，不签原生最坏界或微秒性能。
- debug tick由96降至64 B，所有可解析独立观察子链<=64 B；release后端tick_at60 B不含调用者内联捕获。实际父帧push96->144、pop72->96、dispatch288->312 B，选定帧筛查96/80/64/72 B不是完整峰值差或溢出证明；完整父链增量与SVC5/1未知边未签。
- 静态4088 B/净增debug4092、release4096 B不变。中间72 B布局及功能样本原构建/配置/图保留；原完整Q按四个被排除源复核复用、未重跑，调度/多板/Bench与工具未重跑，不拼全量PASS。
- 证据runs/mpu-timing-conservation/20261028-v1，详报告139。无硬件访问，下一卡仅实际父链/原峰值/支持前缀与内联/未知边，不重复有限子链；完整1.2及所有原未验项保持，仅N01关闭。

## 2026-10-28 两条就绪子链收敛与tick剩余预算

- 先封存137的317输入/1799产物，完整性通过但资源拒绝签收，未改写旧失败。当前H/063102-c4b57c为507执行/493不同名、140输入/Python80，启动063255-39b9ec为10项；两个新增纯参考检查不算实机竞争。
- 四个正常/测量native通过；正常双profile全部ALLOC与137相同。测量Q/063052-5f78e7、063138-0be848两profile各启动0/6、174当前输入通过，五角色/原16步/既有pending/零待决/守恒/full_scans=0保留；缓存最小69/108字，无警戒，不签物理时延。
- 实际selected/valid_svc两profile56/56 B，debug原96/88 B降低；tick由104降到96 B，窗口80+16仍超64，完整增量拒绝签收。mask仍debug56/56、release56/60 B；状态4088 B、净增debug4092/release4096 B。
- 中间tick128/120/104/112和size优化mask292 B候选原ELF/配置/图保留，未当功能通过；最终恢复原只读守恒和优化3。非测量完整Q按三个未编译源排除证明复核复用，未重跑41/161；调度、多板/Bench及工具检查未重跑。
- 证据runs/mpu-timing-ready/20261028-v1，详报告138。全程无硬件访问；下一卡仅窗口96 B及父链/内联/SVC未知边，完整1.2及所有原未验项目保持，仅N01关闭。

## 2026-10-28 debug测量功能恢复与mask子链

- 最终H/055559-e75cb2：505执行/491不同名、140输入/Python80通过，12项新增纯检查；启动055614-96c973为10项。四个正常/测量native构建通过，其他板/Bench未重跑。
- 非测量完整instruction Q/051427-b39754、052629-c0eb2a各41组161次/174输入通过；后仅两个cfg排除的测量文件变动，按开关/其余源及全部实际ELF无后端/夹具符号复核复用，未重跑。测量Q/055720-434e72、055755-6ddf15各启动0/6两次、174当前输入通过：五角色/守恒/零待决/既有pending，full_scans=0，缓存最小69/108字均大于64；不签实时SP、MPU完整矩阵或物理时延。
- 调度contract双profile各13确定性+1真实闭环、contract_gaps=0通过，12个未知mpu-timing cfg警告保留；negative-test-io指定E0080编译拒绝通过。无硬件操作。
- 实际mask链debug56/56、release56/60 B，含24 B包装；debug tick/selected/valid_svc仍104/96/88 B，完整64 B增量拒绝签收。七符号4088 B，静态净增release4096/debug4092 B，不以子链替代完整资源。
- 初授权丢失/类型推断/零周期测试/夹具整栈扫描/LTO闭包128 B等失败和中间结果均保留，详报告137。证据runs/mpu-timing-stack/20261028-v1；完整1.2、校准/权限/FP/压力/watchdog故障/1小时及旧host联合FAIL不关闭，仅N01关闭。

## 2026-10-28 实验钩子release功能与debug失败

- host-tests/20261028-040807-cc3f94：493执行/479不同名、140输入，14项窗口新增/Python80通过；独立040936-b9a415启动10项通过。四个F411双测量/双正常构建通过；其他板/Bench和完整默认Q未重跑。
- 非测量Q instruction debug/041225-0b52d9、release/041350-363a4a各4组5次/171输入通过。测量release/041140-65888c在真实MPU五worker中记录456 SVC/70阻塞/4320 mask、83发布/选择/响应起始/完成，五角色/零待决/守恒；计数源是测试序列，target_timing=false，不是F411微秒或钩子FP验证。
- 测量debug/040203-0e47d9同源失败，失败陷阱定位Sender服务配置错误退出118行；初二次panic MemFault、诊断BKPT HardFault及临时错误输出均保留。首三个编译/Flash失败未覆盖；release中间通过不计最终输入通过。具体路径/范围见报告136。
- 七符号4088 B、内核静态净增4096 B。实际debug mask before/begin/take/end局部帧88/88/160/200 B，另有包装24 B/下层调用，明确违反新增链64 B；图未知不填0。资源拒绝签收，Idle栈破坏为待验证风险而非唯一根因。
- 证据runs/mpu-timing-hooks/20261028-v1；无硬件访问或烧录。测量版本不进入实机，完整资源/权限/FP/分类压力/物理时延/watchdog故障/1小时和旧host联合FAIL保持，仅N01关闭。

## 2026-10-28 有界运行时基与异常抢占

- 最终host-tests/20261028-024239-ada2db：479执行/465不同名、138输入，新增19项时基，Python80通过；独立启动host-tests/20261028-025642-1c3982为10项通过。两小时轨迹为7200000次纯逻辑检查点，不是长稳或硬件时间。
- 首H/20261028-023725-b3cb7d在时基组16通过/1失败，先触发Gap而原断言要求Interrupted；原源码/日志保留initial和正式run。新测试精确检查先触发的Gap，另加夹取间Interrupted刺激；补强写者/初始化失败不可清除。中间native及单组Q保留，不覆盖为最终结果。
- Q instruction debug/20261028-024928-c04c2e、release/025347-0058a8各5组6次/165输入通过，含组件、core、protected-startup仅0/6、MSP和FP；组件4 SysTick/1 SVC真实抢占采用可信测试I/O，未启用MPU或证明DWT/TIM2。完整默认新增为41组161次，本轮未全跑。
- offline-20261028-025337-3ae748：六个F411正式构建、50身份/79来源/17时钟工具通过；其他板未重跑。当前102协议/64健康按消费源复核复用、未重跑，无新设备动作。测量Flash138952/403412 B、内核静态27952/28076 B；64/12/4记录合80 B，非测量均无。统计未接，4056 B仅下界、余40 B，完整4096/64 B和实际时延未签。
- 证据runs/mpu-timing-epoch/20261028-v1、报告135/资源62。无烧录/硬件校准；SVC/mask/ready/窗口、完整资源/FP/权限/压力/watchdog故障/1小时及旧host联合FAIL保持，仅N01关闭。

## 2026-10-28 独立测量身份与计数器启动离线检查

- runs/mpu-timing-clock/20261028-v1/offline-20261028-015118-3756ff：正式11构建通过，双测量/双正常及七兼容；10非法配置按预期拒绝。55身份/89来源、102协议/64健康/17时钟工具检查均通过，无设备访问或烧录。
- 正式host-tests/20261028-015816-d32f8e退出0，460执行/446不同名、136输入、Python80通过；新增17个配置/轮询测试，原38纯核心保持。独立特征启动host-tests/20261028-015915-a44dc2为10项host doubles，通过计时失败在SysTick配置和任务发布前截断；不将其当硬件计数器运行。
- 双测量ELF记录各64 B，Flash138464/400488 B、内核静态27936/28060 B；原统计3976 B尚未接入，4040 B只是下界，完整4096/64 B、运行时戳/钩子和目标时延未签。正常及七兼容无计时记录；新正常release的ALLOC与旧相同，debug不同，不用相同段大小继承debug预算。
- 首编排offline-20261028-015055-8b21e6因本地PS函数被Get-Process别名遮蔽而停止，新build未执行；原脚本和失败result保留，更名后新run。首次audit提前读取仍活编排的未生成result而失败，无审计结果、无重启；tool-observations保留，均不是固件失败。
- instruction Q debug/qemu-mpu/20261028-014737-7229c7、release/20261028-020147-fe9dec各40组160次、163输入通过；均未启用测量feature，不证明F411时基。共享cfg未在Q Cargo声明的编译警告保留，未把未启用分支当测量CPU覆盖。最终审计逐source/hash复核；正常release全部ALLOC/PT_LOAD地址/字节同旧，debug仅.rodata不同。旧host联合FAIL及完整N02-N25保持。

## 2026-10-28 计时核心宿主与ARM几何

- 最终正式run_host_tests -StackAuditPython样本runs/host-tests/20261028-011825-29ec33退出0：Rust443执行/429不同名、134消费输入，新增计时38项，Python80/零失败。两前版011140-ca380f/011623-b193b3为434/441，源码/测试对应快照保留，不当当前38项证据；三轮均无执行失败。
- 新38项验证mask嵌套/发布待决/不重复提交，SVC分类、未知操作/粘滞拒绝、量化向上/周期回绕/长跨度拒绝、16桶区间、就绪重复/再抢占合并/截止/取消/代数/未完成与零样本覆盖。10000轮与10000交错事件为纯模型，独立参考队列时间线核对五角色计数/最大值，不计CPU竞争或F时延。
- 当前ARM thumbv7em-none-eabihf no_std对象编译/符号尺寸核对通过：SVC2424 B、六mask各112 B、Ready880 B，合计3976 B/8对齐；对象不是产品固件、没有CPU执行。4096中仅余120 B，后续时钟/控制状态及新增≤64 B栈未签。
- 证据runs/mpu-timing-core/20261028-v1；原正常135输入/双ELF及适用Q/工具按消费源复核，不重跑native/Q/硬件。新增纯模块未接入task::mod/SVC/PendSV/BSP，无Flash/权限或性能声明。报告133/资源60/目标测量9节；完整N02-N25、实际时延/权限/分类压力/watchdog故障/1小时及host联合FAIL保持，仅N01关闭。

## 2026-10-28 正常双ELF测量边界与链接机制

- runs/mpu-measurement-entry/20261028-v1：12纯映射/解码/敏感指令控制通过；正常双ELF/135输入匹配，完整$t/$d分区解码release41693/debug131567条。普通CPS均在两FFI，另五CPSID为四致命入口/paint拒绝；静态直接调用点165/168与2/2，不当动态频率。
- 实际arm-none-eabi-gcc与rust-lld汇编/链接独立非固件控制，四个BL/尾跳到wrap/real的重定位通过；没有CPU执行。资源汇合核对三例2768 B与启动普通分配数值相同，不据此证明独占归因或运行峰值；4096/64 B仅为下一探针实现上限，非实测余量。
- 首inspect.py遮蔽标准库导致capstone循环导入，只有工具输出/原输入，未伪造原始日志；首runner在12项输出通过后ExitCode为null而停止，实际stdout/stderr/结果保留。保留输入后更名、等待同一进程前持有Handle，新12项/双ELF退出0；未重启活进程、未访问硬件或改固件。
- 旧H/Q/clock和102/64/81工具仅按消费输入复核复用，未重跑；本批没有新native/Flash/F样本。报告132/资源59/目标测量v1/TESTING136，完整N02-N25、运行余量/实际时延等未签，只有N01关闭。
- 首封存因工作区边界检查拒绝外部gcc/lld安装路径，退出1、无seal；原脚本/终结观察保留，核对原二进制hash并复制到本批tool-binaries后另封存。没有重跑控制/固件或改结果。

## 2026-10-28 正常release三负载PSP/MSP观测

- 新纯工具48读取/15四STATpeer检查通过，原H/Q/clock及102/64/81按消费源复核复用未重跑。准备时cookie ELF符号无st_size、字面量AST SafeGetValue失败的工具观察/源码保留；实际类型字段/专用.uninit四字节及结构化字面量提取修正，没有改固件。
- 原20261027-v1的正常60秒FullHealth通过，但baseline-resource-1退出1/unknown register xpsr，在读RAM前停止；冻结0恢复0/resume原始日志保持。核对0.12.0官方源码为xPSR后，仅修工具输入并新20261028-v1独立reset，不扩大时间/预算或把旧读器失败签通过。
- 当前授权探针/COM6父设备核对；同一正常8E489359.../135源暂停Flash137228 B/四段匹配、冻结恢复0。三负载接受串口区间无调试器，之后才暂停两遍固定RAM/恢复0/resume，无新Flash/生产修改/运动连接。
- 正常soak/000624_947acd：312/312命令、156完整STAT、13健康/13采样，61721 ms。满8192 B/69行Fake桥作业全部输出/确认、四明确拒绝及新$I完成后，soak/000832_1cff63 NoReset：75/75、37STAT、3/3、16760 ms，保留completed单行状态。四STAT压力000918-d372b7：十窗40/40完整帧，UART TX峰值1018 B/命令队列3，原1800 ms期限和零重放保持，不签全部阻塞或FullHealth时长。
- 三次MSP缓存/原始前缀均2768 B，轮次1968/1715/623、年龄21/10/32 tick、observer_boundary=false；借用0、每次58192 B双读一致，UART到暂停差5558/5715/4041 tick。各一次取得，无忙借用重采样。PSP基线/满字节后/压力：Idle80/80/80、命令1176/1176/1176、RX384/384/384、TX184/184/184、健康1008/952/952、Sender1216/1440/1224 B，缓存/原始前缀一致，未超支持静态界/原64字警戒。
- 证据runs/mpu-normal-watermarks/20261028-v1含旧v1，报告131/资源58。退出这三个正常release观测缺口，不签最坏峰值/debug实机、完整支持/余量、实际权限/分类压力/日志公平、目标时延/watchdog故障/1小时或host联合FAIL，仅N01关闭。

## 2026-10-27 实际正常六根及支持MSP阶段

- 同一正常release/debug 8E489359.../AC89ABDB...及135源、124原图/ELF/map复核，未重编固件、执行CPU/Rust宿主全套/Q或硬件。正常无审计context/layout描述，原图未知保持，具体合同单独输出，不搬旧地址或成本。
- 六正向审查direct225730/health225930/command230106/sender230519/runtime230743/startup231347退出0；基本PSP release为Idle116/RX428/TX212/健康1136/命令1216/Sender1624 B，debug376/1736/1688/3712/3472/3952。原可用512/2016/2016/4064/4064/8160、guard/容量均不变，差额未签运行余量。
- 实际六Handler条件运行MSP1800/5372 B；16阶段支持合成3828/7576、原8192内。release正常prepare_checked内联进run、56 B驻留/20调用/两BASEPRI，首SVC父链120 B，较旧审计总界多8 B；debug264 B父链及掩码恢复窗口实际重验。不是任意IRQ/FP、真实峰值或性能验收。
- 六套旧拒绝在正常图实际重跑：direct52/健康16/命令28/Sender37/Handler52/启动31，共216；另泛型目标缺失/别名污染2拒绝及Sender3正向通过。25条实际正常泛型构造绑定保留DIE类型/地址/字节hash，非CPU执行；13个正向/控制/调查进程与四个失败、独立汇合分别归档，不当作218次固件执行。
- 四首失败原样保留：225643路径分隔符KeyError、225817同名泛型歧义、230836正常内联目标缺失、231113双份掩码helper歧义。按证据精确适配后新输出，不改内核、不把未知置0、不重写旧结果。正常release3828不回填为旧3820。
- H/Q/clock及102协议/64健康/81来源按消费源复核复用；129控制/128容量/127健康保持原工具与硬件范围，未重跑。证据runs/mpu-normal-bounds/20261027-v1、报告130/资源57；仅退出实际正常条件静态重绑，运行支持/水位/余量、实际权限/压力/时延/watchdog故障/1小时及旧host联合FAIL未签，仅N01关闭。

- 首封存脚本把复用清单的数字sources数量误当哈希对象，Count路径不存在而退出1、无seal；原脚本/终结观察保留。改为明确标量对象/哈希对象及64位hex形状筛选后另封存，不重跑模型、构建或硬件，不算第五个Python模型执行失败。

## 2026-10-27 正常确定性控制与GRBL错误恢复

- app-protocol-tests/20261027-223215-4ea30c为102/102、19消费源，原88保留、新6纯控制与8 CLI设备前控制；一个PC导出器编译/三夹具导出。健康64/14、来源81/11及135生产/Q163/H132/clock4逐消费hash复核复用，未重跑或重编板级固件。
- 当前同一授权探针及COM6父设备复核，复用原冻结字读/解码/ELF比较：四段137228 B全部匹配8E489359...，调试冻结原0恢复0/resume。无新Flash；各自独立reset/唯一ECHO、接受期间无调试器，混合startup只保留不计业务证据。
- hold-abort224015-b88e6f：Hold确认首行后1/1/零在途、500 ms静止，Resume发2/3行、Abort时第三未确认；RT21/7E/21/18、3输出/2成功响应/1取消，先Aborting3/2/65 B/一行再banner/Idle/静止，新$I完成1/1。63/63回复、零待决/意外拒绝，8快照。
- grbl-error224050-8ad275：首行error:7后Faulted sent1/acked1/零在途/errors1/last7、500 ms静止；Abort/两Hold/reset/Aborting/banner/Idle/静止，新$I完成1/1，errors1/last0符合累计语义。1输出/0成功1错误响应/0取消，59/59回复/零待决，7快照。不是MPU内存故障或错误归零。
- 中止至观察软复位273/266 ms，均早于冻结1000 ms，仅PC观察，不签F411执行时间。ACK800/单次尝试/间隔120/响应RX间隙0/恢复6000不变；原失败/双容量/短时健康保持原封存，未重跑或改写。证据runs/mpu-normal-control/20261027-v1/报告129；完整协议/未知协调、并发/分类压力、实际权限/完整资源/性能/watchdog故障/1小时及旧host联合FAIL未签，仅N01关闭。

- v1封存与TODO执行入口0.5过时文字修正并发，首次verify退出1/Input drift: docs/dev/MPU_IMPLEMENTATION_TODO.md；逐输入检查仅该文档变化，未签v1当前完整一致。原seal/快照/失败保留，v2核对文档更新和全部原产物后另封存，不重跑硬件或改写功能结果。

## 2026-10-27 正常双容量与主机记录器修正

- 初协议214904-b0c918为44通过/1失败、completed=false，原因是PowerShell拼接期待数组折叠，未触硬件；修正后214938-11075a为85/16源。首v1行数实机215449-c779a4装入128/1024、四拒绝/满后快照不变，但11输出后主机截止，154登记/143完成/11待决、poisoned；未进入字节例，不签流送/恢复。
- 原始时间线约80 ms/输出；旧AddContent记录器200条5959.9336 ms，持久writer/逐条AutoFlush同基准283.0149 ms，均仅主机计时。只读2500 ms排空无任何写/复位，未可靠归属迟到ACK、不修改原失败。旧job随后仅在明确独立reset新例中丢弃，不自动重发未知请求。
- 最终协议220355-656b6f为88/88、16源，含writer内容/刷新/append/关闭/有界、原ERR拒绝及容量CLI；健康220405-5136d8为64/14，来源220410-7f40e8为81/11。夹具Rust宿主构建一次/导出两次，复用原容量程序和生产预处理；非板级构建或固件执行。v2曾在PnP输入未生成时预检退出，未触Capture/设备；等原查询60207终结后继续，未重启查询。
- v1/v2各重新核对同一授权探针和COM6，并复用127暂停字读/解码/ELF比较，四段137228 B全部匹配8E489359...，冻结0→0恢复；无新Flash/保护位/固件修改，接受串口区间无调试器。唯一ECHO后才消费新CNCOUT；旧RT/混合startup只记录。
- v2行数bridge/220724-2bfa5d完成128/1024及满后拒绝/不变，逐行输出和128发送/128确认、零在途/错误；282/282回复、四预期业务拒绝、零待决。v2字节220843-016011为69行/8192 B，额外一字节拒绝/不变、69/69、零在途/错误；164/164、四拒绝/零待决。两例随后各清空并完成$I一行/2 B新作业。ACK800/单尝试/命令间隙120/响应和RX间隙0/主窗10000/恢复6000不变，旧FAIL不改写。
- 135生产/Q163/H132/clock4消费源复核复用，未重跑H/Q全套或重编板级固件；127旧60秒健康保持当时工具范围，本批未重跑。报告128/容量v2封存v1失败和新样本；完整控制/未知协调/并发压力、权限/资源/性能/watchdog/故障/1小时及host联合FAIL未签，仅N01关闭。

## 2026-10-27 完整STAT与健康短时实机

- app-health-tests/210730-502d04虽46项通过，但复核发现首变异数组折叠漏15项及D-1起点错误，保留为覆盖不足；修正并增加回绕/水位/PID控制后的210830-dbe743为64/64、14绑定源。来源app-image-tests/210850-516f7d为81/81、11源，既有bridge协议210940-a5b7fe为61/61、12源；工具/CLI stub不是固件执行。
- 当次唯一授权探针及COM6父设备重新核对。probe-rs verify实际输出Mismatch却退出0，Flash小读全0；独立OpenOCD读到正常向量/保护身份及MPU_CTRL5。首次dump_image退出1/0 B，首次字读循环因Jim Tcl不支持min()而未读即停；原样保留。修正语法后的运行中137228 B读回仅三字不符、同为0xF0042110，不能判永久Flash损坏或唯一根因。
- 新的暂停CPU整段独立读回137228 B/四PT_LOAD全部匹配8E489359...正常ELF；原始字读537块、所有不符样本保留。调试看门狗冻结保存/恢复0→0、resume后才进入观察，未新烧录、改保护位或拼补数据；一字节变异控制正确退出1。probe-rs0.30.0官方verify.rs确认Mismatch仍返回Ok，不能只检查进程码。
- 正式soak/20261027_212439_4fc7e3无Flash、授权reset，固定15000 ms预热后60秒负载/尾部共61848 ms：222/222命令、0重试，111完整STAT、13健康/13全六新鲜采样通过。STAT uptime18683→79075/feed74→315，周期feed80→320；零stale/栈告警/错误/丢弃/溢出，无接受区间调试连接。
- 最低缓存空闲字Idle108/命令722/RX408/TX458/健康764/Sender1736，资源56分列字节；RX最后runtime0不等于未执行，不把低水位当完整静态界/MSP或余量。135生产/Q163/H132/clock4复核复用未重跑，无新native构建。
- 首封存因PSObject.Properties.Count非标量的成员枚举误拒绝已存六任务帧，失败脚本/记录保留；改用Measure-Object明确计数后另封存，不改原帧/结果或重跑硬件。
- 报告127/runs/mpu-normal-health/20261027-v1保留完整来源、原始串口/Flash及失败；完整业务容量/恢复、权限/资源/压力/性能/watchdog拒绝/故障/1小时及host联合FAIL未签，仅N01关闭。

## 2026-10-27 严格协议回归与正常APP首轮实机

- app-protocol-tests首203209-b4f5ff在30项后因PowerShell只读Error变量冲突停止，203256-1f7786在44项后因CLI函数命中内建cli别名停止；原源/结果/失败保留，不算完整PASS或内核失败。203331-563f27的61项通过后纠正旧幂等注释；最终204603-2c340d为61/61、12源、completed=true，44纯工具/17实际CLI设备stub，不执行固件或设备。
- app-image-tests/204434-290217为当前77/77、九输入、completed=true；保护/可信、正式烧录边界及原lease控制通过。与61项分列，不把设备stub计串口PASS；135生产/Q163/H132/clock4复核复用，未重跑CPU/宿主/native构建。
- 用户新确认跳线/供电/RESET正常并提供照片后，新mpu-normal-hil/20261027-v2独立OpenOCD100 kHz识别M4及3.276830 V，但Unable to set adapter speed且无两项读值，不计身份通过。驱动默认1800 kHz实际读IDCODE=0x10006431、MPU_TYPE=0x800，probe-rs同速两读一致，唯一探针和COM6父设备重新核对。125原失败不改写；不唯一外推所有低速/固件版本。
- 正式flash/20261027_204720_f411-nucleo以1800 kHz下载并verify正常release 8E4893596D4FED260F0593E8C9457618CB9B40CC51DCB8D7ACA9B6AC3CEE0295，无新构建/整片擦除/保护位修改。smoke/20261027_204718_a3d68a_f411-nucleo的五命令通过；boot=true/task_banner=false，启动含复位前残留混合行，未证明执行镜像身份或所有任务权限；STAT只验前缀。LED/PWM的OK不签物理输出。
- 同一正常固件bridge/20261027-204844-f98ad7使用PC Fake GRBL，默认安全$I作业completed/idle、1/1/1、零在途/错误；11主机令牌全完成/零pending，未重放。一次health样本wd=true/hb5/stale0/stack_warn0、采样known6/unknown0/stale0，仅短时观察。原始解码行/归属及完整stdout/stderr保存，不签权限/资源/时延、未知完成协调、压力/watchdog/故障/1小时。
- 首次封存脚本因PowerShell5的JSON数组外层@()使Count为1而在Native input scope停止，失败脚本/记录保留；修正冗余包装后另行封存，不改135清单、测试结果或重做设备操作。
- 见报告126及runs/mpu-app-protocol/20261027-v1；连接停止点解除，但默认host联合FAIL和N02-N25仍未签，只有N01关闭。

## 2026-10-27 已授权实机前置SWD失败

- 124离线资源封存复核成功后，依据当前用户确认进入独立mpu-normal-hil/20261027-v1。probe-rs0.30.0识别唯一ST-Link V2-1序列号02290191523200213638414B，COM6 USB父设备同号；蓝牙COM10/11/12未选用。串口仅枚举，未打开。
- target-info退出0但正文JtagNoDeviceConnected/目标探测失败，不计PASS；普通device-id读取退出1。一次已授权connect-under-reset诊断也退出1并停止，未重跑同一条件到成功。目标实际复位状态未确认；MPU_TYPE、芯片身份验证、normal flash和基础协议均未进入，无固件烧录或正常APP运行结果。
- 首次命令/原始stdout/stderr、probe工具hash、枚举及当前授权均保留。已请求用户核对CN2/目标供电/RESET并提供局部照片；证据不足以认定具体跳线、损坏或内核问题，不做整片擦除。
- 生产135及Q/H/clock/预检八输入复核复用未重跑，未改变固件/模型/布局/容量/截止。124离线结果保持独立范围，完整资源/业务/性能/F和host联合FAIL未签，只有N01关闭。见报告125；没有外部变化不再重复硬件连接，继续可用的离线协议工作。

## 2026-10-27 实际正常固件资源提取

- 122正常release183517_ecf528/debug183647_23c1e4的原135源、ELF/map核对通过；现有stack_audit各提取21根，实际245/3460函数。两次离线图提取及一次固定汇合成功，不计42次CPU测试，不改镜像或提取器。
- 正常字节重放既有PendSV序列、Thumb映射及基本合成检查；RX/TX条件基本PSP release428/212、debug1736/1688 B，静态差额1588/1804及280/328 B，不验收运行余量。14正常owner25972 B，内核静态27872/27996 B；正常DWARF五类型尺寸/对齐与原账匹配。
- 其他PSP/完整启动/Handler/MSP仍有保守未知并逐PC留存，未复制审计成本或判成新内核缺陷。生产135、Q163/H132/clock4和预检八输入复核复用，未重跑；无native构建、独立调度或硬件执行。
- 当前用户新确认后续F411实机操作与运动设备断开，记录本批授权文件；不是本批硬件已执行。下一批核对实际设备身份、用锁定normal release取得首启动/基础协议，完整资源/性能/F和host联合FAIL仍未签，仅N01关闭。详见报告124、资源55及runs/mpu-normal-resource/20261027-v1。

## 2026-10-27 正常APP来源预检离线验证

- app-image-tests/20261027-192547-c7d40c最终77/77项PowerShell检查、八工具输入通过，completed=true；使用122九真实构建及两个历史probe/审计ELF，不新编译或执行镜像。覆盖成功/错误回执、板型/身份/hash、源清单、复制/lease/拒绝覆盖和可信兼容。
- 实际smoke/soak子进程负例在设备动作前拒绝；正控制仅在SerialPort构造或正式flash调用前被明确stub阻止，并核对复制ELF/hash。没有伪造串口成功，protocol_executed/isolation_verified=false；未完成目录保留，不计物理smoke/soak PASS。
- 191635数组展开、191652 PATH缺git、191725断点未阻止无效端口Open及192215参数观察失败样本保留；无效端口名拒绝未打开实际COM。最终改用明确New-Object/命令stub并验证边界。中间三个版本通过不取代最终八输入测试；初次直接dot-source被执行策略阻止后使用正式Bypass入口。
- 135生产/构建、Q163/H132/时钟4消费源复核不变，既有回归复用未重跑；无native/多板/独立调度或硬件执行。只交付来源预检工具子项，host联合FAIL、正常资源/协议/F及N02-N25未签。详见报告123和runs/mpu-app-preflight/20261027-v1。

## 2026-10-27 正常实验构建与兼容验收

- F411 protected-app release183517_ecf528/debug183647_23c1e4实际构建/后处理通过，ELF为8E489359.../AC89ABDB...，与118归档候选逐字节相同；身份role7/variant0/flags3、正常Reset/真实BSP/五入口/无probe与原范围检查通过。Flash137228/392944 B、内核静态27872/27996 B不是运行栈或性能数据。
- regression183839为7 PASS/0 FAIL/2明确SKIP，含五板可信release/F411 debug/Bench；F103 debug默认禁用、SkipSmoke，FlashOnSmoke=false。前置七拒绝全部通过且无新build目录；identity184221-bddf9c为49 PASS/9真实镜像及离线flash误选拒绝，无硬件访问。九新ELF全部与118对应候选相同，135源一致。
- 121双profile完整Q各40/160/163源、H405/391/Python80/132源及17时钟检查/4源逐哈希复核复用；main不在消费清单，未新执行这些测试或独立调度。该复用不声称native main已运行，入口证据限实际构建/结构/字节比较。
- 只签F411显式实验构建前置，默认host联合FAIL保留，正常运行/完整资源/分类压力/目标性能及F未签，只有N01关闭。未枚举探针、开串口、烧录或复位；源/九构建/拒绝/身份/原日志归runs/mpu-experimental-app/20261027-v1和报告122。下一项2.17模式感知正常验收脚本，不重复时钟/旧静态根。

## 2026-10-27 显式功能时钟完整Q回归

- 先冻结时钟合同和shift0最小指令单位，再执行；未采用120已过的2/3/4选参。qemu-clock-tests175558-4551f6的17项PowerShell/四输入检查全PASS，不计Rust/CPU。正式instruction debug首startup24的175611-696525一次PASS，与120默认失败D03A44E...为同ELF；214/214请求、27快照、235诊断、40feed及原全部断言通过。
- 新模式完整debug175703-e13f37、release180900-d4c556各40组160/160、41 ELF、163输入PASS，含原截止/回绕、恶意/故障、基本/浮点/IRQ及五任务业务。两个profile与120可比执行各11个ELF逐字节相同；debug首专项和完整矩阵startup24的11056 B stdout亦逐字节相同。两模式结果不拼成默认host全绿，DebugMonitor刺激仍unsupported-required-F411。
- 不指定ClockMode的host debug core182453-442de6单项PASS，实际无icount，确认旧默认入口保持；没有重跑host联合至PASS或关闭118-120失败。没有改变访客、原窗口/排空/截止/优先级/容量或普通守卫。
- 161原Q输入、135生产/构建输入及H132输入未变；H172837-6f911e的405执行/391不同体/Python80逐哈希复核复用，未新执行H/native/多板/独立调度或操作硬件。原始日志/ELF/模式与源哈希归runs/mpu-clock-contract/20261027-v1和报告121；正常APP/完整资源/实际性能/F与N02-N25仍未签，仅N01关闭。

## 2026-10-27 RPC私有完成阶段与默认窗口对照

- 首有界RPC版debug171655-4955b1在末尾服务17成功/4过期对客户端17快照/5未知时FAIL；只加末尾失败打印的172132-e268ac单次PASS，请求34接受15025/客户端超时15048/服务回复15314，证实空队列不能排除私有在途工作。精确阶段源和失败原样保存。
- 新完成检查的173406-38e54b在第十窗feed0失败，非排空修正被否定。窗口观察首编译173717-f28914因作用域错误FAIL，无CPU执行；修正后173800-43ec76在既有心跳断言FAIL。补该断言打印后的最终173905-332392在第5窗feed0 FAIL，健康实际9次SVC/12次选择，Sender15次SVC/4次选择且回复2，不能诊断完全未调度。
- host172837-6f911e为405执行/391不同体/132源/Python80 PASS；最终release174025-bf07ed定向5组11/11 PASS，联合212/212、27快照、242诊断、40feed及原全部守恒。debug174410-e226af补其余10/10 PASS，与最终失败相同162源，合计10/11，非默认40组160次全套。
- 最终失败ELF预先固定shift2/3/4三诊断全部退出0，207/204/183完整请求与40/39/28feed，无未知结果且十窗/原排空通过。正式runner无icount保持；这些对照不签默认窗口、正常固件或F411时间。CURRENT模差不是耗时界，UART原有64 B预算未改。
- 135生产/构建输入未变，无新native/多板/独立调度/硬件操作；源/ELF/全部失败/原日志/QEMU8.2.2参考及哈希归runs/mpu-joint-timeline/20261027-v1和报告120。正常守卫、完整资源/业务/F及仅N01关闭保持；下一项先裁决可复现功能时钟/环境执行预算，不重跑至PASS。

## 2026-10-27 联合观察器对照与剩余窗口失败

- 首debug诊断Q163219-95d105在合法diag: health被误作ECHO时FAIL，162精确源/原输出保留；同ELF指令时钟输出排空现场：201/201请求、26快照、LOG一条、216个已接受诊断仅215个已输出、UART pending0/副本零。新失败辅助没有引入内存故障，实际打印原断言现场。
- 延后完整4096 B扫描后，中间默认debug164116-9fe60d PASS；同钟对照十窗逐行一致，最后诊断完成216/216、原pending2/queues0/copies_zero和全部守恒通过。原截止/窗口/优先级/容量不放宽；此结论只关闭该排空观察器缺陷，不签默认窗口。
- 最终host164503-f956b8为403执行/389不同体/132输入/Python80 PASS，新增2个健康家族分类独立体。release Q165156-0491bc定向5组11/11 PASS；debug164559-05cae7前4 PASS而startup24第6窗FAIL，165514-ff9ee7补测startup25/FP/四IRQ共6/6 PASS，同最终162源选定11次合计10 PASS/1 FAIL。
- 最终debug失败Sender Running/心跳541/SREQ2，12个Server回复为7成功/5过期；客户端7 unknown尚有两条请求排队，不能诊断丢失/永久死锁。同一最终ELF固定时钟完整PASS只作为对照，未改正式runner默认时钟或以其替代默认失败。release联合215请求/27快照/239诊断/75次TX阻塞/40 feed且全部守恒，非默认40组160次全套。
- 135个生产/构建输入与118恢复守卫基线相同，无新native/多板/独立调度/硬件操作。原失败/各阶段源/ELF/参数/对照归runs/mpu-joint-drain/20261027-v1与报告119；默认窗口/门槛7、普通APP/最终资源/F仍未签，仅N01关闭。

## 2026-10-27 正常模式候选、兼容与联合负载失败

- protected-app release155919_20bc68/debug160016_1ef3fa各135输入正式构建/实际身份/Reset/五入口/范围检查通过；Flash137228/392944 B、内核27872/27996 B。首release155044_712041的Cargo已结束而wrapper等待未返回，保存135输入并确认无子进程/编译器后只终止wrapper，原回执incomplete；句柄等待修订后的正式release ELF与原始链接字节完全相同。
- regression20261027_160305为7 PASS/0 FAIL/2明确SKIP（F103 debug默认禁用、SkipSmoke），含五板可信APP release/F411 APP debug及Bench release。identity161103-c46d25的49检查含9真实镜像PASS；host160640-dc2054为401执行/387不同体/132输入/Python80 PASS。七类正常模式前置拒绝在修订前后分别通过，不冒称14独立条件。
- debug Q160751-783c53实跑5次，前4 PASS，startup24第6窗server_replies0而收发/feed仍进展，Sender Ready/心跳494/请求队列2，门槛7重开。同ELF CBA496BE...与116旧PASS完全相同；icount shift3诊断十窗有进度后在原2000 tick排空上限FAIL，不签默认时钟修复或F411性能。其余6次及release Q未执行，独立调度未新跑。
- Python检查器import遮蔽、首矩阵缺status和WSL诊断引号127均保留原版本/输入，非内核故障或CPU场景。普通守卫恢复后161811_d74c17按预期101拒绝；成功候选135输入先归档，不能称当前HEAD正常可用或烧录为验收固件。
- 源码/候选/失败/诊断/哈希归runs/mpu-normal-mode/20261027-v1及报告118；未枚举探针/打开串口/烧录。完整资源/正常运行/F与N02-N25仍未签，仅N01关闭。下一卡限原失败截止的最小只读现场，不改优先级/截止/容量或随机重跑至PASS。

## 2026-10-27 当前六根与条件MSP重绑

- 固定116双native（各135输入）重跑既有具体合同，六根release/debug基本PSP为Idle116/376、RX428/1736、TX212/1688、健康1136/3712、命令1216/3472、Sender1624/3952 B；条件运行MSP1800/5372 B，16阶段支持包络3820/7576 B。14owner25972 B与其他1900/2024 B闭合，无当前支持范围静态超限；未新优化或构建。
- 三个旧拒绝套件在新读者实际执行，运行52、启动31、基本现场52，共135模型拒绝PASS，非CPU/Rust测试。健康/命令/Sender具体正向合同重跑，其旧拒绝控制未重跑；本批检查无新FAIL，所有命令/原始输出归runs/mpu-reply-resource/20261027-v1。
- 116的H401/387/Python80、定向双profile各15组42次/162源与两native原产物逐哈希复用，未新执行H/Q/独立调度/多板或操作硬件。原联合十窗Q的MSP痕迹7284/3528 B及任务水位保留测试I/O/八位IRQ来源；Q release TX观察272 B和native静态212 B不属同一编译图，不能跨镜像比较峰值。
- 静态证据失效/总账未绑子项退出；完整运行支持/余量、正常模式8、普通APP/F和N02-N25仍未签，仅N01关闭。见报告117/资源53；原guard/分区/容量/优先级/期限与编译守卫保持。

## 2026-10-27 RpcReply直接编码回归与RX栈证据

- H145628-54f9ec为401执行/387不同体、132输入及Python80 PASS；新增两独立体含64组三字组合和地址/长度/双溢出优先级。首H145320-4df057只运行相同401个Rust测试，未传StackAuditPython，不把它记作Python执行；本批无新FAIL。
- 定向debug145454-32f1c3/release145945-36d518各15组42/42、162输入PASS，启动选择0/6/24/25；正常ABI/RPC各阶段/回绕、真实RX/命令/健康、保存输出四现场及FP/IRQ均执行。40组160不是本批全套，旧报告115原样保留来源。
- 新native debug145404_2a8ed3/release145701_e9ce71各135输入正式构建/布局/提取通过；现有工具核对新RX的类型入口/BL/普通链/指令/PendSV，基本PSP1736/428 B，整体减少104/24 B；最深点改变，不据局部帧变化做减法。静态差额280/1588 B未接受，其他根/MSP/完整预算未重绑，仍link-only。
- 未新执行独立调度/多板或硬件，未扩大布局/栈/guard/容量、改变优先级/截止或普通APP守卫。证据/源码/固件/日志/路径/复核归runs/mpu-reply-stack/20261027-v1与报告116、资源52；门槛3/8及普通APP/F/N02-N25仍未签，仅N01关闭。

## 2026-10-27 完整Q重绑定与有限服务裁决

- debug043117-1825ca/release044227-48dfc6各完整40组160/160、162输入、41 ELF PASS；startup26/domain40/fault8及所有上下文/回绕/业务组执行。Q DebugMonitor使能仍unsupported-required-F411，不改记为硬件支持。18实际启动解析控制PASS，2正向/16拒绝，非CPU次数。
- 原完整debug042353-6adc66第55次uart-multi汇总31 started/31 granted而预期32失败，前54次及原八UART子场景逐项通过；162精确源/ELF/日志在修改前保存。修正四actor启动登记屏障后，首单debug043036-35165a和完整双profile恢复原32/32与混合48/46/2、RX9/TX11272/checksum1025702/pending0，无放宽等待/guard或改生产策略。
- H040027-060af1的399执行/385不同体/132输入/Python80与双正常native各135输入/原ELF/map逐哈希匹配复用；未新执行H/独立调度/多板或重建/重求资源根，无硬件操作。原失败不覆盖，父114仅钉seal。
- 30操作当前有限H/Q前置裁决就绪，共同源路径组合不称全部状态/参数CPU积；完整服务/N/K/F、资源接受/正常模式和普通APP未签，仅N01关闭。证据/快照/来源/解析/复核归runs/mpu-service-disposition/20261027-v1与报告115；下一卡资源3/模式8准备。

## 2026-10-27 短Failed与真实TimedOut四现场

- debug040052-b848bd/release040511-7ef6c9各十一组23/23、162输入PASS；错误/Granted数据/固定快照/IRQ各四场、normal-abi/rpc/uart/output/core/FP/protected-startup0。每profile错误族224被测SVC、40短Failed、8实际等待超时、96完整恢复，空Poll不计等待超时。实际用户GPR/CONTROL/FP恢复、未写输出、唯一消费及终态守恒通过，共用Granted族同轮重跑。
- 首debug035908-03a021四错误场景PASS且162源匹配；本批没有新FAIL。host040027-060af1为399执行/385不同体、132输入与Python80 PASS，三个新独立体和两个重复内部测试；21420实际解析控制PASS（16正向/21404拒绝），非CPU次数。UART来自可信测试I/O，不冒充物理USART或调度睡眠轮超时。
- 双native各135输入/原ELF/map匹配复用，无重建/六根重求、独立调度/多板或硬件执行；默认40组/160执行/41 ELF不是本批全套通过。其他复制前错误仅源路径组合，不称新CPU错误状态执行。有限输出H/Q维度就绪，K04.3整体/门槛3/6/8、普通APP/F411及N02-N25未签。证据归runs/mpu-data-errors/20261027-v1及报告114，仅N01关闭。

## 2026-10-27 数据输出真实延后授予与四现场

- debug033500-c580b8/release033823-cb2d3c各十组19/19、161输入PASS。新数据四场景每profile208被测SVC/104合法/104重叠拒绝、48真实延后授予；每场12数据阻塞/交付/选中、24总服务等待/授予，结果字节与保存GPR/CONTROL/EXC_RETURN/FP、实际调用者恢复和副本/队列/两RPC守恒通过。UART12字节经可信测试设备事件，不冒充物理USART。
- 原032949-5a6744仅信号函数名编译失败；033032-51ef99因日志不满足固定8×512预检拒绝；033119-952393在任务启动前BOOT MSP边界失败，三份161精确源/原日志及已有ELF保留。旧register4512 B；拆分后register2088/policy2432 B，policy先返回才深提交，不将局部差值当完整峰值。修正单debug033321-9e50c9及最终双profileBOOT/RUNTIME边界通过，未扩MSP/栈/guard或修生产。
- host033440-641828为394执行/382不同体、130输入及Python80 PASS，三新独立体加一重复wait；10282实际解析控制PASS（8正向/10274拒绝），非CPU次数。原快照四context、normal-abi/rpc/uart/output/core/FP/IRQ/protected-startup0同轮通过，默认39/156/40非全套结论。
- 双native各135输入/原ELF/map匹配复用，无重建/六根重求、独立调度/多板/其他Q/硬件新执行。五短缓冲和UART空/到期失败上下文、K04.3整体/门槛3/6/8、普通APP/F411及N02-N25未签。源码/配置/固件/日志/三失败/指令/有限coverage及复核归runs/mpu-data-context/20261027-v1与报告113，仅N01关闭。

## 2026-10-27 固定快照真实相邻输出与四现场

- debug030842-5043e7/release031135-eeccd1各七组13/13、156输入PASS；新四snapshot-context及normal-abi/core/FP/四IRQ/protected-startup0/health。每profile六形式×四边界×四现场=96次SVC，48合法/48 BadAddress，真实32/104 B帧及0/4填充。完整拒绝输出/采样、canary/非结果硬件字段和每次调用者R4-R11/CONTROL/S0-S31/FPSCR恢复检查通过。
- host030818-840a62为390执行/379不同体、128输入及Python80 PASS；新增三独立体和一重复wait内部测试。实际新解析/MSP控制3690 PASS（8正向/3682拒绝），非CPU次数。首Q030630-85cb2f和首H030753-7c7044仅编译失败，156/128精确源及原日志保存；修正新入口再导出/权限别名/宿主依赖后先得单debug030710-1de4c8四进程PASS，再取正式双profile，未修生产或扩大预算。
- 新专项BOOT/RUNTIME MSP边界通过，不签native峰值/余量。双native各135输入/原ELF/map仅匹配复用，未重建/重求六根，无独立调度/多板/其他Q/硬件新执行；默认38/152/39不是本批全量PASS。原normal-abi断言/20 tick原等待/200 tick守卫保持。
- 只退出17/25/26/29六固定快照立即输出子项；7/10/12/13/20/21/22及适用阻塞/保存帧输出、K04.3整体、门槛3/6/8、正常APP/F411和N02-N25未签。源码/配置/固件/原始日志/编译失败及复核归runs/mpu-snapshot-context/20261027-v1与报告112，仅N01关闭。

## 2026-10-27 正常八操作标量与真实睡眠边界

- debug023348-fbccc7/release023844-4a8a39各八组11/11、152输入PASS。新增48拒绝/14合法恢复、零睡眠实际到期并返回、最大i32MAX时长正确登记；全部实际心跳拒绝保持、自心跳仅current并确实推进。health/health-worker实际过期抑制/重新确认回归通过；控制off/0、调用3/3，fake watchdog start/feed1/1。
- 初debug022610-8885ba失败源于夹具期待Sleeping has_timeout=true，而原实现/基线为false且in_timeout_queue=true；152精确源/ELF/日志保留。首修正单debug022949-168d47通过并保存其源后再改观察器游标，当前两profile重新执行。debug最终零睡眠179/D180/返回180，首修正167/D168不能作为性能改善证明；200 tick上限/20 tick原等待不变，不签时延/余量。
- host022620-715c4e为386执行/376不同体、126输入及Python80 PASS，后续Q-only修改不影响该126源；1519实际解析控制PASS（2正向/1517拒绝），非CPU次数。原42/46/62/144/141/123及目标/别名/RPC/IO保持，服务等待11/6/5且零pending/超时/取消；最大睡眠只登记未等完成，不计WAITS。
- 双native各135输入/ELF匹配复用，无重建/重求栈、其他Q/独立调度/多板或硬件执行。默认37/148/38不是本批全绿；K04.3相邻合法/支持扩展填充输出、完整服务/资源接受/正式模式及普通APP/F411/N02-N25未签。来源/配置/固件/原日志/有限review及复核归runs/mpu-normal-scalar/20261027-v1与报告111，仅N01关闭。

## 2026-10-27 正常UART与日志内层恢复

- debug015335-ad7c57/release015637-199baa各九组12/12、150输入PASS。新增123拒绝/12真实基本帧目标、完整LOG统计及驱动调用次数保持；双UART64字节读、512/192逐字节测试TX/空写和14记录2066字节/两丢弃/high-water8通过。五原始保存帧授予先写结果再选中，总11 started/6 granted/5 failed、零pending/取消/超时。
- 初debug014753-d19b9a发生TX PSP0x2001D7F8/MMFAR0x2001D81C/CFSR0x92，PC无效；150精确源/ELF/原日志保留。原prologue TX344/Case::name384/errors464 B；修正后新入口24/原阶段336/name56 B，旧阶段先返回。初host014803-677c47的124源保留，不能用其PASS证明ARM栈足够；首修正单debug015140-e7c039通过后又执行当前双profile，不扩大2 KiB/guard或删场景。
- host015150-8fad5e为384次/374不同体、124输入及Python80 PASS；实际解析3043控制PASS（2正向/3041拒绝），非CPU次数。原42/46/62/144/141、全部目标/别名/RPC恢复、200 tick守卫与20 tick等待保持；整体与原子等待摘要不混计。
- 双native135输入/ELF匹配复用，无重建/重求栈、其他Q/独立调度/多板/硬件执行。默认37/148/38不是本批全绿；完整服务/现场/资源接受/正式模式、普通APP/F411及N02-N25未签。来源/配置/原失败/固件/日志及复核归runs/mpu-normal-io/20261027-v1/报告110，仅N01关闭。

## 2026-10-27 正常授权RPC内层与短缓冲恢复

- 当前safe facade debug012340-067304/release012620-890d5b各七组10/10、147输入PASS；normal-abi内新增141拒绝/15真实基本帧目标、三次最大载荷事务和四次选中前保存帧短缓冲交付通过。原42/46/62/144、目标/别名、20 tick等待与200 tick守卫保持；最终Call/队列/等待/副本0，总6 started/1 granted/5 failed，原队列子集2/1/1。
- host011547-8d19e8为382执行/372不同体、123输入及Python80 PASS，实际RPC解析3813控制PASS（2正向/3811拒绝），非CPU次数。首CPU011410-5b0696因夹具误用消息512载荷上限而失败，RPC实际含头上限204/200；147精确Q源、123初H源及原日志先保存，修正预期/H常量检查后重新执行。
- 旧观察器单debug011538-972414及双profile011712-951596/011922-f8c684各十行通过，但只对其147输入有效；替换为无unsafe/无DerefMut的显式转发记录后，两profile重新通过。三份旧源全部保存；H123当前匹配复用，不将旧CPU结果当新观察器证明。
- 双正常native135输入/ELF匹配复用，未重建/重求栈，其他Q/独立调度/多板及硬件未新执行。默认37/148/38不是本批全绿；完整服务/现场/资源接受/正式模式、普通APP/F411及N02-N25仍未签。来源/配置/源码/固件/原始日志及复核归runs/mpu-normal-rpc/20261027-v1/报告109，仅N01关闭。

## 2026-10-27 正常授权固定快照输出

- debug004330-a22d68/release004838-190f76各九组12/12、144输入PASS；含两个角色六形式的144拒绝/24真实基本帧目标/24合法恢复、全部采样记录及原42/46/62/队列目标/别名断言。旧200 tick守卫/20 tick等待不变。另debug005133-1aa058/release005242-1ecc21各kernel/fp-denied两条真实预期故障通过。
- host004343-aaf7d3为380执行/370不同体、122输入及Python80 PASS；实际解析函数4437控制PASS（2正向/4435拒绝），非CPU次数。初host000557-a6ac55的379/369与121精确源保留。初正常ABI000547-5ddbcc单行通过，143源逐项绑定随后失败快照。
- 原debug000932-5ae911已有11次CPU通过后，protected-startup聚合镜像Flash链接超64 B，未执行第12次；143精确源/ELF/原链接日志保留。成功判定移构建期、24名称集合等价且宿主含13非成功类别拒绝后，当前正负CPU重新通过；无Flash扩容或场景删减。
- 双正常native各135输入/ELF匹配复用，无重建/静态根求值、其他Q/独立调度/多板或硬件执行。默认37/148/38不是本批全绿；30行覆盖交叉表不是验收。完整参数/帧/服务、资源接受/正式模式、普通APP/F411及N02-N25仍未签。来源/原失败/当前日志/固件及复核归runs/mpu-snapshot-buffers/20261026-v1/报告108，仅N01关闭。

## 2026-10-26 信号与调度睡眠实际回绕

- debug233623-3e666a/release233949-273f5d各十三组50/50、141输入PASS，含新四进程及队列/UART/RPC/core/FP/非probe/output/tx-worker。Signal每profile六被测阻塞/两主超时，三点/晚选择/新等待、三Give二值合并与一次Poll消费、旧票据拒绝及最终等待/token/副本0通过。
- Sleep两次实际TaskSleep/TimeoutExpire，D-1/ D+1的状态及真实链成员匹配，D+5后正确返回，最终被测任务无超时/就绪成员。WAITS各计数0；没有手动唤醒、合成tick或改原20 tick。release首登记等于seed仍实际通过；边界回执不签native峰值/余量。
- host233454-9a6415为377执行/367不同体、120输入及Python80 PASS；实际函数1640解析控制PASS（100正向/1540拒绝），非CPU次数。初版debug233444-31e0a9四行PASS保留，本批无新FAIL。双native各135输入/ELF匹配复用，无新构建/静态根求值、其他Q/独立调度/多板或硬件执行。
- 默认37组/148执行/38 ELF不是本批全量PASS。手册2.15已列有限回绕子项退出，不关闭其他模式/参数/帧、资源余量、普通APP/F411或门槛3/6/8及N02-N25。来源/配置/参数/固件及原始日志归runs/mpu-wait-wrap/20261026-v1及报告107，仅N01关闭。

## 2026-10-26 队列四路径实际回绕

- 终轮debug231719-bf38f9/release230912-b26fb7各十二组46/46、139输入PASS；新队列12、UART12/原UART、RPC三组/原deadline、core/FP/非probe/output/tx-worker保持断言。新12进程共24阻塞阶段/每profile、八次主超时，真实Thread SVC三点、晚选择/新等待、输出/尾部/副本及旧票据拒绝通过。
- Send真实填满八条，过期15不迟入队；接收7/22/20到期8不消费迟消息且不写旧输出，后续Poll只取一次。FIFO/tag/3 B内容核对，日志2/2/0，最终新组两对象/等待/副本0；边界回执不签完整栈余量。
- 原release230538-bd7733为3 PASS/1 FAIL：首tick前registered==seed被夹具/runner误拒绝，139精确源/ELF/原日志保留。允许相等且保留回绕后截止后，release八个同tick主登记实际通过。旧debug12/46行及初host保留原输入范围，不充当当前结果；旧host一个范围行的精确哈希恢复来源另记archive-provenance。
- 当前host230922-998501为374执行/364不同体、118输入及Python80 PASS，setup0..15；实际函数2858解析控制PASS（92正向/2766拒绝），非CPU次数。双native各135输入/ELF匹配复用，未重建/重求根；其他Q/独立调度/多板未新执行，无硬件操作。
- 默认36组/144执行/37 ELF不是本批全量PASS，门槛3/6/8、其余模式/参数/帧、信号/睡眠回绕、资源余量、普通APP/F411及N02-N25未签。证据归runs/mpu-queue-wrap/20261026-v1及报告106，仅N01关闭。

## 2026-10-26 UART四种有限等待实际回绕

- debug224028-72742c/release224334-95c312各九组32/32、137输入PASS，包含新12进程、原UART及RPC提交/接收/回绕/截止、core/FP/非probe。每profile24个被测阻塞阶段，八次主超时；一次停止时钟seed后真实SysTick跨回绕，三点交付/晚选择/同种新等待、唯一完成/重复通知及最终环/等待/副本守恒通过。
- RX旧输出保持且迟到字节由新Poll消费；TX过期EDGE不迟交，实际两阶段wire逐字节及checksum匹配。主write两种结果均2056 B，WaitTx2048 B；原20 tick、容量及诊断优先级/栈不变。原启动/结束MSP边界保持，但不签完整峰值/余量。
- host223428-e250e3为371执行/361不同体、116输入及Python80 PASS；实际函数2278解析控制PASS（64正向/2214拒绝），非CPU次数。初debug223419-b997f3十二行PASS保留，本批无新FAIL。
- 双native各135输入/ELF匹配复用，未重建/重求静态根；其他Q/独立调度/多板未新执行，无硬件操作。默认35组/132执行/36 ELF不是本批全量PASS，门槛3/6/8、正常APP/完整矩阵/余量/F411及N02-N25未签；证据归runs/mpu-uart-wrap/20261026-v1及报告105。

## 2026-10-26 RpcSubmit队满等待与夹具初始化

- 212114-ce40f7编译失败为PolicyBuilder任务维误写12，修回8；212216-73a92c/212703-74b409/213027-9b983c/213353-b7616a/213726-b85665五个CPU失败逐步定位singleton初始化及后续策略驻留，均保留136份精确源/固件/原始日志。原闭包局部8264 B超过8KiB，父RPC ELF同样，不归因生产调度。
- 静态一次取得替换四处512字模式并分离新策略构造后，214434-ee29ac八组20行启动边界PASS；终轮debug214822-6f447d/release215535-fe6316各八组20/20、137输入PASS，另强制运行结束边界。旧相关PASS不继承8KiB新约束，取终轮替代，不改历史日志。
- 新六进程真实满队列包含十个被测阻塞提交及两填充者回复等待；D-1成功晚选中不变，D/D+1为15不迟提交，原ID撤销/副本清零，新ID6恢复。Poll/API及原始零失败不登记，新ID4/5恢复；Forever35 tick及就绪即时路径通过。最终等待/请求/邮箱/复制区闭合，原RPC/UART及core/FP/非probe回归通过。
- host214444-b59047为368次/358不同体、115输入及Python80 PASS；旧host212124-6812eb保留原模型范围。实际解析1594控制（40正向/1554拒绝）PASS，非CPU次数。双native各135输入/ELF匹配复用，无新构建/静态求根、独立调度、多板或硬件操作。
- 默认34组/120执行/35 ELF为配置，非本批全量PASS；其他回绕/完整矩阵、接受余量、普通APP/F411及N02-N25未签，仅N01关闭。原失败/反汇编/输入/参数/日志/固件与复用依据归runs/mpu-rpc-submit/20261026-v1及报告104。

## 2026-10-26 RpcAccept等待模式/回绕与迟请求

- debug204121-e02e27/release205425-761d73各六组13/13、134输入PASS，含六个RpcAccept新进程、三rpc-wrap及原rpc-deadline/core/fp-context/normal-abi。每profile十个阻塞accept，三有限边界与Forever35 tick均跨回绕，实际新等待/旧回复/唯一完成及等待、请求队列、邮箱守恒成立。
- Poll空/就绪、API For(0)空及原始mode1/ticks0空/就绪分别观察；API零编码为Poll，两个原始编码都解码为Poll。即时调用不新增等待，空输出CC；D/D+1请求保留并后续消费一次，不写原已超时输出。
- 早期203425-c9d31f六行PASS保留旧刺激；203715-53ffe9为2 PASS/1 FAIL，观察器误从归一化Wait识别原始零，134源/ELF/日志保留，其他场景/组未运行。修正为完整范围检查后读原始字段，并另加API/原始零刺激，不修改生产实现。
- host204131-88c78b为362执行/352不同体、111输入及Python80 PASS；旧203435-a65f6b/203725-044eaa保留各自输入。实际函数基于debug输出404控制PASS（6正向/398拒绝），非CPU次数。双native各135输入/ELF匹配复用，无新构建/栈求值、独立调度、多板或硬件操作。
- 默认33组/114执行/34 ELF为配置而非本批全量PASS。提交队满/其他回绕/完整参数帧、资源余量、正常APP/F411及N02-N25未签，仅N01关闭；证据归runs/mpu-rpc-accept/20261026-v1及报告103。

## 2026-10-26 RPC回复等待实际CPU回绕

- 终轮debug192240-9c98a3/release192434-16d02c各五组7/7、132输入PASS，包含rpc-wrap三个新进程、原rpc-deadline、core、fp-context及normal-abi。主登记debug4294967289/D13、release4294967286/D10；各三边界后新等待恢复，真实SysTick54/51次、一次回绕、最终43/40，两等待各恰一次完成且pending0。
- host191915-fb3ed4为358执行/348不同体、109输入及Python80 PASS；实际解析258控制PASS（6正向/252拒绝），不是CPU次数。最初host191652-cfd682保留其输入范围，取新运行作为当前依据。
- 191634-2ee1c0因辅助函数借用类型编译失败，源快照与错误保留；191717-831a6f早期专项及191905-5ab78a/192049-823131旧判读范围保留。负控制发现伪造恢复ID999仅靠递增可通过，固定ID1/2后终轮重跑；旧runner/控制与记录在failures/parser-v1，不归因生产内核。
- 双native各135源及ELF匹配复用，未重建/重算静态根。当前32组/108执行/33 ELF是配置，其他Q/独立调度/多板本批未新执行；普通APP、完整等待/帧矩阵、资源余量及F411仍未签，仅N01关闭。证据归runs/mpu-rpc-wrap/20261026-v1与报告102，无硬件操作。

## 2026-10-26 有限预检与正常来源收口

- debug165751-f84b0c正式PASS但可信协调者stack_free_low42/256字、stack_warn1，原源/日志保留且不接受为最终基线。布尔断言减少副本后170005-cda4e6/170420-34bd55专项通过，最终协调者独立水位断言保持原256/64字阈值，不扩大栈。
- 扩大debug170732-e7703b为29 PASS/1 FAIL：25接受时已到截止，原刺激前提未成立；132源/ELF/全部30行保留。新握手172532-eb1c0b专项通过，提交后hold客户端、接受后hold服务器，实际登记+110释放；不延长100 tick、不伪造结果，十组时间线/hold计数及九效果确认无重放成立。
- 当前debug173227-f387b2/release172802-a3be2f各相关五组30/30、132输入PASS：core、三共享组及启动26行。14项APP配置拒绝/两种预览上下文后完整arena/发布/资源保持，修正后原业务继续；最终协调者低水位66/213字无告警。原回滚/基线实际解析132+270控制PASS，54正向/348拒绝，非CPU执行。
- 当前24 debug148请求/129 ECHO/19快照、209诊断、7阻塞/34feed；release211/184/27、233诊断、73阻塞/40feed，十窗与最终守恒通过。H355/345及Python80/108输入、正常native各135/双ELF匹配复用，未重跑/重建；其他Q、调度、多板未新执行。
- 有限来源/预检门槛不等于正常运行/完整矩阵/CFI，2.6仅1/2/4/5/7就绪；3/6/8及普通APP/F411/N02-N25未签。证据归runs/mpu-entry-gates/20261026-v1及报告101；未枚举探针、串口或烧录。

## 2026-10-26 未知ACK确认及联合进度收尾

- 当前debug155633-10533d保护启动26/26、release160100-864829启动及共享三组29/29、debug160531-4abd80共享三组3/3、release160840-c77300逆序25→0两行PASS，均132输入。两profile相关四组各29行通过，不宣称完整31组/105执行本批全绿。
- 参数25实际九副作用/一个确认查询共十ID均在D交付17，迟回复18，九效果各提交一次、unknown=confirmed=9、queries10/query_timeouts1/replayed0。24两profile十窗通过：debug162请求/141 ECHO/21快照、229诊断、15 TX阻塞/32feed；release212/185/27、239诊断、80阻塞/40feed；字节/等待/队列/副本守恒成立。
- host160705-9bc3f1为355次/345不同Rust体、Python80、108输入PASS。实际runner解析218控制（52正向/166拒绝）PASS，非CPU执行。早期类型错误、Flash聚合溢出/cfg遗漏与有限整理各编译失败保留，不计CPU；早期两debug专项PASS保留原输入而不替代最终样本。
- 正常native各135输入/双ELF匹配复用，未重建或重求资源；其他Q/独立调度/多板未新执行。普通APP、完整矩阵/接受余量/F411仍未签，仅N01关闭；无探针枚举、串口或烧录。证据归runs/mpu-baseline-ack/20261026-v1及报告100，报告99原失败不改写。

## 2026-10-26 联合负载、资源汇合与未通过项

- host141303-a2c283为350次/340不同Rust体及Python80、106输入PASS，后续仅Q源修订，宿主输入复核匹配未重跑。原0/16/21/23的debug143621-f93c36与release143944-98f531专项PASS，不标完整25行/31组。
- 当前事件模型release150201-a306ed的参数24 PASS：210请求/183 ECHO/27快照、237诊断、71次TX阻塞、40次feed，RX70743/TX32474 B，712TX+447RX通知、无空闲伪通知；队列/等待/副本闭合。MSP3528 B和五任务历史空闲只属该Q夹具，不签峰值/余量。
- debug145829-9852c0在原协议收到OutcomeUnknown后FAIL，尚未进入联合阶段；此前窗口失进度与144430实际feed1尝试/1成功/0拒绝保留其旧事件模型范围。所有CPU失败的130份源/ELF/日志保留，不把合法未知当快照成功或拼接跨运行因果。
- 初始Flash溢出及容量模块遗漏编译失败保留；混合家族24的build元数据错绑经修复后，144805-ffc2c8按24→0实际参数/执行ELF/hash核对PASS，不回填旧元数据。119当前解析控制（6正向/113拒绝）PASS，非CPU次数，原112控制留原输入范围。
- 正常native各135输入/ELF/map复核复用，14个owner25972 B与其他1900/2024 B闭合静态账，不新建固件或重求根。完整Q/独立调度/多板/Bench未新执行，普通APP/debug联合进度/接受余量/F411未签，仅N01关闭，无硬件操作。证据归runs/mpu-joint-load/20261026-v1、报告99/资源51。

## 2026-10-26 当前六根正常基础PSP复核

- 固定release122419_e07900/debug122609_1dd2ec双ELF，当前基础PSP为Idle116/376、RX452/1840、TX212/1688、健康1136/3712、命令1216/3472、Sender1624/3952 B。严格普通链与40+32+4 B基本现场复核，静态容量未超；差额不记为运行峰值或接受余量。
- 直接52/健康16/命令28/Sender37项模型拒绝及Sender3项正向控制通过，非新增Rust/CPU测试。首次清单严格遍历和Sender旧reader适配失败分别保留，修正读取后重核；不修改固件或把未知成本填零。
- 证据归runs/mpu-current-psp/20261026-v1、报告98和资源50。没有新构建/H/Q/硬件操作；旧样本只保留其输入范围。当前条件MSP仍3820/7576 B，完整资源汇合/峰值/余量、普通APP/F411及剩余矩阵未签，仅N01关闭。

## 2026-10-26 当前过期分支与条件MSP复核

- 相同正常双ELF/各135输入上，expire普通572/1784 B，SysTick620/1888、各UART604/2032、SVC1468/5040 B，切换C136/764与fatal148/1364不变；六根及当前具体调用/表重新审查，非搬旧成本。
- 运行期条件1800/5372 B；真实父链/涂色/首SVC/掩码复核后16阶段3820/7576 B，距8 KiB4372/616 B未接受。启动采用完整UART根保守叠加，未利用空等待表收紧，不冒充最紧界或实测峰值。
- 52原Handler+17过期增量+31启动共100模型反例拒绝通过，非新CPU/Rust执行。旧源pin和Location迁移拒绝、一次NUL/分隔符匹配错误均保留；修正有限审查适用性，不改固件通过测试。
- 报告96的Q双profile各31组103执行/128输入、H348次/338不同体/Python80/104输入、native135及调度20输入/产物匹配复用，未重跑，无新构建或硬件操作。完整PSP/资源余量/普通APP/F411仍未签，仅N01关闭；证据归runs/mpu-expiry-resource/20261026-v1、报告97及资源49。

## 2026-10-26 UART到期后继推进修复回归

- 修复前debug120340-17c8b3实际FAIL：D891队头已超时，D+1后继仍pending1且ring1023，保存128份精确源/原ELF/日志。修复后debug120534-b8d026及更新结果字段后的release120637-d98d7f定向PASS，未补发IRQ或改100 tick。
- 最终完整Q debug120733-047ff3/release121559-e9bebb各31组/103不同参数执行、128输入PASS；原八轮和混合六轮保持，追加两到期后继与新调用，终态48 started/46 granted/2 timeout/pending0、RX9/TX11272/checksum1025702。两后继均在头D完成且早于自身D+2，原512 B不迟到提交。
- host122349-098ba3共348次/338不同Rust体及Python80、104输入PASS；实际解析158控制（2正向/156拒绝）PASS。控制脚本一次过早读取release未生成日志失败；等待同一运行结束后重试通过，没有重启运行或改判据。
- F411正常entry-layout release122419_e07900/debug122609_1dd2ec各135输入构建PASS，不可运行/烧录；Flash138620/393676 B，内核静态RAM27872/27996 B。原条件3756/7504 B及接受余量不直接继承新调用分支；Q startup0/6痕迹7212/3528 B不代替重核或F411测量。
- 独立调度20输入匹配复用，未重跑；五板APP/Bench/probe未重建，完整资源/矩阵/业务与F411未签，仅N01关闭，普通APP守卫不改。证据归runs/mpu-uart-progress/20261026-v1、报告96及资源48；无枚举/串口/烧录。

## 2026-10-26 混合UART观察消费与队头

- Q debug114812-cc3cde/release114854-4ceadb各一uart-multi进程、128输入PASS：原八轮及32/32汇总独立保持，新六轮的13事件精确验证Read/WaitRx和512/1 Write/WaitTx。先释放1 B时不绕过既有512 B队头，后续按序唯一完成，未完成帧/尾部/ring/字节及重复通知保持。
- 新增发送5122 B/checksum472270，最终RX9/TX9222/checksum841108、started44/granted44/pending0、超时/取消/失败0。宿主114944-ab31e3共347次/337不同Rust体及Python80 PASS，104输入；实际解析96控制（2正向/94拒绝）通过，非CPU次数。
- 生产native两份各135源与双ELF匹配复用，未重建或重做资源；独立调度未改不重跑。报告94全量的128输入现有三项专用fixture/runner变化，本批仅定向，不宣称31组103执行已重新通过。全部归runs/mpu-uart-mixed/20261026-v1及报告95，未出现新的固件FAIL。
- 新调用/旧队列、无新事件的队头到期推进、CPU回绕、其他现场/来源、物理USART或正常五worker仍未验收。普通APP/完整资源/接受余量/F411未签，仅N01关闭；无枚举/串口/烧录。

## 2026-10-26 两处真实帧刺激与全量回归

- 新观察器先运行旧代码：core105250-fba4b2记录ProbeScalar实际0xFFFFFFF8而非frame+96；UART105733-042db3记录0xFFFFFF90而非frame-8，均按预期目标不符终止。中间UART105421-200710因观察器误按64 B匹配而缺目标，属于夹具错误；全部FAILED/固件/原日志保留，未改长度1 B使测试通过。
- 修正R13构址和UART实际40 B前缀偏移后，debug定向105953-7a603d两组PASS。最终完整debug110121-b877c8/release110948-b40702各31组/103不同参数执行、128输入PASS；原42/46/62/别名/帧、四UART重等、FP/域/八故障/四IRQ/启动0-23保持。每profile七新真实目标回执不计七新进程，旧12队列目标保留。
- host111925-d6d5ff为345次/335不同Rust体与Python80 PASS，104输入；新增两几何模型测试。实际帧解析90控制（18正向/72拒绝）通过，不计CPU执行。两新站点均status7/detail0，目标数据、等待/trace/PendSV/UART指定状态不变，实际padding0，不外推全部填充帧。
- 四F411构建PASS：entry-layout release111950_ee8a01/debug112143_5829ce、probe core release112406_4a7822/debug112455_cc2a58。正常双ELF与报告90逐字节同，各135源只有probe.rs变化且未编入正常配置，条件MSP3756/7504 B复用，不签余量。probe release首次误带StackAuditPython被入口按模式拒绝，纠正参数后编译，未改模式校验。
- Q startup0/6痕迹仍7212/3528 B；原独立调度各20输入复核复用，未重跑。证据归runs/mpu-remaining-frame/20261026-v1及报告94/资源47；无硬件枚举/串口/烧录，普通APP与完整资源/矩阵/F411仍未签，仅N01关闭。

## 2026-10-26 UART超时后重新等待与身份回归

- UART debug102829-0a629a/release103036-d17986各一CPU执行PASS，128输入；原12截止/晚恢复和阶段16/6/10保留，新Read/Write/WaitRx/WaitTx各先20 tick超时再立即Forever重等。无条件通知保持帧/统计/队列，新条件在登记+3完成，重复通知无二次消费；终态24 started/10 granted/14 timed_out/pending0。
- 旧RX缓冲未写、新数据/尾部匹配；TX逐字节限定1024填充及唯一NEW!，OLD!未迟到提交，新增2052 B/184587校验和，最终9744 B/856734。四场景行不是额外四进程，也不是带Ticket的物理IRQ重放。
- 定向core/rpc-deadline debug103246-9c4d69/release103337-42e7d2各两CPU执行PASS，当前各128输入；core六截止/六重复/五旧票据拒绝，RPC六阶段/三旧回复/11 stale保留。宿主103503-6014de343次/333不同Rust体及Python80通过；两新增模型测试、实际UART解析块60控制通过，非新CPU次数。
- 初次直接脚本调用被PowerShell执行策略在入口前拒绝，无固件/结果目录；使用既有Bypass封装且保留Case数组后成功，属调用环境错误非固件失败。完整31组/103行未重跑，旧全量仍属127输入；原native/调度仅匹配复用，无硬件操作。
- 另确认旧UART522与probe ECHO仍用非特权MRS PSP构址，原拒绝码不证明真实帧命中，本批未将其计入新增覆盖，下一卡修夹具。证据归runs/mpu-uart-rewait/20261026-v1及报告93；普通APP/资源接受余量/F411仍未签，仅N01关闭。

## 2026-10-26 当前启动与MSP生命周期合成

- 相同正常双native/各135输入重新检查完整run，release67/debug1479函数；普通软件2760/7156 B，debug具体PRIMASK窗口5088 B。真实Reset/main驻留16 B，当前涂色pre-init汇编98 B、零软件栈、不驻留main，替代不适用的DefaultPreInit8 B合同。
- 首SVC基本212/736 B、扩展284/808 B，验证根56/428 B；重新核对MSP丢弃/PSP/CONTROL/BASEPRI和故障边界。与九正常中断链合成16阶段，限定静态MSP包络release3756/debug7504 B；debug普通启动7504大于UART窗口7336，静态差额4436/688 B不是接受余量。
- 31启动模型负向控制通过，覆盖涂色/文字池/父链、预留/超预算、首SVC、有限初始化和掩码窗口，非新CPU执行。旧pre-init合同拒绝保留原stderr；修正的是独立审查适用性，不是改固件绕过检查。
- 报告91归档先复核367条源记录（243规范化不同路径）/1722产物无漂移。当前无生产输入变化；Q各31组103行、host341次/331不同体/Python80、native与旧调度均匹配复用未重跑，无新构建/硬件操作。证据归runs/mpu-current-startup/20261026-v1、报告92/资源46。
- 完整PSP、接受余量、普通APP/服务/业务/兼容及F411仍未签，仅N01关闭。下一卡处理旧完成身份的实际缺格，不重复本批或以静态差额宣布资源验收。

## 2026-10-26 当前正常Handler的限定MSP包络

- 在报告90相同双native/各135输入上重新检查六个运行期根。release普通软件为SysTick280、UART各540、切换C136、SVC1412、致命148 B；debug为1460/1792/764/5040/1364 B。PendSV另计实际MSP保存8 B，PSP保存不计MSP。
- 正常F411四位拓扑九正常链、最大两层；首个Thread异常现场在PSP，嵌套Handler保守108 B，重基前额外332 B。运行期条件包络1744/5372 B，致命丢弃后独立372/1588 B；不签完整生命周期或接受余量。
- 52模型负向控制通过，覆盖未知/负成本、缺口/递归/调用、前缀/表/帧、错误拓扑和debug trace条件；非CPU新执行或Rust新测试。早期导入失败、旧前缀地址变化和检查器硬编码地址拒绝回执保留，最终具体检查通过，未改固件解决脚本问题。
- 报告90归档243输入/1548产物复核无漂移；本批复核完整Q各127输入、31组103行、host104输入与旧调度20输入，均仅复用未重跑，也无新构建/实机。证据归runs/mpu-current-handlers/20261026-v1、报告91/资源45。
- 普通APP守卫/权限/容量/截止不变，无探针/串口/烧录。完整启动/首SVC、PSP/MSP余量和其他服务/业务/兼容/F411仍待验收，仅N01关闭。

## 2026-10-26 正常授权构造的ARM栈子链

- before复核报告89两正常native及135输入，after正式构建release085539_1cc844/debug085443_2a0726通过，旧源码快照保留。仅protected_app_config.rs变化：debug本地2592→2000 B、policy完整普通软件3012→2232 B，父2856 B不变，选定run子链5868→5088 B；release652/父2016/子链2668 B不变。debug owned-array into_iter边10→0，sampler子链88/916 B不变，前后20模型负向控制拒绝。
- 完整Q debug085755-9168fa/release090650-d76622各31组/103不同参数行PASS，127输入一致、零失败；原正常授权/42/46/62/四别名/目标、worker/startup0-23及FP/域/故障/IRQ均保持。host085740-c88c06为341次/331不同Rust体和Python80 PASS，104输入，无新Rust测试体。
- 当前Q共享worker startup0/6 MSP痕迹仍debug7212/release3528 B，未见总峰值降低，不能按子链节省780 B签收全局余量或F411。静态Flash138204/393276 B、kernel RAM27872/27996 B，原8 KiB MSP/56 KiB arena/五栈guard与容量保持；新正常ELF不继承报告89相同字节声明。
- 首次after审查指向不存在的构建目录，被工具拒绝且未生成after结果；纠正实际路径后通过，未放宽模型或修改固件。原parser52控制按runner哈希复核复用、独立调度各20输入同理，不记新执行；五板APP/Bench、F411 probe及实机未重跑。
- 前后源/ELF/图/配置与原始日志归runs/mpu-policy-stack/20261026-v1及报告90；下一卡继续新ELF的完整MSP生命周期/嵌套。W01/完整PSP/MSP/接受余量和普通APP仍未签，2.6勾选与仅N01关闭不变，无探针/串口/烧录操作。

## 2026-10-26 旧probe目标与完整Q回归

- 081435-30044a因观察器表达式括号构建FAIL；081458-f6567d实际EXC_RETURN ED而夹具误设FD，CPU FAIL保留。修正夹具按已有FPU/104 B帧后，定向core081604-8d7b3f/081631-1d2ada、normal081651-38ea2b/081707-0fac20双profile通过；不修改任务权限或生产缓冲检查。
- 两次全量081737-912acf/082009-e8a3ee各13不同参数执行PASS后，在output ELF路径转换前退出，整轮FAILED，未执行不计PASS。原null command not found定位为上批normal解析覆盖全局WSL prefix，非随机环境故障；改名后四控制复现原冲突/确认新前缀，原日志/配置/哈希保留。
- 最终完整debug082321-c77c90/release083135-2dc3a1各31组/103不同参数行PASS，127输入一致；六probe每profile12实际目标、ED/104 B/padding0及本域完整4/200 B范围和7/0回复符合断言，原42/46/62/别名/八基本帧目标及全部原矩阵保持。
- host083833-d162be为341次/331不同Rust体和Python80 PASS；最终实际目标解析14正向/34篡改拒绝，加前缀四控制，共52开发控制PASS，非新增CPU次数。控制首版同名预期变量/AST多匹配问题修正后取最终回执，不计新Rust测试体。
- 四F411构建：entry-layout release083551_dc6eb5/debug083642_452653、probe core release083732_a5908a/debug083804_e01896均PASS，各135输入。正常双ELF与报告83一致，源表仅probe.rs变；重新绑定不等于完整预算/余量签收。独立调度20输入复核复用，未重跑；未执行多板兼容/串口/F411硬件。
- 原始失败/部分/最终日志和源/ELF/配置/图哈希归runs/mpu-probe-frame/20261026-v1及报告89。普通APP守卫和仅N01关闭保持；当前完整资源/其余服务/来源/帧/持续业务与F411仍未签，无探针/串口/烧录操作。

## 2026-10-26 正常队列内层与实际现场地址

- 初版080134-6ec6ea/080211-f91a47依次暴露场景未观察/具体group0 ordinal8；080304-f1d6c7直接记录实际0xFFFFFFF8与期望536976224不等。沿用MRS PSP是夹具刺激错误，不能以BadAddress误计当前帧覆盖；三个原失败保留，未修改生产服务。
- 改用SVC处R13后080337-003ab5/080357-fc2e25定向双profile先通过；增加八对实际frame/目标回执后，最终debug080514-a6b27c/release080530-d1c365各一进程/126输入PASS。五frame+24、三frame-104、归属/对齐和精确差值均符合断言，非扩展/填充帧证明。
- 新62错误为51 BadAddress/5 InvalidArgument/6 BufferTooSmall及精确detail；原42/46/四别名保持。192 B与512 B收发、包头/尾部/FIFO，以及199 B阻塞短输出先交付14/200、恢复后完整取回原队头通过；最终2 started/1 granted/1 failed/0 pending、队列空/CFSR0/watchdog1/1，原20 tick不延长。
- host080412-2bc2e2为341次/331不同Rust体和Python80 PASS，最终104输入无漂移；runner解析2正向/38篡改拒绝通过，含旧MRS假目标、错域/对齐/delta拒绝。完整Q未重跑，原native/调度仅输入/产物匹配复用，无硬件操作。
- 旧probe.rs1144/1156同类MRS站点未在本批改动/重跑，历史BadAddress不能签该处现场重叠，已挂下一卡。源/ELF/配置哈希与失败/中间/最终原日志归runs/mpu-normal-queue/20261026-v1及报告88；无生产权限/容量/截止变更，仅N01关闭，普通APP/完整矩阵/资源/持续业务/F411仍未签。

## 2026-10-26 有权操作外层请求错误

- 前置复核报告83双native各135输入/ELF无漂移，静态容量未越界；旧RX/MSP176/76 B差额不是当前完整预算或接受余量，不开放普通APP。
- 定向debug074747-8d87b7/release074806-d350e9各normal-abi一进程PASS，126输入一致。23操作/46外层错误的实际状态/detail符合27 InvalidArgument/19 BadAddress；原42拒绝、四别名/20 tick阻塞恢复及指定状态无变保持，未延长截止或加权。
- host074817-bf9ab2为339次/329不同Rust测试体及Python80项PASS，104输入。真实ABI/句柄/正常授权2520动态身份及角色顺序/分类定义测试非CPU；实际runner解析块2正向/28篡改拒绝控制PASS，非新Q执行。
- 完整31组/103行未在当前输入重跑，报告86原全量126输入保留旧范围、不标当前全绿。native/独立调度原输入与产物匹配仅复用，无新构建/运行；无生产src/权限/容量/截止或硬件操作。
- 原始样本、源/ELF/配置哈希、资源复核和解析控制归runs/mpu-abi-request/20261026-v1及报告87。仅外层校验子项退出，内层/全来源/帧/等待/资源/持续业务/F411仍待验收；2.6勾选和仅N01关闭不变。

## 2026-10-26 非probe CPU拒绝与别名

- 定向debug070709-13d76a/release071012-02fb60通过；当前完整debug071248-7b17bc/release072101-db9ed7各31组/103不同参数行PASS，126输入一致，旧uart/startup0-23/FP/故障/IRQ保留。新case用独立bin关闭默认特征，不是权限0的probe二进制改名。
- 五角色六拒绝操作、240及旧NOW，共40条；TX另两项22拒绝，共42。实际分类结果/零detail、指定等待/队列/trace/PendSV/设备/副本不变量、私有缓冲保持；240错误2、SignalWrongType5均符合实际边界，不把它当有权坏地址的全矩阵。
- 四别名：命令/健康StackSample29、命令/TX纯接收22；命令真实阻塞，保存帧0/5先交付再恢复核对数据及尾部。最终1started/1granted/0pending、七队列空、CFSR0、测试watchdog1start/1feed；不签物理设备、帧全矩阵或真实五业务。
- host071141-29d2e6完整337次/327不同Rust体及Python80PASS；两项新定义测试不计CPU。错误默认特征组合最终guard-final以指定build.rs原因拒绝并绑定126输入；初次guard无独立输入表，原日志/命令保留但不作为最终源绑定签收。
- 原native每profile135输入/报告83 ELF与原调度各20输入匹配仅复用，不重建/重跑。无生产src/权限/布局/容量或探针/串口/烧录操作，板上状态未重新核验。证据归runs/mpu-normal-abi/20261026-v1及报告86，旧样本/失败不改写；普通APP、完整服务/来源/资源/持续业务/F411仍待验收，仅N01关闭。

## 2026-10-26 正常授权别名与来源适用性审查

- host063623-019cb5完整335次/325不同Rust体及Python80项PASS；新增一项将真实22/29映射与正常角色授权组合的测试，2520种动态身份绑定不额外计作CPU样本，生产src/权限/布局/容量不变。
- 原MPU Q061124-fd0be5/061932-768b38各123输入匹配，复用原30组/102行，未重跑。其crate默认mpu-probe，不能把正常权限0外推为非probe二进制240 UnsupportedOperation分支已执行；这项保留待补CPU证据。
- 当前entry-layout原双ELF/各135输入与图匹配；从既有图记录五任务已知直接边，没有旧业务/BSP/锁等命中，已识别SVC均1。release缺口8/0/0/5/16、debug11/0/0/5/8分别保留在命令/RX/TX/健康/Sender根；不签完整来源、异常/栈预算或正常运行。
- 29+1操作/20调用项来源和适用性账归runs/mpu-service-surface/20261026-v1及报告85。初版分析另保留，补充最终非probe边界后以review-final.json及两表哈希重新核对；不是执行新的全参数矩阵。
- 无新native/Q构建执行、探针/串口或烧录，板上状态未重新核验。普通APP守卫及仅N01关闭不变；下一小批先补非probe真实CPU边界，不新增Signal对象/原型权限或取消/删除接口，完整服务/资源/持续负载/F411仍待验收。

## 2026-10-26 UART同类多等待者收尾

- 定向debug060604-a6e8cb/release061024-90551a均通过八场景；正式完整debug061124-fd0be5/release061932-768b38各30组/102不同参数行PASS，123输入一致。新uart-multi之外的原uart截止/错误和startup0-23保持回归，未由定向结果替代全量。
- 两profile八轮均符合优先级3,2和反PID同级FIFO5,4；消费操作两事件相隔5 tick，就绪操作一次事件完成两个等待且资源仍在。8空条件/12重复通知无重复交付，RX6/TX4100/checksum368838，32started/granted含16信号等待，零pending/超时/取消/错误。
- 宿主061108-74d7d0为334次/324不同Rust测试体及Python80项PASS。旧独立调度044749-contract-5311fb/044840-contract-b6c204各20输入无漂移，复用原13确定性+1真实闭环，不计新执行。
- 早期060042-d47ea9误以为阻塞帧R0仍是selector而FAIL；060252-a6154f依赖无预热采样的cached diagnostics并unwrap None而FAIL。改正夹具观察，不改生产SVC/等待算法，两份原始ELF/日志/已记录源码哈希保留，不声称恢复旧源码全文。
- 当前native release051706_74dc60/debug051752_bd2447各135输入及原ELF无漂移，仅复用不新构建。静态布局仍在预算内；旧debug RX/MSP条件差额176/76 B不作为当前完整预算或余量签收。无探针/串口/烧录操作，板上状态未重新核验。
- 本批证据归runs/mpu-uart-multi/20261026-v1及报告84，普通APP、完整服务/来源/上下文、当前资源、持续负载和F411仍待验收，只有N01关闭。下一批先做操作1-29适用性与C01-C20来源缺格账，不新增取消/删除API或同类通用工具。

## 2026-10-26 固件身份与兼容构建子项

- 本次host050930-1b11b9为331次/321不同Rust测试体，新增3体覆盖64种feature组合、schema和板型/角色/变体；Python80项PASS。正式身份053011-963cb1共56项PASS，其中40结构/配置/只读租约/CLI项及16实际ELF；22合法组合在一项内，不计CPU运行。
- 重新冻结后的build-matrix-final.json全部16项PASS：五板可信APP、F411 Bench、四板UART probe、F411 entry-layout双profile/layout release/probe core双profile/sender release。四板UART镜像确认无RTOS首任务/校验/系统调用符号，不是硬件串口验证。
- 当前native entry-layout release051706_74dc60/debug051752_bd2447各135输入，Flash138204/394232 B、RAM27872/27996 B，仅Flash增32 B；正式布局/20根提取及复位隔离通过，仍不可运行/烧录，完整当前PSP/MSP与余量未签。
- 四个预期编译拒绝通过：普通mpu守卫仍报迁移未完成，mpu+bench/mpu+UART/非F411 probe明确拒绝。五脚本AST合法；HIL仅前置源码核对，未构造或打开串口、枚举探针或烧录。
- 原Q043059-1943c6/043934-945353各121输入与独立调度044749-contract-5311fb/044840-contract-b6c204各20输入无漂移，只复用原范围，未重跑，不覆盖新native Reset/链接/身份/UART运行。
- 首native050306_ecf1da后处理因未允许GNU_RETAIN失败；初始矩阵051430_cfab0f UART因缺RTOS符号链接失败，均保留原ELF/日志/元数据。早期夹具转换/条件失败、空Images子范围及中间成功不冒充最终16镜像范围，详见报告83。
- 证据归runs/mpu-boot-identity/20261026-v1。只完成身份/兼容构建子范围和开放门槛盘点，2.6仅第1项源码条件就绪；N02-N25、普通APP、完整服务/资源和F411仍待验收，下一批聚焦UART多等待者/等待边界。

## 2026-10-26 ACK未知结果与公平交错收尾

- 新增诊断后的旧16/21单次PASS不作修复证明；22初版041041-cf4243/041553-5ebb99/042210-1bb2d7均FAIL并保留，分别遇到ACK路径未知、确认查询也未知及零载荷Snapshot被观察器漏掉。23初版041051-094bc3明确Logs pending=0而旧前置失败，修正后042220-73b558通过；未反推报告81旧样本缺失的现场。
- 修正观察器后定向22的043002-98c892通过；正式当前debug043059-1943c6/release043934-945353各29组/101不同参数行PASS，121输入相同。双profile22均两次原100 tick精确超时、迟到reply18，applied/replays=1/1、InjectResponse129；23均初始pending0、窗口开始66 B、500 tick内8行、progress62/feed推进及8:1公平通过，原容量/授权/进度不减。
- 本次host044727-182eab为328次/318不同Rust测试体，含两项ACK确认正/负向测试；可选Python80项PASS。独立调度debug044749-contract-5311fb/release044840-contract-b6c204各13确定性+1真实闭环PASS，contract_gaps=0。
- 无生产源/主构建/容量/MPU策略改动或新native，每profile132输入及报告80 ELF哈希核对无漂移；Q仪器开销不当native栈峰值。普通APP守卫、只有N01关闭状态保持；未枚举探针、打开串口或烧录，完整预算/普通配置/其余矩阵及F411仍待验收，下一批转普通启动/实际BSP门槛。
- 原始结果、配置、源/固件哈希与当前快照归runs/mpu-debug-regression/20261026-v1，具体结论见报告82/TESTING86；旧失败不改写，未执行多板兼容不补记本次通过。

## 2026-10-26 MSP采样分支与完整回归阻断

- 固定报告80 native不重建，生产输入/ELF/图复核；采样on_tick普通界88/892 B，SysTick该分支88/916 B，9/66函数无未知。16项开发负向控制拒绝，不计CPU/宿主测试；完整MSP和100 us未签收，源/路径见runs/mpu-msp-sampler-audit。
- Q release033348-5d4538完整29组/99行通过；debug033337-cc5db6为38行37PASS/1FAIL、独立尾部034055-e65540为59行58PASS/1FAIL，同一121输入累计97不同参数95PASS/2FAIL，17/18未执行。startup16输出14行后ERR outcome_unknown、startup21 Logs阶段cnc.tx_pending预条件失败；两失败同一0607B71F...D5F58C ELF，原始样本不改，不能写完整debug通过。
- 现有LOAD时序及未打印的CNC pending不足以归因，下一批补最小只读请求/阶段现场，不放宽100 tick、容量/优先级或进度断言，不盲重发ACK。release通过不覆盖debug失败，普通APP入口继续阻断，详见报告81/failure-cards.json。
- 专用msp-watermark原始PRIMASK0/1及屏蔽态缺cookie拒绝均保留原掩码/旧pending；初版033017-0ca91a因谓词误读失败，原日志/ELF保留，改读原始位后033145-d23f25及完整/补验同case通过，不涉及生产修复。
- host033544-886a83为326次/316不同Rust测试体及Python80项通过；独立调度debug033358-contract-56dec0/release033643-contract-4b5ba7各13确定性+1真实闭环通过。无新native/多板构建或硬件执行；完整预算/微秒时延、普通APP/服务/实机仍待验收，仅N01关闭。

## 2026-10-26 MSP有界观测与CPU专项

- 当前host031305-f56bee为326次/316不同测试体通过，三项新MSP几何测试通过，未运行可选Python套件。最终匹配输入的Q release031647-c36c32/031821-fbab82、debug031657-16a078/031811-fb6e08合计各六组/17次通过，含msp-watermark、startup0/6、core、FP、四IRQ与八故障；不是完整29组/99次Q。
- 专用actor查询/采样WrongContext、涂色调用返回后CONTROL=3、release/debug127/126次真实阻塞恢复及CFSR0通过；Handler临时cookie为0仍不重涂，初始None/缺cookie保持未知通过。没有写栈canary制造峰值，旧128 B守卫只读通过。
- 共享五worker正常/pending两样本MSP使用痕迹release3528 B、debug7212 B，每步最多32位置、历史free不回升/轮数不倒退。观测包含Q测试I/O/观察器开销，active-boundary未触发，不是F411/最坏界或接受余量；专用actor的1520/6188 B独立记账。
- native031010_adcbcb release/031205_76eba8 debug entry-layout构建/布局/正式栈提取通过，强pre_init/Reset首BL/.uninit/零栈painter按实际ELF核对；Flash138172/394200 B、静态RAM27872/27996 B，新增68 B，原分区/栈/guard/容量不变，固件仍不可运行/烧录。
- 原030232_1aa92a native及030206-9d155d Q构建因msp命名冲突失败，未运行Q，原日志保留；早期通过及Handler断言加强前样本也保留，不重复累计覆盖。当前源/固件/配置/日志见报告80及runs/mpu-msp-watermark；旧PSP/MSP数值不直接继承。独立调度/兼容/其余矩阵、完整资源/临界区、普通APP/F411仍待验收，仅N01关闭，未操作硬件。

## 2026-10-26 条件静态MSP生命周期

- `runs/mpu-msp-lifecycle-audit/20261026-v1/`固定原native双profile，各129输入/113文件src/ELF及旧回执匹配；七个普通根/profile独立严格重算，debug可中断界5868 B，未计作旧合同全重跑。
- 正常支持拓扑九条链/16阶段及首SVC/故障丢弃边界审查通过，条件静态包络3756/8116 B、差额4436/76 B；debug运行SVC5372、SysTick+UART3692、PendSV+UART3004 B没有抬高旧最大值，不是实测水位/CPU矩阵/接受余量。
- 40项开发拒绝/两项正向控制通过，319输入/154产物封存复核零漂移；首版及加强前置/零帧断言后的回执保留，无新增生产失败，见报告79。
- 无生产改动/新构建/宿主套件/QEMU/调度/探针/串口/实机执行；完整资源/水位、普通APP/其余矩阵/F411待验收，仅N01关闭。

## 2026-10-26 正常Sender非默认格式化与六根静态PSP

- `runs/mpu-sender-worker-audit/20261026-v1/`固定原native双profile，各129输入/完整113文件src及ELF匹配。LINE默认/RT {:02X}两点四参数、实际选项/构造器/内联接收者审查通过，不宣称全部优化descriptor逐字证明。
- Sender完整普通界1548/3876 B，基本静态PSP1624/3952 B，可用8160 B，差额6536/4208 B；39/435函数、5011/18700编译指令出现数无FP/协处理器/CONTROL写入，包含父帧/检查/panic。旧根证据哈希/具体入口核对后汇总六个正常基本静态PSP子项。
- 37项开发拒绝/三项正向控制通过；Engine多case及实际尾调epilogue的辅助失败/旧版本保留。350输入/174产物封存复核零漂移，实际记录见报告78。
- 无生产修改、新构建、宿主套件/QEMU/独立调度或硬件执行；完整MSP/水位、普通APP/其余矩阵/F411仍待验收，仅N01关闭。

## 2026-10-26 完整正常命令源码合同与静态PSP

- `runs/mpu-command-worker-audit/20261026-v1/`固定原entry-layout双profile，25源码生产点/23文字类型族/53参数审查通过；debug具体构造器/默认叶子全量核对，release可见callback/接收者核对，未宣称release全部descriptor逐字证明。
- 正常CommandPrivate完整普通界1140/3396 B，基本静态PSP1216/3472 B，可用4064 B，差额2848/592 B；53/482函数、6178/20730指令出现数无FP/协处理器/CONTROL写入，含RPC检查/panic路径。
- 28项开发拒绝控制通过，353输入/初次190及最终197产物复核零漂移；最终核对旧Record证据、当前两实际虚表和完整113文件src。原读取器/局部预期/Windows路径计数失败及旧版本均保留，详见报告77。
- 无生产修改、新构建、宿主套件、QEMU、独立调度或硬件执行；普通APP未开放，Sender/完整MSP/水位/其余矩阵/F411待验收，只有N01关闭。

## 2026-10-26 完整正常健康静态PSP
- `runs/mpu-health-worker-audit/20261025-v1/`原entry-layout双profile完整HealthPrivate静态入口审查通过，各129输入/完整113文件src及ELF/map/图匹配；十生产点/72参数/八类型七目标/默认选项逐项核对，非单点外推，无新构建/宿主套件/QEMU/调度/硬件执行。
- 完整普通界1060/3636 B，43/402函数与4418/17019条编译指令出现数无FP/协处理器/CONTROL写入；正常基本静态PSP1136/3712 B，对4064 B差额2928/352 B。包括入口/worker父帧，运行峰值/完整MSP/其余任务仍未签收。
- 16项开发拒绝控制通过；原退出块寄存器读取和usize合并符号拒绝/旧版本保留，当前通用图仍unknown。334输入、源码/逐字段/路径/日志及封存见报告76；普通APP/F411仍待验收，只有N01关闭，下一批转命令worker。

## 2026-10-25 健康快照格式化单点
- `runs/mpu-health-format-point/20261025-v1/`同一entry-layout两profile的18参数对/五目标、只读文本/descriptor及实际Record静态检查通过；各129输入/完整113文件src及ELF/map/图匹配。23项开发反向检查通过，其中9项内存内指令/数据变异拒绝，实际ELF未改，不计H/Q或目标CPU次数。
- 默认上下文普通界：formatter340/828 B、emit396/1300 B，加health_line驻留296/760 B后692/2060 B；21/103个emit普通函数与1931/4333条指令出现数无FP/协处理器/CONTROL写入。全worker/完整PSP/MSP/峰值仍未签收，其他上下文未知保留。
- 原release误用debug helper的拒绝/旧版本保留并独立核对实际release inline路线；源码/辅助rust-src/ELF/图/原始日志及329输入封存见报告75。无新构建、宿主套件、QEMU、调度或硬件执行；普通APP/F411仍待验收，只有N01关闭。

## 2026-10-25 同一entry-layout资源合同重放
- `runs/mpu-entry-resource-audit/20261025-v1/`两份固定候选合同重放通过，各129输入/完整113文件src及ELF/map/图匹配；run/首SVC/IRQ/窗口、八SVC函数/九表/三原子函数及故障现场重新核对。未新增构建、宿主、QEMU、独立调度或硬件执行。
- 正常父链在同一ELF重验后按阶段合成：局部MSP3756/8116 B，debug差额76 B不是完整余量；Idle/RX/TX基本静态PSP仍release116/452/212 B、debug376/1840/1688 B。原16个Idle控制、四项PendSV反向、六根编译状态及四项阶段合成检查通过，不计CPU测试数。
- 单态化身份/排序、嵌入符号及附加包装器失配等九次原拒绝/启动错误均保留；最终依据实际BL或完整DWARF类型重绑，未改生产实现或放宽栈/ABI检查。summary检查418文件，完整预算/峰值/普通APP/服务矩阵/F411仍未签收；证据和限制见报告74。

## 2026-10-25 正常入口审计与构建拒绝
- 新entry-layout release/debug `runs/build/20261025_213749_980429_f411-nucleo_release_mpu-entry-layout/`、`213940_b36b53_f411-nucleo_debug_mpu-entry-layout/`通过，真实父链0/8/8合计16 B，pre-init单列8 B；复位向量及ELF入口实际指向停机包装。14开发控制、六配置拒绝和两改名镜像的无硬件stub烧录拒绝通过，原日志/哈希归`runs/mpu-entry-layout-audit/20261025-v1/`。
- 连同无Python入口样本、旧layout双profile、可信F411双profile和可信F103 release共八构建通过，各129输入收尾匹配；宿主`runs/host-tests/20261025-214350-2d0b33/`323次/313不同名PASS，97输入，无Python单元执行。没有Q、独立调度、探针/串口或实机执行。
- 额外F103 debug `runs/build/20261025_215258_6b7404_f103c8-bluepill_debug_app/`FAIL，Flash超66752 B，无固件快照；不扩容、不宣称debug或全兼容通过，不追溯归因。原pre-init夹具假设和stderr编码读取错误保留后修正；完整资源/新候选合同重绑/三任务格式化/普通APP/F411仍缺，见报告73。

## 2026-10-25 当前MSP局部合同重放
- `runs/mpu-msp-rebind/20261025-v1/`当前release/debug具体合同重放通过，SVC八函数/九表及三原子函数重绑；最终audit-v3退出0、16开发控制PASS，不计CPU。各128输入/完整src树与当前匹配，未新增native构建、H/Q、独立调度或硬件执行。
- 当前限定MSP仍3740/8100 B，正常main父链null；debug92 B差额需留给未证明父链和额外余量，不签收完整8 KiB。审计Reset实际只到halt，96/260 B及前缀16 B不作为正常main证据。
- 原debug合同在SP+32字段检查拒绝，补核DWARF字段4/描述符基址24/实际SP+28及五个64 B复制后通过；原日志/版本保留。聚合夹具旧Reset假设和活跃stdout哈希漂移独立归档修正，未改生产代码。源/ELF/map/图/日志/最终封存见报告72，完整资源、三任务格式化、普通APP/F411仍待验收。

## 2026-10-25 基本现场合成与上下文定向回归
- 正式Q debug`runs/qemu-mpu/20261025-204810-c03ef0/`、release`20261025-204959-3f1df7/`各四组/7次/4 ELF/117输入PASS，限irq-context四参数、fp-context/fp-denied/fp-revoked。各IRQ参数FP/basic64轮且整数/FP错误0，fp-context为65/64/64轮mismatches0；NOCP/撤销检查CFSR0x80000、CPACR0x500000、EXC_RETURN FFFFFFFD。
- 固定native审查18项开发正反控制PASS，不计CPU；旧候选各128输入/完整src与当前匹配，三根实际普通集合无FP/协处理器/CONTROL写入，PendSV/SVC和基本初始化支持PSP合成。release Idle/RX/TX116/452/212 B、debug376/1840/1688 B，debug差额136/176/328 B；选定静态子项成立，不是峰值或完整预算签收。
- 原始日志、八份Q ELF/两份native哈希、ARM参考PDF及源/工具封存见报告71和`runs/mpu-context-composition-audit/20261025-v1/`；双Q源清单相同且收尾全部匹配。启动执行策略/TLS下载环境错误独立记录，无新增固件失败。没有宿主/native构建/独立调度/硬件执行，未跑默认28组/98次全套，普通APP/完整MSP/正常main/三任务格式化/F411仍待验收。

## 2026-10-25 正常配置Idle普通栈审查
- `runs/mpu-idle-context-audit/20261025-v1/review.ps1`开发审查退出0，16项正反控制通过，不计CPU或宿主。两个native候选各128输入/完整112文件src树与当前一致，ELF/map/图匹配；无新增构建、H/Q、独立调度或硬件执行。
- 正常配置空队列状态审查后，原全部直接成本保留，Idle普通界release40 B/debug300 B；通用callback仍unknown。debug扩展算术候选512/512 B无余量依据，现场合成未证，不签收完整PSP，也不宣称已溢出。
- 原始stdout/stderr、命令、源码快照/哈希见上述目录及报告70；初始工具引号/模块命名错误单列，不冒充固件失败。RX/TX旧普通界复用，当前MSP/正常main/格式化和F411仍缺，普通APP未开放，只有N01关闭。

## 2026-10-25 RPC真实Thread回复三点与恢复
- 宿主`runs/host-tests/20261025-195235-e323c9/`323次/313不同测试名PASS，97输入，无Python。Q debug`runs/qemu-mpu/20261025-195930-8f3cd7/`、release`200446-c0e4d5/`各四组/25次/4 ELF/117输入PASS，仅rpc-deadline/rpc/uart/startup完整22参数；新组6阶段仍计1次CPU，未跑默认28组/98次全套。
- debug主边界D24/74/124，回复23/74/125、交付23/74/124、选中29/79/129；release D21/71/121，回复20/71/122、交付20/71/121、选中26/76/126。唯一D后台扫描延后有日志/元数据，真实SVC仍拒绝到期回复；三恢复的旧ID/重复长回复不改新等待/缓冲/尾部，12登记/10授权/2超时/0等待，stale11。
- 初版`195244-31d11b`因观察器误把有限等待模式写作2（实际1）在首登记断言失败；改用生产Request::decode语义匹配Wait::For(20)，不改ABI或内核。修正单组`195504-4a15fe`及最终双profile独立保留，不累计次数；Handler验证不发SVC，stale在Thread读取且观察真实返回。
- 双Q各117/宿主97输入收尾未变，与报告68所跟踪71份生产src相同。哈希、原始逐行结果及范围见报告69；没有native、多板、独立调度或硬件执行，完整资源/普通APP/F411与全部剩余矩阵仍待验收。

## 2026-10-25 UART严格截止与D+5晚恢复
- 宿主`runs/host-tests/20261025-191958-8dc5ff/`321次/311不同测试名PASS，96输入，无Python；新增三点组合与回绕公式两项。
- Q debug`runs/qemu-mpu/20261025-192403-b82c2d/`、release`192701-c7ab82/`各四组/4次/4 ELF/115输入PASS，仅uart/output/tx-worker/rx-worker；uart内部12行/1 summary，不新增12个CPU执行。四操作三点、D未普通扫描、晚运行结果保持、RX/TX副作用和新Poll/12次重复IRQ通过；终态16登记/6授权/10超时/0等待，7692 B/校验和672147。
- 初版`192008-742ac2`在三个读阶段后，写成功后的后续Poll误要求64 B空闲，实际空闲60，于line147/result65683失败；改查下一步所需4 B，不改被测64 B条件或生产逻辑。修正单组`192141-0cc270`及最终双profile各自保留，不累计次数。
- 输入收尾复核双Q各115/宿主96均未变，71份生产src与报告67相同；哈希/逐行原文和限制见报告68。配置仍27组/97次，本批未重跑新输入全套/native/多板/独立调度或硬件，完整资源/普通APP/F411仍待验收。

## 2026-10-25 五任务输出公平与实际Sender进度
- 宿主`runs/host-tests/20261025-184310-026552/`319次/309不同测试名PASS，95输入，无Python执行；新增公平oracle正反控制和超长输入边界。
- Q release`runs/qemu-mpu/20261025-184951-f7c6d8/`、debug`185714-28715b/`各现有完整27组/97次/27 ELF/113输入PASS。先行21专项`184322-05ac48`、四组debug25次`184542-14ca54`单列；最终增加窗口前CNC缓存/无ACK检查后扩大全套，未累计先行次数。
- 两profile21均echo16/诊断12尝试8接受4拒绝/完整诊断8、max_run8、reliable_pending11、hold500 tick、sender_held=sender_lines8、progress62/feed推进；窗口前CNC待发release66/debug67 B，至少7行是窗口内新提交，最终复制快照8行完成。后续精确line_drop12/cmd_drop0和原协议/健康/CNC两环清空通过。
- 双Q113输入及宿主95输入收尾核对无变化，对比报告66所跟踪71份生产src未改。无新增失败，旧失败保留；原始日志/哈希/限制见报告67。未执行native、多板、独立调度或硬件，普通APP/完整资源/持续压力及F411门槛保留。

## 2026-10-25 五任务慢TX背压与恢复
- 宿主`runs/host-tests/20261025-182424-ca3ae9/`317次/307不同测试名PASS，94输入，无Python执行；新增独立ECHO刺激和容量边界检查。
- Q debug`runs/qemu-mpu/20261025-182542-daeb3b/`、release`182830-1c4fc2/`各四组/24次/4 ELF/111输入PASS，仅startup完整21参数和command-worker/boot-pending/boot-rollback，非完整27组。先行20专项`182437-fbe904`单列，最终版收紧CRLF后重新执行两profile。
- 两profile20均sent=received16、payload/wire2816/2848 B、hold500 tick、UART890 B不变；窗口内命令再次阻塞4/4次、TX21/25次，progress62且健康feed增加；恢复及原后续协议/健康/两空闲等待通过。无新增失败，保留旧样本。
- 源码/固件哈希与限制见报告66；两Q111输入及宿主94输入收尾复核无变化，对比报告65所跟踪71份生产src未改。本批未执行native、多板、独立调度或硬件；普通APP、完整资源/持续业务/日志公平及F411仍待验收。

## 2026-10-25 五任务Bridge暂停恢复与中止
- 正式宿主`runs/host-tests/20261025-180403-583c5c/`316次/306不同测试名PASS，93输入；新增32条64 B刺激的独立性/归一化/命令边界测试。无Python执行。
- Q debug`runs/qemu-mpu/20261025-180531-e9d95e/`、release`180917-d60004/`各四组/23次/4 ELF/109输入PASS：startup完整20参数加command-worker、boot-pending、boot-rollback，非完整27组；先行19专项`180243-a12b38`另计。
- 两profile19均loaded32、wire_lines3、acks2、controls4、snapshots5，暂停/Idle不续发窗口各500 tick，五任务心跳progress62且feed推进，unknown=queries=0、装载提交32；原后续协议/健康/pending/回滚/容量及确定性截止断言保留。
- 正式输入结束复核未变；本批无新增失败，不改写旧失败。哈希及限制见报告65；Bridge reset记录不等于物理reset/停机。未修改生产源码或执行native、多板、独立调度/硬件测试，普通APP/完整资源/F411门槛保留。

## 2026-10-25 RPC截止观察与未知结果确认
- 正式宿主`runs/host-tests/20261025-173901-af5f52/`315次/305不同测试名PASS，92输入，无Python执行；五个成功及十四个停止选择器均入账。
- 最终startup完整组debug`runs/qemu-mpu/20261025-174700-460f05/`、release`20261025-174844-5672a7/`各19次/1 ELF/107输入PASS，仅此组，不是27组全套。正式输入结束复核无变化。
- 参数18实际accept后固定延迟Sender110 tick，debug登记152/截止交付252/迟到回复273，release40/140/151；两者status=17、reply_status=18，unknown=queries=1、LOAD LINE提交129次，128行完整流送/ACK及原协议/健康继续。16/17两独立容量场景与原0-15断言保留；未延长截止或修改生产调度。
- 初版测试重导出编译失败`173005-d5c4dc`及先行16/17`173114-1f9683`、18`173625-7eb6cc`样本分别保留，不累计CPU次数。前一版19参数`173915-dae3c1`/`174125-4fd259`保留；收尾修正观察器按字节volatile读取后双profile重跑，最终样本如上。过滤参数错组`174201-61d795`、重复索引`174205-8788ea`均在CPU前拒绝，非RTOS用例。
- 旧peer漏处理合法OutcomeUnknown的分支已补强为只读确认和不重放断言；历史63节那次超时的实际时序仍未知，不宣称因果已复现/内核修复或100 tick负载上界。限制及固件哈希见报告64；无native、多板、独立调度/硬件执行，普通APP/完整资源/F411门槛保留。

## 2026-10-25 五任务Sender容量专项
- 宿主正式入口`runs/host-tests/20261025-171235-77ee26/`315次/305不同测试名PASS，新增三项容量刺激/归一化/精确1 B越界检查；未运行Python工具测试。
- Q release`runs/qemu-mpu/20261025-171220-7fd2f9/`和debug`20261025-171542-a4cc1d/`各四组/21次/4 ELF/106输入PASS，仅为startup/command-worker/boot-pending/boot-rollback，不是本批完整27组。两个独立容量回执分别128行/1024 B和69行/8192 B，额外1 B行拒绝；原作业逐字节流送/ACK、前后快照及原协议/健康回归保持。
- 保留release`170831-783aeb`漏分health_sample的夹具失败；`171008-08fc77`是额外7 B行的中间PASS，不替代最终1 B边界。初次宿主`170814-50d53b`未含最终第三项刺激测试，不累加次数。
- debug`171246-ac5894`在16首条LOAD LINE返回OutcomeUnknown中止，17及后续未运行；其startup ELF与单独重跑PASS同为SHA256 `07074A9D1C00AC73A0E48F9547EC06EEBF78BD03F2C0E7F51B49B50804E5077D`。与release并行只是观察，尚未定位因果；不以重跑通过宣称解决或关闭稳定性，下一批先查请求时序。
- 正式输入结束复核无变化；未修改生产代码或运行native、多板、独立调度/实机测试。证据和限制见报告63，普通APP守卫、完整资源及全部F411门槛保留，只有N01关闭，无硬件操作。

## 2026-10-25 业务枚举与格式化绑定检查

- 报告61 ELF未变，十五具体函数/十八表及111条普通调用边核对；优化ControlOp五输入/末表绕过、Response byte134真实link_ready布尔niche均保留实际依据。恢复调用后新暴露的error_code/as_str两表继续展开，最终普通RPC/编码子链548 B和540/1068 B另记，不称完整worker栈通过。
- debug十一构造叶子/十callback和Record虚表检查通过；全部worker Arguments/receiver和release内联尚未闭合，三任务完整根仍null。最终86项开发控制PASS，原80项中间检查保留、不累加CPU计数；两项串行review进程退出0。
- 未改生产源/正式入口或固件，没有新H/Q/native/兼容/调度执行。核对全部相关输入/固件/map/原始日志后，复用报告61 host312/302与Python80、双Q各27组/91次、五native构建、兼容六PASS/两SKIP及双调度13+1；无硬件smoke/性能/长稳。
- 保留inspect模块遮蔽导入失败、Response读取器错误字段名的原程序/拒绝及各中间样本；未改有效域/预算消除拒绝。当前源/文档副本和证据哈希归报告62及runs/mpu-worker-stack-audit的audit/summary/seal，仅N01关闭，完整资源/普通APP/F411与独立签收待验收，未操作硬件。

## 2026-10-25 静态业务入口与普通PSP回归

- 首轮宿主Rust312/Python78通过，随后旧layout报告仅识别动态前缀，首次release构建以Missing entry candidate records拒绝。原失败ELF/元数据/日志及v1命令不改写；提取器单列静态普通根，完整五静态或五旧动态集合均受检查，缺失/混合仍拒绝，完整预算位不放宽。
- 重跑host`20261025-032712-85c38b`的Rust312次/302不同测试体、Python80项PASS。Q debug`033204-c5a511`/release`033713-68c130`各27组/91次/104输入PASS；固定目标/实际state、原绑定负向/首交接、业务/服务/FP/IRQ及八故障断言保留。
- 新native layout/core双profile及默认layout五构建PASS；兼容`20261025_032954`六构建PASS/两既定SKIP；调度`033116-contract-6e2754`/`033147-contract-d3b376`各13+1 PASS，contract_gaps=0。无硬件smoke/性能/长稳。
- 当前native五种类型化DWARF与实际BL核对，含首次入口的RX普通链376/1764 B、TX136/1612 B；独立递推及28项开发控制PASS，不计CPU。三任务/Idle未知，基本/扩展候选未签收，旧MSP具体合同尚未重绑新ELF；未将旧3740/8100 B拼接或把差额称余量。
- 来源/配置/源码文档/固件/map/原始日志哈希归报告61及runs/mpu-psp-audit的audit/summary/seal。盘点器旧符号误报与原样本保留；只有N01关闭，W01、普通APP、完整矩阵/资源、F411与独立签收待验收，未枚举探针、打开串口或烧录。

## 2026-10-25 致命MSP重基与当前预算回归

- 改造前在报告59 ELF重核普通链/UART窗口和95控制；debug run+故障保守界8628 B、UART+故障/NMI9356 B超出8192 B，原证据保留，不称实际溢出。改造后当前限定合成3740/8100 B，分离已丢弃的MSP父帧与诊断阶段，不含正常main/完整PSP/水位。
- 新host`022719-d1aa1d`的Rust309次/299不同测试体、Python78项PASS；先行Q debug`022426-7df273`八参数PASS，完整debug`023203-68ad28`/release`023710-14fd87`各27组/91次/104输入PASS。新F9/F1深MSP原帧0x2001E0E0保持、采样MSP已重基、PC未知，原哨兵/记录/持锁/文本/轮询/tick/feed及FP/IRQ/业务断言保留。
- 新native layout/core双profile及默认layout构建PASS；兼容`20261025_022955`六构建PASS/两既定SKIP；独立调度`023116-contract-b62277`/`023146-contract-6f79a1`各13+1 PASS，contract_gaps=0。没有实机smoke/性能/长稳。
- 当前95基础及145跨根/表/入口开发控制PASS，不计CPU用例；当前ELF全部普通合同、SVC/故障、链接MSP常量/捕获顺序/银行/屏障及限定阶段算术核对。保留首版把SVC纯常量参数叶子误判为formatter、第二版将8 B literal解码为代码的原拒绝，第三版按真实映射检查；未改生产代码、成本或预算消除误报。
- 证据及源码/文档/固件/map/原始日志哈希归报告60及runs/mpu-fault-stack-audit的audit/summary/seal。只有N01关闭，完整PSP/MSP、正常APP、剩余异常矩阵、F411及独立签收仍待验收；未枚举探针、打开串口或烧录。

## 2026-10-25 固定故障文本与新调用链回归

- 新host`20261025-014918-6675c9`的Rust308次/298不同测试体、Python78项PASS；新增六项逐字节等价、全宽数值/域与全部有效位、每片段失败及UART预算边界。先行debug故障专项`015006-48fda0`六参数PASS，另计不冒充额外完整矩阵。
- 新MPU debug`015523-a8cb4d`/release`020026-7edf4f`各完整27组/89次/104输入PASS。Q四种成功故障文本逐字节保持旧格式并核对polls=writes+calls；禁用0读/0写、忙恰4194304读/0写，后二者仅首片段，RAM先发布/不可覆盖、持锁、tick/feed和哨兵断言保留。
- 新native layout/core双profile及默认layout构建PASS；兼容`20261025_015314`六构建PASS/两既定SKIP；独立调度`015436-contract-179e7c`/`015506-contract-1062c2`各13确定性+1闭环PASS，contract_gaps=0。均为新执行，无硬件smoke/长稳/性能。
- 新native故障普通根release148 B/13函数、debug1364 B/133函数，C入口局部80/400 B；三处debug32位原子表另补完整SP/调用/Ordering及宽字独占体依据，不套旧u8合同，原自动缺口不改。新根无可达通用formatter/未知间接调用；不等同全MSP/嵌套或水位通过。
- 开发控制首版34项中load/store两个panic返回反例因错误预期失败：平衡SP表合同不必拒绝该反事实。原脚本/回执/日志保留；v2先检查原始正向证据，再直接测实际不返回端点，CAS仍测全表终末调用拒绝，正式34项开发控制PASS。不计CPU用例，未改生产代码、具体合同、索引或成本以通过。
- 证据和源码/文档/固件/map哈希归报告59及本包audit/summary/seal。其余旧run/IRQ/窗口/SVC合同尚待绑定新ELF，不能直接拼接旧数值；只有N01关闭，W01/W03/普通APP/F411与独立签收仍未完成，未操作硬件。

## 2026-10-25 运行期SVC与实际异常入口核算

- `runs/mpu-runtime-handler-audit/20261025-v1/review.ps1`的specs/SVC/entries通过，首版69控制中一个debug不返回反例因错误预期失败，原脚本/回执/日志保留；review-v2.ps1改为核对实际不返回证明后，69控制和原null清单重现PASS。release合法ProbeScalar编码与全部原调用保留，未改固件或栈判据。
- 当前运行期SVC普通链release1412 B/87函数、debug5040 B/1136函数，独立递推核对；实际PSP尾跳及四故障汇编前缀均不分配MSP，但故障Rust/输出仍null。NMI实际默认8 B停机体，限定SVC+NMI1528/5156 B、启动普通/UART+NMI3524/7884 B，不代表全异常预算/实测水位。
- 保留原清单严格遍历失败及slice_index_fail落空误报；最终只对实际不返回的普通fallthrough停止展开，callee成本不减，硬件故障另计。五个故障fmt间接调用及debug另一原子表仍未解。
- 无新H/Q/native/兼容/调度执行；完整输入与原始产物哈希复核后复用报告56的host302/292与Python78、Q两profile各27组/89次/103输入、native/兼容六构建两SKIP及调度13+1。开发控制不累加CPU计数。
- 当前证据、源码/文档快照与哈希归报告58及本包audit/summary/seal。只有N01关闭，W01/正常main/全MSP/PSP/普通APP/F411与独立签收仍待验收；未枚举探针、打开串口或烧录。

## 2026-10-25 当前ELF普通链与UART窗口重核

- `runs/mpu-relocated-stack-audit/20261025-v1/review.ps1`两profile具体检查及controls.ps1的95项开发控制PASS，包含首SVC向量/别名、帧/表/完整调用、条件BL、PendSV银行/FP/向量、BASEPRI及PRIMASK恢复。
- 当前普通run release2760 B/67函数、debug7156 B/1490函数；debug可中断部分5868 B，叠108 B现场与1792 B UART为7768 B，保留外层24 B和祖先帧。只签收限定普通/UART依据，不签收完整8 KiB、峰值或全局异常嵌套，旧8600/9056 B样本保留。
- 重现检查首版因CRLF存储与LF编码比较而FAIL，原脚本/索引/stderr保留；v2按平台字节方式重新生成比较，14个原文件及SHA256完全一致。未修改生成合同、ELF/图或生产输入以通过。
- 本批无新H/Q/native执行，完整源/产物哈希核对后复用报告56 host302/292及Python78、Q双profile各27组/89次/103输入、native/core/默认layout、兼容六构建/两SKIP和调度各13+1。开发控制不算CPU用例。
- 证据归验证报告57及本包audit/summary/seal；只有N01关闭，正常main、SVC/故障/NMI、完整PSP、普通APP、F411与独立验收仍缺，未操作硬件。

## 2026-10-25 启动窗口与常量权限构造器复验

- 新宿主`runs/host-tests/20261025-000906-7de030/`为Rust302次/292不同测试体、Python78项PASS，原2520种权限身份分配矩阵及新增初值等价/独立授权用例通过。
- 新MPU debug`20261025-000920-dad36e`/release`20261025-001423-f3682e`各完整27组/89次/103输入PASS；独立调度debug`000818-contract-ac383d`/release`000849-contract-674bba`各13确定性+1闭环PASS。
- 新native layout/core双profile及默认layout构建PASS，兼容`runs/regression/20261025_000658/`六构建PASS/两既定SKIP，无硬件smoke或长稳。
- 旧ELF外层PRIMASK窗口及19个嵌套free/646个函数核对，32项控制PASS；保留祖先帧后UART可中断run6700 B，叠加UART为8600 B，未签收8 KiB。原9056 B粗界和检查器初次拒绝不改写。
- 新native指令确认以Flash中528 B全零常量替代运行时new，policy局部2592 B未变；重新核对当前policy普通根release652 B/debug3012 B及13项控制，debug子链比原3844 B减少832 B，不外推整体预算。
- 保留窗口读取器的非unit返回值误假设及常量读取器MOV.W/MOVW误识别，修正读取器后另存回执，没有改固件/容量/断言使其通过。旧完整证书不沿用到新ELF。
- 证据归验证报告56、`runs/mpu-startup-window-audit/20261024-v1/`和`runs/mpu-policy-init-audit/20261025-v1/`。只有N01关闭，W01/完整资源/普通APP/F411及独立签收仍待验收，未操作硬件。

## 2026-10-24 普通IRQ与PendSV固定ELF审查

- 两profile普通SysTick为280/1460 B，UART1/2各540/1792 B；切换C根136/764 B，PendSV另有8 B MSP前缀。六个表完整调用、条件BL和恢复后的零驻留尾调用均核对，83项开发控制通过。
- 正常PSP运行、F411四位策略假设下，SysTick+UART与PendSV+UART局部MSP贡献928/3360 B和792/2672 B。启动+UART粗界3408/9056 B不是可同驻留或实测溢出证明；debug尚不能以此签收8 KiB。
- 保留链检查对条件BL的初次拒绝、后续debug内核回复闭包未解，以及控制生成器STR假设导致的StopIteration。修正检查器后新回执单独归档，未改变固件/预算判据。
- 无新H/Q/native执行；完整输入/原始日志哈希核对后复用报告53基线，host301/291及Python78、Q双profile各27组/89次/103输入、兼容六构建/两SKIP、调度各13+1。开发控制不累加CPU数量。
- 证据归验证报告55和`runs/mpu-handler-stack-audit/20261024-v1/`。只有N01关闭；完整预算/峰值/全局嵌套、正常APP及F411仍未验收，未触碰硬件。

## 2026-10-24 整个run普通软件审查

- `runs/mpu-run-stack-audit/20261024-v1/review.ps1`三条检查及35项正/负控制通过，实际核对BASEPRI/完整调用、u8 compare-exchange全25组合、15重试段和真实panic-halt出口。
- run普通上界release2760 B/debug7156 B、准备子链184/1000 B；首SVC阶段取最大不增。报告53原三处null/整run拒绝仍保留，新证书不覆盖普通main、异步/失败trap硬件处理或完整PSP/MSP。
- 本批无新H/Q/native执行；完整输入和原始产物核对后复用报告53的host301次/291不同测试体及Python78项、Q双profile各27组/89次/103输入、native/core/默认layout、兼容六构建/两既定SKIP及独立调度两profile各13+1。开发控制不加入CPU数量。
- 归档/范围见验证报告54及本包audit/summary/seal；只有N01关闭，W01、普通APP和F411门槛保留，未操作硬件。

## 2026-10-24 初始化普通链与固定横幅复验

- 新宿主`runs/host-tests/20261024-222616-5cc755/`：Rust301次/291不同测试体、Python78项PASS；六个新增横幅格式/边界测试。MPU debug`222629-f9c279`/release`223128-caacb6`各完整27组/89次/103输入PASS，生产编排Q组执行同源编码器。
- F411 layout/core两profile及默认layout新构建PASS；兼容`runs/regression/20261024_222406/`六构建PASS/两既定SKIP；调度debug`222528-contract-103e51`/release`222558-contract-d87ed6`各13确定性+1真实闭环PASS。未执行实机smoke。
- 初始化普通根500/4328 B，含run驻留548/4440 B；注册阶段重核仍2760/7156 B。初始化26、注册30、Reset14开发控制及43/95/39/43转录检查通过，另存ELF/启动绑定回执，不计作新H/Q进程。
- 保留initialize检查器对trap名称/BL组的两次拒绝、Reset检查器误认为pre-init无栈的拒绝及其原始版本/索引。按确切字节和实际8 B pre-init帧修正检查器，没有改CPU固件或预算判据使其通过。
- 整run组合明确因准备阶段三处未知成本拒绝，完整终端失败与逐PC缺口另存run-attempt.json/run-gaps.json，上界null；未执行其失败后十项控制。不是内核CPU反例，也不是完整资源通过。
- 证据归`runs/mpu-initialize-stack-audit/20261024-v1/`和验证报告53。只有N01关闭，普通APP守卫、完整PSP/MSP/矩阵与F411验收仍保留；未连接硬件。

## 2026-10-24 注册链深度与完整离线回归

- 当前宿主`runs/host-tests/20261024-214252-73451e/`：Rust295次/285不同测试体、Python78项PASS；MPU debug`runs/qemu-mpu/20261024-215805-5dbcb9/`、release`20261024-220315-6e7407/`各完整27组/89次/102输入PASS。
- 新F411 layout/core两profile及默认layout构建PASS；兼容`runs/regression/20261024_214043/`六构建PASS/两既定SKIP；独立调度debug`214204-contract-09a3da`/release`214234-contract-b7ec04`各13确定性+1真实闭环PASS。只构建和CPU执行分列，无硬件smoke。
- 固定正常无hook普通链原从run计2760/7756 B，第一版2760/7556 B，最终2760/7156 B；不是实测峰值或完整MSP验收。before/after各30开发控制、新ELF首SVC/父链复核、runner转录与ELF绑定回执另计，不累加H/Q数量。
- 保留第一版双profile`212237-426823`/`212734-ec67c8`及第二版失败`20261024-214303-18d330`：前85次通过后IRQ首参数因真实SysTick新pending与原全等断言冲突而失败，release未启动；冻结102输入、ELF和原始日志。修正为预置PendSV并强制旧位保留后，重新完整执行当前两profile，不拼接旧样本。
- 证据归`runs/mpu-registration-stack-audit/20261024-v2/`及验证报告52；完整Reset/main/初始化/嵌套/PSP与F411仍待验收，普通APP守卫保留，只有N01关闭。未枚举探针、打开串口或烧录。

## 2026-04-15 当前有效结论

### F411
- smoke：`runs/smoke/20260415_141156_f411-nucleo/`
- `1h soak`：`runs/soak/20260415_2411_f411_1h/`
- 结果：`8088/8088` 命令通过，`fault=0`

### F103
- smoke：`runs/smoke/20260415_185129_f103rct6-generic/`
- `1h soak`：
  - `runs/soak/20260415_131037/`
  - `runs/soak/20260415_141355/`
- 系统层结论：无 `fault`、无异常复位、无 `stale`，主线稳定性通过

### F103 UART 抗干扰快速修复
- 修复内容：检测到 UART 硬件接收错误后，直接丢弃当前行，避免脏字节进入命令解析链路
- 短时回归：`runs/soak/20260415_f103_uart_fix_180s/`
- 结果：`426/426` 命令通过，`fault=0`，`error_lines=0`

## 2026-04-15 性能与基线
- F411 release bench 基线：`runs/bench/20260331_143830/`
- 当前 bench 仍只承诺 `board-f411-nucleo`

## 2026-04-15 多板回归
- compile-only 回归基线：`runs/regression/20260414_161915/`
- 结论：多板脚本入口可用，`board-f411-nucleo` 与 `board-f103c8-bluepill` 的构建链路已统一到脚本与 `board profile` 模型

## 仍需持续观察
- `F103 UART` 长时抗干扰样本继续积累
- 更长时长 soak 可继续做，但已不作为当前阶段主线阻塞项

## 2026-04-18 阶段 1 双板复验

### 构建与脚本
- `runs/build/20260418_225340_f411-nucleo_debug_app/`
- `runs/build/20260418_225340_f411-nucleo_release_app/`
- `runs/build/20260418_225340_f103c8-bluepill_release_app/`
- `runs/build/20260418_230351_f411-nucleo_release_bench/`
- `runs/regression/20260418_225401/`
- 结果：APP 双板构建、bench 构建、host tests、多板 compile-only 回归全部通过

### F411 APP
- smoke：`runs/smoke/20260418_225446_f411-nucleo/`
- `120s soak`：`runs/soak/20260418_phase1_f411_120s/`
- 结果：`269/269` 命令通过，`fault=0`、`stale=0`、overflow=`0`、`cmd_drop=0`

### F103 APP
- smoke：`runs/smoke/20260418_225519_f103rct6-generic/`
- `120s soak`：`runs/soak/20260418_phase1_f103_120s/`
- 结果：`284/284` 命令通过，`fault=0`、`stale=0`、overflow=`0`、`cmd_drop=0`

### F411 bench
- 当前复验目录：`runs/bench/20260418_230359/`
- 脚本侧结果：多探针 `-Probe` 支持已生效，采集脚本可非交互运行
- 运行侧结果：本轮日志停在 `bench: task_b entered` 后，未观察到 `bench complete`
- 结论：bench 入口与构建链路可用，但当前硬件复验存在残余运行问题，需要后续单独定位

## 2026-04-20 阶段 1 收尾补充

### 自动化复验
- `runs/build/20260420_112714_f411-nucleo_release_app/`
- `runs/build/20260420_113211_f411-nucleo_release_bench/`
- `runs/build/20260420_112714_f103rct6-generic_release_app/`
- `runs/regression/20260420_113629/`
- 结果：`host_tests`、双板 release APP 构建、`F411` release bench 构建、compile-only regression 全部通过

### F411 APP
- smoke：`runs/smoke/20260420_113043_f411-nucleo/`
- `1h soak`：`runs/soak/20260420_113744/`
- 结果：`7969/7969` 命令通过，`fault=0`、`stale=0`、`max_rx_overflow=0`、`max_tx_overflow=0`、`max_cmd_drop=0`

### F411 bench
- 当前复验目录：`runs/bench/20260420_113220/`
- 运行侧结果：按当前 HEAD 重新构建并立即采集后，日志仍停在 `bench: task_b entered` 后，未观察到 `bench complete`
- 结论：`F411 bench` 当前仍是阶段 1 的真实残余阻塞项，不能按“已关闭”处理

### F103 与物理复核
- `F103` 当前 HEAD smoke：`runs/smoke/20260420_130421_f103rct6-generic/` 通过
- `F103` 当前 HEAD `1h soak`：`runs/soak/20260420_130430/` 失败，`commands_failed=497`、`max_rx_overflow=4325`
- 双板 `LED/PWM` 物理输出仍需人工目视 / 示波器复核，当前日志不自动替代人工观察

### 阶段门判断
- `24h soak` 已明确降为非阻塞长稳样本
- 阶段 1 当前不能宣告完全闭环；剩余阻塞项为 `F411 bench` 残余问题、`F103` current-head `1h soak` 失败，以及双板 `LED/PWM` 物理复核

## 2026-04-20 F103 current-head 继续复验

### F103 smoke
- `runs/smoke/20260420_130421_f103rct6-generic/`
- 结果：自动化 smoke 通过，说明 `COM19 + 0483:3748:` 路由下 current-head 默认 APP 可正常启动并响应基本命令

### F103 `1h soak`
- `runs/soak/20260420_130430/`
- 结果：失败
  - `commands_sent=3895`
  - `commands_failed=497`
  - `fault_lines=0`
  - `max_stale=0`
  - `max_rx_overflow=4325`
- 日志形态：
  - 大约 `47min` 后 `rx` 计数停止增长
  - 随后连续命令匹配失败
  - `rxov` 持续增长，说明长时问题更接近 UART/RX 接收路径退化，而不是 host 脚本假失败

## 2026-04-21 F103 soak 回归（轮询调度修正后）

### 代码调整
- `src/app.rs`
  - 修正 `board-f103c8-bluepill` 下 `uart_rx_task`、`app_cmd_task`、`uart_tx_task` 的轮询休眠条件
  - 目标是避免高优先级任务在 backlog 已清空时继续忙轮询，导致 `uart_rx_task` 长时间拿不到 CPU，最终出现 `rxov` 飙升

### 回归结果
- smoke：`runs/smoke/20260421_163652_f103rct6-generic/`
  - 结果：PASS
- `600s soak`：`runs/soak/20260421_163714/`
  - 结果：`1377/1378` 命令通过
  - `fault=0`
  - `max_stale=0`

## 2026-04-23 阶段 2 无控制板 smoke

### 构建
- `runs/build/20260423_225256_f103rct6-generic_release_app/`
- `runs/build/20260423_225740_f411-nucleo_release_app/`
- `host_tests`：7/7 PASS

### F103 烧录
- `runs/flash/20260423_230810_f103rct6-generic/`

### F103 无控制板控制面 smoke
- `runs/smoke/20260423_f103_preboard_clean_231022/session.log`
- 结果：
  - `CNC CLEAR -> OK`
  - `CNC LOAD BEGIN -> OK`
  - `CNC LOAD LINE G0 X1 -> OK`
  - `CNC LOAD END -> OK`
  - `CNC STAT -> CNC state=disconnected machine=unknown loading=0 runtime=offline / CNC lines=1 sender=offline`
  - `CNC START -> ERR sender_offline`
  - `CNC PAUSE -> ERR sender_offline`
  - `CNC RESUME -> ERR sender_offline`
  - `CNC ABORT -> ERR sender_offline`
  - `PING -> PONG`
- `STAT` 也已验证为离线安全输出；其日志较长，连续发送下一条命令时需要留足串口读空时间

### 当前结论
- 阶段 2 已完成“接入真实控制板前”的 host 侧准备：
  - 双 UART 架构不再破坏默认 APP
  - G-code 装载链路可用
  - CNC 命令面可用
  - sender 离线保护可用
- 下一步测试应切换到 `F103 + 真实控制板` 联调，而不是继续扩大无控制板 smoke 覆盖面
  - `max_rx_overflow=0`
  - `max_tx_overflow=0`
  - `max_cmd_drop=0`
  - 残留：出现 `1` 次 `ECHO` 失败，对应日志中 `rxerr=1`、`line_drop=1`

### 当前判断
- 本轮修正已经消除了先前 `1h soak` 样本中最明显的结构性问题：`rx` 计数停滞后 `rxov` 持续增长
- 当前剩余现象更接近偶发 UART 硬件接收错误，而不是此前的任务调度/轮询饥饿问题
- `F103` 的 `1h soak` 仍需基于当前修正重新执行，现阶段不能宣告该阻塞项已关闭

## 2026-04-21 F411 bench current-head 复验恢复

### 复现样本
- 失败复现：`runs/bench/20260421_165947/`
- 现象：日志停在 `bench: task_b entered` 后，采集脚本超时且无指标输出。

### 定位结论
- `context-switch` 样本实际上已经持续推进，并非卡死在调度器首轮切换。
- 真正问题是 bench 固件错误启用了 `AppUart` 路径，导致 `print_percentile_stats()` 等常规 logger 输出进入无人排空的 TX 队列。

### 修正后结果
- 当前 HEAD bench 复验：`runs/bench/20260421_171257/`
- 结果：PASS，已观察到 `bench complete`，并生成完整 `summary.csv` / attribution / scale / timeout CSV。
- 关键样本：
  - `context_switch_a_to_b avg=443cy`
  - `tim2_irq_to_task avg=698cy`
  - `scheduler_o1_check verdict=likely_o1`

### 当前影响
- `F411 bench` 不再是阶段 1 未关闭项。
- 阶段 1 的剩余测试项收敛为：
  - `F103` current-head `1h soak` 重新复验
  - 双板 `LED/PWM` 物理复核

## 2026-04-21 F103 current-head 1h soak 复验

### 执行条件
- 串口：`COM19`
- 探针：`0483:3748:`
- 固件：current-head `release app`
- 入口：`scripts/test/soak_default_app.ps1 -Board f103rct6-generic -Port COM19 -Probe 0483:3748: -DurationSec 3600`

### 结果
- 样本目录：`runs/soak/20260421_174032/`
- 结果：FAIL
  - `commands_sent=2431`
  - `commands_passed=1778`
  - `commands_failed=653`
  - `fault=0`
  - `max_stale=0`
  - `max_rx_overflow=0`
  - `max_tx_overflow=0`
  - `max_cmd_drop=0`

### 形态变化
- 与 `runs/soak/20260420_130430/` 相比，先前最明显的 `rxov` 持续增长已消失。
- 当前失败形态变为：`rxerr/line_drop` 小幅增长后，约在 `health uptime ~= 783171ms` 附近开始持续失去命令响应，随后 host 侧连续超时。
- 日志中未见 `fault:`、未见异常复位，也未见 `ERR ...` 应答洪泛，说明问题更接近长时命令响应链路停摆，而不是之前的 RX overflow 退化。

### 当前结论
- `F103` 当前 HEAD 的 `1h soak` 阻塞项仍未关闭。
- 阶段 1 自动化残余项现收敛为 `F103 1h soak`；`F411 bench` 已在同日复验中关闭。

## 2026-04-21 F103 soak 收敛复验（heartbeat + `rx>cmd` 优先级）

### 代码路径
- `src/app.rs`
  - 为 `rx/cmd/tx/health` 全部注册 heartbeat
  - F103 默认 APP 优先级调整为 `health=1`、`rx=2`、`cmd=3`、`tx=4`
- `src/bsp/f103c8_bluepill.rs`
  - UART 统计新增 `tx_errors` / `tx_recovers`
  - `boot_write_bytes()` 增加 TX 超时后的重配恢复

### 关键样本
- `900s soak` 复验：`runs/soak/20260421_f103_rxprio_900s_rerun/`
  - `2053/2057` 命令通过
  - `fault=0`
  - `max_stale=0`
  - `max_rx_overflow=0`
  - `max_tx_overflow=0`
  - `max_cmd_drop=0`
- `1h soak` 复验：`runs/soak/20260421_f103_rxprio_1h/`
  - `8245/8260` 命令通过
  - `fault=0`
  - `max_stale=0`
  - `max_rx_overflow=0`
  - `max_tx_overflow=0`
  - `max_cmd_drop=0`

### 当前结论
- 旧样本里的系统性退化已经消失：
  - `uart_rx_task` 不再在中后段失活
  - `stale=0`
  - `rxov/txov/cmd_drop` 不再劣化
- 现阶段剩余问题已缩小为：
  - F103 串口长稳下的低频命令失配
  - 表现为少量 `PING/ECHO/LED/PWM` 未匹配，但不伴随任务停摆

## 2026-04-22 双板 LED/PWM 人工物理复核

### 复核范围
- `f411-nucleo`
  - `LED`: `PA5`
  - `PWM`: `TIM1 CH1 / PA8`
- `f103rct6-generic`
  - `LED`: `PC13`
  - `PWM`: `TIM1 CH1 / PA8`

### 人工结果
- 双板均已按 `LED ON/OFF/TOGGLE` 进行人工确认，LED 状态与命令一致。
- 双板均已按 `PWM 0/50/100` 进行人工确认，PWM 波形和占空比变化与命令一致。

### 当前影响
- 双板 `LED/PWM` 物理复核已关闭，不再属于阶段 1 残余项。
- 阶段 1 当前仅剩 `F103 1h soak` 的低频命令失配需要继续收敛。

## 2026-04-22 F103 line_drop 显式 NAK 与 soak 重试闭环

### 代码路径
- `src/app.rs`
  - 在 `uart_rx_task` 中，当 `rx_errors` 增长或 `LineAssemblerEvent::Dropped` 发生时，显式输出 `ERR line_drop`
- `scripts/test/soak_default_app.ps1`
  - 为每条命令新增受控重试
  - 将 `ERR line_drop` 与同轮超时视为可恢复错误
  - 汇总 `command_retries`

### 复验结果
- `900s soak`：`runs/soak/20260422_f103_retry_900s/`
  - `2112/2112` 命令通过
  - `commands_failed=0`
  - `command_retries=0`
  - `fault=0`、`stale=0`、`overflow=0`
- `1h soak`：`runs/soak/20260422_f103_retry_1h/`
  - `8392/8392` 命令通过
  - `commands_failed=0`
  - `command_retries=7`
  - `error_lines=6`
  - `fault=0`、`stale=0`、`overflow=0`

### 当前结论
- `F103 1h soak` 的阶段 1 阻塞项已关闭。
- 当前剩余现象不再是命令失败，而是低频物理链路受损行被显式报告为 `ERR line_drop`，并由上位机侧重试恢复。
- 阶段 1 已无自动化阻塞项，后续可继续把 `24h soak` 和链路误码概率降低作为非阻塞优化项。

## 2026-04-22 阶段 1 正式收尾确认

### 结论
- 阶段 1 阻塞项已全部关闭。
- 当前双板基线、正式脚本入口、发布文档和阶段 2 输入边界已满足退出条件。

### 当前保留项
- `24h soak`：非阻塞长稳样本积累
- F103 串口物理链路误码概率继续压低：非阻塞优化项

### 阶段判断
- 阶段 1 可以正式关闭。
- 项目可进入阶段 2 的控制样板开发。

## 2026-04-23 阶段 2 基础实现构建与宿主验证

### 构建结果
- `F411 release app`：`runs/build/20260423_184228_f411-nucleo_release_app/`
- `F103 release app`：`runs/build/20260423_184249_f103rct6-generic_release_app/`
- `F411 debug app`：`runs/build/20260423_184317_f411-nucleo_debug_app/`

### 宿主测试
- `scripts/test/run_host_tests.ps1`
  - `7/7 PASS`
  - 新覆盖内容包括：
    - `CNC ...` 命令解析
    - G-code 预处理的注释剥离、转大写和长度限制

### 当前结论
- 阶段 2 第一批代码已经达到“可编译 + 可宿主测试”的状态。
- 双板 release app 已重新通过构建，说明 `CncUart` role 与 sender 基础模块未破坏阶段 1 的默认 APP 底座。
- 当前尚未完成真实控制板闭环，阶段 2 仍需继续做：
  - `F200Test.nc` 上传
  - `CNC START/PAUSE/RESUME/ABORT/STAT` 实板联调
  - 真实 GRBL 控制板响应验证

## 2026-04-23 F103 Phase 2 串口 smoke

### 测试前提
- 板卡：`f103rct6-generic`
- 探针：`0483:3748:`
- Host 串口：`COM14`
- 当前未连接真实雕刻机控制板，仅验证 Phase 2 基础命令面与 sender bring-up

### 构建与烧录
- 构建：`runs/build/20260423_212002_f103rct6-generic_release_app/`
- 烧录：`runs/flash/20260423_212018_f103rct6-generic/`

### 已通过的命令面 smoke
- `PING -> PONG`
- `CNC CLEAR -> OK`
- `CNC LOAD BEGIN -> OK`
- `CNC LOAD LINE G0 X1 -> OK`
- `CNC LOAD END -> OK`
- `CNC START -> OK`

### 当前结论
- F103 上的 Phase 2 基础命令面已经打通，说明：
  - 默认 APP 任务已恢复正常启动
  - `CncUart` role 不再阻塞系统 bring-up
  - sender 控制面最小闭环已能接受 host 命令
- 当前仍未关闭的问题：
  - `CNC STAT` 在 F103 上仍有部分字段输出异常
  - 真实控制板联调尚未开始，因此 `START` 仅验证 host->sender 路径，不代表 GRBL 闭环已通过

## 2026-05-09 Phase 2A CNC bridge 前置测试

### 环境
- F103：`COM20`，`19200 8N1`
- GRBL 雕刻机：`COM16`，`115200 8N1`
- ST-LINK：`0483:3748:`
- F411：本轮不参与

### 已通过
- 宿主测试：`scripts/test/run_host_tests.ps1`
  - `7/7 PASS`
- F103 release app 构建：
  - `runs/build/20260509_143451_f103rct6-generic_release_app/`
- F103 烧录：
  - `runs/flash/20260509_143525_f103rct6-generic/`
- 多板编译回归：
  - `runs/regression/20260509_144142/`
  - `pass=3 fail=0 skip=2`
- GRBL 只读探测：
  - `?`
  - `$I`
  - `$G`
- Fake GRBL bridge：
  - 观察到 `CNCOUT RT ... 18`
  - 观察到 `CNCOUT LINE ... $I`
  - fake `CNCRX` 注入可被 F103 接收并返回 `OK`

### 发现的问题
- GRBL 使用 `\r\n` 会额外返回一个 `ok`；bridge 发往 GRBL 必须只用 `\r`。
- F103 启用 sender task 后，当前 `20K` 保守 RAM 链接配置余量不足，`CNC STAT` 出现异常字段。

### 当前结论
- 外部硬件链路已经具备 Phase 2A 前置条件。
- bridge transport 初版可以产生 `CNCOUT` 并接收 `CNC RX`。
- 真实 GRBL bridge 的 `CNC START` 暂停，需先修复 F103 RAM / board profile 问题。

## 2026-05-09 F103RCT6 profile 修复后复验

### 修复后验证
- F103RCT6 release app 构建：
  - `runs/build/20260509_152754_f103rct6-generic_release_app/`
- F103RCT6 烧录：
  - `runs/flash/20260509_152758_f103rct6-generic/`
- F103 `PING`：
  - `PONG`
- F103 初始 `CNC STAT`：
  - `state=disconnected`
  - `machine=unknown`
  - `sent=0`
  - `acked=0`
  - `errors=0`
- Fake GRBL bridge 后 `CNC STAT`：
  - `state=completed`
  - `machine=idle`
  - `sent=1`
  - `acked=1`
  - `errors=0`
- GRBL 只读探测：
  - `?`
  - `$I`
  - `$G`
- 多板编译回归：
  - `runs/regression/20260509_152911/`
  - `pass=3 fail=0 skip=2`

### 当前结论
- `f103rct6-generic` 的 RAM profile 与 sender 状态异常问题已关闭。
- `f103c8-bluepill` 继续作为低资源默认 APP profile 保留，不作为完整 CNC sender runtime 目标。
- 下一步可以进入真实 GRBL bridge 的只读/软复位安全闭环；运动、解锁和回零仍需人工确认。

## 2026-05-09 文档同步后最小回归
- 宿主测试：`scripts/test/run_host_tests.ps1`，`7/7 PASS`。
- F103RCT6 release app 构建：`runs/build/20260509_154151_f103rct6-generic_release_app/`。
- 多板 compile-only 回归：`runs/regression/20260509_154202/`，`pass=3 fail=0 skip=2`。

## 2026-05-09 Phase 2A bridge 节流复验
- F103RCT6 release app 构建：`runs/build/20260509_155729_f103rct6-generic_release_app/`。
- F103RCT6 烧录：`runs/flash/20260509_155736_f103rct6-generic/`。
- Fake GRBL bridge：默认节流参数下完成 `$I` job，最终 `CNC STAT` 为 `state=completed`、`machine=idle`、`sent=1`、`acked=1`、`errors=0`。
- GRBL 只读探测：`COM16` 返回 `<Alarm|...>`、`[VER:1.1f.20170801:]`、`[GC:G0 ...]` 和 `ok`。
- 宿主测试：`scripts/test/run_host_tests.ps1`，`7/7 PASS`。
- 当前仍未执行 `$X`、`$H`、运动命令或主轴命令。

## 2026-05-09 真实 GRBL 无运动控制复验
- 执行链路：F103RCT6 `COM20` -> PC bridge -> GRBL `COM16`。
- 执行 job：`$X`、`G4 P0.1`。
- 安全参数：使用 `-AllowReset` / `-AllowUnlock`，未使用 `-AllowMotion`。
- GRBL 返回：`[MSG:Caution: Unlocked]`、两次 `ok`，随后只读状态为 `Idle`。
- F103 `CNC STAT`：`state=completed`、`machine=idle`、`sent=2`、`acked=2`、`errors=0`。
- 本轮未执行任何轴运动或主轴命令。

## 2026-05-09 F200Test.nc fake bridge 复验
- 文件：`F200Test.nc`。
- 静态分析：9 条有效命令，其中包含 `G0/G1` 运动命令和 `M03/M05` 主轴命令，不直接用于真实雕刻机首测。
- Fake GRBL 测试命令使用 `-AutoJobFile F200Test.nc -AllowMotion`，仅在 fake bridge 下允许风险命令通过安全门。
- 首轮较快上传节奏出现 `ERR line_drop`，F103 只装载 7 行。
- 调整节流后复验通过：`CNC lines=9 sent=9 acked=9 errors=0`。
- 本轮未将 `F200Test.nc` 发送给真实雕刻机。

## 2026-05-09 F200Test.nc 真实 GRBL Check Mode 复验
- Fake GRBL：`F200Test.nc` 9 条有效 G-code 已完成闭环，F103 `CNC STAT` 为 `state=completed`、`lines=9`、`sent=9`、`acked=9`、`errors=0`。
- 真实 GRBL：通过 `$C` 进入 `Check` 状态后，使用 `CNC START NORESET` 执行 `F200Test.nc` 解析/发送验证。
- 真实 GRBL check mode 结果：9 条 G-code 全部返回 `ok`，F103 `CNC STAT` 为 `state=completed`、`lines=9`、`sent=9`、`acked=9`、`errors=0`。
- 退出 check mode 后直接查询 GRBL，状态为 `<Idle|MPos:0.000,0.000,0.000|FS:0,0|WCO:0.000,0.000,0.000>`。
- 本轮没有执行真实轴运动或主轴启动；`F200Test.nc` 仍禁止直接用于真实运动首测。
- 同轮宿主测试复验：`scripts/test/run_host_tests.ps1`，`7/7 PASS`。

## 2026-05-09 MINIMAL_MOTION_TEST.nc Check Mode 复验
- 文件：`MINIMAL_MOTION_TEST.nc`。
- 设计：无主轴、无 Z 轴、相对模式、X 轴 `+1mm` / `-1mm`、`F50`。
- 真实 GRBL check mode：`$C` 后进入 `<Check|...>`，12 条有效 G-code 全部返回 `ok`。
- F103 `CNC STAT`：`state=completed`、`lines=12`、`sent=12`、`acked=12`、`errors=0`。
- 退出 check mode 后直接查询 GRBL：`<Idle|MPos:0.000,0.000,0.000|FS:0,0|WCO:0.000,0.000,0.000>`。
- 本轮未执行真实轴运动；该文件可作为下一步人工确认后的首个真实运动候选。
- 备注：check mode 运行中在 job 完成后的状态轮询阶段观察到一次 F103 `ERR line_drop`，但 12 条 job 行已全部 ACK，最终 sender `errors=0`，不影响本次文件解析结论。

## 2026-05-09 Phase 2A 最小真实运动复验
- 使用 `MINIMAL_MOTION_TEST.nc` 完成真实 GRBL 最小运动验证。
- 执行前 GRBL 状态为 `Idle`，modal 为 `G0 G54 G17 G21 G90 G94 M5 M9 T0 F0 S0`。
- 执行路径：F103RCT6 `COM20` -> PC bridge -> GRBL `COM16`。
- GRBL 报告 X 轴 `+1mm/-1mm` 低速往返，过程中出现 `Run` 状态，最终回到 `Idle` / `MPos:0.000,0.000,0.000`。
- F103 `CNC STAT`：`state=completed`、`lines=12`、`sent=12`、`acked=12`、`errors=0`。
- 上传 `M2` 时出现一次 `ERR line_drop`，host 命令级重试后成功，最终不影响 sender 结果。
- 本轮未启动主轴，未移动 Z 轴。后续进入 `hold/resume/abort`、回零、主轴控制和复杂 G-code 前仍需单独安全确认。

## 2026-05-09 HOLD_RESUME_TEST.nc Check Mode 复验
- 文件：`HOLD_RESUME_TEST.nc`。
- 设计：无主轴、无 Z 轴、相对模式、X 轴 `+10mm/-10mm`、`F60`，用于后续 feed hold / cycle start 测试。
- 真实 GRBL check mode：`$C` 后进入 `<Check|...>`，12 条有效 G-code 全部返回 `ok`。
- F103 `CNC STAT`：`state=completed`、`lines=12`、`sent=12`、`acked=12`、`errors=0`。
- 退出 check mode 后直接查询 GRBL：`<Idle|MPos:0.000,0.000,0.000|FS:0,0|WCO:0.000,0.000,0.000>`。
- 上传 `G90` 时出现一次 `ERR line_drop`，host 命令级重试后成功，不影响最终 sender 结果。
- 本轮未执行真实 hold/resume 运动；后续执行前需要人工确认 X 轴 10mm 往返空间和观察条件。
- 脚本定时命令 smoke：Fake GRBL 下 `-TimedF103Commands '1000:CNC STAT'` 可正常注入并返回 F103 `CNC STAT`。

## 2026-05-09 Phase 2A Hold/Resume 真实复验
- 使用 `HOLD_RESUME_TEST.nc` 完成真实 GRBL feed hold / cycle start 功能复验。
- 执行前 GRBL 状态为 `Idle`，modal 为 `G1 G54 G17 G21 G90 G94 M5 M9 T0 F60 S0`。
- 注入命令：`2500:CNC PAUSE`、`6000:CNC RESUME`。
- GRBL 观测到 `Hold:1`、`Hold:0`，随后恢复 `Run`，最终回到 `Idle` / `MPos:0.000,0.000,0.000`。
- F103 `CNC STAT`：`state=completed`、`lines=12`、`sent=12`、`acked=12`、`errors=0`。
- 本轮未启动主轴，未移动 Z 轴。
- 发现：F103 实际输出 `!` / `~` 相对 host 定时注入存在明显延迟；测试期间出现 `rxerr=4`、`line_drop=4` 和 `stack_warn=1`。当前判定为功能通过、实时性和高流量可靠性待优化。

## 2026-05-12 F407VET6 C63A bring-up 验证
- 探针识别：`probe-rs list` 识别到 `Fire CMSIS-DAP -- c251:f001:FS-00000000`。
- SWD 验证：`probe-rs info --chip STM32F407VETx --protocol swd --speed 100` 成功读取 Cortex-M4 CoreSight 信息。
- F407 release app 构建：`runs/build/20260512_191306_f407vet6-c63a_release_app/`，PASS。
- F407 烧录：`runs/flash/20260512_191328_f407vet6-c63a/`，PASS。
- F407 串口 smoke：`runs/smoke/20260512_191901_f407vet6-c63a/`，`PING/ECHO/LED/PWM/STAT` 命令层 PASS。
- 手动串口复核：
  - `PING` 返回 `PONG`
  - `STAT` 返回 `stack_warn=0`、`txov=0`、`rxerr=0`
  - `LED TOGGLE` 返回 `OK`
  - `PWM 50` 返回 `OK`
- 回归构建：
  - F411 release app：`runs/build/20260512_191628_f411-nucleo_release_app/`，PASS
  - F411 release bench：`runs/build/20260512_191756_f411-nucleo_release_bench/`，PASS
  - F103RCT6 release app：`runs/build/20260512_191628_f103rct6-generic_release_app/`，PASS
  - F103C8 release app：`runs/build/20260512_191705_f103c8-bluepill_release_app/`，PASS
- 当前限制：F407 只完成默认 APP bring-up；LED/PWM 仍需人工物理观察或逻辑分析仪复核，bench/CNC 直连未纳入本轮验收。
- 多板 compile-only 回归：`runs/regression/20260512_192552/`，`pass=4 fail=0 skip=2`，默认矩阵已覆盖 F411 debug/release、F407 release、F103C8 release。
- F407 unsafe-op warning cleanup 后重新构建/烧录/smoke：`runs/build/20260512_193014_f407vet6-c63a_release_app/`、`runs/flash/20260512_193046_f407vet6-c63a/`、`runs/smoke/20260512_193147_f407vet6-c63a/`，PASS。

## 2026-05-12 非 CNC 验证复跑
- 当前在线环境：`COM21`，`Fire CMSIS-DAP -- c251:f001:FS-00000000`，未检测到 CNC 可用串口链路。
- Host tests：`scripts/test/run_host_tests.ps1`，`7/7 PASS`。
- 多板 compile-only 回归：`runs/regression/20260512_195002/`，`pass=4 fail=0 skip=2`。
- F407 烧录：`runs/flash/20260512_195052_f407vet6-c63a/`，PASS。
- F407 默认 APP smoke：`runs/smoke/20260512_195153_f407vet6-c63a/`，`PING/ECHO/LED/PWM/STAT` 全部 PASS。
- F407 `STAT` 手动复核：`stack_warn=0`、`rxov=0`、`txov=0`、`rxerr=0`、`txerr=0`、`line_drop=0`、`cmd_drop=0`。
- CNC 真实设备验证本轮未执行，仍保持为后续有设备时的专项测试。

## 2026-05-12 F407 串口无输出复核
- 用户复现：`run_app_smoke.ps1 -Board f407vet6-c63a -Port COM21 ... -RequireBootBanner` 未观察到 boot banner；`serial_io_test.ps1` 也未收到 `PING/STAT` 响应。
- 重新构建并烧录 F407 `uart-probe` 镜像：`runs/build/20260512_210902_f407vet6-c63a_release_uart-probe/`、`runs/flash/20260512_210916_f407vet6-c63a/`，烧录 PASS。
- SWD 直接读取 Flash 向量表确认镜像已写入：`0x08000000 = 20020000 08000189 ...`。
- SWD 读取运行态外设寄存器确认固件已执行：
  - `RCC_AHB1ENR = 0x00100017`
  - `GPIOE_MODER = 0x00000004`
  - `USART1_CR1 = 0x0000200c`
  - `USART1_BRR = 0x0000008b`
  - `GPIOE_ODR` 多次采样出现 `0x0/0x2` 变化，说明 `PE1` heartbeat 已运行。
- 结论：当前不是“未正确烧录”的问题；更可能是 `COM21` 对应的 USB-UART 与固件输出 UART 引脚不一致、板载串口路径未连通，或外部接线/跳线问题。
- 后续将 F407 `uart-probe` 更新为同时闪烁 `PE0/PE1/PE5/PE6` 并继续向 `USART1/UART4/USART3` 广播输出；重新构建/烧录为 `runs/build/20260512_213231_f407vet6-c63a_release_uart-probe/`、`runs/flash/20260512_213253_f407vet6-c63a/`。
- `COM21` 继续无串口字节输出；等待人工确认板上任一 LED 是否按慢速节奏闪烁，以及尝试上方 Type-C `UART4` 通信口。

## 2026-05-12 F407 UART4 默认 APP 复验
- 用户切换到 C63A 上方 Type-C 通信口后，`COM21` 收到 `uart probe heartbeat`，确认运行时串口路径为 `UART4`。
- 将 F407 默认 APP 串口切换到 `UART4 PC10/PC11` 后重新构建：`runs/build/20260512_231706_f407vet6-c63a_release_app/`，PASS。
- 重新烧录：`runs/flash/20260512_231734_f407vet6-c63a/`，PASS。
- 默认 APP smoke：`runs/smoke/20260512_231850_f407vet6-c63a/`，`PING/ECHO/LED/PWM/STAT` 命令层 PASS。
- 当前结论：F407 C63A 的默认 APP 通信口应使用上方 Type-C / `UART4 PC10/PC11`，不是下方 Type-C / `USART1 PA9/PA10`。

## 2026-05-12 F407 LED/PWM 资源修正复验
- 依据 C63A 资源表，修正 LED/PWM 映射后重新构建：`runs/build/20260512_234659_f407vet6-c63a_release_app/`，PASS。
- 重新烧录：`runs/flash/20260512_234726_f407vet6-c63a/`，PASS。
- 默认 APP smoke：`runs/smoke/20260512_234847_f407vet6-c63a/`，`PING/ECHO/LED/PWM/STAT` 命令层 PASS。
- 手动命令层复核：
  - `LED TOGGLE` 返回 `OK`
  - `PWM 50` 返回 `OK`
- 当前仍需人工用 LED 目视/逻辑分析仪确认物理层：`PD5` LED 是否响应，`PD12..PD15` 是否输出约 50 Hz PWM。

## 2026-05-14 F407 LED/PWM 人工物理复核
- 用户完成 F407 C63A 板级物理验证。
- 结果：
  - `PD5` LED 行为与 `LED ON/OFF/TOGGLE` 命令一致
  - `TIM4 CH1..CH4 / PD12..PD15` PWM 输出经逻辑分析仪验证通过
- F407 默认 APP 当前验收状态更新为：build / flash / UART4 smoke / LED-PWM physical PASS。

## 2026-05-14 F407 默认 APP 1h soak
- 按用户要求跳过当前不可完成的多板回归，单独执行 F407 默认 APP soak。
- 命令：`scripts/test/soak_default_app.ps1 -Board f407vet6-c63a -Port COM21 -Probe c251:f001:FS-00000000 -NoFlash -DurationSec 3600`
- 结果目录：`runs/soak/20260514_155039/`
- 结果：
  - `boot_seen=true`
  - `task_banner_seen=true`
  - `commands_sent=7748`
  - `commands_passed=7748`
  - `commands_failed=0`
  - `command_retries=39`
  - `fault_lines=0`
  - `max_stale=0`
  - `max_rx_overflow=0`
  - `max_tx_overflow=0`
  - `max_cmd_drop=0`
- 最后一条 `STAT`：`stack_warn=0`、`rxov=0`、`txov=0`、`rxerr=40`、`txerr=0`、`line_drop=0`、`cmd_drop=0`。
- 结论：F407 C63A 默认 APP `1h soak` 通过；存在少量可恢复串口扰动与重试，不构成本轮长稳失败。

## 2026-05-21 C63A + CNC 只读桥接验证
- 环境识别：C63A/CortexOS 为 COM21，CNC/GRBL 为 COM23，调试器为 Fire CMSIS-DAP c251:f001:FS-00000000。
- C63A 启动与命令验证：oot ok (F407)，PING -> PONG。
- GRBL 只读探测通过：$I 返回 Grbl 1.1f.20170801，$G 返回当前 modal state。
- 使用通用 Controller 参数完成经 C63A 转发的只读 job：$I、$G 均由 C63A 输出为 CNCOUT LINE 并获得 GRBL ok。
- 测试未发送 $X、$H、G0/G1、主轴或真实运动命令；CNC 保持 Alarm 状态。

## 2026-05-21 C63A + CNC check mode 前置阻断
- 尝试通过 C63A bridge 对 MINIMAL_MOTION_TEST.nc 执行 GRBL check mode 验证。
- 测试未发送 $X、$H 或真实运动命令；只尝试 $C 进入 check mode。
- GRBL 返回 error:8，随后状态仍为 <Alarm|...>，脚本按安全规则拒绝继续发送 auto job。
- 结论：当前阻断点在 CNC/GRBL 处于 Alarm/locked 状态，不是 C63A 串口或 bridge 基础链路问题。

## 2026-05-21 C63A + CNC check mode 文件验证通过
- 用户确认允许执行 $X 后，向 GRBL 发送 $X 解锁；第二次解锁返回 [MSG:Caution: Unlocked] 与 ok，状态进入 <Idle|...>。
- 通过 scripts/test/cnc_bridge.ps1 的通用 Controller 参数，在 GRBL check mode 中经 C63A bridge 发送 MINIMAL_MOTION_TEST.nc。
- GRBL 成功进入 check mode：[MSG:Enabled]，状态 <Check|...>。
- C63A sender 输出并转发 12 条 job 行，GRBL 均返回 ok；M2 后收到 [MSG:Pgm End]。
- C63A 最终统计：lines=12 sent=12 acked=12 errors=0。
- 测试结束后发送 $C 退出 check mode，并通过只读探测确认 GRBL 状态为 <Idle|...>。
- 本轮未执行真实运动；所有 G-code 均在 GRBL check mode 下验证。

## 2026-05-21 C63A + CNC 最小真实运动验证通过
- 用户明确授权真实运动测试后，先只读确认 GRBL 状态为 <Idle|...>。
- 通过 C63A bridge 执行 MINIMAL_MOTION_TEST.nc，不启用 check mode。
- 文件内容为 X 轴相对 +1mm/-1mm，低速 F50，无 Z 轴运动，无主轴启动。
- 运行中观察到 GRBL 状态：<Run|MPos:...>，X 轴到达 1.000 后回到  .000。
- C63A sender 最终统计：state=completed machine=idle lines=12 sent=12 acked=12 errors=0。
- 最终只读确认：GRBL 状态 <Idle|MPos:0.000,0.000,0.000|FS:0,0>，modal state 为 G1 G54 G17 G21 G90 G94 M5 M9 T0 F50 S0。
- 过程中出现一次 C63A xerr=1 与一次 ERR cnc 日志，但 job 完成且 sender 错误计数为  ；后续应归入 bridge 高流量/状态轮询噪声观察项。

## 2026-05-21 C63A + CNC 最小真实运动重复复验通过
- 构建：uns/build/20260521_122834_f407vet6-c63a_release_app/。
- 烧录：uns/flash/20260521_122854_f407vet6-c63a/。
- 修复前问题：真实运动完成后 post-end 状态轮询阶段偶发 ERR unknown / xerr。
- 修复后验证：
  - check mode 执行 MINIMAL_MOTION_TEST.nc 通过，最终 xerr=0、sender errors=0。
  - 最小真实运动连续 2 轮通过，均为 X 轴 +1mm/-1mm、F50、无 Z 轴、无主轴。
  - 两轮最终 C63A CNC STAT 均为 state=completed machine=idle lines=12 sent=12 acked=12 errors=0。
  - 两轮 health 均保持 xov=0 txov=0 rxerr=0 line_drop=0 cmd_drop=0。
  - 最终 GRBL 只读确认 <Idle|MPos:0.000,0.000,0.000|FS:0,0>。
- 当前结论：C63A bridge 已可稳定完成最小真实运动重复复验；更大文件和更长 job 仍需分级验证。

## 2026-05-21 C63A + CNC Hold/Resume 真实运动复验通过
- 构建：`runs/build/20260521_124412_f407vet6-c63a_release_app/`。
- 烧录：`runs/flash/20260521_124431_f407vet6-c63a/`。
- 前置确认：GRBL 初始状态为 `<Idle|MPos:0.000,0.000,0.000|FS:0,0>`。
- 执行：通过 C63A bridge 发送 `HOLD_RESUME_TEST.nc`，文件为 X 轴 `+10mm/-10mm`、`F60`、无 Z 轴、无主轴。
- 定时控制：约 `3.5s` 注入 `CNC PAUSE`，约 `8s` 注入 `CNC RESUME`。
- 观察结果：GRBL 从 `Run` 进入 `Hold:0`，随后通过 `~` 恢复为 `Run`，最终回到 `Idle`。
- CortexOS sender 最终统计：`state=completed machine=idle lines=12 sent=12 acked=12 inflight=0 errors=0`。
- 最终 GRBL 只读确认：`<Idle|MPos:0.000,0.000,0.000|FS:0,0>`。
- 观察项：运行中 C63A health 出现 `rxerr=5`，但 `rxov/txov/line_drop/cmd_drop` 均为 `0`，sender `errors=0`，未影响本轮 job 完成。后续长文件或高频控制前仍需继续观察串口噪声/误码来源。

## 2026-05-21 C63A + CNC F200Test check mode 与 Hold/Resume 回归
- `F200Test.nc` 通过 GRBL check mode 执行，未产生真实运动。
- 文件经 C63A bridge 发送 9 行，包含 `G0/G1`、`Z`、`M03/M05` 等命令，GRBL 全部返回 `ok`。
- 修复后 C63A 最终统计：`state=completed lines=9 sent=9 acked=9 inflight=0 errors=0`。
- check mode 退出后只读确认 GRBL 为 `<Idle|MPos:0.000,0.000,0.000|FS:0,0>`。
- 随后重新执行 `HOLD_RESUME_TEST.nc` 真实运动回归：X 轴 `+10mm/-10mm`、`F60`、无 Z 轴、无主轴；`CNC PAUSE` 与 `CNC RESUME` 均生效。
- 真实运动最终结果：`state=completed machine=idle lines=12 sent=12 acked=12 inflight=0 errors=0`，health 中 `rxerr=0 rxov=0 txov=0 line_drop=0 cmd_drop=0`。
- 最终 GRBL 只读确认：`<Idle|MPos:0.000,0.000,0.000|FS:0,0>`。

## 2026-05-21 C63A F200Test check mode 最终状态复验
- 脚本在退出 check mode 后同步最终 GRBL `Idle` 状态给 C63A。
- 复验结果：`state=completed machine=idle lines=9 sent=9 acked=9 inflight=0 errors=0`。
- 该测试未产生真实运动，作为含 `G0/G1/Z/M03/M05` 文件的解析与发送闭环验证。

## 2026-05-21 C63A bridge 79/120 行 check mode 压力验证
- `CHECKMODE_STRESS_80.nc`：79 行，GRBL check mode，通过；最终 `state=completed machine=idle lines=79 sent=79 acked=79 inflight=0 errors=0`，health 中 `rxerr=0 rxov=0 txov=0 line_drop=0 cmd_drop=0`。
- `CHECKMODE_STRESS_120.nc`：120 行，GRBL check mode，通过；日志目录 `runs/cnc_bridge/20260521_131019/checkmode_stress_120.log`。
- 120 行结果：`state=completed machine=idle lines=120 sent=120 acked=120 inflight=0 errors=0`。
- 120 行健康状态：`rxerr=3 rxov=0 txov=0 line_drop=0 cmd_drop=0`；上传阶段出现 1 次 `ERR unknown`，脚本按 LOAD 阶段可恢复错误重试后成功。
- 最终 GRBL 只读确认：`<Idle|MPos:0.000,0.000,0.000|FS:0,0>`。
- 结论：C63A bridge 可完成接近当前 job 行数上限的 check mode 文件验证；仍需把 AppUart 偶发 `rxerr` 作为后续稳定性优化项。

## 2026-05-21 C63A 40 行安全真实运动压力验证通过
- 新增并执行 `SAFE_REAL_STRESS_40.nc`。
- 测试文件：40 行，XY 小范围相对运动，单步 `0.5mm`，`F60`，无 Z 轴，无主轴，路径每轮回到局部原点。
- 首次运行发现：物理运动完成后，因 bridge 抑制 `[MSG:Pgm End]` 且丢弃 post-end `?`，Controller 最终状态停留在 `state=streaming machine=run`。
- 修复：bridge 在最终 `CNC STAT` 前主动查询 GRBL `?` 并回灌 `<Idle|...>`。
- 复验日志：`runs/cnc_bridge/20260521_132221/safe_real_stress_40.log`。
- 复验结果：`state=completed machine=idle lines=40 sent=40 acked=40 inflight=0 errors=0`。
- health：`rxerr=5 rxov=0 txov=0 line_drop=0 cmd_drop=0`。
- 最终 GRBL 只读确认：`<Idle|MPos:0.000,0.000,0.000|FS:0,0>`。
- 阶段 2 压力测试收尾结论：120 行 check mode 与 40 行安全真实运动均通过；后续不建议直接执行真实加工文件，应先补 `abort`、回零、主轴和传输确认机制。

## 2026-10-21 超时调度 QEMU 验证
- 基准提交：`af69b2bba1dd4aeed5a267cccc6c299ca7c24993`；直接复用生产调度源码与切换汇编，未修改调度策略。
- 环境：Windows Rust 1.92.0，WSL Ubuntu-24.04 QEMU 8.2.2，`netduinoplus2`。
- debug 当前行为样本：`runs/qemu-scheduler/20261021-210738-characterize-c10dd5/`，10 个确定性场景及 1 个真实异常切换闭环通过，退出 0。
- debug 契约样本：`runs/qemu-scheduler/20261021-210855-contract-a59d42/`，4 个契约场景失败，其余 7 项通过，退出 1；不是运行环境失败，也不计为契约通过。
- release 当前行为样本：`runs/qemu-scheduler/20261021-210921-characterize-5f497d/`，10 个确定性场景及 1 个真实闭环通过，退出 0；同样报告 4 个契约差异。
- 宿主回归：`runs/host-tests-20261021.log`，原有 8 项测试通过，构建产物另存 `runs/host-tests-20261021/`。
- Idle 切出后仍可保留 Running 标记，已据源码与模拟样本将其从普通任务状态不变量检查中单独处理；未修改其实现。
- 详细范围和局限见 `docs/dev/QEMU_SCHEDULER_VALIDATION.md`。未进行实体板卡或 CNC 操作。

## 2026-10-22 到期调度修补复验
- 工作区在参照提交 `af69b2bba1dd4aeed5a267cccc6c299ca7c24993` 上修改到期调度决策；精确源码 SHA256 见 QEMU 样本 `result.json`，未提交代码。
- debug 契约：`runs/qemu-scheduler/20261022-140945-contract-097c90/`，13 个确定性场景及 1 个真实闭环通过，契约差异 0，退出 0。
- release 契约：`runs/qemu-scheduler/20261022-141133-contract-02c12f/`，同样全部通过，契约差异 0，退出 0。
- debug 当前行为：`runs/qemu-scheduler/20261022-141144-characterize-93d658/`，新基线全部通过，退出 0。
- 原始四个失败场景转绿；同级到期后继续推进 tick 的检查确认，当前时间片完成后仍正常轮转。
- 新增低优先级阻塞超时、保留已有 PendSV 请求、当前任务阻塞时的 tick 切换检查，均通过。真实任务闭环仍为两次睡眠恢复、四次上下文切换。
- 宿主 8 项回归通过，日志 `runs/host-tests-20261022.log`。
- 多板 release APP 编译：`runs/regression/20261022_140817/`，F411/F407/F303/F103C8/F103RCT6 共 5 PASS，0 FAIL，2 SKIP（F103 debug 与实体 smoke）。
- F411 release Bench 编译通过：`runs/build/20261022_140956_f411-nucleo_release_bench/`；未实机运行 Bench。
- 原始失败样本不删除、不改写。此次结果不覆盖实体硬件、FPU、完整同步语义或全部交错。

## 2026-10-23 原生 MPU 执行闭环与兼容复验
- MPU debug/release 各 7 组通过：`runs/qemu-mpu/20261023-170023-e86ddd/`、`runs/qemu-mpu/20261023-170517-a1e518/`；实际模拟 MPU，不以软件权限替代。
- 宿主 16 项通过：`runs/host-tests/20261023-164147-cc54e3/`；兼容调度 13 确定性 + 1 真实闭环 debug/release 均通过，样本 `20261023-164202-contract-07a6be` 与 `20261023-164740-contract-a00f8c`。
- 多板编译 `runs/regression/20261023_165516/`：五板 release APP 加 F411 release Bench，6 PASS、0 FAIL、2 SKIP；未复验正常 APP 实机或 Bench 性能。
- 用户确认 F411、COM6 和运动设备断开后执行专用固件烧录/校验/串口验收。实机 core 与六组越权故障均通过，每组观察停机至少 10 秒；汇总 `runs/mpu-hil-suite/20261023-170807/`，逐用例目录与 CFSR/MMFAR 见 [报告](docs/dev/MPU_NATIVE_VALIDATION.md)。
- 保留初次探针连接失败和 `$PID` 脚本变量冲突失败，未将它们改写为 PASS。省略预先调频后完成连接；未升级探针固件、未整片擦除或解除保护。
- 故障矩阵结束后恢复 core 专用固件，最终样本 `runs/mpu-hil/20261023-171051-core-4d3a19/`。它输出 `MPU_PROBE_RESULT 0` 后停机，不是正常 APP。
- 已有五任务保护 APP、复制通信、完整授权服务、截止竞争和正常看门狗等仍未完成，整体计划不标记完成。详细边界见架构基线与验证报告。

## 2026-10-23 静态对象与信号授权回归
- 宿主 28 项通过：`runs/host-tests/20261023-180338-df5c59/`；其中静态授权 10 项，新增完整命令/LOAD 容量契约 2 项。
- MPU QEMU debug/release 各七组通过：`runs/qemu-mpu/20261023-175314-2b661c/`、`runs/qemu-mpu/20261023-175844-557275/`；core 增加安装/句柄伪造/操作方向/多信号及错误请求不消费令牌的检查，保留浮点与等待闭环。
- 调度 release：`runs/qemu-scheduler/20261023-180122-contract-e4436d/`，13 确定性 + 1 真实切换通过，差异 0。多板构建 `runs/regression/20261023_180359/`，五板 APP + F411 Bench release 共 6 PASS、0 FAIL、2 SKIP。
- F411 新 MPU probe release 构建：`runs/build/20261023_181316_2dd1ea_f411-nucleo_release_mpu-probe/`；未烧录，本轮新策略实机待验收，不复用旧镜像的实机结论。
- N01 源码盘点样本 `runs/mpu-contract/20261023-180601/` 保留 23 个源输入快照/哈希及 120 个命名调用点的契约映射；该检查不是完整 Rust 调用图证明。N04/其余服务及整体目标继续未关闭。

## 2026-10-23 五域启动镜像与布局回归
- 宿主默认矩阵 35 PASS：`runs/host-tests/20261023-184242-08f3b7/`；新增 7 项实际类型布局、原地初始化、容量/预检及 Sender 存储记账测试。首轮宿主访问异常 `20261023-184143-147ba7` 保留，修正过对齐 fixture 的栈临时构造后重跑。
- MPU QEMU debug/release 各七组 PASS：`runs/qemu-mpu/20261023-184745-bd329d/`、`runs/qemu-mpu/20261023-184839-526dde/`。core 中五个非特权验证入口均执行，使用真实业务状态布局，保留原浮点/等待/授权与六组故障断言；不是生产 APP 循环。
- 启动失败样本 `20261023-184302-9222a8`、`20261023-184406-95bed7`、`20261023-184526-756f5f` 保留：包括诊断 RefCell 重入、超 8 KiB MSP 的注册帧及后续策略安装嵌套破坏 TX 现场。拆分验证函数与最小元数据回退后重跑，不扩大映射/MSP；细节见 MPU 验证报告第 9 节。
- 调度 release 13 确定性 + 1 真实闭环 PASS：`runs/qemu-scheduler/20261023-185014-contract-041b8d/`，契约差异 0。多板 `runs/regression/20261023_184956/` 为五板 APP/F411 Bench release 6 PASS、0 FAIL、2 SKIP。
- F411 专用 release/debug 构建分别为 `runs/build/20261023_185134_e8ff7e_f411-nucleo_release_mpu-probe/`、`runs/build/20261023_185249_402367_f411-nucleo_debug_mpu-probe/`，均有 ELF/map/哈希；静态段及失败帧审查 `runs/mpu-layout-audit/20261023-185259/`。静态段不证明 MSP/任务栈高水位。
- 未烧录、未实机运行新版固件，未执行正常 APP smoke/看门狗/Fake Bridge/长稳；N02/N03/N14 及整体目标保持未关闭，不用旧板上镜像替代本轮验收。

## 2026-10-23 共用等待记录与实际阻塞压力
- 宿主 48 PASS：`runs/host-tests/20261023-190756-ac0b09/`，新增等待核心 13 项，含固定种子 `0xC0271023`、10,000 次 D-1/D/D+1 与扫描顺序竞争，旧票据/容量/回绕/唯一取消等边界。
- MPU QEMU debug/release 各七组 PASS：`runs/qemu-mpu/20261023-191323-24ffa1/`、`runs/qemu-mpu/20261023-191452-cc84cd/`。core 各有 10,000 次真实 SVC/PendSV 阻塞握手并断言压力段切换增量至少 20,000；总 started=10003、granted=10002、timed_out=1、pending=0，目标等待表本体 244 B。
- 原失败 `runs/qemu-mpu/20261023-190801-2b938c/` 保留，stale-region 在目标尚未运行前源睡眠已结束；改为持续信号等待后完整重跑，MMFAR/任务/访问错误断言不变。具体证据见 MPU 验证报告第 10 节。
- 调度 release `runs/qemu-scheduler/20261023-191333-contract-0c7c71/` 为 13+1 PASS，差异 0；多板 `runs/regression/20261023_191353/` 为五板 APP/F411 Bench release 6 PASS、0 FAIL、2 SKIP。
- F411 专用 release 构建 `runs/build/20261023_191636_061f49_f411-nucleo_release_mpu-probe/` 保留 ELF/map/源码哈希，未烧录；计数、种子与输入审计 `runs/mpu-wait-audit/20261023-191722/summary.json`。
- 只验证共用核心和信号完成；消息/设备、实际截止 IRQ 竞争、正式 ABI、正常保护 APP、F411 性能及长稳未完成，不能据此关闭 N07/N08/N22 或整体方案。

## 2026-10-23 SVC ABI v1 时钟与信号复验
- 宿主 `runs/host-tests/20261023-194805-e6f7f0/` 共 61 次检查执行通过，60 个不同测试体；等待票据耗尽单元在两个集成二进制重复执行。新增 12 个 ABI/范围检查体，复用生产编码和范围逻辑。
- MPU QEMU debug/release 七组各 PASS：`runs/qemu-mpu/20261023-194953-ec52e2/`、`runs/qemu-mpu/20261023-195210-f5b932/`；core 通过 v1 版本/授权/输入复制、完整 u32 标量、错误指针/模式、阻塞超时与 10,000 次握手，保留原浮点与故障断言。
- 两 profile 的完成计数均为 started=10005、granted=10003、timed_out=2、pending=0；总切换 20051/20031，压力区间各至少 20,000 次切换。等待表本体 244 B，不是完整资源预算或实机时延。
- 调度 `runs/qemu-scheduler/20261023-194256-contract-8ce270/` 为 13+1 PASS；兼容构建 `runs/regression/20261023_195003/` 为五板 APP/F411 Bench release 6 PASS、0 FAIL、2 SKIP。
- F411 专用 release `runs/build/20261023_195220_b22449_f411-nucleo_release_mpu-probe/` 保存 ELF/map/源码哈希，未烧录；输入/规格/计数复核 `runs/mpu-abi-audit/20261023-195456/summary.json`。
- 保留初次宿主失败 `runs/host-tests/20261023-193612-a17df1/`：正向测试范围意外覆盖测试活动帧；修正 fixture 后重跑，不修改生产拒绝规则。当前不把 ProbeScalar 返回值测试称为实际 tick 回绕现场测试。
- 未运行新版 F411、正常保护 APP、消息/设备/RPC/日志或长稳；N05/N06 及整体目标继续未关闭。详情见 MPU 验证报告第 11 节和 SVC ABI v1 规格。

## 2026-10-23 复制消息与 RX 栈修正复验
- 宿主 `runs/host-tests/20261023-204643-1deda4/` 为 74 次执行通过、73 个不同测试体；含 9 项生产消息池、3 项队列请求编码及 1 项 Failed 截止/唯一完成增量。
- MPU QEMU debug/release 各七组 PASS：`runs/qemu-mpu/20261023-204707-6aa4ea/`、`runs/qemu-mpu/20261023-204819-9ddfbc/`；真实组帧/解析跨域、192 B/8 深度、队满、短接收、阻塞发送与未提交超时专项通过，原浮点和负向断言保留。
- 两 profile 结束均 started=10012、granted=10008、timed_out=3、failed=1、pending=0；总切换 20061/20044，信号压力段至少 20,000 次。等待表本体 248 B，所有终态与 pending 计数守恒。
- 原编译失败 `runs/host-tests/20261023-202215-0e34ff/`、runner 误判 `runs/qemu-mpu/20261023-202236-17c795/`、RX guard `20261023-202721-9b556d/` 和消息等待混入旧压力检查 `20261023-204507-b862bf/` 均保留。原/新反汇编证明 RX 长生命周期帧从 1304 B 降为 88 B；未扩大预算、删除 guard 或放宽 pending=0。
- 调度 release `runs/qemu-scheduler/20261023-204829-contract-28c61b/` 13+1 PASS；多板 `runs/regression/20261023_204747/` 六项 release 构建 PASS、两项 SKIP；F411 专用 release `runs/build/20261023_205013_ba7af5_f411-nucleo_release_mpu-probe/` 仅构建。
- 输入/哈希/计数与资源复核 `runs/mpu-message-audit/20261023-205300/summary.json`；F411 静态内核段 25032 B，不是最终服务/运行栈预算。详细范围见 MPU 验证报告第 12 节。
- 本轮无烧录、无实机 smoke、Fake Bridge、看门狗或长稳；板上仍是历史专用镜像。N09、完整消息/设备/RPC/日志及整体五任务保护 APP 均未关闭。

## 2026-10-23 组合启动与恶意收发复验
- 宿主 `runs/host-tests/20261023-210655-4ad17e/` 共 78 次执行通过、77 个不同测试体；新增四项生产身份预览测试。
- MPU QEMU debug/release 七组各 PASS：`runs/qemu-mpu/20261023-211036-d0a0d7/`、`runs/qemu-mpu/20261023-211152-edaa92/`；十类整体启动拒绝无残留、合法重试和提交后 trace、代表性恶意收发范围及活动帧拒绝通过。
- 结束两 profile 均 started=10012、granted=10008、timed_out=3、failed=1、pending=0，切换 20069/20041；原 10,000 次信号压力和全部故障断言保留，不计为实际 IRQ 截止竞争。
- 原失败 `runs/qemu-mpu/20261023-210412-c4d662/`、`runs/qemu-mpu/20261023-210618-66a321/` 保留，均涉及 debug 启动验证的大临时帧嵌套；缩短生命周期后全量重跑，不增加 MSP 或放宽哨兵/保存现场断言。
- 调度 `runs/qemu-scheduler/20261023-211056-contract-98740d/` 13+1 PASS；多板 `runs/regression/20261023_211046/` 六项 release 构建 PASS、两项 SKIP。F411 专用 release/debug 构建分别为 `runs/build/20261023_211332_d4a3bb_f411-nucleo_release_mpu-probe/`、`runs/build/20261023_211454_620c56_f411-nucleo_debug_mpu-probe/`，仅编译未烧录。
- 证据复核 `runs/mpu-boot-audit/20261023-211600/summary.json` 保存哈希、计数、原/新反汇编及静态段；release 内核段 25032 B、debug 27252 B，不是最终栈或全服务预算。
- 无新版 F411 实机、普通保护 APP、Fake Bridge、看门狗或长稳样本；N03/N05/N09 和整体目标继续未关闭，详见 MPU 验证报告第 13 节。

## 2026-10-23 实际 SysTick 截止与旧完成复验
- MPU QEMU debug/release 七组各 PASS：`runs/qemu-mpu/20261023-214008-2bc3b8/`、`runs/qemu-mpu/20261023-214156-50e7c6/`；收发各三个 D-1/D/D+1 实际 SysTick 边缘，只有 D-1 成功，D 的旧记录尚在也不能授予资源。
- 六次首次 PendSV 重新选择均为 D+5，成功结果保留；每 profile 六次重复完成、五次新等待活动时的旧票据完成在 IRQ 拒绝。原压力区间至少 20,000 次切换的信号握手及所有故障断言保留。
- 两 profile 总 started=10024、granted=10016、timed_out=7、failed=1、pending=0，切换 20083/20059；完成计数守恒，等待表本体仍为 248 B。
- 宿主 `runs/host-tests/20261023-213636-96c815/` 78 次执行通过；调度 `runs/qemu-scheduler/20261023-213702-contract-197aee/` 13+1 PASS；多板 `runs/regression/20261023_214018/` 六项构建 PASS、两项 SKIP。
- F411 专用 release/debug 构建分别为 `runs/build/20261023_214324_605018_f411-nucleo_release_mpu-probe/`、`runs/build/20261023_214639_682b58_f411-nucleo_debug_mpu-probe/`；仅编译未烧录。截止/恢复时刻、输入/ELF/map 哈希及资源复核为 `runs/mpu-deadline-audit/20261023-215007/summary.json`。
- 本轮新场景无 FAIL；前期通过样本保留但不替代最终带精确 PendSV 观察的输入。六场景不是 10,000 次 IRQ 压力或真实 UART/硬件回绕；无新版实机、正常 APP、看门狗或性能验收，N07-N09 及整体目标仍未关闭。

## 2026-10-23 RPC 传输与 R1 离线复验
- 宿主 `runs/host-tests/20261023-224227-00ab05/` 为 93 次检查执行通过，92 个不同测试体；含 RPC 核心 12 项、增量 ABI 两项和 eligible 一项。
- MPU QEMU debug/release 八组各 PASS：`runs/qemu-mpu/20261023-224217-9f113b/`、`runs/qemu-mpu/20261023-224456-94d093/`；原七组全部保留。rpc 两 profile 均 started=21、granted=9、timed_out=11、failed=1、pending=0、stale_replies=26，切换 50/51。
- rpc 固件断言 17 条已提交请求被服务器接收，Busy/full/expired 未提交输入不得迟到；五类非法绑定后无任务/哨兵/创建计数变化。单项 PASS 不冒充 Sender 业务执行或精确回复截止 IRQ 验收。
- core 仍通过原六个真实 SysTick 队列截止、10,000 次信号握手及浮点/权限/负向断言；结束 started=10024、granted=10016、timed_out=7、failed=1、pending=0，切换 20079/20060。
- 调度 `runs/qemu-scheduler/20261023-224328-contract-c50e38/` 为 13+1 PASS；兼容 `runs/regression/20261023_224506/` 为五板 APP/F411 Bench 六项 release 构建 PASS、两项 SKIP，无实体 smoke。
- F411 rpc 专用 release/debug 构建为 `runs/build/20261023_224718_04adf2_f411-nucleo_release_mpu-probe/`、`runs/build/20261023_224818_415e94_f411-nucleo_debug_mpu-probe/`，仅构建未烧录；静态内核段 25432/27652 B，传输 owner 含包装 17300 B，不是最终服务或栈高水位证明。
- `runs/mpu-rpc-audit/20261023-225200/summary.json` 保存输入/ELF/map 核对、计数守恒和 size/nm 资源证据。格式修正前 debug 八组通过样本 `20261023-223906-2f209e/` 保留，不替代最终输入。
- R1 本批离线退出条件满足；真实业务、UART、完整恶意/截止矩阵、新版 F411、看门狗、性能及长稳均未验收，N10 和整体目标继续未关闭。板上固件未重新核验；详情见 MPU 验证报告第 15 节。

## 2026-10-23 Sender 共用业务核心与保护 RPC 复验
- 原宿主失败 `runs/host-tests/20261023-230716-0fae59/` 保留：Cargo 101，18 项业务组中两项失败。发现 ABORT 后 banner 自动续发；另一项为 ACK fixture 未先设置 Run，导致对合法 Completed 的预期错误。修正核心与 fixture 后通过，不改写原样本。
- 最终宿主 `runs/host-tests/20261023-231350-ee09f4/` 为 112 次执行 PASS、111 个不同测试体；新增 18 业务/codec 与 1 真实旧 sender_task 循环/CNCOUT 适配检查。
- MPU QEMU debug/release 九组各 PASS：`runs/qemu-mpu/20261023-231357-d2b3c1/`、`runs/qemu-mpu/20261023-231700-385def/`。sender 通过私有域真实业务/生产 SVC 交互及执行前/后两种回复超时；两 profile 均 29 started、27 granted、2 timed_out、0 failed、0 pending、2 stale_replies、67 switches。
- 原 core/rpc 等八组保留；core 切换 20084/20061、完成计数 10024=10016+7+1，rpc 切换 51/50、完成计数 21=9+11+1，均 pending=0。六个真实 SysTick 队列截止及信号压力不外推为业务压力。
- 调度 `runs/qemu-scheduler/20261023-231711-contract-b45049/` 为 13+1 PASS；多板 `runs/regression/20261023_231407/` 为六项 release 构建 PASS、两项 SKIP，没有实体 smoke。
- F411 sender release/debug 构建为 `runs/build/20261023_231721_754574_f411-nucleo_release_mpu-probe/`、`runs/build/20261023_232007_fb42c9_f411-nucleo_debug_mpu-probe/`，仅构建未烧录；内核静态段 25432/27652 B，Sender 状态 8940 B，不是运行高水位或微秒性能。
- 最终审计 `runs/mpu-sender-audit/20261023-232600/summary.json` 保存输入/固件/map/计数/资源；中间审计 232200 保留误判 Cargo 失败码的第一版脚本和错误说明，修正为 101 后另行复核。
- 真实 UART/可靠输出、正常 APP、PC Fake Bridge 串口、实机/watchdog/性能/长稳未执行，N10/N14/N21 及整体目标未关闭；板上镜像未重新核验。详见 MPU 验证报告第 16 节。

## 2026-10-24 受控 UART 与软件保存现场复验
- 本批跨 23/24 日；宿主 `runs/host-tests/20261023-235319-bc0e7b/` 124 次执行 PASS、123 个不同测试体。软件保存前缀测试的原失败 `20261023-235228-81cdfb` 保留，Cargo 101；修正后新增边界断言通过。
- MPU QEMU debug/release 十组 PASS：`runs/qemu-mpu/20261023-235324-157f52/`、`runs/qemu-mpu/20261023-235455-4f5c50/`。UART 为实际 SysTick 的测试 I/O，均 4 started、2 granted、2 timed_out、0 pending、0 failed，切换 11/12；固定观察确保两项成功确已阻塞，不能冒充 F411 USART IRQ。
- 调度 `runs/qemu-scheduler/20261023-235809-contract-5d216f/` 13+1 PASS；兼容 `runs/regression/20261023_235334/` 六项 PASS、两项 SKIP，无实体 smoke。
- F411 core 专用 release/debug 为 `runs/build/20261023_235607_3f0a58_f411-nucleo_release_mpu-probe/`、`runs/build/20261023_235759_50044e_f411-nucleo_debug_mpu-probe/`，仅构建未烧录。静态内核段 27764/27904 B；分离 COPIES 后传输/副本/UART owner 合计 17548 B，载荷预算不变。
- 最终证据审计 `runs/mpu-uart-audit/20261024-001000/summary.json`；000400 中间审计保留脚本语法失败及修正，前期 QEMU 编译/启动失败及只有一次实际授权的中间成功也保留，详见 MPU 验证报告第 17 节。
- 软件前缀以宿主和 inline SVC 负向用例验证，不在板上尝试提权。真实驱动 IRQ、其他 R3 服务、正常 APP、PC Fake Bridge、硬件/watchdog/性能/长稳仍未验收，N11 和整体目标未关闭，板上状态未重新核验。

## 2026-10-24 可靠输出与诊断复制复验
- 首个 output debug `runs/qemu-mpu/20261024-003426-df766e/` 构建成功、运行 FAIL：TX pid=2 触碰 guard 0x2001d80c。consumer 局部帧 1048 B，拆成短生命周期 helper 后主帧 32 B、bulk 帧 552 B，不扩大冻结栈/映射；原失败保留。中间单项 003526-9cabe2 通过，不替代最终全量矩阵。
- 宿主 `runs/host-tests/20261024-003659-04cb67/` 为 137 次执行 PASS、135 个不同测试体；格式化/公平背压、统计饱和及四种新 ABI 编码有断言。早期 002933-b1bf09 的 132 次与 host cfg 警告保留，非最终基线。
- MPU QEMU debug/release 十一组 PASS：`runs/qemu-mpu/20261024-003715-3a8fe0/`、`runs/qemu-mpu/20261024-003904-755140/`。output 均 started=20、granted=20、timed_out=0、failed=0、pending=0、switches=67；UART 仍 4=2+2，原六场景 IRQ 截止及信号压力保留。
- 调度 `runs/qemu-scheduler/20261024-004049-contract-6d42a6/` 13+1 PASS；兼容 `runs/regression/20261024_004128/` 六项 PASS、两项 SKIP，没有实体 smoke。
- F411 core 专用 release/debug 构建为 `runs/build/20261024_004305_503f3a_f411-nucleo_release_mpu-probe/`、`runs/build/20261024_004343_873909_f411-nucleo_debug_mpu-probe/`，仅构建未烧录；静态段 27828/27968 B，传输/副本/UART owner 合计 17612 B，新增统计元数据 64 B，载荷池不变。
- 最终证据复核入口 `runs/mpu-output-audit/20261024-005000/audit.ps1` 核验源码/ELF/map、计数和原失败并归档源码/文档快照。中间 004500 审计保留 Host 只读变量错误与修正后收据，不覆盖原样本。完整说明见 MPU 验证报告第 18 节；有限测试 I/O 不代替正常五任务、真实 UART/Fake Bridge、F411/watchdog/性能/运行栈/长稳。N12 与整体目标未关闭，板上状态未重新核验。

## 2026-10-24 控制健康与条件喂狗复验
- 宿主原失败 `runs/host-tests/20261024-005954-17d96e/` 为 Cargo 101/E0689（测试整数类型不明确），修正后中间 145 次通过；最终 `runs/host-tests/20261024-010630-93ecb0/` 为 146 次执行 PASS、144 个不同测试体，含心跳回绕/边界。
- QEMU 原失败 `20261024-010238-f062d1` 在非特权 panic 直接 semihosting 时访问 HSTDOUT 再故障；固定标量报告后 `20261024-010344-dc92f6` 明确 FAIL result=65625，定位 fixture 把 Idle 也算入 APP 创建 trace 的错误。修正预期为 2，不改生产 trace/权限；原 ELF/日志保留。单项 010458-077c14 不代替全量。
- 最终 MPU QEMU debug/release 十二组 PASS：`runs/qemu-mpu/20261024-010652-c88326/`、`runs/qemu-mpu/20261024-011040-9e6183/`。health 两次等待均成功、pending=0，切换 55/13；测试设备严格核对 3 次合法 LED、2 次 PWM、1 次 start、2 次 feed，stale 时 feed 被拒绝。不模拟真实 watchdog 倒计时/复位。
- 调度 `runs/qemu-scheduler/20261024-011246-contract-026e52/` 13+1 PASS；多板 `runs/regression/20261024_011342/` 六项 PASS、两项 SKIP，无硬件 smoke。
- F411 core release/debug 为 `runs/build/20261024_011551_42d425_f411-nucleo_release_mpu-probe/`、`runs/build/20261024_011710_7b3f74_f411-nucleo_debug_mpu-probe/`，仅构建未烧录；静态段 27872/27996 B，原传输 owner 17612 B 不变，HealthSpec 符号合计 16/28 B，优化不同，不代表最终 APP 存储。
- 证据复核入口 `runs/mpu-health-audit/20261024-012000/audit.ps1` 归档当前输入/文档快照并核验源/ELF/map/计数和原失败。健康快照扫描/时延、完整新服务矩阵、正常任务、实际 LED/PWM、F411 watchdog/故障/长稳均待验收；N13 及整体目标未关闭，板上状态未重新核验。

## 2026-10-24 分步栈采样与缓存复验
- 原 QEMU 编译失败 `runs/qemu-mpu/20261024-013914-02a67f/` 保留 E0658，条件赋值改用稳定语法块；中间单项 014013-bc60a4 通过，后续加入启动预热并重跑完整矩阵。
- 宿主 `runs/host-tests/20261024-014314-a1b368/` 154 次执行 PASS、152 个不同测试体，含新采样七项及 ABI 一项；跨分步变化用例明确不保证瞬时观察。
- MPU QEMU debug/release 十二组 PASS：`runs/qemu-mpu/20261024-014319-236c43/`、`runs/qemu-mpu/20261024-014544-739cba/`。health 保留两次合法 feed/stale 拒绝，增加真实同槽同栈复用、每步<=32 字及旧全扫描只两次对照；controlled canary 标记不当作真实峰值测量，切换 40/13，pending=0。
- 调度 `runs/qemu-scheduler/20261024-014939-contract-766d05/` 13+1 PASS；兼容 `runs/regression/20261024_015042/` 六项 PASS、两项 SKIP，无硬件 smoke。
- F411 core release/debug `runs/build/20261024_015306_aee43a_f411-nucleo_release_mpu-probe/`、`runs/build/20261024_015428_dbbdb6_f411-nucleo_debug_mpu-probe/` 仅构建，静态段 28072/28188 B，八槽采样 owner 196 B，原载荷与传输 owner 不变。
- 证据与源码/文档快照由 `runs/mpu-stack-audit/20261024-015800/audit.ps1` 复核，详见报告第 20 节。未烧录、板上状态未重新核验；正常采样周期/健康循环、实机时延/栈及完整五任务验收未完成，相关 N 与整体目标不关闭。

## 2026-10-24 RX 统计任务侧复制验证
- 原 debug 失败 `runs/qemu-mpu/20261024-022323-18d9f0/`、`runs/qemu-mpu/20261024-022457-7a6907/` 保留：夹具快 tick 下 READY 等待预算到期；第二份记录 RX Ready/runtime_ticks=86，无 MPU fault。恢复通用 SysTick reload 后单项 `20261024-022538-80f849` 通过；不是产品性能修复。
- 最终宿主 `runs/host-tests/20261024-022638-8de21e/` 160 次执行 PASS、158 个不同测试体；MPU QEMU debug/release 十三组 PASS：`runs/qemu-mpu/20261024-022646-a8aab4/`、`runs/qemu-mpu/20261024-022918-72d4b1/`。新 rx-stats 两组均 14=12+1+1、pending=0、stale_replies=1，验证生产任务侧适配/双客户端/迟到继续服务及实际源改写。
- 调度 `runs/qemu-scheduler/20261024-023116-contract-e534cd/` 13+1 PASS，兼容 `runs/regression/20261024_023154/` 六项 PASS、两项 SKIP，无硬件 smoke。
- F411 core release/debug `runs/build/20261024_023342_b39198_f411-nucleo_release_mpu-probe/`、`runs/build/20261024_023408_d2d4bc_f411-nucleo_debug_mpu-probe/` 仅构建，静态段 28072/28188 B，资源池和采样 owner 不变；不是正常 RX/健康调用链或 HIL 验收。
- 当前输入/文档快照和 ELF/map/计数由 `runs/mpu-rxstats-audit/20261024-023600/audit.ps1` 复核，范围与原失败见验证报告第 21 节。未烧录，板上状态未重新核验；正常循环、五任务集成、新版实机/性能/长稳和相关 N 均不关闭。

## 2026-10-24 健康生产工作循环复验
- 宿主失败 `runs/host-tests/20261024-024829-7805e6/` 保留 E0432/退出 101；最终 `runs/host-tests/20261024-030246-8eacdd/` 为 171 次执行 PASS、167 个不同测试体，新增 9 个业务测试体和重复执行的 2 个内部测试。
- 原 QEMU 失败保留于 `runs/qemu-mpu/20261024-025241-a853b9/`、`025457-6dae80/`、`025620-d71a55/`（启动 TX 保存现场覆盖）及 `025826-8dbd41/`（健康 guard，CFSR=0x92/MMFAR=0x2001b010）。启动/格式化帧拆分后中间单项 030015-d098f7 通过，不替代最终基线。
- 最终 MPU QEMU debug/release 十四组 PASS：`runs/qemu-mpu/20261024-030257-77ad4a/`、`runs/qemu-mpu/20261024-030536-1d73c0/`。health-worker 两组 5=4+1、pending=0、stale_replies=1，tick=26503/25989、feed=86/90、starts=1、旧全扫描=0；验证实际 run/SVC，但 watchdog 仍是调用计数设备。
- 调度 `runs/qemu-scheduler/20261024-030834-contract-204718/` 13+1 PASS；兼容 `runs/regression/20261024_030947/` 六项 PASS、两项 SKIP，无硬件 smoke。RPC 原断言保留，debug 附带等待计数为 20=8+11+1，release 为 21=9+11+1，不据总数补称逐操作阻塞矩阵通过。
- F411 core release/debug `runs/build/20261024_031151_c872ad_f411-nucleo_release_mpu-probe/`、`runs/build/20261024_031251_d8c24c_f411-nucleo_debug_mpu-probe/` 仅构建，静态段 28072/28188 B；不执行新循环，不代表完整运行栈峰值。
- 首个审计 `runs/mpu-worker-audit/20261024-031600/` 因把合法 `&'static mut` 参数误判为全局而退出 1，原脚本与失败记录保留；修正后在新目录 `runs/mpu-worker-audit/20261024-031700/audit.ps1` 核对证据与输入/文档快照。原固件失败/帧大小及边界见验证报告第 22 节。未烧录、板上状态未重新核验；N13/N16/N22 和整体目标仍未关闭。

## 2026-10-24 TX 生产循环与完整 CNC 输出复验

- 宿主原失败 `runs/host-tests/20261024-035343-fd569e/` 退出 101：late_diagnostic_during_idle_wait_cannot_be_overtaken_by_ninth_reliable 实际 Reliable、预期 Diagnostic；原始日志保留。改为等待公平策略优先通道后最终 `runs/host-tests/20261024-035623-957090/` 为 187 次执行 PASS、182 个不同测试体。
- 中间 QEMU `runs/qemu-mpu/20261024-034931-7cb9a9/` 虽十五组通过，但 TX 只捕获 1740 B，缺晚到诊断场景；增加实际 LogDrain 观察握手后单项 035635-fe127b 通过，不替代全量。
- 最终 QEMU debug/release 十五组 PASS：`runs/qemu-mpu/20261024-035903-c7c253/`、`runs/qemu-mpu/20261024-040211-4d0e7f/`。TX 分别 84=19+64+1、90=20+69+1，failed/cancelled=0，pending=1 为实际 pid4/slot0 有限可靠接收；捕获 1780 B、实际切换 303/367、排空延后 25 tick、心跳 age16、旧全扫描0。栈空闲历史采样 106/446 字，不是完整峰值界。
- 原 RPC 本次两 profile 均 21=9+11+1、pending=0；health-worker 5=4+1、pending=0，feed87/90、start1、旧全扫描0，均非新增硬件覆盖。
- 调度 `runs/qemu-scheduler/20261024-040605-contract-8f9433/` 13+1 PASS；兼容 `runs/regression/20261024_040808/` 六项 PASS、两项 SKIP，无硬件 smoke。
- F411 core release/debug `runs/build/20261024_041252_7615a6_f411-nucleo_release_mpu-probe/`、`runs/build/20261024_041318_5a802b_f411-nucleo_debug_mpu-probe/` 仅构建，data+bss28072/28188 B，传输 owner17612 B、采样 owner196 B；不执行新 TX 循环。
- 首个审计 `runs/mpu-tx-audit/20261024-041700/` 因误写 WaitKey 词法预期而退出 1，脚本/失败记录保留；修正实际结构体键检查后，证据/当前输入和文档快照由 `runs/mpu-tx-audit/20261024-041800/audit.ps1` 复核，范围见报告第 23 节。未烧录，板上状态未重新核验；普通五任务、真实 UART/Fake Bridge/watchdog/运行栈/性能/长稳待验收，相关 N 与整体目标保持未关闭。

## 2026-10-24 Sender 生产循环离线验证

- 宿主最终 `runs/host-tests/20261024-043637-07ee13/` 为198次执行PASS、192个不同测试体，新增十个循环测试体及重复执行的内部wait测试。
- QEMU原失败保留：`042548-2058a4`漏启PROBE_START而Idle等待（补充monitor诊断）；`043035-24ebc8`命令栈guard/CFSR=0x82、地址0x20019000；拆分后 `043155-f6764b`、`043258-d32f82`仍错误要求最终pending=1；`043454-28b34c`捕获144 B且线程业务断言通过，未单列exact回执，但观察器误查可靠slot0而非诊断slot1。目录均在runs/qemu-mpu，原ELF/日志/result不改写；单项043606-e313c6不替代全量。
- 最终debug/release十六组PASS：`runs/qemu-mpu/20261024-043642-81e1d0/`、`runs/qemu-mpu/20261024-043916-61f81d/`。sender-worker分别95=37+58、102=37+64+1，pending0/1、stale_replies1、切换400/501，144 B精确、raw两行/reset一次、idle_seen/exact均true，Sender栈空闲1100/1696字、心跳age61/7。
- 原core/IRQ、RPC/旧sender专项保留；tx-worker仍1780 B，debug84=17+66+1/release93=15+77+1、pending1；health-worker5=4+1、feed86/90、旧全扫描0。附带计数变化不当作新增阻塞分支覆盖。
- 调度 `runs/qemu-scheduler/20261024-043937-contract-a3766a/` 13+1 PASS；兼容 `runs/regression/20261024_043927/` 六项PASS、两项SKIP，无硬件smoke。
- F411 core release/debug `runs/build/20261024_043704_dcb876_f411-nucleo_release_mpu-probe/`、`runs/build/20261024_043835_6a070f_f411-nucleo_debug_mpu-probe/` 仅构建，静态段28072/28188 B，传输owner17612 B/采样owner196 B；不执行新Sender循环，不是运行栈/微秒/实机验收。
- `runs/mpu-senderworker-audit/20261024-044243/audit.ps1`复核当前输入、源码/文档快照、ELF/map、原始日志、计数和失败；范围见报告第24节。未烧录，板上状态未重新核验；正常RX/命令、五任务与完整硬件矩阵/性能/长稳未完成，N10/N14/N21及整体目标不关闭。

## 2026-10-24 RX 生产循环离线验证

- 宿主最终 `runs/host-tests/20261024-050008-70d715/` 为210次执行PASS、203个不同测试体，新增十一项及重复执行的wait内部测试。
- 原QEMU构建失败 `runs/qemu-mpu/20261024-045102-ea4be1/` 为debug Flash超限10364 B；只裁剪rx-worker互斥观察器，不扩大Flash/RAM。运行失败 `20261024-045237-c3a2e2` result65825，测试控制有限读取遗漏UartWaitRx授权，补正后通过；原样本均保留。
- 中间单项045329-beae6e余量42字；045553-3c9e0f私有暂存实验276 B仍42字，045651-670d5a拆统计辅助后24字，两实验撤回。去除多余返回DTO后045832-647610为62字、045932-db50a1为68字，均不替代最终矩阵。
- 最终debug/release各17组PASS：`runs/qemu-mpu/20261024-050040-240806/`、`runs/qemu-mpu/20261024-050350-a0a44f/`。rx-worker均27=26+1、pending0/stale1，连续输入544 B、verified=true，实际切换281/284，栈空闲68/390字、心跳age20/19；没有人为canary峰值标记。
- 原core/IRQ、RPC、sender断言保留；health-worker debug4=3+1/release5=4+1、feed86/90；tx-worker83=18+64+1/90=17+72+1、1780 B，sender-worker93=37+56/100=37+63、144 B、pending0。附带次数不代表新增阻塞覆盖或性能。
- 调度 `runs/qemu-scheduler/20261024-050254-contract-c214ac/` 13+1 PASS；兼容 `runs/regression/20261024_050401/` 六项PASS、两项SKIP，无硬件smoke。
- F411 core release/debug `runs/build/20261024_050050_c92612_f411-nucleo_release_mpu-probe/`、`runs/build/20261024_050244_59b230_f411-nucleo_debug_mpu-probe/` 仅构建，静态段28072/28188 B，传输owner17612 B/采样owner196 B；不是新RX循环或实际UART验收。
- `runs/mpu-rxworker-audit/20261024-050758/audit.ps1`复核输入/源码文档快照、ELF/map、计数与失败/实验，详见报告第25节。未烧录，板上状态未重新核验；debug余量偏紧、普通命令/五任务、完整边界/实机/性能/长稳均未签收，N15及整体目标不关闭。

## 2026-10-24 五任务专用组合结果与手册 1.25 复核

- 核对已有宿主 `runs/host-tests/20261024-052807-a0c85e/`：222次执行/214个不同测试体、退出0；MPU QEMU debug `runs/qemu-mpu/20261024-053300-89856b/`、release `runs/qemu-mpu/20261024-053637-49073e/` 各18组PASS。接收此前release运行的完成结果，未因更新手册再重跑固件测试。
- 五任务组合：16程序步骤、TASK掩码63、LED3次/PWM1次且值50、两条CNCOUT与ACK后Completed、完整STAT/health_sample；debug/release等待664=37+625+2、757=40+715+2，pending2均为已核对的合法命令/TX接收等待，full_scans0，start1/feed28或29。
- 历史空闲字按命令/RX/TX/健康/Sender分别为debug178/72/106/176/1131、release769/404/436/742/1718，仅是采样，不是最坏界。专用watchdog不模拟复位，测试时钟/设备不作为实机性能或UART验收。
- 调度 `runs/qemu-scheduler/20261024-053041-contract-dee922/` 13+1 PASS；兼容 `runs/regression/20261024_053323/` 六项PASS/两项SKIP；F411 core release/debug `20261024_052901_75d4cb`/`20261024_053031_8ba11e` 仅构建，完整路径见报告26。未烧录。
- 保留 `runs/qemu-mpu/20261024-052258-784d4c/` 退出9及命令空闲30字原失败、单项052602和quiet条件前052814中间样本，不改写或合并为最终候选。详见报告第26节。
- 文档/已有证据首轮 `runs/mpu-handbook-audit/20261024-v1_25/` 因脚本额外包装兼容JSON数组而误判计数，原失败保留；原回归确为六项PASS/两项SKIP。修正解析后以 `runs/mpu-handbook-audit/20261024-v1_25-r2/audit.ps1` 复核N/K完整性、相对链接、UTF-8、当前输入/原始日志与不可变ELF哈希并存档文档快照，判定见同目录summary.json。此审查不是新H/Q/F执行；正常入口、完整矩阵、预算、持续压力和新版F411仍待验收，只有N01关闭，板上状态未重新核验。

## 2026-10-24 共享装配与动态身份回归

- 最终宿主 `runs/host-tests/20261024-055837-9b93db/` 为229次执行/219个不同测试体PASS；五个新测试体覆盖全部2520种合法角色分配、精确授权与路由/健康/容量。原编译失败055436和055740保留，055454仅第一版输入样本。
- QEMU原失败 `runs/qemu-mpu/20261024-055507-26c1be/`、`20261024-055626-e9c30e` 均因启动MSP临时策略副本覆盖TX现场，被原检查拒绝；缩短生命周期后单项055721通过，但仅fixture的保留任务小栈触发自身告警。最终保留任务改256字并增加MSP哨兵，五个APP栈/容量不变；过程与帧值详见报告27。
- 最终debug/release各18组PASS：`runs/qemu-mpu/20261024-055845-24a87e/`、`20261024-060224-5c46cf/`。command-worker五个APP为pid2-6、members124、TASK掩码127；等待615=38+575+2/760=41+717+2、pending2严格匹配命令/TX，start1/feed27或29，full_scans0，MSP128 B哨兵完整。
- 五角色历史空闲字debug174/72/106/176/1131、release752/382/436/742/1718，都是观测不是最坏界。固定UART/时钟与watchdog计数不冒充实机；保留程序16步骤/两条Bridge行/原协议和健康报告。
- 调度 `runs/qemu-scheduler/20261024-060134-contract-b1cbd4/` 13+1 PASS；兼容 `runs/regression/20261024_060156/` 六项PASS/两项SKIP。F411 core release/debug `20261024_055912_b61e1f`/`20261024_055935_da02b4`仅构建，完整路径见报告27，未烧录。
- `runs/mpu-boot-audit/20261024-060600/audit.ps1`核对当前输入、源码/文档快照、ELF/map/原始日志、身份/等待、历史失败和局部帧，结果见summary.json/frames.json。普通main/时钟/BSP/构建身份、装配失败专项、完整矩阵/预算/压力与F411仍待验收，只有N01关闭，板上状态未重新核验。

## 2026-10-24 首任务时钟与pending回归

- 宿主最终 `runs/host-tests/20261024-063324-61056f/` 为235次执行/225个不同测试体PASS，六个新增配置测试，含实际分组位数对应的阈值与仅子优先级有利的拒绝。
- 原QEMU `061718-b7369d` 装配后MSP哨兵失败，register局部帧1632→984 B后收敛；`061856-81571f` 为boot-pending错误要求首切换tick≤1，改为初始PSP/PC及零新增请求。原result/ELF/日志均保留，完整路径见报告28。
- `runs/qemu-mpu/20261024-062356-9f71ae/` 在运行期间修改输入，被正式入口判为failed/Source changed；即使19个原始标记均PASS仍整组无效。062224双项、062819全debug及同阶段构建/调度/兼容是中间快照，不用于最终新分组/取消版本。
- 最终debug `runs/qemu-mpu/20261024-063331-c031e6/`、release `runs/qemu-mpu/20261024-063702-e60acc/` 各19组PASS。command-worker无PROBE包装；boot-pending直接生产register/五入口，members124/TASK127，rejections10/seen7/首切换tick3，两profile均验证原始首帧和已有pending而不是后续重新请求。
- command等待debug660=38+620+2、release753=36+715+2；boot-pending660=37+621+2/757=40+715+2。pending2仍须严格匹配实际命令/TX有效接收，full_scans0，MSP128 B哨兵完整，冻结五域/栈/容量不变。
- 调度 `runs/qemu-scheduler/20261024-063352-contract-a52145/`、`20261024-063410-contract-08f13e/` release/debug各13+1 PASS；兼容 `runs/regression/20261024_063419/` 六项PASS/两项SKIP，无硬件smoke。F411 core release/debug `20261024_063342_53df8b`/`20261024_063405_ba4739`仅构建，静态段28072/28196 B；未烧录。
- `runs/mpu-firstboot-audit/20261024-064100/audit.ps1`复核输入/源码文档快照、ELF/map/原始日志、计数/启动回执、旧失败与帧值，判定见summary.json。普通main/BSP/构建、完整矩阵/PSP/MSP/压力与F411仍缺，未把时钟交接专项当作完整启动/性能/首用FPU验收。只有N01关闭，板上状态未重新核验。

## 2026-10-24 首次 FP 状态与授权撤销回归

- 原始 `runs/qemu-mpu/20261024-070535-086113/` 为实际泄漏FAIL：首次任务高16项为可信模式，后续任务低16项为IRQ模式、高16项为前任务模式。原ELF/哈希/日志保留；构建/前缀/提前NOCP及Flash超限失败逐项见报告29，不改写为通过。
- 最终宿主 `runs/host-tests/20261024-071257-5a63f1/` 为239次执行/229个不同测试体PASS。QEMU debug `runs/qemu-mpu/20261024-072046-c64a2f/`、release `runs/qemu-mpu/20261024-072456-47268a/` 各22组PASS，两个FP首次33项全0、65/64轮指定模式无差异，基本任务64轮；初始拒绝/换域撤销均准确NOCP，CPACR仅特权访问。
- 调度 `runs/qemu-scheduler/20261024-071247-contract-1f5e7f/`、`20261024-071418-contract-9d6fad/` 两profile各13+1 PASS；`runs/regression/20261024_071750/` 六项PASS/两项SKIP，无硬件smoke。
- F411 core release/debug `runs/build/20261024_071428_bd4ce3_f411-nucleo_release_mpu-probe/`、`20261024_071657_df03b1_f411-nucleo_debug_mpu-probe/` 仅构建，静态段28072/28196 B。生产组合的MSP哨兵/eligible等待保持，RX debug余量和完整栈/性能仍未签收。
- 源码/文档快照、当前输入/ELF、FP回执、反汇编与原红样本的复核入口为 `runs/mpu-fp-audit/20261024-fpu-v1-r3/audit.ps1`，判定取summary.json。原v1审计误用只读Host变量，r2对JSON数组额外包装，failed记录均保留；修正用新目录，不覆盖原审计。正常APP守卫保持，N18及整体目标不关闭；未烧录，板上状态未重新核验。

## 2026-10-24 全清单预检与 RX 栈候选收口

- 原 `runs/qemu-mpu/20261024-074753-26e98b/` 实际复现watchdog未绑定直到提交后才panic；074714是此前夹具可信栈未保证8字节对齐，不能混同生产故障。预检前移后保留硬件启动失败的停止边界，五类代表性拒绝/重试断言由新boot-rollback执行。
- 原完整debug `runs/qemu-mpu/20261024-075247-d9ccd9/` 在boot-pending因RX空闲64字/stack_warn1失败，末四项未运行；080535四组虽记录通过但RX单项60字，不足签收余量。074927单项与080921四组均只作中间专项，原样保留。
- 最终宿主 `runs/host-tests/20261024-081816-57a2b8/` 241次执行/231个不同测试体PASS。MPU debug `runs/qemu-mpu/20261024-081806-4f8f9c/`、release `runs/qemu-mpu/20261024-082233-55cc0d/` 各23组PASS，包含原22组与boot-rollback。
- boot-rollback两profile均五次拒绝无发布/零启动尝试，修正后不重置注册成功，trace5/claim3/start1；随后生产五worker原协议/两RPC/Bridge/健康继续通过。原32 B guard、全部APP栈与容量不变，RX状态由212增至276 B使用本域数据区。
- RX历史空闲字按单项/command-worker/boot-pending/boot-rollback为debug82/86/86/86，release422/400/390/400；局部帧input312→256 B、统计serve_one256→200 B。均不作为完整PSP/MSP峰值证明；对应等待守恒及指定eligible接收见报告30。
- 调度 `runs/qemu-scheduler/20261024-081822-contract-b59795/`、`20261024-081921-contract-ee1d17/` 两profile均13+1 PASS。兼容 `runs/regression/20261024_082013/` 六项PASS/两项SKIP，分别为未启用F103 debug和SkipSmoke；未做硬件smoke。
- F411 core release/debug `runs/build/20261024_081833_3b2d0f_f411-nucleo_release_mpu-probe/`、`20261024_081911_a4aaae_f411-nucleo_debug_mpu-probe/` 仅构建，静态段28072/28196 B，不是完整APP/运行栈验收。
- 复核入口 `runs/mpu-preflight-audit/20261024-v1/audit.ps1` 归档源码/文档、ELF/map、结构化回执/帧值和原红样本，判定取summary.json。本轮收口的是候选离线基线；普通入口/完整矩阵/预算/持续负载/新版F411仍待验收，只有N01关闭，未烧录且板上状态未重新核验。

## 2026-10-24 共享核心配置与显式初始化回归

- `runs/qemu-mpu/20261024-083557-2bec16/` 为初始化前/后拒绝阶段未拆开的真实测试FAIL，原UnsupportedProtection/InvalidMemory差异与ELF保留；拆分阶段而不删除断言。083704-22830e三项debug通过只是中间专项，早期native083607仅构建，均不用于最终完整候选。
- 最终宿主 `runs/host-tests/20261024-083549-742afe/` 245次执行/235个不同测试体PASS；MPU debug `runs/qemu-mpu/20261024-083826-e9fa60/`、release `runs/qemu-mpu/20261024-084304-12658f/` 各23组PASS。
- boot-pending两profile新增六次实际配置拒绝，CTRL/LOAD/优先级/故障使能不变，修正后仍停止；原十次prepare拒绝/seen7/首切换tick2及原始pending继续通过。core相对IRQ截止和10000次握手保持；负向FP实际为UsageFault异常6/NOCP/HFSR0，不能再按旧强制HardFault解释。
- 三组合保留原业务/身份/eligible等待/健康/原MSP哨兵。RX历史余量debug单项82、command78、boot-pending86、boot-rollback86字，release422/422/398/400字；容量/栈/guard与告警阈值不变，完整PSP/MSP风险未关闭。
- 调度 `runs/qemu-scheduler/20261024-083837-contract-6784d3/`、`20261024-084025-contract-f46c12/` 两profile各13+1 PASS。兼容 `runs/regression/20261024_084015/` 六项PASS/两项SKIP，无硬件smoke；默认禁用F103 debug单列。
- F411 core release/debug `runs/build/20261024_083847_5b9f9b_f411-nucleo_release_mpu-probe/`、`20261024_083714_b083a4_f411-nucleo_debug_mpu-probe/` 仅构建，text114788/380156 B，静态段28072/28196 B。普通保护APP守卫与默认可信/Bench身份保持。
- 复核入口为 `runs/mpu-coreboot-audit/20261024-v1/audit.ps1`，保存源码/文档、ELF/map、组合回执与原FAIL，结果取summary.json。正常五任务main/BSP/构建身份、完整矩阵/预算/持续负载和F411仍待验收；只有N01关闭，未烧录，板上状态未重新核验。

## 2026-10-24 五域跨域读写矩阵回归

- 原 `runs/qemu-mpu/20261024-085647-4c4c67/` 第0项访存正确故障，但夹具MRS PSP记录0使own_ok=false，整组FAIL且只执行1项；原ELF/日志保留。改为读取当前SP，保持范围/权限/PC断言；085806-121f62的40次debug通过仍只作专项，不拼接全量。
- 最终宿主 `runs/host-tests/20261024-085816-aa98fb/` 248次执行/238个不同测试体PASS；085640-c1934f为格式整理前样本。新增三个测试检查选择器40项完整性/唯一性、规范解析与非法索引拒绝，不冒充CPU权限测试。
- 最终MPU debug `runs/qemu-mpu/20261024-090022-663041/`、release `runs/qemu-mpu/20261024-090445-1d7ca1/` 各24组/63次执行PASS；原23组保留，新增矩阵各40次独立进程、20读/20写。全部own_ok/memory_ok/valid为true，CONTROL3及实际源pid/栈、异常4/CFSR82/目标地址/精确指令PC一致；每profile24个ELF而非63个不同固件。
- 生产内核/APP/链接未改。本轮不重跑调度、多板或F411 core构建；按报告31已有13+1双profile、六构建/两SKIP、F411两profile逐项核对输入/ELF/map，仍匹配的结论只限各自相同输入，不计为新的执行或实机验收。
- `runs/mpu-domain-audit/20261024-v1/audit.ps1`复核完整元数据、原始输出、独立参数、ELF符号/反汇编PC及80行矩阵，保留源码/文档和原失败；判定取summary.json。K02.2的Q维度已覆盖，但正常APP/F411/其他矩阵/完整预算与长稳未完成，只有N01关闭，未烧录且板上状态未重新核验。

## 2026-10-24 真实 BSP 五任务链接审计回归

- layout release `runs/build/20261024_092931_48215b_f411-nucleo_release_mpu-layout/`、debug `20261024_093008_4a033e_f411-nucleo_debug_mpu-layout/` 仅链接通过，Flash 123296/375212 B、内核静态 RAM 27732/27848 B；五状态8940/908/624/276/516 B。原分区、栈/guard、权限和容量未扩，不计业务运行或完整预算。
- native core release `20261024_093113_a1725d_f411-nucleo_release_mpu-probe`、debug `20261024_093216_1ecf0f_f411-nucleo_debug_mpu-probe` 仅构建。宿主 `runs/host-tests/20261024-093306-f4bcc0/` 248次/238个不同测试体PASS；兼容 `runs/regression/20261024_093249/` 六构建PASS，两SKIP为F103 debug默认禁用/SkipSmoke，无硬件smoke。
- 完整检查 `runs/mpu-layout-audit/20261024-v1/checks-20261024-093559/` 通过三种layout ELF拒绝、一普通core到达stub正向对照、六配置拒绝及六报告损坏/地址越界拒绝。原ELF不被fixture改写；stub退出193和路径/参数独立验证，不计实际烧录。
- 原093202/093333/093440/093506四次验证器FAIL分别为未透传退出码、本地化换行判据、async返回流污染和汇总列表转换；保留脚本/日志/FAILURE.md，新成功目录全量重跑，不改写旧结果。相应runs/flash目录明确标记stub-only，无硬件操作。
- MPU报告32两profile24组/63次和调度既有两profile13+1仅复核输入/ELF及原始结果后复用；本批没有新执行QEMU。复核入口 `runs/mpu-layout-audit/20261024-v1/audit.ps1`，判定取summary.json，范围见报告33。
- 2.13链接审计卡取得证据，完整初始化/PSP/MSP、正常main/BSP实际执行、其他矩阵/持续负载/性能和F411仍缺；只有N01关闭，普通APP守卫保留，未触碰硬件且板上状态未重新核验。

## 2026-10-24 五域初始化预算回归

- 原 `runs/build/20261024_094802_7e3ddb_f411-nucleo_release_mpu-layout/` 因T缺static约束在链接前E0310失败；`094824_adfe68` 因stable实验开关未在实际ELF产生StackSizes而提取失败。保留源码/命令/哈希、后者ELF/map及空JSON，不计通过；修正约束并移除试验参数，不切工具链掩盖缺失。
- 新宿主 `runs/host-tests/20261024-094740-57df20/` 251次/241个不同测试体PASS，含三个const/运行期布局、填充/恰满/非法配置新测试体。
- 新MPU debug `runs/qemu-mpu/20261024-094840-a869ac/`、release `20261024-095256-0a8817/` 各完整24组/63次PASS；原10000次握手、六队列IRQ截止、40跨域、FP和三生产组合仍执行。RX单项debug/release历史余量82/422字，三组合分别均86/400字，不签收最坏峰值。
- layout release `runs/build/20261024_095037_303247_f411-nucleo_release_mpu-layout/`、debug `20261024_095145_7d00e4_f411-nucleo_debug_mpu-layout/` 仅链接通过，Flash123456/374320 B、内核静态RAM27732/27848 B；v2描述336 B，初始化头/填充与36864 B数据区逐字节核对。
- core release/debug `20261024_095242_58e093_f411-nucleo_release_mpu-probe` / `20261024_095312_746e5b_f411-nucleo_debug_mpu-probe` 仅构建；兼容 `runs/regression/20261024_095433/` 六构建PASS/两SKIP，无硬件smoke。原调度两profile13+1仅复核20项未变输入及ELF/原始结果后复用，不计新执行。
- `runs/mpu-image-layout-audit/20261024-v1/checks-20261024-095322/` 完整通过三layout烧录拒绝、一普通core到达stub正向对照、六配置和16描述/字段/旧版本拒绝；runs/flash/20261024_095334标注无硬件。审查入口为父目录audit.ps1/seal.ps1，范围见报告34及资源预算v1。
- 仅初始化数据子范围取得新证据，完整PSP/MSP/调用链/真实嵌套与运行水位、普通main/BSP实际执行、其他矩阵/持续负载/性能和F411仍缺；只有N01关闭，普通保护APP守卫保留，未触碰硬件，板上状态未重新核验。

## 2026-10-24 调用栈证据提取回归

- 宿主 `runs/host-tests/20261024-102241-28b5d0/` 原Rust251次/241个不同测试体及Python26用例PASS，fixture只组装/链接不执行。101745/101940分别为21/24项中间版本，不拼接最终结果。
- layout release `runs/build/20261024_101948_538e98_f411-nucleo_release_mpu-layout/`、debug `20261024_102031_24baf2_f411-nucleo_debug_mpu-layout/` 提取255/3292个有尺寸函数、1249/7860条调用边；17入口均无有限普通链结果，PendSV缺size明确保留，全部预算标记false。ELF与报告34对应profile哈希相同，不计运行验收。
- 默认layout `20261024_102731_188138_f411-nucleo_release_mpu-layout` 不传参数的stack_evidence=null；core release/debug `20261024_102539_7df9cb_f411-nucleo_release_mpu-probe` / `20261024_102709_337d89_f411-nucleo_debug_mpu-probe` 仅构建。兼容 `runs/regression/20261024_102250/` 六PASS/两SKIP，无硬件smoke。
- `runs/mpu-callgraph-audit/20261024-v1/checks-20261024-102741/` 原三拒绝/一stub正向、六配置/16报告拒绝完整通过；parameters另验新参数wrong-mode/missing-python。runs/flash/20261024_102752明确stub-only，无真实探针或烧录。
- MPU报告34双profile24组/63次、原调度双profile13+1仅核对85/20项未变实际输入、ELF和原始结果后复用，未新执行QEMU；静态工具测试不计CPU权限样本。依赖安装环境和两个wheel哈希由独立install.json保留，未改全局包。
- 复核入口为runs/mpu-callgraph-audit/20261024-v1/audit.ps1/seal.ps1，triage逐入口列未解PC，范围见报告35。完整PSP/MSP/异常嵌套、普通保护main、持续业务/性能及F411仍缺，只有N01关闭，未触碰硬件，板上状态未重新核验。

## 2026-10-24 汇编元数据与调用链复验

- 原宿主runs/host-tests/20261024-104527-25aa54的Rust251/241通过，但Python setUpClass因SVC分支误用target而零测试体执行/一错误，整体FAIL；保留原源码/哈希/日志。修正后runs/host-tests/20261024-104551-f7965d全量Rust251/241及Python31项PASS，不拼接失败结果。
- layout release/debug分别为runs/build/20261024_104650_e832c3_f411-nucleo_release_mpu-layout和20261024_104909_39975c_f411-nucleo_debug_mpu-layout，仅链接/提取。独立核对已分配节及八个汇编片段不改指令，DWARF/ELF匹配契约44/66条；有限普通链release3条/debug1条均有条件且不含完整异常上下文，三个完整预算验证位false。
- 新MPU runs/qemu-mpu/20261024-104630-f5b42e及20261024-105410-4dd993两profile各完整24组/63次PASS；原调度runs/qemu-scheduler/20261024-104640-contract-395e74及20261024-104919-contract-036a21两profile各13+1 PASS，contract_gaps=0。源码汇编变化后重新执行，未沿用旧QEMU输入。
- native core release/debug 20261024_105343_a6323a/105542_33e301仅构建；默认layout 20261024_105924_1d1cb8的stack_evidence=null。runs/regression/20261024_105702六可信兼容构建PASS/两SKIP，无硬件smoke。
- runs/mpu-asm-boundary-audit/20261024-v1/checks-20261024-105713完整通过三layout拒绝、一core到stub对照、六配置及16报告拒绝。runs/flash/20261024_105725_f411-nucleo明确stub-only，未调用真实探针/串口或烧录。
- 当前入口audit.ps1/seal.ps1核对输入/固件/map/原始记录与文档；完整范围见报告36。只有N01关闭，普通保护APP、完整PSP/MSP/真实嵌套、服务/故障矩阵、持续业务、性能/长稳及F411继续待验收，板上状态未重新核验。

## 2026-10-24 SP 写回与表分派回归

- runs/host-tests/20261024-112517-ed0c69的Rust251次执行/241个不同测试体及Python43项PASS。原111918的42项与112204的43项是不同中间输入，保留但不拼接最终结果；fixture不执行机器码。
- layout release runs/build/20261024_112535_32f5fd_f411-nucleo_release_mpu-layout、debug 20261024_112609_d22609_f411-nucleo_debug_mpu-layout仅链接/提取。两ELF与报告36字节相同，函数256/3293、无局部缺口210/3200、调用边1413/8933、表12/1；release BSP::take264 B为新增普通条件值，完整预算验证位仍false。
- 中间111935/112041模型在release因整数增长产生21个step-limit缺口，未填0；保守放宽后的112224/112305以及最终两图无该项。最终TX release仍有IT相关性缺口，debug RX仍有栈槽索引未解表，其他调用/真实嵌套不签收。
- native core release/debug 20261024_112711_ec242a/112748_82bc95仅构建；默认layout 20261024_113111_4e50e1的stack_evidence=null。runs/regression/20261024_112923六可信兼容构建PASS/两SKIP，无硬件smoke。
- runs/mpu-stack-flow-audit/20261024-v1/checks-20261024-112756通过三layout拒绝、一core到stub对照、六配置/16报告拒绝；runs/flash/20261024_112807_f411-nucleo标注无硬件，未调用真实探针/串口或烧录。
- MPU双profile复用报告36的104630-f5b42e/105410-4dd993，各24组/63次；调度复用104640-contract-395e74/104919-contract-036a21，各13+1。复核85/20项完整未变输入、ELF及原始结果，不写成新执行QEMU。
- 复核入口runs/mpu-stack-flow-audit/20261024-v1/audit.ps1/seal.ps1，独立表/映射/字节对照另存table_receipts.json；完整范围见报告37。只有N01关闭，普通APP、完整PSP/MSP/异常/服务/故障矩阵、持续业务/性能/长稳与F411仍待验收，板上状态未重新核验。

## 2026-10-24 IT 上下文与标志路径回归

- 原runs/host-tests/20261024-114055-fdf54e的Rust251/241通过，Python52项中一断言FAIL、无错误；初版负例的LS/CMP与HI仍足以界定表索引，错误预期unknown。保留当时源码/ELF/哈希/日志；保持unknown断言，用可能在LO路径跳过EQ比较的新负例重验，模型未为此改变。
- 新runs/host-tests/20261024-114202-27d3d6全量Rust251次执行/241个不同测试体、Python53项PASS；fixture只编译/链接，不执行。条件真值/标志写、坏IT、同调用点最大活跃栈等分别有断言，内部参数不另计测试体。
- layout release runs/build/20261024_114217_0a2662_f411-nucleo_release_mpu-layout、debug 20261024_114302_13dff4_f411-nucleo_debug_mpu-layout仅链接/提取，ELF与报告37逐字节相同；无局部缺口215/3200、表15/1。release TX取得128 B普通条件值，完整预算验证位false；debug RX栈槽索引仍未知。
- native core release/debug 20261024_114624_f42d1d/114722_31ef6c仅构建；默认layout 20261024_115043_4d23b0的stack_evidence=null。runs/regression/20261024_114915六可信兼容构建PASS/两SKIP，无硬件smoke。
- runs/mpu-it-audit/20261024-v1/checks-20261024-114730通过三layout拒绝、一core到stub对照、六配置/16报告拒绝；runs/flash/20261024_114740_f411-nucleo标注无硬件，未调用真实探针/串口或烧录。
- MPU双profile复核复用报告36的104630-f5b42e/105410-4dd993，各24组/63次；调度复用104640-contract-395e74/104919-contract-036a21，各13+1。85/20项完整独立输入、ELF及原始结果核对，不计本批新执行QEMU。
- 复核入口runs/mpu-it-audit/20261024-v1/audit.ps1/seal.ps1，table_receipts/it_receipts独立核对字节/上下文/目标和RX未解点；范围见报告38。只有N01关闭，普通APP、完整PSP/MSP/真实ITSTATE/异常/服务/故障矩阵、持续业务/性能/长稳与F411仍待验收，板上状态未重新核验。

## 2026-10-24 局部字与地址回绕回归

- 原runs/host-tests/20261024-121833-0555fd的Rust251/241通过，Python68项一失败：SP+4加0xFFFFFFFC实际回到SP，模型未回绕导致漏覆盖并错误给56 B。原源码/fixture/ELF/哈希/日志保留；修模型后未改反例或断言，新runs/host-tests/20261024-121924-638283全量Rust251次/241个不同测试体与Python68项PASS，fixture不执行机器码。
- 120439/120711/121115的66项及其layout/native/兼容/检查/default为中间输入；最终布局为runs/build/20261024_122033_9a4c76_f411-nucleo_release_mpu-layout和122131_49358b debug。ELF与报告38字节相同；局部无缺口215/3219、表15/22。debug RX/TX普通条件值1740/1588 B，不签收完整PSP/MSP或2 KiB余量；所有完整预算标记false。
- native core release/debug 20261024_122301_1b7483/122439_8df97d仅构建；默认layout 20261024_122758_a8722b的stack_evidence=null。runs/regression/20261024_122615六可信兼容构建PASS/两SKIP，无硬件smoke。
- runs/mpu-spill-audit/20261024-v1/checks-20261024-122447全量通过三layout拒绝、一core到stub对照、六配置/16报告拒绝；runs/flash/20261024_122458_f411-nucleo及预回绕121157目录均标注无硬件，未调用真实探针/串口或烧录。
- MPU双profile复核复用报告36的104630-f5b42e/105410-4dd993，各24组/63次；调度复用104640-contract-395e74/104919-contract-036a21，各13+1。85/20项实际独立输入、ELF及原始结果核对，不计新执行QEMU；68项工具测试不能代替CPU隔离。
- 复核入口runs/mpu-spill-audit/20261024-v1/audit.ps1/seal.ps1，table_receipts核对原始字节/目标与相同ELF，spill_receipts仅核对具体debug复制/比较/重载路径。完整范围见报告39，只有N01关闭；普通APP、完整资源/上下文/服务/故障/持续业务与F411性能/长稳仍待验收，板上状态未重新核验。

## 2026-10-24 MPU待办手册文档检查

- 执行 `powershell -NoProfile -ExecutionPolicy Bypass -File runs/mpu-todo-docs/20261024-v1/check.ps1`，检查UTF-8、25项N编号及仅N01关闭、8工作包/32个待办动作、N02-N25覆盖和129个本地链接/标题锚点；结果与文档哈希归同目录独立results子目录。
- 首次检查因PowerShell String.Split重载选择失败，未产生通过摘要；原检查器与原因保留为check-failed-split.ps1及FAILURE.md，修正拆分方式后完整重跑。中间摘要的mapped_pending_tasks误含已关闭N01，保留原样本并修正统计后再验；没有为消除失败更改文档门槛。
- 本次仅为文档一致性检查，不执行宿主固件测试、编译、QEMU、串口/烧录或实机验收；不新增RTOS运行PASS，不关闭N02-N25。板上状态未重新核验，README/TESTING及原验证报告不新增结果。

## 2026-10-24 首入口前缀与条件PSP回归

- 最终宿主runs/host-tests/20261024-131002-b46f19：Rust251次执行/241个不同测试体、Python78项PASS。原68项全保留，新增10项前缀/描述/条件合成正反例；GNU ARM fixture不执行CPU机器码。
- 最终layout为20261024_131046_801e4d release和131127_cf219e debug，五入口前缀/驻留8/8及148/32 B。RX/TX条件预留release452/212、debug1848/1696 B；debug条件余量168/320 B不是最终预算通过，原普通图未知回调保留，头绑定/运行峰值/完整PSP/MSP标记false。
- final-20261024-131045/commands.json归档正式入口：native core双profile仅构建，核对与报告39对应ELF相同；无Python默认layout仍stack_evidence=null并含独立现场描述；最终runs/regression/20261024_131259六构建PASS/两SKIP，无硬件smoke。layout因描述/保留引用变化不能声称整ELF相同。
- runs/mpu-entry-audit/20261024-v1/checks-20261024-131426覆盖三layout拒绝、一core到核验PATH stub、六配置/25报告拒绝；新增缺失现场符号及八字段变异。runs/flash/20261024_131436_f411-nucleo明确stub-only，退出193不计烧录；中间130404目录同样无硬件。
- MPU双profile复核复用104630-f5b42e/105410-4dd993各24组/63次、原调度104640-contract-395e74/104919-contract-036a21各13+1；完整85/20输入、ELF及原始结果核对，不记新执行QEMU。1300至1306的早期产物保留，澄清ordinary/条件现场假设表述后最终以新ID正式重跑，不拼接为新候选。
- receipts-final.json独立核对10入口原始prologue/驻留、现场描述/map、PendSV软件PSP40/104与MSP8 B及候选算术，不证明通用抽象模型/真实绑定/嵌套。audit.ps1/seal.ps1保存最终输入/固件/原始结果与源码/文档快照，结论与剩余门槛取报告40。只有N01关闭，普通APP守卫保留；未调用真实探针/串口/烧录，板上状态未重新核验。

## 2026-10-24 初始化绑定与首交接回归

- 新宿主runs/host-tests/20261024-132556-c30e5b：Rust253次/243个不同测试体、Python78项PASS。两个新增Rust测试通过实际生产trampoline核对typed回调/状态及同类型两镜像反序执行，不声称验证CPU/MPU。
- 原Q debug专项runs/qemu-mpu/20261024-132653-bff568为FAIL：五绑定行后MSP底部128 B哨兵检查失败，保留原ELF/日志和87份匹配源码快照。观察从register内部移到返回后阶段，原检查/8 KiB预算不改；新专项133021-5f5bc4通过。失败/修正register局部分配352/328 B另保存16 B，不因此断言完整MSP越界或已修复峰值预算。
- 新全量MPU Q debug 133114-e3c154、release 133548-651eb2各24组/63次PASS，87项输入；保留全部原用例、时钟/权限/协议及哨兵断言。五镜像描述/初始化头/TCB/基本帧和真实首R0/PC/头快照检查通过；40项负向预期/副本对照不是内核拒绝测试。
- runs/mpu-boot-binding-audit/20261024-v1/receipts-final.json核对10个地址。初次检查器在release无DWARF时失败，原脚本保留；最终debug核对typed DIE/low_pc，release明确该验证位false，另核对ELF入口和10字节具体回调ABI，不改变固件/构建profile/CPU断言。parser-checks.json的13项转录变异检查直接执行正式入口AST，分列计数。
- 生产与构建输入未变，报告40的layout双profile/core双profile/默认layout及131259六可信构建两SKIP仅复核复用；原调度104640-contract-395e74/104919-contract-036a21双profile13+1也只复核20项输入。未再次执行旧stub/flash检查，不触碰真实探针、串口或烧录。
- 本批复核/快照入口audit.ps1/seal.ps1归同一审查目录，原始证据及范围见报告41；只有N01关闭，不提升product-budget绑定/完整预算标记，普通main/BSP/服务/异常/持续业务/性能/长稳与F411仍待验收。板上状态未重新核验。

## 2026-10-24 Controls 预检反例与回归

- 先在未修内核时执行release boot-rollback：runs/qemu-mpu/20261024-135352-e03358保留原五拒绝后，case5缺LED却返回Ok(TaskIds)，期望InvalidResource，真实FAIL。原ELF/日志/87份源快照保留；修生产后boot_rollback.rs/health_io.rs哈希不变，不改断言迎合结果。debug专项135700-fddddf通过七拒绝/重试及原工作流。
- 最终宿主runs/host-tests/20261024-135531-16a37d：Rust256次/246个不同测试体、Python78项PASS。三新增Rust测试体直接复用Policy/Controls纯验证，参数组合不计额外测试体。
- 完整MPU Q debug 135858-95ddbf、release 140410-5fd56e各24组/63次PASS，87项输入；新七次预检失败均保持arena/TCB/服务/claim/等待/缓存/控制/启动状态，修正后直接注册且原协议/健康通过。
- runs/mpu-controls-preflight-audit/20261024-v1/formal-commands.json索引新layout/core双profile/默认layout及六构建两SKIP，兼容矩阵为runs/regression/20261024_141240，无硬件smoke。新layout text111000/359524 B，原分区/数据/栈/guard不变，整ELF改变；RX/TX条件预留不变，完整预算标记false。
- 同目录22项AST转录检查、双profile十绑定及十入口/现场/算术回执均通过，分列不作CPU或全模型证明。原调度104640-contract-395e74/104919-contract-036a21的20输入/ELF/原始结果复核后复用13+1，不计新执行。
- 新误烧录/配置/报告检查runs/mpu-controls-preflight-audit/20261024-v1/checks-20261024-141439仅用核验PATH stub，3layout拒绝/1core到stub、六配置/25报告拒绝，193不计硬件下载；runs/flash/20261024_141450_f411-nucleo明确标注HARDWARE_NOT_USED，原样本保留。audit.ps1/seal.ps1保存当前输入、原失败和外部原始证据，范围见报告42。只有N01关闭；普通main/BSP、完整预算/服务/异常/持续业务/性能/F411仍待验收，未调用真实探针/串口或烧录，板上状态未重新核验。

## 2026-10-24 待办手册一致性检查

- runs/mpu-controls-preflight-audit/20261024-v1/manual-checks.json记录手册1.47、架构与开发日志的UTF-8/133个本地文件链接检查，25张N任务卡的主责/依赖/交付/验收字段、16个K组和8个W工作包符合预期；只有N01关闭。此检查不验证全部语义或替代运行测试。
- 初版检查脚本含无BOM的中文字符串，Windows PowerShell按本地编码读取后发生语法错误；保留manual-checks-before-ascii.ps1，改为ASCII正则转义后重跑通过，未放宽文档字段或运行验收标准。
- 本次手册整理没有新增CPU测试或实机验收，不为文字变更烧录；原计划追踪、下一批任务卡和最终门槛不构成新的RTOS能力通过声明。

## 2026-10-24 显式 IRQ 配置与启动回归

- 宿主runs/host-tests/20261024-143001-04e4a7：Rust258次执行/248个不同测试体、Python78项PASS；2个新增测试复用生产IRQ纯校验，参数不另计测试体。
- 新debug专项143016-18de07及全量MPU Q debug143116-e99e71/release143537-0730ab通过；全量各24组/63次、87项输入。boot-pending验证9次配置拒绝无写入、成功改目标优先级及pending保留，原6/10配置/准备检查、绑定/首交接/FP/五worker与哨兵断言保留。
- 新layout release144052-bc8af4/debug144133-96be5f，text111396/362528 B、Flash127092/378288 B、内核RAM27732/27848 B；native core release144219-bc5de0/debug144240-85f240与默认无Pythonlayout144253-4c55f9仅构建。完整路径取runs/mpu-irq-policy-audit/20261024-v1/formal-commands.json。
- 多板runs/regression/20261024_144316六构建PASS/两SKIP，无硬件smoke。首次调度入口144436-contract-858ddf因未指定WSL、找不到Windows QEMU而ERROR，未编译/执行CPU；保留原脚本/日志，明确Ubuntu-24.04后新debug144602-contract-31f278/release144637-contract-2d14e3各13确定性+1闭环PASS，contract_gaps=0。只重跑剩余调度入口，已完成六构建输入另核对，不覆盖失败。
- 同目录30项AST转录检查（原22+新8）、双profile10绑定与10入口/现场/算术回执通过，不作CPU或通用预算证明。RX/TX条件预留452/212及1848/1696 B不变，全部完整预算标记false；release BSP::take在assert_failed/编译器outline路径保留unknown，不沿用旧264 B条件值。
- audit.ps1/seal.ps1核对当前输入/ELF/map/原始结果与外部证据，具体范围归报告43。没有执行flash入口、探针枚举、串口或烧录，未重验板上状态；只有N01关闭，普通保护APP/完整PSP/MSP/矩阵/性能/长稳/F411仍待验收。

## 2026-10-24 完整启动中断策略回归

- 宿主runs/host-tests/20261024-150149-4c57dd：Rust261次/251个不同测试体、Python78项PASS；新增3个纯策略测试体，逐位/参数不另计。
- 原debug boot-pending失败150213-10c421/150530-b8283e诊断出QEMU读FE/FF与F411策略F0/F0不符；fixture显式配置/回读，不放宽生产校验。150701-52d3b9在DebugMonitor使能读回断言失败，实际写MON_EN仍读0。三ELF/原始输出/各89份源快照保留，不改写PASS。
- 修正后专项151056-133399及全量debug151347-1c0d1e/release152516-b78b90通过；全量各24组/63次、89输入。支持状态17次拒绝、2次准备后复核保留配置/掩码/真实pending；DebugMonitor输出unsupported-required-F411，硬件格待F。原6/9/10检查、五镜像/业务/FP/哨兵断言保留。额外151951-2c6b08误用-Profile release实际为debug，不算release证据；正确release使用-Release。
- 新layout release153009-b8f8f9/debug153055-bdeaff：text113172/365608 B、Flash128868/381368 B、内核RAM27732/27848 B；18根、条件RX/TX及完整预算false状态保持。native core release153146-2971a3/debug153209-4e6650、默认无Pythonlayout153224-124995仅构建，默认stack_evidence=null。
- runs/regression/20261024_153247六可信构建PASS/两既定SKIP；原调度debug153416-contract-b26d61/release153447-contract-aa6775各13确定性+1闭环PASS、contract_gaps=0。正式命令索引归runs/mpu-interrupt-contract-audit/20261024-v1/formal-commands.json，均为本批新执行。
- 同目录43项AST转录、双profile10绑定及10入口/现场/条件算术核对通过；checks-20261024-153508另通过6配置/26报告拒绝，仅改生成ELF副本。旧v1 ELF先因缺新准备根拒绝，当前版本变异另验schema；不运行flash/stub。
- 详细范围与原始样本归报告44，audit/seal核对当前源码/ELF/map/原始输出及失败哈希。未触碰探针/串口/烧录，板上状态未重验；只有N01关闭，W01/W02、普通APP、完整PSP/MSP/矩阵/F411性能与长稳仍待验收。

## 2026-10-24 生产启动编排及阶段资源回归

- 宿主154850-f155ca中新增流程测试5过4失败，原夹具在不同const提升处错误假设指针身份相同；保存76份输入、失败EXE/哈希及原始日志，Python未执行，不记全量PASS。改为记录BSP实际返回引用并核对传递/内容，不修改生产策略来迁就断言。
- 新runs/host-tests/20261024-154945-5bdac7：Rust270次/260个不同测试体、Python78项PASS；新增9个真实编排+host doubles测试，仅覆盖成功顺序/阶段结束及7个错误截断，不外推硬件或ARM回滚。
- 新layout release155108-107545/debug155152-531f7d，text113820/368296 B、Flash129516/384056 B、内核RAM27732/27848 B；20根保留正常initialize/run。四序言核对得到40/96和40/48 B，阶段局部80/144与696/1088 B不含完整链/父帧/异常，不是总上界。未解PC按根导出并保留null，完整预算/运行峰值仍false。
- native core release155239-12e6ea/debug155301-af4426、默认无Pythonlayout155314-15dbf2新构建通过但未硬件执行；runs/regression/20261024_155338为6 PASS/2既定SKIP。原调度debug155503-contract-97518d/release155537-contract-da9ac0各13+1新执行，contract_gaps=0；路径索引归runs/mpu-protected-startup-audit/20261024-v1/formal-commands.json。
- MPU Q debug151347-1c0d1e/release152516-b78b90逐项89输入/ELF/原始结果未变，仅复核复用旧24组/63次；不包含新protected_startup或生产main，不记新编排CPU验证。旧43项转录/双profile绑定回执也只复用，DebugMonitor仍待F411。
- 新10入口/现场/条件算术及四包装字节回执通过；checks-20261024-155859另通过6配置/28报告拒绝，新增缺run/initialize两项，仅变异生成副本，不运行flash/stub。详细原始证据及缺项归报告45，audit/seal检查当前输入/ELF/map/原始输出与失败哈希。
- 未枚举探针、打开串口或烧录，板上状态未重验；只有N01关闭，普通APP守卫保留，W01/W02、完整PSP/MSP/异常/服务矩阵、新入口CPU/F411性能及长稳仍待验收。

## 2026-10-24 同一生产启动的 QEMU 七参数

- 新宿主runs/host-tests/20261024-164653-fcdf40为Rust273次/263个不同测试体、Python78项PASS；3个新增selector测试不模拟硬件保护。
- Q编译失败164851-a3cf08/165001-83b0b5分别为测试cfg括号和寄存器算术类型错误；各92份输入/原始编译输出保留，无新ELF/CPU行，不算MPU运行失败。修正后debug专项165303-507ccf七参数、初版完整debug165732-95f1d4为25组/70行通过；加强回执总数/冲突后保留上述中间样本并重新完整执行，不覆盖原记录。
- 最终MPU debug170515-fb99ce/release171137-c66c09各25组/70次/92输入PASS，新执行。7新参数由同一启动ELF/新进程分别运行：两正常/pending路径完成原16步协议、Bridge/两RPC和健康/身份/栈断言；5种实际启动停止验证生产来源/真实错误、全部14336字arena未改、无APP/策略/claim/wait/控制/watchdog发布和tick推进。
- 新组无保留actor，APP1-5/members62；旧组合APP2-6保留。Q先读回8位优先级并显式描述Q模型，未改产品4位策略/MPU。预期停止后退出不代表稳定10秒停机或物理watchdog复位；MSP哨兵/cached阈值不是完整预算。
- runs/mpu-startup-cpu-audit/20261024-v1保存当前AST原43+新58项转录检查，以及boot-pending/新startup各双profile五绑定的ELF/DWARF或实际回调ABI核对；不计额外CPU进程。旧DebugMonitor不可刺激格仍明确待F411，不由新组掩盖。
- 生产src/原生完整输入及独立调度20输入未变，报告45的layout/core双profile、默认layout、6兼容构建/2SKIP及调度双profile各13+1只复核复用；20根/四包装局部/未解账、6配置/28报告拒绝也不记新执行。新Q输入已变，未继承旧89输入PASS。
- 原始目录/范围归报告46，audit/seal核对当前及中间源码/ELF/原始输出和失败哈希。只有N01关闭，普通APP守卫与完整预算/矩阵/压力/F411性能和长稳仍保留；未枚举探针、串口或烧录，板上状态未重验。

## 2026-10-24 最终启动提交的九种晚期拒绝

- 原debug样本runs/qemu-mpu/20261024-175218-d721fd保留旧实现：前七参数通过，参数7注入PRIMASK1后首次SVC升级HardFault，exception3/CFSR0/HFSR0x40000000，实际FAIL；未执行8-15。原92份输入、ELF与日志原样保存，不覆盖为修复后结果。
- 修复后专项175432-1d4623十六参数通过，当前宿主175535-cee729为Rust277次/267不同测试体、Python78项PASS。首轮完整Q debug175549-bca2d5/release180026-b5dd0e各79行通过；收尾发现target-dir变量被启动回执覆盖，分别保留92份输入及原ELF/日志为中间样本。修正变量后最终debug181440-8586d0/release181921-dfe730各新执行25组/79次/92输入PASS，实际构建参数全部仍在runs内，不复用旧脚本结果或删除既有根目录缓存。
- 新九参数实际修改掩码/SVC/时钟/额外IRQ，先验证只读最终预检及无修复，再调用真实arm停止；已发布五任务/服务、两UART claim和watchdog启动1保留，调度未启动且tick/switch/feed为0、五初始化头与真实pending未改。不是无发布回滚或10秒稳定停机；Q8位/测试I/O与F411差异保留。
- runs/mpu-startup-commit-audit/20261024-v2归档43+95项当前AST转录、boot-pending/新启动各双profile五绑定、新ELF20根/四局部帧/条件算术、未解账及6配置/28报告拒绝；v1保留本批宿主/native/调度实际命令和中间Q回执。run局部48/112 B、initialize40/48 B，不是完整8 KiB预算，所有完整/峰值标记仍false。
- 原生layout/core双profile、默认无Pythonlayout本批重新构建；runs/regression/20261024_180805为6PASS/2既定SKIP；调度180929-contract-102118/181000-contract-788603双profile各13+1新执行、gaps0。DebugMonitor仍明确unsupported-required-F411，未把构建或Q输出当实机。
- 结果/源码与固件哈希归报告47及audit/seal；只有N01关闭，普通APP守卫保留，完整资源/矩阵/实际BSP/F411性能和长稳仍待验收。没有探针枚举、串口或烧录，本批不继承旧硬件授权。

## 2026-10-24 首故障最小记录及有界输出

- 原样本runs/qemu-mpu/20261024-185141-e922fb因测试函数类型token及forbid-unsafe父模块编译失败，99份输入/编译输出保留，无ELF或CPU行。185322-2428dc参数0通过、参数1因夹具把硬件压栈错误预期为普通访问0x92而FAIL，实际0x10；保留99份输入/ELF/2行日志，修正为精确MSTKERR/未知MMFAR/坏SP，不接受任意fault。
- 185437-bd420b六参数专项通过，保存99输入/ELF；加强实际LOG_LOCK借用仍持有及MSP哨兵后，当前host185702-f032f4为Rust289次/279不同测试体、Python78项PASS，新debug185717-333685/release190207-ae4852各完整26组/85次/99输入PASS。
- 六参数使用真实MPU/异常/记录/生产log及锁、有界算法，核对UsageFault、guard压栈失败、TASKS/LOG_LOCK实际持有时HardFault/FORCED及禁用/永久忙输出；首记录先发布、字段有效位/PC正确、后续claim不可覆盖，tick/feed0、MSP区间及128 B底部哨兵保持。忙模型严格4,194,304次状态读取且返回，实际Q RCC禁用时0读/0写；不等同F411 UART、10秒停机或实际watchdog复位。
- 新layout/core双profile及默认layout重跑；兼容runs/regression/20261024_190933为6PASS/2既定SKIP，调度191056-contract-253434/191127-contract-065777双profile各13+1、gaps0。43+95+39当前AST转录、两组双profile绑定、20根/局部/条件回执、76 B目标BSS及6配置/28报告拒绝分列通过，不算CPU测试。
- 回执初版名字筛选误含Default候选，原文件/脚本保留，76 B/地址/BSS断言不受影响；fault-receipts-v2采用精确模块边界。新故障Rust入口局部240/544 B仍非完整预算，所有完整/峰值标记false；原始目录/源码/ELF/map/日志及范围归报告48和runs/mpu-fault-record-audit/20261024-v1的audit/seal。
- 只有N01关闭，N19/W01/W03及普通APP、完整资源/矩阵/F411性能/长稳仍待验收，DebugMonitor仍unsupported-required-F411。未枚举探针、打开串口或烧录，板状态未重验，未继承历史硬件授权。

## 2026-10-24 真实IRQ嵌套及完整寄存器恢复

- 原专项194900-41d92d/195244-ce22e7分别在参数1/3误判尚未执行入口的初始帧应已有运行期填充，保存各102份输入、ELF和原始失败；后者具体pid2/PSP20019FE0/32 B基本初始帧。夹具按实际xPSR和初始化状态区分后，195607-7a97fb四参数通过，增加强制首SysTick pending覆盖初始尾链，不改生产现场实现。
- 当前host200303-310221为Rust295次/285不同测试体、Python78项PASS；debug200316-2d9a22/release200823-e41b84各完整27组/89次/102输入PASS。四参数各两任务64轮、各65运行期IRQ，debug/release嵌套133/131次，Handler来源拒绝266/262次，FP初始观察2/1次，完整寄存器与MSP恢复、CFSR0及128 B测试哨兵均符合断言。
- 当前AST原43/启动95/故障39/IRQ43转录通过，双profile原始帧差32/36/104/108 B、向量53/8 B手工前缀/BL目标和五组模式回执通过。ELF检查器首版遗漏MCLASS模式失败，保留原脚本/错误记录；修正检查器后通过，不修改CPU样本。
- native/兼容/独立调度因完整输入未变仅复核报告48输入及既有原始产物，不记新执行；当前证据与失败、源码/ELF/日志哈希见报告49及runs/mpu-irq-context-audit/20261024-v1的audit/seal。
- 本组不验证物理USART、F411四位优先级、完整嵌套/服务/来源/故障或栈峰值。普通APP守卫保留，只有N01关闭；未枚举探针、打开串口或烧录，实机仍待验收。

## 2026-10-24 首SVC校验链具体资源依据

- 首版检查器因按十进制字符串比较Capstone十六进制立即数而拒绝原子帧分配；保留v1脚本/错误记录，改为结构化操作数比较。中间脚本/结果原样保留，正式final结果另生成，不修改固件、自动图或接受条件。
- runs/mpu-bootstrap-stack-audit/20261024-v1/review.ps1的14条检查/反汇编命令通过；30项控制含两profile完整子链正向及缺失/错误具体依据、未知边/函数/成本、递归、哈希、表项/分配、不返回叶和现场描述拒绝，分列不计新宿主/CPU执行。
- 同一native release/debug的校验软件链上界分别56/428 B，核对11/31函数及2/3份具体合同；基本/扩展首SVC局部增量100/172 B与472/544 B。包含失败/调试检查，独立合成核对；不是完整MSP、测得峰值或F411水位。
- 本批未重新执行H/Q/native/调度；完整当前输入与报告49审查包/原始产物核对后复用host200303-310221、Q200316-2d9a22/200823-e41b84以及报告48native/兼容/调度原范围，不加总为新执行。当前源码/ELF/图/反汇编及失败、完整依据归报告50和本批audit/seal。
- 只有N01关闭，W01/N03/N18/N22及普通APP、完整资源/服务/异常矩阵、F411性能/业务/长稳仍待验收；未枚举探针、打开串口或烧录。

## 2026-10-24 启动提交父链与阶段合成

- runs/mpu-start-parent-audit/20261024-v1/review.ps1记录的18条检查/反汇编命令通过；41项控制覆盖正向阶段值、未知/递归/成本、父边/少计驻留、原子表/分配/缺口以及终末SVC/自循环/SP和scheduler调用拒绝，不是新增宿主/CPU执行。保留初始和加强父帧检查后的中间结果，正式结论取final回执，本批无未解释失败。
- 原release kernel普通根256 B/25函数重新核对，debug七个缺口由一项旧u8读依据及六项新增具体依据解释，普通根1120 B/178函数。首SVC父帧112/264 B，计入旧校验子链/硬件后基本与扩展分别212/284和736/808 B；从run入口计提交阶段最大304/1232 B，独立算术核对。
- 运行源/宿主/Q夹具/正式脚本未变，H/Q/native/独立调度未重跑；完整输入和报告50/49/48相应原始产物核对后复用。原自动图及完整预算/峰值标记不改，当前源码/ELF/图/反汇编/回执哈希归报告51和本批audit/seal。
- 初始化/注册此前返回、成功MSP复位后的旧父帧与后续pending交接互斥；更早Reset/main、各阶段异常、完整运行期/PSP和F411水位仍缺，不能据局部阶段值签收8 KiB。只有N01关闭，普通APP及其他门槛保留；未枚举探针、打开串口或烧录。
