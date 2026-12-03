# Thumb 调用栈审查 v1

日期：2026-10-24。身份：**开发侧证据提取器，不是完整栈预算验收器。** 不执行固件、模拟 CPU 权限、连接探针或改写 ELF。完整资源保证仍取[资源预算](MPU_RESOURCE_BUDGET_v1.md)与[待办手册](MPU_IMPLEMENTATION_TODO.md)。

## 1. 入口与依赖

实现：[stack_audit.py](../../scripts/lib/stack_audit.py)。ELF 由 [pyelftools](https://pypi.org/project/pyelftools/) 读取，Thumb 指令与寄存器访问由 [Capstone](https://pypi.org/project/capstone/) 解码，不另写字节解码器。当前验证环境为 Windows x64 / Python 3.12.4；依赖锁定 Capstone 5.0.9、pyelftools 0.33，并在[依赖文件](../../scripts/lib/stack_audit_requirements.txt)固定 Windows wheel SHA-256。版本不符或缺失直接失败，不自动降级。

首次准备独立环境，不安装到全局 Python，也不覆盖已有环境/安装报告：

```powershell
$envPath = Join-Path 'runs/tooling' ('stack-audit-' + (Get-Date -Format yyyyMMdd-HHmmss))
python -m venv $envPath
$python = Join-Path $envPath 'Scripts/python.exe'
& $python -m pip install --only-binary=:all: --require-hashes -r scripts/lib/stack_audit_requirements.txt --report (Join-Path $envPath 'install.json')
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_host_tests.ps1 -StackAuditPython $python
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode mpu-layout -StackAuditPython $python
```

debug 使用相同正式入口和 `-Profile debug`。该参数只允许 mpu-layout；不传时保留原有链接审计，stack_evidence 为 null，不声称已做调用栈分析。使用时只在链接后读取不可变 ELF，不改变编译器、优化等级、机器指令或默认 APP 身份；仍不可烧录。

## 2. 数据与计算口径

输入要求 little-endian ELF32 ARM、完整符号表和代码段范围。函数按实际入口地址去重，别名不重复计费；不猜测零尺寸汇编函数的末端。ELF内容加载只从已分配只读节取得常量，不把任意可写RAM、驱动状态或任务数据中的函数指针当作静态常量。显式初始化的局部栈字可以按下述受限复制证明携带事实，不等于允许读取可写ELF节猜常量。

每函数从入口遍历可达指令，维护SP相对入口偏移、少量寄存器常量/栈仿射值/无符号区间，以及显式初始化局部字的必然同值关系；处理push/pop、VFP保存宽度、常见SP调整、frame pointer、单字SP立即数写回和只读literal load。未证明的栈加载仍未知；未支持的写回形式仍拒绝。直接调用、可解析间接调用和跨函数尾跳形成调用边，每边保留调用点仍活跃的调用者字节。

普通调用链按 `max(本函数局部峰值, 调用点活跃字节 + 被调链上界)` 计算，不把最大单函数当整链，也不在已还原 SP 的尾跳上叠加旧帧。此数字仅适用于已解析普通软件路径及所列 ABI 假设，不包含 CPU 异常帧、异步 IRQ 或其他栈银行。

保守拒绝规则：

- 未解析调用/内部入口、无依据的跳转表、指令截断、SP 动态写入、栈合流不一致/增长、非零 SP 返回和处理步数耗尽均记录具体 PC 与原因，不视为零。
- IT从真实前缀连同最多四条body指令交给Capstone解码，保留条件及是否更新标志；不能将body的窄算术孤立解码后当成相同语义。按NZCV可能集合逐条区分执行/跳过，并在合流中分开保留标志/比较来源；每条指令重新检查当前条件，允许显式更新标志后改变后续条件。未知标志效果退回全部16种组合，而不是沿用旧比较。
- CMP只近似得到无符号小于/相等/大于对应的可能标志集合，不声称已精确求出所有N/V或建立通用算术求解器。寄存器改变会使比较关系失效，但不自动改变真实未被写入的NZCV。新增状态分区仍受原步数上限约束，耗尽继续未知。
- IT中的提前控制转移、嵌套/截断和从普通分支进入已识别body均留缺口；控制转移仅允许最后一槽。BKPT即使条件不成立也按架构事件记录。规则核对[ST PM0214的3.9.7节](https://www.st.com/resource/en/programming_manual/pm0214-stm32-cortexm4-mcus-and-mpus-programming-manual-stmicroelectronics.pdf)，不是完整CPU或异常返回模型。
- 调用递归/环不赋有限上界；函数别名共用一个节点，函数内已知平衡循环与不断压栈的循环分开处理。
- SVC/BKPT/UDF 单列架构事件；MSP/PSP/CONTROL 等架构写入不按普通 C 函数认证。PendSV尺寸已补，不因此消除跨栈缺口。
- 对带直接 DW_AT_noreturn、low_pc 和匹配 ELF 名字的具体函数定义，记录CU/DIE出处，仅剪除调用后的正常落空路径；调用边及被调函数全部栈开销仍计入。没有元数据、只有声明或不能匹配时不猜测。该属性的语义依据 [DWARF 标准决议](https://dwarfstd.org/issues/140331.1.html)，不是运行终止/完整预算证明。
- 支持 ADDW/SUBW 的立即数栈运算。无符号CMP立即数及Bcc的HI/HS/LO/LS/EQ/NE分支可收窄寄存器区间；比较值、标志或调用使依据失效时清除，不能把有符号比较当成无符号上限。MOV、UXTB/UXTH和不回绕的常量加减可传播区间，合流取凸包；回绕或未知来源退回未知。
- 整数区间在同一位置增长超过八次后，将继续扩大的端点放宽到0/u32::MAX并记录；这扩大而非缩小可能路径，不给循环次数或WCET保证。SP合流和压栈增长循环仍拒绝，不能使用整数放宽把增长栈算成有限值。
- 局部字模型仅接受当前函数已分配帧内、完整对齐4 B、地址已知且无写回/索引的单字STR/LDR。寄存器MOV及显式STR/LDR建立必然同值关系；CMP分支可将范围传播到仍同值的寄存器/栈槽。合流取关系交集；每条前驱都初始化但值未知时保留“已初始化未知”，不偷换成0，也不让失效关系复活内存事实。
- 覆盖写按字节范围使整个已知字失效，部分/未对齐写不拼造新字；数据有效地址先按32位回绕规范化，跨表示边界或不支持的帧偏移丢弃事实，不能因Python仿射整数未回绕而漏掉重叠。未知指针/索引、未支持的原子/向量/隐式存储保守丢弃全部栈事实。寄存器改写断开其旧同值关系，SP释放后重新分配不复用旧事实；普通调用和SVC/BKPT清除栈事实，即使源寄存器为callee-saved也不保留槽位借用。
- 最多保留64条局部字事实，分析容量到达时丢弃事实并记录，不扩大OS内存预算或暗算未知成本。当前不证明异步外部写入、逃逸栈缓冲区或DMA不会修改这些字；普通链值受“无未建模异步写”的前提限制。完整PSP/MSP与IRQ合成仍须另验。帧范围/对齐依据见[Arm AAPCS32第6.2.1节](https://github.com/ARM-software/abi-aa/blob/main/aapcs32/aapcs32.rst)，不是对运行期ABI遵从性的完整证明。
- 仅解析PC基址的TBB/TBH：索引区间必须已知且少于等于4096项，所有表项必须在当前函数内的只读ELF数据映射区，每个目标须在本函数Thumb映射区。按PC+4（不做字对齐）、一/二字节表项及二倍偏移逐项展开，任一项未知则整个分派留缺口，不从表长度猜索引合法性。多个状态到同一表取索引凸包，同一调用点/目标取最大活跃调用者字节，不能由最后一条路径覆盖成本。规则核对[ST PM0214的3.4.2/3.9.8节](https://www.st.com/resource/en/programming_manual/pm0214-stm32-cortexm4-mcus-and-mpus-programming-manual-stmicroelectronics.pdf)和[GNU ARM映射符号说明](https://sourceware.org/binutils/docs/as/ARM-Mapping-Symbols.html)。间接目标集、栈槽值别名、其他控制流和汇编跨栈仍需独立依据。

## 3. 产物和状态

正式构建新增 roots/labels JSON、`layout.stack-audit.json` 及 stdout/stderr；布局报告记录该文件哈希、20 个入口结果和依赖版本。根入口为五 worker、共享注册、实际 BSP、内核初始化/两种准备/启动、protected_startup::initialize/run、Reset/SVC/SysTick/USART1/2/故障及 PendSV；完整中断策略准备入口与旧通用入口分别保留，不混用成本。新run编排真实普通保护流程，但守卫未开放；链接审计Reset仍走halt，不能冒充实际普通Reset/main的完整上界。

关键字段：

| 字段 | 含义与禁止外推 |
|---|---|
| status=evidence_extracted | 提取过程完成，不是栈预算 PASS |
| observed_local_peak_bytes | 分析已遍历路径的局部观测；不一定覆盖全部路径，更不是实机采样 |
| local_upper_bytes | 仅当本函数无提取缺口时给出，受当前模型及普通 ABI 假设限制；不是证明证书 |
| ordinary_call_chain_upper_bytes | 已解析普通路径的条件上界；未解析或有环返回 null，不填0 |
| reachable_gap_sites / exceptions | 该入口已发现可达图中的缺口/架构事件，不代表未知分支已完整展开 |
| jump_tables / range_constraints / range_widenings | 逐表的索引/原始单元地址/偏移/目标、CMP与分支PC及前后区间、整数放宽位置；供复核，不是完整证明证书 |
| it_blocks / predicate_edges | IT前缀和body的实际字节、条件/标志写属性及执行/跳过的NZCV集合；不包括CPU异常现场的ITSTATE恢复证明 |
| memory_events / range_constraints.equal_locations | 逐PC的寄存器复制、局部字存储/重载、覆盖/调用/生命周期/容量失效，以及比较可传播的同值位置；不表示对全部可写内存建模 |
| full_call_chain_verified / interrupt_nesting_verified / complete_budget_verified | 当前始终 false；不得因局部值存在而改为 true |

输出使用独占创建，不覆盖已有证据。宿主测试通过正式入口执行；GNU ARM汇编及GCC C/DWARF fixture仅编译/链接，不执行，命令和工具版本保存。Rust与Python计数分开。当前78个用例保留原68项局部字/范围/失效/地址回绕等正反例，新增前缀已知调用成本/驻留、未知prelude、坏边界/IT拒绝、异常阻断、8个现场描述字段及长度拒绝、条件合成/排序无关/未知传播/超预算/溢出与无元数据不造候选。通过回归不等于形式化证明。

## 4. 当前结果与下一步

报告35保留初版17入口均未知的历史样本。当前汇编补齐PendSV/SVCall_Handler尺寸，八入口边界及全部已分配节逐字节核对未改指令；具体结果见[报告36](MPU_NATIVE_VALIDATION.md#36-汇编边界与-noreturn-调用链-2026-10-24)。release有RX普通软件链368 B、kernel::init72 B和链接审计Reset80 B，debug仅链接审计Reset160 B；这些均不是完整PSP/MSP。Reset只进入本审计的halt路径，不能作为正常APP启动预算。PendSV的缺尺寸已解决，跨栈等缺口仍使它无完整普通链结果。

继续核对真实prologue中的未建模SP、尚未覆盖的noreturn/控制流、跳转表范围和间接目标，保留未知而不扩大假定；再补实际异常/IRQ/FP嵌套、正常main及运行水位/F411。不要把局部函数可分析比例当完成率，也不能用368 B加一个固定异常帧就宣布RX最终预算通过。输入/模型改变后重新提取并回归，不改阈值或运行代码迎合分析器。

报告37记录前一版工具输入：release/debug解析12/1处跳转表，无局部缺口函数210/3200；普通软件条件值新增release BSP::take 264 B，其余有限入口不变。当时TX release剩一处IT条件块相关性缺口，debug RX剩ErrorCode::from_raw的一处未解表分派；间接格式化/回调、系统寄存器与完整异常成本仍未闭合。固件ELF与报告36对应profile完全相同，该批不改运行代码；所有完整预算验证位仍为false。

报告38记录IT相关性使release TX普通软件链取得128 B条件值，函数局部72 B；当时debug RX仍因栈槽重载值缺少同值依据而未知。报告39记录受限同值路径取得ErrorCode::from_raw索引0..19依据，debug RX/TX普通软件条件值1740/1588 B；release原值不变。当批局部无缺口函数215/3219、表15/22，固件相同。报告40补下节首入口前缀及条件合成，layout ELF因新增描述而变化，不沿用整ELF未变声明。全部完整预算标记仍false，报告35-39保留历史结果。

## 5. 首入口前缀与条件候选

普通图仍将`enter<T>`从RAM读出的worker指针记录为未知；不解析任意可写指针，也不按五个符号的顺序猜业务绑定。前缀是另一个分析实例，在一个已分析、非IT、无条件且目标未知的BLX寄存器调用前停止，记录回调时SP驻留。直接调用、指令中间/未遍历地址及IT内边界拒绝；边界前其他未知/递归/栈缺口保持unknown，已知子调用和终止路径仍计入。原函数的调用、缺口和普通链结果不改。

链接描述`CORTEXOS_CONTEXT_LAYOUT`是32 B/8个u32：magic0x43584652、版本1、基本软件40/硬件32、扩展软件104/硬件104、最大对齐4及保留0。基本/扩展值来自生产Layout，扩展软件与用户缓冲保护前缀104 B常量编译期一致检查；Python和PowerShell分别校验全部字段，旧域描述仍v2/336 B。

新增`first_entry_prefixes`记录前缀链、回调PC/寄存器/驻留、已知调用与缺口；`context_layout`记录独立描述，`conditional_psp_candidates`记录五任务条件合成。仅当有五个保留入口、目标worker普通链有界、全部前缀/驻留已知且无前缀架构事件、静态权限为0时，取全部前缀上界与`worker+最大驻留`的最大值，再加基本40+32 B及最大4 B对齐；初始72 B也作下限，但不再重复加一次。

`within_conditional_envelope`只表示在所列假设下未超过冻结可用栈；超预算保留负余量并标`exceeds_frozen_stack`，缺条件则unknown。所有`header_binding_verified/runtime_peak_verified/complete_budget_verified`均false。头仍绑定正确worker/state、真实入口覆盖、普通ABI及无未建模异步局部写是条件，不是本工具的新证明；没有合成FP任务或MSP/Handler嵌套。全局assumptions中的普通链不含异常帧，候选另加所声明的基本现场，两者不可混读。

当前两profile前缀/驻留为8/8 B与148/32 B，RX/TX条件预留release452/212 B、debug1848/1696 B；debug条件余量168/320 B仍不是最终接受余量。其他worker/实际头绑定、完整PSP/MSP、普通main、实际异常/来源/设备/故障及F411仍未闭合。证据见[报告40](MPU_NATIVE_VALIDATION.md#40-首入口前缀与条件-psp-预算-2026-10-24)，不能据此取消APP守卫。

## 6. 静态入口根

五个固定业务镜像改用`enter_static<T>`后，自动图新增独立`static_first_entries`，记录真实入口地址、调用、缺口及完整普通链条件值，不再假造五个旧`enter<T>`未知回调前缀。正式布局报告要求恰好五个静态入口或五个旧前缀；缺失、混合和错误现场描述仍拒绝。原五任务`conditional_psp_candidates`仅适用于旧动态前缀算法，静态模式下保持unknown，不能据其null判断新固定入口未保留。

静态根的`binding_verified/full_entry_verified`及全局完整预算位仍false，单靠符号名称不证明任务绑定或CPU现场。额外具体审查用本次ELF的类型化DWARF与实际BL核对五个worker身份，再独立递推全部普通路径；有缺口/未知调用/递归即保留null，不按任务顺序配对或只计最大局部帧。新增两个Python用例覆盖完整父子驻留与“静态名称不能消除未知调用”，现共80项；回归不是形式化证明。

当前具体普通根只有RX/TX闭合，三任务及Idle仍未知。数值、原报告集成失败和重新执行的正式证据见[报告61](MPU_NATIVE_VALIDATION.md#61-静态任务入口与普通psp子链-2026-10-25)。没有把基本/扩展候选或短测水位提升为最终PSP，未改自动原图的验证位。

## 7. 具体业务枚举覆盖

报告62对未变ELF的15个具体函数/18业务表以外置合同补充有效类型域，不修改通用分析器或其自动原图。复用同一普通SP/IT/调用遍历，逐项核对真实DIE/表映射/原调用保留；优化ControlOp分五输入，显式验证op5不到末表，不把未知相邻字节当合法项。默认Response niche通过实际bool成员定位，不假定Rust布局。

这些合同限定在冻结源/ELF、有效Rust值和普通ABI条件，不证明任意RAM内容均合法，也不提供CPU异常/嵌套界。补全调用后继续遍历新暴露的两张错误枚举表，不以最初可达图的缺口数作为终点。原自动验证位仍false，完整worker还受格式化间接调用阻断。

另取得debug构造器和实际Record虚表的局部绑定事实，但尚未闭合所有Arguments/接收者；release内联无独立构造符号，不能用debug候选替代。86项开发控制与宿主Python80测试分开，不作为新CPU执行或通用分析器新增覆盖。具体结果与限制见[资源28](MPU_RESOURCE_BUDGET_v1.md#28-业务枚举分派与格式化绑定基础)。
