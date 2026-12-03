# CortexOS 测试文档

## 1. 文档目的
- 固化测试范围、测试环境、通过标准与当前状态。
- `TESTING.md` 只记录规范化测试结果和最近结论摘要，不记录排障时间线。

## 当前验收索引（2026-12-02 终签）

- **[CortexOS v1.0 最终架构与工程状态](docs/dev/CORTEXOS_V1_ARCHITECTURE_AND_STATUS.md)**（2026-12-03 汇总）：原生 MPU 首版最终架构、配置矩阵、内存布局、静/动态资源预算、N22 物理时序、故障隔离与后续演进边界总览。
- **[原生 MPU 首版最终验收与 N25 终签报告](docs/dev/MPU_FINAL_SIGNOFF_REPORT_2026-12-02.md)**（总账 `runs/n25-final-signoff/20261202-v1/candidate_acceptance_ledger.json`、工作表 `case_acceptance_worksheet.json`，1,605 份实存文件哈希 0 漂移）：
  - **结论**：**满足冻结手册（`MPU_IMPLEMENTATION_TODO.md` §10）限定的原生 MPU 首版验收**（24/24 必选 N 条目关闭，`N14` 及 CNC/Fake Bridge 单列 **`OPTIONAL`**）。
  - **冻结候选**：168 份生产源零漂移 — 普通 Release `3F158DE1`、普通 Debug `569F04B6`、计时 Release `71F52ACA` + 44 份同源派生探针镜像。
  - **离线矩阵**：86 套件 / 813 宿主测试 PASS、双 Profile 调度契约 PASS（0 差异）、464/466 QEMU MPU 运行 PASS（含 14 项 10,000 次交错压力双 Profile；2 项保留失败如实留痕）、7/7 多板与 Bench 构建 PASS、双配置静态栈预算（Debug MSP `7,848 B` / Release `4,304 B`）。
  - **F411 实机矩阵**：N22 路线 1 物理时序（`77.93 μs / 80.88 μs / 8,458.87 μs`，419,049 SVC + 三运营商 NTS+LSE）、`K13.1` 1 小时耐力（`3,600 s` / `29,676 STAT` 零错）、Release 同周期 MSP（`3,096 B`）、控制引脚（`164815`/`164914`）、192/193 B 组帧恢复（`165023`/`165030`）、双停喂看门狗 IWDG 复位恢复（`172150`/`172259`）、5 角色栈采样（`172406`，条件物理最长轮 `≤ 2,795.49 ms`）、Debug `569F04B6` 60 s 基线 + 真实串口背压与 MSP（`174436`，MSP `6,620 B` / TX PSP `1,584 B`）、43/43 格故障隔离/≥10 s 停机/IWDG 复位/诊断边界 + 1/1 `context-probe`（`closeout-v3`）。
  - **板上终态**：普通 Release `3F158DE1` 已恢复并通过全 Flash 回读（`123,592 B`）、严格启动冒烟（`20261202_190657_62867e`）与收尾在线 5 命令复核（`20261202_193321_bb566f`，`uptime=1610252ms`, `feeds=6415`, 0 错）。
- **[N22 路线 1 完整物理时序报告](docs/dev/N22_ROUTE1_TIMING_REPORT_2026-12-02.md)**：四类 HIL、三运营商 RFC 8915 NTS+LSE 标定、ARM ELF 未包络静态周期上界与精确有理数物理换算全套证据。

## 历史验收索引（2026-11-14）

- [发布观察器完整资源准入](docs/dev/MPU_SVC_PUBLICATION_RESOURCE_2026-11-14.md)：MSP7824/4296 B、支持阶段增量16/60 B、静态增量4092/4096 B及五任务PSP满足原限额；143项拒绝、八组屏蔽包装器比较、正式入口178项、新字段12项/PS11组与历史ABI重放通过。未新增实机性能或负载结果，75%保持。

- [发布阶段周期观察器](docs/dev/MPU_SVC_PUBLICATION_OBSERVER_2026-11-14.md)：完整宿主711项、QEMU双profile四次定向CPU运行、实际ELF读回12项及PS回执11组通过。新测量候选使用原填充字节，局部RAM/保存帧增量0，普通Release重建仍为D459；完整资源准入及新候选负载待验，未签物理时延，75%保持。

- [F411独立网络参考](runs/mpu-network-reference-f411/20261114-v1/NOTE.md)：当前39FBFD单次四审查/四窗口/双网络标记及原始重放通过，得到当次条件平均CPU84.778644至85.876177 MHz；六个损坏控制拒绝。双完整Flash及普通D459默认五命令恢复，未转签瞬时/历史性能，75%保持。

- [网络参考正式入口](runs/mpu-network-reference-integration/20261114-v1/NOTE.md)：新16项/编排8项/实际PS19组合通过，原CTS21及双profile计时178项通过。显式同CAPTURE双参考与普通恢复离线就绪，无新设备或网络执行；物理校准/性能未签，75%保持。

- [计数与网络参考夹取契约](runs/mpu-network-counter-contract/20261114-v1/NOTE.md)：当前39FBFD完整ELF/资源准入绑定，11项离线通过，覆盖原审查、误差、合法回绕及伪圈/停计数/复位/错序拒绝。旧两包仅重放，无新网络或设备实验；原入口接入及物理适用性仍开放，75%保持。

- [独立网络参考可用性](runs/mpu-network-clock-feasibility/20261114-v1/NOTE.md)：两次原生及两次原始NIST查询成功，16项离线拒绝控制通过。本次QPC/参考秒条件区间约0.99628845至1.00373101，完整网络路径计入。没有MCU读数，不校准历史性能；正式入口接入、漂移适用性及范围外成本仍开放，75%保持。

- [SVC冻结闸门对照](runs/mpu-timing-gate-reconciliation/20261114-v1/result.json)：四类原统计高值操作为6/19/22，独立8052周期仍无操作标签。仅跨度的100 us频率下界为80.53 MHz；完整物理换算与范围外成本仍未接受，四种未知边界拒绝。未改内核、原端点或门槛，无新CPU/设备实验，75%保持。

- [当前Idle空桶适用性](docs/dev/MPU_CURRENT_IDLE_APPLICABILITY_2026-11-14.md)：D459/39FBFD实际ELF及各156输入核对，静态配置不登记软件定时器，实际Idle空路径不进入分发临界区。四类冻结记录空桶符合配置；九项未变组件宿主用例复用、八个损坏控制拒绝。不是零微秒测量，不改原始标志/历史FAIL，不关闭N条目，75%保持。

- [日志队满冻结统计](docs/dev/MPU_TIMING_CTS_F411_2026-11-14.md)：39FBFD完成84命令、允许诊断丢弃3次及95484次SVC冻结采集。原93名义us、独立8052周期、屏蔽88名义us、就绪相关6263名义us；原始指标/串口/CTS/双Flash重放一致，普通D459默认5命令恢复。同ELF四类数据累计424847次SVC；原物理尺度/未包围成本及完整签收仍开放，75%保持。

- [CTS完整串口负载与字段对齐](docs/dev/MPU_TIMING_CTS_RESET_REASON_2026-11-14.md)：同一39FBFD测量候选20批/80命令、诊断丢弃0→3，健康/采样11/10通过；父校验reset文本误作uint而未读取冻结统计。已修复，21项及真实记录离线重放通过；普通D459完整Flash/默认5命令恢复。原failed保留，完整计时采集待补，75%保持。

- [运行中CTS正式采集与字节修复](docs/dev/MPU_TIMING_CTS_INTEGRATION_2026-11-14.md)：新集成19项、原178项、PS守卫30组合及两种门控各9项通过。一次F411取得四个CAPTURE检查及CTS建立/保持/恢复，主机CRLF门控失败后停止，普通D459全Flash/默认5命令恢复。字节修复已离线通过，修复后实机待补；不签队满计时，75%保持。

- [测量候选运行中CTS事务](docs/dev/MPU_TIMING_CTS_TRANSACTION_2026-11-14.md)：固定39FBFD事务15项离线通过，原CTS规则19项/事务14项回归通过；无接口OpenOCD执行生成Tcl。不请求停核或写FPB/freeze，正式窗口/门控/负载集成及测量候选日志队满实机待完成，75%保持。

- [当前Debug真实背压](docs/dev/MPU_CURRENT_DEBUG_BACKPRESSURE_2026-11-14.md)：70项离线及20个实际PS守卫组合通过；033E新epoch单次采集201 B请求大于125 B可用，双快照一致，TX/MSP水位1584/6620 B在原界内。新基线376、正式372 STAT通过，完整事件/负载/Flash重放及四拒绝控制通过；D459全读回/默认5命令恢复。无生产/新构建/Q/小时，N03相关资源现场补齐，物理时序及完整关闭仍开放，75%保持。

- [控制剩余边界补齐](docs/dev/MPU_CONTROL_ENDPOINTS_2026-11-13.md)：14项离线检查、D459的PWM100/越界拒绝保持/非法LED保持/PWM0恢复四状态64组实际引脚通过；双全Flash及独立默认5/5通过。累计112组，原PWM50和完整专项FAIL仍保留；无生产/烧录/复位变更，不替代完整N13，75%保持。

- [读回对照与实际引脚](docs/dev/MPU_CONTROL_READBACK_2026-11-13.md)：既有暂停全读回匹配124160 B、独立默认5/5恢复；显式暂停来源选项14项离线通过。当前候选LED关/开/翻转和PWM0共48组实际数字引脚通过，PWM50双电平覆盖失败停止，后四状态未到；不以新增诊断扩大冻结门槛，无生产/烧录/复位变更，75%保持。

- [控制引脚补验停止点](docs/dev/MPU_CONTROL_PAD_F411_2026-11-13.md)：正常D459新增显式入口，13项离线通过；两轮实机在初始Flash核对停止，第二轮124160 B中8 B不同，八状态尚未采样。原失败完整保留，无新生产/烧录/复位/停核请求，75%保持；下批先定位两处word的读取差异。

- [同调用独立周期实机](docs/dev/MPU_SVC_SAMECALL_F411_2026-11-13.md)：39/2804/27/10周期守恒，独立范围外本次76周期；最大值未刷新仍可还原同调用R4/R1。十项损坏副本拒绝及双Flash重放一致，严格NUL横幅FAIL保留，普通D459默认恢复。取证缺口退出，非通用尾部上界/物理性能签收，75%保持。

- [同调用独立周期准入](docs/dev/MPU_SVC_SAMECALL_ADMISSION_2026-11-13.md)：显式ObserverCost读取39FBFD同一次R4/R1，8 B/17寄存器独立协议与默认52 B/16项分开。30项通过，历史三份转录一致；无生产/CPU/设备操作，新模式实机待执行，75%保持。

- [新观察器四站点实机](docs/dev/MPU_SVC_OBSERVER_F411_2026-11-13.md)：39FBFD一次真实观察105/2510/255/10周期守恒，52 B/PSP/权限和原增量匹配，十项损坏副本拒绝；完整双Flash回读。严格1 NUL横幅FAIL保留，普通D459独立默认五命令恢复。370非独立观察器之外成本，完整微秒仍开放，75%保持。

- [新观察器精确诊断准入](docs/dev/MPU_SVC_OBSERVER_ADMISSION_2026-11-13.md)：39FBFD的健康线程/End/BX及52 B帧完成绑定，原32 B窗口新最大值和旧owner独立检查；固定D459新回执仍核对156来源。最终71项通过，历史两份span原始字段一致；无设备操作，实机观察待执行，75%保持。

- [独立观察器实际边界](docs/dev/MPU_SVC_OBSERVER_BOUNDARY_2026-11-13.md)：双profile全部五条发布器路径、16组离线控制通过；精确定位DWT读点和未覆盖前后缀，旧44 B/旧站点不能转签。正常跨度名义余量380周期，完整时延仍待边界/时钟证据，无新CPU或设备操作，75%保持。

- [独立SVC观察器三类F411负载](docs/dev/MPU_SVC_COST_F411_2026-11-13.md)：329363次SVC，原最大93/92/93名义us，独立观察96/94/95名义us；真实UART背压完成，测量候选日志队满仍待验。两次严格NUL横幅FAIL保留，最终普通D459默认五命令通过。原端点/阈值不变，物理换算及完整成本继续开放，75%保持。

- [独立SVC观察器资源准入](docs/dev/MPU_SVC_COST_RESOURCE_2026-11-13.md)：新测量双profile完整受支持MSP为7824/4296 B，阶段增量16/60 B，五角色PSP未增加；原8192 B/64 B/4 KiB门槛通过。143项资源拒绝控制和正式双profile178项通过，八组固定屏蔽包装器比较通过；无新构建/QEMU/实机，不签物理性能，75%保持。

- [SVC成本离线集成](docs/dev/MPU_SVC_COST_INTEGRATION_2026-11-13.md)：710项宿主来源匹配复用、8次MPU QEMU、92项新旧数据检查及12项实际输出判读控制通过；旧三类实测指标重放一致。普通ELF相同，新计时RAM增量4092/4096 B、窗口32 B；局部汇编通过，完整MSP及正式资源准入待完成，无新实机，75%保持。

- [SVC成本布局原型](docs/dev/MPU_SVC_COST_LAYOUT_2026-11-13.md)：宿主11项、ARM对象布局与5条本地路径核对通过；原32 B窗口可声明偏移30的16位字段。未集成、未执行ARM，完整MSP/链接预算及自有尾部成本待验，不签性能，75%保持。

- [当前内存余量](docs/dev/MPU_CURRENT_MEMORY_RESERVE_2026-11-13.md)：033E/D459内存容量、条件栈包络及保留余量子项接受；当前原始资源记录重放一致，不签N03整体/时间。计时Release的4096 B静态增量已到原上限，不直接追加观察器状态；75%保持。

- [严格启动字节诊断](docs/dev/MPU_STARTUP_BYTE_DIAGNOSTIC_2026-11-13.md)：显式D459诊断的21检查通过；一次复位51块394 B/11行重放及7拒绝控制通过，本次未复现NUL，旧失败保留。默认无复位五命令回归通过，当前普通D459；未关闭原因/时延，75%保持。

- [当前SVC四站点实机](docs/dev/MPU_CURRENT_SPAN_F411_2026-11-13.md)：入口100/原周期区间2511/尾段226/最终返回10，单次分段守恒，10拒绝控制通过。严格启动横幅FAIL保留，D459独立默认五命令恢复通过；未签全服务成本和物理微秒，75%保持。

- [当前6F8B尾段与Idle范围](docs/dev/MPU_CURRENT_SVC_TAIL_F411_2026-11-13.md)：单次冷SVC尾段220活动周期，原生现场/清理重放及10拒绝控制通过；严格恢复因NUL横幅FAIL，独立D459默认五命令恢复通过，二者分列。当前两ELF无回调Idle适用性及4拒绝控制完成，不重复补空桶；物理性能未签收，75%保持。

- [当前D459 CTS实机](docs/dev/MPU_CURRENT_CTS_F411_2026-11-13.md)：原50秒保持下诊断队列8/8、允许丢弃4、可靠丢弃0；全轮80命令及健康进度通过，前后Flash与暖恢复通过。原响应/流水/帧/截止账重放及10拒绝控制通过。当前日志队满子项已有F证据，非微秒或完整资源签收，75%保持。

- [D459 CTS准入](docs/dev/MPU_DEFERRED_CTS_ADMISSION_2026-11-13.md)：实际Idle下半字站点与布局重绑，最终50项及16组合守卫通过，旧三站点对照保留。新60秒/516命令基线通过；首次实机在开串口前因遗漏的镜像守卫拒绝，未施加CTS，修复后未重试，D459无复位五命令通过。日志队满仍待验，75%保持。

- [Debug Idle实机资源](docs/dev/MPU_DEBUG_IDLE_F411_2026-11-13.md)：033E单次命中0803B1B2，MSP原始/缓存6620 B，条件静态界7824 B，双读及恢复通过；五任务PSP观测均在当前条件界内。两段60秒/732命令、原始账重放及8拒绝控制通过，D459恢复和192字节最大行通过。完整资源/物理性能仍待验，75%保持。

- [Debug Idle资源停点](docs/dev/MPU_DEBUG_IDLE_RESOURCE_2026-11-13.md)：精确033E的原生停点、所有权及单次采集路径已实现；实机负载通过，采集在写前因十六进制owner格式拒绝，未取得MSP水位。格式修复后12项/23次无设备Tcl通过，普通D459五命令恢复。新实机采集仍待验，75%保持。

- [当前Debug采集拒绝](docs/dev/MPU_DEFERRED_DEBUG_RESOURCES_2026-11-13.md)：033E默认通道/192字节最大行及两个60秒压力负载通过；资源halt在SysTick内遇MSP可变借用，原解码器拒绝且未重试，不签Debug水位。两次严格横幅失败保留；最终D459默认通道五命令恢复通过。下一批须先完成确定性采集边界及清理控制，基线75%保持。

- [D459长稳与资源](docs/dev/MPU_DEFERRED_ENDURANCE_2026-11-13.md)：一小时3601776 ms、7691批/30764命令、各729健康/采样通过；原始流水/帧/发送账一致。原进程未中断或重启；同周期资源MSP原始/缓存3096 B，静态界4264 B，无复位五命令通过。当前Debug、物理时基/完整性能及最终签收继续开放，基线75%保持。

- [当前候选三类负载](docs/dev/MPU_DEFERRED_LOAD_METRICS_2026-11-13.md)：6F8B正常/错误/背压共326954次SVC，名义最大93/91/93 us，已观测mask最大92 us，四任务响应最大7480 us。错误8场景和背压129批完成，日志满仍缺；新增原始传输/Flash及10拒绝控制复核通过，普通D459恢复。物理性能与完整资源仍开放，基线75%保持。

- [当前候选F411实测](docs/dev/MPU_DEFERRED_F411_RESULTS_2026-11-13.md)：D459正常启动/恢复通过；6F8B正常负载107515次SVC名义最大93 us、已观测mask最大86 us、四任务响应最大6697 us。两种失活IWDG恢复及五任务采样通过，原始数据重放一致。最后为普通D459；物理时基/其余负载/完整资源继续开放，基线75%保持。

- [D459健康与采样准入](docs/dev/MPU_DEFERRED_HEALTH_ADMISSION_2026-11-12.md)：精确D459的看门狗90项、采样19项离线通过，错误同前缀站点、旧epoch及未绑定CTS拒绝；原174/92项与506预算输入复核复用。没有新实机结果，75%保持。

- [最新候选尾段准入](docs/dev/MPU_DEFERRED_TAIL_ADMISSION_2026-11-12.md)：6F8B/D459精确配对的19/14/17/42共92项离线检查通过；旧219/220周期分别重放，原174项及506预算输入匹配。新候选实际周期/普通启动仍待验，基线75%保持。

- [当前计时准入记录](runs/mpu-deferred-f411-admission/20261112-v1/closeout.json)：实际双 profile 计时 ELF 离线 174 项通过，190 测试输入/506 预算输入匹配；普通 D459 烧录在 SWD 打开时失败，未进入计时采集。F411 收益仍待验，18/24（75%）不变。

- [通道优先级快照按需读取](docs/dev/MPU_DEFERRED_CHANNEL_PRIORITIES_2026-11-12.md)：四候选通过宿主706项、完整MPU双profile各175次CPU、压力30次与计时钩子4次、调度双profile及七兼容构建；条件资源预算和255拒绝控制通过。普通MSP仍7824/4264 B，F411收益及当前候选完整验收待完成，原端点/阈值与18/24（75%）保持。

- [单次串口字节诊断](docs/dev/MPU_SERIAL_BYTE_DIAGNOSTIC_2026-11-11.md)：默认关闭的新读取路径通过177项聚焦检查；一次B8F实机462621 B/9827块/3070行重放一致、126批/504 STAT完成，未出现畸形行。原ReadLine失败不关闭，诊断不计普通资源/时延资格，无烧录/复位/MSP采集，基线75%保持。

- [串口损坏边界分析](docs/dev/MPU_SERIAL_LOSS_ANALYSIS_2026-11-11.md)：实际坏行早于健康解析，64至67 B仅为条件缺口；生产TxState/RingBuf定向宿主1项/8192组合逐字节一致，本机SerialPort IL只读提取完成。根因尚未定位，下一步单次字节级诊断；没有设备实验或生产/正式工具修改，原失败和75%关闭率保持。

- [当前 Release 长稳与资源负载](docs/dev/MPU_CURRENT_RELEASE_ENDURANCE_2026-11-11.md)：B8F小时记录29728完整STAT/7432批/728健康采样已重放，来源边界保留；正式资源批次全Flash123360 B匹配，但后续负载51595 ms发生畸形STAT，严格拒绝且未到MSP采集。失败不重试，完整长稳/资源签收仍未通过，基线18/24（75%）不变。

- [当前候选实机尾段](docs/dev/MPU_CURRENT_TAIL_F411_2026-11-11.md)：C28一次冷HeartbeatOwn实测末墙钟后至BX前220活动周期、End周期读点至BX前233；原样本2527周期/名义31 us。原始现场、八损坏拒绝、两份完整Flash与B8F新启动五命令恢复通过；入口/硬件返回、其他忙态和物理时基继续待验，基线18/24（75%）不变。

- [当前候选尾段准入](docs/dev/MPU_CURRENT_TAIL_ADMISSION_2026-11-11.md)：原诊断流程已绑定精确C28/B8F，旧映射及严格来源/清理保留；最终稳定源18/14/17/42共91项离线通过，503预算输入不变。当前配对preflight就绪，尚无新实机周期；原失败与不计轮次保留，生产/ELF/冻结Goal不变，签收18/24（75%）。

- [当前调用边界与准入](docs/dev/MPU_CURRENT_BOUNDARY_BUDGET_2026-11-11.md)：C28实际原生读点与有限CFG重新绑定，四结构拒绝和三固定入口拒绝通过；新尾段站点0801889A/080188FE、普通B8F Idle站点08013FE6已定位。当前完整周期/物理误差仍未签收，下一步接续原诊断的新候选绑定；无新CPU或设备，基线18/24（75%）不变。

- [当前候选三类时延](docs/dev/MPU_COALESCED_LOAD_METRICS_2026-11-11.md)：同一计时Release正常/错误/背压共323770次SVC，名义最大96/95/97 us、已观测mask最大89 us、四任务响应最大8859 us；23授权操作并集有返回或阻塞。错误八场景及背压120批完成，日志饱和仍缺；三份原始传输/Flash重放和新增10项损坏拒绝通过。普通B8F恢复，物理计时与完整资源待验，基线18/24（75%）不变。

- [合并候选 F411 资源与正常时延](docs/dev/MPU_COALESCED_F411_ADMISSION_2026-11-11.md)：普通Debug MSP原始/缓存6620 B，低于7824 B静态界；计时Release正常负载106809次SVC名义最大96 us，QueueSend 87 us，四任务响应最大3345 us。原始回执和Flash重放一致，普通Release B8F恢复及五命令通过。错误/背压、绝对时基与端点外成本待验，Idle mask未观测；基线18/24（75%）不新增关闭。

- [合并候选资源与压力](docs/dev/MPU_COALESCED_RESOURCE_PRESSURE_2026-11-11.md)：四候选条件静态预算及255拒绝控制通过；计时支持各阶段最大增量16/60 B，普通故障/NMI包络8048/4488 B。三类压力双profile共30次真实MPU CPU通过；队列每profile48000阶段、输出12288记录、参考配置合计40窗口。上一批功能回归按实际消费输入复用；新候选运行资源及物理时延待验，基线18/24（75%）不变。

- [发送路径临界区合并](docs/dev/MPU_SEND_CRITICAL_COALESCING_2026-11-11.md)：完整宿主702项、MPU QEMU双profile各43组175选择、计时钩子4次CPU、调度双profile和七兼容构建通过。Release以原79项与补充96项无重复覆盖，保留wslpath FAIL；普通MSP重新核算仍7824/4264 B。新候选待完整资源、适用压力和F411验收，基线18/24（75%）不变。

- [就绪采集等价性检查](docs/dev/MPU_READINESS_CAPTURE_REVIEW_2026-11-11.md)：完整宿主702项/202来源通过；新增4项确认“时间参数未消费”不等于“可删除时钟检查”，直接省略采集的候选未采用。普通/计时三镜像及各156来源保持，无新CPU/设备，必选仍18/24（75%），物理时延继续开放。

- [N21真实参考APP集成](docs/dev/MPU_N21_REFERENCE_INTEGRATION_2026-11-11.md)：完整宿主698项/202来源、新输出与入口110项通过；四次真实MPU CPU补命令/健康迟到拒绝及新请求恢复，原协议基线不变。首个runner格式误判FAIL保留并以原输出重放，未重跑该CPU；原四格任务压力复核，8份CPU输出及66拒绝控制通过。N21关闭，必选18/24（75%），物理性能与其余六项继续开放。

- [N15 RX与命令迁移签收](docs/dev/MPU_N15_RX_COMMAND_ACCEPTANCE_2026-11-11.md)：私有组帧/解析、完整复制、队满与UART错误恢复、输出背压不重复业务及NoSender条款接受；24个现有宿主测试体、10份CPU回执、16格原始F组帧及双普通镜像按实际输入复核，无新CPU/设备。旧汇总不作整包转签，必选升至17/24（70.83%），性能仍开放。

- [LogSubmit实际周期分段](docs/dev/MPU_SVC_CHANNEL_CYCLES_2026-11-11.md)：36局部/9后端/42共享控制通过；一次F411首个167 B健康日志取得1825+2800+744=5369活动周期，实际mask/owner转换及12损坏拒绝通过。计时/普通全Flash与新启动五命令恢复通过；停核墙钟不签性能，旧FAIL和16/24保持。

- [SVC调用点gate阶段](docs/dev/MPU_SVC_CHANNEL_GATE_REVIEW_2026-11-11.md)：6DA原生调用与156来源支持外层BASEPRI16，旧零mask/owner模型不适用；新阶段15项合成控制通过。尚未接入Tcl或取得实际周期，原实机FAIL和普通恢复不改；上一封存6996文件/7工具零差异，关闭率仍16/24。

- [LogSubmit三站点事务](docs/dev/MPU_SVC_CHANNEL_TRANSACTION_2026-11-11.md)：正式入口与清理已接入，27局部/9后端/42共享离线控制通过；一次实机到达原生调用点后现场准入拒绝，未取得周期分区，原FAIL保留。普通43E完整Flash及新启动五命令恢复通过；拒绝寄存器回执补充尚未上板，关闭率仍16/24。

- [SVC通道归属准备](docs/dev/MPU_SVC_CHANNEL_ATTRIBUTION_PREPARATION_2026-11-11.md)：当前156来源的计时Release完整ELF仍为6DA，共享HIL42项与局部三点格式13项通过；绑定两直接调用/具体8 B返回。无设备/周期结果，三站点事务未就绪，不签性能或N13，仍16/24。

- [N13逐任务采样实机](docs/dev/MPU_N13_SAMPLING_F411_2026-11-11.md)：固定普通43E非停核记录五任务相邻完成轮2750-2770 tick、最大年龄2740 tick；19+19离线控制、175原始回执/6损坏拒绝、前后完整Flash及无复位五命令通过。没有烧录或失活刺激；服务完整边界/物理微秒仍开放，关闭率16/24。

- [N13采样组合与年龄](docs/dev/MPU_N13_HEALTH_SAMPLING_2026-11-11.md)：新增生产worker/Sample组合两项，完整H690/80通过；原730组报告重新配对，聚合完成轮年龄1750-2505逻辑ms、8个损坏拒绝。双ELF精确表布局已绑定，逐任务轮次/游标现场与物理时延仍缺；无新CPU/设备，关闭率仍16/24。

- [N12任务日志签收](docs/dev/MPU_N12_LOG_ACCEPTANCE_2026-11-11.md)：任务侧格式化、512 B完整性、独立8深通道、诊断丢弃及单待发/8:1公平条款接受；33个已有宿主测试体、12份CPU输出重放及42个拒绝控制，原CTS实际队满/恢复与四worker压力复用。无新CPU/设备动作；关闭16/24（66.67%），连续输入综合压力和物理性能仍开放。

- [N11 UART服务签收](docs/dev/MPU_N11_UART_ACCEPTANCE_2026-11-11.md)：六操作、实际方向/等待授权、唯一完成、有限I/O和可信兼容条款接受；H688/80复用，30份CPU输出重放/90拒绝，N08十二格实机及普通UART记录复用。无新CPU/设备动作；关闭15/24（62.5%），性能及整体仍开放。

- [N10 RPC服务签收](docs/dev/MPU_N10_RPC_ACCEPTANCE_2026-11-11.md)：当前H/Q、ID边界、专用栈预算和F411多客户端/背压/迟到补验齐备；实机独立记录17提交/执行、7消费，两份RAM及串口一致，普通APP全Flash/五命令恢复。首次尺寸误判FAIL保留；关闭14/24（58.33%），N03/N22/整体仍开放，旧性能FAIL不变。

- [RPC专用原生资源](docs/dev/MPU_RPC_NATIVE_RESOURCE_2026-11-11.md)：精确CD25/156来源，完整MSP7592/8192 B及五保护PSP、可信Idle均在容量内；19检查和原始图完整重放一致，359项读取输入绑定。仅离线，本批无新CPU/设备动作；RPC专项实机及三阶段观察待补，N03/N10/N22/整体仍开放，必选13/24。

- [RPC请求ID真实CPU边界](docs/dev/MPU_RPC_ID_BOUNDARY_2026-11-11.md)：H688/审计80、新ID CPU双profile及8个受影响控制通过；MAX完整消费后三种提交均Capacity且资源清空，78检查通过。三原生ELF重建仍等于B50/43E/CD25，无设备操作；N10的CPU ID缺口补齐，专项资源与F411仍待补，必选13/24。

- [N10 RPC覆盖与专项准备](docs/dev/MPU_N10_RPC_REVIEW_2026-11-11.md)：40份既有CPU回执重放/120内存副本拒绝；现有RPC原生Release CD25构建156来源匹配。请求ID末值CPU路径、完整MSP/PSP及当前专项F411迟到/背压/三阶段观察待补，未开放设备、不关闭N10；必选仍13/24。

- [N09有界复制消息签收](docs/dev/MPU_N09_MESSAGE_ACCEPTANCE_2026-11-11.md)：当前H686/80及普通/core来源复核，30份既有Q回执、F411 core及16普通组帧场景按原件复用，18内存副本拒绝；实际28槽/9824 B、待发副本及邮箱隔离明确。无新CPU/构建/设备操作，关闭13/24（54.17%），完整资源和性能仍独立。

- [N08严格截止签收](docs/dev/MPU_N08_DEADLINE_ACCEPTANCE_2026-11-11.md)：十二份当前UART正式ELF与原生实机样本完全一致，36 RAM/12 Flash及串口/归属重放通过，96副本拒绝；H/Q/调度兼容依实际输入复用，无新CPU或设备操作。第7节十条时间线与N08接受，独立关闭12/24；绝对时间、完整设备服务及整体仍未签收。

- [N07统一等待签收](docs/dev/MPU_N07_WAIT_ACCEPTANCE_2026-11-10.md)：固定记录/票据、唯一终态、结果先于就绪及不可失效栈元数据逐条通过。H686/80复用，88份原CPU回执重放及264副本拒绝，上一批F411的10000阻塞握手与守恒复用；无新增CPU/构建/设备操作。独立关闭11/24，N08/真实UART截止/N22及整体保持开放。

- [N05签收与core实机补验](docs/dev/MPU_N05_CORE_MSP_AND_F411_2026-11-10.md)：专用MSP保守7744/8192 B、五PSP及13分析控制完成；一次F411到达零结果，采集器guard字段误判导致原HIL FAIL保持。纠正后13入口控制及原始Flash/串口/恢复独立重放通过，普通43E全读回与新epoch五命令恢复。N05另行签收，关闭率10/24；旧性能FAIL及整体未关闭。

- [core补验准备](docs/dev/MPU_N05_CORE_PREPARATION_2026-11-10.md)：当前Release core构建/布局及五PSP具体界完成，新正式HIL控制12项通过；完整读回、独占串口及普通恢复已接入，但完整MSP未闭合。正式入口已在identify前拒绝，未进行设备操作；不计N05实机通过。

- [N05缓冲区证据复核](docs/dev/MPU_N05_BUFFER_REVIEW_2026-11-10.md)：29公共操作/11输出操作对照，当前H686/80按200来源复用；双profile26份既有CPU回执、1056原输出调用重放一致，78内存损坏副本拒绝。未新增CPU/硬件或改共享工具；最大行不冒充非法指针实机结果，N05整体与物理性能仍开放。

