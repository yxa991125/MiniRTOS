# SVC 返回尾段观测

范围：冻结 N22 的原端点外开销核查。固件、生产内核、内存布局、优先级与原 100 us / 100 us / 20 ms 门槛保持不变。

## 当前结果

正式 `-SvcTailObservation` 已取得首个完整真实F411配对：冷HeartbeatOwn返回尾段219活动周期；从原End CYCCNT见证至BX前为232周期。原始记录重放及普通APP恢复通过，见本文末节。此前MSP与Handler CONTROL两次采集器错误及其失败记录保留，不能将本次单路径结果外推为完整性能验收。

原始失败：`runs/mpu-svc-tail-hil/20261110-183912-c101bf/`。独占清理成功，随后普通 43E Release 的正式烧录、123624 B 全 Flash 对照和新启动五命令通过；恢复样本为 `runs/smoke/20261110_184010_ed1f81_f411-nucleo/`。原失败及当时源码快照原样保留。

## 栈范围纠正

| 依据 | 实际值 |
|---|---|
| 当前 6DA ELF `_stack_end` | `0x2001E000` |
| 当前 6DA ELF `_stack_start` / 复位初始 MSP | `0x20020000` |
| 实际首站点 | PC=`0x080189B6`，xPSR=`0x6100000B`，MSP=`0x2001FFD4` |
| 原采集器错误假设 | MSP=`0x20010000..0x20012000` |
| 当前链接分区 | kernel RAM 64 KiB，USER 56 KiB，顶部 MSP 8 KiB |

`memory/f411-protected.x` 明确按 RAM、USER、MSP 排列。先前仅依据容量推定地址顺序，造成确定的采集器错误；真实 MSP 已满足“距实际栈顶44 B”的关系。该拒绝不是内核栈越界证据。其余完整寄存器、窗口与返回配对尚未取得，不能由本条日志补造。

现将校验范围改为实际链接符号，准备阶段必须从 ELF 唯一绑定 `_stack_end/_stack_start`；Tcl 与 Python 使用同一边界。PSP 限于 USER 区而不能落入 MSP，不把此包络检查称为完整 TCB/域证明。补充旧错误范围和错误复位栈拒绝控制，并在后续现场拒绝消息中保留实际寄存器值。

## 事务与边界

- 原 End 最后墙钟读之后 `0x080189B6` 与 BX 执行之前 `0x08018A1A`，不移动原计时端点。
- 完整 Flash 核对后，单次 reset halt 及两个独占 FPB；每站点只等待一次1000 ms。
- 写前持久化 token journal。只写本事务调试 MMIO 和已知 DFSR 粘滞位，不写任务/内核 RAM、计数器、IRQ 或 MPU。
- 固定范围读出寄存器、窗口和606字 SvcBank；首个冷 SVC 单次更新、R6/R12 原时间戳、EXC_RETURN 及44 B撤销必须匹配。
- 采集同时核对 SVC/IRQ 实际优先级与暂停期间两次 DWT 不增长；保留可能 IRQ 及调试恢复周期。
- 原进程确已终止且 token/所有权一致后，才可外部清理。任何失败不重试测量；恢复成功不改判原失败。

停核期间 TIM2 继续运行，污染该轮聚合墙钟统计。此诊断只取活动周期差；不含 BX、硬件退栈或入口前缀，也不外推 WCET 或正常负载性能。物理参考总误差与旧性能 FAIL 继续单列。

## 离线检查与后续

修正后现场检查器15项、事务14项、正式HIL编排13项分别验证布局/配对、13个写点副作用前后26次失败控制、无接口原生Jim及恢复/未知进程拒绝。准确批次见 `runs/mpu-svc-tail-transaction/20261110-v1/closeout.json`；合成540周期不是实测。

共享 HIL 42项与参考采集/恢复19项通过；这两个未消费新尾段模块的套件按实际输入复核保留，不重做原完整 H/Q、八格实机或一小时长稳。所有中间失败及当时输入均保留。

下一批在修正后的 ELF 绑定与离线检查基础上，另建正式实机批次，取得首个完整返回配对。取得数据后再核算尾部、入口前缀及原时基误差；不据单个诊断样本关闭 N22 或整个 MPU 目标。

## 后继实机与Handler CONTROL

后继 `runs/mpu-svc-tail-hil/20261110-185245-9bca5e/` 在相同首站点取得完整12寄存器回执：MSP=`0x2001FFD4`、PSP=`0x20019F08`、LR=`0xFFFFFFFD`、xPSR=`0x6100000B`、CONTROL=`1`，三种掩码均为0。MSP范围已符合修正后的链接边界，但原采集器还错误要求实时CONTROL为3，导致本批拒绝；原失败及当时输入保留，本轮不重试。

