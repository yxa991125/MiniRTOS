# F411 板载独立时钟参考

## 结论

本批推进冻结N22已有的时基误差核查，不新增计量认证、外部仪器采购或参考时钟功能要求。原100 us/100 us/20 ms、端点、负载、普通固件与两份Goal均未改；没有设备连接、烧录、复位或CPU运行。

官方BOM补足了此前缺少的X1选型依据。后续已取得本板内部参考的有效实机捕获并恢复普通APP，见末节；**完整参考误差、端点量化及跨样本漂移尚未接受**，不能据此签收当前微秒指标。无需用户继续追查无法从丝印解码的器件信息。

## 原厂资料与实装信息

- 用户实物信息：MB1136 rev C，背面子版标签空白，X1标记 `8.0000CECIGL`。这支持标称8 MHz线索，不等于C03/C04或完整料号/误差确认。
- 从[ST产品页](https://www.st.com/en/evaluation-tools/nucleo-f411re.html)直接取得[官方BOM ZIP](https://www.st.com/resource/en/bill_of_materials/mb1136_bom.zip)，通过ZIP/XML结构解析F411两个实际工作簿，未从其他板型或第三方相近料号移植参数。
- C03/C04两份BOM的第63行均指定X1：HongKongCrystal `9SL8000012AFXHF0-SJ28`，描述为8 MHz、12 pF、20 ppm，状态Fitted；第64行X2为Abracon `ABS25-32.768KHZ-6-T`、Fitted；第65行X3为Not Fitted。
- 两份BOM是**原厂设计/装配规格**，不是本板实装认证；20 ppm描述不能自动当成包含负载、温漂、老化和MCO路径的总误差。没有找到该完整SJ28后缀的原厂独立规格，不使用其他BG02/RE02后缀或经销商相近器件补空缺。
- [C04原理图](https://www.st.com/resource/en/schematic_pack/mb1136-default-c04_schematic.pdf)第4张把X1连接到ST-Link MCU；[UM1724](https://www.st.com/resource/en/user_manual/um1724-stm32-nucleo64-boards-mb1136-stmicroelectronics.pdf)第7.9.1节说明ST-Link可向目标提供固定8 MHz MCO。焊桥外观不单独证明输出存在或精度。

原始PDF/ZIP、下载时间和哈希保存在 `runs/mpu-board-clock-reference/20261110-v1/`。本次重新取得的UM、DS、C04三个PDF均与10月28日已归档版本逐字节相同，明确记为重复资料，不算三份新验证结果；旧文件未改写。新信息是F411两份BOM的实际X1行及板上印字。

## 现有候选边界

普通BSP使用 `RccConfig::hsi()`，由HSI驱动PLL；当前计时配置只支持名义84 MHz、AHB不分频、TIMPRE0和实际APB推导的TIM2。不能把X1存在当成当前计数器已使用外部晶体。

`f411_timing.rs` 的运行检查保存并逐项比较RCC CR、PLLCFGR、CFGR、DCKCFGR。采集中临时启用HSE或改变RTCPRE会改变被核对的状态，不能忽略这些位、修改旧快照或拼接两个时钟epoch。任何参考初始化必须在新的测量窗口之前，并完整记录；原候选旧结果不转签。

## 最小捕获路径与待核条件

[RM0383第6.2.11节](https://www.st.com/resource/en/reference_manual/rm0383-stm32f411xce-advanced-armbased-32bit-mcus-stmicroelectronics.pdf)给出HSE_RTC到TIM11 CH1的内部捕获路径，无需新增外部连线。参考输入来自ST-Link MCO，计数器必须来自独立的HSI根；若二者都来自HSE，频率比再稳定也不能用于校验HSI。

手册示例明确以HSI作为系统时钟；当前应用是HSI派生PLL。因此不能只凭示例就宣布当前PLL配置下的精密测量已经成立。后续专用采集须核对实际时钟树/计数比例、复用端口、输入同步和捕获行为；不因此直接改普通应用为16 MHz或HSE主时钟。

有界采集设计只需一个新样本，复用已有正式timing-probe入口与恢复流程，不重跑旧WFI/停止/预分频/睡眠门控四格：

1. 独立专用配置，不改变普通43E/6DA；先核对HSI根、TIM11未被占用、原调试状态及软件watchdog选项。
2. 在采集前初始化HSE bypass及内部参考分频；不写HSITRIM、SYSCLK/PLL源或IRQ优先级，不重置备份域、不选择新的RTC日历源，不要求用户改焊桥。内部路径的实际可用性必须由捕获证明。
3. 候选参数为RTCPRE31、输入捕获每8边沿、16份CCR，记录原始配置、SR/CCR、计数边界及截止。未知路由、不就绪、超时、CC1OF或配置变化都停止，不退回HSI自比或主机计时。
4. 16位回绕必须有独立的单间隔上界；不能只取模后得到较小正数。输入同步/端点误差要有来源，不能默认0或从假数据反推。
5. 成功只建立当次频率比和适用误差范围；完整误差未知仍不提升SI/性能标志。按原正式流程恢复普通APP并核对，不能拿专用可信夹具冒充四任务隔离或长期性能。

资料批次结束时正式硬件模式尚未扩展，`hardware_entry_ready=false`；以上是当时的采集方案，不是新增首版功能或当时已执行的实验。后续实现和实机结果分节记录。

## 条件算术检查

局部 `review.py` 复用既有 `timing_error_budget`，用精确有理数处理频率区间。8项控制通过：16位回绕、停计数/长度、过捕获/缺事件、原生整数类型/宽度、独立间隔界、端点量化缺失及参考误差未知拒绝。

若相邻捕获间隔受独立上界约束，15间隔总计为C，参考分频31、捕获分频8，则计数器与HSE频率比的条件范围为 `(C-e)/(15*31*8)..(C+e)/(15*31*8)`。e必须另有硬件依据；转到TIM2还须实际证明两个timer kernel clock比例。

保留的合成例使用每间隔2604 tick、e=2及假设总参考误差20 ppm；这三个值均非实测，20 ppm亦不是本板总误差结论。输出为条件区间而非单点；不将8项检查称为8次CPU/QEMU/校准通过，不重复原660项宿主或已完成实机。

证据入口：`runs/mpu-board-clock-reference/20261110-v1/closeout.json`。新源码/固件/时钟改动为0。N22及整个MPU目标仍未关闭；X1资料与SVC端点外成本是两个独立问题，找到更好的参考不自动消除尾部成本或旧性能FAIL。

## 采集组件实现

后续离线批次 `runs/mpu-reference-capture-component/20261110-v1/` 在可信 timing-probe 夹具新增独立 `reference_contract.rs` 与 `reference_capture.rs`；上节“源码改动为0”仅指前一资料批次。本批不改生产内核/BSP、共享构建身份、原四个 case、冻结文档或验收端点。

- 入口消费未占用的 TIM11，要求特权 MSP Thread、零掩码、SysTick 与 NVIC 中断未启用、运行中的 DWT/TIM2、原 HSE/RTC 分频与 TIM11 未被占用。只允许既有 HSI PLL 84 MHz、未分频 APB2、TIMPRE0 和 TIM2 PSC83；不写 HSI trim、SYSCLK/PLL 源、备份域、引脚、IRQ 或 DMA。
- 有界启用 HSE bypass/RTCPRE31，TIM11 CH1 内部重映射及每8边沿捕获；记录16份原始 SR/CCR、轮询数及 DWT/TIM2 读边界。采集区间不清除过捕获标志，CC1OF、缺失/重复事件、异常配置或超时均拒绝。
- 整个 TIM11 运行窗口限制为60000个 DWT周期，小于同源未分频16位计数器的65536周期；结合已知起始 CNT 和单调捕获，排除多次回绕歧义。该限制是采集有效性预算，不是修改100 us/100 us/20 ms性能门槛，也不预设测得频率必须等于8 MHz。
- TIM2 起止读数分别被 DWT 两侧包围，按现有 CPU/84 比例核对完整区间，另查各 CCR 读取括号；不能仅凭 CEN=1接受停计数器。样本结果只给计数比，不自行填入未知的参考误差或输入同步误差。
- 正常和采集失败均尝试恢复本次取得的字段并逐项核对完整 RCC 快照；外来字段变化则拒绝接管，恢复失败优先于可疑成功。寄存器恢复仍待实际专用固件验证，纯契约测试不覆盖硬件事务。

组件没有被原四个用例调用。正式 WFI 构建仅用作 ARM 类型检查及无链接影响核对，不是新增参考测量固件或 CPU/实机采集结果。新的显式 case 身份、结果包/失败记录、独立读出检查器、资源预算和正式 HIL 准入/恢复尚未接通，`hardware_entry_ready=false`；未就绪前不执行板卡采集。后续还须保证捕获窗口无调试停核，不能把暂停的 DWT 当连续时间上界。

本批最终宿主样本 `runs/host-tests/20261110-155105-c18311/` 为17项通过；ARM构建 `runs/build/20261110_155425_d04621_f411-nucleo_release_timing-probe/` 通过，全部8032 B文件支撑的PT_LOAD与原WFI相同，组件函数未链接。三个当前普通/计时候选各156源及原ELF/map一致；审查结果与前后源码快照归本批目录，不重复已完成的H/Q/F或改变旧FAIL。

## 专用身份与结果包

后继批次 `runs/mpu-reference-capture-fixture/20261110-v1/` 接通正式构建的 `-Mode timing-probe -TimingCase reference-capture`，身份为可信 role9/variant5/flags5。原1-4身份和刺激不变；新分支直接运行采集组件，尚未取得CPU或实机样本，不应烧录。

独立符号 `CORTEXOS_REFERENCE_CAPTURE_RESULT` 为768 B，使用 `clock-reference-v1`，不冒充旧576 B协议。64个头字记录阶段、主错误/恢复错误、实际捕获数量、三份RCC快照、TIM11配置、DWT/TIM2窗口、起始计数、频率比、上下文及初始化错误；余128字为16份原始捕获。失败保留已读样本和终止阶段；状态最后发布，恢复失败不能发布成功，也不虚构额外主错误。

当前28项Rust宿主检查为17项采集契约、7项包编码、4项身份，样本 `runs/host-tests/20261110-161738-e1d89b/`；独立Python检查器通过16项控制，样本 `runs/timing-reference-tests/20261110-161800-bae267/`，实际解码Rust生成的合成二进制并拒绝伪造比例、越界/过捕获、错误时钟/恢复/上下文、重复事件及旧固件身份。它们不是28/16次CPU实验。旧TimingProbe在离线准入阶段仍拒绝新变体，不能借旧HIL路径运行。

三个共享输入发生了明确变化：`build_board.ps1`增加用例选择，PowerShell/Rust身份层接纳variant5。因此旧156项清单并非全部匹配当前源。分别正式重建后，普通Debug、普通Release、计时Release的**完整ELF字节仍各自等于原B50/43E/6DA**；新156源回执与旧回执的差异仅上述三文件，具体映射见本批 `review.json` 的 `ordinary_build_aliases`。旧回执、失败与封存不改写；后续严格来源检查须显式消费新回执和等价性记录，不把旧清单说成当前，也不无条件转签其他工具版本。

WFI对照正式重建，原正文和8032 B加载字节/几何均未变。新参考构建为 `runs/build/20261110_161747_027d71_f411-nucleo_release_timing-probe/`；前一参考构建、两份27项中间宿主结果、初次16项解码控制及修正前编码源码保留，不累计为最终检查数。未重跑QEMU、八格或一小时长稳。

结果包批次结束时，正式HIL专用准入、固定范围双读、无停核采集、失败清理、专用资源及普通APP恢复尚未接通，`hardware_entry_ready=false`；后续补验见下节。原100 us/100 us/20 ms门槛、端点及冻结Goal保持。

## 内部参考首轮实机

`runs/mpu-reference-capture-hil/20261110-v1/` 补全专用入口和资源准入。现有提取器对精确0C1B参考ELF给出Reset/main普通链2432 B、故障处理器8 B且无可达缺口；按无SysTick/NVIC IRQ的专用配置，加两层最大108 B硬件帧及处理器驻留，共2664 B，顶部8 KiB无其他RAM对象，余5528 B。不是正常RTOS完整资源或动态峰值验收。

当前专用HIL离线19项、原四用例24项、共享后端42项及独立解码16项通过；五份noinit Jim进程仅验证解释器拒绝分支，不连接设备。28项Rust按未变实际输入复用。另三份旧用例仅正式重建，没有重复实机、故障矩阵、QEMU或一小时长稳。

正式 `-TimingProbe -TimingReferenceCapture -TimingRestoreBuildMeta` 首轮 `runs/mpu-timing-fixtures/20261110-165514-b530e1/` 成功：

- 唯一ST-Link/VCP、软件狗选项、未占用FPB/DWT/freeze和实际复位向量核对；参考13444 B全部加载字节相同。采集窗口无停核/写计数器/重试。
- 两次稳定的192字原始发布及30字运行状态，16捕获、15间隔合计39632 tick/3720个参考周期，间隔2641至2643 tick，完整窗口40067周期。主错误/恢复错误均0，RCC安装前后相同，HSI PLL源未改变。
- 频率比为4954/465，约10.653763，比标称10.5高约1.4644%。**只在参考恰为8 MHz的条件下**可换算CPU约85.2301 MHz、TIM2约1.014644 MHz；这两个数不是已接受的绝对频率或误差界。
- 普通43E正式恢复，123624 B全部加载字节核对；独立新复位epoch的启动横幅和五命令通过（`runs/smoke/20261110_165550_7263e7_f411-nucleo/`）。所有自有进程终止，最后普通43E运行；LED/PWM回复不作物理输出验收。

本轮实际证明内部参考路径及正常采集/恢复可用；失败清理仅有离线拒绝/所有权控制，没有新增实机故障注入。原始两份记录和两次完整Flash转录已独立重放，结果见本批 `physical-replay.json`。仍不把一次独立诊断配置的比例转签历史6DA性能样本：参考总误差、量化界和环境/漂移适用性未接受，旧性能FAIL及N22/整体未关闭。