- [N06来源与可信边界](docs/dev/MPU_N06_CALLER_ORIGIN_ACCEPTANCE_2026-11-10.md)：三类来源/旧接口可用性和一次性启动完成单项签收；四当前构建按全运行字节/CFI/绑定复用原F，含259次真实嵌套IRQ/518拒绝及混合双profile各64轮。普通双ELF启动原生检查通过；本批无新CPU/设备，不签N05或物理性能。
- [N04授权单项验收](docs/dev/MPU_N04_AUTHORIZATION_ACCEPTANCE_2026-11-10.md)：九对象/四角色授权表、当前H/Q及四份F411前置检查完成逐条签收。四原选择重建的完整ELF等于旧实机，原始串口/RAM/Flash重放一致，52纯分析拒绝控制通过；未新增实机/H/Q，不修改冻结文件，不签全部K03或物理性能。
- [四角色授权拒绝补验](docs/dev/MPU_REFERENCE_AUTHORIZATION_2026-11-10.md)：完整宿主686/栈审计80、输出86及8种正式拒绝通过；真实MPU Q双profile正常/pending共80个授权拒绝及16个原请求成功，默认参考另4次CPU通过。首轮TX恢复断言FAIL保留，生产及冻结文件不变；无F411动作，不签N04整项或物理性能。
- 当前普通参考候选：Release `43E00BF4...`、Debug `B50F1EC8...`，命令/RX/TX/健康四受保护任务、可信Idle；CNC保持可选。
- [SVC首个完整尾段配对](docs/dev/MPU_SVC_TAIL_OBSERVATION_2026-11-10.md#首个完整真实配对)：185当前输入匹配后复用15/14/13/42/19。正式F411双站点及原始重放通过：首冷HeartbeatOwn墙钟后尾段219活动周期，End CYCCNT后232周期；两个暂停DWT稳定、44 B撤销、窗口/单次提交及真实优先级通过。8损坏副本拒绝、普通43E全Flash/新epoch五命令恢复通过。两个旧采集器FAIL保留，不将该冷路径转为其它操作上界；物理换算/完整边界成本、旧性能FAIL及N22仍开放。
- [内部参考实机](docs/dev/MPU_BOARD_CLOCK_REFERENCE_2026-11-10.md#内部参考首轮实机)：专用诊断固定MSP上界2664/8192 B；HIL离线19、旧四用例24、共享后端42、解码16通过。首轮F411两份稳定记录/16捕获给出39632/3720频率比，RCC恢复及参考全Flash通过；普通43E全Flash和新epoch五命令恢复通过。无新故障注入或旧长稳重跑，不接受总误差/物理性能或把本次比例转签历史样本。
- [专用参考用例与包](docs/dev/MPU_BOARD_CLOCK_REFERENCE_2026-11-10.md#专用身份与结果包)：显式variant5构建、28项Rust与16项独立离线解码通过，合成包不计实测。共享选择器/身份三源变化，新回执重建后的普通Debug/Release及计时Release完整ELF仍各等于原B50/43E/6DA；旧清单不冒称当前匹配。WFI加载字节不变；正式新HIL、专用资源、物理时基及性能仍未验收，无新CPU/设备动作。
- [参考捕获组件](docs/dev/MPU_BOARD_CLOCK_REFERENCE_2026-11-10.md#采集组件实现)：17项纯契约测试及ARM WFI Release类型检查通过，原WFI全部8032 B加载字节及内存几何不变，新采集函数未链接；三个现有候选各156源/ELF/map与冻结文件匹配。无新CPU/设备采集，专用身份/结果包/HIL/物理误差及性能仍未验收。
- [板载独立参考](docs/dev/MPU_BOARD_CLOCK_REFERENCE_2026-11-10.md)：官方F411两BOM核对X1的8 MHz/12 pF/20 ppm选型及X3未装，8项条件捕获算术控制通过；未认证本板完整误差/路由或实际捕获，正式HIL尚未扩展。无新固件/CPU/设备操作，不签物理时基/性能，也不把资料或假数据记实测。
- [SVC实际未包围路径](docs/dev/MPU_TIMING_COVERAGE_2026-11-10.md#当前实际端点外路径)：当前6DA/156源匹配，Start前40槽、End墙钟后140-163槽；6项局部分析控制通过，无新CPU/设备或生产修改。指令槽不是时间，探针尾部不直接加到普通业务；当前HSI及候选8 MHz参考的精度仍未签，不关闭物理性能。
- [N13两类独立失活功能](docs/dev/MPU_N13_WATCHDOG_VALIDATION_2026-11-10.md#两类失活实机结果)：当前12项观察/19项HIL离线通过，旧13项刺激/20项事务按未变输入复用；普通43E成员停心跳、健康线程停运实机均见其他角色推进、停止feed、IWDG及正常恢复，前后全部Flash/无复位五命令通过。首次DFSR/串口假设FAIL保留；未构建/烧录或重跑旧故障/长稳。最后普通43E运行；功能补齐不签N13物理时延/精度或完整资源/性能/整体。
- [四任务迁移条款](docs/dev/MPU_REFERENCE_WORKER_ACCEPTANCE_2026-11-10.md)：N15私有复制/协议和N16私有TX/健康进度已有对应H/Q/F证据，双profile原16场景与完整Flash重放一致；当前普通/宿主源未变，五项Q测试cfg差异按实际影响复用。不重复实验或新增整项N关闭；完整依赖、N13/K11.5物理时延及N22/最终验收仍开放。
- [服务时延归属](docs/dev/MPU_TIMING_COVERAGE_2026-11-10.md#服务结果类别与剩余时间余量)：三类原始快照重放一致，StackSample54/54/55 us且均立即返回；QueueSend/LogSubmit在无阻塞登记类别也达100 us。混合结果仅有共享上界，不能由计数虚构分支耗时；物理频率/未包围成本未验明，N03/K11.5/N22仍未通过，无新CPU或设备动作。
- [固定候选内存余量](docs/dev/MPU_RESOURCE_MARGIN_ACCEPTANCE_2026-11-10.md)：两普通完整ELF/各156源、五PSP及22阶段MSP与实测交叉一致，按固定支持链接受内存包络及保留余量；十份FP/IRQ完整栈重放通过且扣除128 B测试哨兵。不是新CPU/实机测试或最坏峰值证明，不签任意新配置；N03整项/K11.5时间/N22/性能仍独立。
- [CTS实际队满与恢复](docs/dev/MPU_N22_CTS_OFFLINE_PREPARATION_2026-11-10.md#容量预算与v3实机结果)：完整宿主660/栈审计80、门控9/HIL11/压力55项通过；同43E实机slot9队满8/8、新增允许丢弃4、可靠丢弃0，总61837 ms/72条STAT和成员/feed推进通过。前后全部Flash及无复位五命令通过，普通Release运行；阻塞阶段无新命令，不签所有负载、资源或性能，旧两次FAIL保留。
- [CTS确定性采集](docs/dev/MPU_N22_CTS_OFFLINE_PREPARATION_2026-11-10.md#确定性idle采集与队满覆盖缺口)：新事务14/HIL11项离线通过；实机arm/finish均命中Idle Thread且恢复回执正常，但诊断队列仅4/8、无丢弃，正式判FAIL，满队列仍未覆盖。无烧录/复位/自动重试，未完成后续压力及暖运行，不签完整资源或性能。
- [CTS正式入口首轮](docs/dev/MPU_N22_CTS_OFFLINE_PREPARATION_2026-11-10.md#正式入口与首轮实机)：当前离线19/10/9/11及压力兼容55项通过；实机完整Flash/首批四STAT通过，但停核落在SysTick Handler，非临界Thread检查拒绝，未安装CTS或进入30秒队满阶段。FAIL和清理回执保留，后续确定性采集未实现，不能签实际队满或性能。
- [CTS规则及一致性采集](docs/dev/MPU_N22_CTS_OFFLINE_PREPARATION_2026-11-10.md#后续离线规则与采集器验证)：完整官方手册/勘误及普通156项来源核对，最终19项离线通过；包含1024种SR状态和3072种后到标志组合及本地Tcl拒绝控制。正式HIL未接入，无设备/CPU执行，不签实际队满、物理时间或性能。
- [N22 CTS离线准备](docs/dev/MPU_N22_CTS_OFFLINE_PREPARATION_2026-11-10.md)：真实ELF/DWARF固定channel几何与33项合成解码/所有权控制通过；没有设备写入或CPU执行，尚未具备正式HIL，不签实机队满或性能。频率/漂移界与端点外成本未知，原100/100/20000 us门槛保持。
- [N03四任务失败原子性](docs/dev/MPU_N03_FOUR_TASK_PREFLIGHT_2026-11-10.md)：新真实MPU CPU双profile正常/待决入口各通过，八类拒绝无部分发布后实际运行四worker；默认参考对照共8次CPU PASS，宿主657/审计80/输出52/选项7通过。原编译及夹具栈CPU FAIL保留，不签完整余量或性能，普通静态根无需重算。
- [N03当前Release实机补验](docs/dev/MPU_N03_RELEASE_RESOURCE_HIL_2026-11-10.md)：新基线/正式资源/真实背压61822/61653/61788 ms、500/500/492条STAT及双快照通过；MSP3096≤4264 B、TX PSP184≤212 B。原小时资格保留、显式资源epoch物理集成通过，不宣称跨复位连续或完整余量/性能，N03仍待逐条签收。
- [N03显式Release资源epoch](docs/dev/MPU_N03_RELEASE_RESOURCE_EPOCH_2026-11-10.md)：新协议6项及旧接口22/背压编排30/原生事件40项离线通过；原3601599 ms小时资格保留，资源采样使用另行绑定的健康基线，不声称跨复位连续。历史夹具不是新物理epoch，本批无设备/QEMU执行，不关闭Release实机补样、余量或性能。
- [N03当前Debug实机补验](docs/dev/MPU_N03_DEBUG_BACKPRESSURE_PASS_2026-11-10.md)：新epoch61717 ms普通/61868 ms真实背压、352/348条STAT及有效双快照通过，arm162 ms；MSP6620≤7824 B、TX PSP1584≤1688 B。未放宽期限或签收最坏余量，原FAIL保留；Release资源补样及N03仍待闭合。
- [N03首批Debug门控记录](docs/dev/MPU_N03_DEBUG_RESOURCE_GATE_2026-11-10.md)：首批61651 ms/352条基线通过，背压因主机arm发布过迟FAIL、无有效CPU现场；原失败及离线30/40回归保留，后继有效实机另见上项，不将原FAIL改PASS。
- [N03资源准入进展](docs/dev/MPU_N03_RESOURCE_ADMISSION_2026-11-10.md)：23项精确保留来源/同ELF回执视图及正式资源22项、背压HIL离线25项通过；此前静态账/34控制和背压40项保持原范围。已有组帧含max-192，不因缺少独立MaxLine标志重复协议实验；新物理采样epoch/背压及完整余量仍未签收，N03未关闭。
- [N18上下文及首次FP使用验收](docs/dev/MPU_N18_CONTEXT_ACCEPTANCE_2026-11-10.md)：五份夹具按当前来源正式重建并证明全部运行字节/绑定相同，十五份既有物理样本及精确资源报告复核通过；当前完整H/Q复用，无新设备/CPU运行。仅eager与静态FPU策略，不接受完整资源余量或性能。
- [N19故障诊断与停机验收](docs/dev/MPU_N19_FAULT_ACCEPTANCE_2026-11-10.md)：新真实NMI双profile、完整宿主656/栈审计80/回执439及完整Q各42组174次通过；当前43格实机原始证据按实际消费输入复核复用，不新增硬件动作。NMI专用观察器不冒充原生处理器或实机停机；完整资源/运行余量和性能仍独立。
- [N17装配与N23配置验收](docs/dev/MPU_REFERENCE_ASSEMBLY_ACCEPTANCE_2026-11-10.md)：现行入口207项唯一检查、当前四任务有向隔离双profile各24格、修正后实机启动两格及实际来源/普通代码/运行证据已核对；[N20调度兼容验收](docs/dev/MPU_CONFIG_SCHEDULER_ACCEPTANCE_2026-11-10.md)保持。
- 最近16:55内部参考实机批次已完成专用固件及普通43E恢复：两者全部Flash匹配，新epoch横幅/五命令通过，自有进程均终止。此前14:50两类真实IWDG与旧CTS/采集器FAIL按各自范围保留；本次没有故障/长稳重复，不把诊断频率比或主机/QEMU时间当完整物理微秒验收。
- 完整资源/性能、物理时基及最终逐项候选签收未完成，整体MPU首版未验收。以下历史条目中的“当前”仅指其记录日期和候选，旧失败与旧结论原样保留，不能用于自动转签本候选。

## 2. 测试范围

2026-10-28 MPU首版范围修订：用户确认CNC移出必选、保留可选回归。以下历史CNC测试仍保留，不是首版阻断；任务/域隔离、通用消息/RPC、严格截止、UART/日志/健康/watchdog、资源/性能、H/Q/兼容/F411及1小时正常负载不变。当前以[手册0.0及第8节](docs/dev/MPU_IMPLEMENTATION_TODO.md#00-2026-10-28-批准的范围修订)为准，尚无已验收的CNC独立正常候选。范围移出不改历史FAIL或记新PASS。

- 构建可用性：板级 APP、bench、host tests。
- 板级可用性：构建、烧录、串口 smoke、默认 APP 命令正确性。
- 稳定性：默认 APP soak、watchdog、健康状态、UART 低频误码恢复。
- 当前四角色压栈/无效地址诊断八格通过：八Release/各168输入、七适用离线测试及八次正式F411新执行，最短稳定10.9849919 PC秒；恢复CFFDF5D4并通过启动/全Flash/暖运行。Q既有32故障/8 IRQ仅复核，326检查为离线回执测试。另定位PendSV保存前缀先写后验的静态候选风险，未CPU复现；不是完整N18/N19/资源/性能签收，见[现场复核](docs/dev/MPU_N18_ADVERSARIAL_CONTEXT_2026-11-01.md)。
- 可信/受保护混合现场子项通过：原fp-context增加显式Trusted，真实64裸保存/恢复，CONTROL2→6及基本→扩展，全GPR/FP保持、原三Protected/Idle不删。最终Q双profile各42组171 CPU、16原生构建/26观察器及F411通过；原八格7新F/1精确复用，已恢复普通CFFDF5D4并通过启动/全Flash/暖运行。不是完整N18/资源/性能签收，见[混合现场记录](docs/dev/MPU_TRUSTED_MIXED_CONTEXT_2026-11-01.md)。
- 现场复用tuple/list假阴性已修复：新9项、实际绑定283标量/108结构拒绝及同16 ELF的既有20观察器检查通过；完整Flash/原始证据/来源守卫未减。修复轮无设备操作，旧八次F411执行计数不改，H/Q按未变输入复用，见[修复与验证](docs/dev/MPU_CONTEXT_REUSE_FIX_2026-11-01.md)。
- 当前八类FP/IRQ子矩阵通过：双profile16构建、20观察器检查及Release八次F411，最短10.9158918 PC秒；首次全bank、NOCP/撤权、18+2策略拒绝及四种32/104 B帧/0或4 B填充有当前来源记录。已恢复普通CFFDF5D4并通过全Flash/新启动/暖运行；不是完整N18/资源/性能签收。旧复用判定的tuple/list假阴性另行修复，见[当前现场复核](docs/dev/MPU_CURRENT_CONTEXT_2026-11-01.md)。
- 当前双配置最大输入/组帧通过：各192字节后正式MSP/零错误负载关联，Release61884 ms/520 STAT、MSP3096 B；Debug基线62116 ms/364及关联61639 ms/360、MSP6620 B，均在原条件界内。各随后八项组帧/193字节及错误恢复通过，2次预期line_drop单列；不是错误路径峰值/完整余量/性能/N签收。已恢复普通Release并通过全Flash/新启动/暖运行，见[当前输入与资源记录](docs/dev/MPU_CURRENT_INPUT_RESOURCE_2026-11-01.md)。
- 当前普通静态资源子范围接受：双ELF/各156项输入与map核对，Debug/Release Flash加载353848/123460 B、内核静态28572/28400 B；owner、合并别名、汇编单元及28/15 B链接填充完成拆账。两实际账/34拒绝检查通过，宿主646执行按192输入复用；无设备操作，不签完整余量/动态/FP/性能或N，见[当前静态资源记录](docs/dev/MPU_CURRENT_STATIC_RESOURCE_2026-11-01.md)。
- 当前Release默认背压通过：同一小时epoch、不烧录/复位/暂停IRQ，正式捕获请求208 B/环占用879 B的TxReady；两遍现场与事前guard基准一致，TX PSP184/MSP3096 B在212/4264 B条件界内。关联61755 ms、512 STAT及最终暖smoke通过，板仍普通Release；非完整资源/性能或N关闭，见[默认背压样本](runs/mpu-current-release-backpressure/20261101-v1/REPORT.md)。
- 当前Release整小时通过：有效新启动后，CFFDF5D4完成3,601,928 ms、31108 STAT、729健康/729采样，五角色进度和正常watchdog推进，零错误/重试/诊断丢弃。随后同epoch正式MSP两遍原始/缓存均3096 B，在4264/8192 B界/容量内，最终暖smoke通过，板仍普通Release。缓存水位非最坏峰值；完整资源、分类压力、冻结性能及N整项仍未签，见[当前Release一小时证据](docs/dev/MPU_CURRENT_RELEASE_ENDURANCE_2026-11-01.md)。
- 当前Debug受控背压样本通过：新epoch基线后，正式F411捕获TxReady请求201 B/环占用899 B，guard基准保持、IRQ/调试恢复；关联61853 ms负载352 STAT、零错误/重试。TX PSP1584/MSP6620 B在原1688/7824 B条件界内，非最坏/余量签收。已恢复普通Release CFFDF5D4并通过启动/Flash/暖运行；原FAIL、完整资源及冻结性能仍独立，N无新增关闭。见[当前Debug实机样本](docs/dev/MPU_CURRENT_DEBUG_BACKPRESSURE_2026-11-01.md)。
- 正式Debug TX暂停：33/55/8项离线及新61693 ms正常基线通过；一次F411命中原生阻塞断点后被旧guard全零假设拒绝，原FAIL封存且IRQ/调试恢复、进程退出。已恢复普通Release CFFDF5D4并通过完整Flash/启动/暖运行。观察器改用事前两遍guard基准后36/8项离线通过，尚未重验F411，不签背压/余量/性能或N整项，见[正式接线与失败复核](docs/dev/MPU_DEBUG_TX_PAUSE_HIL_2026-11-01.md)。
- Debug TX暂不可用采集：当前普通双ELF32项及既有路径定向13项离线通过，新增事务仅拥有EXTI0 enable位并在resume前恢复核对；默认路径不操作NVIC。正式HIL/soak门控与外部清理尚未接入，无设备执行、背压通过或N关闭，见[夹具边界](docs/dev/MPU_DEBUG_TX_AVAILABILITY_2026-11-01.md)。
- 当前Debug资源：严格普通预算兼容视图保持原模型/数值，只补已证实定时器标记及每profile假设；消费者五项通过。D9A7E8AF当前基线与正式资源负载各60秒通过；独立续行的11项离线通过后，两遍MSP原始/缓存均6620 B，在7824/8192 B界/容量内。五PSP缓存均在条件界内，非原始PSP/最坏或余量签收。初profile适配失败保留；未重跑基线/旧512 B刺激。已恢复CFFDF5D4并通过启动/完整Flash/暖运行，Debug背压与冻结性能仍未验收，见[当前资源与准入](docs/dev/MPU_CURRENT_DEBUG_RESOURCE_2026-11-01.md)。
- N02当前四任务单项已关闭：当前类型/零值/预检与唯一所有权、固定域预算、guard/外区保护、普通双profile八真实入口、K02四角色物理peer矩阵及K01当前启动正常/晚期BASEPRI拒绝已有逐条H/Q/F证据。最后启动对照四项适用离线/两个正式preflight与F两格通过，已恢复普通Release CFFDF5D4并通过启动/完整Flash/暖smoke。冻结2.3允许只关闭该N；本项不接受完整运行余量、性能、Debug背压、长稳或其他N项，CNC仍可选，见[N02单项记录](docs/dev/N02_ACCEPTANCE_RECORD_2026-11-01.md)。冻结TODO复选框不回写，下列旧批次状态保留其时间范围。
- 当前K02 F411：四角色各自有访问及向下一别域读/写拒绝的八格全部以当前共享生产输入新构建、新执行，完整Flash/精确串口/三次固定RAM一致，各保守10.985至10.987秒禁用watchdog稳定停机。五项适用离线及八ELF正式preflight通过，不当全部故障/全24有向F或正常watchdog验收。已恢复普通Release CFFDF5D4，新启动、完整Flash回读及暖smoke通过；N02还待K01当前源码F启动拒绝适用性核对，不新增N03/N18/N22先关闭依赖，见[逐条复核与本批范围](docs/dev/N02_CLAUSE_REVIEW_2026-11-01.md)。
- 当前Guard候选F411入口：正式普通Debug D9A7E8AF/Release CFFDF5D4各四真实入口通过，完整Flash353848/123460 B匹配。v2在实际复位停核后预置并回读固定非零私有状态和guard，入口证明908/276/516/624 B状态全零、各32 B guard保持、CONTROL3及所属PSP/合法头/零故障。最终14项离线控制通过；当前Release新启动及无复位暖smoke各五命令通过，调试恢复且所有所属进程已退出。未签性能/完整运行余量/长稳/故障矩阵或N整项，见[当前初始化实机结果](docs/dev/N02_GUARD_FIRST_ENTRY_F411_2026-11-01.md)。
- 当前Guard候选条件预算：四份既有修复镜像的五基本PSP根及前批八普通根/原22阶段MSP模型已绑定；普通/计时Debug基本PSP为Idle240/RX1672/TX1688/命令3048/健康3712 B，Release84/332/212/960/1136 B。MSP普通/计时Debug7824/7824、Release4264/4296 B，原容量不变；最大阶段差16/60 B、静态存储差4092/4096 B，原64/4096 B限制保持。本批134次PSP拒绝、配置12正向/46拒绝及正式metrics离线174项通过；前批MSP40拒绝仅复用。无新CPU/设备执行，不作完整运行余量、性能或F411签收，见[当前PSP与配对范围](docs/dev/MPU_GUARD_PSP_BUDGET_2026-11-01.md)及[前批MSP依据](docs/dev/MPU_GUARD_STARTUP_BUDGET_2026-11-01.md)。
- Guard修复功能候选：原初始化写guard已由两项哨兵复现；改为guard前后两段后，完整宿主646次、QEMU双profile各42组171 CPU及四角色有向隔离各24 CPU通过。四份保护构建、实际ARM布局及七格可信兼容通过，容量和静态占用未扩大。该修复轮次无设备访问/N关闭，后续同候选F411初始化结果见上一项，不继承旧候选最终签收。见[原条款复核与修复](docs/dev/N02_GUARD_INITIALIZATION_FIX_2026-11-01.md)。以下结果按各自历史候选范围保留。
- 前候选N02入口关联：普通3273134A/8E78F24B各四真实F411入口通过，完整Flash、R0/初始化头/全零私有状态、非特权Thread及各自PSP范围关联齐备；最终11项离线采集回归通过。原重复rbp导致的失败及复现保留，独立新批次未放宽错误解析。普通Release新启动及无复位暖smoke各五命令通过，调试状态恢复、所属进程退出；不签运行期余量/性能或N02整项。见[普通入口实机证据](docs/dev/N02_FIRST_ENTRY_VALIDATION_2026-11-01.md)。此前[布局及域间复核](docs/dev/N02_ACCEPTANCE_REVIEW_2026-11-01.md)的QEMU/八格F复用保持原样本范围，不计为Guard修复候选新运行。
- 当前容量解析修正：健康/压力解析按既有RX256 B、TX1024 B及命令8项检查，旧代码接受RX257 B的两份失败回归保留；原77/44项不变，新增后87/48通过，完整宿主644执行、控制器20、双profile离线metrics174通过。364条历史实机头部按新边界重放通过，不计新实机；空缓冲8条STAT的40 B输入接纳已验，原3秒内回复/瞬时背压未证明，未开放新刺激。本轮无设备访问，当前预算见[容量修正节](docs/dev/MPU_PROGRESS_2026-11-01_DEBUG_GATED_STOP.md#容量解析修正与输入接纳边界)，不签整体余量/性能或N整项关闭。
- 当前Debug门控失败后诊断：固定13字只读适配的13项离线检查通过；一次正式F411采集，两次累计计数一致，软件RX溢出192、硬件错误总数/分项全零，条件差额320+192=512支持软件缓冲方向，但不证明同一epoch或唯一根因。其后独立恢复普通Release8E78F24B...，123492 B全Flash、新启动/五命令及无复位暖smoke通过。512 B无损刺激仍暂停，默认四STAT不变；此前原生24项保持原样本范围，不新增N关闭或Debug背压签收。证据见[失败、诊断和恢复](docs/dev/MPU_PROGRESS_2026-11-01_DEBUG_GATED_STOP.md)。以下历史板态不代表本批之后状态。
- 最新候选预算绑定：新普通/计时四镜像经原生字节/诊断差异复核后迁移父条件预算，正式双profile离线metrics完整174执行及计时准入通过，旧预算继续拒绝新镜像。计时MSP4296/7824 B，最大阶段增加60/16 B、静态增量4096/4092 B，容量与门槛不变。原生求解器/79拒绝控制未重跑，普通资源仅静态选择通过，无新实机或N整项签收；见[当前预算与证据](docs/dev/MPU_PROGRESS_2026-11-01_WAKEUP_BUDGET.md)。
- 最新可信主动唤醒修复：四组调度模式/profile均通过原13项、真实闭环、定时器、12可信同步及六新场景；完整宿主632执行、七格可信构建、默认MPU QEMU两profile各42组171 CPU通过。新普通/计时Release装载字节与此前相同，Debug仅诊断行号变化；旧预算视图不适用新源码/ELF，新的匹配条件预算及准入结果见上一项。未新增实机或N整项签收；见[修复、当前候选与证据](docs/dev/MPU_PROGRESS_2026-11-01_TRUSTED_WAKEUP.md)。以下早期“当前”镜像/预算描述按各自样本范围保留，不自动作为本次新候选签收。
- 当前候选FP/IRQ复验：16份专用构建、20项原离线检查及八格新F411执行全部通过；四种嵌套帧/填充各195次IRQ6、390次Handler拒绝，FP首次/保留/撤权及策略拒绝符合判据。普通9214A18D...恢复、完整Flash与无复位暖运行通过；不签完整N18/N24、资源余量或性能，见[当前子矩阵与原始证据](docs/dev/MPU_PROGRESS_2026-11-01_CURRENT_CONTEXT_REFRESH.md)。
- 当前候选故障复验：43份当前构建/九项离线检查及F411既定43格全部通过，无物理复用/重试；35格稳定停机、八格IWDG复位，最短保守跨度10.984244/10.9477752 s。普通Release9214A18D...已恢复，启动、全Flash和无复位暖smoke通过，所属进程退出。不签完整N19/N24、FP/IRQ适用性、资源/性能或新一小时；见[当前范围与证据](docs/dev/MPU_PROGRESS_2026-11-01_CURRENT_FAULT_REFRESH.md)。
- 可信同步兼容：QEMU contract/characterize的Debug/Release四CPU均通过原13确定性场景、真实闭环及定时器检查，新增12个生产Semaphore/Mutex/Event场景各唯一完成。迟到授予保留旧可信宽松语义，不替代受保护严格截止。当前Idle正常路径在空定时器支持条件下不产生掩码写入，覆盖与性能仍未签；当前预算视图、历史输入映射及结果见[本批说明](docs/dev/MPU_PROGRESS_2026-11-01_IDLE_SCOPE_TRUSTED_SYNC.md)。
- 当前计时配对前置：B98C2E00.../02488C38...的实际ABI、八根/22阶段条件栈及普通镜像配对检查通过；MSP4296/7824 B，最大阶段增加60/16 B、基本PSP增加0 B，均在原8192 B容量/64 B差额内，静态增量4096/4092 B。79项原生拒绝控制及正式双profile完整离线metrics174执行通过，未访问设备。零Idle样本仍缺覆盖，不签物理性能、整体余量或N整项关闭；见[当前结果与边界](docs/dev/MPU_PROGRESS_2026-11-01_CURRENT_TIMING_STACK.md)。
- 当前收尾状态：背压原始样本对照完成，不将Debug零采样/未命中当通过或系统故障。单独正式恢复9214A18D...普通Release，完整启动/五命令、123492 B Flash load及无复位暖smoke通过；当前板上已为Release。Debug背压仍未验，无新增长稳/资源余量/性能签收；见[对照与恢复](docs/dev/MPU_PROGRESS_2026-11-01_BACKPRESSURE_PRECONDITION.md)。
- 当前Debug资源样本：新41B5901C...的两份原60秒负载通过，正式MSP缓存/原始6620 B在7824/8192 B条件界/容量内。背压未在原10秒命中，原FAIL保留、负载部分记录不算通过；清理修正后23组离线通过，单独所属清理及无复位基础诊断通过。该批收尾为Debug、未恢复Release；其后独立恢复见上一项，不签背压、整体余量或性能；见[结果](docs/dev/MPU_PROGRESS_2026-11-01_CURRENT_DEBUG_RESOURCE.md)。
- 普通参考资源补验：Debug在独立MaxLineValidation合法192 B输入后，同一编排无复位完成两份原60秒四STAT负载及正式PSP/MSP观察；缓存/原始MSP6620 B，条件界7824/8192 B，任务缓存水位均在原条件界内。普通Release已恢复并通过Flash/启动/暖运行检查。此结果不签收整体余量、所有负载/异常/FP、微秒性能或一小时；见[结果](runs/mpu-normal-resource-acceptance/20261101-v1/REPORT.md)。
- 普通Release最大行资源关联：同一新复位周期的合法192 B输入、3601959 ms原负载及正式资源观察通过；一小时31124条完整STAT、729条周期健康，零错误/重试。追加原60秒负载后MSP缓存/原始3096 B，条件界4264/8192 B；五角色PSP在原条件界内。实际TX积压峰值1020 B不代替全部背压/满队列验收。完整Flash对照及无复位暖运行五命令通过，仍不签整体余量或冻结性能；见[结果](runs/mpu-normal-resource-acceptance/20261101-v2/REPORT.md)。
- 普通参考资源支持条件：实际双ELF确认零域权限、基本普通调用集合、eager初始化及声明IRQ策略与原模型相符；14行普通Handler链无SVC/FP/CONTROL活动。6实际配置正向/23内存ELF拒绝及28合成指令拒绝通过。未启用的普通任务FP/lazy路径不扩展为新APP矩阵，通用内核FP/异常验收仍保留；此静态结果不签完整余量、动态峰值或性能，见[范围](runs/mpu-reference-resource-scope/20261101-v1/REPORT.md)。
- 池/等待资源增量：新增三个宿主模型回归，最终完整宿主623次执行通过，覆盖通用37格满载、参考配置真实邮箱/840种绑定、八等待槽单调回绕交错与复用。ARM静态账确认配置28格/9824 B、后备37格/11552 B，元数据/副本分别计入。当前QEMU四任务压力四格与112损坏拒绝通过；不把测试I/O满队列或静态存储当F411背压/栈与整体余量验收。见[最终结果](runs/mpu-reference-pool-accounting/20261101-v2/REPORT.md)。
- 普通背压事件离线准备：固定双ELF触发点/原生等待与TCB布局、SVC帧和ring空间解码15组通过；包含8处指令修改及130个登记现场损坏拒绝。合成快照不证明停核或当前板卡身份，正式HIL采集未接入，不关闭F411背压/栈关联或资源余量；见[结果与边界](docs/dev/MPU_PROGRESS_2026-11-01_BACKPRESSURE_DECODER.md)。
- 普通Release背压实机：正式新HIL在同一普通F1AB9BAC...镜像取得TxReady请求141 B/ring占用1018 B的关联现场；TX水位184/条件界212 B，MSP水位3096/条件界4264 B。原60秒负载61644 ms/516完整STAT及随后无复位暖smoke通过；属于停核资源观察，不是性能或整体余量签收，Debug对应项仍缺。原解码器TCB/guard假设导致的失败保留；见[结果及边界](docs/dev/MPU_PROGRESS_2026-11-01_BACKPRESSURE_HIL.md)。
- 普通Debug背压前置：离线20组通过；正式Debug烧录/全Flash/启动通过，但原60秒负载在12678 ms/76完整STAT后因stack_warn失败，背压采集未执行。后续不复位基本串口诊断确认Idle剩余60w、使用272 B，触发原64w线；基本协议成功不替代健康验收。当前保留普通Debug及失败水位，不能声明已恢复Release；见[失败与定位](docs/dev/MPU_PROGRESS_2026-11-01_DEBUG_IDLE_WARNING.md)。
- Idle空路径修正候选：真实定时器宿主九新增测试、完整宿主632次执行、双profile调度契约与新增真实SysTick回调检查通过；完整默认MPU QEMU各42组/171 CPU及七格可信兼容构建通过。新Debug/Release内核静态28572/28400 B，容量未改。当前只有离线修正与局部调用前缀对照，未证明新完整栈界、实机告警解除或性能通过，旧物理镜像样本不能作为新候选签收；见[证据与剩余步骤](docs/dev/MPU_PROGRESS_2026-11-01_IDLE_EMPTY_PATH.md)。
- Idle修正候选实机补验：新双ELF的条件基本PSP/MSP已绑定，Idle界为Debug240/Release84 B，MSP7824/4264 B。原60秒固定负载均通过，Debug Idle缓存使用160 B、剩余88w，原64w告警线未变。新Release追加无烧录/无复位一小时3601599 ms、31276完整STAT及730周期健康，零错误/重试，末尾暖运行通过并保留9214A18D...普通Release。尚未取得新动态MSP/背压现场或冻结性能通过，不签整体余量及最终交付；见[当前结果与边界](docs/dev/MPU_PROGRESS_2026-11-01_IDLE_RESOURCE_HIL.md)。
- 当前Release普通MSP补验：资源入口明确接收普通条件预算，离线双profile及原检查共22组通过；正式HIL绑定9214A18D...全Flash与原61946 ms/528完整STAT负载，MSP缓存/原始均3096 B，在4264/8192 B条件界/容量内，原年龄/关联限制满足。清理恢复和无复位暖运行通过；未补当前Debug动态MSP、原生背压、整体余量或冻结性能，不新增N关闭。见[本批结果](docs/dev/MPU_PROGRESS_2026-11-01_CURRENT_MSP.md)。
- 当前Release背压补验：新双ELF触发/布局解码17组、事务/编排21组通过；正式HIL绑定9214A18D...与新返回点0800C11C，取得请求211 B/ring占用1018 B/剩余20 tick现场，两遍快照一致，TX/MSP水位184/3096 B在212/4264 B条件界内。原61762 ms负载516完整STAT、零错误/重试及无复位暖smoke通过。仅一个受调试影响的资源现场，不签当前Debug实机、整体余量或性能；见[结果](docs/dev/MPU_PROGRESS_2026-11-01_CURRENT_BACKPRESSURE.md)。
- 性能：`board-f411-nucleo` 的 release bench 采集与基线对比。
- 多板回归：按脚本统一执行 compile-only 与可选 smoke。
- 原生 UART 截止夹具：正式 `run_mpu_hil.ps1 -UartDeadlineProbe -UartResourceEvidence` 独立于默认 HIL。当前 release 的读取/发送/RX-ready/TX-ready 各截止三点共十二格均有匹配资源证明及 F411 实机通过样本；本批新增九格，前批读取三格复核复用。正式离线接口十二格各十组通过。随后单独恢复普通参考 APP，通过启动/五命令 smoke、全 Flash 对照及无复位暖运行 smoke。此为专用有限矩阵，不签收普通余量、冻结性能、debug实机或整体MPU；旧失败保留。见[入口](scripts/test/run_mpu_hil.md#native-uart-deadline-probe)及[当前结果](runs/mpu-uart-deadline-matrix/20261101-v2/REPORT.md)。
- Phase 2 CNC 验证：F103RCT6 bridge transport、fake GRBL、真实 GRBL 只读探测与 check mode 文件验证。

## 3. 环境基线

| 项目 | 基线 |
|---|---|
| 最近更新 | `2026-05-28` |
| 主机 | Windows + PowerShell |
| Rust | stable toolchain |
| 下载工具 | `probe-rs` |
| F411 target | `thumbv7em-none-eabihf` |
| F407 target | `thumbv7em-none-eabihf` |
| F303 target | `thumbv7em-none-eabihf` |
| F103 target | `thumbv7m-none-eabi` |
| F411 板卡 | `board-f411-nucleo` / `STM32F411RETx` |
| F407 板卡 | `board-f407vet6-c63a` / `STM32F407VETx` |
| F303 bring-up profile | `board-f303vct6-generic` / `STM32F303VC` / `FLASH=256K` / `RAM=40K` |
| F103 C8 profile | `board-f103c8-bluepill` / `FLASH=64K` / `RAM=20K`；仅 compile-only，未测试 C8T6 硬件 |
| F103 RCT6 profile | `board-f103rct6-generic` / `FLASH=256K` / `RAM=48K` |
| F411 串口 | 常用 `COM6` |
| F407 串口 | 当前 bring-up 使用 `COM21` / `UART4 PC10/PC11` |
| F303 串口 | ST-LINK VCP `COM24` 已确认连接 `USART1 PC4/PC5`；默认 APP 命令层 smoke 与 `60s soak` 已通过，`5min soak` 全命令通过但有 2 次可恢复 retry，RX 仍依赖板级 `0xFF` 噪声过滤 |
| F103 串口 | 当前 CNC 调试常用 `COM20`；历史 smoke 常用 `COM14` / `COM19` |
| CNC/GRBL 串口 | 当前常用 `COM16` |
| SWD 建议速度 | `100` |

## 4. 测试矩阵与通过标准

| 类别 | 测试项 | 入口 | 通过标准 |
|---|---|---|---|
| Build | F411 APP 构建 | `scripts/build/build_board.ps1 -Board f411-nucleo -Mode app` | 构建成功 |
| Build | F407 APP 构建 | `scripts/build/build_board.ps1 -Board f407vet6-c63a -Mode app` | release 构建成功 |
| Build | F303 APP 构建 | `scripts/build/build_board.ps1 -Board f303 -Mode app` | release 构建成功 |
| Build | F103 C8 APP 构建 | `scripts/build/build_board.ps1 -Board f103c8-bluepill -Mode app` | release 构建成功 |
| Build | F103 RCT6 APP 构建 | `scripts/build/build_board.ps1 -Board f103rct6-generic -Mode app` | release 构建成功 |
| Build | F411 bench 构建 | `scripts/build/build_board.ps1 -Board f411-nucleo -Mode bench` | bench 镜像构建成功 |
| Host | 宿主逻辑测试 | `scripts/test/run_host_tests.ps1` | 协议解析、超长行恢复、ring buffer、CNC 命令解析用例通过 |
| Smoke | 默认 APP smoke | `scripts/test/run_app_smoke.ps1` | `PING/ECHO/LED/PWM/STAT` 正常 |
| Hardware | 板级 `LED/PWM` 物理复核 | 人工板级观察 / 逻辑分析仪 | `LED` 状态与命令一致，`PWM` 占空比随命令变化 |
| Soak | 默认 APP 长稳 | `scripts/test/soak_default_app.ps1` | `fault=0`、异常复位=0、`stale=0`、overflow / `cmd_drop` 不恶化 |
| Bench | release bench 采集 | `scripts/bench/collect_release_bench.ps1` | 采集完成并输出完整 CSV |
| Regression | 多板回归 | `scripts/test/run_multiboard_regression.ps1` | compile-only 或 smoke 步骤按配置通过 |
| BoardSpec | 板卡规格校验 | `scripts/board/validate_board_specs.ps1` | board spec 与 profile、memory、Cargo feature、BSP router、BSP 模块一致 |
| BoardSpec | 板卡接入本地门禁 | `scripts/board/check_board_onboarding.ps1` | board spec 校验通过，并完成 BoardSpec 派生的 compile-only 多板回归 |
| CNC | F103 fake bridge | `scripts/test/cnc_bridge.ps1 -FakeGrbl` | F103 输出 `CNCOUT`，fake `ok` 回灌后最终 `CNC STAT` 为 `completed` 且 `errors=0` |
| CNC | GRBL 只读探测 | `scripts/test/cnc_bridge.ps1 -ReadOnlyProbe` | `?` / `$I` / `$G` 有合法 GRBL 响应，不触发运动 |
| CNC | GRBL check mode 文件验证 | `scripts/test/cnc_bridge.ps1 -EnableCheckMode -NoResetOnStart` | 真实 GRBL 处于 `<Check|...>` 后，`F200Test.nc` 可完成 `sent=9`、`acked=9`、`errors=0` |
| CNC | 最小运动文件 check mode 验证 | `MINIMAL_MOTION_TEST.nc` | `lines=12`、`sent=12`、`acked=12`、`errors=0`，退出后 GRBL 为 `Idle` |
| CNC | 最小真实运动验证 | `MINIMAL_MOTION_TEST.nc` | X 轴 `+1mm/-1mm` 低速往返完成，最终 `sent=12`、`acked=12`、`errors=0`，GRBL 为 `Idle` |
| CNC | Hold / Resume 候选文件 check mode | `HOLD_RESUME_TEST.nc` | `lines=12`、`sent=12`、`acked=12`、`errors=0`，退出后 GRBL 为 `Idle` |
| CNC | Hold / Resume 真实验证 | `HOLD_RESUME_TEST.nc` + `CNC PAUSE/RESUME` | GRBL 进入 `Hold` 后恢复 `Run`，最终 `sent=12`、`acked=12`、`errors=0`，GRBL 为 `Idle` |
| CNC | C63A check mode 压力验证 | `CHECKMODE_STRESS_80.nc` / `CHECKMODE_STRESS_120.nc` | 79 行与 120 行均完成，最终 `completed/idle`、`errors=0` |
| CNC | C63A 安全真实运动压力验证 | `SAFE_REAL_STRESS_40.nc` | 40 行 XY 小范围相对运动完成，最终 `completed/idle`、`errors=0`，GRBL 为 `Idle` |

说明：
- 多板模式下，`cargo build` / `cargo build --release` 不作为正式测试入口；正式入口统一为 `scripts/build/build_board.ps1`。
- bench 当前只承诺 `board-f411-nucleo`。
- `board-f103c8-bluepill` 是低资源 compile-only profile，当前没有 C8T6 硬件测试记录，不承诺承载完整 CNC sender runtime。
- 真实 CNC 运动测试必须先完成独立安全确认；只读探测不包含 `$X`、`$H`、`G0/G1`、`M3/M4/M5`。
- `scripts/board/check_board_onboarding.ps1` 不执行 smoke、flash 或真实硬件动作，只作为 board spec / metadata / compile-only 本地门禁。

### 4.1 新板扩展的回归自束条件

为避免每次新增开发板都强制执行完整多板回归，新增板采用“影响范围自束”：

允许定向验证、不强制完整多板回归的条件：
- 变更只新增独立板级内容，例如 `memory/<board>.x`、`src/bsp/<board>.rs`、`src/bsp/mod.rs` 的 feature 路由、`scripts/config/board_profiles.json` 的新 profile、板级文档。
- 未修改 RTOS 核心层、共享设备层、默认 APP 公共逻辑、构建脚本公共逻辑。

此时最低验证要求：
- 新板 `release app` 构建通过。
- 新板烧录通过。
- 新板 `PING/ECHO/LED/PWM/STAT` smoke 通过。
- 新板 `LED/PWM` 物理复核通过。
- 至少保留一个既有参考板 compile-only 构建，默认使用 `f411-nucleo release app`。

必须执行完整多板回归的条件：
- 修改 `src/kernel.rs`、`src/task/`、`src/timer/`、`src/sync/`、`src/ipc/`。
- 修改 `src/platform/`、`src/device/`、`src/app.rs`、`src/main.rs`。
- 修改 `Cargo.toml` / `build.rs` / 通用脚本逻辑，并可能影响已有板。
- 修改启动、链接、异常、中断、任务注册等共享路径。

### 4.2 Rule-based 板卡接入门禁

当修改 `scripts/config/board_specs.json`、`scripts/config/board_profiles.json`、`memory/*.x`、BSP feature 路由或板卡接入文档时，应至少运行：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/check_board_onboarding.ps1
```

新板 bring-up 初期可以先做单板过滤：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/check_board_onboarding.ps1 -Board <board-name-or-alias>
```

该门禁包含：
- `scripts/board/validate_board_specs.ps1`
- 默认跳过 `scripts/board/generate_board_artifact_drafts.ps1`
- `scripts/test/run_multiboard_regression.ps1 -BuildMatrixSource BoardSpec -SkipSmoke`

如果需要同时生成 memory/profile/Cargo/BSP router 接入草案，可运行：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/check_board_onboarding.ps1 -EmitArtifactDrafts
```

若只需要检查 metadata，不需要构建，可运行：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/check_board_onboarding.ps1 -SkipRegression -EmitValidationReport
```

通过该门禁只代表板卡元数据与 compile-only 构建链路一致，不代表烧录、串口 smoke、LED/PWM 物理复核或外部设备链路已经验证。

## 5. 当前通过情况

### 5.1 构建与回归

| 项目 | 状态 | 说明 |
|---|---|---|
| `host_tests` | PASS | `2026-05-28`，`8/8` 用例通过 |
| `board-f411-nucleo` APP release 构建 | PASS | `runs/build/20260512_191628_f411-nucleo_release_app/` |
| `board-f411-nucleo` bench release 构建 | PASS | `runs/build/20260512_191756_f411-nucleo_release_bench/` |
| `board-f407vet6-c63a` APP release 构建 | PASS | `runs/build/20260512_234659_f407vet6-c63a_release_app/` |
| `board-f303vct6-generic` APP release 构建 | PASS | `runs/build/20260528_221554_f303vct6-generic_release_app/` |
| `board-f303vct6-generic` uart-probe release 构建 | PASS | `runs/build/20260528_215338_f303vct6-generic_release_uart-probe/` |
| `board-f103c8-bluepill` APP release 构建 | PASS_COMPILE_ONLY | `runs/build/20260512_191705_f103c8-bluepill_release_app/`；仅代表 C8T6 profile 可构建，未做 C8T6 实板 smoke/soak |
| `board-f103rct6-generic` APP release 构建 | PASS | `runs/build/20260512_191628_f103rct6-generic_release_app/` |
| 多板回归脚本 | PASS | `runs/regression/20260512_195002/`，`pass=4 fail=0 skip=2` |
| F303 BoardSpec 单板门禁 | PASS | `runs/board_onboarding/checks/20260528_221534_255_pid29120/`，`pass=2 fail=0 skip=1` |
| F303 optional build 门禁 | PASS | `runs/board_onboarding/checks/20260528_221534_255_pid29120/`，包含 app 与 uart-probe compile-only |
| BoardSpec 本地门禁 | PASS | `runs/board_onboarding/checks/20260528_215621_577_pid31256/`，`pass=2 fail=0 skip=1` |
| BoardSpec artifact drafts | PASS | `runs/board_onboarding/artifact_drafts/f303_final/`，生成 F303 接入草案 |

### 5.2 板级 APP 与硬件

| Board | 状态 | 说明 |
|---|---|---|
| `f411-nucleo` smoke | PASS | `PING/ECHO/LED/PWM/STAT` 已通过历史与当前阶段复核 |
| `f411-nucleo` `1h soak` | PASS | 历史基线 `runs/soak/20260420_113744/`，`fault=0`、`stale=0`、overflow=0 |
| `f411-nucleo` `LED/PWM` 物理复核 | PASS | `PA5` / `PA8` 行为与命令一致 |
| `f407vet6-c63a` 烧录 | PASS | `runs/flash/20260512_234726_f407vet6-c63a/` |
| `f407vet6-c63a` smoke | PASS | `runs/smoke/20260512_234847_f407vet6-c63a/`，`PING/ECHO/LED/PWM/STAT` 命令层通过 |
| `f407vet6-c63a` `LED/PWM` 物理复核 | PASS | `PD5` LED 与命令一致；`TIM4 CH1..CH4 / PD12..PD15` PWM 逻辑分析仪复核通过 |
| `f407vet6-c63a` `1h soak` | PASS | `runs/soak/20260514_155039/`，`7748/7748` 命令通过，`fault=0`、`stale=0`、overflow=0 |
| `f303vct6-generic` probe 枚举 | PASS | ST-LINK/V2-1 `0483:374b:066DFF575285514867225020` 与 ST-LINK VCP `COM24` 已识别；外接 USB2TTL `COM14` 已拔掉 |
| `f303vct6-generic` uart-probe 烧录 | PASS | `runs/flash/20260526_214719_f303vct6-generic/` |
| `f303vct6-generic` 固件运行迹象 | PASS | 读 `GPIOE_ODR` 可见 `PE8` 位变化，说明 `uart-probe` 固件在运行 |
| `f303vct6-generic` AppUart TX 输出 | PASS | 板载 ST-LINK VCP `COM24` 收到 `uart-probe` 输出；路由确认为 `USART1 PC4/PC5` |
| `f303vct6-generic` AppUart RX / smoke | PASS | `runs/smoke/20260528_222218_f303vct6-generic/`，`COM24` + profile DTR/RTS + `0xFF` 过滤后 `PING/ECHO/LED/PWM/STAT` 命令层通过 |
| `f303vct6-generic` `60s soak` | PASS | `runs/soak/20260528_222230/`，`184/184` 命令通过，`fault=0`、`stale=0`、`rxov=0`、`txov=0`、`rxerr=0`、`retry=0` |
| `f303vct6-generic` `5min soak` | PASS_WITH_RETRY | `runs/soak/20260528_221603/`，`916/916` 命令通过，`fault=0`、`stale=0`、`rxov=0`、`txov=0`、`cmd_drop=0`；仍有 `command_retries=2` / `ERR unknown=2` / `rxerr=3`，说明 RX 噪声风险未完全消除 |
| `f303vct6-generic` `PWM` 物理复核 | PASS | 用户确认 PA8/TIM1_CH1 PWM 通过；smoke 命令返回与物理输出已完成最小闭环 |
| `f303vct6-generic` `LED` 物理复核 | PENDING | 尚未确认 PE8 LED 与命令一致 |
| `f103rct6-generic` smoke | PASS | `PING` 已在 `COM20` 复验返回 `PONG` |
| `f103rct6-generic` `1h soak` | PASS | 历史闭环样本 `runs/soak/20260422_f103_retry_1h/`，`8392/8392` 命令通过 |
| `f103rct6-generic` `LED/PWM` 物理复核 | PASS | `PC13` / `PA8` 行为与命令一致 |
| `f103rct6-generic` 烧录 | PASS | `runs/flash/20260509_155736_f103rct6-generic/` |

### 5.3 bench

| 项目 | 状态 | 说明 |
|---|---|---|
| F411 bench 历史稳定基线 | PASS | `runs/bench/20260331_143830/` |
| 当前 HEAD F411 bench 复验 | PASS | `runs/bench/20260421_171257/`，bench 完整采集并恢复输出 CSV |

### 5.4 Phase 2 CNC 前置验证

| 项目 | 状态 | 说明 |
|---|---|---|
| F103RCT6 初始 `CNC STAT` | PASS | `state=disconnected`、`machine=unknown`、`sent=0`、`acked=0`、`errors=0` |
| Fake GRBL bridge | PASS | `$I` job 与 `F200Test.nc` 均已完成闭环，`F200Test.nc` 结果为 `lines=9`、`sent=9`、`acked=9`、`errors=0` |
| 真实 GRBL 只读探测 | PASS | `?`、`$I`、`$G` 返回合法 GRBL 状态和版本信息 |
| 真实 GRBL 无运动控制 | PASS | `$X` + `G4 P0.1` 通过 F103 bridge 完成，`sent=2`、`acked=2`、`errors=0` |
| 真实 GRBL check mode 文件验证 | PASS | `$C` 后确认 `<Check|...>`，`F200Test.nc` 9 行全部发送并 ACK，退出后 GRBL 为 `Idle` |
| 最小真实运动候选文件 check mode | PASS | `MINIMAL_MOTION_TEST.nc` 12 行全部发送并 ACK，F103 `errors=0`，退出后 GRBL 为 `Idle` |
| 最小真实运动控制 | PASS | `MINIMAL_MOTION_TEST.nc` 完成 X 轴 `+1mm/-1mm` 往返；最终 `state=completed`、`sent=12`、`acked=12`、`errors=0` |
| Hold / Resume 候选文件 check mode | PASS | `HOLD_RESUME_TEST.nc` 12 行全部发送并 ACK，F103 `errors=0`，退出后 GRBL 为 `Idle` |
| Hold / Resume 真实控制 | PASS | C63A bridge 下 GRBL 进入 `Hold` 并恢复 `Run`，最终 `state=completed`、`sent=12`、`acked=12`、`errors=0` |
| C63A check mode 压力验证 | PASS | `CHECKMODE_STRESS_80.nc` 与 `CHECKMODE_STRESS_120.nc` 已通过；120 行最终 `completed/idle`、`errors=0` |
| C63A 安全真实运动压力验证 | PASS | `SAFE_REAL_STRESS_40.nc` 完成 40 行 XY 小范围真实运动；最终 `completed/idle`、`errors=0`，GRBL 为 `Idle` |
| 完整真实运动控制 | PARTIAL | 最小运动、hold/resume、40 行安全运动已通过；回零、主轴、abort 和真实加工文件未验证 |

## 6. 当前测试基线

| 类型 | 基线目录 | 用途 |
|---|---|---|
| F411 APP smoke | `runs/smoke/20260420_113043_f411-nucleo/` | F411 默认 APP 烟雾基线 |
| F411 `1h soak` | `runs/soak/20260420_113744/` | F411 长稳基线 |
| F103 `1h soak` 闭环样本 | `runs/soak/20260422_f103_retry_1h/` | F103 默认 APP 显式 `ERR line_drop` + 受控重试后的长稳基线 |
| F407 `1h soak` | `runs/soak/20260514_155039/` | F407 默认 APP UART4 长稳基线 |
| F411 release bench 历史稳定基线 | `runs/bench/20260331_143830/` | 当前已知完整 bench 基线 |
| 当前 HEAD bench 复验 | `runs/bench/20260421_171257/` | 当前 HEAD bench 完整采集样本 |
| F103RCT6 Phase 2 构建 | `runs/build/20260509_164102_f103rct6-generic_release_app/` | CNC bridge 当前构建基线 |
| F103RCT6 Phase 2 烧录 | `runs/flash/20260509_164110_f103rct6-generic/` | CNC bridge 当前烧录基线 |
| F407 C63A 默认 APP smoke | `runs/smoke/20260512_234847_f407vet6-c63a/` | F407 UART4 bring-up 基线 |
| 多板回归 | `runs/regression/20260512_195002/` | 当前 HEAD compile-only 回归基线，覆盖 F411/F407/F103C8 等构建 profile；其中 F103C8 未做硬件验证 |

## 7. 当前结论
- F411 默认 APP、bench、`1h soak` 均有可用基线，当前阶段可作为稳定参考板。
- F407VET6 C63A 已完成新增板级 profile、release build、flash、UART4 默认 APP smoke、`LED/PWM` 物理复核和 `1h soak`；当前只作为多板扩展验证板，不承诺 bench/CNC 直连。
- F103RCT6 已从 C8 `20K RAM` 保守 profile 中拆出，当前使用 `256K/48K` 独立 profile，CNC sender 状态异常已关闭。
- `board-f103c8-bluepill` 继续作为低资源 compile-only profile 保留；当前没有 C8T6 实板验证记录，不作为完整 CNC sender runtime 目标。
- Phase 2 CNC 当前已完成“CortexOS Controller + PC bridge + GRBL”的工程原型闭环：只读探测、check mode 文件验证、最小真实运动、hold/resume 和 40 行安全真实运动均已通过。
- 当前结论不等同于可直接真实加工；回零、主轴、abort、真实加工文件和更高吞吐仍属于后续工程验证范围。

## 8. 后续非阻塞测试项
- F103 默认 APP 可继续积累更长时间 soak 样本，观察 `ERR line_drop` 和重试次数是否继续下降。
- F411 bench 可在结构性改动后重新采样，避免长期只依赖历史基线。
- CNC bridge 已达到阶段 2 原型收尾线；后续应优先优化实时控制延迟、AppUart 低频 `rxerr`、传输确认机制，再进入 `abort`、回零、主轴和真实加工文件验证。
- `24h soak` 当前不作为阶段阻塞项，仅作为后续长稳样本积累。

## 9. 调度器 QEMU 验证 2026-10-21

- 产品源码参照 `af69b2bba1dd4aeed5a267cccc6c299ca7c24993`，本轮未修改产品调度实现。
- 独立入口：[run_qemu_scheduler.ps1](scripts/test/run_qemu_scheduler.md)，WSL QEMU `8.2.2` / `netduinoplus2`，Rust target 为 `thumbv7em-none-eabihf`。
- 当前行为刻画：debug 与 release 均完成 10 个确定性场景和 1 个 SVC/SysTick/PendSV 真实任务闭环。
- 预期契约：4 个场景失败，涉及同级到期提前轮转和低优先级到期触发调度；尚未修复，不计为通过。
- 完整矩阵、通过标准和三次有效样本路径见 [验证报告](docs/dev/QEMU_SCHEDULER_VALIDATION.md)。宿主原有 8 项测试另行通过，不代表调度器宿主测试覆盖。
- 结论仅限模拟与受控状态验证，不覆盖完整产品板级支持、FPU 上下文、实机性能或全部任务交错；历史板级基线不因此升级为本轮复验。

## 10. 到期调度修补复验 2026-10-22

- `process_timeout_slot()` 仅恢复任务就绪，由 `tick_at()` 统一判断抢占；同级及低优先级到期不再单独触发提前轮转。不改变主动唤醒和信号量等待结果语义。
- QEMU 契约检查 debug、release 均通过 13 个确定性场景及 1 个真实任务闭环，`contract_gaps=0`；默认行为刻画同步为新基线并通过，原始四个失败样本保留。
- 宿主现有 8 项测试通过。多板 release APP 编译覆盖 F411/F407/F303/F103C8/F103RCT6，结果 5 PASS、0 FAIL；F411 release Bench 另行编译通过。
- 样本、具体断言和范围见 [验证报告第 7 节](docs/dev/QEMU_SCHEDULER_VALIDATION.md#7-到期调度修补-2026-10-22)。以上构建不代表实体板卡运行；未执行实机 smoke、Bench 测量或 CNC。

## 11. 原生 MPU 验证 2026-10-23

未关闭项的详细验收条件与环境矩阵见 [原生 MPU 剩余任务与验收手册](docs/dev/MPU_IMPLEMENTATION_TODO.md)。本节记录已有结果，不将待执行目标计为 PASS。

- 保护模型/MPU 属性编码/完整范围/预算/回绕截止宿主测试 8 项，加原有协议和缓冲区 8 项，共 16 项通过。
- 原生保护路径 QEMU debug/release 各 7 组通过：非特权与受控调用、基本/浮点现场、阻塞恢复，以及内核 RAM、别域、外设、guard、XN 和旧域权限撤销。
- 既有调度契约仍通过 13 个确定性场景与 1 个真实中断切换闭环，覆盖同级时间片延续与已有 PendSV 请求保留。五板 release APP 与 F411 release Bench 编译 6 PASS，实机 APP/Bench 未因此复验。
- F411 专用验证固件与完整保护 APP 分开验收；实机结果、原始日志和失败样本见 [MPU 验证报告](docs/dev/MPU_NATIVE_VALIDATION.md)。
- 尚未完成：五任务私有数据和复制消息迁移、授权设备句柄、真实 APP/Fake Bridge/日志压力与截止竞争专项、正常保护 APP 的健康/看门狗及实机验收。当前不将完整方案标记完成，不把无 MPU 兼容任务或 Bench 宣称为已隔离。

## 12. 静态服务授权推进 2026-10-23

- 新静态策略和容量契约的宿主矩阵共 28 项通过；MPU QEMU debug/release 七组各通过，core 增加句柄伪造、方向授权、安装限制及多信号隔离检查。
- 调度 release 继续通过 13 确定性 + 1 真实闭环；五板 APP 和 F411 Bench release 构建 6 PASS、0 FAIL、2 SKIP。新增 F411 MPU probe 仅完成构建，本轮未烧录。
- 证据、用例和限制见 [验证报告第 8 节](docs/dev/MPU_NATIVE_VALIDATION.md#8-静态服务授权推进-2026-10-23)。只有信号 gate 实际接入对象策略，其他服务及完整 N04/N05/N07-N25 不能记为通过。

## 13. 五域启动镜像推进 2026-10-23

- 宿主 35 项通过；原生 MPU QEMU debug/release 七组各通过，core 新增五种真实业务状态布局的独立初始化、非特权执行、私有写入和切换后保留，以及整批创建拒绝不改哨兵/任务创建计数。
- 调度 release 仍为 13 确定性 + 1 真实闭环通过；五板可信 APP/F411 Bench release 构建 6 PASS、0 FAIL、2 SKIP。正式构建增加 map/哈希产物；本轮 F411 专用 release 只构建未烧录。
- 专用五域入口不等于五任务生产 APP，普通 `CORE/JOB` 全局存储仍待迁移；服务资源整体失败原子性、完整 MSP/任务栈预算及新版 F411 验收仍缺。N02/N03 保持部分实现，保护 APP 编译守卫保留。
- 原始失败样本、修正及新证据见 [验证报告第 9 节](docs/dev/MPU_NATIVE_VALIDATION.md#9-五域类型化启动镜像推进-2026-10-23)。未执行实机 smoke、看门狗、Fake Bridge 或长稳，不复用旧硬件镜像替代本轮验收。

## 14. 共用等待与握手压力 2026-10-23

- 宿主 48 项通过，新增等待核心 13 项含固定种子 10,000 次截止竞争；生产信号与 tick 超时已接入唯一内核服务等待表。
- MPU QEMU debug/release 七组各通过；core 各完成 10,000 次真实阻塞握手、压力区间至少 20,000 次切换，结束 pending=0。目标等待表本体 244 B；这不是完整资源预算或实机时延测量。
- 调度 release 13+1 通过，多板可信 APP/F411 Bench 构建 6 PASS、2 SKIP；F411 专用 release 新固件仅编译未烧录。
- 样本、计数、原始 stale-region 失败和范围见 [验证报告第 10 节](docs/dev/MPU_NATIVE_VALIDATION.md#10-共用等待记录与真实握手压力-2026-10-23)。实际驱动截止竞争、正式 ABI、消息/RPC 和新版 F411 验收未完成，N07/N08/N22 不关闭。

## 15. SVC ABI v1 接入 2026-10-23

- 时钟/信号已走版本化选择字、对象授权及 R0 状态/R1 数据分离；普通错误通过分类 Result 返回，原型选择字只保留 probe 适配。
- 宿主 61 次检查执行通过（60 个不同测试体，票据耗尽单元跨两个二进制重复执行）；MPU QEMU debug/release 各七组通过，包含 v1 全宽标量、错误输入/权限、Flash/arena 请求和 10,000 次实际阻塞握手。
- 调度 release 13+1 通过；五板可信 APP/F411 Bench 编译 6 PASS、2 SKIP；F411 专用 release 只编译未烧录。
- [验证报告第 11 节](docs/dev/MPU_NATIVE_VALIDATION.md#11-svc-abi-v1-时钟与信号接入-2026-10-23) 列出原始样本与边界；[ABI 规格](docs/dev/MPU_SYSCALL_ABI_v1.md) 仅覆盖当前已实现操作，192 B 消息、设备/日志/RPC、旧入口完整迁移与新版实机仍未验收。

## 16. 复制消息专项复验 2026-10-23

- 宿主 74 次检查执行通过（73 个不同测试体）；生产消息池、收发请求编码和 Failed 唯一完成已有覆盖。
- MPU QEMU debug/release 七组各通过；core 验证真实 RX 组帧→命令域解析的完整 192 B 副本、八条 FIFO、队满、短接收、发送未提交超时和阻塞后恢复，保留原浮点/权限/10,000 次信号握手。
- 两 profile 总完成计数 started=10012、granted=10008、timed_out=3、failed=1、pending=0，等待表本体 248 B；不构成实际截止 IRQ 压力或微秒性能结论。
- 调度 release 13+1 通过；五板可信 APP/F411 Bench release 构建 6 PASS、0 FAIL、2 SKIP；F411 专用 release 仅编译未烧录。
- [验证报告第 12 节](docs/dev/MPU_NATIVE_VALIDATION.md#12-复制消息闭环与-rx-栈修正-2026-10-23) 保留原 guard/脚本误判/测试编排失败及复验路径。完整恶意输入输出、实际截止竞争、整体启动事务/最终栈预算、RPC/设备/日志、正常 APP 与新版实机仍待验收，N09 不关闭。

## 17. 组合启动与恶意范围复验 2026-10-23

- 宿主 78 次执行通过（77 个不同测试体），新增身份预览与生产共用逻辑；MPU QEMU debug/release 各七组通过。
- 组合启动十类配置拒绝逐次验证无任务/哨兵/创建计数变化，随后合法配置成功，五次 trace 均在任务和策略提交后执行；范围限于已实现的镜像/静态策略/复制通道。
- 队列收发新增 null/内核/别域/MMIO/guard/跨界/溢出/活动帧拒绝且不取走消息；合法 Flash 输入、零载荷和不改输出尾部通过。
- 调度 release 13+1 通过，多板六项构建 PASS、两项 SKIP；F411 专用 release/debug 构建通过，均未烧录。
- [验证报告第 13 节](docs/dev/MPU_NATIVE_VALIDATION.md#13-组合启动事务与恶意收发范围-2026-10-23) 给出新样本、失败与限制；实际 IRQ 截止、完整现场/编码、未来设备/邮箱/日志绑定、最终栈预算及新版实机仍未验收，不关闭 N03/N05/N09。

## 18. 实际 SysTick 截止专项 2026-10-23

- MPU QEMU debug/release 各七组通过；core 新增接收/发送各 D-1/D/D+1 的六个真实 SysTick 场景，D 时在超时扫描前拒绝授予，且不吞消息、不迟到提交。
- 更高优先级非特权线程推迟调用者；固定 PendSV trace 观察器记录首次重新选择均为 D+5，截止前成功仍返回成功。未改写 TICKS、未使用 Handler 忙等或清除 PendSV。
- 六次重复完成及五次新等待中的旧票据完成均在 SysTick 拒绝；结束 started=10024、granted=10016、timed_out=7、failed=1、pending=0，原信号握手压力保留。
- 宿主 78 次执行、调度 13+1、多板六项构建通过；F411 专用 release/debug 仅构建未烧录。
- [验证报告第 14 节](docs/dev/MPU_NATIVE_VALIDATION.md#14-真实-systick-消息截止与旧票据-2026-10-23) 给出最终样本和逐项范围。真实 UART IRQ、硬件 tick 回绕、完整驱动/取消矩阵、正常 APP 与新版实机仍待验收，不关闭 N07-N09。

## 19. RPC 传输离线基线 2026-10-23

- 宿主 93 次执行通过（92 个不同测试体，含 12 个 RPC 纯逻辑）；MPU QEMU debug/release 各八组 PASS，原七组全部保留，另增独立 rpc 传输用例。
- RPC 通过按客户端/ID 邮箱路由、192 B 副本、短接收保留、队满与阻塞提交恢复、提交前超时与提交后 OutcomeUnknown、迟到/重复回复拒绝及五类绑定预检；不包含 Sender 业务状态机。
- 调度 13+1 PASS，兼容 release 构建 6 PASS、0 FAIL、2 SKIP；F411 rpc 专用 debug/release 仅构建未烧录，静态内核段 27652/25432 B，非运行栈或性能验收。
- 当前样本及哈希/计数/资源审计见 [验证报告第 15 节](docs/dev/MPU_NATIVE_VALIDATION.md#15-rpc-传输与离线基线收口-2026-10-23)。精确 RPC 回复截止 IRQ、真实 UART、正常五任务 APP、新版 F411、watchdog 和长稳仍缺；不得以此次通过关闭 N10 或整体方案。

## 20. Sender 业务核心与保护调用 2026-10-23

- 宿主 112 次执行 PASS（111 个不同测试体），包含新增 18 项业务/codec 和 1 项真实旧 sender_task 测试 I/O/CNCOUT 回归；不代替真实 IRQ/UART。
- MPU QEMU debug/release 各九组 PASS；新增 sender 在私有 arena 执行共用核心，通过生产 RPC 验证真实业务操作和两种提交后 OutcomeUnknown，不自动重发。
- ABORT/banner 不再自动续发、重复排队 Start 不重置进度；192 B 原文及 120 B/128 行/8192 B/32 在途容量保持。原传输、调度和上下文/故障测试保留。
- 调度 13+1、六项兼容构建 PASS；F411 sender 两 profile 仅构建未烧录，内核静态段仍为 25432/27652 B。最新证据见 [验证报告第 16 节](docs/dev/MPU_NATIVE_VALIDATION.md#16-sender-业务核心与保护-rpc-2026-10-23)。
- 受控 UART/输出、正常五任务和 PC Fake Bridge 串口工作流、完整恶意/截止矩阵、新版实机、watchdog、性能和长稳仍缺；N10/N14/N21 不关闭。

## 21. 受控 UART 基础 2026-10-24

- 宿主 124 次执行 PASS（123 个不同测试体），MPU QEMU debug/release 各十组 PASS；原九组保留，UART 专项为测试 I/O + 实际 SysTick/MPU，不是 F411 USART 寄存器验收。
- UART 明确覆盖两次实际阻塞成功和两次超时、完整记录提交/不就绪有界退出、过期写不补交、晚 RX 保留、方向/等待授权和输出范围；新增软件保存前缀拒绝回归。
- 调度 13+1、六项兼容构建通过；F411 专用两 profile 仅构建未烧录，静态内核段 27764/27904 B，非运行栈/性能。
- 最新证据及原失败见 [验证报告第 17 节](docs/dev/MPU_NATIVE_VALIDATION.md#17-受控-uart-基础与软件保存现场-2026-10-24)。真实 UART IRQ、日志/健康服务、正常 APP、新版实机/watchdog/性能/长稳仍缺，N11 不关闭。

## 22. 可靠输出与诊断复制基础 2026-10-24

- 宿主 137 次执行 PASS（135 个不同测试体）；MPU QEMU debug/release 各十一组 PASS，保留原十组，新增 output 复用生产任务侧格式化/ServiceTx、SVC/等待和真实 MPU。
- 两个独立 512 B×8 通道验证诊断队满计丢弃、可靠阻塞恢复、短缓冲保留和类型/权限拒绝；TX 满 ring 下保留私有记录，按完整记录执行 8:1 公平策略。output 为有限批次 20 次实际等待全部成功、pending=0，不是持续业务压力或 F411 UART 验收。
- 调度 13+1、六项兼容 release 构建 PASS，硬件 smoke 未执行。F411 core 专用 debug/release 仅构建，内核静态段 27968/27828 B，传输 owner 合计 17612 B，载荷预算不变。
- 原 debug TX guard 失败及拆帧修正、全部样本与哈希见 [验证报告第 18 节](docs/dev/MPU_NATIVE_VALIDATION.md#18-可靠输出与诊断复制基础-2026-10-24)。正常 APP、完整输出格式/矩阵、健康服务、真实 UART/Fake Bridge、F411/watchdog/运行栈/性能/长稳未验收，N12 及整体目标保持未关闭。

## 23. 控制健康与条件喂狗基础 2026-10-24

- 宿主 146 次执行 PASS（144 个不同测试体）；MPU QEMU debug/release 各十二组 PASS，保留原十一组。新增 health 使用真实 MPU/SysTick/生产 monitor/固定服务，设备为测试 I/O。
- 静态健康配置错误在发布前拒绝；不能替他人心跳/越权 feed，manager 也不能为 stale 成员喂狗；合法恢复后 feed，计数与设备调用次数有断言。固定健康/任务/trace/列表输出无内部地址，控制参数不截断大整数。
- 调度 13+1、六项兼容 release 构建 PASS；F411 core debug/release 仅构建，静态段 27996/27872 B，未烧录或做硬件 smoke。
- 原失败及所有证据见 [验证报告第 19 节](docs/dev/MPU_NATIVE_VALIDATION.md#19-控制健康与条件喂狗基础-2026-10-24)。健康/任务快照仍沿用 canary 扫描，100 us 预算未签收；正常五任务、完整设备/恶意矩阵、真实 watchdog 计时/复位、运行栈/性能/长稳待验收，N13 与整体目标未关闭。

## 24. 受保护快照与分步栈采样 2026-10-24

- 宿主 154 次执行 PASS（152 个不同测试体），MPU QEMU debug/release 各十二组 PASS，调度 13+1 与六项兼容构建 PASS。
- 新 SVC 每次最多读取 32 个栈字，受保护健康/任务查询只读历史缓存。覆盖进度/饱和/跨分步变化、同槽同栈复用清理、真实旧扫描对照及运行期旧扫描计数不增加；没有用实时 SP 估计替代 canary。
- F411 core release/debug 仅构建，静态段 28072/28188 B，新增采样元数据 196 B；未烧录、未测微秒时延/真实调用链峰值。
- 原失败与证据见 [验证报告第 20 节](docs/dev/MPU_NATIVE_VALIDATION.md#20-受保护快照与有界栈采样-2026-10-24)。采样值非瞬时全栈，正常周期/峰值覆盖、F411 100 us/20 ms、正常任务集成及实机/长稳仍待验收；相关 N 条目不关闭。

## 25. RX 统计任务侧复制协议 2026-10-24

- 宿主 160 次执行 PASS（158 个不同测试体），MPU QEMU debug/release 各十三组 PASS，调度 13+1 与六项可信兼容构建 PASS；硬件 smoke 未执行。
- 新 rx-stats 在真实 RX/命令/健康保护域使用生产任务侧适配和 RPC，覆盖独立邮箱、坏请求、源改写、短缓冲保留、轮询保留 ID、提交后超时与服务器继续服务；结束 14=12+1+1、pending=0、stale_replies=1。计数来自固定测试代码，不是真实 UART 组帧压力。
- F411 core release/debug 仅构建，静态段仍为 28072/28188 B。未新增载荷池、扩栈或放宽权限；Native/HIL 尚无 rx-stats case。
- 原时钟夹具失败和全部证据见 [验证报告第 21 节](docs/dev/MPU_NATIVE_VALIDATION.md#21-rx-统计复制协议-2026-10-24)。正常 RX/健康循环、跨服务串行化、五任务 APP、完整硬件矩阵、性能与长稳仍待验收，相关 N 不关闭。

## 26. 健康生产循环与有界诊断 2026-10-24

- 宿主 171 次执行 PASS（167 个不同测试体）；MPU QEMU debug/release 各十四组 PASS，调度 13+1、六项可信兼容构建通过，无硬件 smoke。
- 新 health-worker 运行生产 run/ServiceIo，在真实保护域验证周期报告、分批诊断、每轮八步采样、队满恢复、RX 统计超时/恢复，以及 stale 成员时管理者继续运行但不再 feed。start=1、feed=86/90、旧全扫描=0；设备仅记调用，不模拟实际 watchdog 复位。
- HealthPrivate 为 ARM 624 B，仍在原 8 KiB arena/4 KiB 栈内。启动临时帧和健康格式化帧拆分后复验通过，未扩栈/映射；F411 core 两 profile 仅构建，静态段 28072/28188 B，不是正常健康循环 HIL。
- 原失败、profile 计数变化和证据见 [验证报告第 22 节](docs/dev/MPU_NATIVE_VALIDATION.md#22-健康生产循环与有界诊断-2026-10-24)。正常五任务、持续负载/采样新鲜度、完整异常/IRQ/阻塞矩阵、实机栈/时延/watchdog/长稳仍未验收，N13/N16/N22 与整体目标不关闭。

## 27. TX 生产循环与 CNC STAT 2026-10-24

- 宿主 187 次执行 PASS（182 个不同测试体）；MPU QEMU debug/release 各十五组 PASS，调度 13+1、六项可信兼容构建 PASS，无硬件 smoke。
- 新 tx-worker 运行实际 TX run/ServiceIo，通过固定测试 UART sink 独立核对 1780 B，覆盖背压超时重试、单记录保留、CNC 三行一致快照、8:1、公平空闲等待及安静期自心跳。两 profile 均要求唯一合法有限空闲等待 pending=1，其他有限批次仍要求 pending=0。
- 宿主晚到诊断用例先失败再修复；专用 QEMU 增加真实 LogDrain 等待观察握手，不把旧 1740 B 绿色样本当作该交错已覆盖。在线三行/离线两行完整记录及短缓冲失败均有宿主断言。
- F411 core release/debug 仅构建，静态段 28072/28188 B，不执行新 TX 循环；未扩栈/映射或新增生产载荷池。TX 栈历史采样不是完整峰值/最坏界证明。
- 原失败、计数、资源与范围见 [验证报告第 23 节](docs/dev/MPU_NATIVE_VALIDATION.md#23-tx-生产循环与一致-cnc-stat-2026-10-24)。普通五任务、Sender/RX/命令循环、真实 UART/Fake Bridge/watchdog/性能/长稳仍待验收，N12/N16/N22 不关闭。

## 28. Sender 生产循环与受控输出 2026-10-24

- 宿主 198 次执行 PASS（192 个不同测试体），QEMU debug/release 各十六组 PASS，调度13+1与六项可信兼容构建 PASS，无硬件 smoke。
- 新 sender-worker 运行实际 Sender/TX run/ServiceIo，固定 UART peer 验证 reset/banner、两条原始 CNC 行和 ACK；可靠通道满时无提前记账，Bridge 精确144 B包含暂停/恢复、ABORT reset/banner不续发；已提交超时业务仍执行，旧回复只拒绝不重做。
- IRQ 实际观察诊断空闲等待；最终 debug pending=0、release=1，后者必须唯一匹配实际pid3/slot1及eligibility，不能要求高优先级采样后仍必有未到期等待。等待计数分别95=37+58、102=37+64+1。
- F411 core release/debug仅构建，静态段28072/28188 B，不执行新循环。Sender栈历史采样不是完整最坏界，10 ms sleep不是吞吐/无饥饿证明。
- 夹具时钟/栈/等待观察失败与原始样本见 [报告第24节](docs/dev/MPU_NATIVE_VALIDATION.md#24-sender-生产循环与受控-io-2026-10-24)。普通RX/命令、五任务装配、完整边界、实际UART/Fake Bridge/watchdog/性能/长稳待验收，N10/N14/N21不关闭。

## 29. RX 生产循环与统计公平检查点 2026-10-24

- 宿主210次执行PASS（203个不同测试体），QEMU debug/release各17组PASS，调度13+1、六项可信兼容构建PASS，无硬件smoke。
- 新rx-worker运行实际RX run/ServiceIo，192/193 B、队满两条丢弃、受损半行恢复、两条精确日志及真实2/2计数通过；持续输入时两个客户端各八次统计完成，初始放弃回复不挡住后续服务。两个客户端不是普通命令/健康循环。
- 两profile均27=26+1、pending0/stale1，continuous544 B、verified=true；RX栈历史空闲68/390字，不是完整最坏界，debug距离64字告警阈值仅4字，整合/实机余量仍待验收。
- F411 core两profile仅构建，静态段28072/28188 B，不运行新循环。原512 KiB Flash和RAM布局未扩；仅裁剪互斥观察器使该debug镜像可链接，套件仍执行全部17个ELF。
- 原构建/权限失败、栈实验和证据见 [报告第25节](docs/dev/MPU_NATIVE_VALIDATION.md#25-rx-生产循环与完整命令复制-2026-10-24)。命令/两服务串行化、五任务、实际UART错误/IRQ/Fake Bridge/watchdog/性能/长稳仍缺，N15不关闭。

## 30. 五任务专用测试 IO 与手册盘点 2026-10-24

- 已有宿主快照222次执行/214个不同测试体退出0；MPU QEMU debug/release各18组PASS，包含五个实际生产worker组合；调度13+1、可信兼容六项PASS/两项SKIP。逐目录索引及断言见 [报告第26节](docs/dev/MPU_NATIVE_VALIDATION.md#26-命令生产循环与五任务测试-io-2026-10-24)。本次文档盘点核对已有元数据/日志/哈希，不记成重跑。
- command-worker验证实际RX→命令→Sender→TX、两RPC串行、原控制/错误回复、两条Bridge行/ACK、完整STAT/TASK、健康/采样报告和条件feed；末尾仅保留身份/对象/eligibility均核对的两条合法接收等待。每个入口确认非特权。
- 测试仍有PROBE启动、已知pid和固定IRQ设备后端；watchdog只统计start/feed。F411 core两profile仅构建，不运行完整五任务；没有新版实机、真实串口Fake Bridge或watchdog复位结果。
- 普通保护APP编译守卫保持；完整来源/恶意现场/服务截止/容量矩阵、持续负载、完整PSP/MSP与F411性能/长稳均待验收。debug RX历史空闲单项68字/组合72字不是最坏栈证明，不关闭N15/N17/N21或整体目标。
- 手册1.25与证据审查见 `runs/mpu-handbook-audit/20261024-v1_25-r2/`，仅检查结构、引用、已有快照和哈希，不替代任何固件测试或F411必需项；板上状态未重新核验。

## 31. 共享装配与实际身份绑定 2026-10-24

- 宿主229次执行/219个不同测试体PASS，新增配置测试逐一检查2520种合法角色分配的精确授权、拒绝、RPC/HealthSpec与37槽/11552 B容量；不是全部ABI参数矩阵或CPU隔离证明。
- MPU QEMU debug/release各18组PASS；command-worker先占一个可信槽，再经生产images/config/publish注册五个APP到pid2-6、members124、TASK掩码127。实际生产入口确认非特权，原协议/两RPC/健康路径继续通过；MSP底部128 B哨兵提交后及最终完整。
- 原启动现场破坏已通过缩短策略/Result临时值生命周期修正，没有放宽上下文检查、扩MSP/APP栈或删guard。采样与局部帧不等于完整峰值；RX debug余量仍待验。
- 调度13+1 PASS，可信兼容六项PASS/两项SKIP；F411 core两profile仅构建，静态段仍28072/28188 B，GC不运行完整APP。样本、原失败和范围见[报告27](docs/dev/MPU_NATIVE_VALIDATION.md#27-共享装配与动态任务身份-2026-10-24)。
- 普通main/时钟/BSP/构建身份、装配失败专项、完整矩阵/预算、持续负载及F411实机尚缺；测试命令入口仍有PROBE包装，不能称正常保护启动已通过。守卫保留，只有N01关闭，未烧录且板上状态未重新核验。

## 32. 首任务时钟与挂起异常 2026-10-24

- 宿主235次执行/225个不同测试体PASS，新增六个配置测试；MPU QEMU debug/release各19组PASS；调度两profile均13+1 PASS；多板可信兼容六项PASS/两项SKIP。逐目录索引见[报告28](docs/dev/MPU_NATIVE_VALIDATION.md#28-首任务时钟与挂起异常交接-2026-10-24)。
- command-worker和boot-pending直接执行生产register/五入口，原型权限全0，时钟由一次性可信SVC启用；后者实际设置两pending位，验证屏蔽期间tick/切换0、首个PendSV仍为初始PSP/入口PC且无重新发起的调度请求，十次明确拒绝/seen7。
- 首个切换的tick观测3不作性能门槛。配置测试覆盖完整纯逻辑分组矩阵，实际QEMU只覆盖默认有效分组及无抢占组拒绝；FAULTMASK硬件改写、带pending取消、完整恶意现场及首用FP均待补。
- F411 core仅构建，静态段release28072/debug28196 B，不是完整APP/运行栈或实机验收。MSP哨兵、局部帧与RX历史余量不替代最坏栈证明；真实UART/Fake Bridge/watchdog/性能/长稳仍待验收。
- 过程中的输入变化整组按failed保留，不用19个PASS标记抵消；最终候选已在输入冻结后重跑并审计。普通main/BSP/构建身份和守卫保持，只有N01关闭，未烧录且板上状态未重新核验。

## 33. 首次浮点状态与静态授权 2026-10-24

- 宿主239次执行/229个不同测试体PASS；MPU QEMU debug/release各22组PASS，原19组保留并增加三个FP专项；调度两profile均13+1 PASS，多板可信兼容六项PASS/两项SKIP。样本、原失败和输入/ELF核对见[报告29](docs/dev/MPU_NATIVE_VALIDATION.md#29-首次浮点状态与静态-fpu-权限-2026-10-24)。
- 原始裸入口样本实际读到可信/前任务/IRQ的FP残留。静态Domain::FPU、完整初始化扩展帧及首次/切换恢复修正后，两个授权任务首次33项全0，全部S0-S31/FPSCR模式跨65/64轮无差异，基本任务64轮；两个负向样本要求准确NOCP/CPACR及先前任务回执。
- F411 core两profile仅构建，静态段28072/28196 B；三个新专项仅QEMU。默认五任务权限仍0、无PROBE/FPU依赖；生产组合和MSP哨兵继续通过，不等于完整PSP/MSP或实机性能验收。
- 完整整数模式、对齐/恶意现场、IRQ嵌套、正常main/BSP/构建、真实UART/Fake Bridge/watchdog/性能/长稳及F411仍待验收。N18和整体目标不关闭，普通保护APP守卫保留；未烧录，板上状态未重新核验。

## 34. 全清单预检、重试与 RX 栈回归 2026-10-24

- 当前冻结输入的宿主241次执行/231个不同测试体PASS；MPU QEMU debug/release各完整23组PASS；调度双profile各13+1 PASS；五板可信APP/F411 Bench六项构建PASS，两项SKIP。完整路径和范围见[报告30](docs/dev/MPU_NATIVE_VALIDATION.md#30-全清单启动预检与-rx-栈收敛-2026-10-24)。
- boot-rollback逐次检查五次配置/后端失败无arena/TCB/就绪/授权/claim/等待/时钟残留，修正后不重置直接成功；五次trace均在全提交后，测试watchdog恰启动一次。软件绑定预检不证明真实硬件启动/复位。
- RX私有状态增加64 B暂存至276 B，原arena/栈/guard及命令容量不变；宿主检查残留尾部不重放及超界报告拒绝。debug局部帧input312→256 B、统计服务256→200 B；最终RX单项历史空闲82字、三组合86字，未降低原告警阈值，但完整PSP/MSP峰值仍未签收。
- 原23组debug尝试在boot-pending因64字余量告警失败，记录保留；四组中间专项不冒充全量。新全量两profile验证原FP/队列IRQ/调度契约仍成立，等待计数及两条指定eligible接收保持原断言。
- F411专用core两profile仅构建，静态段仍28072/28196 B；兼容的F103 debug及硬件smoke跳过分别记录，不计为通过。新用例仅QEMU，普通保护APP入口、完整服务/异常/资源/压力及F411仍缺，N02-N25不关闭；未烧录，板上状态未重新核验。

## 35. 共享核心配置与显式 MPU 初始化 2026-10-24

- 宿主245次执行/235个不同测试体PASS，新增四项周期/频率/配置/来源校验；MPU QEMU debug/release各完整23组PASS；原调度两profile各13+1 PASS；兼容六项构建PASS/两项SKIP。目录与原失败见[报告31](docs/dev/MPU_NATIVE_VALIDATION.md#31-共享核心启动配置与显式-mpu-初始化-2026-10-24)。
- 生产main/QEMU共用架构停止时钟配置；boot-pending新增六次实际拒绝后配置寄存器不变，原十次prepare/seen7/pending交接保留。MPU由可信入口显式初始化，原未初始化创建拒绝在初始化前验证，没有删除原断言。
- 三个FP用例保持首次零状态/寄存器模式/权限拒绝；QEMU启用UsageFault与生产一致，负向FP为异常6/NOCP/HFSR0，不沿用旧强制HardFault现场作预期。
- F411 core两profile仅构建，text114788/380156 B、静态RAM28072/28196 B；五板可信APP/F411 Bench仅编译，F103 debug默认禁用和硬件smoke跳过各自列明。新核心路径尚无本轮实机结果。
- RX debug单项82字、三个组合78/86/86字历史余量；原栈/容量/告警阈值未改，但完整预算及正常APP/矩阵/持续负载/F411仍待验收，普通保护APP守卫保留，只有N01关闭。未烧录，板上状态未重新核验。

## 36. 五域跨域读写矩阵 2026-10-24

- 当前宿主248次执行/238个不同测试体PASS；MPU QEMU debug/release各24组、63次独立执行PASS。每profile新增40个矩阵样本，完整覆盖20个有向关系各读/写一次；24个ELF中矩阵使用一个ELF并为每个参数新建进程，不写成63个不同固件。
- 五域均创建，源域自身访问/CONTROL/合法SP先验证；越域必须在准确LDR/STR PC产生MemManage/CFSR0x82和正确MMFAR，其他域标记不变。零PROBE/FPU权限与原栈/布局不变，不以软件检查代替CPU访存。
- 原23组仍执行；调度/多板/F411专用构建仅复核报告31已有样本的输入/固件/map匹配，本轮未重跑或烧录。完整路径、原失败、计数和判定范围见[报告32](docs/dev/MPU_NATIVE_VALIDATION.md#32-五域跨域读写完整-qemu-矩阵-2026-10-24)。
- K02.2专用QEMU维度有证据，不等于完整K02/N02或正常保护APP通过；实机、业务所有权、其他矩阵、PSP/MSP与性能/长稳仍待验收，只有N01关闭。

## 37. F411 五任务仅链接审计 2026-10-24

- `mpu-layout` 两 profile 仅链接通过；真实 BSP、五 worker/装配及服务存储保留，未运行。Flash 加载 release/debug 123296/375212 B，内核静态 RAM 27732/27848 B；176 B ARM 描述给出实际状态尺寸/对齐，ALLOC/LOAD 地址及冻结布局匹配，不是完整初始化开销或 PSP/MSP 预算。
- 完整无硬件检查通过：三 ELF 烧录拒绝、一普通 core 到达 stub 的正向对照、六配置拒绝、六报告损坏/越界拒绝。stub 子进程路径已确认，未调用真实探针；其 `runs/flash/` 目录不计真实烧录/HIL。
- 新执行宿主248次/238个不同测试体、五板可信 APP/F411 Bench 六构建 PASS，两项有依据的 SKIP；F411 core 两 profile 仅构建。MPU 24组/63次及调度13+1双profile复核未变输入/产物后复用，未新运行 QEMU。
- 目录、原四次验证器 FAIL 和当前证据见[报告33](docs/dev/MPU_NATIVE_VALIDATION.md#33-真实-bsp-五任务链接审计-2026-10-24)。链接审计卡不关闭 N03/N17/N23；完整预算、正常保护 APP、持续负载与 F411 均待验收，只有 N01 关闭，未烧录。

## 38. 五域初始化预算 2026-10-24

- 生产ImageLayout可const求值，ARM v2/336 B描述与运行期初始化共享同一规划器；五域头各8 B、实际填充0，数据11304 B已用+25560 B未用=36864 B闭合。未用数据不等于PSP余量，完整调用链/PSP/MSP预算仍为false；数值与缺口见[资源预算](docs/dev/MPU_RESOURCE_BUDGET_v1.md)。
- 新执行宿主251次/241个不同测试体PASS，MPU QEMU两profile各完整24组/63次PASS，layout/core两profile仅构建、兼容六构建PASS/两SKIP。原调度13+1双profile仅复核未变输入/ELF/原始结果后复用，未新执行。
- 无硬件完整检查通过三layout拒绝、一core到达stub正向对照、六配置拒绝、16描述/字段/越界/旧版本拒绝；不计真实烧录。CFI/反汇编归档，不从空StackSizes或CFA偏移推导栈量。
- 原E0310编译失败与stable空元数据失败均保留，当前正式入口移除试验参数；路径和范围见[报告34](docs/dev/MPU_NATIVE_VALIDATION.md#34-五域初始化预算与常量规划-2026-10-24)。普通保护APP、完整预算/矩阵、性能/长稳与F411继续待验收，只有N01关闭，未烧录。

## 39. 调用栈证据提取 2026-10-24

- 新执行Rust宿主251次/241个不同测试体及26个独立Python工具用例PASS。fixture仅由GNU ARM组装/链接，不执行；回归不代替MPU/实机或分析器形式化证明。
- layout两profile显式StackAuditPython完成提取，分别255/3292个有尺寸函数、1249/7860条调用边；17入口的完整普通链均未知，PendSV缺尺寸明确保留。全部full_call_chain/interrupt_nesting/complete_budget标记仍false，未签收完整栈预算。
- 新兼容六构建PASS/两SKIP、F411 core两profile与默认layout仅构建；原3+1 stub对照、六配置/16报告拒绝和新增参数两种拒绝通过，无真实烧录。MPU24组/63次和调度13+1双profile仅复核不变依赖/产物后复用，未新执行QEMU。
- 产物及边界见[报告35](docs/dev/MPU_NATIVE_VALIDATION.md#35-thumb-调用栈证据提取-2026-10-24)和[调用栈审查v1](docs/dev/STACK_AUDIT_v1.md)。固件源码和ELF内容未因提取改变，普通APP守卫、完整预算/业务/实机缺口不变，只有N01关闭。

## 40. 汇编边界与条件调用链 2026-10-24

- PendSV/SVCall_Handler补尺寸，八个汇编入口与已分配节对照无指令变化；ELF整体因元数据不同，不宣称哈希相同。两profile图为256/3293函数、1248/7857调用边，具体DWARF noreturn契约44/66条均独立核验。
- release普通软件条件值RX368 B、kernel::init72 B、链接审计Reset80 B，debug仅审计Reset160 B；Reset不是正常APP启动，均不构成完整PSP/MSP。PendSV已解析但跨栈等缺口仍保留，三个完整预算验证位继续false。
- 新执行Rust251次/241个不同测试体及Python31项PASS，MPU debug/release各完整24组/63次PASS，原调度两profile各13+1 PASS；兼容六构建PASS/两SKIP，native core两profile和layout仅构建。不是复用旧QEMU结果，也无硬件smoke。
- 非烧录3拒绝+1 stub正向、六配置/16报告拒绝通过；原Python setUpClass失败保留并以新ID全量重跑。样本、计数和范围见[报告36](docs/dev/MPU_NATIVE_VALIDATION.md#36-汇编边界与-noreturn-调用链-2026-10-24)。只有N01关闭，普通APP守卫及完整业务/预算/实机缺口不变，未烧录。

## 41. SP 写回与有界表分派 2026-10-24

- 新执行Rust251次/241个不同测试体与Python43项PASS；fixture仅编译/链接不执行。layout两profile仅提取，ELF与报告36逐字节相同；无局部缺口函数210/3200，解析12/1张表，增加release BSP::take普通软件条件值264 B。
- 无符号区间、实际LLVM单字SP写回及只读TBB/TBH均有正反例；比较/分支、表项/目标和整数放宽位置可追溯。IT相关性、栈槽值别名及间接调用仍保留缺口；三个完整预算验证位false，不将普通条件值当PSP/MSP签收。
- 新兼容六构建PASS/两SKIP、native core两profile/默认layout仅构建；非烧录3+1 stub对照、六配置/16报告拒绝通过，无真实探针或烧录。本批MPU及调度双profile只复核未变实际输入/固件/原始结果后复用，未重新执行QEMU。
- 样本及中间证据见[报告37](docs/dev/MPU_NATIVE_VALIDATION.md#37-sp-写回与有界表分派-2026-10-24)。普通保护APP、完整资源/矩阵/持续业务及F411性能/长稳仍待验收，只有N01关闭。

## 42. IT 上下文与标志路径 2026-10-24

- 新执行Rust251次/241个不同测试体、Python53项PASS；fixture仅编译/链接。IT按真实上下文解码并记录NZCV执行/跳过，未知效果扩大集合；包含全部条件真值、显式标志写、坏IT和成本聚合正反例，不证明异常ITSTATE恢复。
- layout两profile只提取，ELF与报告37逐字节相同。release TX普通软件条件值128 B、局部72 B；12处SVC及完整CPU异常/PSP/IRQ/MSP成本仍另列，完整预算验证位false。debug RX仍有未证明栈槽同值关系的表分派缺口。
- 新兼容六构建PASS/两SKIP，native core双profile和默认layout仅构建；非烧录3+1 stub对照、六配置/16报告拒绝通过。MPU及调度双profile仅复核未变输入/固件/原始结果后复用，本批未重跑QEMU或烧录。
- 原52项工具测试中一项错误负例预期FAIL保留，改用真正可能漏检的条件组合且保留unknown断言后新ID全量通过。当前样本与限制见[报告38](docs/dev/MPU_NATIVE_VALIDATION.md#38-it-上下文与-nzcv-路径-2026-10-24)；只有N01关闭，普通APP/完整资源与实机仍待验收。

## 43. 局部字同值与失效 2026-10-24

- 新执行Rust251次/241个不同测试体、Python68项PASS；fixture仅编译/链接。明确覆盖前驱交集、已初始化未知、部分/未知存储、调用/异常、生命周期、容量及32位回绕正反例。
- 真实回绕反例曾使工具错误给出有限值，原68项中一失败保留；修有效地址规范化后，同一fixture/断言新ID全量通过，不将其记为RTOS或硬件故障。中间66项和预回绕构建不拼接最终结果。
- layout两profile与报告38 ELF逐字节相同；debug RX/TX普通软件条件值1740/1588 B，release368/128 B不变。64条字事实只是开发工具容量，完整入口/CPU保存/PSP/MSP/真实嵌套与外部写未签收；RX的2 KiB风险继续跟踪。
- 最终兼容六构建PASS/两SKIP、native core双profile/默认layout仅构建；非烧录3+1 stub、六配置/16报告拒绝通过。MPU/调度双profile仅复核未变输入/固件/原始结果后复用，本批未重跑QEMU或烧录。路径和范围见[报告39](docs/dev/MPU_NATIVE_VALIDATION.md#39-局部栈字与必然同值-2026-10-24)，只有N01关闭。

## 44. 首入口前缀与条件PSP 2026-10-24

- 最终宿主Rust251次/241个不同测试体、Python78项PASS；新增前缀成本/驻留、未知/坏边界/IT/异常拒绝、描述字段/长度及条件合成正反例，fixture不执行CPU代码。
- 两profile各五个入口前缀/驻留为8/8 B及148/32 B，保留原普通图未知回调。RX/TX条件预留release452/212 B、debug1848/1696 B；debug条件余量168/320 B不签收2 KiB栈。头绑定/运行峰值/完整PSP/MSP及嵌套验证位仍false。
- layout新增独立32 B现场描述，ELF发生变化，原域布局/数据/容量不变；native core两profile新构建并核对旧ELF相同。默认无Python仍stack_evidence=null。可信兼容六构建PASS/两SKIP，非烧录3+1 stub、六配置/25报告拒绝通过。
- MPU/调度Q双profile仅复核完整输入/ELF/原始结果后复用，不计新执行；未触碰真实硬件。最终/中间样本及限制见[报告40](docs/dev/MPU_NATIVE_VALIDATION.md#40-首入口前缀与条件-psp-预算-2026-10-24)。只有N01关闭，普通APP守卫及完整资源/矩阵/业务/性能/长稳/F411待验收边界不变。

## 45. 五镜像初始化绑定 2026-10-24

- 新宿主Rust253次/243个不同测试体、Python78项PASS；两个新增测试实际执行生产trampoline，验证五种状态及同类型多镜像的回调/状态绑定，不模拟CPU异常返回。
- 新MPU QEMU双profile分别完整24组/63次PASS，87项输入；boot-pending逐任务验证描述/初始化头/TCB/基本初始帧，并保留原PC/pending断言、增加实际R0及交接前五头不变检查。40项负向预期/副本对照不是内核拒绝自域写入。
- 独立回执核对10个绑定地址；debug有typed DWARF，默认release无DWARF，保留其验证位false并核对具名worker、有尺寸入口及实际10字节回调ABI。另13项正式入口回执字段检查单列，不计CPU用例。
- 原debug哨兵失败及87份源码快照保留；同一观察移到register返回后，原断言/容量不变，再以新ID全量验证。不推断整个8 KiB MSP越界或完整预算通过。
- 生产构建/layout/分析器源未改，报告40构建/可信矩阵及原调度仅复核复用，不计新执行；本批不运行flash入口或操作硬件。样本和限制见[报告41](docs/dev/MPU_NATIVE_VALIDATION.md#41-五镜像初始化绑定与首交接观察-2026-10-24)，只有N01关闭，普通APP与完整预算/性能/F411仍待验收。

## 46. Controls 后端预检 2026-10-24

- 原release反例在LED缺失时错误注册成功，ELF/原始日志/87份源快照保留；修生产预检后负向夹具不变，新七次拒绝均无发布/控制/喂狗副作用，修正后原协议/健康推进。
- 新宿主Rust256次/246个不同测试体、Python78项PASS；MPU QEMU双profile各全24组/63次PASS。22项转录验证、绑定与原始布局/指令核对单列，不外推完整模型证明。
- layout/core双profile、无Python默认layout及六兼容构建均新执行；两既定SKIP仍不计硬件smoke。layout地址/容量不变、整ELF改变，RX/TX条件值不变且完整预算标记false。
- 原调度双profile13+1仅核对未变输入后复用；新的3+1 stub/六配置/25报告拒绝仍不接触真实硬件。具体目录和限制见[报告42](docs/dev/MPU_NATIVE_VALIDATION.md#42-controls-后端预检与普通启动来源账-2026-10-24)。只有N01关闭，普通main/BSP运行、完整预算/矩阵及F411仍待验收。

## 47. 显式 USART 优先级 2026-10-24

- 新宿主Rust258次/248个不同测试体、Python78项PASS；MPU QEMU debug/release各完整24组/63次PASS，87项输入。新增9个NVIC配置检查与原核心配置/准备/首交接/绑定/五worker断言分列，不计作新增9次独立运行。
- 受保护BSP的两USART优先级在启用前显式安装；真实NVIC拒绝无写入、优先级写入与pending保留在QEMU通过。实际F411 BoardContext/UART、IABR活动/FAULTMASK和全IRQ嵌套仍未验收。
- 启动源已改变，原调度双profile各13+1新执行，contract_gaps=0；layout/core双profile、默认无Pythonlayout及六兼容构建新执行，两既定SKIP不计硬件smoke。
- 新layout静态RAM/域/栈/guard不变；RX/TX条件预留不变，完整预算标记false。BSP::take新增工具unknown保留，不沿用旧264 B条件值或为取得有限值修改分析器。
- 环境失败、修正后的运行ID与全部边界见[报告43](docs/dev/MPU_NATIVE_VALIDATION.md#43-显式-usart-优先级与启动校验-2026-10-24)。未运行flash入口或接触硬件；只有N01关闭，普通保护APP、完整预算/矩阵/F411性能与长稳仍待验收。

## 48. 完整启动中断策略 2026-10-24

- 宿主Rust261次/251个不同测试体、Python78项PASS；MPU QEMU debug/release各24组/63次支持矩阵PASS，89项输入。新增17个准备前拒绝及2个准备后复核不另算CPU进程，原配置/首交接/五镜像/业务/哨兵断言保留。
- DebugMonitor使能在当前QEMU写回0，独立标记unsupported-required-F411；纯谓词有H覆盖，硬件刺激仍待F，不宣称完整中断策略矩阵全通过。活动IRQ和晚期arm失配停机仍缺独立CPU刺激。
- layout/core双profile、无Python默认layout及六兼容构建新执行；两既定SKIP不计硬件smoke。旧调度双profile各13+1新执行，contract_gaps=0。
- 43项转录、双profile绑定/字节核对、6配置与26报告拒绝另列。新图18根，条件RX/TX值不变，完整PSP/MSP及运行峰值标记false；策略检查与条件层级不等于8 KiB预算通过。
- 原失败、真实profile、目录/哈希及范围见[报告44](docs/dev/MPU_NATIVE_VALIDATION.md#44-完整启动中断策略与条件嵌套-2026-10-24)。未调用flash或接触硬件；只有N01关闭，普通保护APP、完整矩阵/资源及F411性能/长稳仍待验收。

## 49. 生产启动编排与局部资源 2026-10-24

- 新宿主Rust270次/260个不同测试体、Python78项PASS；9个新增测试执行生产编排加host doubles，仅验证顺序、引用传递/阶段结束及七个错误截断，不证明硬件、真实发布回滚或ARM异常路径。
- layout/core双profile、默认无Pythonlayout及六兼容构建新执行，两既定SKIP不计硬件smoke。原调度双profile各13+1新执行、contract_gaps=0。
- MPU Q双profile的89项输入/ELF/原始结果未变，仅复核复用原24组/63次；不含新生产编排/main，不将其当作新路径CPU通过，DebugMonitor仍待F411。旧转录/绑定回执同样只复用。
- 新图20根；四个包装序言及阶段局部数、10入口/现场/条件算术核对、6配置/28报告拒绝通过。普通Reset/main父帧、完整被调链/嵌套与实测峰值仍缺，MSP固定现场/局部数不等于8 KiB预算通过。
- 源码/样本与范围见[报告45](docs/dev/MPU_NATIVE_VALIDATION.md#45-守卫下生产启动与阶段驻留-2026-10-24)。原普通APP守卫保留，未调用flash或接触硬件；只有N01关闭，W01/W02及普通运行/完整矩阵/资源/F411性能与长稳未签收。

## 50. 生产编排真实内核 QEMU 2026-10-24

- 新宿主Rust273次/263个不同测试体、Python78项PASS；新增3个纯selector测试。MPU Q debug/release均新执行25组/70次/92输入，原用例不删。
- 新7参数直接运行生产run/initialize及真实内核/异常：两成功路径执行APP1-5原协议/健康，其中一项带真实pending；五种预期停止在生产来源/阶段/错误吻合后核对arena/未发布/无设备与watchdog副作用。观察后退出不等于10秒停机、硬件复位或全部失败回滚。
- Q8位优先级/逻辑tick和测试I/O明确标识，不代表F4114位/时钟/物理USART/IWDG；DebugMonitor仍留F待验收。保留MSP底部128 B哨兵与任务cached阈值，不签收完整峰值。
- 当前AST的43+58转录及旧/新两组双profile绑定身份核对通过，分列不算新CPU进程。原生构建/独立调度/20根与局部预算因完整输入未变只复核复用，不计重跑。
- 目录/哈希、原编译失败和中间样本见[报告46](docs/dev/MPU_NATIVE_VALIDATION.md#46-生产启动编排的真实内核-qemu-路径-2026-10-24)。只有N01关闭；普通APP守卫、完整资源/异常/服务矩阵与F411性能/运行栈/长稳门槛保留，未操作硬件。

## 51. 最终启动提交边界 2026-10-24

- 当前宿主Rust277次/267个不同测试体、Python78项PASS；MPU Q debug/release均新执行25组/79次/92输入。新增九种晚期提交拒绝与原2成功/5早期停止分列，核对真实arm来源、配置/五头/pending保持和tick/switch/feed为0，不宣称发布后回滚。
- layout/core双profile、默认无Pythonlayout、6兼容构建/2既定SKIP及调度双profile各13+1全部重跑，contract_gaps=0。43+95转录、两组双profile绑定、新20根/局部帧/条件算术及6配置/28报告拒绝分列验收，不算CPU进程。
- 当前run局部48/112 B、initialize40/48 B，完整MSP/PSP、嵌套与运行峰值仍未验证；九种晚期负向不足以关闭全部IRQ/故障/服务矩阵。Q8位/测试I/O不代替F411，DebugMonitor仍待F。
- 当前样本、原masked-SVC反例及哈希见[报告47](docs/dev/MPU_NATIVE_VALIDATION.md#47-最终启动提交的掩码与时钟边界-2026-10-24)。只有N01关闭，普通APP守卫与F411正常业务/性能/运行栈/长稳门槛不变，本批未操作硬件。

## 52. 首故障记录与有界诊断 2026-10-24

- 当前宿主Rust289次/279不同测试体、Python78项PASS；MPU Q debug/release均新完整26组/85次/99输入，保留旧域/FP/启动与调度契约。新增六参数分别验证真实异常、坏PSP、实际表/日志借用和输出禁用/永久忙；后者严格4,194,304次轮询并返回，RAM记录先发布。
- layout/core双profile、无Python默认layout、6兼容构建/2既定SKIP及调度双profile各13+1均重跑、contract_gaps0。当前43+95+39转录、两组双profile绑定、76 B内核BSS对象、局部/条件回执及6配置/28报告拒绝通过，分列不算额外CPU进程。
- 故障入口自身局部240/544 B不是完整MSP；捕获点/哨兵不是峰值。传输模型与Q RCC不代替物理UART/IWDG，Q观察后退出不代表10秒停机或watchdog复位，DebugMonitor仍待F。
- 具体样本/范围见[报告48](docs/dev/MPU_NATIVE_VALIDATION.md#48-故障最小记录与有界诊断-2026-10-24)。只有N01关闭，完整资源/服务/故障/普通APP及F411性能/运行栈/长稳门槛保留；本批未操作硬件。

## 53. 真实IRQ嵌套现场 2026-10-24

- 当前宿主Rust295次/285不同测试体、Python78项PASS；MPU Q debug/release均新完整27组/89次/102输入PASS。新增四参数以真实NVIC IRQ37抢占生产SysTick，覆盖基本/扩展MSP帧和0/4 B填充；两受保护actor各64轮完整寄存器/阻塞恢复、首次pending尾链及活动IRQ来源拒绝通过。
- 当前AST的43+95+39+43转录及双profile向量/Handler前缀/五模式银行/原始帧回执通过；分列不算新CPU进程。native/独立调度生产输入未改，仅核对报告48全部输入/原始产物后复用，不记本批重跑。
- 硬件帧32/36/104/108 B及测试手工前缀8 B不是完整MSP；哨兵和捕获地址不是峰值。Q八位/软件挂起IRQ不代表物理USART、F411策略或完整异常矩阵。
- 样本、原初始帧填充误报和范围见[报告49](docs/dev/MPU_NATIVE_VALIDATION.md#49-真实-irq-嵌套与完整寄存器恢复-2026-10-24)。只有N01关闭，W01/W03、完整资源/服务/普通APP/F411仍待验收；未操作硬件。

## 54. 首SVC校验链资源审查 2026-10-24

- 固定native ELF中首SVC校验普通被调链的具体审查通过：release11函数/56 B，debug31函数/428 B，包含断言失败及调试前置检查；硬件基本/扩展帧、最多4 B填充和8 B汇编前缀另计后，局部增量100/172 B与472/544 B。
- 14条开发检查/反汇编命令及30项正/负控制通过；不改原自动图，不视为新宿主或CPU测试。宿主、MPU双profile、native/兼容/独立调度完整输入未变，仅核对既有报告49/48产物后复用，不记新执行。
- 固定ELF的子链依据不是启动父链/异常嵌套/完整8 KiB MSP、运行峰值或F411证据，完整预算标记仍false。详见[报告50](docs/dev/MPU_NATIVE_VALIDATION.md#50-首-svc-校验链的具体资源依据-2026-10-24)；只有N01关闭，普通APP守卫与其余验收门槛保留，未操作硬件。

## 55. 启动提交父链资源审查 2026-10-24

- 固定native ELF的prepared-start普通根release256 B/25函数、debug1120 B/178函数核对通过；首SVC仍驻留父帧112/264 B。从run入口计，普通提交与首SVC阶段取最大为304/1232 B，不重复叠加已返回的初始化/注册帧或复位后的旧父帧。
- 18条开发检查/反汇编命令及41项控制通过，包含父边/帧少计、未知/递归与具体终末调用拒绝。本批无新H/Q/native/调度执行，完整输入与原始产物核对后复用报告50/49/48相应范围，不把开发控制算CPU测试。
- 304/1232 B不是Reset/main、初始化/注册、运行期Handler或完整8 KiB预算/峰值，实际BKPT/IRQ/更高异常另验。详见[报告51](docs/dev/MPU_NATIVE_VALIDATION.md#51-启动提交父链与首-svc-阶段合成-2026-10-24)；只有N01关闭，普通APP守卫与F411门槛保留，未操作硬件。

## 56. 注册链资源与启动健康安装 2026-10-24

- 正常无hook固定ELF注册普通链从run计release2760 B、debug7156 B；debug原7756 B减少600 B。不是运行峰值、溢出测量或完整8 KiB验收，完整预算标记仍false。
- 新执行宿主`20261024-214252-73451e`为Rust295次/285不同测试体、Python78项PASS；MPU debug`215805-5dbcb9`/release`220315-6e7407`各完整27组/89次/102输入PASS。watchdog启动前缓存检查、IRQ旧pending保留和全部原组均在当前CPU输入下执行。
- 新native layout/core双profile及默认layout仅构建PASS，兼容`20261024_214043`为六构建PASS/两既定SKIP；独立调度debug`214204-contract-09a3da`/release`214234-contract-b7ec04`各13+1 PASS。未执行实机smoke/性能/长稳。
- 源码、回执、原IRQ夹具误报及适用限制见[报告52](docs/dev/MPU_NATIVE_VALIDATION.md#52-注册调用链与启动健康安装深度-2026-10-24)。只有N01关闭；W01、普通APP守卫、完整PSP/MSP/矩阵及F411门槛保留，未操作硬件。

## 57. 初始化普通链与固定启动横幅 2026-10-24

- 新执行宿主`222616-5cc755`为Rust301次/291不同测试体、Python78项PASS；新增六项原格式逐字节/边界测试。MPU debug`222629-f9c279`/release`223128-caacb6`各完整27组/89次/103输入PASS，Q生产编排执行同源编码器，不证明实际BSP/UART。
- F411 layout/core双profile及默认layout新构建PASS；兼容`20261024_222406`六构建PASS/两既定SKIP；独立调度debug`222528-contract-103e51`/release`222558-contract-d87ed6`各13+1 PASS。未执行硬件smoke/长稳/性能。
- 固定ELF initialize普通根500/4328 B，含run为548/4440 B；注册阶段仍2760/7156 B。Reset前缀8 B与当前main包装8 B分开，后者只进入link-only；整个run合成因三处准备成本未知而拒绝，上界null。
- 初始化26、注册30、Reset14开发控制及220项转录检查另记，不算新增CPU用例。样本、检查器失败和范围见[报告53](docs/dev/MPU_NATIVE_VALIDATION.md#53-初始化普通链与固定容量启动横幅-2026-10-24)。只有N01关闭，W01/完整PSP/MSP/普通APP/F411门槛保留，未操作硬件。

## 58. 整个run普通软件审查 2026-10-24

- 固定报告53 ELF上新增完整普通run证书：release2760 B/debug7156 B，覆盖67/1492函数；准备子链184/1000 B。与既有首SVC阶段取最大不增，真实正常main与异步/故障处理不在内。
- 三处具体准备缺口、完整调用表和25种Ordering组合经实际指令核对；35项开发正/负控制通过。不修改自动图/运行源，不计为新增H/Q或实机执行。
- 全部输入与原始产物哈希复核后复用报告53的host301次/291不同测试体、Python78项、Q双profile各27组/89次/103输入、native/兼容及调度13+1范围，未新构建或跑CPU。
- 证据见[报告54](docs/dev/MPU_NATIVE_VALIDATION.md#54-整个run普通软件链与准备阶段依据-2026-10-24)。只有N01关闭，普通APP守卫、完整MSP/PSP/矩阵及F411门槛保留，未操作硬件。

## 59. 普通IRQ与PendSV资源审查 2026-10-24

- 固定ELF普通SysTick上界release280 B/debug1460 B，UART1/2各540/1792 B；切换C链136/764 B，PendSV另有8 B MSP前缀。六表、完整条件调用及PSP/MSP分账经具体指令核对，83项开发控制PASS，不是新CPU测试。
- F411四位策略假设下局部SysTick+UART与PendSV+UART为928/3360 B、792/2672 B。启动+UART粗界3408/9056 B尚未按可中断窗口收紧，既不证明实际溢出，也不签收8 KiB；全局预算/嵌套/峰值保持false。
- 完整输入与原始产物哈希核对后复用报告53的host301/291及Python78、Q两profile各27组/89次/103输入、native/兼容/调度基线；无新H/Q/构建或硬件执行。
- 证据与未验项见[报告55](docs/dev/MPU_NATIVE_VALIDATION.md#55-普通irq链与pendsv分账-2026-10-24)。只有N01关闭，普通APP守卫、完整PSP/MSP/SVC/故障矩阵及F411门槛保留。

## 60. 启动窗口与常量权限构造器 2026-10-25

- 新宿主`20261025-000906-7de030`为Rust302次/292不同测试体、Python78项PASS；常量/运行时空构造器等价及独立授权状态新增一项，原生产权限矩阵继续执行。
- 新MPU debug`000920-dad36e`/release`001423-f3682e`各完整27组/89次/103输入PASS；调度`000818-contract-ac383d`/`000849-contract-674bba`各13+1 PASS。Q测试I/O/八位优先级不代替F411。
- 新native layout/core两profile及默认layout构建PASS，兼容`20261025_000658`六构建PASS/两既定SKIP；layout不能运行/烧录，没有硬件smoke。
- 旧ELF窗口6700 B加UART仍8600 B；32项窗口控制通过。新ELF消除运行时空构造调用，policy普通根652/3012 B、13项控制通过；完整run/IRQ/窗口证书尚未重定位，完整预算/峰值/嵌套仍false。
- 原始样本及范围见[报告56](docs/dev/MPU_NATIVE_VALIDATION.md#56-启动窗口与常量权限构造器-2026-10-25)。只有N01关闭，普通APP守卫、完整PSP/MSP及F411验收门槛保留，未操作硬件。

## 61. 当前ELF普通链与UART窗口重核 2026-10-25

- 报告56固定native ELF上重新执行具体合同：普通run2760/7156 B，首SVC取最大不增，SysTick/UART/PendSV及首次SVC向量/别名核对通过。debug UART可中断run5868 B，连同现场/UART为7768 B；从run入口计，不是完整8 KiB验收。
- 两profile具体检查、14模块字节重现及95项开发正负控制PASS，原自动20根图不改。完整预算/运行峰值/全局嵌套、正常main及任务PSP仍未签收。
- 无新H/Q/构建；全部输入及原始产物哈希核对后复用报告56的host302/292及Python78、Q两profile各27组/89次/103输入、兼容六构建/两SKIP及调度各13+1，不将开发控制累加CPU数量。
- 样本及限定见[报告57](docs/dev/MPU_NATIVE_VALIDATION.md#57-当前elf的普通链与uart启动窗口-2026-10-25)。只有N01关闭，普通APP守卫和F411门槛保留，未操作硬件。

## 62. 运行期SVC与实际异常入口 2026-10-25

- 当前固定native ELF补八函数/九表完整调用与SP依据，运行期SVC普通根release1412 B/87函数、debug5040 B/1136函数；69项开发控制PASS，未知/递归/gap仍严格拒绝，不算新增CPU用例。
- 实际SVCall PSP尾跳不复位MSP；四故障汇编不分配MSP但故障Rust/输出仍null。NMI默认8 B停机体，不代表NMI运行恢复或实机验证；加入一次NMI后SVC部分界1528/5156 B、启动普通/UART部分界3524/7884 B，不签收完整8 KiB或可用余量。
- 本批无新H/Q/构建；完整输入与原始样本复核后复用报告56的host302/292及Python78、Q双profile各27组/89次/103输入、native/兼容及调度各13+1。Q测试I/O/八位策略不代替F411。
- 范围及证据见[报告58](docs/dev/MPU_NATIVE_VALIDATION.md#58-运行期svc与实际异常入口-2026-10-25)。故障五个fmt间接调用与debug另一原子表、全异常嵌套/完整PSP/正常main仍待验收；只有N01关闭，普通APP守卫和F411门槛保留，未操作硬件。

## 63. 固定故障文本与新native故障链 2026-10-25

- 新host`20261025-014918-6675c9`为Rust308次/298不同测试体、Python78项PASS；新增六项固定文本/有效位/域/数字等价、每片段失败和共享轮询预算测试。先行Q故障专项`015006-48fda0`六参数PASS，单独记账。
- 新MPU debug`015523-a8cb4d`/release`020026-7edf4f`各完整27组/89次/104输入PASS；Q成功故障输出逐字节比较旧格式，禁用/永久忙保留0读/恰4194304读且0写。测试formatter不在native生产根。
- 新native layout/core两profile及默认layout构建PASS，兼容`20261025_015314`六构建PASS/两既定SKIP；独立调度`015436-contract-179e7c`/`015506-contract-1062c2`各13+1 PASS。没有硬件smoke/性能/长稳。
- 新故障普通链148/1364 B、C局部80/400 B，三处debug32位原子表补具体依据，34项开发正负控制PASS，不计新CPU用例；其余旧run/IRQ/UART窗口/SVC绝对地址合同尚待在新ELF复核，完整预算/全嵌套/峰值/正常APP仍false。
- 当前证据及边界见[报告59](docs/dev/MPU_NATIVE_VALIDATION.md#59-固定故障文本与普通故障调用链-2026-10-25)。只有N01关闭，普通APP守卫与F411门槛保留，未操作硬件。

## 64. 致命MSP重基与限定合成 2026-10-25

- 新host`022719-d1aa1d`为Rust309次/299不同测试体、Python78项PASS；Q debug`023203-68ad28`/release`023710-14fd87`各27组/91次/104输入PASS，另有先行八参数故障专项`022426-7df273`。
- 新增Thread/MSP与真实IRQ37 Handler/MSP深栈Fault，原帧0x2001E0E0/F9/F1保持、PC未知、诊断MSP已重基、哨兵和tick/feed不变。原文本、持锁/坏帧/有限轮询及FP/IRQ/业务回归保留，不等同实机停机/复位验收。
- 新native layout/core双profile及默认layout构建PASS；兼容`20261025_022955`六构建PASS/两既定SKIP；调度`023116-contract-b62277`/`023146-contract-6f79a1`各13+1 PASS，无硬件smoke。
- 当前普通合同、运行期SVC/故障及实际重基入口核对，95+145开发控制PASS。限定合成3740/8100 B不含正常main、完整PSP、水位或全部异常矩阵，不以92 B差额签收完整8 KiB。
- 证据和限定归[报告60](docs/dev/MPU_NATIVE_VALIDATION.md#60-致命故障msp重基与限定预算-2026-10-25)。只有N01关闭，普通APP守卫、W01/W03及F411门槛保留，未操作硬件。

## 65. 静态任务入口与普通PSP子链 2026-10-25

- 当前宿主`20261025-032712-85c38b`：Rust312次/302不同测试体、Python80项PASS。新增固定五入口、改写头entry不改固定worker、非法配置无RAM写入及静态根未知传播回归；旧动态入口兼容测试保留。
- MPU Q debug`033204-c5a511`/release`033713-68c130`各完整27组/91次/104输入PASS，五头/TCB/首帧/首交接及原业务/FP/IRQ/八故障判据保留。专用测试I/O不代替普通F411 APP。
- 新native layout/core双profile及默认layout构建PASS；兼容`20261025_032954`六构建PASS/两既定SKIP；独立调度`033116-contract-6e2754`/`033147-contract-d3b376`各13+1 PASS，contract_gaps=0，无硬件smoke。
- 当前native首次静态入口的RX普通链release376 B/debug1764 B、TX136/1612 B；三任务/Idle仍null，28项开发控制PASS且不计CPU。基本/扩展现场候选未签收，完整PSP/峰值保持false。
- 证据归[报告61](docs/dev/MPU_NATIVE_VALIDATION.md#61-静态任务入口与普通psp子链-2026-10-25)和`runs/mpu-psp-audit/20261025-v1/`。旧MSP具体合同未重绑到新ELF，不能沿用旧3740/8100 B；只有N01关闭，W01/普通APP/F411门槛保留，未操作硬件。

## 66. 业务枚举与格式化绑定审查 2026-10-25

- 同一报告61 ELF/生产输入，15个具体业务函数/18枚举表、111条普通调用边核对；恢复后暴露的两张错误枚举表继续补齐。新增普通子链包含release命令RPC门面548 B、debug Request编码540 B/Response编码1068 B；不是整体worker或CPU现场上界。
- debug十一种构造叶子、十个实际callback及Record只读虚表核对，但worker格式化目标/receiver闭包和release内联仍未验证，三任务/Idle与完整PSP/MSP保持未知。
- `runs/mpu-worker-stack-audit/20261025-v1/`最终86项开发控制PASS，CPU执行为0；没有新增宿主/QEMU/native/兼容/调度运行，输入哈希/固件/原始日志复核后复用第65节样本，不能累加旧执行次数。
- 具体范围见[报告62](docs/dev/MPU_NATIVE_VALIDATION.md#62-业务枚举表与格式化绑定基础-2026-10-25)。完整预算/峰值、普通APP和F411未验收，仅N01关闭，未操作硬件。

## 67. 五任务Sender容量专项 2026-10-25

- 宿主`runs/host-tests/20261025-171235-77ee26/`315次/305不同测试名PASS，未执行Python工具测试。新增刺激独立命中128行和8192 B限制，额外载荷为精确1 B。
- Q release`runs/qemu-mpu/20261025-171220-7fd2f9/`及debug`20261025-171542-a4cc1d/`各四组/21次/4 ELF/106输入PASS，仅含protected-startup、command-worker、boot-pending、boot-rollback；不代表完整27组本批重跑。
- 两profile容量回执均覆盖128行/1024 B、69行/8192 B的拒绝后原作业、完整CNCOUT/ACK/快照及原协议/健康检查。配置的完整默认矩阵现为27组/93次，配置数量不等于当前通过范围。
- debug仍有同ELF的OutcomeUnknown历史失败，单独重跑通过但原因未查明，不能签收稳定性；详见[报告63](docs/dev/MPU_NATIVE_VALIDATION.md#63-五任务sender容量边界-2026-10-25)。普通APP、完整资源、完整矩阵及新版F411仍待验收；本批无native、多板、独立调度或硬件运行。

## 68. RPC截止与查询不重放 2026-10-25

- 宿主`runs/host-tests/20261025-173901-af5f52/`315次/305不同测试名PASS；最终startup完整组debug`runs/qemu-mpu/20261025-174700-460f05/`、release`20261025-174844-5672a7/`各19次/1 ELF/107输入PASS，本批没有其余组/Python/native/多板/独立调度或硬件执行。
- 确定性accept后延迟样本在登记+100交付OutcomeUnknown、迟到回复拒绝；一次只读查询确认已装载且不重放，129次提交后完整128行/ACK及原协议/健康通过。正常两容量场景和原启动边界保留。
- 观察器固定RAM且先验证范围，始终调用生产SVC；新增延迟仅测试刺激，原优先级/100 tick截止不改。仪器改变Q时序/栈，不提供native峰值或F411时延证明。
- 历史debug那次错过截止的因果仍未还原，旧peer预期分支不足与当前确定性契约验证分开记录，见[报告64](docs/dev/MPU_NATIVE_VALIDATION.md#64-rpc截止观察与未知结果确认-2026-10-25)。配置的全默认矩阵为27组/94次，非本批全套通过；普通APP、完整资源和新版F411仍未验收。

## 69. 五任务Bridge控制交错 2026-10-25

- 宿主`runs/host-tests/20261025-180403-583c5c/`316次/306不同测试名PASS；Q debug`runs/qemu-mpu/20261025-180531-e9d95e/`、release`180917-d60004/`各四组/23次/4 ELF/109输入PASS，仅startup完整20参数及command-worker/boot-pending/boot-rollback。
- startup19覆盖暂停后ACK释放窗口仍不流送、恢复顺序、在途中止及banner后Idle不续发；两次500 tick窗口、五任务心跳/健康feed推进、32次装载提交和原后续协议/健康检查均有回执。
- 生产代码、容量/布局/优先级/截止不变，无native、多板、独立调度、Python或硬件执行。配置的默认全套现为27组/95次，不代表本批全套通过。
- 范围和固件哈希见[报告65](docs/dev/MPU_NATIVE_VALIDATION.md#65-五任务bridge控制交错-2026-10-25)；测试I/O不代替PC串口/真实控制器、安全停机、持续负载或完整资源，普通保护APP和新版F411仍待验收。

## 70. 五任务慢TX背压与恢复 2026-10-25

- 宿主`runs/host-tests/20261025-182424-ca3ae9/`317次/307不同测试名PASS，94输入。Q debug`runs/qemu-mpu/20261025-182542-daeb3b/`、release`182830-1c4fc2/`各四组/24次/4 ELF/111输入PASS，限startup完整21参数及command-worker/boot-pending/boot-rollback。
- startup20通过16条ECHO触发真实命令输出队列等待及TX等空间；不排空500逻辑tick、UART保持890 B，命令/TX再次阻塞且五任务心跳/健康feed推进。恢复后16条载荷/顺序/CRLF核对为2816/2848 B，无丢失/重复，之后原协议/健康和两空闲等待继续。
- 未改生产src、容量/布局/权限/调度/截止或普通APP守卫；两profile及宿主输入收尾复核无变化。无Python、native、多板、独立调度或硬件测试；配置全套27组/96次不是本批执行范围。
- 证据和哈希见[报告66](docs/dev/MPU_NATIVE_VALIDATION.md#66-五任务慢tx背压与恢复-2026-10-25)。有限心跳窗口不代表持续Sender业务进度或日志公平；完整PSP/MSP、普通保护APP及新版F411仍待验收。

## 71. 五任务输出公平与实际Sender进度 2026-10-25

- 宿主`runs/host-tests/20261025-184310-026552/`319次/309不同测试名PASS，95输入；独立oracle验证第8条允许/第9条拒绝及无来源/重复诊断拒绝，超长刺激精确193 B加LF。
- MPU Q release`runs/qemu-mpu/20261025-184951-f7c6d8/`、debug`185714-28715b/`各现有全套27组/97次/27 ELF/113输入PASS；含startup完整22参数、40跨域、8故障及4真实IRQ参数，生产71份src输入未变，双Q/宿主收尾哈希无变化。
- startup21诊断实际提交12=8接受+4拒绝，恢复后16条ECHO/8条诊断完整输出，真实最大可靠burst为8；APP暂停500 tick期间五心跳/feed推进，且CNC在最多一条预缓存的条件下实际传送并ACK8行，最终快照completed/无在途。原后续协议、精确line_drop=12及cmd_drop=0、CNC环清空断言保留。
- 证据、先行样本与哈希见[报告67](docs/dev/MPU_NATIVE_VALIDATION.md#67-五任务输出公平与实际sender进度-2026-10-25)。现有fixture全套不等于全部K矩阵、持续压力或完整资源签收；未执行Python/native/多板/独立调度或硬件，普通APP及F411仍待验收。

## 72. UART严格截止与晚恢复 2026-10-25

- 宿主`runs/host-tests/20261025-191958-8dc5ff/`321次/311不同测试名PASS，96输入；新增四操作/三点枚举及回绕公式检查，无Python执行。
- Q debug`runs/qemu-mpu/20261025-192403-b82c2d/`、release`192701-c7ab82/`各uart/output/tx-worker/rx-worker四组/4次/4 ELF/115输入PASS。uart单次执行内部各12行/1个summary，不计为12新进程；原配置27组/97次未变，本批未跑新输入全套。
- 四操作D-1成功交付、D/D+1严格超时，调用者均延后至至少D+5选择；D事件前原等待仍在，RX超时旧缓冲不改/后续可读、写不迟交、就绪不消费、12次额外重复IRQ及新Poll检查通过。总登记16=授权6+超时10，pending/failed/cancelled0；7692 B/校验和672147，原权限/范围/复制/独立worker断言保留。
- 固件/失败样本及范围见[报告68](docs/dev/MPU_NATIVE_VALIDATION.md#68-实验入口复核与uart严格截止-2026-10-25)。71份生产src未变，双Q/宿主收尾输入未变；仅基本帧/诊断actor/测试I/O，不签收物理USART、全部服务/现场/回绕/多等待者或完整资源。未运行native、多板、独立调度或硬件，普通APP/F411仍待验收。

## 73. RPC真实Thread回复三点与恢复 2026-10-25

- 宿主`runs/host-tests/20261025-195235-e323c9/`323次/313不同测试名PASS，97输入，无Python；新增三边界/恢复配对、载荷长度及回绕公式。
- Q debug`runs/qemu-mpu/20261025-195930-8f3cd7/`、release`200446-c0e4d5/`各四组/25次/4 ELF/117输入PASS，限rpc-deadline/rpc/uart及startup完整22参数。默认配置28组/98次，不是本批全套；6阶段在新组单进程内执行，不计6新CPU样本。
- D-1成功跨D+5晚选择保持；D仅延后一次后台扫描，由真实RpcReply SVC对入口仍Pending的等待裁决，D/D+1结果未知带原ID、回复Stale。三次新等待期间旧ID长回复不改等待/200 B缓冲，正确短回复及重复/尾部检查通过；12登记/10授权/2超时/0等待，实际stale11。
- 样本/哈希/原观察器失败及限制见[报告69](docs/dev/MPU_NATIVE_VALIDATION.md#69-rpc真实thread回复截止与恢复-2026-10-25)。71份生产src未改，双Q/宿主收尾源未变；仅基本帧/专用诊断，不签收完整RPC/FP/多客户端/回绕/资源或F411。未运行native、多板、独立调度或硬件，普通APP仍未开放。

## 74. 正常配置Idle普通栈审查 2026-10-25

- `runs/mpu-idle-context-audit/20261025-v1/`固定ELF开发正反控制16项通过；两个native候选各128构建输入与当前匹配，覆盖完整112文件src树，ELF/map/图哈希一致。无新增构建、宿主、QEMU、调度或硬件执行。
- 源码初始化/全部注册和队列状态入口支持当前正常配置持续空队列；仅对实际不可达callback使用原stop_at，所有原直接成本保留。Idle普通界release40 B/debug300 B，通用回调根仍unknown，不构成完整PSP或运行峰值验证。
- debug最大扩展算术候选512 B等于栈容量，无可接受余量依据；现场合成仍false，不能推断已溢出或验收通过。三任务格式化、当前MSP/正常main、水位/完整矩阵及F411仍缺，见[报告70](docs/dev/MPU_NATIVE_VALIDATION.md#70-正常配置idle普通栈与资源风险-2026-10-25)。原H/Q执行范围不变，普通APP守卫保留。

## 75. 三个基本静态PSP子项与上下文回归 2026-10-25

- Q debug`runs/qemu-mpu/20261025-204810-c03ef0/`、release`20261025-204959-3f1df7/`各四组/7次/4 ELF/117输入PASS，限irq-context四参数、fp-context/fp-denied/fp-revoked；不是默认28组/98次全套。实际IRQ基本/扩展及0/4 B填充、完整寄存器恢复、FPU拒绝/撤销通过，双profile源清单完全一致且收尾匹配当前。
- 固定native开发审查`runs/mpu-context-composition-audit/20261025-v1/`18项控制PASS。三根完整普通集合无FP/协处理器指令或CONTROL写入，基本初始化/权限、Idle无注册不变量、真实PendSV与架构规则支持基本现场合成：release Idle/RX/TX116/452/212 B，debug376/1840/1688 B，容量内差额136/176/328 B（debug）。第74节Idle扩展候选疑点在当前正常路径中得到解释，原样本不改写。
- 只将三个选定静态子项记为已审查；完整PSP/MSP、正常main、其余三任务格式化、峰值、全部矩阵及F411仍待验收。没有新增宿主/native构建/独立调度/硬件执行，普通APP未开放；证据及限制见[报告71](docs/dev/MPU_NATIVE_VALIDATION.md#71-基本现场与三个静态psp子项-2026-10-25)。

## 76. 当前native MSP局部合同重绑 2026-10-25

- `runs/mpu-msp-rebind/20261025-v1/`重新执行当前两ELF的初始化/注册/run/首SVC/IRQ/窗口/运行期SVC/故障合同，16项开发控制通过；八SVC函数/九表及三原子函数重新绑定。各128输入/完整src树及ELF/map/图匹配，无新构建、H/Q、调度或硬件执行。
- 限定阶段最大仍release3740/debug8100 B，当前重绑位true，但正常父链仍null，debug92 B差额不是总余量。当前审计Reset只到halt，普通界96/260 B、前缀16 B不用于证明正常Reset/main；未知父链、96 B超容量及92 B零差额控制明确拒绝。
- 初次debug旧槽位、聚合夹具历史Reset假设和活跃stdout封存问题均保留原日志/版本；字段按实际DWARF/SP+28及五个64 B复制补证，未改生产实现。完整资源/正常main/三任务格式化/峰值/F411仍缺，见[报告72](docs/dev/MPU_NATIVE_VALIDATION.md#72-当前msp合同重绑与正常main边界-2026-10-25)，普通APP守卫保留。

## 77. 正常入口隔离审计与兼容子集 2026-10-25

- 新entry-layout双profile、无Python样本、旧layout双profile、可信F411双profile与可信F103 release共八构建通过；各129输入匹配当前。新候选原Reset/main实际驻留16 B，pre-init另有已返回的8 B阶段；向量/ELF入口均为独立停机包装，普通mpu仍拒绝，不能运行/烧录。
- 宿主`runs/host-tests/20261025-214350-2d0b33/`323次/313不同名PASS、97输入，无Python单元执行。`runs/mpu-entry-layout-audit/20261025-v1/`14开发控制、六配置拒绝及两改名镜像的stub烧录拒绝通过；没有Q/独立调度/硬件执行。
- 额外F103 debug `runs/build/20261025_215258_6b7404_f103c8-bluepill_debug_app/`仍为FAIL，Flash溢出66752 B，未改容量且不宣称全兼容通过。新候选须重绑既有PSP/MSP合同，不与旧8100 B拼接；完整资源、三任务格式化、普通APP与F411仍待验收，证据见[报告73](docs/dev/MPU_NATIVE_VALIDATION.md#73-正常入口隔离审计与实际父链-2026-10-25)。

## 78. 同一入口候选的资源子项重放 2026-10-25

- `runs/mpu-entry-resource-audit/20261025-v1/`固定第77节两个entry-layout ELF，各129输入覆盖当前全部113文件src，ELF/map/图不变；重新执行run/首SVC/IRQ/窗口/运行SVC/故障及Idle/RX/TX合同。八SVC函数/九表与三原子函数按当前目标重新核对，正常父链和隔离复位再次检查。
- 同一候选的16 B父链仅加入尚未丢弃MSP的启动阶段，局部包络release3756/debug8116 B；debug76 B只是已审查局部差额，不是完整余量。三个基本PSP子项仍116/452/212 B与376/1840/1688 B，完整PSP/MSP和运行峰值未签收。
- 原合同中的单态化hash/实例排序失配按完整DWARF身份或实际调用者/BL补绑定，所有指令/表/帧/调用成本检查保留；九次原拒绝/启动错误及旧读取器归档。16个Idle控制、四个PendSV反向控制、六根编译基本状态检查、四个阶段合成控制分别记录，不计CPU用例。
- 没有新构建、宿主、QEMU、独立调度或硬件执行，普通APP仍受守卫限制；三任务格式化、完整异常/水位、服务/业务/兼容矩阵及F411待验收。明细与封存见[报告74](docs/dev/MPU_NATIVE_VALIDATION.md#74-同一entry-layout资源合同重放-2026-10-25)。

## 79. 健康快照格式化单点 2026-10-25

- `runs/mpu-health-format-point/20261025-v1/`固定同一entry-layout双profile，各129输入/完整113文件src及ELF/map/图匹配。各18参数对、五种callback、只读文本、fmt=None/个数及实际Record接收者通过静态核对；23项开发反向检查通过，包含9项内存内指令/数据变异，不计H/Q或目标CPU测试。
- 仅本点默认选项/固定类型/Record前提下，formatter普通340/828 B、emit396/1300 B，加health_line驻留后普通界692/2060 B。scoped emit的21/103函数、1931/4333条编译指令出现数无FP/协处理器/CONTROL写入；原通用图及其他上下文未知保留。
- 这些值不含任务入口父帧及PSP软硬件现场/对齐/guard，不签收完整健康worker、PSP/MSP、水位或F411。无新构建、宿主套件、QEMU、调度或硬件执行，普通APP守卫不变；详细原始证据、拒绝样本及限制见[报告75](docs/dev/MPU_NATIVE_VALIDATION.md#75-健康快照格式化单点静态审查-2026-10-25)。

## 80. 完整正常健康静态PSP 2026-10-26

- `runs/mpu-health-worker-audit/20261025-v1/`固定原entry-layout双profile，各129输入覆盖当前113文件src，源/ELF/map/图不变。五生产函数/十emit点/每profile72参数、八类型/七目标和全部fmt=None核对；新增i32、32位usize合并及Value<bool>分别有依据，不由单点外推。
- 完整HealthPrivate enter_static普通界release1060 B/debug3636 B，43/402函数、4418/17019条编译指令出现数无FP/协处理器/CONTROL写入；按当前正常基本条件合成PSP1136/3712 B，可用4064 B，静态差额2928/352 B。包含入口/worker父帧，初始帧不重复累计，不是运行峰值或任意配置保证。
- 16项开发拒绝控制通过，原通用图仍unknown；两次读取器拒绝/旧版本保留，334输入封存。无新构建、宿主套件、QEMU、调度或硬件执行，普通APP未开放；命令/Sender、完整MSP/水位、其余矩阵及F411仍待验收，详见[报告76](docs/dev/MPU_NATIVE_VALIDATION.md#76-正常健康worker完整静态psp-2026-10-26)。

## 81. 完整正常命令源码合同与静态PSP 2026-10-26

- 固定原entry-layout双profile，command_worker/command_output/cnc_output完整25生产点/23文字类型族/53参数闭域。debug全部具体构造器/默认叶子核对，release可见callback及实际Record接收者核对；release优化descriptor未全部逐字解码，本项依赖固定源码/类型化编译合同，不是全量字节证书。
- CommandPrivate enter_static普通界release1140 B/debug3396 B，53/482函数、6178/20730条指令出现数无FP/协处理器/CONTROL写入；基本静态PSP1216/3472 B，可用4064 B，差额2848/592 B，含入口/worker/检查/panic链，不是运行水位。
- 28项开发拒绝控制通过，353输入/最终197产物封存且独立复核无漂移；各129输入覆盖全部113文件src，原通用图仍unknown。无生产修改/新构建/宿主套件/QEMU/调度/硬件执行；Sender、完整MSP/峰值、普通APP/其余矩阵/F411仍缺，详见[报告77](docs/dev/MPU_NATIVE_VALIDATION.md#77-正常命令worker源码闭域与静态psp-2026-10-26)。

## 82. 正常Sender与六根基本静态PSP 2026-10-26

- 原entry-layout双profile完整SenderPrivate/ServiceIo审查：LINE默认与RT {:02X}两点/四参数分别核对，实际Placeholder/Count布局、只读48 B选项表、逐参数覆盖、补零及成功恢复检查通过；部分优化descriptor依赖固定源码/类型化编译合同，未宣称全量逐字解码。
- 普通界release1548 B/debug3876 B，39/435函数、5011/18700条指令出现数无FP/协处理器/CONTROL写入，包含全部父帧/检查/panic。基本静态PSP1624/3952 B，可用8160 B，差额6536/4208 B；同一ELF旧依据合并后六个正常基本静态入口均有条件依据，不是运行水位或其他FP策略保证。
- 37项开发拒绝/三项正向控制通过，350输入/174产物封存复核无漂移，原泛用图仍unknown。无生产修改/新构建/宿主套件/QEMU/调度/硬件执行；完整MSP/峰值、普通APP及其余矩阵/F411仍待验收，详见[报告78](docs/dev/MPU_NATIVE_VALIDATION.md#78-正常sender非默认格式化与六根静态psp-2026-10-26)。

## 83. 条件静态MSP生命周期 2026-10-26

- 固定原entry-layout双profile及129输入/全部113文件src，旧合同按输入/ELF/原封存复核复用；七个普通根/profile独立重算，debug有依据的PRIMASK可中断界5868 B，未宣称重跑全部旧合同。
- 正常四位F411策略/有效可信状态下，九种正常链/16阶段及首SVC/四致命入口MSP丢弃边界核对，最大3756/8116 B，8192 B内差额4436/76 B。新增运行嵌套没有抬高旧最大值，不等于硬件优先级/水位或CPU矩阵验证。
- 40项开发拒绝/两项正向控制通过，319输入/154产物封存复核无漂移。无生产修改/新构建/宿主套件/QEMU/调度/硬件执行；完整资源/运行峰值/接受余量、普通APP/其余矩阵/F411待验收，详见[报告79](docs/dev/MPU_NATIVE_VALIDATION.md#79-正常支持拓扑的条件静态msp生命周期-2026-10-26)。

## 84. MSP有界观测专项 2026-10-26

- 当前宿主`20261026-031305-f56bee`326次/316不同测试体通过，含三项MSP几何检查；本次未执行可选Python提取器套件。当前Q双profile各六组/17次通过，覆盖新msp-watermark、startup0/6、core、FP、四IRQ与八故障参数；不是完整29组/99次Q。原始目录和逐项范围见[报告80](docs/dev/MPU_NATIVE_VALIDATION.md#80-msp有界观测与专项验证-2026-10-26)。
- 专用actor的查询/采样拒绝、调用涂色入口后CONTROL=3及127/126次阻塞恢复，Handler无重涂、初始未知/缺cookie和32位置预算通过。共享五任务启动的历史MSP使用痕迹为release3528 B/debug7212 B，含观测器/测试I/O开销；active-boundary未触发，不是瞬时SP、F411水位或接受余量。
- native新双profileentry-layout构建/布局/栈提取通过，Flash138172/394200 B、静态RAM27872/27996 B，增加68 B采样状态/标记，仍不可运行/烧录。当前完整采样链/临界区开销与PSP/MSP预算未重定，不直接继承旧候选静态数值或全量通过。
- 当前仅签本专项；完整MPU/调度/配置兼容/业务矩阵、普通保护APP及F411性能/水位/长稳仍待验收。普通APP守卫及固定分区/guard/容量不变，未操作硬件。

## 85. 采样分支与当前回归阻断 2026-10-26

- 固定报告80 native：采样on_tick普通软件界release88 B/debug892 B，计入SysTick到该分支父帧后88/916 B；9/66函数无未解调用，16项开发负向控制拒绝，不算CPU测试。它不含SysTick其他分支/异常嵌套/硬件帧或完整资源，也不是微秒时限。
- Q补原始PRIMASK0/1及屏蔽态NotPainted拒绝保留原掩码/既有pending。当前release`033348-5d4538`完整29组/99行通过；debug`033337-cc5db6`和独立尾部`034055-e65540`共97不同参数行95PASS/2FAIL，startup17/18未执行，不能声明完整debug通过。
- debug startup16在第14行后ERR outcome_unknown而夹具期待OK；startup21在Logs阶段CNC待发预条件失败。两者均为同一固定ELF，根因未解释；最后一次LOAD时序不能证明失败ACK的截止，未打印的pending不能猜值。当前回归不予签收，详见[报告81](docs/dev/MPU_NATIVE_VALIDATION.md#81-采样调用链掩码与回归阻断-2026-10-26)。
- 宿主`033544-886a83`326次/316不同Rust测试体、Python80项通过；独立调度双profile各13确定性+1真实闭环通过。本批无生产src/容量改动或native重建；完整资源、≤100 us/F411测量、配置/多板兼容、正常APP与实机仍待验收。旧样本和全部失败保留。

## 86. ACK确认与公平交错回归 2026-10-26

- 当前Q debug `043059-1943c6`、release `043934-945353`各完整29组/101参数行PASS，121输入一致，含startup0-23；当前正式默认矩阵为101行，不将旧99行结果冒充新增用例通过。
- 新startup22分别延迟实际接受的Snapshot12/InjectResponse11，两个不同ID均在原100 tick截止精确交付OutcomeUnknown，迟到回复StaleRequest。两profile均查询确认2次，已执行不重放1次、确认未执行后补发1次，129次InjectResponse恰为128个ACK加Idle；完整作业及原协议/健康检查通过。
- 新startup23明确记录Logs时CNC pending=0，再释放实际Sender；等待首条完整数据后开始原500 tick Hold，进入66 B、Hold内8行实际推进、全部心跳/feed推进、最大8条可靠提交公平及完整输出通过。原预缓存上限、进度、授权和容量不放宽。
- 本次宿主`044727-182eab`328次/318不同Rust测试体及Python80项PASS；独立调度debug`044749-contract-5311fb`、release`044840-contract-b6c204`各13确定性+1真实闭环PASS。原失败及新增中间失败保持原始状态，未记录的旧精确时序不由新ELF反推，详见[报告82](docs/dev/MPU_NATIVE_VALIDATION.md#82-ack未知结果与公平交错收尾-2026-10-26)。
- 无生产src/新native/硬件操作；原native每profile132输入及ELF复核不变。专用Q/测试I/O不代替普通保护APP、完整资源/服务/异常矩阵、多板兼容或F411性能/水位/watchdog/长稳验收，只有N01关闭。

## 87. 固件身份与兼容构建 2026-10-26

- 宿主`050930-1b11b9`331次/321不同Rust测试体及Python80项PASS；身份`053011-963cb1`56项命名检查PASS，包含40结构/配置/CLI/文件租约项和16实际ELF，非CPU隔离执行。
- 正式最终16项构建全部PASS：五板可信APP、F411 Bench、四板独立UART probe、F411 entry-layout双profile/layout release/MPU probe core双profile及sender release。身份与请求模式/板型/case一致，独立UART无RTOS bootstrap/service owner；未运行硬件。
- 当前entry-layout Flash138204/394232 B、内核RAM27872/27996 B，身份只增Flash32 B，原分区/栈/容量不变；各135输入及布局/20根/复位隔离通过，不是完整栈预算或普通APP运行，详见[报告83](docs/dev/MPU_NATIVE_VALIDATION.md#83-普通启动门槛与独立固件身份-2026-10-26)。
- 四个原编译拒绝仍成立，普通保护模式未开放；首读取器/独立UART兼容及早期夹具失败原样保留。新身份不认证、不证明隔离/板型实测/下载成功，历史无身份镜像只能显式兼容且不能绕过审计/身份错误。
- 原独立Q双profile各101行和调度各13+1按完整输入匹配复用，未重跑，不覆盖新native链接/独立UART运行。HIL只检查前置源码/语法，未执行；普通配置、完整服务/异常/资源、F411性能/水位/watchdog/长稳及N02-N25仍未验收。

## 88. UART同类多等待者与当前完整回归 2026-10-26

- 当前Q debug `061124-fd0be5`、release `061932-768b38`各完整30组/102不同参数行PASS，123输入一致，包含原uart及startup0-23。八轮新交错在一个uart-multi进程内，不算额外八行，详见[报告84](docs/dev/MPU_NATIVE_VALIDATION.md#84-uart多等待者与恢复前资源复核-2026-10-26)。
- 八轮验证Read/Write/WaitRx/WaitTx的优先级/反PID同级FIFO、资源唯一消费/提交和共享level就绪；8空条件/12重复通知无虚假交付，最终RX6/TX4100/checksum368838、32started/granted、零pending/错误。32包含16信号握手，非32次UART竞争；专用actor授权不外推正常APP。
- 宿主`061108-74d7d0`334次/324不同Rust测试体和Python80项PASS；三项新增定义测试不作为CPU执行。两个早期夹具FAIL保留，不声称修改了生产等待/SVC算法。旧独立调度双profile各20输入匹配复用13+1，未重跑。
- 当前native各135输入及报告83 ELF匹配，不新建/运行镜像；静态容量可容纳，旧debug RX/MSP差额176/76 B不是当前余量。完整PSP/MSP、运行峰值/接受余量、普通配置、完整服务/来源/上下文与F411仍待验收，只有N01关闭，无硬件操作。
- 新UART子项不覆盖旧票据、CPU tick回绕、混合操作/不同长度队头、取消、扩展帧或物理USART。原始结果、配置、快照/哈希与独立封存复核归`runs/mpu-uart-multi/20261026-v1/`；不以空通知替代陈旧身份检查。

## 89. 逐操作适用性与正常授权别名 2026-10-26

- 新host `063623-019cb5`335次/325不同Rust测试体及Python80项PASS；新增一项正常22/29别名组合测试，2520种动态身份绑定检查命令的潜在能力和TX不能跨对象读取。未调用不等于未授权，宿主不执行ARM SVC。
- 29+1操作与C01-C20的来源/适用性账已形成，见[报告85](docs/dev/MPU_NATIVE_VALIDATION.md#85-逐操作适用性与正常来源缺格账-2026-10-26)及装配v1第14节；标注的H/Q均是已有代表性证据，不是完整参数或环境矩阵通过。
- 原Q061124-fd0be5/061932-768b38各123输入匹配，仅复用原30组/102行，未重跑；默认features仍含mpu-probe，不能签非probe240拒绝分支，当前无该新CPU执行。
- 当前native原ELF/各135输入匹配，已知五根无旧业务/BSP/锁/旧kernel等直接边，已识别SVC均1；命令/健康/Sender的未解跳转表/间接调用保留，完整二进制来源、PSP/MSP余量、普通配置、完整矩阵及F411仍未签。无生产/硬件变更，仅N01关闭。

## 90. 非probe正常授权CPU子项 2026-10-26

- 当前完整Q debug`071248-7b17bc`、release`072101-db9ed7`各31组/103不同参数行PASS，126输入一致。normal-abi是单次新执行，42条拒绝不计额外42行；正式runner记录独立bin/关闭默认特征的实际参数，详见[报告86](docs/dev/MPU_NATIVE_VALIDATION.md#86-非probe正常授权cpu闭环-2026-10-26)。
- 原正常Manifest/权限0下五基本actor各测六拒绝操作、240、旧NOW，TX另两项22拒绝；状态/等待/队列/设备/副本等指定不变量保持。240返回UnsupportedOperation2而非probe的Denied；Signal错误类型句柄返回WrongType，不强求所有拒绝同码。
- 命令/健康29及命令/TX22四别名通过，mask15非15次；命令真实阻塞、先交付保存帧再恢复核对内容/尾部。最终1started/1granted/0pending、队列空、CFSR0、测试watchdog1/1，不代表物理IWDG或业务长稳。
- host`071141-29d2e6`337次/327不同Rust体及Python80项PASS；两新增定义测试不算CPU。非法默认特征组合最终guard-final绑定126输入并以指定理由拒绝；初次无独立源表的记录保留，不计最终签收。
- 无生产src/权限/布局/容量/硬件变更；原native各135输入及原调度各20输入匹配仅复用，不计新构建/运行。基本恶意actor不签五真实worker、完整1-29矩阵/来源/帧/资源/性能或F411，普通APP守卫及仅N01关闭保持。

## 91. 有权操作外层请求错误 2026-10-26

- 当前定向normal-abi debug`074747-8d87b7`/release`074806-d350e9`各一进程、126输入PASS；23正常有权操作各两错误，共46行，27 InvalidArgument/19 BadAddress及detail精确。四零请求操作的非零指针不是BadAddress，未新增权限。
- 原42拒绝、四别名、命令20 tick阻塞交付/恢复与指定状态守恒保持；各角色合法时钟/心跳/睡眠继续，不等于23项合法业务路径均已新测。内层载荷/输出、完整来源/帧/等待/资源/持续业务仍未签。
- host`074817-bf9ab2`339次/329不同Rust体及Python80项PASS，104输入。正式runner解析块2正向/28篡改拒绝控制PASS，不计CPU执行。配置/源码/固件/原日志与复核归[报告87](docs/dev/MPU_NATIVE_VALIDATION.md#87-有权操作外层请求校验-2026-10-26)和`runs/mpu-abi-request/20261026-v1/`。
- 完整31组/103行本批未重跑；第90节全量结果保留旧快照范围，不作为当前新输入全绿。原native各135输入/ELF及独立调度各20输入匹配复用，无新构建/运行；无生产src/权限/容量/截止或硬件改动，普通APP守卫及仅N01关闭保持。

## 92. 正常授权队列内层与实际帧目标 2026-10-26

- 当前定向normal-abi debug080514-a6b27c/release080530-d1c365各一进程/126输入PASS：62内层错误精确为51 BadAddress/5 InvalidArgument/6 BufferTooSmall，七正向收发/短等待恢复、八实际frame+24/-104目标回执；保留原42拒绝/46外层错误/四别名。用户原字节、队头/标签/载荷/尾部及指定状态符合断言。
- 原20 tick成功接收不延长，独立Forever短接收失败交付14/200后仍取回192 B；总等待2 started/1 granted/1 failed/0 pending，不计为两次成功。TX原始512 B、带头520 B和Flash合法发送不扩大生产通道/arena/栈容量，仅新增524 B私有测试记录。
- host080412-2bc2e2为341次/331不同Rust体及Python80项PASS，最终104输入无漂移；runner解析2正向/38篡改拒绝PASS。完整Q/实机未重跑，native/调度仅原输入/产物复核复用；详见[报告88](docs/dev/MPU_NATIVE_VALIDATION.md#88-正常授权队列内层与真实帧目标-2026-10-26)。
- 三个原失败080134/080211/080304及修正后早期通过080337/080357均保留。MRS PSP构造实际为0xFFFFFFF8，被新增观察器拦截；最终用R13且检查实际帧关系。旧probe.rs1144/1156同类站点未独立重跑，其历史结果不签真实帧重叠，待修订；不外推全部旧矩阵失效。
- 无生产src/授权/布局/截止/硬件改动，只有N01关闭；全服务内层/来源/扩展与填充帧/等待/资源/持续业务/F411仍待验收，普通APP守卫保持。证据归runs/mpu-normal-queue/20261026-v1。

## 93. 旧probe扩展帧目标与完整runner回归 2026-10-26

- 当前完整Q debug082321-c77c90/release083135-2dc3a1各31组/103不同参数行PASS，同一127输入；原normal42/46/62/四别名/八目标、startup0-23/FP/域/故障/IRQ保持。六相关probe每profile12个目标回执确证真实ED/104 B扩展帧、padding0及完整本域4/200 B缓冲，再返回BadAddress7/detail0，不将基本帧+24套用至此。
- 两处旧probe刺激改用R13，52开发控制(48目标解析+4作用域)PASS；host083833-d162be为341次/331不同Rust体及Python80 PASS，104输入。当前Q证据补旧两站点缺口，不回填旧样本或外推强制填充/F411/全帧矩阵。
- 081435构建失败、081458夹具基本帧误判，以及081737/082009两份各13 PASS后output前终止的整轮FAILED原样保留。后两者由上一批解析覆盖WSL `$prefix` 引起，已改名并复现旧冲突/确认新前缀；不是环境SKIP或固件通过，也不计为完整回归。
- 新F411 entry-layout release083551_dc6eb5/debug083642_452653、probe core release083732_a5908a/debug083804_e01896四构建PASS，各135输入。正常双ELF与报告83完全相同，但源表probe.rs已变，不声明旧输入全匹配；独立调度各20输入复用未重跑。编译不代替实机。
- 证据见[报告89](docs/dev/MPU_NATIVE_VALIDATION.md#89-旧probe真实扩展帧目标及runner前缀修复-2026-10-26)和runs/mpu-probe-frame/20261026-v1。普通SVC/权限/布局/容量/截止及APP守卫不改，无硬件操作；仅N01关闭，完整资源/来源/服务/持续业务与F411仍待验收。

## 94. 正常授权构造临时栈 2026-10-26

- 当前完整Q debug085755-9168fa/release090650-d76622各31组/103不同参数执行PASS，同一127输入；原42/46/62/别名/目标/业务/FP/故障/IRQ判据保持。host085740-c88c06为341次/331不同Rust体和Python80 PASS，104输入；本批无新Rust体。
- 新F411 entry-layout release085539_1cc844/debug085443_2a0726双构建/布局/图PASS，各135输入。借用固定表使debug policy本地2592→2000 B、完整软件3012→2232 B、选定run子链5868→5088 B；release软件成本不变。前后20模型拒绝控制通过，非CPU次数；原parser52/调度20输入仅匹配复用，未重跑。
- 新正常双ELF已变化，不能继承报告89相同字节结论；静态数据布局/原分区/栈/guard/容量保持。SysTick采样不与注册父帧相加，其他普通启动/Handler/异常/PSP和接受余量仍未签。
- Q startup0/6痕迹仍debug7212/release3528 B，不声明系统总峰值降低780 B，也不用于签F411水位/性能。只有被核定的软件子链改善，详见[报告90](docs/dev/MPU_NATIVE_VALIDATION.md#90-正常授权构造临时栈与采样生命周期-2026-10-26)、资源44及runs/mpu-policy-stack/20261026-v1。
- 唯一生产改动为Manifest构造的借用遍历，无权限/接口/发布/截止变化；普通APP守卫及仅N01关闭保持，无硬件操作。本批未重跑五板APP/Bench或F411 probe；历史相关样本保留原范围，不作为当前完整候选验收。

## 95. 当前运行期Handler资源子项 2026-10-26

- 在第94节相同native双ELF/各135输入上重新检查六根、九正常F411中断链及致命重基；含支持嵌套/保守预留的运行期MSP包络release1744/debug5372 B，致命丢弃后独立372/1588 B。仅适用成功配置且不再重配的正常四位拓扑，trace关闭；不是完整启动或Q八位/实机测量。
- 52模型负向控制通过，覆盖未知/负成本、调用/gap/递归、表/前缀/帧/拓扑和debug trace条件；不是新CPU执行或Rust测试。原检查器逐当前指令/CFG重新执行，旧成本不搬入新图，原审查适配失败回执保留。
- 生产源/配置、固件及正式runner未改；报告90完整Q各31组103行/127输入、host104输入、native和旧调度20输入/产物匹配，仅复核复用，未重跑。无新构建/硬件操作；详见[报告91](docs/dev/MPU_NATIVE_VALIDATION.md#91-当前运行期handler与条件msp包络-2026-10-26)、资源45和runs/mpu-current-handlers/20261026-v1。
- 完整启动run/真实父链/首SVC窗口尚未合成，完整PSP/MSP、接受余量、普通配置与业务/F411仍未签。运行期低于8 KiB不等于整体通过，旧8116 B不能直接减780；普通APP守卫及仅N01关闭保持。

## 96. 当前启动与限定MSP生命周期 2026-10-26

- 同一正常审计native/各135输入上，完整run软件成本release2760/debug7156 B，debug具体掩码外窗口5088 B；真实父链16 B，当前涂色pre-init独立零栈，首SVC/故障丢弃边界重查。
- 九正常运行链与启动等16阶段限定静态MSP包络3756/7504 B，8 KiB静态差额4436/688 B未接受。debug普通启动7504超过可抢占窗口加UART的7336，不能把780 B子链改善当作整体改善。
- 31启动模型负向控制通过，非新CPU/Rust测试；旧DefaultPreInit合同拒绝保留，新涂色合同按实际代码独立检查。来源、前提与限制见[报告92](docs/dev/MPU_NATIVE_VALIDATION.md#92-当前启动与限定正常msp生命周期-2026-10-26)、资源46和runs/mpu-current-startup/20261026-v1。
- 生产输入不变，旧H/Q/native/调度输入及产物复核复用，未重跑，无新构建/硬件操作。完整PSP/接受余量、普通配置/服务/业务/F411仍未签，普通APP守卫及仅N01关闭保持。

## 97. UART超时后重新等待与身份子项 2026-10-26

- 当前UART debug102829-0a629a/release103036-d17986各一CPU执行PASS，新增Read/Write/WaitRx/WaitTx四条超时/立即重等交错；新等待空通知不完成，实际条件只完成一次，旧RX区保持、晚到数据可取回、OLD!不迟到入队。原12截止行及独立16/6/10阶段保持，新终态24/10/14/pending0。
- 当前core/rpc-deadline debug103246-9c4d69/release103337-42e7d2各两CPU执行PASS，128输入相同；分别保留六截止/六重复/五旧票据拒绝，以及六RPC阶段/三旧回复/11 stale。UART无身份通知不冒充旧Ticket。
- host103503-6014de为343次/333不同Rust体及Python80 PASS，104输入；实际runner块60控制PASS，不计CPU次数。新Q固件已归档，生产源/权限/期限/容量不变，原native135输入及调度20输入仅复核复用，无硬件操作。
- 本批仅每profile三组/三CPU执行，完整31组103行未重跑；旧127输入全量不签新增128输入。旧UART522/ECHO的非特权MRS PSP目标仍未证实真实帧，下一卡修夹具；完整矩阵、普通APP/资源接受余量和F411未签。见[报告93](docs/dev/MPU_NATIVE_VALIDATION.md#93-旧完成身份与uart超时后重新等待-2026-10-26)及runs/mpu-uart-rewait/20261026-v1。

## 98. 剩余真实帧刺激与完整回归 2026-10-26

- 当前完整Q debug110121-b877c8/release110948-b40702各31组/103不同参数执行、128输入PASS；原ABI/队列目标/四UART重等、截止/FP/域/故障/IRQ/启动判据保持。ProbeScalar240（此前误称ECHO）完整4 B位于真实扩展帧尾；UART522保留1 B并位于实际基本40 B保存前缀、与硬件帧分离，均7/0且指定数据/状态不变。
- host111925-d6d5ff345次/335不同Rust体及Python80 PASS，104输入；实际帧解析90控制PASS，非CPU次数。core105250与UART105733两旧刺激目标不符、UART105421观察器误匹配64 B的FAILED全部保留；修复后105953定向通过，再执行全量，不回填旧样本。
- 四F411构建PASS：正常entry-layout release111950_ee8a01/debug112143_5829ce，probe core release112406_4a7822/debug112455_cc2a58。正常双ELF与旧基线完全相同，135源只probe变且未编入正常配置；条件资源合同复用，未接受余量和普通APP守卫不改。
- Q startup0/6痕迹仍7212/3528 B，非F411测量；独立调度20输入匹配复用，未重跑。全部证据见[报告94](docs/dev/MPU_NATIVE_VALIDATION.md#94-剩余probescalar与uart真实帧刺激-2026-10-26)、资源47和runs/mpu-remaining-frame/20261026-v1。无硬件操作，完整必需矩阵/资源/业务/F411及普通APP仍未签，仅N01关闭。

## 99. 混合UART已有队列子项 2026-10-26

- 当前定向Q debug114812-cc3cde/release114854-4ceadb各一uart-multi进程、128输入PASS，原八场景/独立32/32保持，追加六场景及13事件。Read/WaitRx双顺序、512/1 Write/WaitTx组合验证消费/观察、队头不足不绕过、未完成帧和资源/字节不变。
- 每等待保持100 tick，新增6空/13重复通知；终态RX9/TX9222/checksum841108、started44/granted44、pending/timeout/cancelled/failed0。宿主114944-ab31e3为347次/337不同Rust体及Python80 PASS，104输入；实际解析96控制PASS，非CPU次数。
- 生产native各135输入/双ELF匹配复用，不重建资源；完整Q31组103执行及独立调度未重跑，报告94全量保留原输入范围。来源见[报告95](docs/dev/MPU_NATIVE_VALIDATION.md#95-混合uart已有队列的观察消费与队头-2026-10-26)及runs/mpu-uart-mixed/20261026-v1。
- 只验证已有队列，不承诺新旧调用全局FIFO或资源预约。新调用/旧队列、无新事件的队头超时推进、CPU回绕、其他现场/来源及物理USART仍待；完整资源/余量/正常APP/F411未签，仅N01关闭，无硬件操作。

## 100. UART到期后继推进修复 2026-10-26

- 当前完整Q debug120733-047ff3/release121559-e9bebb各31组103不同参数执行、128输入PASS，原所有判据保持。追加两条无新IRQ的头超时/尾成功及新调用立即写入，头尾分别15/成功，尾均在头D交付、早于自身D+2；不存在512 B迟到提交。
- 原八轮独立32/32保持；混合终态48 started/46 granted/2 timeout/pending0、RX9/TX11272/checksum1025702。修复前120340-17c8b3为实际CPU失败，128精确源/ELF/日志保留；修复后定向与全量另取新样本，不回填旧FAIL。
- host122349-098ba3为348次/338不同Rust体、Python80、104输入PASS；实际解析158控制PASS。两正常native各135输入构建PASS，不可运行/烧录。新过期分支的完整栈成本未重绑，旧3756/7504 B不得自动继承；Q痕迹不等于余量验收。
- 独立调度20输入匹配复用，未重跑；五板APP/Bench/probe未重建。本批不签完整现场/服务/回绕/资源/业务或F411，仅N01关闭，普通APP守卫保留。见[报告96](docs/dev/MPU_NATIVE_VALIDATION.md#96-uart到期队头后继推进与新调用-2026-10-26)、资源48及runs/mpu-uart-progress/20261026-v1；无硬件操作。

## 101. 当前过期分支资源模型 2026-10-26

- 相同正常双ELF/各135输入上，当前expire572/1784 B、SysTick620/1888、各UART604/2032、SVC1468/5040 B重核；条件运行期1800/5372 B，16阶段保守生命周期3820/7576 B，4372/616 B静态差额未接受。
- 100模型反例拒绝通过，非CPU或Rust执行；包括源差异/Location迁移、严格成本、原IRQ拓扑/启动/首SVC/掩码/超预算。限定fresh正常Flash/无后续重配/无trace回调等条件，启动采用完整UART根保守叠加，不声称最紧界。
- 报告96的Q双profile各31组103执行/128输入、H348次/338不同体/Python80/104输入、native135及调度20输入/产物匹配，仅复核复用，未重跑/重建。详见[报告97](docs/dev/MPU_NATIVE_VALIDATION.md#97-当前过期分支与条件msp生命周期-2026-10-26)、资源49及runs/mpu-expiry-resource/20261026-v1。
- 完整当前PSP/资源汇合、运行峰值/接受余量、普通APP与F411仍未签，普通APP守卫及仅N01关闭保持，无硬件操作。

## 102. 当前正常基础PSP 2026-10-26

- 同一正常审计双ELF上，六根基础静态PSP release/debug为Idle116/376、RX452/1840、TX212/1688、健康1136/3712、命令1216/3472、Sender1624/3952 B；均未见此条件范围超限，RX debug176 B/Idle136 B差额不作为接受余量。
- 133模型拒绝及3正向控制通过；具体入口/格式化/类型/枚举合同在当前机器码上核对。保留优化描述字未全部解码、fresh无软定时器注册、正常无FP路径等限制；不签完整扩展帧/峰值/余量。
- 没有新构建、H/Q或硬件操作，原执行仍取其快照范围。详见[报告98](docs/dev/MPU_NATIVE_VALIDATION.md#98-当前六个正常基础psp根-2026-10-26)、资源50及runs/mpu-current-psp/20261026-v1；普通APP及完整验收未完成，仅N01关闭。

## 103. 五任务联合负载与当前阻断 2026-10-26

- 新参数24保持原五worker/授权/优先级/容量/100 tick，增加10000逻辑tick/十窗联合串口、RPC、日志和TX背压。正式配置现为31组/104执行/32 ELF，不是当前全套PASS；两个编译家族共用原内存图，按真实字节事件通知UART。
- 当前release150201-a306ed通过：210请求/183 ECHO/27快照，237诊断、71次TX阻塞、40次feed，RX70743/TX32474 B、1159真实事件通知；等待/队列/副本闭合。debug145829-9852c0在原协议前置遇OutcomeUnknown而停止，联合阶段未验收。旧夹具窗口失进度保留原范围，不外推当前饥饿或硬件复位。
- host141303-a2c283为350次/340不同Rust体及Python80、106输入通过；119当前解析控制通过，非CPU次数。原0/16/21/23两profile专项通过；混合家族24→0元数据/执行ELF绑定复核通过。完整当前Q/独立调度/多板/native未新执行，normal APP/资源接受余量及F411未签。
- 资源51已汇合当前静态账，未重求根；Q栈痕迹只属其测试镜像。具体输入/失败见[报告99](docs/dev/MPU_NATIVE_VALIDATION.md#99-资源汇合及五任务联合负载-2026-10-26)和runs/mpu-joint-load/20261026-v1。下一项为未知ACK实际时间线和无盲重放确认，仅N01关闭，无硬件操作。

## 104. 未知ACK确认与双profile联合进度 2026-10-26

- 当前保护启动debug155633-10533d为26/26，release160100-864829含26行及共享三组共29/29；debug共享三组160531-4abd80另3/3，逆序25→0 release160840-c77300另2/2。均132输入；当前31组/105执行/32 ELF是配置，不是本批全量PASS。
- 参数25十个独立RPC在原100 tick截止交付OutcomeUnknown，实际晚回复StaleRequest；九已提交副作用由完整只读快照确认，unknown=confirmed=9，queries=10/query_timeouts=1/replayed=0。参数24双profile十窗10000逻辑tick通过；debug162请求/21快照/229诊断/32feed，release212/27/239/40，字节/队列/副本/等待守恒成立。原报告99失败保留，不能将本批时序回填为历史归因。
- host160705-9bc3f1为355次/345不同Rust体及Python80、108输入PASS；实际解析218控制（52正向/166拒绝）PASS，非CPU次数。编译超限/cfg失败不算CPU，内存图、debug策略、生产授权/容量/截止不改。
- 普通native各135输入及ELF匹配复用，未重建/重算静态栈；独立调度/其他Q组/多板本批未新执行。普通APP、完整矩阵、接受余量及F411仍未验收，仅N01关闭。详见[报告100](docs/dev/MPU_NATIVE_VALIDATION.md#100-原协议未知ack确认与联合进度收尾-2026-10-26)及runs/mpu-baseline-ack/20261026-v1，无硬件操作。

## 105. 有限正常入口与预检 2026-10-26

- 当前debug173227-f387b2/release172802-a3be2f各相关五组30/30、132输入PASS，含core/三共享组/启动26行；不标完整31组/105行本批通过。14项APP拒绝、MPU未初始化与运行后预览拒绝，完整arena/发布/资源不变且恢复后原业务通过；协调任务保持256字/64字阈值，最终低水位66/213字无告警。
- 首debug165751-f84b0c正式PASS但有协调者栈警告，不作最终基线。扩大debug170732-e7703b为29 PASS/1 FAIL：25接受晚于截止，旧刺激隐含前提失败；原源/ELF/日志保留。新两方握手固定接受先于等待登记，登记+110释放，原D交付17/迟回复18及无重放确认成立，不改变生产或截止。
- 实际回滚132解析控制及基线270控制PASS，共54正向/348拒绝，非CPU执行；H355/345不同体及Python80/108输入、正常native各135输入/ELF匹配复用，未重跑/重建。C01-C20及25组预检来源/返回账属有限审查，不是任意程序CFI或全参数覆盖。
- 参数24双profile十窗通过；Q水位/逻辑tick不签F411峰值/性能。2.6的1/2/4/5/7离线门槛就绪，3/6/8仍缺，普通APP/完整矩阵/资源余量/F411及N02-N25仍未签。详见[报告101](docs/dev/MPU_NATIVE_VALIDATION.md#101-有限正常入口来源与预检收口-2026-10-26)，证据归runs/mpu-entry-gates/20261026-v1；无硬件操作。

## 106. RPC回复等待CPU回绕 2026-10-26

- debug192240-9c98a3/release192434-16d02c各五组7/7、132输入PASS：rpc-wrap三进程及rpc-deadline/core/fp-context/normal-abi。原六阶段回归保留；当前默认32组/108执行/33 ELF不是全量本批通过。
- 启动前一次seed，真实SysTick连续跨Max→0一次。主等待在回绕前登记、回绕后截止；D-1成功、D/D+1结果未知，均晚选中。新等待期间旧ID/重复回复拒绝，两个等待各恰一次TaskUnblock、输出/尾部与最终等待资源守恒成立。仅RPC回复等待，不外推所有等待或扩展帧。
- host191915-fb3ed4为358次/348不同体、109输入及Python80 PASS；实际runner函数258控制PASS（6正向/252拒绝），非CPU执行。初版编译错误和ID999负控制揭示的判读缺口均保留，修复后取终轮结果。
- 双正常native各135输入/ELF匹配复用，未重建/重求栈；其他Q/调度/多板未新执行，无硬件操作。门槛3/6/8、正常APP/资源余量/F411及N02-N25仍未签。证据见[报告102](docs/dev/MPU_NATIVE_VALIDATION.md#102-rpc回复等待的实际cpu回绕-2026-10-26)及runs/mpu-rpc-wrap/20261026-v1。

## 107. RpcAccept等待模式与真实回绕 2026-10-26

- debug204121-e02e27/release205425-761d73各六组13/13、134输入PASS：新rpc-accept六行、rpc-wrap三行及rpc-deadline/core/fp-context/normal-abi。每profile六进程含十个实际阻塞accept阶段；默认33组/114执行/34 ELF不是全量本批通过。
- 有限D-1成功且晚选中不改结果，D/D+1超时后请求保留、旧输出不写，随后即时取回一次。Forever跨回绕且等待35 tick后成功；Poll/API For(0)/原始mode1,ticks0分别取得相应空/就绪证据，即时调用不新增等待。新有限accept、旧/重复回复拒绝、唯一完成及最终等待/队列/邮箱守恒通过。
- host204131-88c78b为362次/352不同体、111输入及Python80 PASS；debug原始日志的实际函数404解析控制PASS（6正向/398拒绝），非CPU次数。203715-53ffe9的2 PASS/1 FAIL属观察器误解ABI归一化，源/固件/日志保留；终轮修正观察与刺激，不改变生产契约。
- 双native各135输入/ELF匹配复用，未重建/重求栈；其他Q/调度/多板未新执行，无硬件操作。RpcSubmit队满等待、其他回绕/完整参数/现场/压力、资源余量、普通APP/F411及N02-N25仍未签。详见[报告103](docs/dev/MPU_NATIVE_VALIDATION.md#103-rpcaccept等待模式回绕与迟到请求-2026-10-26)及runs/mpu-rpc-accept/20261026-v1。

## 108. RpcSubmit队满等待及诊断栈边界 2026-10-26

- debug214822-6f447d/release215535-fe6316各八组20/20、137输入PASS：submit6/accept6/wrap3/deadline/uart/core/fp-context/normal-abi。默认34组/120执行/35 ELF不是全量本批通过。
- 两个实际填充者建depth2/payload16队列，第三客户端有限三点/Forever35 tick/Poll/API及原始零后新队满提交成功；超时15不迟入队，副本在唯一完成前清零，旧ID拒绝及最终等待/队列/邮箱/复制区守恒通过。几何匹配RREQ但增加诊断客户端，不冒充正常授权或负载。
- 四处512字singleton模式已换静态一次取得；原debug闭包局部8264 B超过8192 MSP。五相关组当前必须有启动/结束MSP范围/cookie/底字回执，提交另四阶段保护现场检查。旧PASS不继承新边界，当前回归替代；边界回执不是完整峰值/余量。
- host214444-b59047为368次/358不同体、115输入及Python80 PASS；实际解析1594控制PASS（40正向/1554拒绝），非CPU次数。编译失败及五个CPU失败源/固件/日志保留；双native各135输入/ELF匹配复用，未重建/重求根。其他Q/调度/多板未新执行，无硬件操作。其他回绕/完整矩阵、资源余量、普通APP/F411及N02-N25未签，详见[报告104](docs/dev/MPU_NATIVE_VALIDATION.md#104-rpcsubmit队满等待与夹具msp修复-2026-10-26)及runs/mpu-rpc-submit/20261026-v1。

## 109. UART有限等待实际CPU回绕 2026-10-26

- debug224028-72742c/release224334-95c312各九组32/32、137输入PASS：uart-wrap12、uart、submit6/accept6/rpc-wrap3及deadline/core/fp-context/normal-abi。默认35组/132执行/36 ELF不是本批全量PASS。
- 四种UART有限等待各主三点及同种新等待，在一次启动seed后由实际SysTick跨回绕；24个阻塞阶段/每profile、八次主超时。唯一完成、D-1成功晚选中不变、原D超时、迟到RX不丢/不写旧输出及过期EDGE不迟提交通过。实际TX逐字节及长度/校验和一致，最终环/等待/副本0；BOOT/RUNTIME边界不是完整栈余量。
- host223428-e250e3为371次/361不同体、116输入及Python80 PASS；实际函数2278解析控制PASS（64正向/2214拒绝），非CPU执行。最初debug223419-b997f3十二行PASS保留自身范围，本批无新FAIL；双native各135输入/ELF匹配复用，无新构建/静态根求值、其他Q/调度/多板或硬件执行。
- 队列/信号/睡眠回绕、剩余模式/参数/现场/物理IRQ、资源余量、正常APP/F411及N02-N25未签。完整证据见[报告105](docs/dev/MPU_NATIVE_VALIDATION.md#105-uart四种有限等待的实际cpu回绕-2026-10-26)及runs/mpu-uart-wrap/20261026-v1；本批不改变正常APP守卫或生产策略。

## 110. 队列四路径实际CPU回绕 2026-10-26

- debug231719-bf38f9/release230912-b26fb7各十二组46/46、139输入PASS；包含queue-wrap12、UART12/原UART、RPC提交/接收/回复回绕/原deadline、core/FP/非probe/output/tx-worker。默认36组/144执行/37 ELF不是本批全量PASS。
- 新12进程操作6/7/22/20各三点及同种新等待，24个阻塞阶段/八主超时。实际Thread SVC填满8条或向空对象发送3 B；过期不迟交/消费，迟消息保留、头/纯载荷/尾部、旧票据重放拒绝、唯一完成及最终对象/等待/副本0通过。BOOT/RUNTIME边界不是完整栈余量。
- host230922-998501为374次/364不同体、118输入及Python80 PASS；实际函数2858解析控制PASS（92正向/2766拒绝），非CPU次数。原release230538-bd7733的3 PASS/1 FAIL是夹具拒绝首tick前登记，允许等于seed后由CPU实际通过，原139源/ELF/日志保留；不改变生产契约。
- 双native各135输入/ELF匹配复用，未重建/重求根。其他Q/调度/多板或硬件未新执行，普通APP守卫保持；信号/睡眠及其余模式/参数/现场、资源余量、正常APP/F411和N02-N25未签。详见[报告106](docs/dev/MPU_NATIVE_VALIDATION.md#106-队列四种路径的实际cpu回绕-2026-10-26)及runs/mpu-queue-wrap/20261026-v1。

## 111. 信号与调度睡眠实际回绕 2026-10-26

- debug233623-3e666a/release233949-273f5d各十三组50/50、141输入PASS；新wait-wrap4及现有队列/UART/RPC/core/FP/非probe/output/tx-worker。默认37组/148执行/38 ELF不是本批全量PASS。
- Signal三点及新等待跨实际SysTick回绕，D延后一轮扫描仍由真实Give裁决；晚选中保持既定结果。每轮三Give合法产生/合并一个令牌，Poll仅消费一次、不新增等待，旧票据对完成/新等待均拒绝；每profile六被测阻塞/两主超时，最终等待/令牌/副本0。
- ClockSleep另验两次真实睡眠，D-1 Sleeping/一超时成员，D恰一次TimeoutExpire，D+1 Ready/一就绪成员且无超时，D+5后返回0/0；WAITS各计数0。最后被测任务两链成员0，不手动唤醒或合成tick；BOOT/RUNTIME边界不签完整资源余量。
- host233454-9a6415为377执行/367不同体、120输入及Python80 PASS；实际函数1640解析控制PASS（100正向/1540拒绝），非CPU次数。本批无新FAIL，初debug四行PASS保留。双native各135输入/ELF匹配复用，无新构建/静态求值或其他Q/调度/多板/硬件执行。
- 手册2.15已列有限回绕子项退出，其余模式/参数/现场、资源余量、正常APP/F411及门槛3/6/8、N02-N25未签。详见[报告107](docs/dev/MPU_NATIVE_VALIDATION.md#107-信号与调度睡眠实际cpu回绕-2026-10-26)及runs/mpu-wait-wrap/20261026-v1。

## 112. 正常授权固定快照输出 2026-10-27

- debug004330-a22d68/release004838-190f76各九组12/12、144输入PASS，protected-startup只选0；另debug005133-1aa058/release005242-1ecc21各kernel/fp-denied两条真实预期故障通过。默认37组/148执行/38 ELF未全套重跑。
- 正常Manifest下命令/健康六种固定输出有144拒绝（132 BadAddress/12 InvalidArgument）、24实际基本帧+24/前缀-104目标及24合法对齐/非对齐恢复；精确DTO/长度/未写头尾和采样记录保持通过。原42/46/62/八队列目标/四别名与20 tick等待、200 tick守卫保持；新断言位于单个normal-abi进程。
- host004343-aaf7d3为380次/370不同体、122输入及Python80 PASS；实际解析函数4437控制PASS（2正向/4435拒绝），非CPU次数。初debug000932-5ae911已有11次CPU通过后链接Flash超64 B，旧143源/ELF/日志保留；成功类别移构建期并保持原24名判断后，上述启动与正负CPU重新通过，不扩大Flash或删场景。
- 双native各135输入/ELF匹配复用，未重建/重求栈；其他Q/独立调度/多板及硬件未新执行。装配v1第21节30行证据交叉表不关闭完整服务，下一卡9-12正常授权RPC内层。完整矩阵/资源接受/正式模式/普通APP/F411和N02-N25仍未签，详见[报告108](docs/dev/MPU_NATIVE_VALIDATION.md#108-正常授权固定快照输出边界-2026-10-27)及runs/mpu-snapshot-buffers/20261026-v1。

## 113. 正常授权RPC内层 2026-10-27

- safe facade debug012340-067304/release012620-890d5b各七组10/10、147输入PASS；normal-abi/rpc/rpc-deadline/core/fp-context/四IRQ/protected-startup0。默认37/148/38未全套重跑，原有限回绕等独立组不重复计执行。
- 正常十路径141拒绝分100 BadAddress/31 InvalidArgument/10 BufferTooSmall，十五真实基本帧目标、Call记录保持；三事务以192/192、16/32最大载荷恢复，四次真实阻塞短缓冲在选中前写14/detail，完整重试只消费一次。ID1/2/3连续，重复回复/等待拒绝，最终Call/队列/等待/副本空；总6 started/1 granted/5 failed，原队列子集2/1/1保持。
- host011547-8d19e8为382次/372不同体、123输入及Python80 PASS；实际RPC解析3813控制PASS（2正向/3811拒绝），非CPU次数。首CPU011410-5b0696因错误期待通用520而非RPC200上限失败，修改前147/123精确源及原日志保留。旧裸指针观察器下单debug/双profile十行仅保留原范围；当前unsafe-free显式转发观察器重新验证，不直接继承旧PASS。
- 双native各135输入/ELF匹配复用，未重建/提取栈；其他Q/独立调度/多板和硬件未新执行。下一卡13/14/19/20正常UART/日志内层；完整服务/现场/资源接受/正式模式、普通APP/F411及N02-N25仍未签。证据见[报告109](docs/dev/MPU_NATIVE_VALIDATION.md#109-正常授权rpc内层与短缓冲恢复-2026-10-27)及runs/mpu-normal-rpc/20261027-v1。

## 114. 正常UART与日志内层 2026-10-27

- debug015335-ad7c57/release015637-199baa各九组12/12、150输入PASS；normal-abi/uart/output/tx-worker/rpc/core/fp-context/四IRQ/protected-startup0。默认37/148/38未全套重跑。
- 九正常路径123拒绝（94 BadAddress/21 InvalidArgument/6 Denied/2 BufferTooSmall）、十二真实基本帧目标、完整LOG统计/驱动次数保持通过。各UART64字节非对齐读、512/192逐字节测试TX及空写；14记录/2066字节、两合法丢弃/high-water8、五保存帧授予/唯一消费通过。总11 started/6 granted/5 failed、零pending/取消/超时，原子摘要/200 tick守卫/20 tick等待保持。
- host015150-8fad5e为384执行/374不同体、124输入及Python80 PASS；实际解析3043控制PASS（2正向/3041拒绝），非CPU次数。原TX夹具栈故障及150/124精确源保留；借用静态名称表、旧阶段返回后再进IO，经CPU重新通过，不扩2 KiB栈/guard或签native余量。
- 双native135输入/ELF匹配复用，无重建/栈提取、其他Q/独立调度/多板/硬件执行。下一卡剩余标量/不可用条件与机制复用；完整服务/现场/资源接受/正式模式、普通APP/F411及N02-N25仍未签，见[报告110](docs/dev/MPU_NATIVE_VALIDATION.md#110-正常uart与日志内层边界-2026-10-27)和runs/mpu-normal-io/20261027-v1。

## 115. 正常八操作标量边界 2026-10-27

- debug023348-fbccc7/release023844-4a8a39各八组11/11、152输入PASS；normal-abi/health/health-worker/uart/core/fp-context/四IRQ/protected-startup0。默认37/148/38未全套重跑。
- 八操作48拒绝（16 InvalidHandle/16 WrongType/10 InvalidArgument/6 Denied）、14合法恢复、实际零睡眠至少一tick到期/返回、仅current心跳推进及最大合法时长登记通过。最大时长未等待完成；Sleeping保持has_timeout=false/in_timeout_queue=true。原观察及11/6/5服务等待账不变，控制测试最终off/0、调用3/3，不冒充物理输出。
- host022620-715c4e为386执行/376不同体、126输入及Python80 PASS；Q-only后续修改不影响其126源。实际解析1519控制PASS（2正向/1517拒绝），非CPU次数。初错误has_timeout断言与152精确源/ELF/日志保留，修正后重新CPU，不改生产语义；200 tick守卫/20 tick原等待保持。
- 双native135输入/ELF匹配复用，无重建/栈提取、其他Q/独立调度/多板/硬件执行。K04.3紧邻合法边界/支持扩展填充输出明确待验，下一卡按输出操作有限展开；完整服务/资源接受/正式模式、普通APP/F411及N02-N25仍未签。见[报告111](docs/dev/MPU_NATIVE_VALIDATION.md#111-正常八操作标量边界与有限复用-2026-10-27)及runs/mpu-normal-scalar/20261027-v1。

## 116. 固定快照四现场相邻边界 2026-10-27

- debug030842-5043e7/release031135-eeccd1各七组13/13、156输入PASS；新snapshot-context四进程、normal-abi/core/FP/四IRQ/protected-startup0/health。配置默认38组/152执行/39 ELF，不是本批全套通过。
- 六固定快照在基本32/扩展104 B及0/4实际填充下，各验两合法相邻地址/两单字节重叠拒绝；每profile96次SVC、48合法/48 BadAddress。合法DTO/关键字段、完整拒绝输出/采样缓存、canary/非结果硬件字段及每次调用者GPR/CONTROL/FP恢复通过。BOOT/RUNTIME MSP边界通过，不签native资源余量。
- host030818-840a62为390执行/379不同体、128输入及Python80 PASS；三新独立体和一重复wait内部测试。实际runner解析3690控制PASS，8正向/3682拒绝，非CPU次数。首Q/H仅编译失败，156/128精确源和原日志保留；修正夹具连接后CPU重新执行，无生产变更/扩容或场景删减。
- 双native各135输入/原ELF/map匹配复用，未重建/重求根，无独立调度/多板/其他Q/硬件新执行。K04.3剩余7/10/12/13/20/21/22及可阻塞输出，不以立即快照替代保存帧交付；完整服务/资源/正式模式、普通APP/F411及N02-N25仍未签。见[报告112](docs/dev/MPU_NATIVE_VALIDATION.md#112-固定快照四现场与真实相邻输出-2026-10-27)及runs/mpu-snapshot-context/20261027-v1。

## 117. 数据输出四现场与真实延后授予 2026-10-27

- debug033500-c580b8/release033823-cb2d3c各十组19/19、161输入PASS；数据/快照各四、normal-abi/rpc/uart/output/core/FP/四IRQ/protected-startup0。默认39组/156执行/40 ELF，非本批全套通过。
- 七数据形式每场52调用，四现场每profile208 SVC/104合法/104拒绝、48真实延后授予；12被测阻塞/交付/选择及24总等待/授予每场，无pending/失败/超时/取消，队列8/log4/UART12字节及两RPC消费干净。保存GPR/CONTROL/EXC_RETURN/upper FP和实际调用者完整FP恢复、输出/未写尾部/拒绝观察保持通过。
- host033440-641828为394执行/382不同体、130输入及Python80 PASS，新增三独立体和一个重复wait；实际解析10282控制PASS（8正向/10274拒绝），非CPU次数。三原失败/161源和前后prologue保留，拆分策略构造先返回再提交后BOOT/RUNTIME边界通过，不扩8 KiB MSP或签native余量。
- 双native135输入/原ELF/map匹配复用，未重建/重求根；其他Q/独立调度/多板/硬件未新执行。下一卡为五短缓冲形式与UART空/到期的失败输出支持现场及有限错误裁决；Granted不是OutcomeFailed/TimedOut。K04.3整体/门槛3/6/8、普通APP/F411及N02-N25未签。见[报告113](docs/dev/MPU_NATIVE_VALIDATION.md#113-数据输出四现场与真实延后授予-2026-10-27)及runs/mpu-data-context/20261027-v1。

## 118. 失败数据输出四现场 2026-10-27

- debug040052-b848bd/release040511-7ef6c9各十一组23/23、162输入PASS，包含data-errors/data-context/snapshot-context/irq-context各四、normal-abi/rpc/uart/output/core/FP/protected-startup0。配置40组/160执行/41 ELF，未全套重跑。
- 错误族每场56调用：24 BadAddress、24 BufferTooSmall、4 TimedOut、4 InvalidArgument；每profile40真实短Failed/8等待超时/96完整恢复。UART晚到数据由新接收取得，短缓冲完整重试仅消费一次，LogInspect容量先于地址检查。保存现场/实际用户恢复、原输出/尾部及最终队列/调用/等待守恒通过，BOOT/RUNTIME MSP边界通过，不签native峰值或余量。
- host040027-060af1为399执行/385不同体、132输入及Python80 PASS；实际解析21420控制PASS（16正向/21404拒绝），非CPU次数。首错误debug035908-03a021四场也通过，本批无新FAIL；共享Granted族已按当前源码重跑。
- 双native135输入/原ELF/map匹配复用，未重建/重求根，无独立调度/多板/硬件新执行。有限输出H/Q现场补项就绪，其他复制前错误仅源组合；K04.3整体/完整逐操作服务、资源接受、正常模式、普通APP/F411和N02-N25未签。见[报告114](docs/dev/MPU_NATIVE_VALIDATION.md#114-失败完成四现场与保留重试-2026-10-27)及runs/mpu-data-errors/20261027-v1。

## 119. 有限服务裁决与完整Q基线 2026-10-27

- 当前完整debug043117-1825ca/release044227-48dfc6各40组160/160、162输入、41 ELF PASS，含全部26启动/40域关系/8故障、上下文/回绕/业务组。DebugMonitor使能刺激仍unsupported-required-F411，不据全套通过签硬件支持。
- uart-multi首轮实际四actor登记回执、原32/32及混合48/46/2、最终pending0/字节/校验和通过；18实际解析控制PASS。首次完整debug042353-6adc66第55次汇总31/31失败，162源/ELF/日志保留；修正登记屏障后单debug043036-35165a及完整双profile重新通过，原时限/容量/优先级/统计预期不变。
- H040027-060af1的399执行/385不同体/132输入及Python80、双正常native135输入/原ELF/map匹配复用，未重跑H/独立调度/多板或重建native，无硬件新执行。30操作有限裁决区分直接CPU/源组合/不适用，非全部参数/现场CPU积。
- 门槛6有限集成前H/Q就绪，完整服务/N/K/F未签；门槛3资源接受、8正常模式及普通APP/F411/分类压力/性能/长稳保持未验收，仅N01关闭。见[报告115](docs/dev/MPU_NATIVE_VALIDATION.md#115-有限服务裁决与完整矩阵重绑定-2026-10-27)和runs/mpu-service-disposition/20261027-v1。

## 120. RpcReply编码与RX静态预算 2026-10-27

- H145628-54f9ec为401执行/387不同体、132输入与Python80 PASS；两新增独立体覆盖64个三字组合、原线格式/解码一致及宿主截断优先级。早期H145320-4df057仅有相同401个Rust执行，未计Python。
- 定向debug145454-32f1c3/release145945-36d518各15组42/42、162输入PASS：正常ABI/RPC各阶段/回绕、真实RX/命令/健康、启动0/6/24/25、数据/快照四现场及FP/IRQ。默认40组160未本批全套重跑；报告115全量仍属旧编码器输入。
- 新native debug145404_2a8ed3/release145701_e9ce71各135输入构建/布局/提取通过；实际RX基本静态PSP1736/428 B，较旧分别减少104/24 B，原2016 B内差额280/1588 B未接受。DIE/BL/无未知普通callee、无FP/CONTROL写入和PendSV基本保存合同检查通过，不签新候选其他根/MSP/峰值。
- 本批无新FAIL/硬件操作，独立调度/多板未新执行；新ELF仍link-only不可烧录。门槛3/8、完整预算/普通APP/F与N02-N25未签，守卫保持，仅N01关闭。见[报告116](docs/dev/MPU_NATIVE_VALIDATION.md#116-rpc回复直接编码与rx栈路径-2026-10-27)、资源52和runs/mpu-reply-stack/20261027-v1。

## 121. 当前候选六根与资源汇合 2026-10-27

- 116双native各135输入/ELF/map/图/布局匹配，生产源码不变。实际重跑既有检查：release基本PSP为Idle116/RX428/TX212/健康1136/命令1216/Sender1624 B，debug376/1736/1688/3712/3472/3952 B；条件运行MSP1800/5372 B，16阶段支持包络3820/7576 B。
- 14个具名owner25972 B及其他1900/2024 B与内核27872/27996 B闭合；Flash138540/393760 B，五arena57344 B和原池/栈/guard/容量保持，无当前支持静态范围超限。运行52/启动31/基本现场52共135模型拒绝PASS，不是CPU/Rust次数；健康/命令/Sender旧拒绝套件未重跑。
- H401/387/Python80及双profile各15组42次/162输入按哈希复用，未新执行H/Q/构建/调度/多板/硬件。Q联合十窗MSP痕迹debug7284/release3528 B，属于测试I/O/八位IRQ镜像；不与四位native编译图跨ELF签峰值或裕量。
- 当前静态重绑/总账子项已退出，完整运行支持/资源余量、正常模式8与普通APP/F仍未签；守卫保持，仅N01关闭。见[报告117](docs/dev/MPU_NATIVE_VALIDATION.md#117-当前六根与条件msp资源汇合-2026-10-27)、资源53及runs/mpu-reply-resource/20261027-v1。

## 122. 正常模式候选与当前回归失败 2026-10-27

- 真实protected-app release155919_20bc68/debug160016_1ef3fa各135输入构建/身份/真实Reset/五入口/分配范围检查通过，Flash137228/392944 B、内核27872/27996 B；不继承旧审计PSP/MSP证书。成功构建输入已在恢复守卫前保存，非当前HEAD正常可用声明。
- regression20261027_160305为五板可信APP release、F411 APP debug/Bench release共7 PASS/0 FAIL/2明确SKIP；identity161103-c46d25为49/49 PASS含9实际ELF；host160640-dc2054为401执行/387不同体/132输入及Python80 PASS。正常模式7类前置拒绝在wrapper修订前后分别通过，不合计为14不同条件。
- Q debug160751-783c53计划5组11次，实跑5次为4 PASS/1 FAIL；startup24第6窗Sender完成为零，后续6次和release Q未执行。同一ELF的icount诊断十窗有进度后在原排空上限FAIL，非正式runner PASS；不能据旧成功、换时钟或一次重跑关闭。
- 原wrapper不完整回执、Python import遮蔽、首身份输入schema错误和WSL引号127分别保留，不冒充CPU/内核结果。门槛7重开，普通编译守卫恢复，161811_d74c17为预期101拒绝。正常运行/完整资源/F与N02-N25仍未验，只有N01关闭；未触碰硬件。见[报告118](docs/dev/MPU_NATIVE_VALIDATION.md#118-正常模式候选与联合负载停止点-2026-10-27)和runs/mpu-normal-mode/20261027-v1。

## 123. 联合观察器修复与默认debug剩余失败 2026-10-27

- 原生产/构建135输入保持118守卫基线不变。排空完整4096 B副本检查延后至原廉价条件全部成立，最终断言/截止保持；固定时钟前后十窗相同，最后诊断215/216变216/216并完整排空。健康六输出家族分类另有2个H独立测试，业务/错误/未知前缀仍不忽略。
- host164503-f956b8为403执行/389不同体/132输入/Python80 PASS。最终release165156-0491bc为定向5组11/11、162源PASS；最终debug164559-05cae7为4 PASS/1 FAIL，165514-ff9ee7补测未执行六次全PASS，同源选定11次合计10 PASS/1 FAIL，不能写成debug全绿或默认全套通过。
- 首诊断163219-95d105的健康解析失败、中间164116-9fe60d的单次PASS及固定时钟FAIL/PASS对照保留独立来源。最终debug同ELF固定时钟全程PASS，但默认时钟仍第6窗无Server回复；排空观察器/健康分类已修，不签该窗口或认定纯环境问题。
- 没有新native/多板/独立调度/硬件执行；普通守卫与门槛7/最终资源/普通APP/F待验收保持，只有N01关闭。见[报告119](docs/dev/MPU_NATIVE_VALIDATION.md#119-联合负载观察器修复与剩余默认窗口失败-2026-10-27)及runs/mpu-joint-drain/20261027-v1。

## 124. RPC完成阶段与窗口执行证据 2026-10-27

- H172837-6f911e：405执行/391不同体、132输入、Python80 PASS；新增两个服务完成计数体，覆盖在途/平衡/过量/溢出。最终release174025-bf07ed：定向5组11/11、162源PASS；联合212/212请求、27快照、242诊断、40feed及原等待/队列/副本/字节守恒。
- 最终debug173905-332392：startup24第5窗feed0 FAIL，健康9次SVC/12次选择、Sender15次SVC/4次选择且回复2。174410-e226af同162源补其余10/10 PASS，选定11次合计10 PASS/1 FAIL，非默认40组160次全套。中间末尾计数/作用域编译/心跳失败均保留，不以单次PASS替换。
- 三个预先冻结的同失败ELF指令时钟shift2/3/4诊断均退出0、十窗及原排空通过，均不计正式默认验收或F性能。CURRENT模差仅相位诊断，不是CPU耗时/周期/WCET。正式runner、原窗口/截止/容量/优先级保持。
- 135生产/构建输入未变，无新native/多板/独立调度/硬件执行。正常发布、完整资源/业务/F及N02-N25仍未签，只有N01关闭。见[报告120](docs/dev/MPU_NATIVE_VALIDATION.md#120-rpc完成阶段与默认窗口执行证据-2026-10-27)和runs/mpu-joint-timeline/20261027-v1。

## 125. 显式指令时钟功能矩阵 2026-10-27

- [Q时钟合同v1](docs/dev/QEMU_CLOCK_CONTRACT_v1.md)：默认host不变，instruction显式固定shift0/align off/sleep off。它是功能模型，可能提供远多于F411的预算，不代表实际CPU性能/无饥饿，不关闭旧host失败。原访客/断言/窗口/截止/容量不变。
- qemu-clock-tests175558-4551f6的17项独立PowerShell/四输入PASS；instruction首debug startup24的175611-696525单次PASS。完整debug175703-e13f37/release180900-d4c556各40组160/160、41 ELF、163源PASS；DebugMonitor刺激仍unsupported-required-F411，不能替代F。
- 22个可比执行ELF与120逐字节相同；debug联合专项/完整矩阵11056 B stdout完全相同，214/214请求、27快照、235诊断、40feed及原守恒。未指定ClockMode的host debug core182453-442de6单项PASS，实际无icount；不外推为默认host联合通过。
- H405/391不同体/Python80、132源逐哈希复核复用，未新执行；161原Q输入及135生产/构建输入不变。无新native/多板/独立调度/硬件执行。正常守卫、门槛7、完整正常资源/性能/F及仅N01关闭保持。见[报告121](docs/dev/MPU_NATIVE_VALIDATION.md#121-显式qemu功能时钟与完整矩阵-2026-10-27)和runs/mpu-clock-contract/20261027-v1。

## 126. F411显式正常实验构建 2026-10-27

- 正式protected-app release183517_ecf528/debug183647_23c1e4构建及实际ELF结构通过：role7/variant0/flags3、正常Reset/五入口/真实BSP、原Flash/RAM范围且无probe/审计/旧业务owner。ELF为8E489359.../AC89ABDB...，与118候选相同；Flash137228/392944 B、内核静态27872/27996 B，不是运行水位/峰值。
- regression183839：7 PASS/0 FAIL/2 SKIP，含五板可信APP release、F411 APP debug和Bench release；F103 debug默认禁用、SkipSmoke且FlashOnSmoke=false。七前置拒绝均无新build目录；identity184221-bddf9c的49项/9真实镜像PASS，全部九ELF与118候选相同，135输入一致。
- 121的Q双profile各40/160、H405/391/Python80与17时钟检查，消费源163/132/4逐哈希复核复用，未新执行；不将其当native main的运行证明。无独立调度或硬件执行。
- F411显式实验构建现可用，默认app/Bench仍可信；默认host联合FAIL、正常实际权限/业务、完整资源/压力/性能及F仍未签，仅N01关闭。下项2.17为模式/来源感知正常验证工具，构建/身份不代替实机验收或烧录批准。见[报告122](docs/dev/MPU_NATIVE_VALIDATION.md#122-f411显式正常实验构建开放-2026-10-27)及runs/mpu-experimental-app/20261027-v1。

## 127. 正常APP来源预检 2026-10-27

- [离线入口](scripts/test/run_app_image_tests.md)最终app-image-tests/20261027-192547-c7d40c为77/77项PowerShell检查、八输入PASS，completed=true；使用九当前构建及两个历史错误角色ELF，未新构建/运行镜像。
- 覆盖保护回执/身份/hash/板型/归档及lease，可信显式镜像和默认无本地镜像兼容；实际smoke/soak CLI负例先拒绝，正例仅在明确设备stub处失败，不伪造串口通过。保护下载参数指向正式flash_board及本次归档ELF。
- 生产135、Q各163、H132及clock4消费源核对不变，旧回归复用未重跑；无实际COM打开、探针、烧录或复位。来源预检不证明板上镜像或任务隔离，协议/资源/性能验证保持false。
- 仅2.17来源预检工具子项交付；正常协议/Fake Bridge、完整资源/分类压力/F411时延/watchdog/故障/1小时、host联合FAIL和N02-N25保持未签。见[报告123](docs/dev/MPU_NATIVE_VALIDATION.md#123-正常app镜像来源预检-2026-10-27)及runs/mpu-app-preflight/20261027-v1。

## 128. 正常候选静态资源子范围 2026-10-27

- 122实际正常release/debug原ELF/map及135源核对通过，既有提取器各生成21根实际图，245/3460函数；两次图提取及一次固定汇合成功，不是42次CPU执行。
- 当前正常PendSV序列和保留普通代码检查成立，RX/TX条件基本PSP为release428/212、debug1736/1688 B；相对2016 B可用的差额1588/1804及280/328 B未签运行余量。14实际owner25972 B、五私有类型DWARF尺寸/对齐与原账匹配；Flash/内核静态仍在原范围。
- 命令/健康/Sender/Idle及完整启动/Handler/MSP保持未绑定/未知，正常ELF没有审计描述，不自动继承旧六根成本。完整资源、实际运行/权限和F411仍未验收，host联合FAIL及仅N01关闭保持。
- 生产135、Q163/H132/clock4及预检八输入复核复用，未重跑或访问硬件。当前用户已确认后续F411验收授权与安全条件；本次授权不计作硬件结果。证据见[报告124](docs/dev/MPU_NATIVE_VALIDATION.md#124-正常固件图与两个基本psp子范围-2026-10-27)、资源55和runs/mpu-normal-resource/20261027-v1。

## 129. 实机前置SWD连接未通过 2026-10-27

- 本次授权后核对唯一ST-Link V2-1及COM6 USB父设备同一序列号，蓝牙端点不参与。实际串口未打开，未烧录正常候选。
- 普通SWD设备ID读取和一次复位下连接均退出1、JtagNoDeviceConnected；info虽退出0但正文目标探测失败，不计PASS。芯片/MPU身份门槛未满足，后续flash/smoke/隔离/资源/性能未执行，不以旧固件输出替代。
- 物理连接/供电/复位状态待用户核查，未确定具体原因；目标是否真正复位未知，首失败保留。不重复同条件至PASS，不整片擦除或修改正常固件掩盖连接问题。
- 既有资源/Q/H/预检输入未变，复核复用未重跑；N02-N25和原host联合FAIL保持。见[报告125](docs/dev/MPU_NATIVE_VALIDATION.md#125-已授权实机前置与swd停止点-2026-10-27)及runs/mpu-normal-hil/20261027-v1。

## 130. 严格工具及正常保护APP有限实机 2026-10-27

- 当前来源预检app-image-tests/20261027-204434-290217为77/77、九输入PASS；协议工具app-protocol-tests/20261027-204603-2c340d为61/61、十二输入PASS，44纯工具/17实际CLI设备前控制，均不执行设备或固件。
- 当前F411身份/MPU实读通过：同一授权探针、COM6父设备对应；1800 kHz下独立OpenOCD/probe-rs一致读0x10006431/0x800。原125失败仍保留；本次100 kHz速度错误样本不计身份PASS。
- 正常release SHA256=8E4893596D4FED260F0593E8C9457618CB9B40CC51DCB8D7ACA9B6AC3CEE0295正式下载/verify通过；smoke/20261027_204718_a3d68a_f411-nucleo五项协议通过。boot=true、task_banner=false且启动含残留混合行；STAT只验前缀，不验完整任务/健康或运行镜像身份，LED/PWM不签物理输出。
- 真实正常固件bridge/20261027-204844-f98ad7 PC Fake GRBL单$I作业通过，最终completed/idle，lines/sent/acked=1/1/1、零在途/错误，11/11主机回复、零pending。只有短时健康观察，不外推完整协议/容量/恢复或长期负载。
- 135生产/Q163/H132/clock4逐哈希复用，未新构建或CPU/宿主执行。完整实际权限、PSP/MSP/性能、分类10000竞争、watchdog/专用故障/1小时及host联合FAIL仍未签，N02-N25不关闭。见[报告126](docs/dev/MPU_NATIVE_VALIDATION.md#126-严格串口工具与正常app首轮实机-2026-10-27)及runs/mpu-app-protocol/20261027-v1。

## 131. 完整STAT与正常健康短时观察 2026-10-27

- 格式/事务app-health-tests/210830-dbe743：64/64、14绑定源；来源/实际CLI设备前控制app-image-tests/210850-516f7d：81/81、11源；bridge协议210940-a5b7fe：61/61、12源。三项独立，不计CPU/设备执行。
- 正常release同一8E489359...ELF，独立暂停CPU整段Flash读回137228 B/四PT_LOAD全部匹配；临时调试冻结恢复原值0并resume。运行中读回不符、probe-rs verify输出Mismatch/退出0均保留，不据该退出码签校验。
- 正式soak/20261027_212439_4fc7e3：无新Flash，固定预热后60秒负载及尾部61848 ms，222命令/零失败重试；111完整header/三CNC/六TASK、13健康/13全六新鲜采样，watchdog开启/feed前进，错误/告警/丢弃/溢出0。完整观察通过不是完整APP/协议矩阵通过。
- 六角色被动缓存水位见[资源56](docs/dev/MPU_RESOURCE_BUDGET_v1.md#56-正常release短时缓存水位观测)，非最坏界/MSP/余量接受。接受区间无调试器；目标时延、watchdog拒绝/故障/1小时未测，不以主机时长替代。
- 135生产/Q163/H132/clock4源复核复用未重跑；完整业务容量/恢复/实际权限/资源/分类压力/F和host联合FAIL未签，仅N01关闭。见[报告127](docs/dev/MPU_NATIVE_VALIDATION.md#127-完整stat与正常健康短时观察-2026-10-27)、runs/mpu-normal-health/20261027-v1。

## 132. 正常双容量与明确拒绝恢复 2026-10-27

- 最终协议/夹具/CLI220355-656b6f为88/88、16源（含一次PC导出器构建/两次导出，不是固件执行）；健康220405-5136d8为64/14，来源220410-7f40e8为81/11。135生产/Q163/H132/clock4复核复用，未重编板级固件/重跑全H/Q。
- 同一正常8E489359...ELF再次暂停读回全部137228 B/四PT_LOAD匹配，冻结恢复原0；无新Flash，串口接受区间无调试器。v1主机截止FAIL及11待决保留；记录器修正后的独立reset新样本不重放旧未知请求。
- lines220724-2bfa5d：128行/1024 B，满后拒绝/快照不变、128逐行输出/发送/确认，282/282回复/四明确拒绝/零待决。bytes220843-016011：69行/8192 B，额外一字节拒绝/不变、69全输出/确认，164/164/四拒绝/零待决。两例各清空后完成新$I一行/2 B，零在途/错误，原ACK800/单次尝试及固定负载不变。
- 旧记录器200条约5960 ms、新约283 ms仅主机数据，不签F411时延；完整协议控制/未知协调、慢TX/并发公平/分类压力、实际权限/资源/性能/watchdog故障/1小时及旧host联合FAIL未签，仅N01关闭。见[报告128](docs/dev/MPU_NATIVE_VALIDATION.md#128-正常双容量与明确拒绝后的新作业-2026-10-27)、runs/mpu-normal-capacity/20261027-v2。

## 133. 正常确定性控制与GRBL错误恢复 2026-10-27

- 协议223215-4ea30c为102/102、19源，新增控制peer/快照/截止及实际CLI边界；一次PC编译/三夹具导出，非固件执行。健康64/14、来源81/11、135生产/Q163/H132/clock4按消费hash复核复用，未重编板级固件/重跑原全套。
- 同一正常8E489359...候选重新暂停读回四段137228 B一致、调试冻结恢复0/resume，无新Flash；当前探针/COM6父设备一致。独立reset/唯一ECHO后接受，串口期间无调试器/运动连接。
- hold-abort224015-b88e6f：Hold静止/Resume/Abort及先Aborting后banner/Idle；3作业输出、2成功响应、1取消，63/63回复/零待决，新$I完成。grbl-error224050-8ad275：error:7后Faulted/静止/Abort/Idle，59/59/零待决，新$I完成；acked包括错误响应，累计errors1不因恢复归零，last_error为0。
- 两例主机ABORT到软复位观察273/266 ms满足冻结1000 ms，不签目标微秒。完整协议/未知协调、并发公平/压力、实际权限/完整资源/性能/watchdog故障/1小时及旧host联合FAIL仍未签，仅N01关闭。见[报告129](docs/dev/MPU_NATIVE_VALIDATION.md#129-正常确定性暂停恢复中止与grbl错误-2026-10-27)、runs/mpu-normal-control/20261027-v1原始结果及v2当前封存；v1文档漂移复核失败保持，不改写原seal或重跑硬件。

## 134. 实际正常条件静态资源重绑 2026-10-27

- 同一正常双profile/135源及124实际图复核；六个基本PSP根、六Handler条件运行和16支持MSP阶段在正常字节重验，未新编固件/执行CPU或访问硬件。正常无审计描述，未把旧成本/地址写回图。
- PSP release116/428/212/1136/1216/1624 B、debug376/1736/1688/3712/3472/3952 B，对应Idle/RX/TX/健康/命令/Sender。MSP运行1800/5372、生命周期3828/7576 B，8192内的差额4364/616未签余量。release内联使驻留帧多8 B，不能用旧3820替代实际3828。
- 六套模型拒绝52/16/28/37/52/31及新泛型2拒绝，共218；Sender3正向控制。四次适配失败与当前具体输入/原始输出/转换文本保留，非内核bug或218次CPU执行；25泛型绑定按实际DIE/worker边，不凭名字/大小猜测。
- 原H/Q/clock、102/64/81工具和旧F样本复核复用、未重跑。完整运行支持/水位/余量、实际权限/压力/时延/watchdog故障/1小时及host联合FAIL仍未签，仅N01关闭。见[报告130](docs/dev/MPU_NATIVE_VALIDATION.md#130-正常六任务基本现场与支持msp重绑-2026-10-27)、[资源57](docs/dev/MPU_RESOURCE_BUDGET_v1.md#57-实际正常六根与支持的msp阶段重绑)、runs/mpu-normal-bounds/20261027-v1。

## 135. 正常release三负载资源观测 2026-10-28

- 新48读取/15四STATpeer纯控制通过，原H/Q/clock及102/64/81工具源复核复用未重跑。旧v1基线负载通过/读器unknown xpsr失败分别保留，按实际OpenOCD0.12.0的xPSR修正后另建新reset样本，未放宽预算/截止或改固件。
- 当前授权探针/COM6、正常8E489359.../135源及整段Flash137228 B匹配。串口接受期间无调试器；之后两遍固定58192 B读回、冻结0恢复0/resume。MSP缓存/原始前缀均2768 B，年龄21/10/32 tick、observer_boundary=false，各一次取得。
- 三负载：正常FullHealth60秒312/312、156STAT、13/13；满8192 B/69行Fake及新$I后NoReset FullHealth15秒75/75、37STAT、3/3；十窗四STAT响应放大40/40，UART TX峰值1018 B/命令队列3。Sender使用1216→满字节1440 B，全部六PSP未超57节静态界/64字警戒；详细范围与时间分账见资源58。
- 只签限定运行观测，不签最坏峰值/debug实机/全部阻塞、完整支持/余量、实际权限/分类压力/目标100us/100us/20ms/watchdog故障/1小时或host联合FAIL，仅N01关闭。见[报告131](docs/dev/MPU_NATIVE_VALIDATION.md#131-正常release三负载psp与msp实机观测-2026-10-28)、[资源58](docs/dev/MPU_RESOURCE_BUDGET_v1.md#58-正常release三负载psp与msp观测)、runs/mpu-normal-watermarks/20261028-v1。

## 136. 正常配置测量入口与链接控制 2026-10-28

- 同一正常双ELF/各135输入复核，12纯边界控制通过；实际$t/$d解码41693/131567条，普通CPS两FFI、直接CPSID五个启动拒绝/致命分支，调用点165/168与2/2仅为静态清单。
- 当前实际汇编器/rust-lld的独立非固件控制，四BL/尾跳wrap/real重定位通过，非CPU执行或完整正常固件包装证明。旧H/Q/clock及102/64/81按消费输入复核复用，未重跑；无新native/硬件操作。
- [目标测量契约v1](docs/dev/MPU_TARGET_TIMING_v1.md)冻结支持/静态4096 B/新增驻留64 B实现上限、SVC/PRIMASK/就绪epoch端点与回归；不是已实现模式、运行余量或100us/100us/20ms通过。MSP2768 B包含启动痕迹，不当运行峰值。
- 见报告132/资源59、runs/mpu-measurement-entry/20261028-v1；完整资源/debug、实际权限/FP矩阵、分类压力/目标时延/watchdog故障/1小时及host联合FAIL仍未签，仅N01关闭。

## 137. 计时纯核心与ARM几何 2026-10-28

- 正式host-tests/20261028-011825-29ec33：Rust443执行/429不同名、134输入，新增计时38项；Python80通过，零失败。SVC分类/量化/桶/饱和、mask外层与发布待决、五任务代数/合并响应/每次选择/超龄/取消/守恒均为纯状态检查。
- 两个10000轮/事件固定种子轨迹不算CPU/驱动完成竞争；零样本排空与任务覆盖分开，旧代数/未知mask/错配/未完成不被掩盖。前两版434/441和对应源保留，不当当前结果。
- ARM no_std对象编译/符号尺寸通过：2424+6×112+880=3976 B，对齐8，仅余120 B给后续状态；非产品固件或CPU执行，未签完整4096/64 B或时延。新模块未接入运行，原正常135消费源及适用Q/工具复核复用，未重跑native/Q/F。
- 见报告133/资源60/[目标测量9节](docs/dev/MPU_TARGET_TIMING_v1.md#9-纯状态核心实现范围)、runs/mpu-timing-core/20261028-v1。实际配置/权限/FP、完整资源/debug、分类压力/100us/100us/20ms/watchdog故障/1小时及host联合FAIL仍未签，仅N01关闭。

## 138. 独立测量身份与可信计数器启动 2026-10-28

- 正式双测量/双正常及七兼容11构建、10非法配置拒绝通过；55身份/89来源、102协议/64健康/17时钟工具检查通过。实际双测量改名/伪回执在正常APP两个CLI的设备动作前拒绝，不访问硬件。
- 正式H460执行/446不同名、136输入和Python80通过；新增17项配置/有界轮询，独立带特征启动host doubles10项通过。真实DWT/TIM2启动代码已接可信生产路径，但仅clock-startup-only，未实机校准或生成一致扩展运行时间戳。
- Q instruction双profile各40组160次/163输入通过；本批Q没有启用测量feature，不能计作计时钩子CPU或F411性能验证。完整结果与原始警告见报告134。
- 双测量Flash138464/400488 B、内核静态27936/28060 B，启动记录64 B；正常和兼容无该符号。纯统计3976 B未接运行，合计下界4040 B，完整4096/新增驻留64 B、运行余量及100us/100us/20ms均未签。
- 见[报告134](docs/dev/MPU_NATIVE_VALIDATION.md#134-独立测量身份与可信计数器启动-2026-10-28)、资源61/目标测量10节及runs/mpu-timing-clock/20261028-v1。无新F样本，实际权限/完整FP/分类压力/watchdog故障/1小时及旧host联合FAIL保持，仅N01关闭。

## 139. 可抢占运行时基与限定CPU验证 2026-10-28

- H479执行/465不同名、138输入，新增19项运行时基/Python80及独立特征启动10项通过。两小时纯轨迹不等效长稳或真实完成竞争。
- 六个F411构建、50身份/79来源/17时钟工具通过；其他四板未重跑。双测量64+12+4记录80 B，统计加时基下界4056 B、余40 B；完整4096/新增驻留64 B未签。
- Q双profile各5组6次/165输入通过；组件用可信测试I/O验证真实SysTick/SVC相互抢占，不含MPU或DWT/TIM2证明。其余core/启动0与6/MSP/FP保持各自范围；完整默认41组/161次本轮未跑，不拼接旧全量为当前全量通过。
- 102协议/64健康仅按源hash复核复用。未访问硬件，三个统计端点/窗口协议、物理频率/WFI和独立长停顿界均未验。见[报告135](docs/dev/MPU_NATIVE_VALIDATION.md#135-可抢占运行时基与真实异常组件测试-2026-10-28)、资源62/目标测量11节及runs/mpu-timing-epoch/20261028-v1。完整目标/旧host联合FAIL保持，仅N01关闭。

## 140. 实验钩子功能与资源拒绝 2026-10-28

- H493执行/479不同名、140输入，14项新增窗口测试/Python80及独立启动10项通过；四个F411双测量/双正常构建通过。其他板/Bench、身份/来源/协议/健康工具和完整Q未重跑，不拼为当前全量PASS。
- 非测量Q instruction双profile各4组5次/171输入通过；测量Q仅release启动0功能通过，debug同源启动0失败。release记录456 SVC/70阻塞/4320 mask、83发布/选择/响应起始/完成，五角色/零待决/守恒。时基是明确测试序列，真实MPU不被模拟；非物理时延或完整FP/权限验收。
- 七符号4088 B、实际内核静态净增4096 B；debug四mask局部帧88/88/160/200 B加24 B包装与下层调用，已违反新增链64 B，完整资源拒绝签收。正常release ALLOC与135一致，debug只.rodata变化，不据此继承完整栈接受。
- [报告136](docs/dev/MPU_NATIVE_VALIDATION.md#136-实验测量钩子与debug资源失败-2026-10-28)/资源63/目标测量12节，证据runs/mpu-timing-hooks/20261028-v1。无硬件操作；不将测量版本送实机，完整目标及旧host联合FAIL保持，仅N01关闭。
## 141. 独立后端与mask子链回归 2026-10-28

- H505执行/491不同名/Python80、独立启动10项及四个F411正常/测量构建通过；12项新增纯检查不算硬件/完成竞争。
- 非测量Q instruction完整双profile各41组161次/174输入执行通过；其后仅两个被cfg排除的测量文件变化，按实际ELF/开关/其他源不变复核复用，未重跑。测量Q双profile各启动0/6通过，五角色/排空/守恒与零整栈扫描成立，缓存最小69/108字无警戒。测试计数源不证明物理时延。
- 原调度contract双profile各13+1通过，12条未知mpu-timing cfg警告保留；产品test-io指定编译拒绝通过。其他板/Bench和协议/身份工具未重跑。
- mask子链debug56/56、release56/60 B已在实际图核定；debug tick/selected/valid_svc仍104/96/88 B，完整新增64 B拒绝签收。静态净增release4096/debug4092 B，未签全部父链/运行余量或实机性能。
- 见报告137/资源64/目标测量13和runs/mpu-timing-stack/20261028-v1。没有硬件操作，完整目标及旧host联合FAIL保持，仅N01关闭。

## 142. 就绪子链分段回归 2026-10-28

- H507执行/493不同名/Python80、独立启动10项、四个F411正常/测量native通过。两项新纯参考检查不算真实CPU竞争。
- 测量Q两profile各启动0/6、174当前输入通过，原16步/五角色/既有pending/冻结守恒与full_scans=0成立；缓存最小69/108字，无警戒。真实MPU配可信测试计数源，不证明目标微秒或F411性能。
- 非测量完整Q保留137的双profile41组161次原执行：只有三个未编译测量源不同，经cfg/其余输入/实际ELF复核复用，未重跑；原调度/其他板/Bench及工具检查未重跑，不拼当前全量结论。
- selected/valid_svc两profile普通子链56/56 B；debug tick96 B仍超64，完整父链/release内联/SVC未知边未签。mask56/56与56/60 B、4088 B状态及净增debug4092/release4096 B保持；正常固件全部ALLOC与137相同，不继承完整资源接受。
- 见报告138/资源65/目标测量14与runs/mpu-timing-ready/20261028-v1。无硬件访问，完整1.2、压力/权限/FP/性能/watchdog故障/1小时及旧host联合FAIL未关闭，仅N01关闭。

## 143. 有限观察子链与父帧对照 2026-10-28

- H511执行/497不同名、140输入/Python80，独立启动10项、四个F411正常/测量构建通过。四项新增纯残量/窗口参考检查不算CPU压力或物理时间。
- 测量Q两profile各正常0/待决6、174当前输入通过，真实MPU/五worker/原16步/既有pending/冻结守恒与full_scans=0保留。缓存最小69/108字无警戒，MSP缓存7284/3560 B不当原生最坏界。
- 所有可解析独立观察子链<=64 B：debug tick64、两profile selected/valid_svc56/56，release后端tick_at60但未覆盖完整内联调用者。debug父帧对照与选定帧筛查已交，不等于完整路径峰值差；完整父链预算及SVC5/1未知边仍未签。
- 原完整非测量Q按四个未编译测量源排除证据复核复用，未重跑41/161；原调度/多板/Bench及工具未重跑。状态4088 B、净增debug4092/release4096 B不变，正常ALLOC与138相同，不继承完整资源接受。
- 当前入口见报告139/资源66/目标测量15及runs/mpu-timing-conservation/20261028-v1。无硬件访问，完整1.2及全部原未验项、旧host联合FAIL保持，仅N01关闭。

## 144. 运行父链与异常支持阶段 2026-10-28

- 当前四个既有ELF的六运行C根、实际异常入口及支持IRQ策略重新绑定；队列/debug运行/release运行/入口分别30/124/44/32次模型拒绝执行通过，计数有重叠，不是CPU测试次数。
- debug入队/选取上界差48/24 B，SVC两profile16 B；release SysTick/切换48/64 B已包含内联捕获。十个运行支持阶段的条件上界差均<=64 B，包络debug5372->5388、release1800->1816 B；不是逐动态路径差、完整生命周期或最坏峰值证明。
- 无生产/构建改动，无新H/Q/native/F；139功能记录按原范围保留，四构建消费源逐hash核对，不拼新的全量PASS。启动16阶段、六PSP、完整新增预算/余量、实际权限/FP/压力/性能/watchdog故障/1小时及旧host联合FAIL保持未签。
- 当前依据为报告140/资源67/目标测量16及runs/mpu-timing-parents/20261028-v1，只有N01关闭，完整1.2不变，不进入实机校准。

## 145. 当前六基本PSP与启动前沿 2026-10-28

- 四个既有正常/测量ELF各六基本PSP经八正向分析进程重验；五业务任务上界不变，仅release Idle116->144 B，debug Idle376 B。原基本现场/空定时器/格式化/枚举合同和可达无FP/CONTROL写检查保留。
- 测量版133拒绝/3正向模型控制通过，正常版未新跑拒绝；不是H/Q或CPU压力次数。三个适配失败与实际执行版本/原始日志保留，不冒充最后分析器版本全量运行。
- 当前启动前沿正常release/debug1/9、测量2/10函数，新增计时配置枚举；仅前沿，未签16阶段/完整新增64 B或余量。运行根按140保留，后续不重复PSP/运行根。
- 无生产变更、新构建/H/Q/F；四固件消费源核对，140父完整性在文档更新前通过。证据报告141/资源68/目标测量17及runs/mpu-timing-lifecycle/20261028-v1；完整1.2、权限/FP/压力/性能/watchdog故障/1小时和旧host联合FAIL未关闭，仅N01关闭。

## 146. 当前启动生命周期与支持静态测量前置 2026-10-28

- 当前四个正常/测量ELF的启动/首SVC/真实父前缀/窗口及16阶段重新绑定；生命周期正常/测量均release3828/debug7576 B，普通run2768/7156 B、debug可中断5088 B。
- 最终两生命周期进程及测量31+48拒绝模型控制通过；正常版未新跑拒绝。适配/未检出变异失败保留原输入/源码/原始日志，不计作CPU故障或压力次数。
- 汇合141基本PSP、140运行阶段和实际ELF几何，冻结支持包络上界差<=64 B、静态跟踪净增debug4092/release4096 B。只退出原具体模型的静态测量前置，不签精确动态差、完整资源或运行余量。
- 无生产修改、新H/Q/native/硬件；物理时基校准协议与当次安全须先行，性能/权限/FP/压力/watchdog故障/1小时及旧host联合FAIL保持。证据报告142/资源69/目标测量18和runs/mpu-timing-startup/20261028-v1，完整1.2不变，仅N01关闭。

## 147. 有界只读时基核心与镜像准备 2026-10-28

- 测量release/debug各35离线检查通过，含30协议/区间/模拟采集和5实际ELF/变异检查；不是70种CPU用例。实际role8/消费源/符号/DWARF绑定的两最终读计划各152输入通过，普通role7准备明确拒绝。
- 固定17轮/15秒、每轮PC前后区间<=50 ms，精确有理数上下界完整落在980000..1020000 Hz内才允许粗核查通过；该2%只相对PC，不是物理校准、WFI或性能验收。
- 没有Rust H/Q、新固件或设备执行。尚缺当次安全/实际镜像/非停核设备编排、物理时基与硬件拒绝及后续完整性能/资源/压力/watchdog/1小时；旧host联合FAIL保持。
- 入口scripts/test/prepare_timing_calibration.md；实际样本和失败范围见报告143/目标测量19。142封存319输入/409产物验证发生在本批文档变更前，非全祖先或N25签收。完整1.2不变，仅N01关闭。

## 148. 正式时基HIL编排离线范围 2026-10-28

- run_mpu_hil.ps1显式TimingCalibration模式及后端双profile各23项离线检查通过，含真实归档ELF/源/工具文件、正式PS设备访问前拒绝和模拟阶段/进程/socket行为；没有本模式实机结果，不能当作46种CPU用例。
- 当前源/config/端点检查、正式verify烧录、区间外全load Flash比对/恢复、独立复位新epoch及有界观察的顺序已作软件检查。中断读的清理只在原值有据时进行，未知板上状态不得记已恢复；真实清理、非停核访问和时基行为仍待验。
- 产物runs/timing-hil-tests/20261028-102236-611e7e、102431-3aa88e；143父176输入复核发生在本批文档变更前。无新H/Q/native/硬件执行，原35项核心测试未重跑。
- 入口run_mpu_hil.md显式模式，范围见报告144/目标测量20；完整1.2、物理校准/性能/资源/压力/watchdog故障/1小时及旧host联合FAIL未关闭，仅N01关闭。

## 149. HIL启动与终止错误路径 2026-10-28

- 修正前25项中的启动失败/taskkill超时两错误已保留；最终双profile各29项编排离线检查通过，记录直接文件输出、阶段回执、所属父句柄兜底及未知子树停止。
- 注入的活进程/kill与设备步骤均为模拟，不证明OS任意情况下终止成功；process_tree_unknown/parent_live不得被当作已停，且禁止后续设备命令或清理附着。
- 实际结果runs/timing-hil-tests/20261028-103556-3910e1、103715-7190e6，失败103259-158b6e；无新Rust H/Q/native或硬件执行，原核心35项未重跑。
- 详报告145/目标测量20；当次安全确认后的首次实机仍待执行，完整1.2及原校准/性能/资源/压力/watchdog/长稳与旧host联合FAIL未关闭，仅N01关闭。

## 150. 首次时基实机采集边界 2026-10-28

- 当次F411/端点/运动断开授权成立；正式role8 release烧录、145492 B全Flash一致、freeze恢复及新epoch复位已有实际样本，不计串口协议或Fake Bridge通过。
- 原17轮程序成功结果因遗漏主机15.625 ms分辨率撤回接受，原文件不改写；当前QPC100 ns向外区间在index14为52.9187 ms，超过原50 ms而停止，尚无接受频率或完整物理校准。
- 最终核心双profile各41、编排各33离线检查通过；无新Rust H/Q/native构建。实际样本runs/mpu-timing-hil/20261028-150421-a9086c；索引runs/mpu-timing-hil-validation/20261028-150626-c5f31a/summary.json，详报告146/目标测量21。
- observer已退出，板上保留测量固件、结束运行态未另认证。原性能/资源/权限/FP/压力/watchdog故障/1小时与旧host联合FAIL保持，完整1.2未签，仅N01关闭。

## 151. 固定只读延迟诊断与有序事务合并 2026-10-28

- 当前核心双profile各50、编排各36项离线检查通过；含17逻辑span/42词到16底层读的有序地址等价、无空隙/缓存，以及诊断无Flash/reset回退和原采集/owner/错误分支。跨profile重复不计不同CPU用例，无新Rust H/Q/native或生产/ELF变更。
- 实际只读诊断151913-c83f36完成63 RPC/303目标词，传输基线0.3361..0.7642 ms、单CNT1.9045..2.9916 ms、原整轮42.9457..46.6098 ms；只支持优先处理带目标读取路径成本，不签频率或精确驱动内部归因。
- 合并后一次正式实机152514-57d664的烧录/145492 B Flash一致、freeze恢复及新epoch成立，但index0为53.8429 ms超过原50 ms而停止，未重试、无接受频率或物理性能改善证明。采集进程已退出，板上保留相同测量固件，结束运行态未另认证。
- 索引runs/mpu-timing-coalesced/20261028-152712-b54031/summary.json，详报告147/目标测量22-23。完整1.2和所有原未验项/旧host联合FAIL保持，只有N01关闭。

## 152. 显式endpoint-v2粗频率范围 2026-10-28

- 新协议先冻结再实现，旧full-v1/50 ms及失败不改写；当前核心双profile各66、编排各38离线检查通过，设备/进程注入仍模拟，非132/76种CPU用例。无生产/ELF改变、新Rust H/Q/native构建。
- 一次实机154013-775ee5完成正式烧录/145492 B Flash一致、新epoch及17端点/34完整审查。CNT括号最大2.8895 ms、审查最大37.2688 ms、整轮最大76.1376 ms，总窗口8.067242秒；相对PC频率区间约1014981.880..1015505.967 Hz在预定2%内。
- 1445原始词与结构记录、16相邻区间及首末有理数独立重放通过；索引runs/mpu-timing-endpoint-v2-review/20261028-154245-e71cca/summary.json及independent-replay.json，详报告148/目标测量24。observer已退出，板上保留测量固件，结束运行态未另认证。
- 仅该新协议的粗频率接受；full-v1、完整校准/WFI/硬件拒绝/PC准确度、100us/100us/20ms、资源/权限/FP/压力/watchdog故障/1小时及旧host联合FAIL未关闭，完整1.2未签，仅N01关闭。

## 153. 可信时基刺激夹具离线范围 2026-10-28

- 正式timing-probe四release构建与正常/测量双profile共八构建通过；四正常/测量ELF与139逐字节相同。夹具role9/flags5不请求任务隔离，四种刺激均未烧录，当前HIL仍明确拒绝该角色。
- 宿主515执行/501不同名称、身份56项/八实际ELF、配置9项，以及当前双profile核心各66/编排各38项通过；设备/进程注入仍是离线测试，不计硬件次数。未新执行Q或Python80静态审计。
- 结果合同要求576 B原始记录、实际Sleep计数变化及每个样本的tick/TIM2/周期/配置/capture检查；静态WFI指令、纯模型和固件自报成功均不能替代实机证据。当前hardware_access/fixtures_flashed/WFI/hardware_rejection/physical_calibration/performance/complete_goal均false。
- 索引runs/mpu-timing-probe-offline/20261028-163751-9fcab5/summary.json，253输入/785产物哈希，详报告149/目标测量25。148粗频率与原full-v1失败保持；完整1.2、其余原未验项及旧host联合FAIL未关闭，仅N01关闭。

## 154. 专用时基硬件刺激范围 2026-10-28

- 正式TimingProbe当前24项离线和双profile各38项原编排回归通过；四个真实role9 ELF/DWARF、来源、角色边界、看门狗/调试前置、受控初始向量复位及独立结果判定有针对性覆盖。无新Rust H/Q/native构建或生产/ELF变化。
- 受控复位后的四case实机均通过：WFI16窗TIM2差1000/1个非零Sleep差；stopped2 tick/CNT差0；PSC84/CNT差1997且拒绝；sleep-gate16窗CNT差1..2/16睡眠差且拒绝。每case两份稳定记录、逐样本/配置/故障现场、实际向量/调试恢复及全Flash由原始数据独立重放。
- 随后恢复role8五任务测量固件，171248-2f59f3完成145492 B Flash全匹配、新epoch及17端点/34审查；相对PC频率约1014528.658..1014986.987 Hz。observer均已退出，板上仍是测量镜像，结束后运行态未另认证。原始失败与旧WFI范围撤回见报告150，不改判历史样本。
- 索引runs/mpu-timing-fixture-review/20261028-171457-fefa96/summary.json，180输入/2305产物哈希及独立replay。仅接受专用WFI和三个具体拒绝/对照；不接受正常APP睡眠、硬件回绕/复位、PC准确度/完整SI校准、性能/完整资源/权限/FP/压力/watchdog故障/1小时与旧host联合FAIL。完整1.2未签，仅N01关闭。

## 155. 复位边界与自然回绕当前结果 2026-10-28

- 当前离线边界172800-d66a4e为13项、误差预算173555-ff43f6为10项、原编排release172936-9f2956/debug173024-909225各38项通过。无新Rust宿主/QEMU/native构建；生产源码和ELF未改，不把历史结果写成重跑。
- 正式F411 controlled-reset-v1实机173220-8c4ae3通过：两侧配置健康，CNT2750429到107465，普通连续性拒绝跨复位区间。两轮均145492 B Flash全匹配、当前唯一端点及新epoch。
- natural-wrap-v1实机173317-89445c为FAIL：前276次有效，第277次完整读取104.7922 ms超过100 ms，跨度约2771.789秒后按合同停止。尚无TIM2回绕证据，不提高阈值、不重试；不据该观察时效错误判内核故障，也不签正常业务1小时。
- 用户无外部计时；条件误差预算对未知参考尺度/漂移/端点成本拒绝，板载LSE/MCO尚属候选，不把QPC分辨率当准确度。完整物理时基/性能验收仍未签，不新增可追溯计量认证要求。
- 索引runs/mpu-timing-boundary-review/20261028-183257-3c5eb2/summary.json，177输入/886产物，原始词/配置/Flash/失败点及停止独立重放。两observer已退出，板保留role8，最终运行态未另认证。完整1.2、原资源/权限/FP/压力/watchdog故障/长稳与旧host联合FAIL保持，仅N01关闭。

## 156. 正常APP组帧与错误恢复当前范围 2026-10-28

- 显式FramingValidation只接受正常role7，复用正式smoke/flash；默认五命令保留。当前41项组帧离线184902-395ec1及79项镜像/CLI回归184939-c01037通过，无新Rust H/Q/native构建或生产/ELF变化。
- 本轮确认及唯一ST-Link/COM6在线父关系核对后，一次正常F411五命令+八场景通过；smoke目录20261028_185541_ba456c_f411-nucleo，role7 E9969561682D4F09F4A245AD9B4B67C0486620E3510648EA3090A02B0E1CF77D，正式--verify烧录后复位。
- 192/193 B、四片LF、三行合并、空行/CR、既有噪声过滤、解析错误及溢出恢复的12片段、14业务回复、2诊断精确匹配；残行PING无PONG。可靠/诊断通道不假设全局先后。有限观察与主机分片不证明任意迟到或IRQ/chunk边界，不签绝对时延或完整健康。
- 独立字节/接收/顺序/角色/端点/授权/正式flash重放索引runs/mpu-app-framing-review/20261028-185828-9b546b/summary.json，174输入/920产物，详报告152。启动混合残片不认证；所有子进程退出，板保留普通role7，结束运行态未另认证。
- 本批仅补正常组帧/错误恢复F子项；完整K12/五任务实际权限/跨域拒绝、资源/性能/压力/watchdog故障/1小时和完整1.2仍未签。151自然回绕FAIL、未校准尺度与旧host联合FAIL保持，仅N01关闭。

## 174. F411 接收错误记录范围 2026-10-29

- H563/545及4项F411构建PASS；新增5测试含30种错误/RXNE组合、饱和与固定布局。实际ARM每端32 B及字段/初始化检查通过；公开协议/快照不变。
- 原169双Q各19行按184消费输入复核复用未重跑，不覆盖真实BSP新增分支。内核RAM各+64 B已记账，不签完整栈/目标时延或接收修复。
- 固定13词App错误读取布局仅离线准备，正式后端与实机采集未完成。本轮无设备操作，原板/FAIL保持；见报告170/手册1.175。

## 173. UART 空等待路径与当前实机边界 2026-10-29

- 正式UART Q行必须出现一次UART_IRQ_WORK标记，skipped/serviced均大于0，empty_preserved=true；不删除既有截止/回绕/重新等待断言。仅测试配置带计数，原生ELF须确认未链接。
- 本批H558/540、双profile各19行Q、3构建通过；只签有限功能回归和存储，不签目标性能/完整资源。
- 正式F411新debug首次ECHO收到ERR line_drop，首错停止，组帧/健康未执行。保留原始失败、不重发，不把复位前残留health/rxerr14当成当前错误或喂狗。下一步为有界错误/不可服务区间诊断；见报告169/手册1.174。

## 172. 有序 RX 损坏传播范围 2026-10-29

- 当前最终H558执行/540不同名称通过；有序gap/受损DR、接管前标记、错误LF、空/多行/跨批次/溢出与raw兼容有有限证据。纯模型30000步不是调度竞争次数。
- Q instruction模式双profile各5行通过：rx-worker、reference普通/pending、uart、normal-abi；包括错误21无输出改写、前缀与尾部独立读取。不是完整Q矩阵、F411 IRQ或性能验收。
- F411 reference双profile、F411 app/protected-app release及F103C8 app release共5编译通过。新参考150输入，驱动元数据RAM+520 B、RX私有276 B；受影响旧栈预算不直接继承。本轮未烧录/复位或新设备操作，旧debug板态/FAIL保持；接收延迟、完整资源/服务/权限/FP/性能/压力/watchdog/1小时未签，见报告168/手册1.173。

## 171. 参考失败只读诊断范围 2026-10-29

- 正式HIL显式参考只读诊断已覆盖失败身份/来源、固定DWARF范围、模式互拒、传输失败停止、非法头/停核/冻结状态及进程清理；既有离线HIL入口参考分支15项通过，不表示原时基套件重跑或通过。
- 当前唯一端点的实机两次105字观察完成：UART错误14/溢出0/入环16；tag0/len15消息EC m-5367d261ed与line复制一致、缓冲稳定，但不同于原完整ECHO。未见S_HALT或watchdog冻结；无串口/烧录/复位/停核操作。
- 只签诊断捕获，不签具体错误类型、逐字节输入、同一epoch、根因或正常debug运行。板仍普通debug未认证，原准入/横幅及旧FAIL保持；全部服务/权限/FP/资源/性能/压力/watchdog复位/1小时独立，见报告167/手册1.172。

## 170. 参考 release 短测与 debug 停止范围 2026-10-29

- 正式protected-reference release五基本命令、独立复位后的八组帧场景及清洁复位30秒FullHealth通过；健康165/165命令、82完整STAT、7周期/7样本、五角色/四心跳，喂狗进度与零错误/丢弃有原始记录重放。缓存水位仅属该负载，不签最坏情况或余量。
- 普通debug校验下载/复位后，唯一新ECHO准入收到ERR unknown，批次停止、五基本命令和后两阶段未执行。根因未明；无失败后硬件补样，仅离线准备实际ELF固定范围诊断计划，下一步先接正式HIL及设备前拒绝控制。
- 默认通道测试不关闭原显式RequireBootBanner FAIL；release启动行干净也不签坏首行恢复分支。板现普通debug、运行未认证；完整权限/FP/资源/性能/压力/watchdog复位/1小时及旧FAIL仍独立。证据见报告166与runs/mpu-reference-f411-channel/20261029-v1；无新生产构建/内核H/Q，手册1.171，仅N01原契约关闭。

## 169. 首参考 F411 停止与准入范围 2026-10-29

- 当前唯一ST-Link/COM6核验及正式role11 release校验烧录/复位完成；首烟雾在首行14 NUL+boot文本处FAIL，业务写入0，后五阶段未执行。不是MPU/调度故障或正常业务通过；板现为普通参考release，实际喂狗/运行未认证。
- 请求前原样启动隔离/一次性随机ECHO准入的离线协议108、健康77、组帧46、镜像199项通过，四套退出0；关闭后/业务依旧拒绝坏字节，显式RequireBootBanner和截止不放宽。无实机复试，不把默认通道用例当原显式横幅通过。
- 149生产输入/实际ELF及静态账保持；旧FAIL、完整服务/权限/FP/资源余量/压力/测量/性能/故障/watchdog复位/1小时仍未签。证据见报告165及runs/mpu-reference-f411、runs/mpu-reference-startup-admission的20261029-v1批次。

## 168. 正式参考验收工具离线范围 2026-10-29

- 正式smoke/soak显式支持protected-reference/role11，成功回执/实际ELF预检、严格串口、零重试及正式flash边界不变；旧app/role7兼容，错误用途/改名/坏来源仍拒绝。
- 本轮工具镜像199、健康77、组帧46、共享协议104项通过；参考FullHealth为五在场角色/四心跳、无CNC的五TASK完整回复及五样本，旧模式六角色/CNC顺序保持。组帧八场景/192与193字节保留，参考CNC错误精确为ERR unsupported。
- 设备由stub阻止，手写/脚本记录不是固件执行；未新运行内核H/Q、构建或设备操作。原149输入/163静态账、板态及旧FAIL保持；完整参考F、运行余量/覆盖/测量/性能/故障/watchdog/1小时仍未签。详报告164及runs/mpu-reference-tools/20261029-v1。

## 167. 参考静态启动生命周期范围 2026-10-29

- 当前role11双ELF/149输入下，四image有限初始化域、实际启动缺口、Reset/main父链、首SVC和debug屏蔽窗口完成检查；13阶段支持静态MSP生命周期release3636/debug7176 B，未将静态差额作为运行余量接受。
- 79个分析反例拒绝通过，非CPU竞争/实机次数；静态重绑卡退出，下一卡只适配正式参考smoke/soak来源/协议与设备前拒绝，旧app/role7兼容仍须验证。
- 无新生产/构建/Rust H/Q/F，旧FAIL/板态保持；实际水位/压力、测量/性能、完整权限/FP/服务/故障、watchdog/1小时和完整N/K仍未签。详报告163/资源73及runs/mpu-reference-startup/20261029-v1。

## 166. 参考运行期MSP范围 2026-10-29

- 同一实际role11双ELF/149输入，六普通C根及SVC/PendSV/故障/NMI/向量、单IRQ38只读策略完成当前检查；七阶段条件运行期MSP release1800/debug5372 B。103分析反例拒绝，不计CPU/物理中断或完整FP验收。
- 启动单函数同模型21333步收敛，补齐至114调用，初始化回调及其他当前启动前沿仍未闭合；完整启动生命周期/MSP与运行余量未签。下一卡限这些启动缺口，不重做PSP/运行根。
- 无新生产/构建/Rust H/Q/F，全部旧FAIL/板态保持；CNC可选不免除通用内核、正常参考负载或实机要求。详报告162、资源72及runs/mpu-reference-msp/20261029-v1。

## 165. 新参考命令基本PSP范围 2026-10-29

- 实际role11双ELF/149输入未变，review001559重新核对16格式点/14族/36参数、四Display目标及Record接收者；debug reference_handle的+168表由当前Result Err17/字段偏移1、真实调用/相等守卫和ParseError完整0..4五分支绑定，不转移旧地址或费用。
- 命令普通链release884/debug2972 B，含基本保存/对齐的条件PSP960/3048 B；同ELF复用160其余四根，五基本PSP已有当前条件值。运行余量、完整MSP/支持生命周期、性能和实机仍未接受。
- controls001952共32分析拒绝通过：28当前命令来源/参数/类型/默认格式/编译片段，以及4枚举/来源反例；不算CPU/压力执行。初001247旧五formatter目标假设的工具FAIL保留，当前四目标不扩张到任意Arguments。
- 无新生产/构建/Rust H/Q/F，旧FAIL和板态不改；下一卡只补当前MSP运行根/入口/单UART拓扑与启动生命周期，不重复PSP。详报告161、资源71及runs/mpu-reference-command/20261029-v1。

## 164. 参考原生资源的条件范围 2026-10-29

- 报告158实际role11双ELF及149输入未变，复用既有分析器完成每profile20根、ALLOC/LOAD/身份/Reset、14 owner25972 B、四私有ABI与基本现场检查；Flash123156/347756 B、内核静态27864/27996 B，CNC rings仍占1312 B且Sender32 KiB未回收。
- Idle/RX/TX/健康条件基本PSP release为116/428/212/1136 B，debug376/1736/1688/3712 B；十健康生产者/72参数重新绑定当前native，Idle6/健康16拒绝控制通过。原图未知保留，四小于容量的差额不是运行余量接受。
- 初头DIE及四个健康清单/标识适配FAIL均保留，未改生产或放宽容量/参数；命令格式/枚举、完整MSP/支持边界仍未闭合，不能转用旧命令/五任务MSP。证据runs/mpu-reference-resource/20261028-v1，详报告160/资源70。
- 159的H/Q及原生候选只按消费输入/hash复核复用，无新Rust H/Q/native/F，板态/旧FAIL保持；完整资源、参考测量身份、物理性能/峰值/watchdog/长稳和完整N/K未签。

## 163. 四真实任务参考 CPU 功能范围 2026-10-28

- 正式reference-app host时钟Q debug221922-b867a7/release222004-1f2a6c各普通/pending两进程、183输入通过；直接运行完整生产kernel/task、共享启动/参考发布及四真实worker，非复制actor。17步/23可靠回复、192/193边界恢复、双客户端RX RPC、心跳/睡眠/健康/守恒及实际MPU映射均有有限CPU证据。
- host221940-a5784f为544执行/526不同名称、151输入通过；实际正式回执解析144控制通过。原command-worker/protected-startup的0/6共三debug进程兼容回归通过，不称完整Q/调度/多板或压力矩阵。
- 两初始夹具FAIL保留：特权观察器读guard、首切换≤1 tick误假设；修为映射读取和按零新请求/零SVC/初始现场判断pending，未改变生产映射/调度/截止。原样本、源码及最终摘要见报告159及runs/mpu-reference-cpu/20261028-v1。
- 正常F411双构建149输入未变并复核复用，无新实机操作。Q8位优先级、测试设备/额外SVC观察器不签F4114位、物理watchdog/IRQ/输出、资源/性能或长稳；板态、旧FAIL及完整N/K未签保持，下一卡重绑定参考资源/必选覆盖及正常验收工具。

## 162. 四任务参考启动与独立构建范围 2026-10-28

- 新protected-reference/mpu-reference/role11双profile正式构建通过，使用四生产入口、原镜像事务、单应用UART策略与正常健康/watchdog；旧role7 release兼容构建通过。不是新参考CPU或实机运行证据。
- host214505-052d4a为540执行/522不同名称通过；reference_boot套件7执行，包含真实纯规划与记录提交double，不执行物理arena初始化。ReferenceStartup214611-f1a169的10项共享编排/IRQ计划host doubles另列，不混入默认计数。
- 身份214821-6c872d为59检查/两实际ELF通过，含四实际入口/生产启动/SVC及无旧APP/Sender/probe入口的符号检查；5项离线用途/参数拒绝通过。构建身份不是认证、CPU保护或部署批准；旧CNC smoke/默认专用HIL不适用role11。
- 无新Q/F/多板完整矩阵/运行栈或性能；旧失败与板态保持，完整必选N/K仍未签。下一运行证据须来自共享四任务/真实MPU CPU，不以旧五任务成功替代，详报告158。

## 161. 无Sender参考命令与兼容回归 2026-10-28

- host20261028-212907-8582d2为532执行/516不同名称通过；新增七个参考命令测试，旧CNC断言保留。参考STAT无Sender查询、CNC完整词/未知GRBL无副作用拒绝，基础命令、边界、背压及有界批次已有H证据。
- 原五任务command-worker Q host时钟debug213003-55def2/release213119-e4e803各一个进程通过；F411原role7双profile构建通过。没有执行新参考四任务CPU或完整Q/多板矩阵，Q设备不代表物理UART或watchdog；详报告157。
- 新生产泛型/调用图/ELF已变，旧固定栈/来源绑定不得直接当新候选证据；域/容量/guard与内核调度/截止不改。新正式模式/身份和四任务启动尚待实现，无新F411运行/性能/长稳，旧失败保持，N25未关闭。

## 160. 四任务参考数据清单宿主范围 2026-10-28

- 正式host20261028-211413-8b9b10为525执行/509不同名称通过；新增套件8执行，覆盖六个清单测试和两个核心内联测试，不把840种参数分配计成840个独立测试体。
- 四身份动态绑定/精确授权、CNC旧槽未定义、单UART/两RX客户端/健康成员、无效身份、固定通道容量及host类型布局已有H证据。代码仅由host直接编译，正常main、四任务发布、参考命令行为/BSP选择与新正式固件身份尚未实现。
- 无新native/Q/F，不宣称ARM预算、硬件隔离、时延或watchdog通过；旧CNC配置/测试保留。完整必选N/K仍待验收，旧host健康进度及151自然回绕FAIL不自动解除，见报告156与服务契约第8节。

## 159. 修正版完整离线矩阵与范围修订 2026-10-28

- 正式build-20261028-203932-0463e7的34构建完成：30修正版专用release、normal/timing双profile4个。后4个完整ELF与原基线相同，生产调度/MPU/SVC/业务未因本次范围决定变更。
- observation/205435-ef0bc9为13模型/30实际ELF、matrix_complete=true；app-isolation-tests/205445-5b5a6f为2模型/30 ELF/7拒绝；hil-tests/205455-b44184为11项，均离线通过。独立Capstone审查34回执/源/ELF、30入口活动SP与四完整ELF不变，索引见报告155。
- 本轮无新Rust宿主/QEMU/硬件执行。报告154首格UDF仍FAIL，板保留旧专用无watchdog故障镜像；新30格离线通过不等于实际MPU拒绝或10秒停机通过。
- CNC专属协议/作业容量/Fake Bridge/N14为OPTIONAL；必选参考配置必须另行冻结并用生产任务验证，不以简化probe代替。旧host健康进度、自然回绕FAIL及时基准确度限制保持；N25未关闭。

## 158. 正式隔离HIL首格与当前v2范围 2026-10-28

- 正式-AppIsolationProbe仅接受F411 release role10，与所有时基模式互斥；默认/正常smoke/计时继续拒绝。固定读取与串口所属进程按合同联合验收，不以RAM、串口自报或停核代替故障证据。
- 首批run-20261028-202552-085092的command/peer-read为FAIL：端点、正式烧录/137640 B全Flash及独立复位已完成，但实际为前置UDF UsageFault，不是目标跨域MemManage。后29格未执行；serial/observer已退出，未恢复普通APP。
- 首格后已离线修正夹具活动SP读取及创建计数语义，协议v2。当前202942-90c2ff为一个代表镜像；203058-710d14的13模型/30合成变体仅绑定1实际ELF，203108-688cdb的11编排通过，matrix_complete=false，新镜像未烧录。共享38项及原7用途拒绝按未变消费源复用原范围，不充当新CPU执行。
- 板保留旧专用故障固件、watchdog未启用。完整30格重建/新批次、普通APP最终权限、资源/性能/FP/压力/watchdog/1小时、完整1.2及原FAIL保持未签，仅N01关闭；具体证据与限制见报告154。

## 157. 五角色隔离专用固件离线范围 2026-10-28

- 正式34构建通过：30个五角色×六故障release专用role10镜像，以及normal/timing双profile4个重建。后4个完整ELF与原基线相同，普通调度/MPU/SVC/业务执行路径未改；专用入口/禁watchdog差异不能当普通固件已验收。
- 当前宿主517执行/503不同名称、身份54检查/1实际专用ELF，以及30实际ELF描述/DWARF/故障指令、2模型测试和7用途/参数拒绝通过。47 registry项与根锁一致；未新执行Q或Python栈审计。所有CLI拒绝在设备前，设备stub未触发。
- 索引runs/mpu-app-isolation-offline/20261028-193825-fea436/summary.json，259输入/400产物，详报告153/五角色隔离v1。30镜像未烧录，hardware_access/isolation/stable_halt均false；默认HIL、正常smoke及计时入口拒绝新角色。板态仍沿152普通role7结束未认证状态。
- 正式HIL显式支持、软件watchdog前置、当次专用故障确认及至少10秒非停核观察仍待交付。完整K02/K03/K14、普通五任务最终权限、资源/性能/FP/压力/watchdog/1小时、完整1.2及旧host联合FAIL未签；151时基FAIL保留，仅N01关闭。