[ST PM0214 Rev10，表11，第25-26页](https://www.st.com/resource/zh/programming_manual/dm00046982-stm32-cortex-m4-mcus-and-mpus-programming-manual-stmicroelectronics.pdf)规定Handler模式下SPSEL读为0；nPRIV描述Thread权限，不表示Handler本身非特权。当前基本帧的实时CONTROL应为1，线程返回选择由EXC_RETURN确定。实际6DA的PendSV在MRS CONTROL之后执行ORR #2，正是将实时值规范为保存的Thread上下文；内核此处已有正确处理，不需要修改。

采集器现明确要求Handler CONTROL=1，仍要求真实SVC模式、基本Thread/PSP返回和零掩码；不放宽为同时接纳1和3。离线正例改为真实Handler语义，显式拒绝旧值3、特权值0和FPCA置位等错误组合。拒绝消息补充已读窗口、优先级、首个非零bank字及计数器状态，避免只给笼统错误而需要逐项补采。

独立原始回执复核位于 `runs/mpu-svc-tail-followup/20261110-v1/native-review.json`：真实寄存器前缀的12项条件符合修正规则，PendSV指令与官方原件已归档；没有合成第二端现场。现有窗口/owner/record、IRQ/DWT/故障和恢复条件另按既有来源复核，见同批 `remaining-conditions.json`，不追加验收条件。

本批独占清理、全部Flash及普通新epoch五命令恢复通过，恢复样本为 `runs/smoke/20261110_185341_3e59e9_f411-nucleo/`。未取得原始Window、SvcBank、第二站点或DWT配对，仍无尾段周期；普通APP继续运行。最终离线检查与当前输入复用情况见本批 `closeout.json`，下一批才运行纠正Handler语义后的采集器。

最终当前现场15项 `190136-bd1747`、事务14项 `190152-d5a1fa`、编排13项 `190331-2d83ef`通过；共享42项与参考恢复19项只按未变实际消费输入复用，不累计中间套件。审查器首次使用普通Thumb解码而未选择MCLASS，未取得规范化指令证明即拒绝；原源与拒绝说明保留，改用M-profile解码后才核对实际MRS/ORR序列，该主机审查失败不算内核或CPU失败。

## 首个完整真实配对

新独立正式HIL为 `runs/mpu-svc-tail-hil/20261110-191538-64f939/`。前置185个测试输入与15/14/13/42/19回执再次逐项核对，均未变化，故不重跑这些离线套件；不重建固件或运行QEMU、故障矩阵和小时负载。

| 现场项 | 首站点 | BX执行前 |
|---|---|---|
| PC | `0x080189B6` | `0x08018A1A` |
| MSP | `0x2001FFD4` | `0x20020000` |
| PSP | `0x20019F08` | 相同 |
| Handler CONTROL | 1 | 1 |
| 两次暂停DWT读值 | 125002 / 125002 | 125221 / 125221 |
| CFSR/HFSR/DFSR | 0 / 0 / 2 | 相同 |
| SVC/SysTick/PendSV/IRQ6/IRQ38优先级 | 16 / 240 / 240 / 32 / 0 | 相同 |

两次暂停DWT均稳定、计数器启用且无NOCYCCNT，原PRIMASK/BASEPRI/FAULTMASK为0；只冻结本次狗调试位0x1800，TIM2未冻结。返回时44 B软件帧准确撤销，LR为原基本Thread/PSP返回值FFFFFFFD，owner6释放，SvcBank恰增加一次HeartbeatOwn（操作23、Returned）。原样本墙钟差30 tick、CPU差2553周期、名义上界31 us；没有将停核后的聚合墙钟统计拿来验性能。

原End CYCCNT寄存器见证为124989，至首断点相差13周期；首断点至BX前相差219周期，合计232周期。该同一样本从Start CYCCNT见证至BX前为2785活动周期。以上均为本次原始计数器差值，不包含入口前缀、BX执行或硬件退栈，不作IRQ或调试恢复成本扣减，也不是绝对微秒或WCET。

完整原始回执、两套Flash转录及普通恢复经 `runs/mpu-svc-tail-native/20261110-v1/replay.py` 独立重放一致；8份损坏副本的一致性拒绝通过，不计新CPU。普通43E的123624 B全Flash及新epoch五命令 `191633_c9abd0`通过，调试清理及全部自有进程终止；原6DA完整131828 B也相同。

本次仅覆盖首个冷HeartbeatOwn，不将219周期转用于旧LogSubmit/QueueSend近100 us样本。[DS10314 Rev8表39及脚注](https://www.st.com/resource/en/datasheet/stm32f411re.pdf)的出厂25摄氏度精度条目还限定非焊接器件，其它温区条目为特征测试；不直接拿名义±1%充当本板总尺度/漂移误差。既有条件预算及旧性能FAIL保持，不新增外部认证要求。

下一步针对原近门槛的LogSubmit/QueueSend进行实际成本归属，再决定最小优化；不继续重复冷HeartbeatOwn来增加样本数。完整调用边界成本、有效物理换算及原三项门槛仍按冻结合同收尾。
