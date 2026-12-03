# N18 上下文与首次浮点使用验收

## 结论

2026-11-10，按冻结手册 N18、2.11 节及 K05/K06 汇总当前证据，**N18 单项验收通过**。支持范围仍是静态 FPU 授权、完整零初始 FP 银行和 eager stacking，不宣称支持 lazy stacking、通用受保护任务删除/恢复或任意可信回调。

本批未修改生产代码、正式测试入口、两份冻结 Goal、权限/布局、调度、计时端点或阈值。新增五次正式专用固件构建，新增 QEMU CPU/实机执行均为零；不把本项签收当作完整资源准入、物理性能或整个 MPU Goal 完成。

## 当前来源与旧实机复用

先核对十五个实际样本：两份混合 FP/Idle 和八份 IRQ 的全部 169 项原生来源仍匹配；另五份 Release 镜像有三项夹具来源变化，未直接转签。通过正式 `build_board.ps1 -Mode context-probe` 各重建一次，再逐一比较原观察所用 ELF。

| Release 专用用例 | 当前完整 ELF SHA 前缀 | 与原实机映像的比较 |
|---|---|---|
| pendsv-legal | `70955687B61CB69F` | 全部 Flash 加载字节、分配/权限、CFI、完整上下文观察绑定相同 |
| pendsv-outside-stack | `F9C1B6702798C40E` | 同上，独立逐镜像检查 |
| fp-denied | `6ACB959DEF1C1A10` | 同上，独立逐镜像检查 |
| fp-revoked | `C5238ADF4B9EDECE` | 同上，独立逐镜像检查 |
| irq-policy | `2760FE732AE3A30D` | 同上，独立逐镜像检查 |

五个完整 ELF 都与旧文件不同，不改写旧哈希或旧结果。复用依据是实际运行字节和绑定相同，而非文件名、提交号或仅共享内核源码。十五份原始串口、三次非停核寄存器/私有状态快照、Flash 文本均重新解码核对；十份资源观察还重解码完整双份栈块，八份 IRQ 的独立 Idle 静态补充保持原始记录不改。

十五份既有物理样本的稳定观察均超过十秒。五个新增构建均已退出、无自动重试或未知进程树；本批没有设备枚举、串口、烧录、复位、停核或一小时实验。

## 逐条依据

| 冻结要求 | 当前直接证据与边界 |
|---|---|
| 基本/扩展帧、0/4 B 填充 | 当前双 profile QEMU 四种真实 IRQ 帧；F411 双 profile 共八份 IRQ 样本，真实 IRQ6 抢占生产 SysTick，每项至少 64 轮，原现场和来源拒绝断言均保留 |
| R4-R11、CONTROL、EXC_RETURN、S0-S31/FPSCR | IRQ actor 的完整指定整数/FP 模式，以及混合可信任务的裸保存/恢复；可信任务 CONTROL 2→6、FD→ED，受保护 FP/基本任务分别保持 CONTROL7/3，未用 ABI 函数返回冒充异步切换 |
| 首任务/后续任务首次可见 FP 状态 | 启动可信汇编先写非零全 FP 银行；任务在任何 Rust 前序之前以裸汇编捕获全部 S0-S31/FPSCR，两个受保护 FP 角色初值均为零。后续角色在首次捕获前经历真实可信 IRQ 的低 FP/FPSCR 扰动，返回后仍保持私有初值 |
| 基本任务、FP 任务、可信任务与 Idle 交替 | 两份当前混合 FP/Idle F411 样本：三个受保护 actor、一个可信混合任务及 Idle；可信裸保存/恢复各64次，受保护最少95轮，Idle实际推进。IRQ双profile样本另覆盖两个受保护actor及Idle |
| 静态默认拒绝与换域撤权 | 当前 QEMU 双 profile 的 fp-denied/fp-revoked；对应真实 F411 UsageFault/NOCP、精确故障PC、CPACR与基本帧记录，分别覆盖未授权首任务及已授权任务之后的撤权，不把可信 IRQ 的特权 FP 访问误作任务授权 |
| 坏 SP/返回值、帧尾、错位与权限 | 完整宿主的检查式 Bounds/权限/初始化正反例；真实 QEMU 参数注入明确标注，不冒充真实坏栈。真实 PendSV 基本帧合法恢复及登记栈外保存区拒绝在 Q/F 均有证据，非法软件保存前缀未改变，未伪造 CFSR |
| 启动重用与 Handler 来源 | 原生 IRQ 中任务侧调用/重复启动准备拒绝；受保护线程实际 SVC0拒绝后仍可合法 SVC1 阻塞恢复。F411 irq-policy保留18次准备拒绝和2次提交复核；Q另覆盖完整启动、pending及回滚矩阵 |
| eager 策略、输出排除和资源报告 | 实际 FPCCR 检查 ASPEN/LSPEN/LSPACT；初始帧、保存/恢复、SVC输出保护和故障读取均有当前H/Q依据。两份混合及八份IRQ的精确ELF条件PSP/MSP/Idle报告与原始水位完成关联，不把下界当最坏峰值或已接受余量 |

当前完整回归复用上一轮：宿主656项/既有栈审计80项；真实 MPU QEMU Debug/Release各42组、174次。相关输入逐项重新核对，未为新用例删掉旧断言。可信调度/同步及多板兼容仍沿用已签收的 N20/N23，不把专用上下文夹具冒充普通 APP。

## 版本与保留项

所有静态证明依赖均按精确字节复核。旧 FP/Idle 使用的资源读取器为 `61504A36...`，当前为 `F9366C0A...`；原版本仍完整存在，并且 `script/scan/decode` 三个完整函数 AST 相同。历史依赖指向保留的原文件，当前重放另记当前版本，不忽略哈希、不假称旧实验使用了新读取器。

保留三处本批离线拒绝：库存选择器最初误以为计划只有一份 build_meta；快照脚本把参考故障夹具的168输入误套为上下文夹具输入数（实际169）；首轮汇总未登记上述历史读取器的保留位置。均未导致新 CPU/设备动作。后续分别以实际 ELF/profile 唯一选择、正式当前清单及精确历史文件绑定处理；首次脚本和拒绝记录不改写。

最终审查24,665项输入/证据一致；169项当前原生来源和追加前的根文档版本另存。旧越界保存、FPCA回归、Idle进度/链路失败及性能FAIL保留。其他 N 条目、正常配置完整资源/运行余量、物理时基/性能和最终候选签收仍须独立完成。

## 证据

- [固定范围](../../runs/mpu-n18-acceptance/20261110-v1/PLAN.md)；[十五镜像来源适用性](../../runs/mpu-n18-acceptance/20261110-v1/source-applicability.json)
- [五次正式构建及逐镜像比较](../../runs/mpu-n18-acceptance/20261110-v1/build-result.json)；[历史读取器绑定](../../runs/mpu-n18-acceptance/20261110-v1/historical-reader-binding.json)
- [原条款与逐样本审查](../../runs/mpu-n18-acceptance/20261110-v1/acceptance.json)；[封存](../../runs/mpu-n18-acceptance/20261110-v1/closeout.json)
- [混合FP/Idle原始F411](../../runs/mpu-native-idle-hil/20261109-v3/closeout.json)；[八项IRQ原始F411](../../runs/mpu-native-irq-hil/20261109-v1/closeout.json)；[精确IRQ Idle依据](../../runs/mpu-native-irq-idle/20261109-v2/closeout.json)
