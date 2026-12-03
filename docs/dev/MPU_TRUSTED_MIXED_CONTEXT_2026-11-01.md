# 可信与受保护任务混合现场

日期：2026-11-01。结论：冻结N18/K06中独立可信线程参与混合切换的子范围已有当前QEMU双配置及F411实机证据，补足[上一轮现场复核](MPU_CURRENT_CONTEXT_2026-11-01.md)列出的第一项缺口。没有新增ContextCase、产品模式或普通APP任务，不修改冻结目标、生产Rust、arena/MSP或性能门槛。

## 实现与断言

仅扩展既有`fp-context`：原三受保护actor（两个FP、一个基本帧）和Idle保留，再显式创建priority1的Trusted线程pid4。其212 B证据对象及2048 B栈属于既有64 KiB内核分区，不借用保护域；它不是第五个已隔离APP角色。

共享`mixed.rs`/`mixed.S`用于原QEMU和F411夹具。可信裸入口先记录CONTROL2，装入独立R4-R11、S0-S31/FPSCR模式，在裸循环中等待真实PendSV。夹具包装器校验其固定栈内的完整保存帧，并调用真正的生产切换函数；返回后在任何Rust调用前捕获寄存器，再经原可信sleep路径阻塞两tick。原生产调度、SVC、MPU及PendSV汇编未改。

必须同时满足64轮、64次裸PC范围保存和恢复，不能用函数ABI保存代替调度。记录首次基本返回`0xfffffffd`，首次使用FP后CONTROL6/扩展返回`0xffffffed`；逐值检查全部8个通用和33个浮点/FPSCR字。原受保护首次FP全零、私有模式、基本actor、可信IRQ噪声和Idle推进仍为必需断言。

Trusted初始FP内容不承诺私有或全零；该保证仍针对受保护任务。原1000-tick夹具截止、eager策略、保护域guard和预算不变。

## 验证结果

| 层次 | 当前结果 |
| --- | --- |
| 构建与绑定 | 原八类ContextCase双配置16份ARM固件；实际DWARF、向量、全bank指令、raw PC范围和直线真实切换调用绑定通过 |
| 离线观察器 | 新Mixed6项及原FP9/策略5/IRQ6共26项通过；独立检查82次bank变更、24次控制/进度变更及8次实际ELF变更拒绝 |
| 完整真实MPU QEMU | Debug/Release各42组、171独立CPU通过，207项消费输入匹配；包含最终夹具的64次保存/恢复，不只继承初版局部PASS |
| F411混合样本 | tick768，可信64轮/64裸保存/64裸恢复，另有64普通保存/63普通恢复；三受保护actor至少127轮，零意外故障，原私有bank及CONTROL符合断言 |
| 实机稳定观察 | 精确串口及三次非停核RAM一致；混合样本保守稳定跨度10.8830892 PC秒，不作目标微秒或绝对时基证明 |
| 兼容子矩阵 | 原八格中7次当前F411新执行，`irq-policy`完整Flash/观察绑定相同，复用已验证原始样本；不把复用计新执行 |

当前混合Release ELF：`587A99DCB5710A99E87C3FD513896F8BFE391DF2A0FC637B85F39CB1A1206492`；Debug：`56D4DB5DC0F866582C61974B4C5B81C4BB7CD2C275931FA50EF2CD818963CE1E`。原三保护域描述保留，新增对象由固定ELF地址及实际212/2048 B符号/DWARF约束，不接受调用者自报地址。

混合观察协议单独为`f411-fp-context-mixed-v2`、串口显式`trusted=1`；其他七变体保留原协议。源/链接变化使其中六格的实际Flash或绑定变化，按冻结规则补验；不是已修复的tuple/list误判。复用记录区分当前候选ELF与实际旧观察ELF，并保留完整字节/绑定等价证明。

证据：[F411混合原始样本](../../runs/mpu-context-hil/20261101-210637-6644eb/result.json)、[当前Debug完整QEMU](../../runs/qemu-mpu/20261101-203709-de0b47/result.json)、[当前Release完整QEMU](../../runs/qemu-mpu/20261101-204628-bab717/result.json)。子用例/构建/原始回放索引保存于`runs/mpu-trusted-mixed/20261101-v1/`。

## 资源与剩余边界

专用混合夹具内核静态量为Release31676 B、Debug31884 B，均在原64 KiB内；不能据此计算普通APP的开销变化。F411两遍稳定读区内，可信栈前442字保持原涂色，历史使用观察280/2048 B；这只是已执行路径的水位下界，不是完整最坏峰值或余量接受。8 KiB MSP未扩容。

本项不关闭整个N18：恶意SP/EXC_RETURN/帧尾及来源证据的当前适用性、2.11扩展现场资源边界仍需逐条对应。其他N不得被凭空新增为其先决签收条件；也不能由本64轮样本外推全部lazy、IRQ拓扑或形式化证明。冻结Idle性能FAIL和100 us /100 us /20 ms保持。

普通Reference APP的156项构建输入未变，完整宿主192项消费输入也未变，原646次只复用不重跑。新夹具不参与普通固件，不改变四个生产任务权限、业务状态、消息或健康/watchdog行为。

## 失败保留与收尾

首个原生离线绑定曾因编译器把唯一动态切换调用复制到互斥分支而被“单一静态调用点”检查拒绝；随后将条件观察提取为noinline小函数，使包装器保留一个直线真实调用。另一次Capstone访问摘要遗漏FP列表，改用结构化寄存器操作数检查完整32寄存器，没有削减断言。两次均未操作设备，旧源码/错误及初版双QEMU PASS按其历史范围保留；最终完整QEMU另行执行。

沿用独立F411授权，正式入口逐次核对ST-Link/COM6父关系。全部必需实机格通过后恢复普通CFFDF5D4，[新启动五命令](../../runs/smoke/20261101_211033_db1ac8_f411-nucleo/summary.json)、完整123460 B Flash及[无复位暖运行五命令](../../runs/smoke/20261101_211052_abcd3a_f411-nucleo/summary.json)通过，所属进程终态退出、串口释放。未执行额外整片擦除或修改Option Bytes。

入口说明见[混合现场检查](../../scripts/test/run_context_mixed_tests.md)，原始/来源/工具封存复核：

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -B runs/mpu-trusted-mixed/20261101-v1/finish.py --verify
```
