# CortexOS 原生 MPU 验证报告

日期：2026-10-23。工作区参照提交 `af69b2bba1dd4aeed5a267cccc6c299ca7c24993`，未提交；精确源码与固件 SHA-256 以每个样本的 JSON 为准，不能仅凭提交号复现未提交改动。

本报告按时间追加，第1-7节是10月23日初始快照，编译守卫等历史描述不作为当前入口状态。最新增量见第161节；正常运行、测量配置的离线检查与实际采集分别记账，完整计划尚未验收。

## 2026-11-01 N02 单项验收补充

当前四任务参考配置的N02私有布局与初始化已按冻结2.3、9.3、9.6逐条关闭，记录见[N02单项验收](N02_ACCEPTANCE_RECORD_2026-11-01.md)。当前ARM布局/零值合法性、H646、真实MPU Q双profile完整回归与有向矩阵、普通F八入口/guard挑战、K02八格及当前K01启动对照分别有证据；本轮只新执行启动对照，不重复累计其他批次测试。

本项关闭不代表整个候选或完整MPU首版通过，不关闭资源余量、性能、Debug背压、长稳及其他N项。冻结TODO/架构原文不改，以下历史快照及其当时未关闭结论保持原样。

## 1. 结论与范围

**原生保护基础与专用受保护执行闭环已有 QEMU 和 F411 实机通过样本；用户批准的完整 MPU/五任务 APP 迁移计划尚未完成。**

初始样本验证的是实际 MPU、生产 SVC/PendSV/调度/故障路径与两个专用非特权任务，不是用软件判定模拟内存隔离；第 9 节新增五域布局的模拟样本，不改写旧实机范围。默认 APP、Bench 仍为可信配置。未完成的保护 APP 配置保持编译拒绝，未以共享全局内存或扩大映射替代迁移。

## 2. 环境

- Windows PowerShell；Rust `1.92.0`；Arm GCC `14.3 rel1`；目标 `thumbv7em-none-eabihf`。
- WSL `Ubuntu-24.04`，QEMU `8.2.2`，机器 `netduinoplus2`。逻辑 tick 不是实机时间性能基准。
- 用户确认的 NUCLEO-F411RE；串口 `COM6` / 115200；ST-Link `0483:374b:02290191523200213638414B`，探针版本日志为 `(2, 31)`；probe-rs `0.30.0`。
- 烧录前用户确认运动设备断开。基础 MPU 用例只连接 Nucleo USB，未连接运动设备、未运行 CNC，也不需要 Fake Bridge。

## 3. 模拟与宿主矩阵

| 检查 | 结果 | 样本目录（相对仓库根） |
|---|---|---|
| MPU debug 七组 | 7 PASS | `runs/qemu-mpu/20261023-170023-e86ddd/` |
| MPU release 七组 | 7 PASS | `runs/qemu-mpu/20261023-170517-a1e518/` |
| 宿主保护模型 + 原有协议/缓冲区 | 16 PASS | `runs/host-tests/20261023-164147-cc54e3/` |
| 兼容调度 debug 契约 | 13 确定性 + 1 真实闭环 PASS | `runs/qemu-scheduler/20261023-164202-contract-07a6be/` |
| 兼容调度 release 契约 | 13 确定性 + 1 真实闭环 PASS | `runs/qemu-scheduler/20261023-164740-contract-a00f8c/` |
| 五板 release APP + F411 release Bench | 6 PASS，2 SKIP | `runs/regression/20261023_165516/` |
| 单独启用未完成的保护 APP | 预期编译拒绝 | `runs/mpu-config-rejection/20261023-164808/` |

多板范围为 F411、F407 C63A、F303、F103C8、F103RCT6；两个 SKIP 是 F103 debug 与实体 smoke，并非隔离测试通过。未重新执行正常 APP smoke、Bench 性能采样或长稳。

宿主直接使用生产区域/权限模型和架构编码器，覆盖大小编码、属性位、非对齐、完整缓冲区、溢出、guard、非法域权限、五域预算/互斥以及截止 tick 回绕。它不是 ARM 上下文或全部等待竞争的宿主模拟。

## 4. F411 实机矩阵

汇总：`runs/mpu-hil-suite/20261023-170807/result.json`。下面各目录均在 `runs/mpu-hil/` 下，保留构建元数据、源码哈希、ELF/固件哈希、烧录/校验命令、串口原文和结果。底层烧录日志另见相应 `runs/flash/`。

| 用例 | 预期与实测 | 实机样本 |
|---|---|---|
| core | `MPU_PROBE_RESULT 0`，无故障 | `20261023-171051-core-4d3a19/` |
| kernel | pid 1，MemManage，CFSR `0x82`，MMFAR `0x20000000` | `20261023-170813-kernel-c4a531/` |
| cross-domain | pid 1，CFSR `0x82`，MMFAR `0x20018000` | `20261023-170841-cross-domain-ceb59b/` |
| peripheral | pid 1，CFSR `0x82`，MMFAR `0x40000000` | `20261023-170909-peripheral-b6ea94/` |
| guard | pid 1，CFSR `0x82`，MMFAR `0x20016000` | `20261023-170937-guard-22951c/` |
| execute | pid 1，IACCVIOL `0x1`，无有效 MMFAR | `20261023-171005-execute-189e61/` |
| stale-region | 切到 pid 2 后访问旧域失败，CFSR `0x82`，MMFAR `0x20010000` | `20261023-171033-stale-region-d438bb/` |

所有故障用例均为异常号 4，记录完整域描述、有效地址和可取得的 PC；每个用例验证后观察至少 10 秒，没有重复启动或重复结果。该观察只证明专用固件的有限窗口稳定停机，不是永久无复位证明。

`core` 实际执行：

- 启动前拒绝未初始化 MPU 的保护请求、非法优先级、短栈、栈/域不匹配、重复 arena 及可信栈与保护 arena 重叠。
- 两个线程确认 `CONTROL.nPRIV`，各自在私有栈运行；合法有界复制成功，内核地址、超长长度、无权限操作和未知操作被拒绝。
- 运行中的 `svc 0` 被拒绝，没有重置 MSP 或提权。
- 轮询、到期超时、两次独立授权、重复消费拒绝及阻塞恢复。
- 基本帧进入与浮点扩展现场切换；检查 S0、S16、FPSCR 的指定模式跨任务恢复。不是所有浮点寄存器/所有 lazy 模式的穷举。

## 5. 故障样本与连接修正

以下原始失败记录保留，不改写为成功：

- `runs/mpu-hil/20261023-165323-core-a9c3d8/`、`runs/flash/20261023_165324_f411-nucleo/`：连接阶段 `JtagNoDeviceConnected`，未开始擦写。
- `runs/mpu-hardware/20261023-164609/`：100/1000/4000 kHz、预先复位等连接诊断。日志显示旧 ST-Link 在 MassStorage 初始模式时拒绝调频/复位命令；不预设速率、不预先复位的只读连接成功读取 ARM DP 与 ST ROM 表。因此不能把初次错误当成 CN2 或 MCU 已损坏的证据。
- `runs/mpu-hil/20261023-170625-kernel-f0ed8b/`、`runs/mpu-hil-suite/20261023-170613/`：固件已输出预期内核访问故障，但验收脚本写入 PowerShell 只读 `$PID` 变量失败，故不作为 PASS；改为 `$expectedPid` 后重新执行得到独立样本。
- `runs/host-mpu/20261023-164037/`：测试本身通过，但手工收集哈希时使用不存在的 ringbuf 路径；该目录不作为完整验收证据，正式宿主入口样本另列于上表。

正式烧录入口新增 `-Speed 0`，省略预先调频，原有默认 100 kHz 保留。未升级探针固件、未更换芯片、未整片擦除或解除读保护。连接与脚本问题的修正不计为产品 MPU 缺陷修复。

## 6. 最终板上状态

故障矩阵后重新烧录并验证 `core`。板上是专用验收固件，输出成功结果后停止，不运行五任务 APP，也不启用看门狗。

最终固件：`runs/build/20261023_170439_9052cc_f411-nucleo_release_mpu-probe/CortexOS.elf`。

SHA-256：`3E9F231F2FFD5FDC939750558F89DD3F77F759C3FC13AC4AD5B85B827581BF48`。

## 7. 未关闭验收

以下缺口已拆分为 [剩余任务与验收手册](MPU_IMPLEMENTATION_TODO.md) 的 N01-N25；手册中的验收目标尚不是本报告的新通过结果。

- 五任务私有数据布局、Sender `CORE/JOB` 所有权和有界 RPC；RX 完整复制命令，取消跨域命令池索引。
- 静态同步/消息/设备句柄与细分授权；显式轮询/有限/无限 API；截止边缘竞争、tick 回绕实际交错、取消与生命周期。
- UART/控制/健康/日志服务、真实 APP 测试 I/O、Fake Bridge 原容量工作流及日志压力。
- 正常保护 APP 的健康检查、看门狗、串口和专用故障实机验收；当前专用固件不能替代它们。
- 非法/损坏异常现场、栈保存错误、更多浮点模式与故障诊断失败路径的扩展测试。

具体代码与架构约束见 [原生 MPU 基线](MPU_NATIVE_ARCHITECTURE.md)。保证限定于已验证的 CPU 内存权限与受控服务原型边界，不包含 DMA、可信内核/驱动的完整正确性、设备安全停机或形式化证明。

## 8. 静态服务授权推进 2026-10-23

本节是后续代码的新增样本，不改写前文七组实机历史记录。N01 交付 [服务契约 v1](MPU_SERVICE_CONTRACT_v1.md)，N04 推进静态策略及多信号 gate；五任务 APP 和其他服务仍未完成。

| 检查 | 新样本 | 结果与范围 |
|---|---|---|
| N01 源码盘点 | `runs/mpu-contract/20261023-180601/` | 14 个决策、20 组调用契约、120 个外部命名调用点映射及 23 个源文件/契约快照；不是完整调用图或运行正确性证明 |
| 宿主 | `runs/host-tests/20261023-180338-df5c59/` | 28 PASS：原 16 项、10 项策略模型、2 项命令容量/LOAD 契约 |
| MPU QEMU debug | `runs/qemu-mpu/20261023-175314-2b661c/` | 原七组通过，core 内新增安装/伪造/方向/多对象授权检查 |
| MPU QEMU release | `runs/qemu-mpu/20261023-175844-557275/` | 同样七组通过 |
| 调度 release | `runs/qemu-scheduler/20261023-180122-contract-e4436d/` | 13 确定性 + 1 真实切换闭环通过，契约差异 0 |
| 多板兼容构建 | `runs/regression/20261023_180359/` | 五板 release APP + F411 release Bench，6 PASS、0 FAIL、2 SKIP |
| F411 专用固件构建 | `runs/build/20261023_181316_2dd1ea_f411-nucleo_release_mpu-probe/` | release 编译及独立快照，不代表本轮实机运行 |

新增宿主测试覆盖句柄版本/类型/槽号、每一位的伪造、权限方向及对象隔离、无效主体、重复定义/容量边界、失败不部分授权、重复 grant、22 种操作的权限不混淆、静态策略预算。容量测试确认完整 192 字节命令可解析、193 字节拒绝后恢复，F411 的 120/128/8192 基线及较长带注释 LOAD 原文保持。

新增 QEMU core 检查拒绝无效主体策略且不影响后续安装、重复安装、非特权重新安装、错误版本/类型/槽和无权限 SignalGive/SignalWait。三个信号对象的令牌独立；向非当前等待对象 give 不会误完成该等待；拒绝超范围有限时长不会吞掉已有令牌。原浮点与等待恢复检查保留。

当前寄存器原型对信号使用 `r1=handle, r2=timeout_ticks`，不是所有系统调用都已定版的 N05 ABI。模型中其他对象/操作的类型检查通过，不等于相应设备或消息服务已实现。N07/N08 的完整完成记录、回绕竞争仍未关闭。

本轮未烧录、未运行新策略的 F411 验收；此前实机镜像哈希不能作为本轮授权实现的实机证据。N04 保持未关闭，整体目标保持进行中。

## 9. 五域类型化启动镜像推进 2026-10-23

N02/N03 本轮推进了真实业务数据类型的布局和生产启动路径，不是正常 APP 的所有权迁移完成。`cnc_state.rs` 提取原 Sender 数据类型、JobStore 与在途记账算法供旧可信实现和域内状态共用；`app_state.rs` 描述其余四域状态。专用入口通过 `BootImage` 原地初始化，不在 MSP 先构造 8940 B Sender 对象；全部描述预检通过后才修改 arena、TCB 和就绪队列。对象/授权安装仍是独立事务。

| 检查 | 样本目录 | 结果与范围 |
|---|---|---|
| 宿主默认矩阵 | `runs/host-tests/20261023-184242-08f3b7/` | 35 PASS；新增 7 项布局/初始化/容量/预检与 Sender 存储记账测试，直接使用生产纯逻辑 |
| MPU QEMU debug | `runs/qemu-mpu/20261023-184745-bd329d/` | 七组 PASS；core 中五个类型化非特权入口均实际执行，验证初始化、私有写入和切换后保留 |
| MPU QEMU release | `runs/qemu-mpu/20261023-184839-526dde/` | 同样七组 PASS，原信号/权限/浮点/越权断言保留 |
| 调度 release | `runs/qemu-scheduler/20261023-185014-contract-041b8d/` | 13 确定性 + 1 真实闭环 PASS，contract_gaps=0 |
| 五板 APP / F411 Bench release | `runs/regression/20261023_184956/` | 6 PASS、0 FAIL、2 SKIP；SKIP 为 F103 debug 与实体 smoke，均不算通过 |
| F411 专用 release 构建 | `runs/build/20261023_185134_e8ff7e_f411-nucleo_release_mpu-probe/` | ELF、源码哈希与本次链接 map；仅编译，未烧录 |
| F411 专用 debug 构建 | `runs/build/20261023_185249_402367_f411-nucleo_debug_mpu-probe/` | 同样保留 ELF/map/哈希；编译通过不证明产品启动 MSP 峰值或实机运行 |
| 静态尺寸及失败帧复核 | `runs/mpu-layout-audit/20261023-185259/` | 保存 release section 大小、当前 debug core 反汇编、旧失败启动帧及输入 ELF/map 哈希；不是完整 MSP 运行预算 |

ARM 目标记录如下；状态大小不含每域 8 B 初始化头，数据容量包含该头及对齐。宿主为 64 位尺寸，不能替代下表 32 位目标值。

| 域 | 状态大小 | 非栈容量 | 实际可用栈（已扣 guard） |
|---|---|---|---|
| Sender | 8940 B | 24576 B | 8160 B |
| 命令 | 708 B | 4096 B | 4064 B |
| 健康 | 520 B | 4096 B | 4064 B |
| RX | 212 B | 2048 B | 2016 B |
| TX | 516 B | 2048 B | 2016 B |

当前 release 专用固件 `.data=2104 B`、`.bss=5860 B`，合计内核静态段 7964 B；USER/MSP 是另外保留的区域，不在这两个段数字内。完整消息/设备服务尚未实现，其存储不能据此视为已经纳入预算。map 是静态链接证据，不是任务栈/MSP 高水位或嵌套异常峰值证明。

新增 QEMU 启动断言包括：最后一个镜像优先级非法、重复 arena、最后一域越出 USER、任务槽不足时拒绝；检查既有 Idle、任务创建计数和五域哨兵未改变，随后合法批次仍可创建。重复初始化拒绝且已初始化头不变；运行中非特权调用批量创建入口返回 PermissionDenied。五个验证任务使用真实状态布局，但仍是专用验证循环和验证优先级，不是生产 APP 的命令/RX/TX/健康/Sender 行为。

保留的失败样本与修正：

- `runs/host-tests/20261023-184143-147ba7/`：宿主过对齐 RAM fixture 的栈临时对象触发访问异常；独立执行定位到初始化用例，改为在堆上直接初始化 fixture，后续正式矩阵重跑通过。不把该失败记为硬件 MPU 故障。
- `runs/qemu-mpu/20261023-184302-9222a8/`：启动期间故障又触发任务表 `RefCell` 重入 panic。元数据读取改为无 current pid 时拒绝读现场，表被借用时返回未知，不再强制借用。
- `runs/qemu-mpu/20261023-184406-95bed7/`：最小诊断显露启动 HardFault/INVSTATE；反汇编显示当时注册函数仅局部帧就超过 9 KiB，大于 8 KiB MSP。
- `runs/qemu-mpu/20261023-184526-756f5f/`：初步拆分后策略安装嵌套仍超 MSP，破坏了邻接 TX 初始现场，触发 `invalid saved task context pid=5`。继续隔离注册阶段、预检和策略安装调用帧，未扩大 MSP/arena；随后独立 core 及完整 debug/release 矩阵通过。

以上修正没有证明损坏 MSP 时诊断一定可靠；故障元数据最小回退不代替 N19 锁持有/压栈错误/诊断外设失效矩阵。正常业务的全局状态仍待迁移；N02/N03/N14 不关闭。本轮无硬件操作，板上仍以第 6 节最后一次实机记录为准，不能认定为本轮新 ELF。下一步补齐服务资源预算和整体配置失败原子性，随后推进正式 ABI、统一等待及复制通信。

## 10. 共用等待记录与真实握手压力 2026-10-23

`task/wait.rs` 的生产纯逻辑已接入信号 gate 和 tick 到期处理；内核 `WAITS` 是唯一的服务等待表，信号仅单独保存令牌。记录携带对象/操作键、不可复用的请求票据和已验证帧的交付元数据，不携带用户业务借用或回调。完成移出 Pending 记录一次，先检查并写回结果再恢复任务。有限时长最多 `i32::MAX`，零有限等价 Poll，Forever 无截止；票据计数耗尽拒绝，不回绕匹配旧完成。

任务侧新增类型化信号 Result 门面；普通参数/权限错误不通过无条件断言停机。底层仍为原型寄存器编码，正式 ABI 版本、时钟值/错误分离和完整缓冲区契约没有因此完成。Handler 调用任务 gate 在发 SVC 前被拒绝，专用 SysTick 中验证；旧门面来源审查仍待完成。

| 检查 | 样本目录 | 结果与范围 |
|---|---|---|
| 宿主 | `runs/host-tests/20261023-190756-ac0b09/` | 48 PASS，新增共用等待核心 13 项；包含固定种子 `0xC0271023` 的 10,000 次截止/扫描竞争 |
| MPU QEMU debug | `runs/qemu-mpu/20261023-191323-24ffa1/` | 七组 PASS；core 中 10,000 次实际阻塞握手，压力区间至少 20,000 次切换 |
| MPU QEMU release | `runs/qemu-mpu/20261023-191452-cc84cd/` | 同样七组 PASS，包含原浮点、权限、五域初始化和故障断言 |
| 调度 release | `runs/qemu-scheduler/20261023-191333-contract-0c7c71/` | 13 确定性 + 1 真实闭环 PASS，contract_gaps=0 |
| 五板可信 APP / F411 Bench | `runs/regression/20261023_191353/` | release 构建 6 PASS、0 FAIL、2 SKIP；未执行实体 smoke |
| F411 专用 release 构建 | `runs/build/20261023_191636_061f49_f411-nucleo_release_mpu-probe/` | ELF/map/源码哈希，仅编译未烧录 |
| 计数与输入复核 | `runs/mpu-wait-audit/20261023-191722/summary.json` | 保存种子/轮数、两 profile 原始日志/结果哈希和生产源输入哈希；核对完成计数守恒及 pending=0 |

宿主使用与生产相同的 WaitTable，覆盖 D-1 成功后 D+5 才交付、D/D+1 授权或取消改判超时、过期未扫描、重复/旧票据、错误对象/操作、当前有效优先级与 FIFO、批量到期、半范围与 tick 回绕、有限/无限、容量/Busy、取消唯一胜者和身份计数耗尽。取消只测内核完成原语，没有开放取消 SVC、任务删除或业务效果撤销。

core 的高优先级任务先通知低优先级伙伴，再用 Forever 阻塞；伙伴授予压力信号使其恢复，循环 10,000 次。每轮都必须经过真实 SVC/PendSV，不能以 Poll 空转充数。压力前后分别断言至少 10,000 条开始/成功完成和 20,000 次上下文切换增量，结束时无 pending 等待。日志总计如下，含压力前原有测试：

| profile | started | granted | timed_out | cancelled | pending | 总切换 |
|---|---|---|---|---|---|---|
| debug | 10003 | 10002 | 1 | 0 | 0 | 20046 |
| release | 10003 | 10002 | 1 | 0 | 0 | 20024 |

目标 ARM 上八任务等待表本体为 244 B；Mutex/RefCell 包装、令牌与其他服务状态另计，不当作最终内核资源预算。此握手压力验证实际阻塞恢复，不宣称完成了 10,000 次真实截止 IRQ 竞争、设备完成、消息/RPC 或五任务业务压力，也不是 F411 微秒性能/WCET 证据。

失败样本 `runs/qemu-mpu/20261023-190801-2b938c/` 保留：前六组通过，`stale-region` 返回 result=8，没有得到预期故障。根据分支推演，源任务一 tick 睡眠已结束而目标入口尚未执行；“睡过一 tick”不是“另一个任务已经运行”的保证。该用例改为将源任务保持在信号等待中，让目标实际访问旧域，仍要求 pid=2、DACCVIOL、有效 MMFAR=0x20010000，不放宽为只看任意 fault。后续两个 profile 均独立重跑通过。

N05-N08/N22 均保持部分实现或待验收：消息/设备完成、正式 ABI、实际截止竞争、正常 APP 与新版 F411 样本仍缺。本轮无烧录、无 Fake Bridge/看门狗/长稳操作，整体计划未完成。下一阶段在该完成表上落实版本化调用与 192 B 复制通道，同时补齐服务资源预检/预算，不能再为每项服务复制一套不相容的等待语义。

## 11. SVC ABI v1 时钟与信号接入 2026-10-23

本节新增 [SVC ABI v1](MPU_SYSCALL_ABI_v1.md) 的生产路径样本：R0 选择字包含 magic/版本/操作，调用携带对象句柄和准确请求长度；返回 R0 状态、R1 数据。时钟/信号逐操作检查真实 current pid 的授权，输入先完整检查、复制，再从小端字节解析。正式包装返回 `ServiceError { code, detail }`，不用无条件断言处理普通参数错误。

| 检查 | 样本目录 | 结果与范围 |
|---|---|---|
| 宿主 | `runs/host-tests/20261023-194805-e6f7f0/` | 61 次检查执行通过；60 个不同测试体，票据耗尽单元分别在等待/ABI 两个二进制执行；新增 ABI/缓冲区测试体 12 个 |
| MPU QEMU debug | `runs/qemu-mpu/20261023-194953-ec52e2/` | 七组 PASS；core 原断言及 v1 编码/授权/输入错误/阻塞交付通过 |
| MPU QEMU release | `runs/qemu-mpu/20261023-195210-f5b932/` | 七组 PASS，同样经过真实 MPU 与生产分派 |
| 调度 release | `runs/qemu-scheduler/20261023-194256-contract-8ce270/` | 13 确定性 + 1 真实闭环 PASS，contract_gaps=0 |
| 五板可信 APP / F411 Bench | `runs/regression/20261023_195003/` | release 编译 6 PASS、0 FAIL、2 SKIP，未运行实体 smoke |
| F411 专用 release | `runs/build/20261023_195220_b22449_f411-nucleo_release_mpu-probe/` | ELF/map/源码哈希，仅编译未烧录 |
| ABI 与输入复核 | `runs/mpu-abi-audit/20261023-195456/summary.json` | 保存 v1 输入、规格、原始日志哈希和两 profile 计数，源码与样本一致 |

新增宿主检查涵盖版本/操作解码、逐操作权限映射、未知返回 status 的安全处理、长度/小端字段、显式等待模式与保留字段、Flash 输入/私有 arena 写方向、末端跨界/整数回绕、内核/外设/别域/guard、基本/扩展帧及对齐填充重叠、字节与字对齐和空输入。写方向目前是生产纯检查函数的宿主覆盖，不能视为消息/设备生产写出服务已实现。

QEMU core 实际执行：

- ClockNow 对合法对象成功，对错误类型/无效句柄分别返回 WrongType/InvalidHandle；低优先级任务即使有原型 CLOCK 位，也不能绕过 v1 的 ClockNow 授权。
- ClockYield、ClockSleep(0) 正常工作；过半范围的时长返回 InvalidArgument，不阻塞；原零时长睡眠至少一 tick 的契约保持。
- 通过仅供 probe 的标量请求验证 Flash 输入及 `0xFFFFFFFF/FFFFFFFE/FFFFFFFD/FFFFFFFC/80000000/0` 全宽值的实际寄存器返回。该操作与 ClockNow 共用 v1 复制/返回格式，但没有向实际 tick 计数器注入这些值，不称为实际时钟回绕现场验证。
- 错误版本、未知操作、空请求非零指针、错误长度、内核/别域/guard/Flash 末端/整数回绕地址、活动异常帧输入均被拒绝；字节请求不要求 u32 对齐。
- 非法等待 mode 不吞掉已存信号；v1 有限等待返回 TimedOut，10,000 次 Forever 握手通过 v1 R0/R1 交付；原浮点测试仍使用 probe 适配，验证同一等待表内两种交付格式不混用。
- 启动前可信包装和实际 SysTick Handler 包装返回 WrongContext，不发 SVC。全部旧门面来源审查仍未因此完成。

压力后，两 profile 均记录 started=10005、granted=10003、timed_out=2、cancelled=0、pending=0；总切换 debug=20051、release=20031。压力区间仍断言至少 10,000 次开始/成功及 20,000 次切换，等待表本体仍为 244 B；没有实机性能结论。

原型与 v1 共享信号完成实现；到期记录写回后按原调度规则就绪，原型交付只写 R0，v1 交付写 R0/R1。底层 asm 明确将 R1 声明为可改写，避免编译器错误假定其保留。原型分派只在 `mpu-probe` 编译，正常保护实现分支不开放这条绕过对象授权的入口；正常 APP 的最终无 PROBE 验收仍待 N17/N24。

失败样本 `runs/host-tests/20261023-193612-a17df1/` 保留：新增正向末端范围测试误与测试活动异常帧重叠，检查器正确返回 BadAddress。将该正向样本的活动帧移到不重叠区域后重跑，不放宽生产帧重叠拒绝规则。

N05/N06 仍不关闭。当前 v1 固定请求最多 8 B，只适用于时钟/信号及专用标量探针，不是把 192 B 消息缩容。消息、设备、日志、RPC 及其完整缓冲区编码/写出、旧无句柄入口迁移、新版 F411、正常 APP 和长稳均未完成；保护 APP 编译守卫保留，本轮无硬件操作。

## 12. 复制消息闭环与 RX 栈修正 2026-10-23

本节是第 11 节之后的新增实现与样本。生产 `message.rs/channel.rs` 提供静态队列池、完整输入副本、按方向授权、SVC 收发/查询及共用等待表接入。专用五域入口复用真实 LineAssembler 和 parse_command，在 RX 域组帧、命令域接收解析；不是普通 APP 循环，也不是完整 Sender RPC 或设备服务。

| 检查 | 样本目录 | 结果与范围 |
|---|---|---|
| 宿主 | `runs/host-tests/20261023-204643-1deda4/` | 74 次执行通过、73 个不同测试体；新增消息池 9 项、队列编码 3 项和失败终态 1 项 |
| MPU QEMU debug | `runs/qemu-mpu/20261023-204707-6aa4ea/` | 原七组 PASS，core 新增真实跨域完整消息与收发等待专项 |
| MPU QEMU release | `runs/qemu-mpu/20261023-204819-9ddfbc/` | 同样七组 PASS，浮点、原授权、五域初始化及旧域撤销断言保留 |
| 调度 release | `runs/qemu-scheduler/20261023-204829-contract-28c61b/` | 13 确定性 + 1 真实闭环 PASS，contract_gaps=0 |
| 五板可信 APP / F411 Bench | `runs/regression/20261023_204747/` | release 构建 6 PASS、0 FAIL、2 SKIP；F103 debug 与实体 smoke 跳过，不计通过 |
| F411 专用 release | `runs/build/20261023_205013_ba7af5_f411-nucleo_release_mpu-probe/` | ELF/map/源码哈希，仅构建，未烧录 |
| 输入与资源复核 | `runs/mpu-message-audit/20261023-205300/summary.json` | 源输入与两套七组 ELF、F411 ELF/map 哈希核对，计数守恒、原/新反汇编帧和静态段记录 |

宿主直接使用生产消息池，覆盖 37 槽/11552 B 预算恰满、末项配置非法不发布、槽位/字节分别耗尽、完整 192 B 副本、八条 FIFO 与第九条拒绝、短缓冲不丢队头、独立通道、零载荷、10,000 次环回记账及输出头长度检查。ABI 新增 20/16 B 小端请求、所有等待模式与保留字段、宿主超 u32 地址/长度拒绝而非截断。共用等待 Failed 仅完成一次，截止到达时仍优先超时。

QEMU core 实际断言：

- 八条 192 B 消息完整复制、FIFO、源缓冲改写不影响副本；第九条 Poll 返回 TimeoutNotSubmitted，193 B 超限拒绝。
- 立即短接收返回 BufferTooSmall/所需 200 B，输出哨兵不变且队列不变；Flash 输出拒绝；独立通道互不取走消息，错误类型与 RX 无接收授权拒绝。
- RX 复用真实组帧器生成完整 `ECHO ` 加 187 字符的 192 B 行；命令域阻塞接收，真实解析器得到完整参数；再次 Poll 无重复交付。
- 满队列发送有限等待到期后，腾出空间仍收不到该 tag；另一次 Forever 发送在消费者取走一条后成功，后续八条保持原副本与顺序。
- 接收者先在空通道用 8 B 缓冲阻塞，后续 5 B 载荷到达时返回所需 13 B，哨兵不变，消息留在队列；足够缓冲随后取得原消息。
- 消息专项结束后执行原 10,000 次信号阻塞握手，保留压力区间至少 20,000 次切换及末尾 pending=0。短接收失败单独计数，不能计作成功授权。

| profile | started | granted | timed_out | cancelled | failed | pending | table_bytes | 总切换 |
|---|---|---|---|---|---|---|---|---|
| debug | 10012 | 10008 | 3 | 0 | 1 | 0 | 248 | 20061 |
| release | 10012 | 10008 | 3 | 0 | 1 | 0 | 248 | 20044 |

计数满足 started=granted+timed_out+cancelled+failed+pending。宿主消息环回不是 10,000 次 ARM 消息阻塞，信号握手不是 10,000 次真实 IRQ 截止竞争；不互相替代。

F411 release `.data=19148 B`、`.bss=5884 B`，内核静态段共 25032 B。通道 STATE 含包装为 16976 B，其中有效载荷池 11552 B、待发送副本 4096 B，其他为通道/槽位/等待元数据；等待表本体 248 B、含包装 252 B。全服务有效载荷预留不等于回复邮箱/日志对象已实现，UART ring 等未全部接入，不能把该数字称为最终预算或栈高水位证明。命令状态因新增 200 B 私有接收缓冲增至 908 B，仍在既有数据预算内。

失败样本全部保留：

- `runs/host-tests/20261023-202215-0e34ff/`：消息池 pop 的借用冲突导致编译失败；复制通道描述后再修改池，不改变队列语义。
- `runs/qemu-mpu/20261023-202236-17c795/`：固件 core 输出 PASS/退出 0，旧 runner 将 `failed=0` 子串误判为 FAIL。匹配改为行级 FAIL 或 panic，保留失败标记检查；这是脚本误判，不是硬件权限测试通过的新证据。
- `runs/qemu-mpu/20261023-202721-9b556d/`：RX pid=4，CFSR=0x92、MMFAR=0x2001c808，落在栈底 guard。原 debug 局部帧 image::enter=24 B、rx_entry=240 B、rx_messages=1304 B、push_byte=424 B；每层另入栈 8 B，调用链合计至少 2024 B，超过 2016 B 可用栈，尚未计异常现场。拆分返回大枚举的短生命周期辅助函数后 rx_messages 局部帧为 88 B，未改变 MPU/栈预算、消息大小或 guard。
- `runs/qemu-mpu/20261023-204507-b862bf/`：guard 故障消失，但原压力末尾 result=67，因为新增 RX Forever 等待尚未结束，pending=1。将消息专项及伙伴处理移到信号压力之前，保留原 pending=0 断言，不将其放宽为非零。随后 core 及两套完整矩阵重跑通过。

本轮未烧录、未执行新版 F411/正常 APP/Fake Bridge/看门狗或长稳；板上固件仍以第 6 节历史实机收尾为准，不是本节新 ELF。N03/N05-N09/N15/N22 继续未关闭：完整恶意输入/输出、实际截止竞争、全任务/资源启动事务、最终服务预算、设备/RPC/日志、五任务真实业务与实机验收均有缺口。保护 APP 编译守卫保留。

## 13. 组合启动事务与恶意收发范围 2026-10-23

本节在第 12 节之后推进 N03/N05/N09。生产增加候选身份预览和组合启动：当前镜像、主体授权与通道配置在同一临界区预检，全部通过后才初始化 arena、发布任务并安装服务；可恢复错误在提交之前返回，内部不变量失效则停止而非返回半配置系统。TaskCreate trace 在全部提交后发出。旧分步创建/安装仍是独立事务；未来设备、回复邮箱和日志资源尚未纳入，不扩大成全服务完成声明。

| 检查 | 样本目录 | 结果与范围 |
|---|---|---|
| 宿主 | `runs/host-tests/20261023-210655-4ad17e/` | 78 次执行通过、77 个不同测试体；新增 4 项生产身份预览测试 |
| MPU QEMU debug | `runs/qemu-mpu/20261023-211036-d0a0d7/` | 七组 PASS，新增整体启动和恶意收发范围断言 |
| MPU QEMU release | `runs/qemu-mpu/20261023-211152-edaa92/` | 同样七组 PASS；原浮点、信号压力、五域和故障断言保留 |
| 调度 release | `runs/qemu-scheduler/20261023-211056-contract-98740d/` | 13 确定性 + 1 真实闭环 PASS，contract_gaps=0 |
| 多板可信 APP / F411 Bench | `runs/regression/20261023_211046/` | release 构建 6 PASS、0 FAIL、2 SKIP；未执行实体 smoke |
| F411 专用 release | `runs/build/20261023_211332_d4a3bb_f411-nucleo_release_mpu-probe/` | ELF/map/源码快照，仅编译未烧录 |
| F411 专用 debug | `runs/build/20261023_211454_620c56_f411-nucleo_debug_mpu-probe/` | 同样仅编译，不能由此认定 debug 实机启动栈满足预算 |
| 证据与静态资源复核 | `runs/mpu-boot-audit/20261023-211600/summary.json` | 核对当前宿主/QEMU/F411 输入哈希、各 ELF/map、计数与静态段，保存两次失败及新样本的启动帧反汇编 |

生产纯 `image::plan_batch` 供宿主和调度器共用，新增检查：跳过占用槽/中间空洞且不预留身份；末项非法不产生候选结果，修正可重试；快照变化生成新 ID、槽满拒绝；既有内存重叠、空批次和零槽位拒绝。预览不保证后续身份不变，组合提交必须重验 expected_pids，错配返回 IdentityChanged 而非重新解释旧授权。

QEMU 每次启动实际执行 10 个组合拒绝：可信 Idle 主体、未创建主体、末通道深度越限、重复绑定、漏绑定、未定义对象绑定、预期 ID 错配、末镜像优先级非法、消息池总字节耗尽及总槽位耗尽。每次后任务数仍只有 Idle、Idle 状态和 task_creates 不变、五域哨兵保持、再次预览仍为原 ID；随后合法配置成功。五次 TaskCreate 回调均看到六个任务和已安装策略，表明回调不在任务/服务半提交之间执行。运行后非特权直接调用组合入口返回 Images(PermissionDenied)，无新增任务。

收发 SVC 新增真实执行断言：

- 对载荷读和接收写分别传 null、内核 RAM、别域、MMIO、guard、arena 末端跨界和整数回绕地址，均返回 BadAddress；每次队列仍为原一条，拒绝不能提交或取走消息。
- 内联汇编在 `svc 1` 指令前设置 PSP-8，分别作为载荷输入和输出地址；两者都拒绝活动异常现场且保持队头。不是先在普通包装里读取 PSP 后假定仍指向同一个帧。
- Flash 输入合法，超过 520 B 的接收容量拒绝且输出哨兵不变；合法接收只写实际 8 B 头及 5 B 载荷，尾部保持调用者原值。
- 零长度载荷是可独立发送/接收的消息，tag/长度正确，收到后队列为空；不与空队列或空请求混淆。

这些是代表性完整范围/方向验证，不是所有恶意编码、损坏 SP/EXC_RETURN、对齐填充和实际 IRQ 截止交错的完成声明。本轮没有新增 D-1/D/D+1 的真实 IRQ 竞争；既有宿主截止模型与 10,000 次信号握手不能替代它。

两 profile 最终 started=10012、granted=10008、timed_out=3、cancelled=0、failed=1、pending=0，等待表本体 248 B；总切换 debug=20069、release=20041，计数守恒。F411 release 静态内核段仍为 25032 B（data=19148、bss=5884），debug 为 27252 B（data=19196、bss=8056）；不是最终全服务或 MSP/任务栈高水位报告。

新增失败样本保留：

- `runs/qemu-mpu/20261023-210412-c4d662/`：启动拒绝用例结束时域哨兵改变；debug 注册函数局部帧 4616 B 与拒绝函数 4768 B 叠加已超 8 KiB MSP，验证代码自身越栈写入邻接 USER。将重复请求拆到单次短生命周期辅助函数，不放宽哨兵检查。
- `runs/qemu-mpu/20261023-210618-66a321/`：启动完成后 pid=5 保存现场无效；注册/策略构建/trace 检查仍有大临时帧嵌套。改用借用遍历镜像、分离策略填充与缺失主体检查，并用只读已安装状态检查 trace，不在 trace 内构造重复策略。新 debug 样本 register_images 局部帧 1104 B、install_image_system 712 B、verify_boot_trace 120 B，未扩大 MSP、arena、映射或删除断言。反汇编与全量通过不是完整最坏栈峰值证明。

新版 F411 未烧录，板上仍以第 6 节历史实机收尾为准；无正常 APP、Fake Bridge、看门狗、性能或长稳新样本。N03/N05/N09 仍为部分实现待验收，保护 APP 编译守卫保留。

## 14. 真实 SysTick 消息截止与旧票据 2026-10-23

本节推进 N07-N09 的确定性实际 IRQ 覆盖，不是把第 10-13 节的信号握手重新命名成截止竞争。新增 `deadline_probe.rs` 仅在 mpu-probe 编译；固定 I/O 适配器从真正 SysTick（断言 IPSR=15）执行，入队和腾出槽位复用生产通道 publish/consume 及同一个 WaitTable。TICKS 不设置、不人工推进；任务权限仍由模拟硬件 MPU 执行。

| 检查 | 样本目录 | 结果与范围 |
|---|---|---|
| MPU QEMU debug | `runs/qemu-mpu/20261023-214008-2bc3b8/` | 七组 PASS，core 新增六个实际 SysTick 截止场景及精确恢复选择观察 |
| MPU QEMU release | `runs/qemu-mpu/20261023-214156-50e7c6/` | 同样七组 PASS，原五域/授权/消息/浮点/信号压力及故障断言保留 |
| 宿主 | `runs/host-tests/20261023-213636-96c815/` | 78 次执行通过、77 个不同测试体；纯模型未变，不计为实际 IRQ 执行 |
| 调度 release | `runs/qemu-scheduler/20261023-213702-contract-197aee/` | 13 确定性 + 1 真实闭环 PASS，contract_gaps=0 |
| 多板可信 APP / F411 Bench | `runs/regression/20261023_214018/` | 六项 release 构建 PASS、两项 SKIP；未执行实体 smoke |
| F411 专用 release | `runs/build/20261023_214324_605018_f411-nucleo_release_mpu-probe/` | ELF/map/源码快照，仅编译未烧录 |
| F411 专用 debug | `runs/build/20261023_214639_682b58_f411-nucleo_debug_mpu-probe/` | 同样仅编译，不代表 debug 实机启动或栈预算验收 |
| 截止与输入复核 | `runs/mpu-deadline-audit/20261023-215007/summary.json` | 逐行检查六个 IRQ 时点、首次 PendSV 选择、旧/重复票据计数、源码/ELF/map 哈希及完成守恒 |

### 14.1 确定性时间线

每次任务以 For(4) 登记真实等待，D 来自该次 SVC 的 now+4。固定适配器在 D-1/D/D+1 产生消息或消费满队列的原队头。事件在常规超时扫描前执行；D 时断言原票据仍在，D+1 时断言它已经移除。只有 D-1 可以获得资源。

| 场景 | IRQ 时点 | 事件前原票据 | 必需且已断言的结果 |
|---|---|---|---|
| 0 接收 | D-1 | 存在 | 返回成功，得到 tag=800 的完整 irq 载荷，队列为空 |
| 1 接收 | D | 仍在，尚未扫描 | 返回 TimedOut，输出哨兵不变；消息仍可由后续 Poll 取得 |
| 2 接收 | D+1 | 已移除 | 原结果不被晚事件覆写，消息不被旧等待取走 |
| 3 发送 | D-1 | 存在 | 原队头腾出空间后提交 tag=802；成功一次，副本完整 |
| 4 发送 | D | 仍在，尚未扫描 | 返回 TimeoutNotSubmitted，腾出空间也不能迟到入队 |
| 5 发送 | D+1 | 已移除 | 旧发送不复活，队列中没有其载荷 |

更高优先级的非特权验证线程运行至 D+5，强制调用者在结果已裁决后继续等待 CPU。固定可信 trace 观察器在原 PendSV ContextSwitch 首次重新选择调用者时记录 tick，早于 D+5 即失败；日志 `resumed` 是该选择时刻，`observed` 才是最终检查时刻。不是通过 Handler 等待、清除 PendSV 或改写时钟制造延迟。验证线程的临时优先级及观察器在专项后恢复；生产 APP 优先级/时间片不变。

两个 profile 的六行均为 event-deadline=-1/0/+1（各两组），首次重新选择为 D+5，本样本 observed 也为 D+5。截止前已经获授的两次调用仍返回成功，未因晚恢复被改判。

### 14.2 唯一完成与回归

SysTick 中尝试六次已完成票据的重复完成，均返回 StaleTicket；后五次新等待登记后，再在真实 SysTick 中送前一次旧票据，均被拒绝，并逐次检查新票据前后保持不变。两个 profile 均打印 `completed=6, duplicate_rejected=6, old_during_new_rejected=5`。控制角色以外的 arm、非法 case/info 及未就绪 finish 拒绝；这些固定验证控制不属于正常 v1 APP 服务，也不接收用户回调。

原 10,000 次信号握手在专项结束后继续执行，仍断言压力段至少 20,000 次切换和 pending=0。两个 profile 总计 started=10024、granted=10016、timed_out=7、cancelled=0、failed=1、pending=0，表本体 248 B；总切换 debug=20083、release=20059。计数满足 started=granted+timed_out+cancelled+failed+pending。

F411 release 内核静态段为 25108 B（data=19224、bss=5884），debug 为 27328 B（data=19272、bss=8056）。比上一样本增加的 76 B 为 probe 专用截止元数据，普通保护配置不编译该状态。以上不是完整服务或 MSP/任务栈高水位报告。

本轮这些新场景未产生 FAIL；首轮及增加精确选择观察前的通过样本保留，但不替代上表最终输入。六个实际 IRQ 场景不等于 10,000 次 IRQ 竞争；实际 UART IRQ、硬件 tick 回绕、其他设备、公开取消、正常 APP、F411 实机及微秒性能仍未验收。没有烧录，板上仍以第 6 节历史记录为准；N07-N09 和整体目标未关闭。

## 15. RPC 传输与离线基线收口 2026-10-23

本节推进 N10 的传输基础及手册 R1，不是 Sender 业务迁移或五任务 APP 验收。纯 `rpc.rs` 保存服务绑定/请求阶段/路由元数据，`rpc_runtime.rs` 接入生产 SVC、静态复制池与唯一 WAITS；没有把 Sender 状态机或业务回调移入内核。正常保护 APP 守卫、原优先级/时间片、内存映射和业务容量保持不变。

### 15.1 当前样本

| 检查 | 样本目录 | 结果与范围 |
|---|---|---|
| 宿主 | `runs/host-tests/20261023-224227-00ab05/` | 93 次执行通过、92 个不同测试体；新增 RPC 纯逻辑 12 项、ABI 2 项及等待 eligible 1 项 |
| MPU QEMU debug | `runs/qemu-mpu/20261023-224217-9f113b/` | 八组 PASS：原七组完整保留，另加独立 rpc |
| MPU QEMU release | `runs/qemu-mpu/20261023-224456-94d093/` | 同样八组 PASS，不以 release 替代 debug |
| 调度 release | `runs/qemu-scheduler/20261023-224328-contract-c50e38/` | 13 确定性 + 1 真实闭环 PASS，contract_gaps=0 |
| 多板可信 APP/F411 Bench | `runs/regression/20261023_224506/` | 五板 APP/F411 Bench 六项 release 构建 PASS、0 FAIL、2 SKIP；跳过 F103 debug 与全部硬件 smoke |
| F411 rpc 专用 release | `runs/build/20261023_224718_04adf2_f411-nucleo_release_mpu-probe/` | 仅构建；保存 ELF、map、配置及源码哈希，未烧录 |
| F411 rpc 专用 debug | `runs/build/20261023_224818_415e94_f411-nucleo_debug_mpu-probe/` | 同样仅构建，不能证明 debug 实机栈峰值 |
| 输入/固件/资源复核 | `runs/mpu-rpc-audit/20261023-225200/summary.json` | 审计脚本核对两套八组 ELF、宿主/调度、六项兼容构建及 F411 ELF/map/输入哈希、等待守恒和 ARM 静态段；保留原始 size/nm 输出 |

复验命令使用现有入口：`run_host_tests.ps1`、`run_qemu_mpu.ps1` 默认矩阵及 `-Release`、`run_qemu_scheduler.ps1 -Mode contract -Release -WslDistribution Ubuntu-24.04`、`run_multiboard_regression.ps1 -BuildMatrixSource BoardSpec -IncludeBench -SkipSmoke`，以及 `build_board.ps1 -Board f411-nucleo -Profile release/debug -Mode mpu-probe -MpuCase rpc`（release/debug 分别执行）。完整实际命令取各样本元数据；未执行 run_mpu_hil。

### 15.2 RPC 断言与证据边界

传输使用静态服务器和客户端掩码，内核取得调用者身份；服务器不传目标 pid。请求/回复 payload 最多 192 B，显式小端请求头 12 B、回复头 8 B。回复占每客户端独立槽，不是可相互消费的共享 FIFO；请求和回复都复用 37 槽/11552 B 池，不增加池外的每调用载荷存储。

专用非特权服务器与两个客户端通过真实 SVC 验证：

- 192 B 往返成功；同任务第二个活动 RPC 为 Busy；Poll NotReady 保留原 ID，后续等待能成功；普通队列读取回复邮箱及客户端伪造回复被拒绝。
- 有限回复等待到期返回 OutcomeUnknown，detail 为本次 ID；服务器晚回复及重复回复返回 StaleRequest，不命中已开始的新请求，且服务继续推进。
- 回复短缓冲返回所需 13 B，原 8 B 输出哨兵不变；回复保留，后续大缓冲可取走。一个客户端未取缓存回复时，另一个仍可取自己的回复；猜测前者 ID 不能消费它。
- 服务器延迟期间填满八条请求；Poll/有限提交分别返回 TimeoutNotSubmitted，后续腾空不能补交；Forever 提交恢复后返回原 ID，回复内容正确。
- 已提交但客户端超时放弃的请求仍由服务器消费；服务器计数查询断言总接收 17 条，Busy/full/expired 输入不得出现。该数字是固件断言，不另伪造为串口测量行，也不表示业务 exactly-once。
- 额外五类 RPC 绑定拒绝：缺失绑定、错误服务器、客户端数与回复深度不符、请求/回复端点重叠、缺失通道。每次后仍仅 Idle、创建计数及五域哨兵不变，随后合法组合事务成功。原日志中的 `rejected=10` 仍只指原组合拒绝计数，不改称 15。

宿主共享生产核心另测逐操作配置精确匹配、普通队列/mailbox 模式隔离、单任务单 RPC、跨客户端匹配拒绝、阶段顺序、ID 最后一个值及耗尽拒绝、显式编码和元数据固定存储。序号耗尽只通过 cfg(test) 的可信注入测试，不向受保护任务开放序号重置。

两个 QEMU profile 的 rpc 结束均为 started=21、granted=9、timed_out=11、cancelled=0、failed=1、pending=0，stale_replies=26；总切换 debug=50、release=51。core 仍为 started=10024、granted=10016、timed_out=7、failed=1、pending=0，总切换 20079/20060，原信号压力及六个真实 SysTick 队列截止场景保留。两类计数分别守恒，不把主动轮询错误算成已登记的阻塞完成。

新 `rpc` 不是 10,000 次 RPC 竞争压力。队列 D-1/D/D+1 不能替代 RPC 回复的相同矩阵；延迟回复样本不证明精确截止当 tick 的所有交错。新业务操作编解码/提交点、完整恶意现场、UART IRQ、真实 APP 和实机仍待验收。

### 15.3 静态资源与收尾

| F411 专用候选 | .data | .bss | 静态内核段合计 | 传输 owner（含包装） |
|---|---|---|---|---|
| release rpc | 19548 B | 5884 B | 25432 B | 17300 B |
| debug rpc | 19596 B | 8056 B | 27652 B | 17300 B |

传输 owner 为 `protection::channels::STATE`：11552 B 池内有效载荷 + 4096 B 待发送副本 + 1652 B 元数据/包装；后者含新增操作号数组 148 B，以及路由、收发等待地址、对象/长度/计数等。不能把 148 B 当作全部 RPC 开销。对比第 14 节对应 ARM 符号 16976 B，传输 owner 增加 324 B；全局授权/等待表、BSP rings 和其他内核状态在 owner 之外，已包含于完整 .data/.bss，但运行栈及临时复制另计。

格式检查先发现 RequestId 构造器的单行分支与 rustfmt 不一致，展开后重新运行最终矩阵；未改变语义。格式修正前完整 debug PASS 样本 `runs/qemu-mpu/20261023-223906-2f209e/` 保留，但不替代上表最终输入。初始 rpc 单项样本见手册 1.9 节；它们不等于完整回归。

已同步 ABI 操作 9-12/错误 17-19、两阶段超时、单任务全局一个 RPC、两服务上限、回复路由及正式入口说明。R1 本批离线退出条件满足；N03/N05/N07/N09/N10 及整体计划仍未关闭。没有烧录、实机 smoke/Fake Bridge、看门狗、性能或长稳执行；板上状态未重新核验，不能由这些新 ELF 推断板上固件已更新。

## 16. Sender 业务核心与保护 RPC 2026-10-23

本节推进手册 R2/N10/N14/N21：把真实 Sender 算法提取为安全 Rust `cnc_engine.rs`，旧可信 `cnc_sender.rs` 的公共 API 和 sender_task 调用它；`SenderPrivate` 也以借用视图复用同一核心。`cnc_rpc.rs` 明确业务请求/结果/一致快照，在 Sender 普通线程中分派，不在内核/SVC 中修改 JOB 或执行回调。普通 APP 仍为可信兼容路径，保护 APP 守卫保留。

### 16.1 当前样本与范围

| 检查 | 样本目录 | 结果 |
|---|---|---|
| 宿主 | `runs/host-tests/20261023-231350-ee09f4/` | 112 次执行 PASS、111 个不同测试体；原 93 次加 18 业务/codec 和 1 真实旧循环测试 |
| MPU QEMU debug | `runs/qemu-mpu/20261023-231357-d2b3c1/` | 九组 PASS，原八组完整保留，新增 sender |
| MPU QEMU release | `runs/qemu-mpu/20261023-231700-385def/` | 同样九组 PASS，包含基本/浮点/故障/旧映射及原信号压力 |
| 调度 release | `runs/qemu-scheduler/20261023-231711-contract-b45049/` | 13 确定性 + 1 真实闭环 PASS，contract_gaps=0 |
| 多板可信 APP/F411 Bench | `runs/regression/20261023_231407/` | 六项 release 构建 PASS、0 FAIL、2 SKIP；不含硬件 smoke |
| F411 sender 专用 release | `runs/build/20261023_231721_754574_f411-nucleo_release_mpu-probe/` | 仅构建，ELF/map/输入哈希保留，未烧录 |
| F411 sender 专用 debug | `runs/build/20261023_232007_fb42c9_f411-nucleo_debug_mpu-probe/` | 同样仅构建，不代替实机栈/时限验收 |
| 最终输入/计数/资源复核 | `runs/mpu-sender-audit/20261023-232600/summary.json` | 当前输入、两套九组 ELF、宿主/调度、六项兼容及 F411 ELF/map 哈希和静态资源复核 |

正式命令与第 15 节同类，MPU 默认矩阵现在为九组；新增构建分别使用 `build_board.ps1 -Board f411-nucleo -Profile release/debug -Mode mpu-probe -MpuCase sender`。两 profile 实际各自执行一次，配置和命令以原始元数据为准，无 HIL 命令执行。

### 16.2 实际业务与超时断言

业务协议采用 12 个明确操作号，文本原文最多 192 B，结果为 8 B、快照 140 B；固定小端字段，不复制 Rust 对象布局。未知号/多余字段/坏 UTF-8/非法枚举拒绝且不改业务或触碰 I/O；完整快照只写有效响应及零尾部。规格见 [Sender 业务 RPC v1](CNC_SENDER_RPC_v1.md)。

宿主共享生产源码验证：

- 原命令解析至业务请求映射；装载预处理和 Ignored/NotLoading 顺序；192 B 带注释原文、121 B 归一化拒绝；128 行和 8192 B 池分别恰满/再增一条，容量不变。
- Start 的 online/ready/loading/no-job/busy 检查，reset/banner/流送/ACK/终止状态、PAUSE/RESUME、错误响应、ABORT、回绕和 1000/2000 ms 逻辑；32 项及原小于 127 B 在途字节窗。
- 受保护 I/O 契约下 WouldBlock 不推进 sent/inflight/序号、不把暂时背压变成 Fault；控制输出提交前不切状态；轮询背压及序号耗尽无输出提交。
- 输出快照的长度/版本/布尔/枚举/保留字段与旧响应尾部清零；超长/无效 RX 后恢复，非 ASCII 前缀不按 UTF-8 中间字节切片。

另一个宿主二进制直接包含生产 `cnc_sender.rs`，通过测试队列/锁/时钟/UART/日志适配执行真实 sender_task，在心跳位置受控终止每次循环；检查原 CNCOUT 文本、两次排队 Start 的消费时重验、Pause/Resume 和 Abort 后不续发。它不证明真实关中断互斥或 UART 硬件可用，测试适配不编入产品。

专用 `sender` 用例的业务处理发生在非特权 Sender arena，命令任务通过生产 RpcSubmit/Accept/Reply/Wait 传输。测试 I/O 检查所发 G-code 字节及 Bridge 序号，不调用旧日志锁或寄存器。SetTransport 在接受后、业务执行前睡眠 3 tick；BeginLoad 在业务执行后、回复前睡眠 3 tick。客户端两次有限等待均返回 OutcomeUnknown，随后新快照分别看到 Bridge 和 loading 已生效，没有自动重发；旧回复被拒绝。

该路径还执行真实 LOAD/START/banner/PAUSE/RESUME/ACK/Completed、error:20/Faulted/ABORT/两次 Hold/reset/banner/Idle 及 CLEAR。两 profile sender 均 started=29、granted=27、timed_out=2、failed=0、pending=0、stale_replies=2、switches=67。该延迟是确定性任务交错，不是精确 D 当 tick 的 IRQ 回复矩阵。

原 rpc 用例仍为 started=21、granted=9、timed_out=11、failed=1、pending=0、stale_replies=26，切换 51/50；core 为 started=10024、granted=10016、timed_out=7、failed=1、pending=0，切换 20084/20061。三类分别计数守恒，原六个 SysTick 队列截止与 10,000 次信号握手保留，不混称为业务压力次数。

### 16.3 失败、修正与资源

原始宿主失败 `runs/host-tests/20261023-230716-0fae59/` 保留，Cargo 退出码 101，业务组 16 PASS、2 FAIL：

- ABORT 后 banner 仍进入 Streaming：继承旧逻辑“有 JOB 就继续”的问题。核心改为只有 AwaitBanner 的显式 Start 可由 banner 启动；其他 banner 重置在途并进入 Idle，保留作业。增加初始 banner 等待取消后迟到 banner 及真实旧循环回归，不以删除 ABORT 测试规避。
- ACK 测试预期错误：初始 banner 已把机器状态设为 Idle，全部 ACK 后 Completed 本来合法。fixture 在 ACK 前明确注入 Run，实际验证“ACK 完成但机器仍 Run”与后续 Idle 的区别；没有修改生产完成判定来迎合测试。

修正后宿主样本 `runs/host-tests/20261023-230821-ebc79f/` 通过，随后加入真实旧循环测试并得到上表最终 112 次样本。首个 sender QEMU 单项 `runs/qemu-mpu/20261023-231123-283b9a/` 保留，不替代最终九组矩阵。

资源仍为 F411 release .data=19548 B、.bss=5884 B、合计 25432 B；debug .data=19596 B、.bss=8056 B、合计 27652 B。传输 owner 含包装 17300 B，Sender ARM 业务状态 8940 B，可用栈 8160 B；没有扩大 arena、MSP、映射或静态载荷池。增加的业务代码/测试 I/O 没有增加状态布局，但这不代表最坏调用链或运行高水位已测量。

初次审计 `runs/mpu-sender-audit/20261023-232200/` 因误以为 Cargo 失败码为 1 而拒绝原失败收据；权威 result.json 为 101。保留 audit-attempt-1.ps1/error.json，修正检查后通过。最终审计目录独立保存最终文档/代码哈希，不覆盖原验证失败或中间审计样本。

N10/N14/N21 和整体目标仍未关闭。正常业务全局状态、旧 I/O/日志锁、真实五任务循环及授权、完整恶意/截止/驱动矩阵、F411 串口/PC Fake Bridge、watchdog、性能和至少一小时长稳均待验收。没有烧录或连接运动设备，板上状态未重新核验；该批次不提供设备安全停机或运动安全保证。

## 17. 受控 UART 基础与软件保存现场 2026-10-24

本批次从 2026-10-23 延续至 24 日，推进 R3/N11，不关闭完整设备服务或五任务迁移。生产增加 App/Cnc 静态绑定、SVC 13-18、复制读写/就绪等待/快照/有界 drain；绑定纳入整体事务。UART 与信号/队列/RPC 共享 WAITS，延后发送统一使用原 4096 B COPIES，不增加每服务载荷池。F411 新路径完整入队、只写 TXE 已就绪字节并以 TXEIE 继续推进，claim 后旧消费/发送/清事件/drain 拒绝该端口。

| 检查 | 样本目录 | 结果与限制 |
|---|---|---|
| 宿主 | `runs/host-tests/20261023-235319-bc0e7b/` | 124 次执行 PASS、123 个不同测试体；新增 9 UART 核心/绑定/快照、2 ABI、1 软件前缀拒绝 |
| MPU QEMU debug | `runs/qemu-mpu/20261023-235324-157f52/` | 十组 PASS；原九组保留，新增 QEMU-only uart |
| MPU QEMU release | `runs/qemu-mpu/20261023-235455-4f5c50/` | 同样十组 PASS，不替代 debug |
| 调度 release | `runs/qemu-scheduler/20261023-235809-contract-5d216f/` | 13+1 PASS、contract_gaps=0；QEMU-only cfg 已登记且不启用 |
| 兼容构建 | `runs/regression/20261023_235334/` | 五板可信 APP/F411 Bench 六项 PASS、0 FAIL、2 SKIP，无硬件 smoke |
| F411 core 专用 release | `runs/build/20261023_235607_3f0a58_f411-nucleo_release_mpu-probe/` | 新驱动/SVC 可编译；仅构建未烧录，不执行 UART 验收 |
| F411 core 专用 debug | `runs/build/20261023_235759_50044e_f411-nucleo_debug_mpu-probe/` | 同样仅构建，UART case 不能传给 Native MpuCase |
| 最终证据复核 | `runs/mpu-uart-audit/20261024-001000/summary.json` | 当前源码、二十个 QEMU ELF、宿主/调度/兼容与 F411 ELF/map 哈希、计数及静态资源 |

### 17.1 UART 验证范围

宿主复用生产 RingBuf：exact-write 失败不部分入队，回卷与 1024 B TX/512 B 记录，永久不就绪 sink 只尝试一次且不弹字节，预算到 64 即返回。另测非法端口/槽/类型/漏绑定无发布与合法重试、40 B 显式统计和六种 ABI 的方向/长度/等待字段。没有用宿主模拟 CPU 内存保护。

QEMU `uart` 使用测试 UART rings/sink，但复用生产服务、等待与 RingBuf 核心，CPU 权限仍由真实模拟 MPU 实施。实际 SysTick 的固定 I/O 在观察到真实生产 read/write 等待记录后才输入/腾空间；不设 TICKS、不开放回调或权限模拟，不以固定延迟猜测调用一定已阻塞。该观察和刺激只在 QEMU 编译，Native 无此入口。

专用任务在私有域执行，断言四类非法绑定无任务/域哨兵发布，然后验证 64 B 阻塞读取和未写输出尾部；1024 B TX 满、drain 不就绪立即返回零；有限写到期没有迟到入队；512 B 阻塞写恢复并在用户改写源缓冲后保留原副本；晚 RX 不覆写已超时结果，后续轮询仍能收到。最终总输出 1536 B 的校验和排除了过期载荷。方向/等待权限、长度、零空间、内核输出等拒绝，零长度写和就绪轮询保持明确。

两 profile UART 均 started=4、granted=2、timed_out=2、failed=0、pending=0；切换 debug=11、release=12。专用终止前明确检查 4/2 计数，不能把立即传输当作阻塞覆盖。该专项不验证实际 F411 USART/TXE IRQ、错误寄存器清理或精确 D 当 tick 竞争；这些仍是 N11 的必需补验。

原 core 为 10024=10016+7+1、rpc 为 21=9+11+1、sender 为 29=27+2，均 pending=0；切换分别 20086/20061、49/50、67/67。原六个实际 SysTick 队列截止、浮点/权限/故障及握手压力保留，不混称 UART 压力或设备时延。

### 17.2 软件保存现场边界

复核发现旧范围检查只排除了当前硬件帧，未排除 PendSV 随后在其下方保存的 R4-R11、CONTROL、EXC_RETURN 和 S16-S31；延后复制输出因此存在破坏软件现场的风险。先新增宿主断言并保留失败 `runs/host-tests/20261023-235228-81cdfb/`：Cargo 101，ABI 组 20 PASS/1 FAIL，原检查错误返回 Ok。

修正为所有非空服务输出额外拒绝硬件帧下方最大 104 B；保存的 live.start 仍指向原硬件帧，不改变上下文格式或返回值交付位置。宿主覆盖前缀首尾及紧邻合法区域；QEMU inline SVC 在指令处计算 PSP-112 作为输出地址，必须 BadAddress，不能改用在包装外读取的旧 PSP。未在实机执行权限提升尝试；修正后的原全部上下文/浮点回归仍通过，完整 N18 矩阵并未因此关闭。

前期 QEMU 编译失败 `20261023-234409-2548af` 保留（fixture 使用了不存在的 IPSR API/私有导入）；启动失败 `20261023-234559-cc0264` 保留（独立 fixture 尚未显式初始化 MPU）。中间成功 `20261023-234721-8be0c5` 只有一项实际阻塞授权，不能代表两项；增加待记录观察与精确计数后复验，最终采用上表完整矩阵。所有样本均在 `runs/qemu-mpu/`，不改写原结果。

### 17.3 资源与未关闭项

F411 release .data=15696 B、.bss=12068 B，合计 27764 B；debug .data=15744 B、.bss=12160 B，合计 27904 B。channel owner 13204 B、COPIES 4100 B、UART owner 244 B，合计 17548 B（含包装），有效载荷仍为 11552+4096 B。驱动四个 rings 含包装分别为 RX 272 B×2、TX 1040 B×2，没有超出冻结 256/1024 B 有效容量。release 比旧 probe 多保留了此前可被优化去掉的两个 TX ring，不能仅以元数据增量解释整个静态段差异。

该静态清单不包含运行栈峰值或 SVC/关中断时延测量。R3 的可靠输出/诊断日志、控制/健康服务尚未实现；正常五任务、真实 UART/PC Fake Bridge、完整多等待者/截止/错误矩阵、F411、watchdog、性能与长稳均待验收。本轮未烧录、板上状态未重验，N11 与整体目标不关闭。

中间审计 `runs/mpu-uart-audit/20261024-000400/` 保留最初的脚本语法错误及说明（生成时替换字符串被错误展开），未执行固件；修正脚本后通过。最终目录另行保存与最终文档相符的审计，不覆盖原测试/脚本失败。

## 18. 可靠输出与诊断复制基础 2026-10-24

本批推进 R3a/N12 的基础，不关闭 N12 或正常五任务迁移。生产增加 Log 的精确 512 B×8 绑定、非阻塞复制提交/计丢弃、纯载荷接收及 24 B 一致统计；可靠输出保持普通队列的提交/超时协议。两者仍使用原 37 槽/11552 B 载荷池，阻塞发送共用原 COPIES/WAITS，没有增加载荷池或放宽映射。

任务侧 `output.rs/output_services.rs` 执行格式化和 TX 状态机，不把 fmt/Display 或业务闭包交给 SVC。SVC 19-22 与独立 LogInspect 授权见 ABI 第 2.4 节；QueueReceiveBytes 复用普通接收权限，不绕过 RPC/Log 类型。正常 APP 和旧 Logger 不切换到这条新路径，保护 APP 编译守卫仍保留。

| 检查 | 样本目录 | 结果与限制 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-003659-04cb67/` | 137 次执行 PASS、135 个不同测试体；新增 8 输出、2 消息统计、1 ABI 及饱和单元在两个二进制各执行一次 |
| MPU QEMU debug | `runs/qemu-mpu/20261024-003715-3a8fe0/` | 十一组 PASS，原十组保留，新增 QEMU-only output |
| MPU QEMU release | `runs/qemu-mpu/20261024-003904-755140/` | 同样十一组 PASS，不替代 debug |
| 调度 release | `runs/qemu-scheduler/20261024-004049-contract-6d42a6/` | 13+1 PASS，contract_gaps=0 |
| 多板兼容 | `runs/regression/20261024_004128/` | 五板可信 APP 与 F411 Bench 六项 PASS、0 FAIL、2 SKIP，没有硬件 smoke |
| F411 core release | `runs/build/20261024_004305_503f3a_f411-nucleo_release_mpu-probe/` | 仅构建，非 output case/正常 APP 或 HIL |
| F411 core debug | `runs/build/20261024_004343_873909_f411-nucleo_debug_mpu-probe/` | 同样仅构建未烧录 |

执行入口分别为 `run_host_tests.ps1`、`run_qemu_mpu.ps1`（默认完整矩阵及 `-Release`）、`run_qemu_scheduler.ps1 -Mode contract -Release -WslDistribution Ubuntu-24.04`、`run_multiboard_regression.ps1 -BuildMatrixSource BoardSpec -IncludeBench -SkipSmoke` 及 `build_board.ps1 -Board f411-nucleo -Profile release/debug -Mode mpu-probe -MpuCase core`。最后一条的两个 profile 分别执行，不是字面参数 `release/debug`。完整命令与工具版本以原始元数据为准；没有 HIL/烧录命令。

### 18.1 确切覆盖

宿主检查 512 B 上限包含 CRLF、513 B/Display 错误后整条不可提交、空/多字节文本、Bridge 的 LF/序号/大写十六进制及换行注入拒绝。纯 TX 状态机在二十次背压重试中只取一条私有记录，设备不可用时仍保留；公平计数按完整 UART 提交，最多八条可靠后服务诊断，诊断为空不阻塞可靠输出，零长度记录不等于 Idle。消息池新增独立 dropped、24 B 显式统计和 u32 饱和断言；不是无限精度计数。

QEMU output 使用真实 Command/TX 私有域和生产任务侧门面、SVC/等待/MPU。三类 Log 错误配置（漏绑定、深度 7、最大载荷 511）在整体发布前拒绝，arena 哨兵/任务数未改，随后合法配置成功。两队列分别填满八条，第九条诊断返回已丢弃且计一次，可靠 Poll 明确未提交、有限发送实际阻塞后恢复；源缓冲改写不改变副本。错误类型/方向、内核地址和 513 B 拒绝均不增加 dropped。短接收返回所需载荷 512 B，保留队头和原输出。

真实 TX 用 `ServiceTx + TxState` 消费，原 2 KiB 栈与 512 B 私有缓冲不变。UART ring 满后二十次尝试不继续出队，队列仍留六条；固定 SysTick 刺激只有观察到真实 TxReady 等待才开始排空，重用生产 RingBuf。九条可靠及八条诊断共 8704 B，前八条可靠后出现诊断，下一条可靠后继续剩余诊断；最终 UART 校验和 656384。然后 PONG/done 两条任务格式化记录分别验证普通/Log 纯载荷阻塞恢复，**这两条只验证复制交付，没有提交至 UART，不计入 8704 B**。

两 profile output 都为 started=20、granted=20、timed_out=0、failed=0、pending=0，切换 67；这组有限批次不代表 10,000 次输出压力。原 core 为 10024=10016+7+1，rpc 为 21=9+11+1，sender 为 29=27+2，uart 为 4=2+2，均 pending=0。切换 debug/release 分别为 core 20086/20062、rpc 51/50、sender 65/67、uart 12/12；原六个真实 SysTick 队列截止及信号握手保留，不外推为输出或 UART 精确截止矩阵。

### 18.2 失败保留与栈修正

首个 output debug 样本 `runs/qemu-mpu/20261024-003426-df766e/` 构建成功但运行 FAIL：pid=2，MemManage，CFSR=0x82，MMFAR=0x2001d80c，落在 TX guard。反汇编显示单个 consumer 的局部栈帧 1048 B，叠加调用链/现场后发生栈底写入。拆成短生命周期检查、批量发送和格式接收 helper，consumer 局部帧降为 32 B，bulk helper 为 552 B；没有把任务状态搬入内核或扩大栈/arena。

中间单项 `runs/qemu-mpu/20261024-003526-9cabe2/` 已通过，后续格式化源码并执行上表完整矩阵；不以该单项替代完整回归。首次宿主 `runs/host-tests/20261024-002933-b1bf09/` 为 132 次执行通过但提示 host 未登记 mpu cfg，后补登记及统计/ABI测试后采用最终 137 次样本。原样本、ELF 和日志均保留。

### 18.3 资源与剩余边界

F411 release .data=15760 B、.bss=12068 B，总计 27828 B；debug .data=15808 B、.bss=12160 B，总计 27968 B。channel owner 13268 B、COPIES 4100 B、UART owner 244 B，合计 17612 B（含包装），比 UART 批次增加 64 B 元数据；载荷仍为 11552+4096 B，四个驱动 rings 不变。不能从静态段或局部帧反汇编推导运行高水位、最坏嵌套 MSP 或微秒时限已满足。

最终证据复核入口为 `runs/mpu-output-audit/20261024-005000/audit.ps1`，输出同目录 summary.json、静态段/符号及失败/修正 TX 帧片段，并保存本批输入源码/文档快照及哈希；核验完整两套十一组 ELF、原始计数、宿主/调度、六项兼容与 F411 ELF/map，不覆盖历史失败。

中间审计 `runs/mpu-output-audit/20261024-004500/` 首次因将元数据变量命名为 PowerShell 只读变量 Host 而退出 1，原脚本及错误收据保留在该目录的 audit-attempt-1.ps1 与 audit-attempt-1-error.json；改名后审计通过。最终文档同步后在上面的独立目录重新复核，不覆盖中间样本，未改测试结果或执行固件。

完整 CNC STAT/任务诊断格式迁移、新操作剩余恶意/零长度/精确截止与超时矩阵、正常 TX/健康/Sender 循环、持续负载公平/无饥饿、真实 USART/PC Fake Bridge、F411、watchdog、运行栈/性能和 1 小时长稳均待验收。普通 APP/Bench 仍可信；本轮未烧录、板上状态未重新核验，不能把输出专项称为五任务已隔离或整体完成。

## 19. 控制健康与条件喂狗基础 2026-10-24

本批推进 R3b/N13，不关闭正常健康任务或整体五任务迁移。生产增加静态 HealthSpec、SVC 23-28、任务侧/平台门面，以及值复制的健康/trace/任务/列表快照。原 kernel 的复位/健康/watchdog 状态及旧算法提取到 `monitor.rs` 共用，保留可信旧接口，不另建影子 watchdog 计数或把业务状态搬入内核。

| 检查 | 样本目录 | 结果与边界 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-010630-93ecb0/` | 146 次执行 PASS、144 个不同测试体；新增 8 健康模型及 1 ABI 测试体 |
| MPU QEMU debug | `runs/qemu-mpu/20261024-010652-c88326/` | 十二组 PASS，保留原十一组 |
| MPU QEMU release | `runs/qemu-mpu/20261024-011040-9e6183/` | 同样十二组 PASS，新增 health 为测试设备 I/O，不验证物理 watchdog |
| 调度 release | `runs/qemu-scheduler/20261024-011246-contract-026e52/` | 13+1 PASS，contract_gaps=0 |
| 多板兼容 | `runs/regression/20261024_011342/` | 五板可信 APP/F411 Bench 六项 PASS、0 FAIL、2 SKIP，无硬件 smoke |
| F411 core release | `runs/build/20261024_011551_42d425_f411-nucleo_release_mpu-probe/` | 仅构建，不是 health 用例或正常 APP 验收 |
| F411 core debug | `runs/build/20261024_011710_7b3f74_f411-nucleo_debug_mpu-probe/` | 同样仅构建未烧录 |

命令使用各正式入口：宿主默认；MPU 默认及 `-Release`；调度 `-Mode contract -Release -WslDistribution Ubuntu-24.04`；多板 `-BuildMatrixSource BoardSpec -IncludeBench -SkipSmoke`；F411 `-Board f411-nucleo -Profile release` 和 `-Profile debug` 分别搭配 `-Mode mpu-probe -MpuCase core`。完整命令/工具版本见元数据；未执行 HIL 或烧录。QEMU-only health 不加入 build_board/run_mpu_hil 的 Native MpuCase。

### 19.1 授权、配置与实际裁决

HealthSpec 要求成员恰覆盖全部 Protected 任务、不含 Idle，每个成员有自心跳权限，只有指定 manager 有喂狗权限，启动心跳 1000 ms、watchdog Some(1500 ms) 或专用显式禁用。五种 QEMU 错误配置在 arena/任务/心跳/watchdog 发布前拒绝：缺失绑定、漏成员、错误 manager、非法心跳时长及额外喂狗角色；保持 arena 哨兵、任务缺席和 watchdog 未启动，然后合法配置可重试。宿主另测重复 Health、缺自心跳权限、非法 watchdog 时长及明确禁用配置。

Command/Health 两个实际非特权域使用生产服务。普通任务 feed 返回 Denied；健康角色的非法控制也 Denied。LED 三次合法操作、PWM 0/100 两次合法操作到达测试设备；LED action=3、PWM 101/256/u32::MAX 均不触及设备，任务不能通过大整数截断绕过范围检查。最终可信结果检查要求准确 3 次 LED、2 次 PWM、1 次 watchdog start 和 2 次 feed。

manager 第一次成功 feed 后睡眠超过 1000 tick，更新自己的心跳；命令任务仍在等待，心跳 stale。manager 伪造“替 pid=1 心跳”的请求因非空参数拒绝，命令任务仍 stale，已授权 feed 也返回 false 且计数仍为 1。随后命令任务自己恢复并更新心跳，manager 第二次 feed 成功。条件检查及驱动 feed 在同一临界区，最多检查 8 个 TCB，不扫描栈、不格式化日志。watchdog 计数沿用旧 u32 回绕，不将它标作饱和审计计数。

健康/trace/单任务/列表分别是 52/36/64/32 B 明确小端输出，无 TCB/SP/域地址。用例验证三任务列表含 Idle、两业务心跳、固定超时/复位原因、trace 只计两个业务创建、无效 pid/选择号和内核输出拒绝、有效长度之后的私有尾部不改写。宿主覆盖布尔/枚举/计数及栈记账错误；心跳年龄等于 timeout 仍新鲜，再增一 tick 过期，wrapping_sub 边界保留旧健康规则，不冒充严格等待的 D 当 tick 语义。

health 使用实际 SysTick、生产 TICKS 和调度器，reload 为 15999（其他专项为 1599999），使 1001 tick 的确定性健康年龄场景可执行；不设置 TICKS。**测试设备不模拟 watchdog 倒计时或复位**，所以未证明 1500 ms 真实复位、停止健康线程后的硬件行为或物理 LED/PWM。两 profile health 均 started=2、granted=2、timed_out=0、failed=0、pending=0，切换 55/13；快照扫描/执行速度使切换数不同，不把它换算成实机性能。

原 core/rpc/sender/uart/output 计数分别保持 10024=10016+7+1、21=9+11+1、29=27+2、4=2+2、20=20，全部 pending=0。六个 SysTick 队列截止及原握手压力保留，不能把本批两个同步等待外推成健康/设备压力次数。

### 19.2 失败样本与诊断修正

- 宿主 `runs/host-tests/20261024-005954-17d96e/` 保留 Cargo 101/E0689：测试参数的整数类型未明确，无法调用 to_le_bytes。补 u32 类型后通过；010231-828062 的 145 次是中间样本，后加心跳回绕测试，最终使用上表 146 次。
- 首个 health debug `runs/qemu-mpu/20261024-010238-f062d1/` 运行失败：非特权断言失败后，原 QEMU panic_handler 直接调用 semihosting，读取其内核 HSTDOUT 状态 0x20006cbc 再次 MemManage，遮盖了断言位置。这不是放宽内核 RAM 权限的理由。
- QEMU Thread panic 改为通过固定 PROBE_RESULT 上报源代码行号，不把 PanicInfo/fmt 回调交给内核。`runs/qemu-mpu/20261024-010344-dc92f6/` 随后明确 FAIL result=65625（0x10000+89），定位到 fixture 错误地预期 task_creates=3；Idle 在列表中存在但不发 APP 创建 trace，正确值为 2。修正 fixture 而不修改生产 trace 规则，未改映射/权限。
- 单项 `runs/qemu-mpu/20261024-010458-077c14/` 通过；后续冻结格式化后的源码执行最终完整十二组。上述原 ELF、日志、配置及哈希保留，不将中间单项当作全量通过。

### 19.3 静态资源与下一门槛

F411 core release .data=15772 B、.bss=12100 B，合计 27872 B；debug .data=15836 B、.bss=12160 B，合计 27996 B。原 channel/COPIES/UART owner 合计仍为 17612 B，载荷池 11552 B 与待发送载荷 4096 B 不变，无新增业务载荷池。HealthSpec 运行态符号在 debug 为 28 B，release 被优化拆成合计 16 B；monitor 与旧 kernel 共用状态而非各存一份。Probe 的未使用分支可被 GC/拆分，不能用这些数字代替最终五任务 APP 的全部运行存储预算。

`runs/mpu-health-audit/20261024-012000/audit.ps1` 复核源码、两套十二组 ELF、宿主/调度/兼容与 Native ELF/map、计数守恒和原失败，保存当前源码/文档快照、段/符号和原 panic 符号证据至同目录。所有产物独立于旧批次，不覆盖旧失败。

**快照的固定输出长度不是时延证明。** HealthRead/TaskDiagnostics 当前调用原 canary 栈扫描，仍需处理最坏扫描工作量、必要分批/缓存及 F411 100 us 服务/关中断预算；只有受控 feed 已避免扫描。设备不可用/启动故障、显式禁用的完整运行矩阵、恶意现场/缓冲区、正常五任务健康循环、持续压力、真实 UART/PC Fake Bridge、F411 watchdog 计时/复位、运行栈/性能和 1 小时长稳未验收。

本批未烧录、板上状态未重新核验。N13 和整体目标保持未关闭；只有 N01 已关闭，不由专用服务样本推导普通 APP 已隔离。

## 20. 受保护快照与有界栈采样 2026-10-24

本批移除受保护 HealthRead/TaskDiagnostics 的运行期全栈扫描：只读历史采样缓存，独立 SVC 29 每次最多 32 个 u32 volatile 栈读取，返回 32 B 进度/时间戳。可信旧接口继续直接扫描，不改变原语义；新门面未知记录返回 NotReady，不隐式全扫。HealthSpec 在可信启动提交期、任务运行/心跳/watchdog 启动前，以同一采样器完成预热；启动阶段和运行期时限分开。

| 检查 | 样本目录 | 结果与限制 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-014314-a1b368/` | 154 次执行 PASS、152 个不同测试体；新增 7 分步采样、1 ABI |
| MPU QEMU debug | `runs/qemu-mpu/20261024-014319-236c43/` | 十二组 PASS，扩充 health 而不删除原断言 |
| MPU QEMU release | `runs/qemu-mpu/20261024-014544-739cba/` | 同样十二组 PASS |
| 调度 release | `runs/qemu-scheduler/20261024-014939-contract-766d05/` | 13+1 PASS，contract_gaps=0 |
| 多板兼容 | `runs/regression/20261024_015042/` | 五板可信 APP/F411 Bench 六项 PASS、0 FAIL、2 SKIP，无硬件 smoke |
| F411 core release | `runs/build/20261024_015306_aee43a_f411-nucleo_release_mpu-probe/` | 仅构建，不是正常 APP 或 health 实机验收 |
| F411 core debug | `runs/build/20261024_015428_dbbdb6_f411-nucleo_debug_mpu-probe/` | 同样仅构建未烧录 |

入口与第 19 节相同：宿主/MPU 默认完整矩阵及 MPU `-Release`；调度 contract/release/Ubuntu-24.04；多板 BoardSpec/IncludeBench/SkipSmoke；F411 两 profile 分别使用 `-Mode mpu-probe -MpuCase core`。完整参数、工具和哈希见元数据，没有 HIL/烧录命令。

### 20.1 确切行为与观测语义

生产纯状态机每步只允许 32 次读取，保存总字数、游标、历史最小空闲前缀、最近完成轮 tick、饱和轮数和有效标志。内核固定 reader 从 TCB 可用栈取得范围，不读 guard、不接受用户 reader/地址/预算。缓存不保存用户对象借用；初始化/创建/删除/复用时清理，即使新任务占同一栈地址与大小也不继承旧数据。

宿主验证多步完成、实际读取上限、未知记录不伪装空闲、全空闲/零前缀边界、长度变更/空栈、轮数饱和与 32 B 编码。跨调用修改已扫描区域的测试明确展示：当前轮可能未发现，下一轮才能降低 free；写回 sentinel 不能抬高历史值。它不提供瞬时一致全栈快照或最坏峰值证明。

QEMU health 在正常装配前用同一槽位、同一 128 字栈创建/删除两次可信诊断任务；每次新记录未知，采样后与一次真实旧直接扫描相等，删除后不可读取。随后正常静态 HealthSpec 预热缓存，三个实际任务的快照可用。创建 trace 为四次（两次复用测试加两个 APP），Idle 仍不计入创建 trace，原 trace 规则不变。

非特权命令域通过真实 SVC 反复采样，每次返回 words_read<=32。它在自己的可用栈内写入一个受控 canary 标记，缓存最终降到 free=16，健康告警计数反映此值；恢复 sentinel 后缓存仍不回升。该受控标记不是实际调用链高水位测量，不改变 guard、arena 或帧布局。类型/非法 pid 拒绝保留。

独立 QEMU-only 计数器监视旧全扫描函数：最终可信结果检查要求始终只调用两次，恰为启动复用对照；所有受保护健康/任务查询和独立采样均未增加它。预热本身使用有界采样器多步完成，不计作旧函数；不能把该计数解释为启动没有读完整栈。该仪器不进入 Native 固件。

health 两 profile 仍 started=2、granted=2、timed_out=0、failed=0、pending=0，切换 40/13；合法 LED/PWM/start/feed 次数与第 19 节相同。core/rpc/sender/uart/output 仍分别为 10024=10016+7+1、21=9+11+1、29=27+2、4=2+2、20=20，均 pending=0；原六个 IRQ 截止和握手压力保留，不外推为采样压力或实机性能。

### 20.2 失败、资源与证据

首个 QEMU `runs/qemu-mpu/20261024-013914-02a67f/` 因条件属性直接放在赋值表达式上而编译失败 E0658。改用稳定 Rust 支持的条件块，保留原错误/哈希。单项 `20261024-014013-bc60a4` 随后通过；最终加入启动预热、格式化源码并采用上表完整矩阵，不以中间单项替代最终样本。

F411 release .data=15772 B、.bss=12300 B，合计 28072 B；debug .data=15836 B、.bss=12352 B，合计 28188 B。新增八槽采样 owner 含包装为 196 B，段差额还受对齐/保留影响；原传输 owner 17612 B、11552 B 池及 4096 B 待发送载荷不变。未扩大映射、栈、MSP 或业务容量，静态段不等于运行栈峰值。

证据复核入口 `runs/mpu-stack-audit/20261024-015800/audit.ps1` 保存当前源码/文档快照，核对两套十二组 ELF、宿主/调度/兼容、Native ELF/map、计数和原失败；同时复核新服务源码不调用旧直接扫描以及 196 B owner。保留所有历史样本，不覆写旧失败。

**尚未签收：** F411 100 us 服务/临界区与 20 ms 调度等待、实际采样周期/陈旧度/峰值覆盖、正常健康工作循环和五任务集成、完整新操作恶意/错误矩阵、真实设备/watchdog/协议/Fake Bridge、1 小时长稳。32 字结构上限不能替代微秒测试；启动预热、可信兼容全扫描与运行期受保护服务必须分项记录。

本批未烧录、板上状态未重新核验；N03/N13/N16/N22 及整体目标仍未关闭。

## 21. RX 统计复制协议 2026-10-24

本批推进待办 2.7 节第一项：生产任务侧 RX 统计协议/适配和私有计数递增辅助方法，未接入正常 RX/命令/健康循环。协议见 [RX 统计 RPC v1](RX_STATS_RPC_v1.md)；内核继续传输不透明载荷，不保存业务丢弃计数、不执行用户闭包。

| 检查 | 样本目录 | 结果与限制 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-022638-8de21e/` | 160 次执行 PASS、158 个不同测试体，新增 6 个 RX 统计用例 |
| MPU QEMU debug | `runs/qemu-mpu/20261024-022646-a8aab4/` | 十三组 PASS，保留原十二组，增加 rx-stats |
| MPU QEMU release | `runs/qemu-mpu/20261024-022918-72d4b1/` | 同样十三组 PASS |
| 调度 release | `runs/qemu-scheduler/20261024-023116-contract-e534cd/` | 13+1 PASS，contract_gaps=0 |
| 多板可信兼容 | `runs/regression/20261024_023154/` | 五板 APP/F411 Bench 六项 PASS、0 FAIL、2 SKIP，无硬件 smoke |
| F411 core release | `runs/build/20261024_023342_b39198_f411-nucleo_release_mpu-probe/` | 仅构建，不是 RX 统计或正常 APP 实机验收 |
| F411 core debug | `runs/build/20261024_023408_d2d4bc_f411-nucleo_debug_mpu-probe/` | 同样仅构建未烧录 |

执行复用默认宿主入口、默认 MPU 全矩阵及 `-Release`、调度 `-Mode contract -Release -WslDistribution Ubuntu-24.04`、多板 `-BuildMatrixSource BoardSpec -IncludeBench -SkipSmoke`；F411 两 profile 分别使用 `-Mode mpu-probe -MpuCase core`。完整命令、配置、工具和原始输出见各样本元数据。没有把新增 QEMU-only case 填入 Native/HIL 参数列表。

### 21.1 协议与实际断言

请求精确 4 B，回复精确 16 B，显式版本/保留位/成功与拒绝状态；仍使用 16/32 B、深度 2/2 的 96 B 冻结传输容量，不增加第三 RPC 服务、消息池或内核待发副本。Snapshot 不清零 RX 私有计数，两个 u32 全宽且饱和不回绕；旧可信 APP 计数实现不受本次更改。宿主验证坏编码、拒绝不伪装零统计、输出初始化和副本不可变。

QEMU 创建 RX/命令/健康三个实际私有 arena，优先级分别 2/1/4，在线程中确认非特权，使用生产 RpcSubmit/Accept/Reply/Wait 和新任务侧适配。RX 的丢弃计数由固定测试代码更新，不能据此宣称真实串口/组帧已迁移。

- 第一个提交返回 ID；再次提交 Busy，Poll NotReady 保留原 ID，随后有限回复超时 OutcomeUnknown。RX 稍后消费旧请求并把 StaleRequest 转为 Abandoned，继续服务。
- 命令的短回复缓冲保留原 8 B 哨兵和邮箱，所需长度为 24 B（8 B 头+16 B 业务）；命令暂不消费 3/2 快照时，健康先取得自己的 4/3 快照，之后命令仍取到旧副本，没有用共享 FIFO 互抢回复。
- 普通 QueueReceive 不可绕过 RPC 邮箱权限。五个坏请求覆盖未知 opcode、坏版本、空包、16 B 非法长度及非零保留位，返回业务 Rejected，RX 计数不变。
- 保留位坏请求提交后改写本域源缓冲，并经固定 ProbeScalar SVC 实际读回新值，防止 release 消除写入；服务器仍看到原坏副本。ProbeScalar 仅属验证配置，不是生产业务入口。
- 最后一个合法请求返回 4/3；RX 处理九个请求后停在普通 sleep，健康也停在 sleep，不留下 RPC/信号等待。两 profile 均 started=14、granted=12、timed_out=1、failed=1、cancelled=0、pending=0，switches=28，stale_replies=1；唯一 Failed 是受控短回复。

原 core/rpc/sender/uart/output/health 分别保持 10024=10016+7+1、21=9+11+1、29=27+2、4=2+2、20=20、2=2，全部 pending=0。原六个 IRQ 截止场景和 10,000 次信号握手未删除，不能把它们算作 RX 统计的完整 IRQ/压力矩阵。

### 21.2 原始失败与时钟边界

保留 `runs/qemu-mpu/20261024-022323-18d9f0/` 和 `20261024-022457-7a6907/` 两个 debug 失败，均在等待 READY 的 100 tick 预算到期后报告 result=65695；第二份另存可信任务现场，RX 仍为 Ready、runtime_ticks=86、无越权 fault，健康在 GO 等待。初版错误沿用了 health 专项的 16,000-cycle 快 tick，在未优化服务/断言执行量下夹具控制等待已到期。

将 rx-stats 恢复为其他非 health 专项通用的 1,600,000-cycle reload 后，`20261024-022538-80f849` 单项通过；最终加入实际源改写观测后，以上完整 debug/release 矩阵通过。没有改写 TICKS、放宽资源截止语义、修改产品时钟或扩栈；这是验证时钟配置修正，不是 F411 微秒性能修复或 100 ms 业务时限通过证明。旧失败不可改写成 PASS。

### 21.3 资源与剩余门槛

F411 core release .data=15772 B、.bss=12300 B，共 28072 B；debug 15836+12352=28188 B，与上一增量相同。业务协议未进入该 core 用例执行路径，链接 GC/静态段无增长不证明正常 RX/健康组合调用链已满足栈预算。原 11552 B 池、4096 B 待发载荷、17612 B 传输 owner 和 196 B 采样 owner 不变。

证据复核/快照入口为 `runs/mpu-rxstats-audit/20261024-023600/audit.ps1`，汇总 `summary.json` 核对源码输入、各 ELF/map、原始输出和完成计数，同时保留上述失败样本哈希。

**尚未签收：** 正常 RX 的组帧/统计请求公平调度，命令对 Sender/RX 两服务串行化，正常健康报告/诊断/采样循环，五任务装配、完整恶意/回复截止与实际 UART IRQ 矩阵，以及 F411 协议/Fake Bridge、watchdog、运行栈/微秒性能/1 小时长稳。N10/N13/N15/N16 及整体目标不关闭，保护 APP 守卫不变；本批未烧录，板上状态未重新核验。

## 22. 健康生产循环与有界诊断 2026-10-24

本批实现 [健康任务 v1](HEALTH_WORKER_v1.md) 的生产 cycle/run 与 ServiceIo，保留周期报告、积压简报及异常诊断，接入采样、RX 统计、自心跳和条件喂狗。仅专用保护域运行该入口，普通五任务 APP 尚未装配；其余控制线程不冒充正常 RX/命令/TX，Sender 未运行。

| 检查 | 样本目录 | 结果与限制 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-030246-8eacdd/` | 171 次执行 PASS、167 个不同测试体；新增 9 个循环测试体，另重复执行已有 2 个内部测试 |
| MPU QEMU debug | `runs/qemu-mpu/20261024-030257-77ad4a/` | 十四组 PASS，原十三组保留，新增 health-worker |
| MPU QEMU release | `runs/qemu-mpu/20261024-030536-1d73c0/` | 同样十四组 PASS |
| 调度 release | `runs/qemu-scheduler/20261024-030834-contract-204718/` | 13+1 PASS，contract_gaps=0 |
| 多板可信兼容 | `runs/regression/20261024_030947/` | 五板 APP/F411 Bench 六项 PASS、0 FAIL、2 SKIP，硬件 smoke 未执行 |
| F411 core release | `runs/build/20261024_031151_c872ad_f411-nucleo_release_mpu-probe/` | 仅构建，不运行本批健康循环或正常保护 APP |
| F411 core debug | `runs/build/20261024_031251_d8c24c_f411-nucleo_debug_mpu-probe/` | 同样仅构建未烧录 |

命令为默认宿主、默认 MPU 矩阵及 `-Release`、调度 `-Mode contract -Release -WslDistribution Ubuntu-24.04`、多板 `-BuildMatrixSource BoardSpec -IncludeBench -SkipSmoke`；F411 两 profile 使用 `-Mode mpu-probe -MpuCase core`。完整参数、工具和哈希取各目录元数据。MPU 宿主执行超时默认改为 60 秒，容纳多周期用例，不改变 guest 资源截止。

### 22.1 生产行为与观测

每轮 sleep 250 ms 后工作，5000 ms 到期报告、不追赶补发；每轮采样至多 8 步/256 个栈字、输出至多 4 条完整诊断，10000 ms 以上为采样陈旧。RX 提交/回复分别 100 ms 阻塞上限，前后及阶段之间刷新自身心跳；暂缺统计显示 unknown/缓存 unavailable，配置/协议错误 fail-stop。watchdog 仍由内核判定成员新鲜度，不信任用户 healthy 标志，也不因陈旧采样篡改既有喂狗条件。

宿主直接运行生产 cycle/格式化及真实 DTO，覆盖报告字段/单位/回绕、采样延续/轮转、分批、丢弃/饱和、暂缺与错误、身份变化清理及最大计数记录；不证明 CPU 权限或时延。

QEMU 运行真实 run + ServiceIo，四个任务在线程中确认非特权：命令/RX/TX/健康优先级 1/2/3/4。八条压力记录填满实际 Log 通道，首轮诊断允许计数丢弃，6000 tick 后恢复消费；命令队列保留 PING 触发简报，私有 canary 标记触发 stack warning。观察器要求见到原健康报告、health_sample 已知 5/未知 0/陈旧 0、任务简报及分批 health/trace/task 诊断；canary 标记不当作真实栈峰值。

第一次实际观察到正常 RX 统计报告后，固定信号暂停 RX 服务但保持其心跳；下一轮有限回复超时，报告 unknown，观察器再恢复 RX。服务器消费旧请求返回 Abandoned 后继续，后续报告恢复 3/2，stale_replies=1。业务计数由 fixture 更新，不是真实 UART 输入。

命令在 22000 tick 后停止心跳，观察器在 stale=1 报告后继续等待 750 tick，要求 watchdog_feeds 不增加，其余线程仍刷新心跳。设备 watchdog 仅统计调用，不倒计时/复位；不能把超过产品复位窗口的观察当作硬件正常行为。

两 profile 均 started=5、granted=4、timed_out=1、failed=0、pending=0；debug/release 分别在 tick=26503/25989 结束、切换 3261/3494、实际 feed 86/90，start=1、旧全扫描=0。这些是本样本计数，不是毫秒、WCET 或持续负载证明；实际 SysTick reload=79999，没有改写 TICKS。

### 22.2 原失败与栈修正

- 宿主 `runs/host-tests/20261024-024829-7805e6/` 因新测试未包含 wait 依赖的 domain 模块而 E0432、退出 101；补入生产模块后中间样本 024844-fcd347 通过，最终增加身份测试后以上表为准。
- QEMU `025241-a853b9`、`025457-6dae80`、`025620-d71a55` 均在 TX 首次选中时失败：保存 SP=0x2001dfb8 仍在有效范围，最后一份受界限检查的诊断记录 CONTROL/EXC_RETURN 被覆盖为 0x3f8。三者均位于 `runs/qemu-mpu/`。启动 register 局部帧 3688 B，叠加整体启动/预热链侵入 TX 栈顶部；提取授权构造为独立短生命周期函数后该帧降到 2080 B，没有增加 8 KiB MSP。
- `runs/qemu-mpu/20261024-025826-8dbd41/` 随后在健康栈底 0x2001b010 触发 CFSR=0x92。分离健康行/采样行/健康诊断/trace 格式化，将临时 DTO 改为任务内只读借用，避免保留互斥阶段的格式化帧；未增加 4064 B 可用栈。debug diagnostics 分派局部帧 1160→200 B，periodic 1444→536 B（健康行另 724 B），cycle 864→760 B。
- `runs/qemu-mpu/20261024-030015-d098f7/` 单项随后通过；最终增加观察计数和严格 Poll 错误核对，以完整矩阵为准。旧失败/ELF/哈希均保留。帧数字不含压栈寄存器和被调函数，不是完整最坏调用链或 MSP/任务峰值证明。

坏现场日志只在 QEMU fixture cfg 下存在，打印可信 TCB 边界，并仅在对齐且完整 40 B 前缀可读时读两个标量；不解除正常上下文检查，不给 Native 添加诊断旁路。坏栈/诊断失败完整矩阵仍属 N19。

### 22.3 资源、兼容与剩余门槛

HealthPrivate 为 ARM 624 B（此前 520 B），仍在原健康域数据区；栈/arena/guard 未扩大，其余状态和服务预算不变。F411 core release/debug 静态段仍为 28072/28188 B，传输 owner 17612 B、采样 owner 196 B；该 core 镜像链接 GC 不运行新循环，不能代替最终 APP 和实机运行栈验收。

原六个 SysTick 截止、10,000 次握手、上下文与故障断言保留。RPC 专项 debug 本次为 20=8+11+1，release 为 21=9+11+1；原 RPC 源码/断言未修改，accepted=17 和 stale_replies=26 仍由原路径核对。总计数只反映实际登记等待次数，不能从中推断某个立即/阻塞分支已覆盖；按操作/等待种类的确定性回复截止与阻塞矩阵继续未验收，不将旧计数当作新覆盖证明。

首个审计 `runs/mpu-worker-audit/20261024-031600/` 的词法检查把合法的 `&'static mut` 任务状态参数误判为可变全局声明，退出 1，脚本与 audit_failure.json 保留；这不是新的固件失败。改为检查声明位置并验证正反例后，证据与源码/文档快照由 `runs/mpu-worker-audit/20261024-031700/audit.ps1` 核验，保存 ELF/map、原始输出、分 profile 计数和原失败哈希，结果见同目录 summary.json。

**仍未签收：** 正常五任务装配、TX/完整 CNC STAT、Sender/RX/命令正常循环、真实来源/持续负载下采样周期和新鲜度、完整服务/IRQ/异常矩阵，以及 F411 UART/Fake Bridge/watchdog/运行栈/微秒性能/1 小时长稳。N13/N16/N22 与整体目标不关闭。未烧录，板上状态未重新核验。

## 23. TX 生产循环与一致 CNC STAT 2026-10-24

本批推进手册 R3a/R4c：生产 TX run/ServiceIo 使用单份私有记录、精确空间有限等待、自心跳及四次提交后 sleep；CNC STAT 从一个复制快照生成完整记录。规格见 [TX 与 CNC STAT v1](TX_WORKER_v1.md)。仅专用保护路径运行新循环，普通五任务 APP 仍保留编译守卫。

| 检查 | 样本目录 | 结果与限制 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-035623-957090/` | 187 次执行 PASS，182 个不同测试体；新增 TX 十项、CNC 输出五项，另重复执行已有内部测试 |
| MPU QEMU debug | `runs/qemu-mpu/20261024-035903-c7c253/` | 十五组 PASS，保留原十四组，增加 tx-worker |
| MPU QEMU release | `runs/qemu-mpu/20261024-040211-4d0e7f/` | 同样十五组 PASS |
| 调度 release | `runs/qemu-scheduler/20261024-040605-contract-8f9433/` | 13+1 PASS，contract_gaps=0 |
| 多板可信兼容 | `runs/regression/20261024_040808/` | 五板 APP/F411 Bench 六项 PASS、0 FAIL、2 SKIP，硬件 smoke 未执行 |
| F411 core release | `runs/build/20261024_041252_7615a6_f411-nucleo_release_mpu-probe/` | 仅构建，不运行本批 TX 循环 |
| F411 core debug | `runs/build/20261024_041318_5a802b_f411-nucleo_debug_mpu-probe/` | 同样仅构建未烧录 |

使用正式默认宿主、默认 MPU 矩阵及 `-Release`、调度 `-Mode contract -Release -WslDistribution Ubuntu-24.04`、多板 `-BuildMatrixSource BoardSpec -IncludeBench -SkipSmoke`；F411 两 profile 使用 `-Mode mpu-probe -MpuCase core`。完整参数/配置/工具/哈希见各样本元数据；新增 case 仅属于 QEMU，不填入 Native/HIL 列表。

### 23.1 生产行为与交错断言

TX 每轮前后刷新自心跳，空闲等待当前公平策略优先的通道，UART 背压时等待该条记录所需精确空间，两种等待均有限 20 ms；不可用时 sleep 20 ms，保留原记录。每四条实际提交 sleep 1 ms，不以 yield 或 readiness 提示当作低优先级进度保证。元数据在私有 PSP，载荷仅 TxPrivate.record 512 B 一份，没有第二份预取缓冲。

QEMU 使用固定测试 I/O，运行实际 TX run/ServiceIo、MPU/SVC/SysTick。Sender 域执行共用 cnc_rpc::dispatch，但不是正常 Sender 流式服务循环。命令经 RPC 加载两行、取快照、再清空作业；之后从旧复制快照格式化并排队，源缓冲再覆盖为 0xCC。测试 sink 以独立字面量逐字节核对 1780 B：1024 B 初始 ring、512 B 记录、R0-R6、D1、168 B 完整三行 CNC STAT、D2，再接 A0-A7、D3、R8。三行不被诊断插入，内容仍是两行作业，不受随后 Clear 影响。

首次实际观察 TX 空间等待后至少延后 25 tick 才允许 IRQ 排空，覆盖有限等待超时后的原记录重试。第二阶段实际 LogDrain 等待被 IRQ 观察到后，固定 CNC RX 字节才应答控制线程，随后先发 D3 再发 R8；不是只测队列预先填满。安静期超过 1000 tick 后 TX 心跳仍新鲜。QEMU 的 4096 B 捕获缓冲、控制通道及额外授权只在测试代码中，非生产载荷池/普通 APP 授权。

| 观测 | debug | release |
|---|---|---|
| started/granted/timed_out/failed/pending | 84/19/64/0/1 | 90/20/69/0/1 |
| 实际切换次数 | 303 | 367 |
| 首次空间等待/开始排空 tick | 340/365 | 204/229 |
| 栈总字/采样空闲低水位字 | 504/106 | 504/446 |
| 自身 heartbeat age/旧全扫描 | 16/0 | 16/0 |

cancelled 均为 0，等待守恒成立。结束时那一条 pending 是实际 pid=4、slot=0 的可靠接收等待，可信观察器核对其类型/身份及当时可获授；有限 20 ms 来自实际生产包装的 Wait::For，不是观察器另行读取 deadline 字段。不是放宽为任意残留，其他有限批次仍要求 pending=0。栈采样对应已观察使用 1592/232 B，非全调用链峰值、WCET 或最坏栈界证明，也未向 TX canary 写入测试峰值标记。

宿主覆盖零记录、登记窗口到达、精确长度、不可用保留、立即 readiness 不重置批次、越长 stage 拒绝、必要授权错误，以及 CNC 精确在线/离线文本、最大计数、所有短缓冲拒绝、尾部不变和不注入原始响应正文。在线三行、离线两行均为一条记录，含 CRLF 不超过 512 B；旧可信格式化实现不因本批改写。

### 23.2 原失败与公平等待修正

最初 idle 只等待可靠通道：即使已完成八条可靠、两队列暂空，等待窗口先来诊断再来第九条可靠，也会 stage 可靠而越过诊断。新增确定性宿主用例后，`runs/host-tests/20261024-035343-fd569e/` 退出 101，实际 Committed(Reliable)、预期 Committed(Diagnostic)，原失败保留。修正为等待 TxState.preferred_stream，保持原 8:1 策略及单缓冲，不增加 wait-any 或特权业务逻辑。

中间 `runs/qemu-mpu/20261024-034931-7cb9a9/` 十五组虽通过，原 tx-worker 只验证 1740 B，缺此空闲晚到场景，不能当作完整覆盖。新增实际诊断等待握手后单项 `20261024-035635-fe127b` 通过，最终以上表两 profile 矩阵为准。公平性针对新取记录；已 stage 的私有记录不撤回，两个队列观察不是原子事务，不宣称任意到达时刻的全局排序或持续负载无饥饿。

### 23.3 资源与未签收范围

F411 core release/debug 的 data+bss 为 28072/28188 B，传输 owner 17612 B、采样 owner 196 B，不新增内核载荷池；TxPrivate 516 B、2 KiB 栈和原 guard/arena 均未扩展。core 链接 GC 不运行新循环，只是兼容和资源观测，不等于新业务实机验收。源码/文档快照、ELF/map/原始日志、计数及原失败由 `runs/mpu-tx-audit/20261024-041800/audit.ps1` 核对，结果见同目录 summary.json。

原 core 六个 IRQ 截止、10,000 次握手、上下文及故障断言保留。RPC 本批两 profile 均 21=9+11+1、pending=0；health-worker 均 5=4+1、pending=0，feed=87/90、start=1、旧全扫描=0。这些附带次数不是新增逐操作阻塞覆盖或真实 watchdog 计时。

首个审计 `runs/mpu-tx-audit/20261024-041700/` 因源码词法检查误写为不存在的 WaitKey 枚举构造而退出 1，原脚本与 audit_failure.json 保留；这是审计检查错误，不是固件失败。改为核对实际结构体键和实时 eligibility 后在新目录执行，不放宽等待守恒或实际身份检查。

**仍未签收：** Sender/RX/命令正常循环、其余协议与 STAT 呈现及五任务装配、完整错误/IRQ/截止/诊断矩阵、持续 UART/日志负载与低优先级进度、F411 UART/PC Fake Bridge/watchdog/完整运行栈/微秒性能/1 小时长稳。N12/N16/N22 和整体目标不关闭；下一步是正常 Sender 循环与受控 SenderIo。未烧录，板上状态未重新核验。

## 24. Sender 生产循环与受控 IO 2026-10-24

本批交付 [Sender 正常循环 v1](SENDER_WORKER_v1.md) 的 run/cycle 和 ServiceIo。业务在 SenderPrivate/Engine 内执行，不访问旧可信 CORE/JOB；UART 行与 CR 一次提交，Bridge 完整记录经可靠队列交正常 TX。普通五任务 APP 仍未装配，编译守卫保留。

| 检查 | 样本目录 | 结果与限制 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-043637-07ee13/` | 198 次执行 PASS、192 个不同测试体；新增十个循环测试体，另重复执行已有 wait 内部测试 |
| MPU QEMU debug | `runs/qemu-mpu/20261024-043642-81e1d0/` | 十六组 PASS，原十五组及 sender-worker |
| MPU QEMU release | `runs/qemu-mpu/20261024-043916-61f81d/` | 同样十六组 PASS |
| 调度 release | `runs/qemu-scheduler/20261024-043937-contract-a3766a/` | 13+1 PASS，contract_gaps=0 |
| 多板可信兼容 | `runs/regression/20261024_043927/` | 五板 APP/F411 Bench 六项 PASS、0 FAIL、2 SKIP，无硬件 smoke |
| F411 core release | `runs/build/20261024_043704_dcb876_f411-nucleo_release_mpu-probe/` | 仅构建，不运行新 Sender 循环 |
| F411 core debug | `runs/build/20261024_043835_6a070f_f411-nucleo_debug_mpu-probe/` | 同样仅构建未烧录 |

正式入口为默认宿主、默认 MPU 矩阵及 `-Release`、调度 `-Mode contract -Release -WslDistribution Ubuntu-24.04`、多板 `-BuildMatrixSource BoardSpec -IncludeBench -SkipSmoke`，F411 两 profile 使用 `-Mode mpu-probe -MpuCase core`。完整参数、工具及源码/固件哈希取各样本元数据。Native/HIL 列表仍为原九组，新 sender-worker 仅 QEMU，不混写为 F411 新服务验收。

### 24.1 实际生产路径与断言

每轮最多四个 Poll 请求、两次 64 B UART RX，保留半行和超长恢复；随后执行原轮询/流送/ABORT/超时，每轮实际 sleep 10 ms，持续工作也不能无限循环。每个请求 dispatch 后才回复；StaleRequest 继续服务，禁止因客户端放弃而重执。必要权限/协议错误通过线程侧 fatal latch 停止，不能伪装背压。

QEMU 保留 Sender/命令/TX 优先级 5/1/3，在各自真实 arena 运行；只有 Sender/TX 是生产 run，命令是测试控制客户端。HealthSpec 管理者为测试命令线程，watchdog 明确禁用，没有普通 RX/健康业务。真实 SysTick reload=79999，无虚拟写 tick；固定 UART peer 不等于实际 USART/TXE 或 PC 串口 Fake Bridge。

启动门控 Sender 时先提交 BeginLoad，回复等待到期得到 OutcomeUnknown；放行后快照确认 loading，旧回复拒绝数为 1。真实服务继续 LOAD/END/START，经 CNC UART 发一次 reset、两条带 CR 的 G1 行，固定 IRQ 注入 banner、ACK 和 Idle，快照确认 sent/acked=2/2。

随后切 Bridge，填满真实可靠通道八槽才 StartNoReset；两次独立快照仍 sent/inflight=0/0，释放正常 TX 后才输出两条行。Pause/Resume、ACK/完成以及新作业 Abort、两次 Hold、reset/banner 均通过实际 RPC/ServiceIo，最后保持 Idle、作业一行、sent=0，不自动续发。

固定 sink 逐字节核对 144 B 独立字面量：F0-F7、LINE1/LINE2、RT3(21)/RT4(7E)、LINE5、RT6(21)/RT7(18)，不缺失、交织或重复。原始 CNC UART 两行另逐条核对，不将其算入 App 144 B。每种输出的序号在提交后才增加；初次 Bridge 编号为 1，原 UART 输出不消耗它。QEMU 捕获 256 B 与 wire 组帧 120 B 仅在 fixture，不新增生产池。

| 观测 | debug | release |
|---|---|---|
| started/granted/timed_out/failed/pending | 95/37/58/0/0 | 102/37/64/0/1 |
| cancelled/实际切换次数 | 0/400 | 0/501 |
| raw_lines/reset/App 字节 | 2/1/144 | 2/1/144 |
| idle_seen/exact/stale_replies | true/true/1 | true/true/1 |
| Sender 栈总字/采样空闲低水位字 | 2040/1100 | 2040/1696 |
| Sender 心跳 age | 61 | 7 |

安静运行超过 1000 tick 后 Sender/TX 心跳仍新鲜。最后高优先级采样可能让 TX 的有限等待到期；IRQ 曾观察实际 pid3/slot1 诊断接收等待。可信最终检查只允许 0 或唯一同键且当时 eligible 的等待：debug pending=0 正常，release pending=1 被核对；不能机械地要求任意观察时刻都 pending=1。原 tx-worker 自己的结束要求仍是唯一可靠等待，不因新增 case 放宽。等待守恒与原服务断言保留。

Sender 栈采样对应已观察使用 3760/1376 B，没有人为写 Sender canary 峰值。不是完整最坏调用链、MSP/任务峰值上界或微秒指标；每轮 sleep、有限批次也不证明五任务持续吞吐和无饥饿。

### 24.2 夹具失败与修正记录

以下目录均在 `runs/qemu-mpu/`，原 ELF、日志和 result 不改写：

- `20261024-042548-2058a4` 超时终止，stdout 只有启动行。补充 monitor 诊断记录 PC=__wfi、privileged Thread、CFSR/HFSR=0；夹具遗漏 PROBE_START，SysTick 尚未启动，各线程阻塞后停在 Idle。只是补测试时钟启动，不增加生产提权入口。
- `20261024-043035-24ebc8` 随后在命令栈底 0x20019000 触发 MemManage/CFSR=0x82。拆分 UART/Bridge/ABORT 阶段和回复断言临时值；debug command 局部帧 2128→56 B，unit 200→152 B，三个阶段为 488/920/504 B。未扩大 4 KiB 栈、guard、arena 或 MSP；局部帧数不含寄存器和被调函数，不是完整栈界。
- `20261024-043155-f6764b` 和 `20261024-043258-d32f82` 分别 result=65913/65923，原 64 B 业务输出已正确，但错误要求结束时一定 pending=1；高优先级采样/短睡眠使有限 TX 等待可能到期，不能把正常 pending=0 当泄漏。
- `20261024-043454-28b34c` 已捕获 144 B、线程业务断言通过（result=0），最终观察器仍拒绝：它检查可靠 slot0，而累计八条之后 TX 实际等待诊断 slot1。该原始日志未单列 exact，不能只据长度补称逐字节验收。改为观察实际优先通道，并在 IRQ 保存见过合法等待的事实、输出 exact 回执；最终非零等待仍严格核对身份/键/eligibility，没有把任意 residue 计作通过。
- `20261024-043606-e313c6` 单项通过，不替代上表最终 debug/release 全矩阵。

### 24.3 资源、旧回归与剩余边界

SenderPrivate 仍为 ARM 8940 B；作业 128 行/8192 B、120 B 归一化行、32 在途及原字节窗不变。生产缓冲仅在 Sender PSP；内核传输 owner 17612 B、采样 owner 196 B，F411 core data+bss 仍为 release28072/debug28188 B。core 的链接 GC 不执行新循环，不能冒充其 F411 栈或业务验证。

原 core 六个 SysTick 截止、10,000 次握手、基本/浮点上下文与故障不变；RPC 两 profile 21=9+11+1、pending=0，sender 专项29=27+2。health-worker 为5=4+1、feed86/90、旧全扫描0。tx-worker 精确1780 B及晚到诊断断言保留；本批附带计数为 debug84=17+66+1、release93=15+77+1，切换297/373、栈空闲116/442字，反映实际时序，不补称新增逐操作阻塞覆盖。

证据、源码/文档快照、ELF/map/原始输出、计数及保留的夹具失败由 `runs/mpu-senderworker-audit/20261024-044243/audit.ps1` 核对，结果见同目录 summary.json。未烧录，板上状态未重新核验。

**仍未签收：** 普通 RX/命令循环、两个 RPC 服务串行化、完整协议呈现、五任务组合与授权审查、服务/IRQ/异常/恶意现场矩阵、持续负载与 F411 UART/Fake Bridge/watchdog/完整运行栈/微秒性能/1 小时长稳。N10/N14/N21 及整体目标保持未关闭，下一批推进 RX/命令循环，不先删除保护 APP 守卫。

## 25. RX 生产循环与完整命令复制 2026-10-24

本批交付 [RX 正常循环 v1](RX_WORKER_v1.md)：实际 run/ServiceIo 将有界 UART 输入、私有组帧、完整命令复制、丢弃计数与统计服务接到同一线程事件序列，不访问 CMD_POOL 或旧跨域原子计数。普通命令循环和五任务 APP 尚未装配，保护编译守卫保留。

| 检查 | 样本目录 | 结果与限制 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-050008-70d715/` | 210 次执行 PASS、203 个不同测试体；新增十一项，另重复执行已有 wait 内部测试 |
| MPU QEMU debug | `runs/qemu-mpu/20261024-050040-240806/` | 十七组 PASS，原十六组及 rx-worker |
| MPU QEMU release | `runs/qemu-mpu/20261024-050350-a0a44f/` | 同样十七组 PASS |
| 调度 release | `runs/qemu-scheduler/20261024-050254-contract-c214ac/` | 13+1 PASS、contract_gaps=0 |
| 多板可信兼容 | `runs/regression/20261024_050401/` | 五板 APP/F411 Bench 六项 PASS、0 FAIL、2 SKIP，无硬件 smoke |
| F411 core release | `runs/build/20261024_050050_c92612_f411-nucleo_release_mpu-probe/` | 仅构建，不运行新 RX 循环 |
| F411 core debug | `runs/build/20261024_050244_59b230_f411-nucleo_debug_mpu-probe/` | 同样仅构建未烧录 |

正式入口为默认宿主、默认 MPU 矩阵及 `-Release`、调度 `-Mode contract -Release -WslDistribution Ubuntu-24.04`、多板 `-BuildMatrixSource BoardSpec -IncludeBench -SkipSmoke`，F411 两 profile 使用 `-Mode mpu-probe -MpuCase core`。参数、工具、配置和输入/固件哈希见各目录。Native/HIL 仍为原九组，新 rx-worker 仅 QEMU，不作为 F411 USART/错误 IRQ 验收。

### 25.1 生产逻辑与实际输入

LineAssembler 新增短借用接口，旧拥有副本 API 复用同一状态机，兼容原 ASCII/噪声过滤、CR/LF/空行和过长恢复。完成行借用在下一次组帧前即经 queue_send(Poll) 完整复制，不在 RX PSP 反复构造 192 B 完成行枚举。宿主保留旧明确协议断言，并以固定种子 10,000 字节对照两个 API；后者是适配一致性，不是独立 parser 或形式化证明。

每轮至多 64 B，输入前后各 Poll 处理一个统计请求，自心跳前后刷新；有输入也 sleep1 ms，空闲20 ms。队满只计 command_drops，必要错误不冒充队满。读取前/后观察错误计数；批次内错误位置未知时保守丢弃第一行到 LF，防止受损片段拼成合法命令。行丢弃固定诊断最佳努力复制到 Log，业务计数饱和不回绕。

QEMU 使用实际 RX run/ServiceIo，优先级 RX2/命令1/健康4；后两者是测试客户端，不是普通命令/健康业务。固定 UART 逐批输入 PING/ECHO、完整192 B、过长193 B及恢复行；随后十条命令填满八槽，确认 command_drops=2。再输入部分行、注入一个 UART rx_errors 变化及尾部，确认只恢复 PING、line_drops=2，并消费两条精确 ERR line_drop CRLF 日志。

持续输入阶段反复注入 CR，不增加命令或丢弃；两个客户端各串行完成八次统计，均为实际 RX 产生的 2/2 快照，不直接写 RxPrivate 计数。初始门控请求在客户端放弃后仍由生产服务器处理，StaleRequest=1，后续服务继续。输入由固定测试 I/O 产生，不是物理 USART、噪声恢复或 PC 串口压力。

| 观测 | debug | release |
|---|---|---|
| started/granted/timed_out/failed/pending | 27/26/1/0/0 | 27/26/1/0/0 |
| cancelled/实际切换次数 | 0/281 | 0/284 |
| continuous 输入字节/verified | 544/true | 544/true |
| stale_replies | 1 | 1 |
| RX 栈总字/采样空闲低水位字 | 504/68 | 504/390 |
| RX 心跳 age | 20 | 19 |

安静运行超过1000 tick后自心跳仍新鲜；无 UART ring overflow、错误计数为1、等待守恒且 pending=0。声明的544 B仅持续输入阶段，不混作整场 UART 总字节。统计客户端使用独立邮箱；尚未测试正常命令跨 Sender/RX 两个服务的串行化或完整五任务持续吞吐。

### 25.2 夹具边界与栈迭代

以下均在 `runs/qemu-mpu/`，原始 result、ELF（若构建产生）和日志不改写：

- `20261024-045102-ea4be1` debug 链接失败：把所有互斥 worker 夹具同时放入镜像，Flash 溢出10364 B。针对 rx-worker 仅编译自己的观察器，不改生产服务/512 KiB Flash/RAM、优化级别或能力断言。默认套件仍逐一执行全部17个ELF，不是删除旧用例。最终 RX debug 的 vector/text/rodata/data 四段合计258704 B，链接正常。
- `20261024-045237-c3a2e2` result=65825，测试客户端在有限 CNC 控制读取处失败。查源发现遗漏 UartWaitRx 授权；只给测试控制客户端补相应等待权限，不扩大生产 RX 的 Poll 授权，之后通过。
- `20261024-045329-beae6e` 单项通过，但 debug RX 历史空闲仅42字，继续收敛栈占用，没有把首次绿色样本当作充足余量。
- `20261024-045553-3c9e0f` 尝试把64 B暂存移入私有数据，状态为276 B，空闲仍42字；`20261024-045651-670d5a` 拆分统计辅助调用后余量反降到24字。两种实验均撤回，最终 RxPrivate212 B、统计适配与此前相同；这些中间绿色样本不作为当前布局/余量证明。
- 去除生产 run 不使用的 Step/统计 bool 返回元数据，保留所有行为检查点；`20261024-045832-647610` 空闲62字，`20261024-045932-db50a1` 为68字。最终以上表两profile完整矩阵为准。debug run/cycle/input 局部帧48/216/344→24/136/312 B；不含寄存器/被调函数，不能把差值相加推导最坏栈。

最终采样对应本样本已观察使用1744/456 B，未人为写入 RX canary 峰值。debug68字仅比既有64字告警阈值多4字，仍是整合/实机前的重要预算风险，不能据此关闭完整 MSP/异常/浮点与任务峰值余量验收。未扩大2 KiB栈、guard、arena或隐藏新业务缓冲进内核。

### 25.3 资源、兼容与未关闭项

RxPrivate212 B及其余五域类型/容量不变；载荷池37槽/11552 B、COPIES4096 B有效载荷不变，传输 owner17612 B、采样 owner196 B。F411 core release/debug data+bss28072/28188 B，仅构建且链接GC不运行新循环，不是实机或完整运行栈证据。

原core六个实际IRQ截止、10,000次握手、基本/浮点现场及故障断言保留；RPC两profile仍21=9+11+1，sender29=27+2。health-worker本批debug4=3+1、release5=4+1，feed86/90、旧全扫描0；tx-worker83=18+64+1/90=17+72+1、精确1780 B；sender-worker93=37+56/100=37+63、精确144 B、pending均0。附带等待次数受时序影响，不把立即/阻塞总数变化解释成新增逐操作覆盖或放宽专用断言。

当前源码/文档快照、ELF/map/原始日志、计数、Flash布局与保留实验由 `runs/mpu-rxworker-audit/20261024-050758/audit.ps1` 核对，结果见同目录summary.json。未烧录，板上状态未重新核验。

**仍未签收：** 命令正常循环、两RPC服务串行化、完整协议呈现、五任务装配/授权/持续负载、实际UART错误/流控/IRQ、恶意/截止/故障矩阵及F411 UART/Fake Bridge/watchdog/完整运行栈/微秒性能/1小时长稳。N15及整体目标保持未关闭；下一批推进正常命令循环，不先删除保护APP守卫。

## 26. 命令生产循环与五任务测试 IO 2026-10-24

此节补齐手册已引用的专用组合结果。生产命令 run/ServiceIo 复用原解析和业务协议，提供普通控制、完整 STAT/TASK、Sender/RX 两个 RPC 的串行调用和 Bridge 原始回应；输出背压只重试确定未提交的记录，不重执结果未知的业务。五个 worker 在原域和优先级 1/2/3/4/5 下实际运行，不用测试任务替代业务循环。

| 检查 | 已有样本 | 记录结果与范围 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-052807-a0c85e/` | 222 次执行、214 个不同测试体，退出码0；含真实命令分派/格式化/错误与重试测试 |
| MPU QEMU debug | `runs/qemu-mpu/20261024-053300-89856b/` | 18组 PASS，含 command-worker |
| MPU QEMU release | `runs/qemu-mpu/20261024-053637-49073e/` | 同样18组 PASS |
| 调度 release | `runs/qemu-scheduler/20261024-053041-contract-dee922/` | 13+1 PASS，contract_gaps=0 |
| 可信兼容构建 | `runs/regression/20261024_053323/` | 六项PASS、两项SKIP，无硬件smoke |
| F411 core release | `runs/build/20261024_052901_75d4cb_f411-nucleo_release_mpu-probe/` | 仅构建，不运行新增五任务循环 |
| F411 core debug | `runs/build/20261024_053031_8ba11e_f411-nucleo_debug_mpu-probe/` | 同样仅构建，不是普通保护 APP |

正式入口、实际命令及工具见各样本元数据；对应默认宿主、默认 MPU 矩阵及 `-Release`、调度 contract release、多板 BoardSpec/IncludeBench/SkipSmoke 和 F411 mpu-probe/core 两 profile。Native/HIL 参数仍为原九组，新增 command-worker 仅 QEMU。盘点复核宿主60个输入、QEMU各74个输入哈希与36个不可变ELF哈希相符，不将这些检查称为重新执行测试。

### 26.1 组合断言与观测

固定 UART peer 经实际 RX/命令/服务发送16条程序命令，另注入 Bridge ACK/Idle、CNC STAT 和 STAT。断言 PONG/ECHO、LED三次/PWM一次且值50、四种错误回复；完整两行 CNCOUT、三条原始回应的 OK、sent/acked=2/2及完成状态；CNC STAT 的数字 loading=0 与普通 STAT 的布尔 loading=false均保留。TASK 覆盖pid0-5，健康报告和采样报告实际由生产循环生成，full_scans=0。

| 观测 | debug | release |
|---|---|---|
| started/granted/timed_out/failed/cancelled/pending | 664/37/625/0/0/2 | 757/40/715/0/0/2 |
| 实际切换/程序步骤/TASK掩码 | 3204/16/63 | 4413/16/63 |
| App捕获字节/watchdog start/feed | 1756/1/28 | 1747/1/29 |
| 命令总栈字/历史空闲字/心跳age | 1016/178/17 | 1016/769/8 |
| RX总栈字/历史空闲字/心跳age | 504/72/5 | 504/404/12 |
| TX总栈字/历史空闲字/心跳age | 504/106/4 | 504/436/6 |
| 健康总栈字/历史空闲字/心跳age | 1016/176/211 | 1016/742/219 |
| Sender总栈字/历史空闲字/心跳age | 2040/1131/1 | 2040/1718/4 |

等待计数守恒；观察在至少7500逻辑tick且 quiet_waits 成立时结束，必须仅有两条仍eligible的等待：命令pid1/队列5接收、TX pid3/队列8或9接收。它们是正常活跃线程，不把任意pending残留放宽为通过。捕获总长度包含时间/计数文本，两个profile不同不等于丢记录；固定业务行和状态另作断言。

每入口确认非特权，12对象/七通道/两RPC仍按原容量安装；不增池、arena、任务栈或MSP。测试依赖 PROBE_START、固定pid和可信IRQ设备后端，不是普通启动；watchdog配置虽为1500ms，测试后端只统计调用，不模拟倒计时/复位。command-worker专用SysTick为160000cycles，其他用例配置不因此修改；这是逻辑交错测试，不是F411毫秒/微秒测量或PC串口Fake Bridge。

### 26.2 保留的失败与未关闭范围

`runs/qemu-mpu/20261024-052258-784d4c/` 原运行退出9，主机60秒外部时限内未等到最终7500tick检查；日志已到健康诊断，并观察命令历史空闲30字、stack_warn=1。result中的内部 timed_out=false不改变外部终止事实，也不能把该样本记PASS。拆分命令分派互斥临时值和格式化生命周期、调整专用测试SysTick后单项 `20261024-052602-10cc63` 通过；`20261024-052814-505a0c` 为增加 quiet_waits 最终条件前的18组中间样本，均不替代上表最终双profile。

历史低水位不是最坏调用链或完整异常余量；debug RX单项68字、组合72字仍须审查。F411 core链接GC不运行新循环，不能作为完整APP静态预算或运行栈证明。正常生产装配、全量逐操作/授权/缓冲/IRQ/上下文/诊断矩阵、持续负载与完整容量、F411实际UART/Fake Bridge/watchdog/栈/性能/1小时长稳均未签收；N15/N17/N21和整体目标不关闭。未烧录，板上状态未重新核验。

本版手册的文档/证据检查记录在 `runs/mpu-handbook-audit/20261024-v1_25-r2/`；该审查只验证已记录结果、哈希与手册结构，不等同于新的固件运行或硬件验收。首轮 `20261024-v1_25` 因审查脚本将兼容结果数组额外包装而误判计数，失败脚本/记录保留；原兼容矩阵六项PASS/两项SKIP不变，修正解析后以新目录复核。

## 27. 共享装配与动态任务身份 2026-10-24

本批交付[装配v1](PROTECTED_APP_BOOT_v1.md)：共享生产配置、五入口和可信镜像/身份/资源提交。普通images原型权限为0，五入口实际检查非特权Thread；配置不依赖固定pid。普通main、时钟/BSP和正式保护APP构建仍未接通，编译守卫保留。

| 检查 | 样本 | 结果与范围 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-055837-9b93db/` | 229次执行/219个不同测试体PASS；新增五个测试体，另重复执行已有message/wait内部测试 |
| MPU QEMU debug | `runs/qemu-mpu/20261024-055845-24a87e/` | 18组PASS，包括共享装配的command-worker |
| MPU QEMU release | `runs/qemu-mpu/20261024-060224-5c46cf/` | 同样18组PASS |
| 调度 release | `runs/qemu-scheduler/20261024-060134-contract-b1cbd4/` | 13+1 PASS，contract_gaps=0 |
| 多板可信兼容 | `runs/regression/20261024_060156/` | 五板APP/F411 Bench六项PASS、两项SKIP，无硬件smoke |
| F411 core release | `runs/build/20261024_055912_b61e1f_f411-nucleo_release_mpu-probe/` | 仅构建；data+bss15772+12300=28072 B |
| F411 core debug | `runs/build/20261024_055935_da02b4_f411-nucleo_debug_mpu-probe/` | 仅构建；data+bss15836+12352=28188 B |

命令为正式默认宿主、默认MPU及 `-Release`、调度 `-Mode contract -Release -WslDistribution Ubuntu-24.04`、多板 `-BuildMatrixSource BoardSpec -IncludeBench -SkipSmoke`，F411分别 `-Board f411-nucleo -Profile release/debug -Mode mpu-probe -MpuCase core`；参数、工具、输入与ELF哈希以各目录元数据为准。QEMU非本配置的镜像有未使用门面导出的编译警告，不影响实际退出码，未用隐藏警告代替验证。

### 27.1 身份与资源断言

宿主将1..7中五个不同槽的全部2520种有序分配逐一交给同一生产Manifest；按8个调用者、12个对象和27种策略操作核对精确授权/拒绝，未使用槽和Idle无权限。另核对两RPC实际server/client、健康唯一manager/全成员掩码与1500ms配置；0/重复/越界/极端ID在移位前拒绝。生产七通道实际配置到37槽/11552 B池，每个通道恰满/下一条拒绝不覆盖；这不是CPU隔离或完整ABI参数矩阵。

QEMU先建立无APP授权的可信保留任务pid1，APP经共享images/publish取得命令/RX/TX/健康/Sender=2/3/4/5/6。members=124、TASK掩码127、live=7/hb=5；额外可信任务与Idle不算保护成员。四入口直接用生产镜像，只有命令被可信fixture替换成PROBE_START包装，启动测试时钟后进入同一生产入口。正常镜像及其他四域不依赖PROBE权限。

固定peer仍经实际RX/命令/RPC/Sender/TX完成16条程序命令、两行Bridge/ACK、控制拒绝、完整CNC STAT/STAT/TASK；健康报告和known=7的采样报告实际生成。测试I/O、逻辑时钟、额外可信任务与计数型watchdog均不能外推为PC串口或实际硬件倒计时/复位。

| 观测 | debug | release |
|---|---|---|
| started/granted/timed_out/cancelled/failed/pending | 615/38/575/0/0/2 | 760/41/717/0/0/2 |
| 实际切换/程序步骤/App捕获字节 | 2769/16/1891 | 4348/16/1878 |
| LED/PWM次数及percent/watchdog start/feed | 3/1/50/1/27 | 3/1/50/1/29 |
| 命令总栈字/历史空闲字/心跳age | 1016/174/6 | 1016/752/1 |
| RX总栈字/历史空闲字/心跳age | 504/72/20 | 504/382/8 |
| TX总栈字/历史空闲字/心跳age | 504/106/20 | 504/436/6 |
| 健康总栈字/历史空闲字/心跳age | 1016/176/206 | 1016/742/216 |
| Sender总栈字/历史空闲字/心跳age | 2040/1131/3 | 2040/1718/5 |

等待守恒，末尾仍严格要求唯一命令pid2/队列5、TX pid4/队列8或9的两条eligible接收等待；不放宽任意残留。MSP底部0x2001e000的128 B哨兵在装配前设置，提交后及最终检查完整；它只是固定fixture观测，不是硬件guard或完整异常/最坏栈证明。debug RX单项仍68字、组合72字，风险未关闭。

### 27.2 原失败与栈收敛

以下均保留原result、ELF和日志，不覆盖为最终PASS：

- 宿主 `20261024-055436-9f2048` 编译失败，新增测试误读不存在的ChannelStats.depth；改为真正填满各通道并核对queued/下一次Full。`20261024-055454-5872dd` 是第一版配置通过样本，不替代最终输入；`20261024-055740-25bf89` 为接口拆分后测试仍引用policy字段的编译失败，已更新为同一策略实例。
- QEMU `20261024-055507-26c1be` 首次运行时TX pid4保存前缀CONTROL/EXC_RETURN=0/0，被原现场检查拒绝；新Manifest持有整个策略并多次经过Result搬移，debug启动调用链超出MSP，覆盖待启动现场。局部帧publish3392 B、Manifest::new2456 B、policy2576 B，另有调用者/内核帧，不能只看单个函数局部值判断是否满足8 KiB。
- `20261024-055626-e9c30e` 移出策略后仍失败，CONTROL/EXC_RETURN=4/0x7c；publish720 B、Manifest::new344 B、commit2324 B，Result/map_err临时副本仍随深层提交保留。没有放宽现场检查或改为只测release。
- 进一步让已验证TaskIds的元数据构造直接返回小值，commit用match取策略，结束不必要的副本生命周期。最终debug局部帧publish392 B、Manifest::new144 B、commit1260 B。未扩大MSP/arena/APP栈、删guard或缩容量；局部帧不含寄存器/被调函数，数值不直接当成完整峰值。
- `20261024-055721-faf752` 单项已通过，但保留任务使用128字测试栈导致自身旧告警；改为仅fixture的256字可信栈并增加MSP哨兵，最终以上表双profile全矩阵为准。五个APP栈、状态和内存布局未变，没有用增加业务栈掩盖风险。

源码/文档快照、当前输入/ELF/map/原始日志、身份与等待回执、原失败和反汇编帧记录由 `runs/mpu-boot-audit/20261024-060600/audit.ps1` 复核，结果见summary.json及frames.json。N02-N06/N17/N21与整体目标仍未关闭；正常register包装/首次时钟/main/BSP/构建身份、本装配的最后资源错误/重试、完整服务/现场/来源矩阵、持续负载/PSP/MSP和F411仍待验收。未烧录，板上状态未重新核验。

## 28. 首任务时钟与挂起异常交接 2026-10-24

本批将[首任务启动v1](FIRST_TASK_BOOT_v1.md)接到生产架构路径：发布前可取得启动准备值，BASEPRI覆盖选任务、安装MPU至PSP/CONTROL恢复；一次性SVC按固定意图启用已配置且停止的SysTick。旧start不接管时钟，不修改原运行期PendSV/时间片。五任务专用组合直接调用生产register和五入口，无PROBE包装或原型权限；普通板卡main/BSP/构建身份仍未开放。

| 检查 | 最终样本 | 结果与范围 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-063324-61056f/` | 235次执行/225个不同测试体PASS，新增六个启动配置测试体 |
| MPU QEMU debug | `runs/qemu-mpu/20261024-063331-c031e6/` | 19组PASS，新增boot-pending，原18组不删除 |
| MPU QEMU release | `runs/qemu-mpu/20261024-063702-e60acc/` | 同样19组PASS |
| 调度 release | `runs/qemu-scheduler/20261024-063352-contract-a52145/` | 13+1 PASS，contract_gaps=0 |
| 调度 debug | `runs/qemu-scheduler/20261024-063410-contract-08f13e/` | 同样13+1 PASS，contract_gaps=0 |
| 多板可信兼容 | `runs/regression/20261024_063419/` | 五板APP/F411 Bench六项PASS、两项SKIP，无硬件smoke |
| F411 core release | `runs/build/20261024_063342_53df8b_f411-nucleo_release_mpu-probe/` | 仅构建；data+bss15772+12300=28072 B |
| F411 core debug | `runs/build/20261024_063405_ba4739_f411-nucleo_debug_mpu-probe/` | 仅构建；data+bss15836+12360=28196 B |

正式入口为默认宿主、默认MPU及 `-Release`、调度 `-Mode contract` 两profile、多板 `-BuildMatrixSource BoardSpec -IncludeBench -SkipSmoke`、F411 `-Mode mpu-probe -MpuCase core` 两profile。参数、机器、工具与输入/ELF哈希取各元数据。Native/HIL MpuCase仍为原九组，新boot-pending仅QEMU；core链接GC不执行完整五任务，静态段不能当完整APP/运行栈预算。

### 28.1 配置、来源与真实pending验证

宿主覆盖全部优先级字节对，按官方分组位数规则对照3-8位有效优先级/PRIGROUP组合；拒绝仅子优先级不同的SVC、无抢占组、错误上下文/掩码、已运行counter/interrupt和非法reload。Unchanged不解释调用者时钟状态。此为纯校验，不证明CPU异常顺序。

boot-pending在真实SCB/CPU状态验证十次明确拒绝：启动前错误分组、错误SVC优先级、PRIMASK、BASEPRI、已运行counter、单独启用interrupt、零reload、重复准备八次；首次SysTick中的Handler和随后可信保留任务的PSP Thread各一次。两次正常取消恢复掩码，旧模式的取消不停止原有counter；没有给普通任务新的启动调用授权。真实FAULTMASK修改、带pending的异常取消及其他恶意现场仍未由本例覆盖。

准备在资源发布前取得；全生产register成功后实际设置SysTick/PendSV pending，固定短指令段后tick/切换仍0，两位仍在。首个PendSV必须观察到已验证启动SVC、BASEPRI=0、初始PSP和BootImage入口PC，且调度器pendsv_requests仍0，排除“初始pending丢失后靠阻塞/到期重新发起”的假通过。首个SysTick及运行期重新准备拒绝也必须出现；最终seen=7、rejections=10。两profile首次切换均观测tick3，但不将该值当契约或性能门槛。

command-worker/boot-pending都实际运行原五个worker，得到pid2-6/members124/TASK掩码127、16步命令/两行Bridge与ACK、完整STAT/健康报告、五任务心跳和MSP底部128 B哨兵。UART/控制/watchdog仍是固定测试后端，不是F411外设、PC串口或真实watchdog复位。

| 观测 | debug command | release command | debug boot-pending | release boot-pending |
|---|---|---|---|---|
| started/granted/timed_out/pending | 660/38/620/2 | 753/36/715/2 | 660/37/621/2 | 757/40/715/2 |
| cancelled/failed/切换 | 0/0/3184 | 0/0/4105 | 0/0/3189 | 0/0/4316 |
| App字节/watchdog feed | 1891/28 | 1881/29 | 1887/28 | 1878/29 |
| 命令历史空闲字 | 190 | 771 | 190 | 771 |
| RX历史空闲字 | 72 | 382 | 72 | 386 |
| TX历史空闲字 | 106 | 436 | 106 | 436 |
| 健康历史空闲字 | 176 | 754 | 176 | 750 |
| Sender历史空闲字 | 1131 | 1718 | 1131 | 1718 |

计数守恒；两条pending仍须匹配实际命令/TX及eligible键，不是任意残留放宽。所有历史空闲只是采样，debug RX单项仍68字；没有据此签收完整PSP/MSP峰值或F411时延。新启动元数据没有新增业务载荷池或改内存分区。

### 28.2 失败、重跑与适用范围

以下目录保留原result、ELF和日志，均在 `runs/qemu-mpu/`：

- `20261024-061718-b7369d` 首次直接调用register后，装配后MSP哨兵检查失败。原register的Result/map_err临时值局部帧1632 B；改为match后最终984 B。它证明触及底部保留哨兵，不能单凭此样本断言越过整个8 KiB边界。没有扩大栈、移除哨兵或放宽现场检查。
- `20261024-061856-81571f` command-worker通过，但boot-pending被“首个切换tick必须≤1”拒绝。该时间假设不能替代交接正确性；改用初始PSP/入口PC和零新增PendSV请求断言，验证更直接，不以“最终切换过”代替。
- `20261024-062224-a31cc0` 为中间双项通过，尚无最终分组/取消约束；`20261024-062356-9f71ae` 的全部19个原始标记虽通过，运行期间输入变更被正式入口判为failed/Source changed，整组无效，不用于当前候选。
- `20261024-062819-4210cd` 是分组校验加入前的完整debug通过快照；同阶段调度/构建/兼容记录只对旧源码有效。最终表格均在源码冻结后重跑，不拼接前一阶段结果。

源码/文档快照、38个ELF及map、原始日志/计数/启动回执、失败与帧值核对见 `runs/mpu-firstboot-audit/20261024-064100/audit.ps1`，结果在summary.json/frames.json。

**仍未签收：** 普通main/BSP/构建身份、装配失败专项、完整缓冲/授权/IRQ/恶意现场及首用FPU矩阵、完整PSP/MSP、持续负载/性能和F411。取消时已有PendSV的保护是fail-stop设计，不宣称故障恢复已验；QEMU只在默认有效分组和无抢占组的拒绝场景实测，不把宿主全分组组合当作全部硬件分组验证。N05/N06/N17/N18/N20及整体目标保持未关闭，只有N01关闭；未烧录，板上状态未重新核验。

## 29. 首次浮点状态与静态 FPU 权限 2026-10-24

本批按 N18/K06.3 新增裸入口测试，先复现首次使用泄漏，再实现 [浮点上下文 v1](FPU_CONTEXT_v1.md)。Domain::FPU 为静态硬件能力，默认五个 APP 域仍为 0；授权任务从 52-word 全初始化扩展现场启动，未授权基本任务由 CPACR 拒绝用户 FP 指令。首次启动恢复高 FP，PendSV 保存 PSP 意图；SVC/保存现场检查静态帧形状。未扩大 arena/栈/MSP/Flash、删除 guard 或降低业务容量，普通 APP 守卫保持。

| 检查 | 最终样本 | 结果与范围 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-071257-5a63f1/` | 239次执行/229个不同测试体PASS；四个新增测试体覆盖初始帧全部字段、短栈写前拒绝、CONTROL/返回格式及独立 FPU 权限 |
| MPU QEMU debug | `runs/qemu-mpu/20261024-072046-c64a2f/` | 22组PASS，保留原19组，增加fp-context/fp-denied/fp-revoked |
| MPU QEMU release | `runs/qemu-mpu/20261024-072456-47268a/` | 同样22组PASS |
| 调度 debug | `runs/qemu-scheduler/20261024-071247-contract-1f5e7f/` | 13+1 PASS，contract_gaps=0 |
| 调度 release | `runs/qemu-scheduler/20261024-071418-contract-9d6fad/` | 同样13+1 PASS |
| 多板可信兼容 | `runs/regression/20261024_071750/` | 五板APP/F411 Bench六项PASS、两项SKIP；无硬件smoke |
| F411 core release | `runs/build/20261024_071428_bd4ce3_f411-nucleo_release_mpu-probe/` | 仅构建；data+bss=15772+12300=28072 B |
| F411 core debug | `runs/build/20261024_071657_df03b1_f411-nucleo_debug_mpu-probe/` | 仅构建；data+bss=15836+12360=28196 B |

正式命令为默认宿主；默认MPU及 `-Release`；调度 `-Mode contract -WslDistribution Ubuntu-24.04` 两profile；多板 `-BuildMatrixSource BoardSpec -IncludeBench -SkipSmoke`；F411 `-Board f411-nucleo -Profile release/debug -Mode mpu-probe -MpuCase core`。完整命令、工具、源输入及ELF/map哈希以各元数据为准。新三个FP用例仅QEMU，不属于Native/HIL可选MpuCase。

### 29.1 红样本与实际缺口

`runs/qemu-mpu/20261024-070535-086113/` 在未修正的生产上下文路径运行 fp-context，结果为 FAIL，原ELF/哈希/日志保留：

- 首任务首次捕获 S16-S31 为可信启动的 `0x99101010..0x991F1F1F` 模式，初始33项有16项不符合全零要求；S0-S15/FPSCR在该路径为0，不能据此称全部寄存器都泄漏。
- 后续任务先等待真实 SysTick。其首次低16项为 IRQ 写入的 `0x99000000..`，高16项为前任务的 `0x11101010..`；共32项非零。控制寄存器从3变为7，说明旧路径是在任务第一次 FP 指令时才激活 FP 上下文。
- 这些捕获由裸入口和汇编在 Rust helper 前完成；不是使用跨域软件内存模拟，也不是只根据代码推测。原 core 的 S0/S16/FPSCR 保存恢复样本未覆盖此路径。

本次修正不是“换入基本任务时清零一次”。授权任务从第一次进入就具有 FP 扩展现场，硬件在 IRQ 进入/返回时也保存恢复其低 FP 状态；未授权任务不能执行 FP 指令。首次/后续初始化、正常保存恢复与硬件权限拒绝分别验证。

### 29.2 最终断言与业务回归

两profile的 fp-context 均确认：两个授权任务的首次33项全0，CONTROL前后为7；角色1/2分别完成65/64轮不同完整 S0-S31/FPSCR 模式，mismatches=0/status=0。第三个无FP任务保持CONTROL=3并完成64轮，实际经过阻塞SVC/PendSV和基本/扩展任务交替。第二个任务在首次捕获前确实等待可信 SysTick 低 FP 刺激；不是只有两个已使用 FP 的任务互换。

fp-denied 与 fp-revoked 均由真实指令触发 `CFSR=0x80000`（NOCP）、`CPACR=0x500000`（两协处理器仅特权）。前者pid1未完成初始化捕获；后者pid2故障前，pid1已完成干净合法捕获。UsageFault在此配置上升为HardFault，HFSR=0x40000000；地址有效标志未置位，不当作 MemManage 或伪造 MMFAR 验收。

command-worker/boot-pending 仍使用生产register/五入口，实际pid2-6、members124，无原型或FPU授权；MSP底部128 B哨兵完整，末尾恰两条eligible命令/TX接收等待。核心10,000握手、六个消息IRQ截止及既有调度断言均保留；不把它们算作新的完整UART/RPC竞争测试。RX debug单项68字、组合72字历史余量风险仍未关闭，低水位和哨兵不是最坏栈证明。

### 29.3 原失败、构建与证据边界

以下均保留原 `runs/qemu-mpu/` 目录，不覆盖为通过：

- `20261024-070449-cab48a`、`070511-b5ac71` 为夹具编译失败，分别是CBZ不能后跳、稳定Rust不支持Rust ABI裸函数；改成CMP/BEQ及C ABI裸入口。TaskSpec只把固定裸入口地址写入初始PC，不由Rust ABI调用它。
- `070750-d957d5` 在第一次切换拒绝保存CONTROL=5/EXC_RETURN=0xFFFFFFED。Handler读取SPSEL为0，新增检查要求的是Thread/PSP意图；PendSV现显式规范该位，不放宽特权或返回格式检查。
- `070918-1179ac` 为夹具误用Option pid的编译失败。`070941-4c3489` 的三个FP专项运行通过，但core debug链接超原512 KiB；`071407-10991c` 修正base夹具选择后，uart仍因互斥观察器合并超限。最终按具体case编译观察器，全部22个ELF分别执行；未增加Flash、改debug优化或删除服务断言。
- `071237-9e37e2` 的core通过，但kernel在原high函数序言VPUSH处提前NOCP，并未执行目标内核RAM访问。反汇编确认原因后，仅对包含该FP序言的旧专用actor显式授权FPU，保留原目标地址/故障位断言；没有给五个业务域默认开通FPU。
- `071646-e79fb5` 是22组debug通过的中间快照，随后统一build.rs缺省case并整理故障分支。最终debug/release已按表中冻结输入重跑，不拼接旧源码结果。

源码/文档快照、当前输入与ELF核对、FP回执和反汇编的复核入口为 `runs/mpu-fp-audit/20261024-fpu-v1-r3/audit.ps1`，结果取summary.json；各原始样本的输入哈希、ELF/map和完整输出保留在正式目录。原审计目录 `20261024-fpu-v1` 误用 PowerShell 只读 Host 变量，r2 对 JSON 数组额外包装导致总账解析失败，均保留 failed 记录；不把审计脚本失败改写成通过，也不据此推断固件运行失败。

**仍未签收：** 正常main/BSP/构建身份、装配失败专项、完整逐操作授权/缓冲/IRQ/恶意现场、整数指定模式/对齐/IRQ嵌套、完整PSP/MSP/性能及F411。FP授权任务多136 B现场必须进入预算，正常五域仍用基本帧；core GC静态段不能代替完整APP。N18及整体目标保持未关闭，只有N01关闭，未烧录，板上状态未重新核验。

## 30. 全清单启动预检与 RX 栈收敛 2026-10-24

本批复用生产五任务register和全资源清单，补代表性后端/末项失败无发布与修正重试；同时处理完整debug回归暴露的RX旧栈告警。固定预算仍为内核64 KiB、MSP8 KiB、任务arena56 KiB；五个APP栈、32 B guard、192 B命令、作业和传输池容量不变。普通保护APP守卫保留，测试设备不替代真实USART/IWDG。

### 30.1 原失败与实现边界

以下目录均在 `runs/qemu-mpu/`，保留原ELF、result和日志，不改写成通过：

- `20261024-074714-4ff90e` 在预期失败注入前创建可信保留任务即InvalidMemory；原singleton未保证8字节对齐。只为夹具增加显式对齐包装，保留256 words，五个APP栈不变。
- `20261024-074753-26e98b` 是实际红样本：两个UART和末项健康成员错误已拒绝，但watchdog未绑定直到提交后才触发“watchdog backend start failed after validated boot”。健康预检现经固定平台门面检查F411软件绑定；查询不启动/喂狗，缺失/不可借用/不支持时在发布前返回InvalidResource。
- 预检可用不保证真实硬件启动成功；后者仍属于提交内部不可恢复失败，停止启动而非返回可重试半配置。没有实现硬件故障回滚或域恢复，也没有向非特权线程开放后端注册。
- `20261024-075247-d9ccd9` 的完整23组debug尝试在boot-pending因RX历史空闲64字触发原告警而FAIL；末尾四组未执行，不能用前18组通过抵消。完整日志中的stack_warn=1及附加诊断保留。
- `20261024-080535-d58fd1` 四组表面通过，但RX单项余量仅60字，不能用作预算收敛结论。`20261024-074927-6f04a7` 是单boot-rollback通过，`20261024-080921-fa9bd9` 是后续四组debug专项通过，均不冒充全量双profile。

### 30.2 所有权、局部帧与确定性断言

64 B输入暂存移入RX自身arena，ARM RxPrivate由212 B增至276 B，仍在2 KiB非栈预算内；输入处理只解析本轮有效前缀。短读后残留的旧尾部和空读不重放，超64 B报告在解析前返回Protocol。宿主两项新增测试直接复用生产cycle，检查相同暂存地址、原尾部仍存在但不解析、退避与无额外命令/计数副作用。此为逻辑/生命周期验证，不是CPU隔离证明。

统计服务的显式match/let-else缩短错误路径临时值生命周期，RPC成功/Abandoned语义不变。对原075247和最终debug boot-pending反汇编核对：rx_worker::input的局部SP分配312→256 B，rx_stats::services::serve_one为256→200 B。两个数值都不含完整被调链、寄存器和异常现场，不能相加为PSP峰值证明；MSP底部128 B哨兵也不等于硬件guard或完整异常预算。

新boot-rollback的五次拒绝逐次核对全部14336个arena字、精确TCB/就绪链/timeout轮、trace、授权/claim/采样/等待、原BASEPRI和停止的SysTick。要求watchdog启动尝试0、控制副作用0；修正后不重置内核，生产register一次成功，全部资源提交后才出现五次TaskCreate，claim=3/start=1。随后同一五个生产worker完成原协议、两RPC、Bridge两行/ACK及健康报告。仅代表性配置失败，不是任意资源组合穷举。

### 30.3 本轮完整回归

| 检查 | 最终样本 | 结果与范围 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-081816-57a2b8/` | 241次执行/231个不同测试体PASS；新增两项私有暂存回归 |
| MPU QEMU debug | `runs/qemu-mpu/20261024-081806-4f8f9c/` | 完整23组PASS，含boot-rollback，原22组保留 |
| MPU QEMU release | `runs/qemu-mpu/20261024-082233-55cc0d/` | 同样23组PASS |
| 调度 debug | `runs/qemu-scheduler/20261024-081822-contract-b59795/` | 13+1 PASS，contract_gaps=0 |
| 调度 release | `runs/qemu-scheduler/20261024-081921-contract-ee1d17/` | 同样13+1 PASS |
| 多板可信兼容 | `runs/regression/20261024_082013/` | 五板release APP/F411 Bench六项PASS，两项SKIP；无硬件smoke |
| F411 core release | `runs/build/20261024_081833_3b2d0f_f411-nucleo_release_mpu-probe/` | 仅构建；data+bss=15772+12300=28072 B |
| F411 core debug | `runs/build/20261024_081911_a4aaae_f411-nucleo_debug_mpu-probe/` | 仅构建；data+bss=15836+12360=28196 B |

正式入口：默认宿主、默认MPU及 `-Release`；调度 `-Mode contract -WslDistribution Ubuntu-24.04` 两profile；多板 `-BuildMatrixSource BoardSpec -IncludeBench -SkipSmoke`；F411 `-Board f411-nucleo -Profile release/debug -Mode mpu-probe -MpuCase core`。详细命令/工具/输入和固件哈希取各元数据。兼容两项SKIP分别为默认禁用的F103 debug和显式SkipSmoke，不用于任何保护APP或硬件通过声明。native core的链接GC不运行全部五个worker，段合计不是完整APP预算。

| 用例 | debug等待 started/granted/timed_out/pending | release同口径 | RX历史空闲字 debug/release |
|---|---|---|---|
| rx-worker | 27/26/1/0 | 27/26/1/0 | 82/422 |
| command-worker | 660/37/621/2 | 758/40/716/2 | 86/400 |
| boot-pending | 662/37/623/2 | 760/42/716/2 | 86/390 |
| boot-rollback | 661/37/622/2 | 694/42/650/2 | 86/400 |

以上四项cancelled/failed均0、计数守恒。组合的两条pending仍须由原可信观察器核对命令/TX实际身份、对象和eligible接收状态；未放宽为任意残留。三个组合均保留16步业务、五任务心跳、MSP哨兵、原型权限0、full_scans0及watchdog start1/feed28或29。boot-pending的十次拒绝/seen7和初始pending交接继续通过；原FP初始全零/指定模式/NOCP、核心10000次握手和六个队列IRQ截止也保留，不当作新的完整设备竞争矩阵。

源码/文档快照、输入/ELF/map核对、结构化余量回执、局部帧与两类红样本复核入口为 `runs/mpu-preflight-audit/20261024-v1/audit.ps1`，判定取summary.json，帧值与回执分别取frames.json/receipts.json。原074714/074753/075247及中间专项均保留，不拼接为当前候选通过。

**本轮退出与剩余：** 手册2.12的候选离线基线收口有上述完整样本；不关闭N03/N13/N18/N20/N23或整体目标，只有N01关闭。完整PSP/MSP/异常嵌套和持续负载仍缺，RX短测余量没有转化为最坏界；普通main/BSP/构建身份、逐操作恶意/设备截止/故障矩阵、F411正常APP/真实UART/PC Fake Bridge/watchdog/性能/长稳继续待验收。未烧录，板上状态未重新核验。

## 31. 共享核心启动配置与显式 MPU 初始化 2026-10-24

本批把生产main内联的CPU配置移到共享架构实现，BSP仍负责真实时钟来源，kernel只提供固定门面。TickConfig确保核心周期可用非零24位reload表示，频率换算必须整除；configure_systick在配置写入前校验启动上下文/阶段/掩码、停止的counter/interrupt和实际分组，再设置SVC/PendSV/SysTick及三类故障使能。配置不启动时钟或清ICSR，prepare仍承担发布前屏蔽和一次性交接；详见[首任务启动第5节](FIRST_TASK_BOOT_v1.md#5-停止时钟配置与显式-mpu-初始化)。

生产main从BoardContext.sysclk_hz生成1000 Hz配置；可信兼容APP/Bench保留原时钟启用策略。MPU专用固件不再先启用再关闭时钟，改由可信入口显式初始化MPU，在probe注册之前取得Prepared、首次SVC启动时钟。初始化从镜像/各夹具移出，未添加任务侧回调或SVC操作；普通保护五任务main/构建配置仍未开放，不能把该核心路径称为正常APP启动验收。

### 31.1 原失败与新增断言

- `runs/qemu-mpu/20261024-083557-2bec16/` 是初始化位置调整后的首个FAIL：core在初始化后仍执行原“未初始化创建返回UnsupportedProtection”断言，实际返回InvalidMemory。该调用的栈不在保护域内，启用MPU后本就应返回InvalidMemory；原断言依赖的执行阶段被改变，不是CPU忽略保护。现把未初始化断言独立放在显式初始化前，其余创建检查在后，不删除或改弱原断言。
- `runs/qemu-mpu/20261024-083704-22830e/` 的core/boot-pending/fp-denied三项debug通过，只是九个base用例改用Prepared之前的中间专项；不拼接成最终全量。早期native release `20261024_083607_e1f490_f411-nucleo_release_mpu-probe` 也仅是中间构建，未烧录、不作当前运行证据。
- 新增四个宿主测试体覆盖周期2/16777216及相邻非法值，72/84/100/168 MHz等精确频率、零/非整除/超范围，配置使用目标优先级但仍检查真实时钟/掩码/上下文。宿主不写CPU寄存器，不能替代实际配置拒绝或CPU故障。
- boot-pending在真实寄存器上新增六次拒绝：无抢占组、PRIMASK、BASEPRI、counter已开、interrupt已开、持有Prepared；逐次检查CTRL有效位/LOAD/三种优先级/故障使能不变，修正后配置成功且仍停止，回执为 `BOOT_CONFIG_RESULT rejected=6 unchanged=true cycles=160000 stopped=true svc=0 faults=7`。原十次prepare拒绝、seen7及原始pending交接继续独立验收。COUNTFLAG读取语义及运行计数器自然推进不在“无配置写入”承诺内。
- QEMU现在启用UsageFault，与生产main一致。两种FP拒绝预期为exception6/CFSR0x80000/HFSR0、CPACR0x500000；旧报告中的exception3/强制HardFault只属于旧配置。有效地址标志仍未置位，不伪造MMFAR。

### 31.2 当前回归范围

| 检查 | 最终样本 | 结果与范围 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-083549-742afe/` | 245次执行/235个不同测试体PASS，新增四项核心配置测试 |
| MPU QEMU debug | `runs/qemu-mpu/20261024-083826-e9fa60/` | 完整23组PASS，未删除原用例 |
| MPU QEMU release | `runs/qemu-mpu/20261024-084304-12658f/` | 同样23组PASS |
| 调度 debug | `runs/qemu-scheduler/20261024-083837-contract-6784d3/` | 13+1 PASS，contract_gaps=0 |
| 调度 release | `runs/qemu-scheduler/20261024-084025-contract-f46c12/` | 同样13+1 PASS |
| 多板可信兼容 | `runs/regression/20261024_084015/` | 五板release APP/F411 Bench六项PASS，两项SKIP，无硬件smoke |
| F411 core release | `runs/build/20261024_083847_5b9f9b_f411-nucleo_release_mpu-probe/` | 仅构建；text114788 B，data+bss28072 B |
| F411 core debug | `runs/build/20261024_083714_b083a4_f411-nucleo_debug_mpu-probe/` | 仅构建；text380156 B，data+bss28196 B |

正式命令：默认宿主；默认MPU及 `-Release`；调度 `-Mode contract -WslDistribution Ubuntu-24.04` 两profile；多板 `-BuildMatrixSource BoardSpec -IncludeBench -SkipSmoke`；F411 `-Board f411-nucleo -Profile release/debug -Mode mpu-probe -MpuCase core`。工具、配置和输入/ELF/map哈希取各元数据。两项SKIP为默认禁用F103 debug和SkipSmoke，不记保护或实机通过。两种native ELF的Flash与静态RAM仍在冻结布局内，但链接GC没有运行完整五任务，不能替代APP资源报告。

boot-pending两profile都输出新增六次配置拒绝、原十次prepare拒绝及seen7，首次切换tick2只是观测值。core的六个IRQ截止实际使用相对deadline；提前在首次SVC启动时钟使绝对tick变化，原D-1/D/D+1及晚恢复/旧完成断言不变，10000次握手仍通过。FP首次全零/65、64轮指定模式和两种直接UsageFault拒绝保持。

三个组合仍为pid2-6/members124、16步真实业务、两RPC、Bridge/ACK、健康和MSP哨兵。等待按started/granted/timed_out/pending为debug command662/36/624/2、boot-pending663/37/624/2、boot-rollback667/38/627/2；release分别760/42/716/2、762/43/717/2、760/41/717/2。cancelled/failed均0，两条pending继续由原观察器核对具体eligible命令/TX接收，未放宽为任意残留。RX历史空闲按同顺序为debug78/86/86字、release422/398/400字；单项82/422字。低水位随路径变化，不能沿用上轮86字当固定保证，更不能用release掩盖debug完整预算缺口。

当前源码/文档快照、输入/ELF/map和原失败的复核入口为 `runs/mpu-coreboot-audit/20261024-v1/audit.ps1`，判定取summary.json，组合余量取receipts.json。本批未增加RAM/Flash映射、任务栈、服务容量或默认FPU/PROBE权限，不关闭N05/N06/N17/N18/N20及整体目标。

**仍待交付：** 普通main的五任务调用、BSP/正式保护APP身份、完整调用来源/恶意参数/IRQ/现场/故障矩阵、PSP/MSP预算、持续负载与F411正常APP/UART/Fake Bridge/watchdog/性能/长稳。正常可信APP/Bench在板上的新启动流程也仅编译未实机重验，不能用既有旧固件样本外推。只有N01关闭，未烧录，板上状态未重新核验。

## 32. 五域跨域读写完整 QEMU 矩阵 2026-10-24

本批新增QEMU-only domain-matrix，覆盖K02.2要求的5个源域×4个其他域×读/写，共40个独立进程样本。未修改生产内核/APP/MPU实现、链接布局、任务栈或冻结容量，也未开放普通保护APP。域索引按F411_DOMAINS的Sender/命令/健康/RX/TX顺序；每个进程都创建全部五域，实际pid为1-5、域权限均0。选定源任务使用夹具优先级0，其余四个为6，不冒充生产任务优先级或正常业务循环。

### 32.1 刺激、判定与计数口径

每个源任务的裸整数入口先在自身arena+0x100写入/读回独有标记，记录CONTROL和当前SP，然后直接LDR或STR访问目标arena+0x100。自身检查失败或越域指令意外成功均执行UDF，不输出成功。无编译器FP序言，无PROBE/FPU授权，不用软件范围检查拦截目标访存。

可信故障sink要求：全部五个实际身份/域存在，current_pid匹配源域，CONTROL=3、源SP在合法栈内，自身标记和其他四域原值正确；实际MemManage异常4、CFSR=0x82、MMFAR精确匹配目标；安全验证fault PSP后才读取PC，且PC等于选定LDR/STR标签。写故障后目标值必须未改变。独立归档审查再从ELF符号/反汇编核对PC与指令，而不只信任客体打印的expected_pc。

40行共享同一个domain-matrix ELF，每行通过可信启动的有界semihosting命令行选定索引并重新启动QEMU。无选择器/能力不满足即失败，不降级为软件权限模拟；不向任务开放主机接口。索引/解析的三个宿主测试检查40个参数恰覆盖20个有向关系各读/写一次，拒绝非法格式/范围；它们不是CPU隔离证明。命令行协议依据[Arm SYS_GET_CMDLINE](https://github.com/ARM-software/abi-aa/blob/main/semihosting/semihosting.rst)，原始参数、唯一id、结构化source/target/access和共享ELF哈希均记录于每行result。

默认入口保留原23组，增加1个矩阵组，因此为24个组、24个ELF和63次独立QEMU执行；不能说成63个不同固件或24个独立断言。矩阵按每profile各40次记录，不把第一次故障停机之后的未执行项算通过。旧映射撤销、guard/XN/内核/外设和业务/服务/IRQ/现场用例仍各自单列；本矩阵只验证这些代表性地址的CPU跨域关系，不证明全偏移、业务状态所有权、F411或故障恢复。

### 32.2 原失败与当前样本

`runs/qemu-mpu/20261024-085647-4c4c67/` 为真实FAIL：第0项已在目标LDR正确触发MemManage，地址/PC和其他域标记均正确，但夹具以非特权MRS PSP采集得到0，own_ok=false；完整40项因此只执行1项。当前fault帧及自身写读成功不能与“PSP未安装”混淆。改为直接MOV读取当前SP，仍保留合法栈范围检查，不授予特权或放宽断言；原ELF/result/log保留。指令与权限参考[ST Cortex-M4编程手册](https://www.st.com/resource/en/programming_manual/pm0214-stm32-cortexm4-mcus-and-mpus-programming-manual-stmicroelectronics.pdf)。

修正后的 `runs/qemu-mpu/20261024-085806-121f62/` 为debug矩阵专项40次通过，不等于原23组或双profile全量。当前完整样本如下，均由正式入口执行，不拼接中间专项：

| 本轮执行 | 样本 | 结果 |
|---|---|---|
| 宿主默认入口 | `runs/host-tests/20261024-085816-aa98fb/` | 248次执行/238个不同测试体PASS，含三个选择器测试 |
| MPU QEMU debug默认入口 | `runs/qemu-mpu/20261024-090022-663041/` | 24组/63次独立执行PASS，其中矩阵40次，24个ELF |
| MPU QEMU release默认入口 | `runs/qemu-mpu/20261024-090445-1d7ca1/` | 同样24组/63次PASS，其中矩阵40次，24个ELF |

两profile各20次读/20次写，全部源/目标组合无重复或遗漏。debug目标读/写PC为0x080232D6/0x080232DA，release为0x0800D8EA/0x0800D8EE；它们是对应ELF标签，不是跨版本固定地址。每行都要求own_ok/memory_ok/valid为true，CONTROL=3，实际源pid/栈与目标地址吻合，异常4/CFSR0x82/HFSR0/EXC_RETURN0xFFFFFFFD；不以单个PASS标记取代这些断言。

原23组仍执行，覆盖原业务/等待/IRQ截止/启动重试/首任务与FPU样本。Native/HIL列表不扩展。本轮仅改验证程序、测试入口及文档，因此调度双profile13+1、多板六项构建/两项SKIP与F411 core两profile使用报告31中的已有样本，并逐项复核其输入/ELF/map哈希仍匹配；**这些不是本轮重跑或实机结果**。未修改生产代码/布局不能外推未执行的保护APP或实际设备验收。

复核入口为 `runs/mpu-domain-audit/20261024-v1/audit.ps1`，判定取summary.json；matrix.json逐行列出80个实际矩阵样本的profile/关系/PC/地址/固件哈希，保存每profile反汇编、源码/文档快照和原失败。所有运行原始参数、stdout/stderr及退出码保留在正式目录。额外宿主首次 `20261024-085640-c1934f` 只属于格式整理前输入，以表中最终哈希为准。

**退出与剩余：** K02.2的专用QEMU读/写矩阵已有双profile证据，不关闭完整K02或N02/N14-N17。正常保护APP、F411跨域复验、真实业务所有权、完整逐操作/IRQ/现场/故障矩阵、PSP/MSP、持续负载/性能及长稳仍待交付；guard/XN/旧映射等不由本矩阵替代。只有N01关闭，普通APP守卫保留，未烧录，板上状态未重新核验。

## 33. 真实 BSP 五任务链接审计 2026-10-24

本批推进 N02/N03/N17/N23 的静态资源证据，不开放普通保护 APP。新增 F411 `mpu-layout` feature/正式构建模式，可信入口仅保留真实 BSP、五 worker、共享装配/核心启动和服务调用图后 WFI；不调用 BoardContext 初始化、不运行任务或 watchdog。它与 mpu-probe/Bench/uart-probe 互斥，元数据及报告明确不可运行/不可烧录；共享 Flash、64/56/8 KiB RAM 分区、五任务栈、32 B guard、权限和业务容量均不变。

### 33.1 链接与 ARM 布局结果

| 项目 | 样本 | 结果及边界 |
|---|---|---|
| 仅链接 release | `runs/build/20261024_092931_48215b_f411-nucleo_release_mpu-layout/` | text107600/data15696/bss12036 B；Flash 加载 123296 B，内核静态 RAM 27732 B |
| 仅链接 debug | `runs/build/20261024_093008_4a033e_f411-nucleo_debug_mpu-layout/` | text359452/data15760/bss12088 B；Flash 加载 375212 B，内核静态 RAM 27848 B |
| 专用 core release | `runs/build/20261024_093113_a1725d_f411-nucleo_release_mpu-probe/` | 正式入口仅构建；也是 stub 正向对照的普通可烧录类型，未实际烧录 |
| 专用 core debug | `runs/build/20261024_093216_1ecf0f_f411-nucleo_debug_mpu-probe/` | 正式入口仅构建，不计运行或实机通过 |
| 宿主 | `runs/host-tests/20261024-093306-f4bcc0/` | 248 次执行/238 个不同测试体 PASS |
| 五板可信 APP / F411 Bench | `runs/regression/20261024_093249/` | 六构建 PASS；F103 debug 默认禁用和 SkipSmoke 两项 SKIP；无硬件 smoke |

命令为 `build_board.ps1 -Board f411-nucleo -Profile release/debug -Mode mpu-layout`、同入口 `-Mode mpu-probe -MpuCase core`、默认宿主，以及 `run_multiboard_regression.ps1 -BuildMatrixSource BoardSpec -IncludeBench -SkipSmoke`。版本取 layout_report.tools；输入在编译前保存并在归档前重验，新增 board profile 加载器和报告脚本亦入清单。旧 `092316_c69ffc` 是提取器扩充前的中间链接样本，不作为最终脚本验收。

两 profile 均从 ELF 的 176 B、magic/version/count/record_words 固定描述提取：Sender/命令/健康/RX/TX 状态分别 8940/908/624/276/516 B，对齐分别 4/4/4/4/2 B；相同冻结域/栈/guard/权限均匹配。报告检查五入口、真实 BoardContext、共享 register/启动、COPIES/WAITS/SERVICES/通道及 USART1/2/故障符号，旧 CORE/JOB/CMD_POOL 不保留。原始符号、节表、size、rodata 和反汇编均保存，不只依据描述自报。

ALLOC 的 VMA 必须落在冻结 Flash 或内核 RAM，LOAD 的 LMA 必须落在 Flash；非零节的端点和地址跨度也检查，不能靠段字节总和掩盖地址越界/对齐空隙。当前两 profile 地址跨度恰与上述加载/静态量相同。通道 owner13268 B、COPIES4100 B、超时轮4104 B、任务表1060 B、App/CNC TX ring 各1040 B 等分别列入报告，不能将有效载荷量当 owner 全开销。

这些是根集强制保留后的静态结果：手工根集不等于未来正常 main 的完整图，raw state 不含域初始化头/对齐；动态 PSP/MSP、异常嵌套、运行峰值与时延均未验证。因此 `static_link_verified=true` 与 `complete_budget_verified=false` 同时保留，不关闭完整 N03 或 2.10 节。

### 33.2 非烧录与报告拒绝验证

完整成功样本：`runs/mpu-layout-audit/20261024-v1/checks-20261024-093559/summary.json`，复验脚本为同父目录 `checks.ps1`，参数是表中 release/debug layout 与 release core 的构建目录。原始命令、退出码、stdout/stderr 字节及解码日志、stub 哈希、修改后的 fixture 均保存。

- 三种拒绝：release/debug layout ELF 和无旁挂元数据的改名副本，均在正式 flash 入口报 `Link-only MPU layout artifact is not flashable`，stub 标记不存在。内嵌标记拒绝在任何探针调用和烧录目录创建之前，不依赖文件名或 sidecar；它是误操作防护，不是反篡改保证。
- 正向对照：普通 core ELF 到达编译的 probe-rs stub，参数包含 download、指定芯片和正确 ELF；stub 返回 193、写独立标记。隔离子进程 PATH 仅含已确认 stub、Windows 和 git，不调用真实 probe-rs；该对照证明不是所有固件都被拒绝，**不是一次真实烧录成功**。
- 六个配置拒绝：四个其他 board profile 不支持 layout、非 probe 的 MpuCase、混合 Mode 字符串。按指定错误和退出码判定，不把工具缺失或任意编译错误算通过；没有外推所有原始 Cargo feature 组合。
- 六个报告拒绝：缺失描述符、错误 magic、默认权限被改、状态对齐为3、状态恰占满数据区，以及少量 bss 移出内核 RAM。只改变生成副本；拒绝时无成功报告，原始 ELF 哈希不变。它们不是 CPU MPU 运行用例。

原验证器 FAIL 均保留：`checks-20261024-093202` 未透传 stub 退出码；`093333` 以连续 ValidateSet 单词判断被本地化换行打断；`093440` 的 async VoidTaskResult 污染 Capture 返回流；`093506` 汇总 generic list 数组转换失败。对应脚本/原始日志/FAILURE.md 保留，修正后 `093559` 从头全量重跑，不拼接早期样本。为防误解，相关 `runs/flash/20261024_093212`、`093344`、`093516`、`093609` 的 F411 目录标注仅 stub、无硬件；不能按目录名计为 HIL。

### 33.3 回归复用与剩余门槛

MPU QEMU debug/release 仍复用报告 32 的 `090022-663041` / `090445-1d7ca1`，每 profile 24组/63次；原调度复用 `083837-contract-6784d3` / `084025-contract-f46c12`，各13+1。分别重验 85/20 项实际输入、ELF 和原始结果，QEMU 独立 manifest/main 不编译本批 root main/layout 模块或构建/报告/烧录脚本；这些是有依据的复核复用，**本批没有重新执行 QEMU**。宿主与 native/兼容构建则是新执行，板级构建的 map 哈希另行核对，不能继续引用旧根构建清单作为本批结果。

总复核入口 `runs/mpu-layout-audit/20261024-v1/audit.ps1` 检查正式产物、成功/失败对照、输入和原始记录，并保存源码/文档快照；最终结论取 summary.json，不改写旧候选。普通保护 main/实际 BSP 执行、完整初始化与 PSP/MSP 预算、来源/操作/IRQ/现场/故障矩阵、持续进度/性能/长稳和 F411 仍待交付。只有 N01 关闭，普通 APP 守卫保留，未触碰硬件，板上状态未重新核验。

## 34. 五域初始化预算与常量规划 2026-10-24

本批推进 N02/N03 的域数据开销，不宣称完整资源或普通保护 APP 完成。生产 ImageLayout::for_state<T> 可在编译期执行；将非 const 的 Option 组合改为显式受检分支，域/栈、溢出、零尺寸及状态末端边界保持原契约。运行期 BootImage 仍调用同一实现，域描述不另写布局算法，也不执行 RAM 初始化或业务回调；未增加生产 unsafe、任务权限、映射或容量。

### 34.1 ARM 初始化数据闭合

描述 v2 为 336 B：16 B 头加五条各64 B记录。相对 v1 新增真实头地址/尺寸、状态起止、头前/状态前填充和数据已用/未用。描述由生产规划器的 const 结果生成，提取器独立检查 ARM 头8 B、对齐、末端不越栈及数据闭合，旧 v1 不按 v2 接受。完整地址与剩余工作见[资源预算 v1](MPU_RESOURCE_BUDGET_v1.md)。

两 profile 一致：头各8 B，两种填充均0，状态仍为8940/908/624/276/516 B；数据已用8948/916/632/284/524 B，未用15628/3180/3464/1764/1524 B。合计11304 B已用+25560 B未用=36864 B数据区；另有20480 B栈预留，其中含160 B guard，合计57344 B arena。数据未用量不是运行栈余量，不能挪给其他域或扩大栈。

### 34.2 新执行与复用范围

| 检查 | 样本 | 结果与边界 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-094740-57df20/` | 251次执行/241个不同测试体PASS；新增三个const/运行期一致、非零填充/恰满与非法配置测试体 |
| MPU QEMU debug | `runs/qemu-mpu/20261024-094840-a869ac/` | 完整24组/63次PASS，原用例不删减 |
| MPU QEMU release | `runs/qemu-mpu/20261024-095256-0a8817/` | 同样完整24组/63次PASS；本批为新执行，不沿用旧ImageLayout输入 |
| layout release | `runs/build/20261024_095037_303247_f411-nucleo_release_mpu-layout/` | text107760/data15696/bss12036 B；Flash加载123456 B，内核静态RAM27732 B |
| layout debug | `runs/build/20261024_095145_7d00e4_f411-nucleo_debug_mpu-layout/` | text358560/data15760/bss12088 B；Flash加载374320 B，内核静态RAM27848 B |
| F411 core release | `runs/build/20261024_095242_58e093_f411-nucleo_release_mpu-probe/` | 仅构建，text115160 B、data+bss28072 B |
| F411 core debug | `runs/build/20261024_095312_746e5b_f411-nucleo_debug_mpu-probe/` | 仅构建，text379104 B、data+bss28196 B |
| 可信兼容 | `runs/regression/20261024_095433/` | 五板release APP/F411 Bench六构建PASS；F103 debug默认禁用与SkipSmoke两项SKIP，无硬件smoke |

正式命令仍为默认宿主、默认MPU及 `-Release`、F411 `-Profile release/debug -Mode mpu-layout` 与 `-Mode mpu-probe -MpuCase core`、多板 `-BuildMatrixSource BoardSpec -IncludeBench -SkipSmoke`。工具/配置与输入、ELF/map哈希归各元数据。原调度双profile13+1复用 `083837-contract-6784d3` / `084025-contract-f46c12`，20项独立编译依赖未变且不编译image.rs，原始结果与ELF重新核对；本批未重跑原调度入口，不把复用写成新执行。

core仍有10000次真实握手、六种实际SysTick队列截止及旧完成拒绝；原基本/FP/CPU边界与40次有向域矩阵继续执行。三个组合保留共享生产五worker、动态身份、16步协议/两RPC/健康、指定等待守恒与MSP哨兵。debug RX单项历史空闲82字，三个组合均86字；release单项422字，组合均400字。它们是本样本观测，不是完整栈上界；不以本轮比旧样本略多的余量消除风险。

### 34.3 提取器与非烧录回归

`runs/mpu-image-layout-audit/20261024-v1/checks-20261024-095322/` 完整检查通过，复验入口为父目录checks.ps1：

- 三种layout ELF拒绝、一种普通core到达已核对路径stub的正向对照、六种board/模式拒绝保持；不调用真实探针。`runs/flash/20261024_095334_f411-nucleo/` 明确标注stub-only，退出193不是硬件下载结果。
- 报告拒绝扩为16项：原六项、错误版本及八个新增头/状态/填充/用量字段，以及实际旧v1 ELF。每项有精确拒绝原因，未生成成功报告；只修改新fixture，原始当前/历史ELF保持哈希。
- 两profile的状态描述、符号、map/节表与向量初始MSP交叉核对；另存当前ELF的 `layout.frames.txt` 与 `layout.disassembly.txt`，不把CFI的CFA偏移当作每函数或全调用链栈量。

### 34.4 原失败与未关闭项

`runs/build/20261024_094802_7e3ddb_f411-nucleo_release_mpu-layout/` 是编译FAIL：DomainRecord泛型调用生产规划器时遗漏T的static约束，E0310发生在链接前。保留原文件与输入，补显式约束，不扩大任何类型初始化能力。

`094824_adfe68` 是元数据验收FAIL：当时正式入口的实验参数使用stable LLVM开关，但读取实际ELF得到空StackSizes；提取器拒绝而不是把缺失记为0。原ELF/map、空JSON、命令、实验构建/报告脚本及输入均保留。实验参数现已移除，没有切换nightly、使用RUSTC_BOOTSTRAP或提供静默空表。Rust直接开关仍列在[不稳定选项emit-stack-sizes](https://doc.rust-lang.org/unstable-book/compiler-flags/emit-stack-sizes.html)，[LLVM llc](https://llvm.org/docs/CommandGuide/llc.html)对记录范围的说明也不能证明本次目标实际发出了数据。

最终按新运行ID重建/全量复验，未拼接失败结果。复核入口 `runs/mpu-image-layout-audit/20261024-v1/audit.ps1` 与seal.ps1保存当前/失败源码、固件/map、原始证据哈希及文档；结论取summary.json与seal.json。报告只新增 `initialized_data_layout_verified=true`，完整调用链/PSP/MSP、真实嵌套/运行峰值、普通main/BSP实际执行、其他服务/IRQ/现场/故障矩阵及F411/性能/长稳仍缺。只有N01关闭，普通保护APP守卫保留，未触碰硬件，板上状态未重新核验。

## 35. Thumb 调用栈证据提取 2026-10-24

本批仅修改开发侧工具/脚本，不修改固件源码、编译器、优化等级、权限、栈/guard、映射或容量。正式 `mpu-layout -StackAuditPython <exe>` 在链接后使用pyelftools读取ELF、Capstone解码Thumb，并保留逐PC的调用/栈变化/未解点；不执行ELF、不模拟MPU、不调用真实探针。依赖安装在runs/tooling独立环境，Windows wheel哈希固定，模型和严格边界见[调用栈审查v1](STACK_AUDIT_v1.md)。

### 35.1 两 profile 的实际结果

| Profile | 样本 | 有尺寸函数 | 无局部提取缺口的函数 | 已提取调用边 | 入口 / 普通链有限上界 |
|---|---|---|---|---|---|
| release | `runs/build/20261024_101948_538e98_f411-nucleo_release_mpu-layout/` | 255 | 101 | 1249 | 17 / 0 |
| debug | `runs/build/20261024_102031_24baf2_f411-nucleo_debug_mpu-layout/` | 3292 | 2849 | 7860 | 17 / 0 |

局部可分析计数不是完整预算完成率。17入口全部仍为null，不把未知目标或环算0。PendSV因符号缺size而单列missing_sized_function_extent，不按相邻符号猜边界；其余间接调用/内部入口、跳转表、保守SP合流、未建模SP/跨栈、noreturn终结等继续留缺口。提取器的出界/非零SP返回等诊断可能来自保守假路径或未支持形式，不据此宣布内核存在实测损坏。

调用边保留调用点仍活跃的调用者字节，不以最大单函数代替整链；已还原SP的尾跳不重复叠旧帧。常量间接目标仅从只读ELF节传播，可写RAM指针不当常量。SVC/架构事件单列，不把Handler/MSP和CPU异常帧混入普通PSP链；三个完整验证位始终false，status=evidence_extracted不等于栈预算PASS。

两ELF哈希与报告34对应profile逐字节相同，Flash/RAM及v2初始化布局也不变；新增的roots/labels/graph JSON、stdout/stderr和图哈希归layout报告，不改变固件。默认不传参数的 `runs/build/20261024_102731_188138_f411-nucleo_release_mpu-layout/` 另验stack_evidence=null，不暗示已提取。

### 35.2 宿主、配置和兼容回归

- 正式宿主 `runs/host-tests/20261024-102241-28b5d0/`：原Rust251次执行/241个不同测试体PASS，另有26个Python工具用例PASS，计数分列。GNU ARM fixture只组装/链接，没有执行机器码。覆盖活跃调用者相加、尾跳、literal/可写指针、别名、frame pointer/VFP、条件/IT、递归/增长、坏指令/入口/尺寸、SVC/跨栈、版本漂移、步数耗尽与拒绝覆盖原证据。此前101745的21项、101940的24项只属于中间版本，不与最终拼接。
- `runs/regression/20261024_102250/`：五板release可信APP/F411 Bench六构建PASS，两项SKIP为默认禁用F103 debug与SkipSmoke，无硬件smoke。
- F411 core release/debug `runs/build/20261024_102539_7df9cb_f411-nucleo_release_mpu-probe/`、`20261024_102709_337d89_f411-nucleo_debug_mpu-probe/` 仅构建，不计运行/实机通过。
- `runs/mpu-callgraph-audit/20261024-v1/checks-20261024-102741/` 完整通过原三种layout拒绝、一普通core到达stub正向对照、六配置和16报告拒绝；`parameters/results.json` 另验新增参数错误mode/不存在Python两种拒绝。stub-only目录 `runs/flash/20261024_102752_f411-nucleo/` 不计硬件下载。
- 依赖安装原文 `runs/tooling/stack-audit-py312/install.json` 保存Python环境和两个wheel来源/哈希，与锁文件核对；模块版本漂移会拒绝。未改全局Anaconda包，不使用RUSTC_BOOTSTRAP/nightly替代本编译器预算。

本批正式命令为宿主和F411 layout两profile显式 `-StackAuditPython runs/tooling/stack-audit-py312/Scripts/python.exe`；普通layout/core构建及多板使用原正式入口。精确命令/输入/工具/固件/map哈希取各元数据。MPU QEMU复用报告34的094840-a869ac/095256-0a8817，各24组/63次；调度复用083837-contract-6784d3/084025-contract-f46c12，各13+1。分别核对85/20项独立依赖、ELF和原始结果仍匹配，**本批未新运行QEMU**，也不将26个静态用例计作CPU隔离测试。

### 35.3 交付与下一步

复核入口 `runs/mpu-callgraph-audit/20261024-v1/audit.ps1` 与seal.ps1核对源码、依赖安装、图/ELF/map、原始回归和未变固件，保存快照与triage.json逐入口未解点；结论取summary.json/seal.json。工具通过回归不构成对分析器或OS的形式化证明。

下一步先补PendSV等汇编边界及模型真实形式的正反例，再给noreturn、跳转表索引、间接目标和递归可追溯依据，最后结合实际IRQ/FP嵌套、普通main、运行水位与F411签收。完整调用链、PSP/MSP和其他服务/故障/持续业务/性能门槛仍未满足；只有N01关闭，普通保护APP守卫保留，未触碰硬件，板上状态未重新核验。

## 36. 汇编边界与 noreturn 调用链 2026-10-24

本批生产源码仅为PendSV与SVCall_Handler追加两条size元数据，不改启动/保存恢复指令、权限、映射、栈/guard、业务容量或编译优化。独立比较报告35与本批两profile的已分配节地址/尺寸/属性和内容，并核对三份汇编中八个具名入口：PendSV由零尺寸补为76 B，SVCall_Handler由零尺寸补为90 B，与SVCall共用边界。这里的字节数是代码长度，不是栈量。ELF整体哈希因元数据改变，不能写成ELF逐字节相同；代码片段对比不从旧零尺寸符号或相邻符号推导预算。

### 36.1 条件普通链与剩余缺口

提取器读取嵌入DWARF，仅接受同时具有直接DW_AT_noreturn=true、具体low_pc和匹配有尺寸ELF函数名字的定义，保存CU/DIE出处。只去掉调用后的正常落空，保留调用边、调用者活跃栈和被调函数全部成本；没有调试信息、只有声明或不能匹配的记录不猜测。SVC/BKPT返回续行不套用此规则。ADDW/SUBW立即数栈调整新增模型支持，工具回归仍不能视为分析器形式化证明。

| Profile | 链接审计样本 | 有尺寸函数 | 具体noreturn契约 | 无局部缺口函数 | 调用边 | 17入口中有限普通链 |
|---|---|---|---|---|---|---|
| release | `runs/build/20261024_104650_e832c3_f411-nucleo_release_mpu-layout/` | 256 | 44 | 183 | 1248 | 3 |
| debug | `runs/build/20261024_104909_39975c_f411-nucleo_debug_mpu-layout/` | 3293 | 66 | 3050 | 7857 | 1 |

release条件值为RX普通软件链368 B、kernel::init 72 B、链接审计Reset 80 B；debug仅链接审计Reset 160 B。Reset只进入本配置保留根集后停留的路径，不是正常APP启动预算；kernel::init单函数入口也不代表整个启动。RX还包含独立记录的异常事件，不含完整CPU异常/IRQ/浮点/MSP成本，不能加一个固定基本帧便签收。PendSV现在可解析并遍历14个可达函数，但跨栈写等三个缺口仍使普通链为null。所有full_call_chain/interrupt_nesting/complete_budget验证位继续false，局部比例不是预算完成率，保守诊断不是已确认内核bug。

### 36.2 新执行的正式回归

| 检查 | 样本 | 结果及范围 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-104551-f7965d/` | Rust251次执行/241个不同测试体PASS；Python31项PASS，计数分列 |
| MPU QEMU debug | `runs/qemu-mpu/20261024-104630-f5b42e/` | 完整24组/63次独立执行PASS |
| MPU QEMU release | `runs/qemu-mpu/20261024-105410-4dd993/` | 完整24组/63次独立执行PASS |
| 原调度debug | `runs/qemu-scheduler/20261024-104640-contract-395e74/` | 13确定性+1真实闭环PASS，contract_gaps=0 |
| 原调度release | `runs/qemu-scheduler/20261024-104919-contract-036a21/` | 同样13+1 PASS，contract_gaps=0 |
| native core release | `runs/build/20261024_105343_a6323a_f411-nucleo_release_mpu-probe/` | 仅构建，不计运行或实机 |
| native core debug | `runs/build/20261024_105542_33e301_f411-nucleo_debug_mpu-probe/` | 仅构建，不计运行或实机 |
| 默认layout | `runs/build/20261024_105924_1d1cb8_f411-nucleo_release_mpu-layout/` | 不传Python参数，stack_evidence=null，仍不可运行/烧录 |
| 可信兼容 | `runs/regression/20261024_105702/` | 五板release APP/F411 Bench六构建PASS；默认禁用F103 debug与SkipSmoke两项SKIP，无硬件smoke |

正式命令为宿主及两profile的layout显式传StackAuditPython，MPU完整默认套件及-Release，调度contract双profile，native core双profile与多板BoardSpec/IncludeBench/SkipSmoke。精确命令、工具、输入、ELF/map哈希取各元数据。本批汇编源码已变化，MPU和调度均重新执行，不复用旧输入PASS。原10000次信号握手、六队列SysTick截止、40跨域故障及FP/启动/回滚/真实worker组合不删减；这些仍不代替正常APP、真实UART或F411验收。

Python在原26项外新增宽立即数、具体noreturn保持被调成本、去调试信息不猜测、普通返回不误剪和DIE/符号对应五项。GNU ARM汇编及GCC C/DWARF fixture仅编译/链接，不执行机器码；工具命令和版本保留tools.json，依赖继续使用runs/tooling独立环境及固定wheel哈希。

### 36.3 原失败、非烧录检查与交付边界

`runs/host-tests/20261024-104527-25aa54/` 是提取器回归FAIL：noreturn分支条件误放SVC处理位置，setUpClass遇到未定义target，Python零测试体执行/一错误；Rust部分仍251/241通过。保留当时提取器、测试源码、输入哈希和原始记录，修正分支位置后以新ID全量重跑31项，不改写失败为通过，也不把它记成固件故障。

`runs/mpu-asm-boundary-audit/20261024-v1/checks-20261024-105713/` 完整通过三layout烧录拒绝、一普通core到达已核验probe stub的正向对照、六配置拒绝和16报告字段/版本/越界拒绝。`runs/flash/20261024_105725_f411-nucleo/` 明确stub-only，退出193不是下载成功；未调用真实探针、串口或烧录。

父目录compare.py/sections.json独立核对节与汇编片段，contracts.py/contracts.json按CU/DIE和ELF符号重验44/66条契约。audit.ps1/seal.ps1复核正式产物/原失败、完整输入、map/向量、源码文档快照与证据哈希；最终判定取summary.json/seal.json。手册补当前顺序、单项执行路径和逐项验收入口，不改写历史失败。

只有N01关闭。完整PSP/MSP、真实IRQ/FP嵌套、间接目标/控制流、普通main/BSP实际执行、完整服务/来源/现场/故障矩阵、持续业务/性能/长稳和F411仍待交付。普通保护APP守卫保留，未触碰硬件，板上状态未重新核验；不能宣布原生MPU五任务整体完成。

## 37. SP 写回与有界表分派 2026-10-24

本批只修改开发侧stack_audit.py及其GNU ARM fixture/工具测试，不修改RTOS运行源码、链接布局、编译参数、权限、栈/guard或业务容量。先复核报告36实际ELF：release/debug有28/155处未建模栈写入来自LLVM的单寄存器STR前索引保存；新增相应单字LDR/STR立即数写回后，仍保留系统寄存器/跨栈边界，不把缺口当成实测内核错误。

### 37.1 模型与可追溯边界

无符号CMP立即数和Bcc可收窄索引；比较寄存器/标志被改或普通调用/SVC后不能沿用失效比较。MOV、UXTB/UXTH和不回绕的常量加减可传播区间，合流取凸包；缺失来源、回绕、有符号条件不冒充小的无符号区间。逐点保存CMP/分支PC、方向、前后区间，递增区间超过八次后扩大变化端点至0/u32::MAX并记录；扩大路径不提供循环次数或时间保证，增长SP仍为无界缺口。

仅当索引、只读表和ARM数据/Thumb映射证据齐备时，展开PC基址TBB/TBH的全部可能表项；最多4096项。每项记录单元地址、偏移和目标；表和目标都必须在本函数相应映射内。PC+4不按字对齐，TBH读半字而非字节；任一项未知则整个分派留缺口，不能反用表长度猜索引上限。实现/限制及原始标准依据见[调用栈审查v1](STACK_AUDIT_v1.md)。

### 37.2 当前生产 ELF 结果

| Profile | 正式layout样本 | 函数 / 局部无缺口 | 调用边 | 已解析表 | 约束 / 整数放宽记录 | 17入口中有限普通链 |
|---|---|---|---|---|---|---|
| release | `runs/build/20261024_112535_32f5fd_f411-nucleo_release_mpu-layout/` | 256 / 210 | 1413 | 12 | 3337 / 2833 | 4 |
| debug | `runs/build/20261024_112609_d22609_f411-nucleo_debug_mpu-layout/` | 3293 / 3200 | 8933 | 1 | 2619 / 569 | 1 |

两ELF与报告36对应profile哈希/字节完全相同，Flash/RAM和初始化布局不变。新增release BSP::take普通软件条件值264 B；原RX368 B、kernel::init72 B、审计Reset80 B及debug审计Reset160 B不变。BSP单入口不是完整启动，Reset不是普通APP路径，RX仍缺完整异常成本；三个完整预算验证位继续false。

更多prologue/表分支可达后，也显露更多间接格式化/回调等调用。release仍有64个未解调用、13个未解表、4个SP合流/增长、10个符号落空、2个非零SP返回；debug仍有60个未解调用、65个未解表、1个符号落空。各profile另有三个系统寄存器/跨栈写位置及其保守SP诊断。不能以全局缺口数增加推断回归，也不能以局部可分析比例提高宣布预算完成。

明确的下一缺口：TX release在0x0801475c之前有ITT LS及条件SUB/CMP，当前独立IT路径合流后失去比较依据；debug RX在ErrorCode::from_raw的0x0802d48c从栈槽重载索引，未证明它与已检查的r0同值。因此两处继续未知，不默认枚举范围，也不把栈上加载的数据当常量。完整PSP/MSP、间接目标集、正常main/实际IRQ/FP嵌套和运行峰值仍待补齐。

### 37.3 正式回归与复用

- 宿主 `runs/host-tests/20261024-112517-ed0c69/`：Rust251次执行/241个不同测试体、Python43项全部PASS。相对31项增加12项，覆盖实际单保存形式、正负立即数写回、TBB/TBH全部分支成本、非字对齐PC/大半字偏移、taken边/合流、失效或绕过guard、回绕/有符号误用、坏目标/短表/缺映射与只读证据、整数放宽及分支PC出处。fixture仅组装/编译/链接，未执行机器码。
- native core release `runs/build/20261024_112711_ec242a_f411-nucleo_release_mpu-probe/`、debug `20261024_112748_82bc95_f411-nucleo_debug_mpu-probe/` 仅构建；默认layout `20261024_113111_4e50e1_f411-nucleo_release_mpu-layout` 不传Python参数，stack_evidence=null，仍不可运行或烧录。
- 兼容 `runs/regression/20261024_112923/`：五板可信release APP/F411 Bench六构建PASS；默认禁用F103 debug及SkipSmoke两项SKIP，无硬件smoke。精确命令、工具、输入、ELF/map哈希取各正式元数据。
- 本批未重新执行QEMU。MPU复用报告36的104630-f5b42e/105410-4dd993两profile各24组/63次，调度复用104640-contract-395e74/104919-contract-036a21两profile各13+1。分别重验85/20项独立输入、ELF及原始结果；这些入口不编译本批开发提取器/fixture。不将43个工具测试当成CPU隔离样本。
- `runs/mpu-stack-flow-audit/20261024-v1/checks-20261024-112756/` 全量通过三layout烧录拒绝、一普通core到已核验stub的正向对照、六配置/16报告拒绝。`runs/flash/20261024_112807_f411-nucleo/` 标注stub-only，退出193不是硬件下载；未调用真实探针、串口或烧录。

### 37.4 中间证据与交付范围

111918宿主42项及111935/112041两layout属于第一中间版本；后者release因整数区间增长留下21个analysis_step_limit缺口，而不是将部分提取标成有限。加入保守放宽后的112204宿主43项、112224/112305 layout和112403 native仍属中间输入。最终补比较/分支出处后重跑112517及本节表内正式构建，两个最终图均无step-limit缺口，不拼接不同版本结果。对应源码快照与原产物保留。只读探索脚本的inspect模块名称冲突及隔离模式重试归EXPLORATION.md，不计固件FAIL或CPU测试。

复核目录 `runs/mpu-stack-flow-audit/20261024-v1/`：table_receipts.py独立读取原ELF表字节、目标和映射，核对新旧固件完全相同；它不独立证明抽象索引分析。audit.ps1/seal.ps1核对正式输入、图/固件/map、宿主、复用QEMU、原始记录及源码/文档快照，结论取summary.json/seal.json。

只有N01关闭，2.14卡取得部分工具证据但未关闭。普通保护APP守卫保留；完整资源/上下文/来源/设备完成/诊断矩阵、正常五任务持续业务、性能/长稳与F411仍待验收，板上状态未重新核验。

## 38. IT 上下文与 NZCV 路径 2026-10-24

本批仅修改开发提取器及GNU ARM fixture/工具测试，不改RTOS运行源码、链接布局、编译参数、权限、栈/guard、容量或普通APP守卫。针对报告37定位的TX release表分派，按实际IT前缀解码body并保留标志路径，不用忽略未知分支或修改业务的方式取得有限值。

### 38.1 上下文解码与保守语义

IT前缀和最多四条body一起交给Capstone，保存条件、原始字节和标志写属性；不能将条件块中的16位SUB孤立解码后当作SUBS。逐槽按NZCV可能集合分为执行/跳过，并在状态合流中区分标志集合及比较来源；显式标志写后重新检查下一条件，未知标志效果扩大到全部16种组合。CMP的近似只保证涵盖无符号大小/相等可能性，不声称已精确求出全部N/V。

寄存器改写会使原比较关系失效，但不因此清除未改变的真实标志；普通调用和SVC后不沿用ABI未承诺的标志关系。BKPT不因IT条件失败而跳过。提前控制转移、嵌套、截断及普通分支进入已发现body均保持缺口，控制转移仅允许末槽。完整实现契约及[ST PM0214](https://www.st.com/resource/en/programming_manual/pm0214-stm32-cortexm4-mcus-and-mpus-programming-manual-stmicroelectronics.pdf)3.9.7节依据见[调用栈审查v1](STACK_AUDIT_v1.md)。本批不是CPU异常ITSTATE恢复验证，也不提供完整指令集/形式化证明。

增加状态分区后，同一调用点/目标必须取最大活跃调用者字节，同一表的索引取凸包，不能被最后一条路径覆盖；整数放宽和原步数上限继续保留，增长SP及未知路径不填0。

### 38.2 实际 ELF 与 TX 条件值

| Profile | 正式layout样本 | 函数 / 局部无缺口 | 调用边 | 表 | IT / 谓词边记录 | 17入口中有限普通链 |
|---|---|---|---|---|---|---|
| release | `runs/build/20261024_114217_0a2662_f411-nucleo_release_mpu-layout/` | 256 / 215 | 1414 | 15 | 1019 / 3402 | 5 |
| debug | `runs/build/20261024_114302_13dff4_f411-nucleo_debug_mpu-layout/` | 3293 / 3200 | 8933 | 1 | 213 / 476 | 1 |

两个ELF与报告37对应profile哈希及字节完全相同。TX的0x08014750为ITT LS，0x08014752的SUBLS不写标志，0x08014754的CMPLS写标志；保留执行/跳过相关性后，0x0801475c表得到0..12索引依据。release TX run局部72 B，普通软件链条件值128 B，包含普通被调/终止路径，不只取最大单函数。12处可达SVC事件另列，完整CPU异常/PSP软件保存、IRQ/MSP、运行峰值和实机仍未计入；不能据此签收2 KiB栈。

原release RX368 B、BSP::take264 B、kernel::init72 B、审计Reset80 B及debug审计Reset160 B不变。Reset不代表普通APP启动，BSP单入口不代表整个MSP；所有full_call_chain/interrupt_nesting/complete_budget验证位仍false。release原四处SP合流和两处非零SP返回的保守诊断不再出现，是模型区分条件路径后的变化，不是修改内核运行代码修复了六个故障。尚有64个未解调用、12个未解表及10个符号落空，系统寄存器/跨栈边界继续留缺口。

debug RX仍在ErrorCode::from_raw的0x0802d48c处未知：STR保存r1，CMP检查r0，LDR再从栈槽装回r1；当前尚未证明复制/保存期间的同值及无覆盖，不能按“看起来是同一个值”接受。debug其他间接调用/未解表未闭合；栈槽值别名、格式化/回调目标集、真实IRQ/FP嵌套、普通main和运行峰值仍需后续证据。

### 38.3 正式回归与原失败

- 宿主 `runs/host-tests/20261024-114202-27d3d6/`：Rust251次执行/241个不同测试体、Python53项PASS。相对43项新增10项，保留原测试覆盖并将平衡IT栈改为按新语义断言16 B；涵盖条件SUB/CMP、ITE所有分支成本、显式标志写后的条件重检、失效比较、条件调用/活跃栈最大值、坏IT、BKPT以及CMP/NZCV与全部条件真值。内部参数断言不计成独立测试体，fixture仍仅编译/链接，不执行机器码。
- 原 `runs/host-tests/20261024-114055-fdf54e/`：Rust251/241通过，Python52项中一断言FAIL、无错误。初版负例使用ITT LS及条件SUB/CMP后BHI；即使SUB写标志，CMP执行会给出范围，否则HI成立直接退出，因此本应有有限值，不能要求unknown。保留原源码/ELF/工具/哈希/日志；保持断言仍要求unknown，将负例改为ITT EQ、从未控r1计算新索引并写标志、条件CMP/BHI，确有LO路径跳过CMP后以未知索引进入表。没有修改模型或放宽断言去迎合失败；增加独立条件真值检查后新ID全量重跑。
- native core release `runs/build/20261024_114624_f42d1d_f411-nucleo_release_mpu-probe/`、debug `20261024_114722_31ef6c_f411-nucleo_debug_mpu-probe/` 仅构建。默认layout `20261024_115043_4d23b0_f411-nucleo_release_mpu-layout` 不传Python参数，stack_evidence=null，仍不可运行/烧录。
- 兼容 `runs/regression/20261024_114915/`：五板可信release APP/F411 Bench六构建PASS；F103 debug默认禁用及SkipSmoke两项SKIP，无硬件smoke。精确命令/工具/输入/固件/map哈希取各正式元数据。
- 非烧录检查 `runs/mpu-it-audit/20261024-v1/checks-20261024-114730/` 全量通过三layout拒绝、一普通core到已核验stub正向对照、六配置/16报告拒绝。`runs/flash/20261024_114740_f411-nucleo/` 标注stub-only；退出193不是硬件下载，未调用真实探针、串口或烧录。
- 本批没有重新执行QEMU。MPU复用报告36的104630-f5b42e/105410-4dd993双profile各24组/63次，调度复用104640-contract-395e74/104919-contract-036a21双profile各13+1；分别重新核对85/20项实际独立输入、ELF和原始结果，不编译本批开发提取器/fixture。53项工具回归不当作CPU隔离或现场恢复测试。

### 38.4 复核与未关闭项

`runs/mpu-it-audit/20261024-v1/` 的table_receipts.py独立核对表原始字节/目标/映射及新旧ELF，it_receipts.py核对所有记录的IT body字节、GNU反汇编的TX上下文及debug RX缺口；这些只核对证据一致性，不独立证明抽象模型正确。audit.ps1/seal.ps1复核当前输入/固件/map、原失败源码、正式回归、复用QEMU、文档快照与哈希，结论取summary.json/seal.json。

手册更新1.41/1.36/2.14进度，只有N01关闭。完整PSP/MSP、真实异常ITSTATE/IRQ/FP、其他服务/来源/设备完成/诊断矩阵、正常五任务持续业务与F411性能/长稳仍待验收；普通保护APP守卫保留，板上状态未重新核验。

## 39. 局部栈字与必然同值 2026-10-24

本批只修改开发提取器与GNU ARM fixture/工具测试，不改RTOS运行源码、编译参数、布局、权限、栈/guard或业务容量。推进报告38中debug RX的复制/保存/比较/重载缺口，不把任意可写RAM或函数指针当常量，也不以缩容量或扩大映射得到预算。

### 39.1 受限字事实与失效规则

模型仅追踪当前函数已分配帧内、4 B对齐、地址已知、无写回/索引且已显式STR初始化的局部字。MOV、单字STR/LDR建立当前值的必然同值关系；寄存器写入断开旧关系，CMP分支只向仍同值的位置传播范围。合流取关系交集，初始化缺失的前驱不能借用另一条路径；全部前驱已初始化但值未知时保留未知字，不以0代替，不让无槽位依据的关系复活。

部分/未对齐覆盖使整个字失效，不拼造新字；未知指针/索引、未支持原子/向量/隐式存储清除全部栈事实。调用/SVC/BKPT也清除，即使源寄存器为callee-saved；SP释放后重新分配不能复用事实。最多64条局部字事实，容量达到即丢弃事实并记录，这是分析资源限制，不是OS内存扩容。数据有效地址先按32位回绕规范化，跨表示边界或不支持的帧偏移保守丢弃事实。

本模型不证明异步外部写、逃逸缓冲区或DMA不会改这些字。普通软件值受无未建模异步写及AAPCS等前提限制；完整中断、跨栈和运行保证仍缺。精确模型、[Arm AAPCS32](https://github.com/ARM-software/abi-aa/blob/main/aapcs32/aapcs32.rst)帧范围依据及正反例见[调用栈审查v1](STACK_AUDIT_v1.md)。

### 39.2 实际 ELF 与局部指令证据

| Profile | 正式layout样本 | 函数 / 局部无缺口 | 调用边 | 已解表 | 内存事件记录 | 17入口中有限普通链 |
|---|---|---|---|---|---|---|
| release | `runs/build/20261024_122033_9a4c76_f411-nucleo_release_mpu-layout/` | 256 / 215 | 1414 | 15 | 3909 | 5 |
| debug | `runs/build/20261024_122131_49358b_f411-nucleo_debug_mpu-layout/` | 3293 / 3219 | 9020 | 22 | 43645 | 3 |

两ELF与报告38对应profile哈希/字节完全相同。release RX368/TX128 B、BSP::take264 B、kernel::init72 B、审计Reset80 B不变；debug新增RX1740 B、TX1588 B普通软件条件值，原审计Reset160 B不变。Reset不代表正常APP启动，局部比例不代表完成率，所有full_call_chain/interrupt_nesting/complete_budget标记继续false。

独立局部检查读取ErrorCode::from_raw原始指令：0x0802d482的MOV将R0复制到R1，0x0802d484的STR保存到入口SP-24；中间仅CMP R0,#19与BHI，没有改写R0/SP/该字。未跳转时范围0..19，0x0802d48a重载R1，0x0802d48c的TBB因此有20个索引项依据。记录同时核对原ELF字节、事件和比较的同值位置，不以枚举名字或表长度猜索引。

这不是最终2 KiB栈签收：实际泛型enter<T>/启动包装、支持的CPU/软件保存区、对齐、真实IRQ/FP/外部写与F411水位仍要合成。不能仅以1740小于2016或加一个固定帧宣布通过，RX余量风险继续跟踪；其他worker/格式化/回调、完整MSP和普通main也未闭合。更多可达路径被展开后，未解点统计可以增加，不能按全局数量单调下降判断模型正确。

### 39.3 地址回绕反例与最终回归

`runs/host-tests/20261024-121833-0555fd/` 是真实工具反例FAIL：Rust251次/241个不同测试体通过，Python68项中一失败、无错误。SP+4再ADD 0xFFFFFFFC的CPU地址是SP；初版Python仿射偏移未回绕，漏掉覆盖写，错误给出56 B而非unknown。对照的SP+8再加同常量实际为SP+4、不重叠，可保持有限值。保留当时模型/fixture/测试源码、ELF、命令、哈希和日志；只修模型有效地址处理，同一反例/断言不变，随后新ID全量重跑。不是观察到RTOS/MPU硬件故障。

| 验证 | 最终样本 | 结果与边界 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-121924-638283/` | Rust251次执行/241个不同测试体与Python68项PASS，分列计数；fixture仅编译/链接，不执行机器码 |
| native core release | `runs/build/20261024_122301_1b7483_f411-nucleo_release_mpu-probe/` | 仅构建，不计实机 |
| native core debug | `runs/build/20261024_122439_8df97d_f411-nucleo_debug_mpu-probe/` | 仅构建，不计实机 |
| 默认layout | `runs/build/20261024_122758_a8722b_f411-nucleo_release_mpu-layout/` | 不传Python参数，stack_evidence=null；仍不可运行/烧录 |
| 可信兼容 | `runs/regression/20261024_122615/` | 五板release APP/F411 Bench六构建PASS；F103 debug默认禁用与SkipSmoke两SKIP，无硬件smoke |
| 非烧录检查 | `runs/mpu-spill-audit/20261024-v1/checks-20261024-122447/` | 三layout拒绝、一core到已核验stub对照、六配置/16报告拒绝完整通过 |

相对原53项新增15个工具测试体，覆盖实际debug复制、frame pointer、重载前传播、部分/未知/隐式/条件覆盖、调用/SVC/BKPT、释放重分配、寄存器旧值/非同值、前驱交集/已初始化未知合流、已知替换、事实容量和回绕正反例；内部参数不另计为测试体。前期66项、预回绕layout/native/兼容/检查/default属于中间输入，保留但不拼接最终结果，范围索引见复核目录INTERMEDIATE.md与prewrap/。

本批未重新执行QEMU。MPU复核复用报告36的104630-f5b42e/105410-4dd993双profile各24组/63次；调度复用104640-contract-395e74/104919-contract-036a21双profile各13+1。分别核对85/20项完整独立输入、ELF和原始结果；这些入口不编译本批分析器/fixture，68项工具回归不能替代CPU隔离测试。`runs/flash/20261024_122458_f411-nucleo/` 明确stub-only，退出193不是硬件下载；预回绕121157目录同样无硬件，未调用真实探针、串口或烧录。

### 39.4 交付与剩余门槛

`runs/mpu-spill-audit/20261024-v1/` 的table_receipts.py独立读取表字节/映射/目标和新旧ELF，spill_receipts.py仅对上述具体复制/保存/比较/重载直线段建立局部依据；不独立证明通用分析器、异步外部写或完整PSP/MSP。audit.ps1/seal.ps1复核最终输入、图/固件/map、原始反例及不变测试断言、正式回归/复用QEMU和源码文档快照，最终判定取summary.json/seal.json。

手册更新1.42/1.37/2.14，只有N01关闭。完整资源/实际入口/上下文/来源/设备完成/诊断矩阵、正常五任务持续业务及F411性能/长稳仍待验收；普通保护APP守卫保留，板上状态未重新核验。

## 40. 首入口前缀与条件 PSP 预算 2026-10-24

范围为W01/N03/N06/N18/N22的部分预算证据。生产BootImage/worker、权限/映射/栈/guard、调度与PendSV指令不改；仅链接审计增加32 B现场描述及保留引用，开发工具/fixture补前缀和条件合成。不是正常五任务APP、完整PSP/MSP或实机验收。

### 40.1 前缀与普通图分离

`enter<T>`从本域Bootstrap读出worker/state，以原PSP调用永不返回的worker；调用时入口帧仍驻留。前缀分析复制函数状态，在已分析的无条件、非IT、目标未知BLX寄存器调用前停止；先前已知read/检查/终止路径及其子调用成本仍计入，先前未知/递归/栈缺口不被消除。坏地址/直接调用/IT边界拒绝；SVC等事件仍单列，阻断前缀条件合成。

原普通图仍保留五个入口的未知调用/缺口，不把RAM函数指针解析为常量，也不把回调成本记0。各任务条件合成使用全部五个前缀及驻留的最大值，不按符号顺序配对worker；对可信头正确绑定的假设尚未验证，`header_binding_verified=false`。

### 40.2 两profile结果与现场账

| Profile | 正式layout目录 | 五前缀上界 / 回调驻留 (B) | 函数 / 局部有界 / 调用边 | 普通有限根 / 17 |
|---|---|---|---|---|
| release | `runs/build/20261024_131046_801e4d_f411-nucleo_release_mpu-layout/` | 每个8 / 8 | 256 / 215 / 1414 | 5 |
| debug | `runs/build/20261024_131127_cf219e_f411-nucleo_debug_mpu-layout/` | 每个148 / 32 | 3293 / 3219 / 9020 | 3 |

基本软件/硬件40/32 B、扩展104/104 B来自生产Layout；新增的8个u32描述记录magic/版本/四尺寸/最大对齐4/保留0，与现有v2/336 B域描述独立。扩展软件104 B编译期与用户输出排除区常量核对。Python与PowerShell各自校验字段；默认不传Python也保留现场描述，但不声称已有调用图证据。

`receipts.py`独立读取原ELF/map及真实入口指令：release push两个寄存器共8 B；debug再sub24，回调前后没有另写SP。还核对PendSV通过r0保存基本软件40 B、FP额外64 B，Handler的push两个寄存器是MSP8 B而非任务PSP。该回执仅验证原始字节/描述/算术一致，不独立证明通用抽象模型、头绑定或完整嵌套。硬件帧/对齐与tail-chain口径核对[ST PM0214第2.3.7与4.4.7节](https://www.st.com/resource/en/programming_manual/pm0214-stm32-cortexm4-mcus-and-mpus-programming-manual-stmicroelectronics.pdf)；最大4 B是保守预留，不声称运行期显式设置CCR.STKALIGN。

| Profile / 任务 | worker普通链 (B) | 入口合成软件条件值 (B) | 加基本现场/对齐的条件预留 (B) | 冻结2016 B内条件余量 (B) |
|---|---|---|---|---|
| release RX | 368 | 376 | 452 | 1564 |
| release TX | 128 | 136 | 212 | 1804 |
| debug RX | 1740 | 1772 | 1848 | 168 |
| debug TX | 1588 | 1620 | 1696 | 320 |

公式为`max(初始72, max(全部前缀, worker+最大驻留)+40+32+4)`。初始帧异常返回后已释放，不再重复累计。仅适用静态无FPU任务和正确头绑定/普通链/无未建模PSP及异步局部写等条件；不合成FP任务或MSP嵌套。其他三worker保持unknown，所有header_binding/runtime_peak/full_call_chain/interrupt_nesting/complete_budget验证位仍false，不签收2 KiB栈或接受余量。

layout的text分别107800/358604 B、Flash加载123496/374364 B、内核静态RAM27732/27848 B；五域初始化数据账和冻结容量不变。描述/保留引用令layout ELF改变，不能沿用报告39整ELF相同声明。native core两profile另构建并与报告39对应ELF核对相同，仍只算构建而非运行。

### 40.3 正式回归、拒绝与复用

- 最终宿主`runs/host-tests/20261024-131002-b46f19/`：Rust251次/241个不同测试体、Python78项PASS，分列计数。保留原68项，新增10项覆盖前缀已知/未知prelude、驻留/边界/IT/异常、描述字段/长度、最大前缀/驻留排序无关、未知/超预算/溢出及无元数据不造候选。fixture只编译/链接，不执行CPU代码。
- 最终构建与可信矩阵命令/输出/元数据索引归`runs/mpu-entry-audit/20261024-v1/final-20261024-131045/commands.json`：layout两profile、native core两profile、无Python默认layout和多板矩阵分别记录；多板六构建PASS/两SKIP，后者仍是默认禁用F103 debug与SkipSmoke，不是硬件smoke通过。
- 无硬件检查保留三layout烧录拒绝、一普通core到已核对PATH stub的对照、六配置拒绝及原16个报告拒绝；新增缺失现场符号及8字段变异，共25报告拒绝。原ELF不改，所有变异来自生成副本。stub退出193不是硬件下载，相关`runs/flash/`目录明确标注HARDWARE_NOT_USED。
- 本批未新执行QEMU。MPU复核复用`20261024-104630-f5b42e/105410-4dd993`双profile各24组/63次，调度复用`104640-contract-395e74/104919-contract-036a21`双profile各13确定性+1真实闭环；各自85/20项完整输入、ELF及原始结果核对。这些入口不编译link-only描述或Python工具，78项工具回归不能替代CPU保护测试。

130014宿主、130035/130130的layout、130312/130340 core、130504兼容、130641默认layout和130354检查归中间版本，原样保留。随后澄清JSON全局assumptions只针对ordinary，候选另加声明基本现场；没有改变算法/断言或运行指令，最终使用新运行ID重新执行正式入口，不把中间记录拼接为最终候选。

### 40.4 剩余门槛

核验入口为`runs/mpu-entry-audit/20261024-v1/audit.ps1`及`seal.ps1`，保存最终源文件快照、图/ELF/map及原始回归/复用依据，最终判定取summary.json/seal.json。手册更新1.44/1.38/W01，只有N01关闭。真实头绑定、其余worker/间接目标、完整PSP/MSP和实际IRQ/FP/故障/服务/来源矩阵、普通main/BSP运行、持续业务与F411性能/长稳仍缺。普通APP守卫保留；未调用真实探针、串口或烧录，板上状态未重新核验。

## 41. 五镜像初始化绑定与首交接观察 2026-10-24

归属W01/W02、N02/N03/N06/N18、K01.4/K02.1/K05。仅改宿主/QEMU测试和MPU入口回执核对，不改生产BootImage/register/初始化器、调度/汇编、权限/布局、栈/guard或业务容量。完整PSP/MSP与普通保护APP仍未验收。

### 41.1 生产调用与真实初始现场

新增两个宿主测试实际调用生产trampoline：五种真实私有状态分别抵达其typed回调并传入各自状态地址；同类型共享trampoline的两镜像在反序执行时仍使用自己的回调/状态。回调以携带标签/地址的panic结束，静态借用使用有界leak的对齐堆RAM，不虚构PSP/异常返回/CPU权限。

QEMU-only `boot_binding_image.rs`位于真实image模块的测试include，能读取私有Bootstrap；`boot_binding_scheduler.rs`在测试scheduler模块核对实际TCB。生产register建立五任务并得到pid2-6后，在其调用帧返回后独立观察：

- 五角色的实际Domain/优先级、ImageLayout、typed worker/trampoline/初始化器一致；真实已写头的entry/state正确，私有状态字节为零。
- TCB的pid/Protected域/Ready/就绪队列/时间片、entry/arg、栈起止和保存SP一致。
- 整个基本18-word初始帧与独立固定预期一致：通用保存寄存器为零、CONTROL=3、EXC_RETURN=0xFFFFFFFD、R0为头地址、LR为退出trap、PC为trampoline、xPSR=0x01000000。未用再次调用生产Layout::initialize构造预期。
- 原有首PendSV必须仍看到首任务初始PSP/PC且无新调度请求；增加实际硬件帧R0=命令域头，并核对五个8 B头快照在首交接时不变。随后五生产worker继续完成原16步协议/Bridge/健康检查。

每角色5项描述/头负向对照和3项帧副本对照共40项，只改变比较预期或复制的元数据/帧，不改活跃头/TCB，不是内核拒绝任务写自域内存。任务头仍可写，不承诺运行期头不变、控制流完整性或全部恶意指针路径。

| 角色 / pid / 优先级 | arena及头 | 私有状态 | 初始保存SP |
|---|---|---|---|
| 命令 / 2 / 1 | `0x20018000` | `0x20018008` | `0x20019FB8` |
| RX / 3 / 2 | `0x2001C000` | `0x2001C008` | `0x2001CFB8` |
| TX / 4 / 3 | `0x2001D000` | `0x2001D008` | `0x2001DFB8` |
| 健康 / 5 / 4 | `0x2001A000` | `0x2001A008` | `0x2001BFB8` |
| Sender / 6 / 5 | `0x20010000` | `0x20010008` | `0x20017FB8` |

五行BOOT_IMAGE_BINDING及BOOT_BINDING_RESULT须通过正式入口字段检查。独立receipts读取ELF：五worker地址对应具名函数；debug的trampoline对应带状态类型名的具体DWARF low_pc。默认release没有DWARF，首次检查器要求该元数据而失败，原脚本保留；最终明确typed_dwarf_verified=false，另核对有尺寸入口和实际10字节push/mov/ldrd/blx回调ABI，不伪造类型DIE、不改profile或CPU断言。两种profile的实际typed比较都仍在固件中执行。

### 41.2 失败样本与阶段修正

`runs/qemu-mpu/20261024-132653-bff568/`是原debug FAIL：五绑定行已输出，随后register中的boot_guard_intact失败。保留原ELF、日志、命令、哈希及87份源码快照。它证明MSP底部128 B测试哨兵被覆盖，不是MemManage，也不能推断整个8 KiB MSP已越界。

当时在注册helper内加观察调用，GNU prologue显示局部分配352 B另保存16 B；移到register返回后的boot-only start阶段后，register局部分配328 B另保存16 B，原观察/帧/头/协议/哨兵断言与所有容量均不变。新专项`runs/qemu-mpu/20261024-133021-5f5bc4/`通过，随后双profile全量重跑。不据此指定最早覆盖指令或宣布完整生产MSP峰值已修复；这仍是调用链预算风险证据。

### 41.3 正式执行与复用

| 范围 | 样本 | 结果 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-132556-c30e5b/` | Rust253次/243个不同测试体、Python78项PASS；fixture不执行CPU代码 |
| MPU Q debug | `runs/qemu-mpu/20261024-133114-e3c154/` | 完整24组/63次独立执行PASS，87项输入，原用例保留 |
| MPU Q release | `runs/qemu-mpu/20261024-133548-651eb2/` | 同样完整24组/63次PASS，87项输入，本批新执行 |
| 回执字段检查 | `runs/mpu-boot-binding-audit/20261024-v1/parser-checks.json` | 直接执行正式入口的AST校验体：1合法/12缺失、重复、身份/地址/帧字段或完成标记变异均符合预期；不是13个CPU用例 |
| ELF身份回执 | 同目录`receipts-final.json` | 双profile10个绑定地址与符号/对应元数据或具体ABI字节核对；不证明完整抽象模型或预算 |

生产源、layout/分析器/烧录源码与构建输入未变，报告40的两profile layout/native core、默认layout和`runs/regression/20261024_131259/`六可信构建/两SKIP仅核对输入/ELF/map/原始结果后复用，不记新执行。原调度`104640-contract-395e74/104919-contract-036a21`双profile13确定性+1真实闭环同样只复核复用20项输入。原25个报告拒绝/无硬件stub检查只保留其旧范围；本批没有再次执行flash入口、探针枚举、串口或烧录。

### 41.4 状态与剩余门槛

复核/归档入口为`runs/mpu-boot-binding-audit/20261024-v1/audit.ps1`及`seal.ps1`，包含最终源码/文档、外部原始证据哈希和原失败快照核对。手册1.45/1.39补K01.4及W01/W02进度，只有N01关闭。观察只覆盖测试I/O五镜像、基本初始帧及首次交接，不自动提升product-budget的header_binding_verified或complete_budget_verified；报告40条件值不变。

普通main/BSP/构建身份、完整PSP/MSP和真实IRQ/FP/故障/服务/来源矩阵、其余worker间接调用、持续业务、F411性能/长稳仍缺。下一批优先普通启动/BSP来源账和实际资源装配设计，不以分析器扩张代替该交付；普通保护APP守卫保留，板上状态未重新核验。

## 42. Controls 后端预检与普通启动来源账 2026-10-24

归属W02/N03/N04/N13/N17、K01.5/K03/K13。新增生产Policy只读操作存在查询、纯Controls能力验证，并接入原发布前health预检；不改任务权限、SVC ABI、初始化器/汇编/调度、内存分区/栈/guard或冻结业务容量。普通保护APP守卫保留。

### 42.1 原始反例与修复

先只扩展QEMU后端/负向夹具，不改生产内核。`runs/qemu-mpu/20261024-135352-e03358/` release boot-rollback保留原五拒绝后，在case5禁用LED软件绑定；原内核却返回`Ok(TaskIds { command:2, rx:3, tx:4, health:5, sender:6 })`，期望为`Boot(Services(InvalidResource))`，用例FAIL。原ELF、命令、stdout/stderr和87份匹配源码快照保留；这是配置预检缺口，不是CPU内存隔离绕过。

原检查只限制Controls对象数量，没有核对实际操作所需后端。修复后`Policy::has_operation`遍历不可变授权位，`health::validate_controls`继续限制最多一个Controls对象，并仅要求已授予LedSet/PwmSet的后端；生产preflight使用现有平台led_available/pwm_available，只读F411 BSP Option，不设置GPIO/PWM或启动watchdog。无授权/未使用对象不强制能力，LED-only/PWM-only也不误要求另一设备；查询不授予新权限。

同一boot_rollback.rs/health_io.rs的源码哈希在反例后保持，未放宽CPU断言。新debug专项`runs/qemu-mpu/20261024-135700-fddddf/`通过七次拒绝及原五任务工作流，随后按新输入完整重跑。七场景依次为两UART未就绪、末项健康成员不完整、watchdog缺失/重复缺失、LED缺失、PWM缺失。每次都要求14336个arena字、TCB/就绪/超时、策略/claim/等待/缓存/trace不变，控制副作用/喂狗启动尝试为0且时钟停止；修正后无需重置直接注册，五trace只在全部提交后出现，随后原16步协议/Bridge/健康检查通过。

### 42.2 普通main/BSP审查交付

[装配第8节](PROTECTED_APP_BOOT_v1.md#8-main-与真实-f411-后端来源账)按实际代码列出外设单例、复位原因、RCC/两个UART、LED/PWM/IWDG注册、启动输出、CPU配置、内核初始化、专用probe与待接普通分支、整体预检/提交、首SVC及运行期IRQ身份/失败点。明确：

- 当前非probe APP仍是可信注册，不能只删compile_error就声称隔离；mpu-layout也没有实际执行该路径。
- BSP已配置的引脚/时钟/UART不属于内核事务回滚；软件Option存在不证明物理控制输出或设备正常工作。
- 两USART当前unmask但未在该BSP显式写优先级；完整MSP/嵌套须收集真实有效优先级，不能从三个核心异常值推断。
- BootWriter/故障输出的硬件轮询风险、watchdog启动到首个健康进度窗口、普通配置身份及2.6节资源/矩阵仍未闭合。

这完成的是可核对的来源/接线输入和一个生产预检修复，不是普通main已接通或F411已运行。

### 42.3 新执行及复用范围

| 范围 | 样本 | 结果 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-135531-16a37d/` | Rust256次/246个不同测试体、Python78项PASS；三个新增Rust测试体覆盖操作查询、授权/可用性16组合、空/无/未使用/重复对象，不计参数为独立测试体 |
| MPU Q debug | `runs/qemu-mpu/20261024-135858-95ddbf/` | 全24组/63次PASS，87项输入；原用例与五镜像绑定/哨兵断言保留 |
| MPU Q release | `runs/qemu-mpu/20261024-140410-5fd56e/` | 同样全24组/63次PASS，本批新执行 |
| layout release/debug | `20261024_141014_2eca97` / `20261024_141056_1cd707`（均在runs/build相应mpu-layout目录） | text111000/359524 B、Flash加载126696/375284 B、内核静态RAM27732/27848 B；布局/容量不变，整ELF已变 |
| native core双profile、默认layout、多板 | `runs/mpu-controls-preflight-audit/20261024-v1/formal-commands.json`逐条索引 | 正式新构建；core仅编译，默认无Python仍stack_evidence=null；`runs/regression/20261024_141240/`六构建PASS/两既定SKIP，无硬件smoke |
| 回执/原始字节核对 | 同目录parser-checks.json、binding-receipts.json、layout-receipts.json | 当前正式入口AST的22项转录检查（原13+新9），双profile十绑定身份与十入口/现场/算术核对，均分列不作CPU用例或完整模型证明 |

新的layout提取仍给出原RX/TX条件预留：release452/212 B、debug1848/1696 B；头绑定/运行峰值/完整预算标记继续false，其他worker/完整PSP/MSP仍缺。因生产可达函数改变，不能复用报告40/41整ELF或其已提取图作为当前构建；本批已重新提取。所有固定分区、初始化数据、栈和guard未扩容。

原调度双profile`104640-contract-395e74/104919-contract-036a21`仅核对20项完整输入/ELF/原始结果后复用13确定性+1真实闭环，不记新执行；此次改动不进入该独立调度夹具。新误烧录/配置检查`runs/mpu-controls-preflight-audit/20261024-v1/checks-20261024-141439/`仍仅使用核验PATH stub，覆盖三layout拒绝、一core正向到stub、六配置及25报告拒绝；退出193不是硬件下载，`runs/flash/20261024_141450_f411-nucleo/`标注HARDWARE_NOT_USED，原样本不改写。

### 42.4 归档与未关闭项

`runs/mpu-controls-preflight-audit/20261024-v1/`保存正式命令、原始反例/修复依据、源码/文档快照及外部证据哈希；audit.ps1/seal.ps1给出最终核验状态。当前源码和样本只支持上述子范围，只有N01关闭。普通main/实际BSP运行与配置身份、完整服务/来源/异常/IRQ/故障矩阵、完整资源/持续负载及F411性能/长稳仍待验收；CPU保护之外的DMA/运动安全不扩充为已验证保证。未使用真实探针、串口或烧录，板上状态未重新核验。

## 43. 显式 USART 优先级与启动校验 2026-10-24

归属W01/W02、N03/N06/N17/N18、K01.6/K05/K09。本批补实际F411保护BSP的优先级配置，不声称已有错误抢占样本；此前依赖复位值的来源缺口与硬件故障必须区分。原普通保护APP守卫、MPU/浮点/时间片策略、五域容量和栈/guard均不改。

### 43.1 生产路径与拒绝边界

- startup_config新增IrqPriority与纯validate_irqs，共用原启动上下文检查；拒绝非零分组、非法实现位数/原始字节、重复或超出ICTR银行容量的编号。ICTR不证明银行内保留编号可用，F411列表由PAC提供。
- startup::configure_irqs先检查可信Thread/MSP、phase0及无既有掩码，在临界区全量检查目标未启用/活动后才写IPR；不写NVIC使能/挂起、PRIGROUP、SysTick或核心异常。回读失配按不可恢复启动故障停机，不返回半安装结果。
- F411 BoardContext::take在两UART初始化/unmask前，经kernel固定门面描述USART1=37/USART2=38、4位、原始优先级0，保留原复位策略；可信兼容BSP不调用。debug链接反汇编可核对配置参数和先于detect_reset_reason的调用，构建保留不等于实际BSP执行。

QEMU boot-pending用真实NVIC验证9次拒绝：位数、末项字节/编号、重复、分组、PRIMASK、BASEPRI、已准备及末IRQ已启用。每次比较目标优先级、启用/挂起、核心配置及掩码；最后一项错误不能提前修改第一项。合法配置把两个预置不同优先级改为0，保留禁用IRQ的外部pending；已准备的拒绝另保留真实PendSV/SysTick pending。测试只清理自身刺激，不让这些外部IRQ实际执行。

原6个核心配置检查、10个准备拒绝、初始化绑定/40项负向观察对照、首交接、五生产worker协议/心跳/MSP哨兵全部保留。新9项检查不是9个独立QEMU进程，不与24组/63次计数相加；不把QEMU寄存器检查称为F411 USART测试。

### 43.2 正式执行与工具回执

| 范围 | 原始样本 | 结果及限制 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-143001-04e4a7/` | Rust258次/248个不同测试体、Python78项PASS；新增2个纯IRQ配置测试，不执行CPU寄存器 |
| IRQ专项 debug | `runs/qemu-mpu/20261024-143016-18de07/` | boot-pending通过；随后仍完整重跑 |
| MPU Q debug | `runs/qemu-mpu/20261024-143116-e99e71/` | 全24组/63次PASS，87项输入；非特权/FP/原协议断言不删减 |
| MPU Q release | `runs/qemu-mpu/20261024-143537-0730ab/` | 同样全24组/63次PASS，87项输入；本批新执行 |
| 原调度 Q debug/release | `runs/qemu-scheduler/20261024-144602-contract-31f278/`、`20261024-144637-contract-2d14e3/` | 各13确定性+1真实闭环，contract_gaps=0，20项输入；因启动源改变而新执行，不沿用报告42的复用结论 |
| 转录/身份/字节回执 | `runs/mpu-irq-policy-audit/20261024-v1/`的parser-checks.json、binding-receipts.json、layout-receipts.json | 正式入口AST共30转录（原22+新8），双profile10绑定及10入口/现场/算术核对；分列，不算CPU用例、通用模型或完整预算证明 |

最初调度入口未指定WslDistribution，在Windows找不到qemu-system-arm；`runs/qemu-scheduler/20261024-144436-contract-858ddf/`为启动工具ERROR，未构建/执行CPU。原包装脚本和日志保留，明确改用Ubuntu-24.04后只执行剩下两个profile；六个已完成构建未重标为新运行。最终formal-commands.json汇总同一冻结源的6个构建入口与2个调度入口，audit逐一复核输入，环境失败不记PASS也不算CPU断言失败。

### 43.3 构建与资源范围

- layout release：`runs/build/20261024_144052_bc8af4_f411-nucleo_release_mpu-layout/`；debug：`20261024_144133_96be5f_f411-nucleo_debug_mpu-layout/`。text111396/362528 B、Flash加载127092/378288 B、内核静态RAM27732/27848 B，数据/arena/栈/guard不变，整ELF改变。
- native core release/debug为`20261024_144219_bc5de0`和`20261024_144240_85f240`的对应mpu-probe目录，仅构建未烧录；无Python默认layout为`20261024_144253_4c55f9`，仍stack_evidence=null。
- `runs/regression/20261024_144316/`六可信构建PASS/两既定SKIP（F103 debug策略及SkipSmoke）；无硬件smoke，不代表普通保护APP构建已开放。
- 新图仍有17根，首入口前缀/驻留8/8 B与148/32 B、RX/TX条件预留release452/212 B、debug1848/1696 B。所有header_binding/runtime_peak/full_call_chain/interrupt_nesting/complete_budget验证位保持false；不签收2 KiB栈。
- release BSP::take旧264 B普通链条件值不再适用：新路径在assert_failed到OUTLINED_FUNCTION_0的尾部缺少匹配不返回元数据，工具保留fallthrough_outside_symbol与unknown。未修改分析器、忽略停机链或把未知填零来取得预算通过，具体边界见[资源第9节](MPU_RESOURCE_BUDGET_v1.md#9-显式-irq-配置后的资源边界)。

### 43.4 归档与未完成项

审查/归档入口为`runs/mpu-irq-policy-audit/20261024-v1/audit.ps1`与seal.ps1；最终核验状态取summary.json/seal.json，保留源码/文档快照、ELF/map/原始日志及环境失败。本批不再运行flash入口、探针枚举、串口或烧录，不将报告42的stub样本当成本批新执行。

两USART显式策略不能代替全部已启用IRQ、故障/NMI/HardFault与FP嵌套、完整PSP/MSP、IABR活动/FAULTMASK等来源矩阵或F411实测。普通main/构建身份、全服务/来源/故障矩阵、持续业务、性能/长稳仍未完成，只有N01关闭；CPU内存之外的DMA/运动安全不扩大为保证。手册1.48/1.41更新进度，不关闭W01/W02或完整N条目，板上状态未重新核验。

## 44. 完整启动中断策略与条件嵌套 2026-10-24

归属W01/W02、N03/N06/N17/N18、K01.7/K05/K09。本批将预算所依赖的中断假设落实为启动检查，不扩展静态分析器，不开放普通保护APP，不改PendSV、优先级/时间片、权限或冻结容量。契约见[首任务第8节](FIRST_TASK_BOOT_v1.md#8-完整中断策略的准备与提交检查)，条件层级及仍缺的字节预算见[资源第10节](MPU_RESOURCE_BUDGET_v1.md#10-已检查策略下的条件嵌套边界)。

### 44.1 实现与可观察边界

F411 BSP、宿主和QEMU共享静态InterruptPolicy，PAC常量另核对位数/编号。架构检查PRIGROUP、全部核心/故障优先级与使能、CCR、DebugMonitor控制及全部NVIC银行；使能集合必须恰为USART1/2，活动集合为空，目标IPR匹配。kernel不依赖具体BSP类型，校验不修复配置、不清pending。专用probe实际main采用新准备入口；普通保护APP守卫保留。

准备错误在phase/BASEPRI发布前返回；Prepared只保存静态策略引用，arm前再调用同一只读校验。选首任务后的失配按fail-stop处理，不宣称回滚。boot-pending在真实寄存器上验证17个可支持的准备前拒绝和2个准备后复核拒绝；原6核心/9IRQ/10准备拒绝、挂起异常、五镜像/基本帧、协议/健康/哨兵断言不删。检查数不与24组/63进程数相加。尚无活动IRQ或arm失配停机的独立CPU负向刺激，不外推完整矩阵。

### 44.2 原失败与模型限制

三次原debug失败均保留boot-pending ELF、原始输出及89份源快照：

- `runs/qemu-mpu/20261024-150213-10c421/`首次仅报拒绝类别断言失败；`20261024-150530-b8283e/`增加诊断后显示：测试预期故障使能错误，实际更早因优先级不符返回InvalidPriorities，QEMU仍读FE/FF。
- fixture随后显式写入并回读F411四位策略的F0/F0，不放宽生产校验。`20261024-150701-52d3b9/`又在DebugMonitor使能读回检查失败：写MON_EN后实际仍为0，无法制造该负向状态。
- 对不可刺激格输出`UNSUPPORTED_INTERRUPT_POLICY`，执行元数据标`unsupported-required-F411`；17次支持状态拒绝及2次晚期复核另行断言。DebugMonitor纯谓词有宿主覆盖，但硬件格仍待F411，不能称18次硬件拒绝全通过。此限制不涉及以软件模拟MPU权限。

修正后的专项`runs/qemu-mpu/20261024-151056-133399/`保留；随后完整重跑。额外`20261024-151951-2c6b08/`误用不存在的`-Profile release`参数，实际仍是debug，24组/63次通过也不算release证据；真正release明确使用`-Release`，按元数据判定profile。

### 44.3 冻结输入后的正式结果

| 范围 | 样本 | 结果与限制 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-150149-4c57dd/` | Rust261次/251个不同测试体、Python78项PASS；新增3个完整策略测试体，不将银行内逐位参数算独立测试体 |
| MPU Q debug | `runs/qemu-mpu/20261024-151347-1c0d1e/` | 24组/63次支持矩阵PASS，89项输入；DebugMonitor刺激明确unsupported |
| MPU Q release | `runs/qemu-mpu/20261024-152516-b78b90/` | 同样24组/63次PASS、89项输入及同一未支持格；新执行，不复用旧ELF |
| 原调度Q debug/release | `runs/qemu-scheduler/20261024-153416-contract-b26d61/`、`20261024-153447-contract-aa6775/` | 各13确定性+1真实SVC/SysTick/PendSV闭环，contract_gaps=0，20项输入，新执行 |
| layout release/debug | `runs/build/20261024_153009_b8f8f9_f411-nucleo_release_mpu-layout/`、`20261024_153055_bdeaff_f411-nucleo_debug_mpu-layout/` | text113172/365608 B，Flash加载128868/381368 B，内核静态RAM27732/27848 B；仅链接，不可运行/烧录 |
| native core双profile、默认layout | `20261024_153146_2971a3`、`20261024_153209_4e6650`对应mpu-probe目录及`20261024_153224_124995`对应mpu-layout目录 | 正式构建PASS；core未实机运行，默认无Python仍stack_evidence=null |
| 可信兼容构建 | `runs/regression/20261024_153247/` | 6 PASS / 2既定SKIP（F103 debug策略、SkipSmoke），未执行硬件smoke |

全部正式命令索引在`runs/mpu-interrupt-contract-audit/20261024-v1/formal-commands.json`。当前正式runner AST另有43项转录检查，包含原30项及13项完整策略回执/支持状态控制；其中合成“模型支持”转录不代表实际QEMU已支持。双profile10绑定ELF/DWARF/ABI核对及10入口/现场/条件算术回执单列，不计CPU进程或通用模型证明。

`checks-20261024-153508/`另通过6个构建配置拒绝和26个报告拒绝，全部使用生成副本；归档ELF不改。新增缺失完整准备根的负向副本；旧v1 ELF现在先因缺该根而拒绝，不冒充再次执行旧描述尺寸分支，当前ELF的version=1变异仍单独验证schema拒绝。本批不运行flash入口或stub，不把旧3+1误烧录样本算本批新执行。

新图有18根，明确保留完整策略准备和旧通用入口。五域数据、栈/guard不变；首入口前缀/驻留与RX/TX条件预留仍为release452/212 B、debug1848/1696 B对应的原条件值。所有header_binding/runtime_peak/full_call_chain/interrupt_nesting/complete_budget验证位继续false，其他三worker、正常main及完整MSP仍缺；不得从已检查层级推导一个未测量的8 KiB通过结论。

### 44.4 归档与剩余门槛

审查入口为`runs/mpu-interrupt-contract-audit/20261024-v1/audit.ps1`及seal.ps1，最终状态取summary.json/seal.json；保存当前源码/文档快照、外部ELF/map/原始输出与失败快照哈希。仅N01关闭，手册1.49/1.42记录增量，W01/W02不关闭。

下一步须补逐Handler/SVC/故障及真实main驻留的字节峰值、间接目标和FP/嵌套现场，继续普通保护配置接线与完整矩阵，再按当次安全确认安排F411。DebugMonitor/活动IRQ/晚期停机、真实UART/Fake Bridge、性能/栈/长稳仍待验收。本批未枚举探针、打开串口或调用flash入口，板上状态未重新核验；历史授权不作为后续烧录批准。

## 45. 守卫下生产启动与阶段驻留 2026-10-24

归属W01/W02、N03/N06/N17/N18/N23、K01.8/K05/K11/K16。执行为Codex，独立签收复核仍待安排；本批只交付下述子范围，不关闭N02-N25。此前分别保留BSP/注册/提交不能证明完整调用者成本，现新增真实生产编排并取得具体局部帧/缺口依据，未扩展通用分析器。

### 45.1 生产改动及仍保留的门槛

[protected_startup](../../src/protected_startup.rs)的initialize执行原core/BSP/横幅/停止时钟配置/日志与内核初始化，返回静态中断描述；不可内联的返回边界使cp/board局部阶段不驻留到任务注册。run接实际MPU初始化、完整策略准备、真实五任务register和提交，成功注册启动watchdog后不再打印/等待。probe共享前置，原MPU未初始化拒绝及专用register保留。

main新增守卫下run路线，旧可信创建分支只在非mpu可达。原普通APP compile_error及正式模式列表不变，没有发布正常保护APP命令，没有改MPU/异常汇编、任务权限/容量/时间片或把任意业务回调迁入特权态。link-only新增initialize/run两根共20根，仅保留不执行；首次启动SVC的MSP分账与未解链见[资源第11节](MPU_RESOURCE_BUDGET_v1.md#11-正常启动编排与阶段驻留)。

### 45.2 宿主原失败与修正

`runs/host-tests/20261024-154850-f155ca/`中新增流程测试5过4失败。原host double及断言分别在不同地点对同一const取址，却假定指针身份相同；const不保证同一内存位置，参见[Rust Reference](https://doc.rust-lang.org/reference/items/constant-items.html)。失败不能归因于生产策略传递或MPU。保存76份完整输入、原始输出、失败测试EXE及哈希，Python工具测试因Rust失败未执行，不把此样本记全量PASS。

夹具改为记录BSP实际返回引用，再核对initialize返回及prepare接收的是同一引用，并另查内容；没有为通过测试修改生产策略或忽略传递检查。新9测试实际包含生产编排，host doubles替代外设/内核/register/不返回提交，验证成功顺序、阶段结束及core、board、clock、configure、MPU、prepare、register七个错误截断。它不证明真实寄存器、内核事务回滚或异常时序，host unwind也不等于ARM panic_halt执行析构。

### 45.3 新执行与明确复用

| 范围 | 原始样本 | 结果与限制 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-154945-5bdac7/` | Rust270次/260个不同测试体、Python78项PASS；9个新增流程测试，不冒充硬件保护验证 |
| layout release/debug | `runs/build/20261024_155108_107545_f411-nucleo_release_mpu-layout/`、`20261024_155152_531f7d_f411-nucleo_debug_mpu-layout/` | 正式构建/新图20根；text113820/368296 B、Flash加载129516/384056 B、内核静态RAM27732/27848 B |
| native probe core双profile、默认layout | `20261024_155239_12e6ea`、`20261024_155301_af4426`对应mpu-probe目录，`20261024_155314_15dbf2`对应mpu-layout目录 | 新构建PASS；probe尚未硬件执行，共享initialize不等于CPU启动已验；默认无Python仍stack_evidence=null |
| 可信兼容构建 | `runs/regression/20261024_155338/` | 6 PASS / 2既定SKIP（F103 debug策略、SkipSmoke），未执行硬件smoke |
| 原调度Q debug/release | `runs/qemu-scheduler/20261024-155503-contract-97518d/`、`20261024-155537-contract-da9ac0/` | 各13确定性+1真实闭环新执行、contract_gaps=0，20项输入 |
| MPU Q debug/release | 报告44的`20261024-151347-1c0d1e/`、`20261024-152516-b78b90/` | 仅复核复用，各24组/63次；逐项89输入/ELF/原始结果未变，**这些输入不含新protected_startup或生产main，不覆盖新编排**；DebugMonitor仍待F |
| 报告拒绝 | `runs/mpu-protected-startup-audit/20261024-v1/checks-20261024-155859/` | 6配置/28报告拒绝PASS；新增缺initialize/run两项，仅变异生成副本，归档ELF不改，不运行flash或stub |

正式新命令取同目录formal-commands.json。旧43项runner转录及双profile绑定回执仅在输入/ELF一致后复用，不记新执行。新layout另作10入口/现场/条件算术核对；PSP/RX/TX条件值不变，所有完整链/嵌套/预算/峰值标记false。

### 45.4 当前可用的资源依据与缺口

startup-frames.json对四个新包装序言作固定原始字节核对，结合当前图验证调用点与返回边界：run release/debug局部40/96 B、initialize40/48 B，初始化时两局部80/144 B，注册时两局部696/1088 B。后两项不含被调链、正常Reset/main父帧或异步开销，不是总上界或余量；register局部656/992 B仍来自原图模型，不将其宣称为独立模型证明。

首次SVC仍由Thread/MSP调用，boot.S压8 B、调用bootstrap校验后才重置MSP；启动FPCA未被禁止，硬件基本/扩展及对齐固定项必须与Rust父帧另记。44/116 B只是硬件+最大对齐+汇编保存，非CPU实测峰值。没有修改首任务帧、FPU策略、8 KiB异常栈、arena、guard或容量。

startup-gap-ledger.json按两个根/两个profile保留全部可达未解PC、函数名、原因和责任范围：release initialize/run为6/13点，debug为13/25点，跨根可重复，不相加作为问题总数；全部unresolved/null。普通main父帧、BSP/格式化/原子/注册被调链、首SVC/运行期Handler/故障/嵌套和F411水位仍待补，不能据局部项关闭W01。

审查入口为同目录audit.ps1/seal.ps1，最终状态取summary.json/seal.json，保存当前源码/文档快照、ELF/map/原始输出及旧失败哈希。手册1.50/1.43更新进度，只有N01关闭；正常配置/新编排CPU与实际BSP、完整资源/矩阵、性能与长稳仍未验收。本批不枚举探针、打开串口或烧录，板上状态未重新核验；不继承历史硬件授权。

## 46. 生产启动编排的真实内核 QEMU 路径 2026-10-24

归属W01/W02、N03/N06/N17/N18/N23、K01.8/K05/K09/K11/K16。本批执行为Codex，独立签收待安排；不关闭N02-N25。生产src、链接/容量、MPU/异常汇编和调度实现未改，只扩展专用Q测试适配与正式回执，普通APP守卫和模式列表保留。

### 46.1 真正执行的代码与模型差异

新protected-startup组直接包含并调用生产protected_startup::run/initialize及protected_boot，不是另写顺序或直接调用五入口。Q门面把初始化转发到真实scheduler/timer/monitor，MPU/prepare/整批创建/提交/SVC/PendSV也走生产实现；观察器只检查阶段和真实返回值。BSP、设备I/O与退出诊断出口是测试适配，不执行Nucleo HAL或物理UART/IWDG。

板适配先写回读IPR=0xFF确认当前Q模型支持8位，再安装同两IRQ的8位描述；保留生产configure_systick写出的FE/FF，不改成F4114位/F0来冒充产品目标。160 MHz仅构造160000周期逻辑tick。模型/MPU不符即失败，没有软件权限兜底；实际F4114位/频率/ISR/性能仍须F验收。详细契约见[装配第10节](PROTECTED_APP_BOOT_v1.md#10-生产编排的-qemu-执行边界)。

### 46.2 七个独立进程的边界

| 参数 | 实际检查 |
|---|---|
| 0 normal | 无保留actor；Idle0与五APP1-5、members62/TASKmask63，真实五镜像/基本18字现场及零原型权限；首SVC后原16步协议、Bridge两行/ACK、两RPC、STAT/TASK、software复位原因及健康/心跳/栈断言 |
| 1 core-taken | 先实际取得core单例，生产initialize的take/expect停止；尚无Idle/APP，tick0且arena未改 |
| 2 bad-clock | 实际TickConfig拒绝非法频率，仍在内核初始化前；无Idle/APP或时钟推进 |
| 3 bad-policy | 实际MPU初始化成功后，prepare因Q实际优先级字节与错误描述不符返回InvalidPriorities；仅Idle、无发布，BASEPRI0 |
| 4 missing-uart、5 missing-led | 真实register预检返回InvalidResource，由生产run停止；仅Idle，全部14336字arena未改、无策略/claim/wait/控制/watchdog启动/喂狗/创建trace，tick0；BASEPRI仍0xFE，不假称token unwind回滚 |
| 6 pending | 与0同一五任务/协议要求；预置真实PendSV/SysTick，交接前pending仍在、tick/switch为0；首实际切换PSP/PC/R0仍是初始现场且无新调度请求 |

预期停止必须来自生产启动文件且匹配所选阶段及实际内核错误，观察器或其他路径panic不能当PASS。Q检查后退出进程，不证明10秒停机、物理watchdog复位、任意BSP副作用回滚或完整故障诊断。重型五镜像观察放register返回后的提交适配点；保留底部128 B哨兵和cached余量>64字，不将其当作完整栈峰值。

### 46.3 原始中间样本与最终执行

- `runs/qemu-mpu/20261024-164851-a3cf08/`、`20261024-165001-83b0b5/`是测试夹具编译失败：cfg括号错误和寄存器算术常量缺usize类型；各92份输入及原始编译输出保留，无新ELF或CPU行，不称MPU运行失败。
- 修正后的debug专项`20261024-165303-507ccf/`七行通过，首轮全debug`20261024-165732-95f1d4/`为25组/70行通过。其后加强新回执的总数/身份/冲突检查，保留这两个中间输入/ELF/原输出；它们不替代最终脚本的新完整执行。

| 最终范围 | 样本 | 结果 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-164653-fcdf40/` | Rust273次/263个不同测试体、Python78项PASS；新增3个纯selector测试，不把7个参数算7个新H测试体 |
| MPU Q debug | `runs/qemu-mpu/20261024-170515-fb99ce/` | 新完整25组/70次、92项输入PASS；含原23单行组、40域访问行及新7启动行，25个不同ELF |
| MPU Q release | `runs/qemu-mpu/20261024-171137-c66c09/` | 同一冻结输入完整25组/70次PASS，非复用；DebugMonitor的旧不可刺激格仍明确unsupported-required-F411 |
| 回执与身份 | `runs/mpu-startup-cpu-audit/20261024-v1/` | 当前runner AST的原43+新58转录检查通过；分别对boot-pending/新启动的双profile五绑定作ELF/DWARF/实际回调ABI核对，均分列不计CPU进程或通用模型证明 |

同一启动ELF的7参数用新进程分别执行；五个预期停止不与16步协议成功混记。旧保留任务APP2-6用例、基本/FP/隔离/截止/挂起异常与哨兵判据保留。58项新转录含7个真实正样本和字段/重复/冲突/缺行/身份变异；转录取中间完整debug的真实日志，以当前AST复验，不标为CPU刺激。

### 46.4 复用范围与未关闭门槛

生产src及原生构建完整输入、独立调度20输入未变。报告45的layout/core双profile、无Python默认layout、6兼容构建/2既定SKIP、调度双profile各13+1，只在输入/ELF/map/原始结果复核后复用，不记本批新构建/执行；6配置/28报告拒绝和20根/四包装局部/未解账也只复用。new Q输入已变，旧89输入矩阵不作本批通过依据。

所有完整预算/运行峰值标记仍false；Q测试BSP/8位策略不等于实际F411 BSP/4位策略，新CPU证据不把局部驻留升级为8 KiB上界。下一步补真实run被调链、首SVC/逐Handler/FP/故障嵌套预算及尚缺的活动IRQ、晚期提交掩码/时钟和故障矩阵，再满足2.6节才开放普通配置。完整业务/压力/实际UART/Fake Bridge、F411性能/运行栈/长稳仍待验收。

audit.ps1/seal.ps1及最终summary.json/seal.json在同目录，保存源码/文档快照、当前与中间ELF/原始日志及失败输入哈希。手册1.51/1.44记录本批进度，只有N01关闭；本批未枚举探针、打开串口、调用flash或烧录，板上状态未重新核验，不继承历史硬件授权。

## 47. 最终启动提交的掩码与时钟边界 2026-10-24

归属W01/W02/W03、N03/N06/N17/N18/N20/N23、K01.7-K01.9/K05/K09/K16。执行为Codex，独立签收待安排。只修改生产startup/config及对应宿主/Q夹具和正式Q回执；不改布局、栈/guard、业务容量、MPU/异常汇编、调度优先级/时间片或普通APP守卫，不关闭N02-N25。

### 47.1 先保留 CPU 反例，再修提交边界

`runs/qemu-mpu/20261024-175218-d721fd/`使用旧生产实现、新晚期刺激：原0-6七参数通过，参数7在实际五任务register成功后设置PRIMASK=1并调用真实start。旧arm未拒绝，首次SVC升级为HardFault，日志为exception3、CFSR0、HFSR0x40000000，实际判为FAIL。该目录保留原ELF、92份原始输入与哈希、8行实际执行和原始输出；8-15尚未执行，不能声称整组失败或将其覆盖为新结果。

修复在架构层引入PreparedConfig捕获核心精确字节/分组、有效BASEPRI与配置时钟LOAD/源。最终检查与允许调用者已有PRIMASK临界区的check_interrupts分离：check_commit保持调用者原掩码，arm在同一临界区重新检查并发布phase2；不根据可选策略是否存在省略上下文检查，不修复配置或清除pending。配置时钟拒绝提前启用/改源/改LOAD，Unchanged仍不读取或接管兼容时钟。CSR读有COUNTFLAG副作用，动态CURRENT/COUNTFLAG不属于未改断言；提交后可信ISR/NMI破坏配置也不是持续审计保证。

### 47.2 九种发布后拒绝的真实执行

| 参数 | 实际晚期刺激 | 只读预检错误 |
|---|---|---|
| 7、8、9 | PRIMASK=1、FAULTMASK=1、BASEPRI改为0x80；保留异常屏蔽，不提前向未初始化PSP释放PendSV | InterruptsMasked |
| 10 | SVC优先级改为0x80，即使仍能进入也违反捕获的精确字节 | InvalidPriorities |
| 11、12 | SysTick提前使能计数、提前使能中断 | ClockAlreadyRunning |
| 13、14 | LOAD减1、CLKSOURCE改动；不改业务tick频率定义来放宽检查 | ClockChanged |
| 15 | 除声明USART1/2之外额外使能IRQ32 | InvalidInterruptState |

全部先验证实际预检错误、原PRIMASK恢复及配置/pending未修复，再进入真实scheduler/start/arm，不以夹具自行panic替代生产失败。生产arm停止时Command1已Running，但SCHED_STARTED/BOOT_PENDING尚未发布，Idle+APP共6任务、五创建trace/服务已发布、UART claim3、watchdog启动1/喂狗0、wait/tick/切换/业务输出为0；五初始化头及真实PendSV/SysTick pending保持。此为发布后fail-stop，不是早期事务回滚；不要求已初始化arena重新成为哨兵。

Q停止观察必须来源于生产cortex_m/startup.rs，阶段14、实际内核状态和全部原始字段吻合；观察器及其他来源失败不可算PASS。Q观察后退出仍不证明10秒稳定停机、物理IWDG复位或完整故障诊断。原0-6成功/早期停止判据不变，晚期状态不可混入旧无发布回执。

### 47.3 当前冻结输入的执行

| 范围 | 样本 | 结果 |
|---|---|---|
| 修复后专项debug | `runs/qemu-mpu/20261024-175432-1d4623/` | 16参数PASS；92份输入/ELF/原始输出保留，独立于最终全量 |
| 宿主 | `runs/host-tests/20261024-175535-cee729/` | Rust277次/267个不同测试体、Python78项PASS；新增4个最终提交谓词测试，覆盖上下文/掩码、精确核心字节、配置时钟及Unchanged所有权 |
| MPU Q debug | `runs/qemu-mpu/20261024-181440-8586d0/` | 修正缓存变量后新完整25组/79次/92输入/25个ELF PASS |
| MPU Q release | `runs/qemu-mpu/20261024-181921-dfe730/` | 同一冻结输入，新完整25组/79次PASS |
| F411仅链接/专用构建 | `runs/mpu-startup-commit-audit/20261024-v2/formal-commands.json` | layout/core双profile及无Python默认layout全部重新构建；不是普通保护APP运行或实机 |
| 兼容构建 | `runs/regression/20261024_180805/` | 6 PASS/2既定SKIP，按原BoardSpec及SkipSmoke，不执行硬件smoke |
| 调度debug/release | `runs/qemu-scheduler/20261024-180929-contract-102118/`、`20261024-181000-contract-788603/` | 均新执行13个确定性交错+1活动用例，contract_gaps=0，20输入 |

完整Q保留原23单行组、40域访问行及扩展后的16启动行，不删旧浮点/权限撤销/截止/同级时间片/已有PendSV契约。每个启动参数使用同一ELF的新进程；2成功、5早期停止、9晚期停止分列。仍是Q八位优先级/逻辑tick/测试I/O，不代表F411四位/真实USART/IWDG。旧DebugMonitor不可刺激格仍标unsupported-required-F411，不计该格PASS。

首轮完整debug175549-bca2d5/release180026-b5dd0e也各79行通过，但收尾发现runner把构建target目录变量复用为STARTUP_TARGET回执，后续组缓存可能写到runs之外。修正为独立startupTarget后重新执行上表两完整矩阵；前两目录各92份输入/ELF/日志原样保留为中间样本，不改写最终身份，不删除已有根目录缓存。最终审查逐行检查实际build.arguments中的target-dir恰为runs/qemu-mpu-build。该脚本不在宿主/native/独立调度输入清单中；这些本批已重跑的完整清单仍与当前代码匹配，不因无关runner改名重复计次。

当前runner AST的原43项和新95项转录检查通过；95含16真实最终debug日志及79种字段、缺行、重复、冲突、绑定/输出变异，非额外CPU测试。双profile的boot-pending/新启动各五绑定从新ELF/DWARF或release实际10 B回调ABI重新核对，不能推广为运行期头不可修改或通用模型证明。6配置/28报告拒绝亦使用新原生ELF；未调用flash或伪造探针。

### 47.4 资源与仍未关闭项

生产启动输入已变，本批不复用报告45/46原生或调度PASS作为当前依据。新20根/五入口/上下文及条件算术、四个包装序言和四根未解账从新ELF重取。run局部由40/96增到48/112 B，initialize仍40/48 B；两局部驻留为初始化88/160 B、注册704/1104 B，均非完整链。新text113888/369096 B、Flash129584/384856 B、内核静态RAM27732/27848 B，详见[资源第13节](MPU_RESOURCE_BUDGET_v1.md#13-最终提交快照变更后的局部资源)。全部full_chain/nesting/runtime_peak/complete_budget标记保持false，未解调用成本仍null。

下一批仍应补真实run/首SVC及逐Handler/FP/故障的完整MSP/PSP依据、活动IRQ及其余来源/服务/故障矩阵；满足2.6节后才开放普通保护APP。F411实际BSP、正常五任务持续业务、真实UART/Fake Bridge、性能/栈及长稳另验。手册1.52/1.45/K01.9记录增量，只有N01关闭。

最终索引为`runs/mpu-startup-commit-audit/20261024-v2/`的qemu/formal命令、回执及audit/seal；summary.json/seal.json保存当前源码/文档快照和外部ELF/map/日志/原始失败的哈希。v1保留本批宿主/原生/调度的实际命令及中间Q回执，不将其中旧runner哈希当作当前脚本通过。没有枚举探针、打开串口、调用烧录或改变板上固件；板状态未重新核验，历史批准不作为本批硬件授权。

## 48. 故障最小记录与有界诊断 2026-10-24

归属W01/W03、N03/N18/N19/N20/N23、K06/K14.3-K14.4/K16。执行为Codex，独立签收待安排；只有N01关闭。审查W01时确认故障输出仍沿用F411启动UART的TXE/TC无限等待，最小现场依赖文本输出；本批先补该故障边界，不声称完整预算因此通过。

### 48.1 实现与不可扩大保证

新增纯`fault::Store/Record`：首claim原子保留写入权，架构后端采集SCB/CONTROL/MSP/PSP；任务身份/域/PC只安全尝试取得，表被借用或帧不可信时保留最小信息。18字载荷加状态共76 B，Release发布先于格式化/设备I/O，Acquire读取不接受部分记录；后续claim不等待/覆盖。记录在内核BSS，复位会清除，不是持久化故障日志或保护任务业务状态。

现场读取要求规范Thread/PSP基本/扩展返回、无CFSR压栈/退栈/FP保存错误、对齐及完整TCB栈范围；不读取MSP/非法返回/坏帧指向的PC。MMFAR/BFAR无有效位时载荷清零并标未知，不解引用其指向的地址。架构寄存器访问留在架构后端，平台门面保持safe。

MPU故障日志新增FaultWriter，所有格式化片段共享4,194,304次状态读取预算；F411先检查USART2时钟和UE/TE，TXE/TC读都扣同一预算。设备禁用/耗尽就返回，不借LOG_LOCK、TX队列或驱动对象，不走启动输出无限等待。原人类可读MPU_FAULT字段及HIL消费格式不改；仅新故障路径有界，正常可信兼容输出及业务TX路径不改。允许文本截断，不能把轮询次数当时间/WCET或正常运行100 us门槛达标；实际串口、总线和watchdog另验。

详细字布局、读取规则、传输边界及未覆盖项见[故障基线](FAULT_DIAGNOSTICS_v1.md)。分区、栈/guard、容量、MPU切换/异常汇编、调度策略和普通APP守卫不变。

### 48.2 六个独立 CPU 参数

新fault-matrix复用真实MPU/异常/故障入口、生产Record/log.rs/IrqMutex及F411有界算法；Q只替换传输就绪/忙状态和最终观察出口，不伪造CFSR、MPU权限或软件模拟拒绝。每参数为同一ELF的新QEMU进程：

| 参数 | CPU结果与断言 |
|---|---|
| 0 usage | 非特权UDF，exception6/CFSR0x10000/HFSR0；PID/保护域/精确UDF PC已知，MMFAR/BFAR无效，记录有效位19 |
| 1 guard-stack | 非特权PSP置guard再SVC，exception4/CFSR0x10/HFSR0、frame SP=0x20015FF0；MSTKERR使PC未知、MMFAR/BFAR无效，标志3，不猜一次正常DACCVIOL地址 |
| 2 table-held | 可信任务持有实际TASKS可变借用时UDF，PRIMASK下升级exception3/CFSR0x10000/HFSR0x40000000；表仍被借用，PID已知、域/PC未知，标志1，不等待/重借用panic |
| 3 logger-held | 可信任务持有生产LOG_LOCK真实借用时UDF，HardFault/FORCED同上；借用仍在，故障输出返回且PC精确，标志17，不把可信actor叫作隔离APP |
| 4 uart-disabled | 同参数0真实故障，输出阶段实际QEMU RCC显示USART2未开时钟；直接调用生产原始UART函数，1次输出调用、0轮询/0写、记录已提交 |
| 5 uart-busy | 同参数0真实故障，测试设备永久TXE=0；生产算法恰4,194,304次状态读取、1次输出调用、0写并返回，不重置片段预算 |

六项共同要求记录先于I/O可见、不可覆盖、规范返回/有效位、tick/feed均0、捕获MSP在8 KiB区间、底部128 B测试哨兵未改。真实TASKS与LOG_LOCK借用另外由测试内窥核对，不能仅因代码写过lock调用就认定锁仍持有。成功传输模型分别观察calls/polls/writes为65/340/275、62/323/261、25/161/136、31/187/156；这不是物理串口字节或时延测量。

Q在生产诊断返回后观察并退出，不执行完整10秒稳定停机或实际IWDG复位验收；没有watchdog配置的这些专用actor也不能替代正常APP故障后的硬件复位。正常产品故障入口在输出后保持屏蔽并停机，不恢复业务或喂狗。

### 48.3 原失败及当前冻结输入

- `runs/qemu-mpu/20261024-185141-e922fb/`为测试编译失败：`->! =`误写成`->!=`，以及把含unsafe采集的架构子模块放在forbid-unsafe父模块下。保留99份源码及编译原输出，无ELF/CPU行。修正后纯类型/帧规则仍受forbid约束，实际寄存器采集留在现有架构后端。
- `20261024-185322-2428dc/`真实执行参数0通过、参数1失败：夹具原先错误预期普通访问的0x92，实际guard硬件压栈得到0x10。保留99份输入/ELF/2行原日志；据实际刺激改为精确MSTKERR、无有效MMFAR及精确坏SP断言，不放宽为任意fault。
- `20261024-185437-bd420b/`专项6参数通过并保留99输入/ELF；随后加强真实日志借用仍持有和MSP哨兵检查，再执行下表最终全量，不把旧专项当新夹具通过。

| 当前范围 | 样本 | 结果 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-185702-f032f4/` | Rust289次/279不同测试体、Python78项PASS；新增9个记录/帧/轮询及3个selector测试，84项输入 |
| MPU Q debug | `runs/qemu-mpu/20261024-185717-333685/` | 新完整26组/85次/99输入/26 ELF PASS |
| MPU Q release | `runs/qemu-mpu/20261024-190207-ae4852/` | 同一冻结输入，新完整26组/85次PASS |
| 原生构建 | `runs/mpu-fault-record-audit/20261024-v1/formal-commands.json` | layout/core双profile及无Python默认layout重跑PASS；仅链接/专用构建不算普通APP运行 |
| 兼容构建 | `runs/regression/20261024_190933/` | 新6PASS/2既定SKIP，不执行硬件smoke |
| 调度 | `runs/qemu-scheduler/20261024-191056-contract-253434/`、`20261024-191127-contract-065777/` | debug/release均新13确定性+1活动用例、contract_gaps0、20输入 |

原23单行组、40域访问行、16启动行及原浮点/挂起/截止/调度契约不删；再加6故障行共85。所有既有内存故障样本在Q出口前额外检查生产RAM记录确已发布且CFSR匹配。旧DebugMonitor不可刺激格仍标unsupported-required-F411；Q测试板/传输不是实际F411四位优先级、UART/IWDG或性能证据，未发现能力时不提供软件MPU fallback。

当前runner AST原43、启动95、故障39转录检查通过，后者含6真实最终日志和33种缺行/重复/字段/无效PC/超预算/重试/业务输出变异，不算额外CPU进程。旧/新启动双profile各5绑定、20根/五入口/上下文/条件算术、四包装序言及6配置/28报告拒绝从新ELF重取；结果按各自证据类型分列。

### 48.4 资源与剩余门槛

新ELF中的76 B记录为内核BSS，release/debug地址0x20005794/0x2000588C。新text114832/372748 B、Flash130528/388508 B、内核静态RAM27804/27928 B；总变化还受链接填充影响，不按对象尺寸猜整个RAM增量。故障入口自身局部240/544 B，其普通被调链仍有5/8处缺口；startup局部及阶段驻留、RX/TX条件值保持报告47范围。详见[资源第14节](MPU_RESOURCE_BUDGET_v1.md#14-故障首记录与有界输出的资源账)。所有full_chain/nesting/runtime_peak/complete_budget标记仍false，未解成本仍null。

`fault-receipts-v2.json`核对实际RAM对象和具体诊断函数局部/缺口。初版名字片段误包含部分Default候选，原脚本/回执保留，76 B/地址/BSS断言未受影响；最终使用精确模块边界，不把候选收集当完整调用证明。新的最小记录和总预算并不替代正常main父链、五任务/Idle完整PSP、SVC/IRQ/FP/故障MSP及运行水位。

BusFault有效地址、真实NMI/嵌套/lockup、物理UART故障、正常watchdog复位/专用至少10秒停机、全部服务/业务矩阵及F411性能/长稳仍待验收。手册1.53/1.46/K14.4记录增量；N19/W01/W03未关闭，普通保护APP守卫不开放。

## 49. 真实 IRQ 嵌套与完整寄存器恢复 2026-10-24

归属W01/W03、N03/N06/N18/N20/N23、K06.4/K16。执行为Codex，独立签收待安排。本批只扩展宿主/QEMU测试、构建选择与正式回执；生产src、普通链接、MPU/异常汇编、优先级/时间片及容量不改，普通APP守卫保留，只有N01关闭。

### 49.1 路径与原失败

IRQ37由生产SysTick中的测试叶汇编写真实NVIC挂起位，以优先级0实际抢占SysTick，经向量进入强DefaultHandler；不是直接调用ISR或软件权限模拟。两个同级受保护测试actor执行IRQ/阻塞SVC/PendSV，逐轮核对全部R4-R11、授权FP actor的S0-S31/FPSCR和CONTROL，PSP SVC0拒绝而SVC1合法。活动IRQ核对IPSR53/IABR32，任务包装与重复启动准备均WrongContext，掩码/pending保留；详细契约见[IRQ基线](IRQ_CONTEXT_VALIDATION_v1.md)。

`runs/qemu-mpu/20261024-194900-41d92d/`参数0通过、参数1失败；`20261024-195244-ce22e7/`参数0-2通过、3失败。两者保存102份输入、ELF与原始日志。实际反例pid2/PSP0x20019FE0/基本帧32 B/入口参数尚未捕获，说明正常尾链仍使用初始构造帧，不能要求运行期4 B填充；并非已证实的生产上下文错误。修正夹具为先验证基本范围与实际xPSR填充，再按初始化标志要求运行期模式；不删范围断言或扩大栈。新增启动前真实SysTick pending，确保首条FP任务指令前确有尾链。专项`20261024-195607-7a97fb/`四参数通过，102输入另存快照。

### 49.2 当前执行

| 入口 | 当前不可变目录 | 结果 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-200303-310221/` | Rust295次/285不同测试体、Python78项PASS；86输入，新增六项纯selector/ABI/模式测试 |
| 完整MPU debug | `runs/qemu-mpu/20261024-200316-2d9a22/` | 27组/89次/27 ELF/102输入PASS |
| 完整MPU release | `runs/qemu-mpu/20261024-200823-e41b84/` | 27组/89次/27 ELF/102输入PASS |

两profile各四参数均FP/basic任务64轮，分别各65次运行期IRQ；debug首帧观察FP2/basic1次、嵌套133次、Handler拒绝266次；release首帧FP1/basic0次、嵌套131次、Handler拒绝262次。首次FP观察必须非零，CFSR0、寄存器无误，返回MSP一致，底部128 B测试哨兵保持。初始观察不是已完成任务轮次。

实际MSP硬件增量依次32/36/104/108 B，EXC_RETURN基本FFFFFFF1、扩展FFFFFFE1，帧内xPSR异常号15、填充位正确。独立ELF回执核对向量53、进入observer前的8 B手工前缀、实际BL目标和五组寄存器模式；不把这些局部增量当完整MSP峰值。State360 B/Packet120 B只进入专用测试固件，不改变生产RAM账。

当前runner AST的原43、启动95、故障39及新增IRQ43项转录检查通过；后者含四真实正样本与缺失/重复、身份/优先级、帧大小/返回/地址差/填充、进度/首次pending丢失及拒绝计数的负向样本，不算新增CPU进程。独立ELF检查器首版遗漏Capstone MCLASS模式导致序言断言失败，原脚本/错误记录保留，修正检查器后双profile通过；没有改CPU固件或放宽断言。

### 49.3 复用与剩余边界

本批没有重新执行native构建或独立调度。报告48的layout/core双profile、默认layout、兼容六构建/两既定SKIP及调度双profile各13确定性+1真实闭环，仅在完整输入/既有审查包/原始ELF/map/日志哈希核对后复用；不记新执行。局部预算、完整链缺口及所有完整预算/峰值标记不变，资源补账见[第15节](MPU_RESOURCE_BUDGET_v1.md#15-真实irq嵌套的局部硬件账)。

审查入口为`runs/mpu-irq-context-audit/20261024-v1/audit.ps1`及seal.ps1，最终核验状态取summary.json/seal.json；保留源码/文档、当前原始CPU输出和旧失败哈希。四参数仅覆盖Q八位策略、软件挂起IRQ37及耦合的PSP/MSP模式，不等于物理USART、全部交叉组合、NMI/BusFault/lockup、完整服务/来源/故障矩阵或F411四位策略验收。正常main/BSP、完整PSP/MSP/水位、持续业务/性能/长稳仍缺，W01/W03不关闭。本批没有探针枚举、串口或烧录，历史硬件批准不作为当前授权。

## 50. 首 SVC 校验链的具体资源依据 2026-10-24

归属W01、N03/N18/N22、K01/K06/K11。执行为Codex，独立签收待安排；本批只审查既有生产ELF/自动图，不修改运行源、宿主/Q夹具、正式入口、通用分析器、链接布局、调度策略或普通APP守卫。只有N01关闭。

### 50.1 具体路径与结果

从boot.S实际BL跟进`__cortexos_validate_bootstrap`及`startup::on_bootstrap_svc`，原图在debug三个原子TBB和release两个断言包装保留未知。逐项检查具体代码后，为这五个固定范围建立人工依据：三个原子函数枚举全部五个合法Ordering臂、SP分配/释放与全部调用；release两个包装跟进实际outlined/断言内层/panic_fmt直至panic-halt叶自循环，不靠符号名或noreturn提示消除缺口。原图未改，不能将本人工依据自动应用于其他ELF。

| profile | 同源native link-only输入 | 核对函数/具体合同 | 校验软件链上界 | 首SVC基本/扩展局部增量 |
|---|---|---|---|---|
| release | `runs/build/20261024_190703_8f8261_f411-nucleo_release_mpu-layout/` | 11函数/2合同 | 56 B | 100/172 B |
| debug | `runs/build/20261024_190746_8d1a95_f411-nucleo_debug_mpu-layout/` | 31函数/3合同 | 428 B | 472/544 B |

软件上界按每个调用点仍驻留量与被调成本合成，包含失败断言及调试前置检查。debug保守路径为40+168+16+16+24+104+48+12=428 B，并非仅正常分支或测得峰值。首SVC增量另加硬件32/104 B、最多4 B对齐和实际8 B push/pop前缀；同一ELF核对SVCall分派、唯一C调用、BL目标及随后的MSP复位，未来任务的PSP初始现场不重复计入MSP。详细字节范围和限制见[资源第16节](MPU_RESOURCE_BUDGET_v1.md#16-首svc校验链的具体elf依据)。

### 50.2 检查、失败样本与复用

`runs/mpu-bootstrap-stack-audit/20261024-v1/review.ps1`记录14条实际命令：固定ELF链审查、30项正/负控制，以及生产校验器/SVC和五个具体范围/不返回终点的反汇编。当前`bootstrap-chain-final.json`和`negative-controls-final.json`均通过；负向控制覆盖缺少人工依据、未知边/函数、空成本、递归、错误ELF/图哈希、表项/帧分配/新缺口、错误不返回叶/调用点驻留及硬件现场描述，不算新增宿主或CPU进程。

最初检查器按十进制字符串匹配Capstone的十六进制立即数输出，拒绝原子帧分配；保留`bootstrap_chain_v1.py`及错误记录，改为结构化寄存器/立即数比较。中间`bootstrap-chain.json`/v2脚本与加强固定图哈希/实际SVC/不返回线性路径后的v2回执保留，最终以正式命令生成的final文件为准。没有改固件、自动图或减少断言使其通过。

本批未重新执行宿主、QEMU、native或独立调度。完整输入和报告49审查包/原始产物核对后复用：宿主`20261024-200303-310221`为Rust295次/285不同测试体及Python78项；MPU debug`200316-2d9a22`/release`200823-e41b84`各27组/89次/102输入；native/兼容/独立调度保持报告48原范围及其哈希依据。不把30项开发控制加进这些历史执行数量。

### 50.3 尚未通过的门槛

上述增量相对于启动Thread被中断时的MSP，不包含Reset/main/run/scheduler父链、较高异常/NMI/HardFault、全部运行期服务/完成交付/故障链或F411运行水位。原生layout仍不可运行/烧录，改变配置、编译器、panic实现或LTO必须重核固定ELF；现有自动图的全链/完整预算标记仍false。本子链的具体普通调用依据成立，不等于8 KiB MSP或五任务/Idle的PSP预算通过。

审查及归档取`runs/mpu-bootstrap-stack-audit/20261024-v1/audit.ps1`、summary.json和seal.json；包含独立合成算术、当前输入/原始产物与失败哈希、源码/文档快照。手册1.55/1.48记录增量，W01及N03/N18/N22不关闭，普通保护APP、全部服务/上下文矩阵和F411业务/性能/长稳仍待验收。本批没有探针枚举、串口或烧录。

## 51. 启动提交父链与首 SVC 阶段合成 2026-10-24

归属W01、N03/N18/N22、K01/K06/K11，执行为Codex，独立签收待安排。本批沿报告50的具体校验链向上核对prepared-start调用者，不修改生产src、宿主/Q夹具、正式入口、通用分析器、链接布局、策略或普通APP守卫；只有N01关闭。

### 51.1 新增依据与结果

使用同一native release`20261024_190703_8f8261_f411-nucleo_release_mpu-layout`/debug`20261024_190746_8d1a95_f411-nucleo_debug_mpu-layout`及固定自动图。release的kernel::start_prepared普通根原已为256 B，本批重新核对；debug七处未知中，复用报告50的u8原子读，新增两种原子读、两种原子写、fetch_and及scheduler终末调用的六份具体依据。表内全部五个合法Ordering臂/错误panic/重试/SP写入及调用计入，不按单次常量裁剪；实际__start_first_task的SVC后为自循环且不写SP，解决终末BL后的fallthrough误缺口，不靠声明假定不返回。

| profile | 普通kernel根覆盖 | 普通kernel链 | SVC时run/kernel/scheduler驻留 | 从run计首SVC基本/扩展 | 从run计提交阶段最大值 |
|---|---|---|---|---|---|
| release | 25函数 | 256 B | 48+8+56=112 B | 212/284 B | 304 B |
| debug | 178函数 | 1120 B | 112+8+144=264 B | 736/808 B | 1232 B |

三个父函数核对恒定序言/所有调用点及无额外SP写入，三个父子边均为实际BL；普通链按调用点驻留与被调成本递归合成，包含普通错误/panic/调试检查，保留实际BKPT和SVC两个异常点。首SVC阶段另计报告50校验子链、硬件32/104 B、最多4 B对齐和8 B汇编前缀；普通提交路径与首SVC路径取最大值，不相加。细节及最深路径归[资源第17节](MPU_RESOURCE_BUDGET_v1.md#17-启动提交父链与阶段合成)。

### 51.2 检查与复用

`runs/mpu-start-parent-audit/20261024-v1/review.ps1`记录18条实际检查/反汇编命令。`start-parent-final.json`与`controls-final.json`通过；41项控制分别验证两个正向阶段值，以及未知边/函数/成本、递归、父边缺失/重复/非BL、父帧少计、具体表项/帧分配/缺口、终末SVC/自循环/SP与scheduler真实调用拒绝。控制只改内存中的期望/副本，不修改真实ELF、自动图或CPU状态，不是新增H/Q执行。初始start-parent.json/v1脚本及增加逐父函数恒定帧检查后的v2结果保留，最终取正式final文件；本批无待解释失败。

报告50的固定ELF/图/具体检查器与原始资料完整哈希复核后复用；运行源未变，本批没有重跑H/Q/native/调度。当前CPU基线仍为报告49的host`200303-310221`（Rust295次/285不同测试体、Python78项）、MPU debug`200316-2d9a22`/release`200823-e41b84`各27组/89次/102输入；native/兼容/独立调度保持报告48原范围，经完整输入与原始产物核对后复用。41项开发控制不累加到这些执行数。

### 51.3 生命周期与限制

在实际run中initialize/register已返回，不能再将它们的完整帧叠加到首SVC。成功校验后boot.S释放前缀并将MSP复位，再安装PSP/CONTROL、最后清BASEPRI；之后pending SysTick/PendSV与旧run/kernel/scheduler父帧不同时驻留。复位前允许的外部IRQ、更高异常/NMI/HardFault、BKPT诱发故障和失败停机路径的硬件处理另验，不能把普通软件链宣称为完整异常预算。

实际Reset/main父链、初始化/注册完整被调链、运行期服务/IRQ/完成交付/故障、五任务/Idle PSP及F411水位仍缺；304/1232 B不能用于签收8 KiB或推算总余量。原link-only仍不可运行/烧录，原自动图及完整预算/峰值标记不改。本批归档取`runs/mpu-start-parent-audit/20261024-v1/audit.ps1`、summary.json及seal.json，保留当前源码/文档与原始回执哈希；手册1.56/1.49记录增量，不关闭W01/N03/N18/N22。未枚举探针、打开串口或烧录，普通保护APP与F411验收门槛保留。

最终索引为`runs/mpu-fault-record-audit/20261024-v1/`的命令、回执、audit/seal与summary/seal JSON，包含当前源码/文档快照、ELF/map/原始输出及失败/中间输入哈希。本批没有探针枚举、串口、烧录或板上固件更改；板状态未重新核验，不继承历史硬件授权。README不增加普通APP/实机保证。

## 52. 注册调用链与启动健康安装深度 2026-10-24

归属W01、N03/N13/N18/N22，附N23回归；K01/K06/K11/K16。执行为Codex，独立签收待安排。补正常五镜像注册的固定ELF普通调用依据，并修正生产启动安装的栈深度；没有改内存布局、五栈/guard/容量、MPU/异常汇编、任务权限、优先级/时间片或普通APP守卫。只有N01关闭。

### 52.1 实现与固定ELF结果

原正常无hook注册根release2712 B/debug7644 B，从run计2760/7756 B。原最深debug路径在持有策略副本的服务闭包内进入健康安装/预采样。第一版只把预采样外移，最深路径转向watchdog HAL初始化，debug仅降200 B；最终将采样和健康安装均移出整个策略安装调用帧，从run计降至7156 B，累计600 B。原7756 B不是已测溢出，新7156 B也不是完整MSP峰值。

最终事务保持同一外层PRIMASK：全量预检、创建全部镜像、存在健康配置时预采样、通道/UART/策略安装、健康/心跳/watchdog、退出临界区后trace。健康安装不持有SERVICES的可变借用；普通任务/IRQ不能观察策略先于健康发布的中间状态。可恢复错误仍在副作用前；提交后内部失败是fail-stop，不承诺NMI/故障回滚。没有将业务闭包放进特权服务。

| profile | 当前native link-only | 注册普通根 / 含run | 函数 | text / Flash / 内核静态RAM |
|---|---|---|---|---|
| release | `runs/build/20261024_213821_84b72d_f411-nucleo_release_mpu-layout/` | 2712 / 2760 B | 37 | 114796 / 130492 / 27804 B |
| debug | `runs/build/20261024_213902_3d07c1_f411-nucleo_debug_mpu-layout/` | 7044 / 7156 B | 750 | 372724 / 388484 / 27928 B |

具体合同核对有限初始化器及其构造器实际指针写入、原子Ordering全部分支、纯表分派、私有TRACE_HOOK的清零/不可达绑定；包含普通错误/panic/调试前置检查，不把未知回调成本设为零。正常无hook合同不适用于Q可信观察器、Bench或任意回调。机械重定位仅改固定ELF/图标识、实际函数/调用点地址与依赖路径，原断言逻辑保留；旧/新各30项开发控制及逐函数递归合成另记。首SVC/提交阶段在新ELF重新核对，仍为软件56/428 B、含run的提交阶段304/1232 B。详见[资源第18节](MPU_RESOURCE_BUDGET_v1.md#18-五镜像注册普通链与健康安装深度)。

### 52.2 当前完整回归

| 入口 | 当前不可变目录 | 结果 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-214252-73451e/` | Rust295次/285不同测试体、Python78项PASS；86输入 |
| MPU debug | `runs/qemu-mpu/20261024-215805-5dbcb9/` | 完整27组/89次/27 ELF/102输入PASS |
| MPU release | `runs/qemu-mpu/20261024-220315-6e7407/` | 完整27组/89次/27 ELF/102输入PASS |
| 旧调度契约debug/release | `runs/qemu-scheduler/20261024-214204-contract-09a3da/`、`20261024-214234-contract-b7ec04/` | 各13确定性+1真实闭环PASS |
| 五板兼容与可信Bench | `runs/regression/20261024_214043/` | 六构建PASS、两既定SKIP；未执行硬件smoke |
| F411 core、layout | `formal-commands.json`所列core双profile、layout双profile及默认layout | 新构建PASS；layout不可运行/烧录，core仅编译不计CPU验收 |

上述均为本批新执行，不继承报告51的旧输入CPU结果。最后修改的IRQ夹具仅为Q输入，native/宿主/独立调度完整输入经核对未变，不重复构建它们。Q看门狗start新增cached-only诊断检查：所有已存在任务必须已有样本，检查本身不得增加全栈扫描；成功CPU路径及实际ELF调用另存回执，不证明物理IWDG。四IRQ参数两actor各64轮，GPR/FP错误均0、CFSR0，旧pending请求保留；不把增加的交错次数当完整压力验收。

正式审查另执行12条命令，包含before/after普通链、各30控制、新ELF父链、43/95/39/43项runner转录检查、双profile两组五镜像绑定及启动前缓存观察器调用回执。转录/审查不算新增宿主或CPU进程，也不替代完整矩阵。最终归档入口为`runs/mpu-registration-stack-audit/20261024-v2/audit.ps1`、summary.json及seal.json，记录原始命令/日志、源码/文档快照、ELF/图和旧失败哈希。

### 52.3 失败与中间样本

第一版完整双profile为debug`20261024-212237-426823`、release`20261024-212734-ec67c8`；第一版源码/回执保留于`20261024-v1/first-fix-source/`，不能当最终代码回归。第二版首次完整debug为`runs/qemu-mpu/20261024-214303-18d330/`，前85次通过、IRQ首参数失败，release未启动；102份输入均按原哈希冻结于其source目录，原日志/ELF不改写。

失败断言要求IRQ观察前后全部pending相等；实际right=0、left=67108864，即真实SysTick在检查期间新挂起，不是已有请求丢失。修正夹具先主动挂起PendSV并要求该旧位非零，拒绝调用后要求快照中所有旧位仍存在，允许新SysTick到达；不修改生产调度，不删除请求保留检查。随后完整重跑两profile取得52.2节当前样本，不拼接原失败前的85次作为当前PASS。

证据核验器曾因兼容构建的`meta:`字段、PowerShell外层UTF-16捕获、Python文本模式CRLF归一化，以及历史native/Q清单路径分隔符不一致而拒绝，均在写入summary/快照前。保留`audit_v1.py`至`audit_v4.py`及错误记录后，按实际元数据、严格BOM编码、原始字节解码和规范化相对路径选择历史快照；仍逐项强制源码/固件/原始输出哈希或字节相等，不改构建结果、CPU日志、固件或断言。这些是资料读取失败，不记作新增内核失败或CPU执行。

### 52.4 未关闭门槛

完整Reset/main父链、initialize普通链、注册阶段IRQ/NMI/故障、运行期服务/完成交付/Handler、五任务/Idle PSP、实际F411水位仍缺。register/initialize在首SVC之前已返回，阶段取最大值而非相加；不能以7156 B推算总余量或签收8 KiB。原自动图仍保留未解边和false完整链/预算/嵌套/运行峰值标记，正常main/BSP、完整服务/故障矩阵、持续业务/性能/长稳和独立签收均待验收。本批没有探针枚举、串口或烧录，不继承历史硬件授权。

## 53. 初始化普通链与固定容量启动横幅 2026-10-24

归属W01、N03/N18/N22/N23、K01/K06/K11/K16。执行为Codex，独立签收待安排。本批修改F411保护启动横幅的编码路径，补initialize普通软件链和当前Reset前缀；不是普通五任务APP发布，不关闭W01或新增N条目。只有N01关闭，普通配置编译守卫保留。

### 53.1 实现与资源依据

原initialize自动图在core::fmt::write有五个未知回调，不能给零成本。新`src/bsp/f411_boot_banner.rs`为保护配置编码可信快照，固定160 B载荷、最多九字节ASCII reset标签；五个八位小写十六进制值与u32十进制时钟保持原字段、格式和换行，最长文本135 B。非MPU APP/Bench仍走原BootWriter。没有堆分配、通用格式化业务闭包、新unsafe或硬件访问；实际寄存器读取及UART输出仍在原BSP/平台。数组尺寸不替代完整返回值/副本/被调帧的预算。

新native release`runs/build/20261024_222143_ebcaa9_f411-nucleo_release_mpu-layout/`、debug`20261024_222225_9283b4_f411-nucleo_debug_mpu-layout/`：initialize普通根500/4328 B，含run驻留548/4440 B，覆盖36/761函数；BoardContext::take根264/4280 B，横幅根460/1636 B。debug最深路径在HAL RCC/I2S PLL候选搜索，不因当前配置跳过而裁剪。原普通错误/panic/调试检查计入，硬件异常另列。注册/提交在新ELF重新核对仍2760/7156 B与304/1232 B，不继承旧地址。

具体合同解释debug ResetReason八臂、DMA四臂15调用、stopbits四臂8调用及范围迭代器末端UDF；表字节、落点、全部SP写入/释放和调用逐项核对。原图与通用分析器不改；核对范围、阶段生命周期与静态段见[资源19](MPU_RESOURCE_BUDGET_v1.md#19-初始化普通链与实际reset前缀)。text115652/374764 B、Flash131348/390524 B、内核静态RAM27804/27928 B，原64/8/56 KiB、五栈/guard/容量不变；layout不可运行/烧录。

### 53.2 当前执行

| 入口 | 当前不可变目录 | 结果 |
|---|---|---|
| 宿主 | `runs/host-tests/20261024-222616-5cc755/` | Rust301次/291不同测试体、Python78项PASS；88输入 |
| MPU debug | `runs/qemu-mpu/20261024-222629-f9c279/` | 完整27组/89次/27 ELF/103输入PASS |
| MPU release | `runs/qemu-mpu/20261024-223128-caacb6/` | 完整27组/89次/27 ELF/103输入PASS |
| 旧调度debug/release | `runs/qemu-scheduler/20261024-222528-contract-103e51/`、`20261024-222558-contract-d87ed6/` | 各13确定性+1真实闭环PASS |
| 五板兼容及可信Bench | `runs/regression/20261024_222406/` | 六构建PASS/两既定SKIP，无硬件smoke |
| F411 core双profile、默认layout及审计layout双profile | `formal-commands.json`所列不可变build目录 | 新构建PASS；不计普通APP或实机验收 |

本批均新执行。新增六个宿主测试覆盖八种现有reset文本、十六进制/十进制边界、六个字段互异、最大载荷及超长/非ASCII拒绝；逐字节比对原format输出。Q生产编排实际调用同源编码器，核对动态MSP前缀和固定向量/时钟尾部，仍为测试I/O、逻辑时钟与八位优先级，不是物理F411 UART。watchdog、五镜像、原89次CPU断言及IRQ寄存器/旧pending保留均保留。

初始化26、注册30、Reset14项开发正/负控制通过；43/95/39/43项runner转录检查、双profile启动绑定和cached-only watchdog前置检查回执通过。不把这些检查累加为H/Q进程，不把支持矩阵当完整N/K验收。来源为`runs/mpu-initialize-stack-audit/20261024-v1/review-accepted-commands.json`的前12项及`finish-commands.json`的Reset检查；后三处失败/整run缺口另列，不改写旧回执。

### 53.3 实际Reset与未通过的整run合成

当前向量初始MSP为0x20020000，Reset本体无SP写入；DefaultPreInit实际是8 B push/mov/pop，main前已返回。当前main包装8 B驻留，但真实选中link-only halt，不能把其包装当普通APP父链。Reset控制包含真实双profile正样本及向量/代码/目标变异拒绝；它不证明异步异常或当前layout可以运行普通业务。

向整个run组合已验证的初始化、注册和提交子链时，检查器仍拒绝：release prepare_checked的两处BASEPRI写入被自动图保守标记，debug set_mask有同类缺口，atomic_compare_exchange的Ordering表也未解决。`run-attempt.json`保留实际失败退出及输出，`run-gaps.json`逐函数/PC列出1/2处缺口，整run上界null、whole_run_verified=false。没有输出成功预算或执行其中未到达的十个控制，不能将三阶段最大值冒充整run证明。下一步先处理这些准备路径，再补正常main、允许的IRQ/NMI/故障嵌套与运行期/PSP。

### 53.4 检查器失败与归档边界

两次initialize检查器失败分别来自：Capstone MCLASS把原始0xDEFE称为trap而非GNU的udf #254；BL也属于其JUMP组，误被要求留在函数体内。保留`initialize_chain_v1.py`/v2、失败索引和原始输出，修正为核对确切陷阱字节、独立核对唯一直接调用及其驻留，再检查普通分支。Reset检查器最初错误预期DefaultPreInit是无栈bx lr，实际编译器生成8 B帧；保留`reset_prefix_v1.py`/失败，按实际六字节序列重新核对，明确增加8 B而不是放宽为零。固件/CPU输入和原图未因此改动。

`finish.ps1`在整run拒绝输出stderr时触发PowerShell NativeCommandError；其已成功的Reset回执保留，随后独立终端执行取得完整失败记录，未把观察错误当通过。最终证据核验取`runs/mpu-initialize-stack-audit/20261024-v1/audit.ps1`及summary/seal，保留前一报告哈希、当前输入快照、原始ELF/map/输出和各版检查器；成功归档不等于资源门槛通过。

最终核验器第一版仍查找未带前缀的parser日志而拒绝，尚未写summary/快照；保留audit_v1.py及错误记录后，读取实际accepted-*日志，计数和原始哈希要求不变，没有重命名或改写日志。

完整预算/运行峰值/整run/硬件标记继续false，正常保护APP、完整服务/异常矩阵、五任务/Idle PSP、F411性能/长稳与独立签收仍待验收。未枚举探针、打开串口或烧录，不继承历史硬件授权。README不增加运行或隔离承诺。

## 54. 整个run普通软件链与准备阶段依据 2026-10-24

归属W01、N03/N18/N22、K01/K06/K11。执行为Codex，独立签收待安排。本批只审查报告53的固定native ELF/图和三个已验证子链回执，不改生产src、H/Q夹具、正式脚本、链接/容量、MPU/调度或普通APP守卫。只有N01关闭。

### 54.1 三处具体依据

release prepare_checked在0x0801239A/23B0确实只执行MSR BASEPRI,r8，不写CONTROL/MSP/PSP；核对20+16+20=56 B序言、两套完整释放、所有SP写入及分支。原图在此保守停止，调用表只有5项；实际完整10项全部重建，其中新增5项为屏障和PRIMASK恢复调用。debug set_mask的MSR BASEPRI,r0保持16 B帧，停止点后原未计的dsb/isb两调用也补入。只清除gap而不补调用会少算，本批未采用该做法。BASEPRI改变异常屏蔽，并不是对时序或嵌套无影响。

debug u8 compare-exchange精确选择0x0800B840/1230 B及字节型LDREXB/STREXB，不能使用首个同名u32实例。TBB0x0800B888表04/13/25/37/49/00的五臂及各失败序0/2/4分支、失败序1/3错误出口均核对；25种合法枚举组合中15段独占重试、10个非法失败序组合。局部136 B，两个真实panic出口均以24+12=36 B进入实际halt自循环，普通链172 B。重试没有新SP压入，但没有证明迭代次数、完成时限或WCET。

### 54.2 整体普通链结果

| profile | 固定native link-only | run普通根 / 函数 | prepare_checked普通子链 | 首SVC基本 / 扩展 | run与首SVC取最大 |
|---|---|---|---|---|---|
| release | `runs/build/20261024_222143_ebcaa9_f411-nucleo_release_mpu-layout/` | 2760 B / 67 | 184 B | 212 / 284 B | 2760 B |
| debug | `runs/build/20261024_222225_9283b4_f411-nucleo_debug_mpu-layout/` | 7156 B / 1492 | 1000 B | 736 / 808 B | 7156 B |

现包含initialize、MPU初始化、准备、五镜像注册和提交的普通调用，保守计入错误/panic/调试分支。按每个调用点仍驻留帧与被调成本递归取最大，初始化/注册已返回帧不再叠加；数值由注册阶段主导，因此与原子阶段最大值相同，但报告53的整run拒绝/null当时仍是正确结果。旧失败不改写，当前证书单独保存。首SVC硬件/校验阶段仍按原生命周期分账，不将其硬件现场直接累加到注册峰值。

固定绑定仍是正常无trace hook和静态五镜像初始化器，不适用于Q可信观察器、Bench或任意回调。精确字节、帧、遗漏调用和所有Ordering分支见[资源20](MPU_RESOURCE_BUDGET_v1.md#20-整个run普通软件链与准备阶段)。原20根自动图及其未知标记未改，不会因为此人工证书而将所有根、PSP或完整预算升级为true。

### 54.3 检查与复用

`runs/mpu-run-stack-audit/20261024-v1/review.ps1`执行三条检查命令：五个精确指令范围、整体合成及35项开发控制。两profile正样本、旧三缺口仍拒绝、未知边/空成本/新gap/递归、CONTROL/PSP替换、帧分配/旧调用少计/屏障丢失、Ordering表/比较/独占重试/SP写入、panic返回及组件哈希不匹配均按预期判定，未修改实际ELF或源码。run-final.json、controls-final.json均通过，无待解释检查失败；这些不算新增H/Q执行。

本批没有重新执行宿主、QEMU或构建。完整输入、旧审查包和原始ELF/map/日志哈希核对后复用报告53：host`222616-5cc755`为Rust301次/291不同测试体、Python78项，MPU debug`222629-f9c279`/release`223128-caacb6`各27组/89次/103输入；native/core两profile、默认layout、兼容`20261024_222406`六构建/两既定SKIP及调度`222528-contract-103e51`/`222558-contract-d87ed6`各13+1保持原范围。不称当前重新构建或新CPU验收。

归档入口为`runs/mpu-run-stack-audit/20261024-v1/audit.ps1`、summary.json和seal.json，含固定组件哈希、逐函数独立合成算术、完整当前输入、源码/文档及原始产物。全局预算/嵌套/运行峰值/硬件标记继续false；仅whole_run_ordinary_chain_verified成立。

### 54.4 剩余门槛

真实正常main父链仍未生成，当前link-only包装不等于普通APP；准备/初始化/注册/提交阶段的IRQ/NMI/HardFault以及BKPT/UDF等硬件处理、运行期SVC/交付/IRQ/故障、五任务/Idle PSP和F411水位仍缺。2760/7156 B不能签收8 KiB、推算总余量或证明性能。普通APP/完整服务和异常矩阵/业务长稳/独立签收仍待验收，W01及N03/N18/N22不关闭。未枚举探针、打开串口或烧录，历史批准不作为当前授权，README不增加运行保证。

## 55. 普通IRQ链与PendSV分账 2026-10-24

归属W01、N03/N06/N18/N22、K01/K06/K11。执行为Codex，独立签收待安排。本批只审查报告53固定native ELF/图并复用报告54普通run依据；不改生产src、H/Q夹具、正式脚本、布局/容量、MPU/调度及普通APP守卫，只有N01关闭。

### 55.1 固定ELF结果

| 普通软件根 | release上界 / 函数 | debug上界 / 函数 |
|---|---|---|
| SysTick | 280 B / 24 | 1460 B / 282 |
| USART1、USART2各自 | 540 B / 38 | 1792 B / 506 |
| __cortexos_switch_context | 136 B / 15 | 764 B / 152 |
| PendSV含8 B MSP汇编前缀 | 144 B | 772 B |

恢复六个具体枚举表函数的完整调用表、逐指令SP深度、分支/返回和实际向量绑定；包含release UART两个BLEQ和release deliver释放后的零父驻留尾调用。新增debug内核回复闭包是固定内核转换，不是用户回调。PendSV核对21条真实指令和76 B函数体，分开R0所指PSP现场与MSP push/pop；含最大对齐的基本/扩展PSP现场76/212 B不代表任务栈总预算。具体地址/合同见[资源21](MPU_RESOURCE_BUDGET_v1.md#21-普通irq链与pendsv分账)。

固定ELF仍为release`runs/build/20261024_222143_ebcaa9_f411-nucleo_release_mpu-layout/`、debug`20261024_222225_9283b4_f411-nucleo_debug_mpu-layout/`，不可运行/烧录。Text115652/374764 B、Flash131348/390524 B、内核静态RAM27804/27928 B不变；原自动图20根及全局未知标记不改。

### 55.2 局部嵌套与未通过的启动粗界

生产F411四位/PRIGROUP=0策略中UART1/2和SVC为0，SysTick/PendSV均0xF0，不能把同级两低Handler再相互叠加。策略源码哈希与成功校验契约已核对，未实测当次F411寄存器；Q八位配置不替代该依据。

有效PSP建立后的普通SysTick+UART局部MSP贡献928/3360 B、PendSV+UART792/2672 B，含一次最大108 B抢占现场。最初线程异常帧在PSP，不重复计入MSP；全局SVC/故障/NMI和启动阶段另验。

整个run+UART未分窗口的粗叠为3408/9056 B，debug超过8192 B。两峰值是否同驻留尚未证明，注册深层在PRIMASK事务内，因此不是实际溢出或运行峰值；该粗界也不签收8 KiB。下一步需屏蔽状态与阶段敏感的启动窗口、实际普通main父链、运行期SVC/故障和五任务/Idle完整PSP。固定8 KiB、guard和容量不变，whole_boot_interruptible_bound_verified及全局预算/嵌套/峰值标记均false。

### 55.3 检查执行与证据复用

新证据目录`runs/mpu-handler-stack-audit/20261024-v1/`：`handler-final.json`保留四根的全部函数成本、六张表的具体合同、PendSV字节/现场与策略假设；审核器逐边独立递推。`controls-final.json`为83项正/负控制PASS，覆盖完整正链、空成本/未知/新gap/递归、表/分配/释放/新SP、旧调用驻留、条件BL遗漏、尾调用帧未释放及PendSV向量/银行/FP/前缀/目标变化。不计作新H/Q执行。

`review-commands.json`前两项PASS、第三项控制生成器FAIL：假设所有表前都有16位STR，debug内核回复闭包不满足而StopIteration；保留controls_v1.py和原stderr。修正为选择序言后的合适16位非SP/非分支/非调用指令注入PUSH，新执行`review-v2.ps1`及单独索引PASS。链检查的早期版本分别拒绝IT中的BLEQ、暴露新增可达回复闭包，原版本/拒绝记录不改；后者补实际40 B帧/全部10调用，而非赋零。

本批无新宿主/QEMU/native构建。核对报告54封存、全部当前运行输入和原始产物后复用报告53：host`222616-5cc755`为Rust301次/291不同测试体、Python78；MPU debug`222629-f9c279`/release`223128-caacb6`各27组/89次/103输入；调度`222528-contract-103e51`/`222558-contract-d87ed6`各13+1；兼容`20261024_222406`六构建PASS/两既定SKIP，native layout/core及默认layout保留原构建范围。原CPU样本含活动IRQ/FP/旧pending断言，但不是当前新增执行或F411通过。

本包`audit.ps1`、summary/seal保留当前源码/文档、全部旧证据哈希及原始输出；普通APP、完整预算/矩阵/长稳、F411与独立签收仍未完成。没有枚举探针、打开串口或烧录，不沿用历史授权。README不新增可运行/已隔离承诺。

## 56. 启动窗口与常量权限构造器 2026-10-25

归属W01、N03/N06/N18/N22/N23、K01/K06/K11/K16。执行为Codex，独立签收待安排。上一批补普通IRQ链形成了新依据；本批先核对旧ELF的实际可中断范围，再修改一处生产初始化表达式。只有N01关闭，普通APP守卫不变。

### 56.1 旧ELF启动窗口

`runs/mpu-startup-window-audit/20261024-v1/`检查报告55固定debug ELF的外层free：0x08041428关闭中断，0x08041436进入注册体。19个嵌套free保存/重新加载原PRIMASK，经实际is_active和CBNZ恢复菱形，入口已屏蔽时不执行enable；646个普通可达函数没有清PRIMASK或切换栈银行。保守半字扫描也扫描表数据，未知调用/帧/gap拒绝；依赖可信ABI/内核内存正确性、正常NoHook绑定，故障/NMI另验。

只排除始终屏蔽的注册体，保留24 B外层及全部祖先/其余被调帧后，普通UART可中断run为6700 B。加108 B硬件现场及1792 B UART为8600 B，仍超过8192 B；原9056 B粗界不改写，均非实测溢出。最深可中断路径已转向事务前的Manifest::policy、policy、PolicyBuilder::new；因此不能只凭注册事务屏蔽就签收8 KiB。

32项开发控制通过，包含恢复槽/极性/目标、丢失disable、绕过恢复分支、额外CPSIE/MSR、未知/空成本/gap/递归、辅助函数与Active常量变异。窗口回执和完整逐函数算术另存window-checkpoint-v2.json/controls-final.json，不计CPU用例。

### 56.2 实现与新native依据

`src/protected_app_config.rs`将局部空PolicyBuilder改为`const { ...::new() }`，继续原全部define/grant/错误检查；未引入全局可写权限表、堆、unsafe、额外临界区或布局/容量变化。新增一项宿主常量/运行时初值等价与独立授权状态测试；生产2520种身份分配的完整权限矩阵继续执行。

新debug的首初始化调用为从只读Flash复制528 B全零值，不再调用原1168 B局部帧的运行时new；所有其他被调目标和次数保留，policy自身局部仍2592 B。release此前已折叠new，局部568 B不变。新ELF单独重验policy普通根release652 B/4函数、debug3012 B/69函数，debug较旧3844 B减少832 B；当前Operation::kind的27臂表、SP写入/释放与完整调用重新核对，13项开发控制通过。最深子链转到420 B数组迭代器构造，不能从整体界直接扣1168 B。

| 当前native link-only | Text | Flash载荷 | 内核静态RAM |
|---|---|---|---|
| release `runs/build/20261025_000436_dd3c5a_f411-nucleo_release_mpu-layout/` | 115484 B | 131180 B | 27804 B |
| debug `runs/build/20261025_000519_6e8cb8_f411-nucleo_debug_mpu-layout/` | 374980 B | 390740 B | 27928 B |

相对旧Flash为-168/+216 B；64/8/56 KiB、五arena/栈/guard及业务容量不变，layout仍不可运行/烧录。新policy指令、常量、独立子链和完整输入归`runs/mpu-policy-init-audit/20261025-v1/`的native-policy-final.json、policy-chain-final.json和policy-controls-final.json，详细分账见[资源22](MPU_RESOURCE_BUDGET_v1.md#22-启动可中断窗口与常量权限构造器)。

### 56.3 新执行基线

| 正式入口 | 当前不可变目录 | 结果 |
|---|---|---|
| 宿主 | `runs/host-tests/20261025-000906-7de030/` | Rust302次/292不同测试体、Python78项PASS，88输入 |
| MPU debug | `runs/qemu-mpu/20261025-000920-dad36e/` | 完整27组/89次/27 ELF/103输入PASS |
| MPU release | `runs/qemu-mpu/20261025-001423-f3682e/` | 完整27组/89次/27 ELF/103输入PASS |
| 独立调度两profile | `runs/qemu-scheduler/20261025-000818-contract-ac383d/`、`20261025-000849-contract-674bba/` | 各13确定性+1真实闭环PASS，contract_gaps=0 |
| 五板可信APP及Bench兼容 | `runs/regression/20261025_000658/` | 六构建PASS、两既定SKIP，无硬件smoke |
| native layout/core两profile及默认layout | 本包formal-commands.json所列build目录 | 新构建PASS，不算普通保护APP或实机验收 |

本批上述均为新执行，不沿用旧CPU结果冒充当前通过。Q生产编排运行同源常量权限构造，五worker/旧pending/IRQ/基本及FP现场断言保留；仍为八位优先级和测试I/O，不能替代F411四位优先级、物理UART/IWDG/控制或长稳。DebugMonitor不受支持刺激等既有缺项仍须F411补验，27组通过不代表全部N/K完成。

### 56.4 保留的检查失败与验收边界

第一版窗口读取器误要求is_active紧邻前必须是LDR；非unit返回的free在加载原r0后还保存r1/r2返回值。原脚本和拒绝保留，修正为核对调用前最后一次r0写入仍为原槽位加载，并加强完整恢复菱形。原生常量检查器第一版只收集MOVW/MOVT，遇到实际MOV.W r2,#528而KeyError；保留版本/错误，按实际立即数指令补读并检查R0栈目的地址，仍要求528 B全零只读常量。两次均为检查器拒绝，不是固件CPU反例，没有改固件或判据使检查通过。

新ELF的完整run、首SVC/准备、有限初始化器/NoHook、IRQ和PRIMASK窗口合同尚未全面重定位；旧2760/7156 B及8600 B属于旧固定ELF，不是当前整体证书。下一步先匹配精确函数身份、重新检查新PC/表/调用及原假设，再重算整体与可中断界，未知项必须保留null，不能直接减832或1168 B。current_run_certificate_relocated/current_irq_certificate_relocated/current_window_certificate_relocated及完整预算/峰值/全局嵌套均false。

当前源码/固件/map/工具、完整H/Q输入、原始输出和旧证据哈希由本包audit/summary/seal核验归档。普通main、SVC/故障/NMI、五任务/Idle完整PSP、完整矩阵、F411性能/长稳及独立签收仍缺，W01不关闭；未枚举探针、打开串口或烧录，不沿用历史授权，README不增加能力承诺。

## 57. 当前ELF的普通链与UART启动窗口 2026-10-25

归属W01、N03/N06/N18/N22/N23、K01/K06/K11/K16。执行为Codex，独立签收待安排。上一批已修改常量初始化并完成新H/Q/构建，本批只在同一固定native ELF重新执行具体合同，不改生产src、正式脚本、H/Q夹具、布局/容量/guard、掩码/调度或APP守卫。只有N01关闭。

### 57.1 当前代码与调用链

固定native仍为release`runs/build/20261025_000436_dd3c5a_f411-nucleo_release_mpu-layout/`、debug`20261025_000519_6e8cb8_f411-nucleo_debug_mpu-layout/`，layout不可运行/烧录。`runs/mpu-relocated-stack-audit/20261025-v1/`按profile隔离14个模块，对既有合同主体作AST机械重定位：159个精确函数身份/字节偏移引用及一个只读Active=0字节重新核对，56个release模块中的非活动debug常量不执行。原帧、分支、调用、拒绝逻辑保留，生成物字节可重现，审计另逐函数独立计算成本。

| 当前普通软件量 | release | debug |
|---|---|---|
| 整个run / 覆盖函数 | 2760 B / 67 | 7156 B / 1490 |
| 首SVC基本 / 扩展阶段 | 212 / 284 B | 736 / 808 B |
| 普通run与首SVC取最大 | 2760 B | 7156 B |
| SysTick | 280 B | 1460 B |
| USART1、USART2各自 | 540 B | 1792 B |
| 切换C根 / 含PendSV 8 B MSP前缀 | 136 / 144 B | 764 / 772 B |

重新核对首次SVC向量槽11与实际SVCall/Handler别名，初始化/注册/提交、有限初始化器/正常NoHook、BASEPRI、u8 compare-exchange及六个Handler表。原25种Ordering组合、15段独占重试、两个panic出口、条件BL和零驻留尾跳均保留。PendSV的任务PSP保存与MSP分账不变；基本/扩展76/212 B只含上下文与最大对齐，不是完整PSP。

### 57.2 当前UART窗口界

F411四位/PRIGROUP=0策略仍为UART1/2与SVC优先级0、SysTick/PendSV同级0xF0。当前外层free及19个嵌套free保持已有PRIMASK，646个注册体函数没有清掩码或改栈银行，排除该调用时外层24 B及祖先帧仍保留。

当前debug实际可中断普通run上界为5868 B，最深经事务前policy和420 B数组迭代器构造；加108 B最大现场和1792 B UART为7768 B，普通run7156 B与首SVC均不超过该部分界。release未细化屏蔽的保守普通run+UART为3408 B。运行期SysTick+UART为928/3360 B，PendSV+UART为792/2672 B；都是限定部分贡献，不是全局嵌套证明。

7768 B由当前指令和调用点重新计算，不是旧8600 B直接减构造器帧；旧8600/9056 B样本不改。该界从run入口计，未含真实正常main父链、运行期SVC/故障/NMI和完整任务PSP，不能把与8192 B的差额称为系统可用余量，也不是水位/溢出或WCET测量。详细账目见[资源23](MPU_RESOURCE_BUDGET_v1.md#23-当前elf的普通链与uart启动窗口)。

### 57.3 检查与复用范围

本包review.ps1的两profile检查通过，controls.ps1的95项开发控制通过：五个普通根的未知/空成本/gap/递归，首次SVC向量、六表/分配/新SP/旧调用驻留、两个条件BL、PendSV向量/银行/FP/前缀/目标、BASEPRI/屏障、注册掩码恢复及Active常量变异。仅修改内存读取视图，不改实际ELF/图或源码；这些不计新H/Q执行。

重现检查第一版把Windows Path.write_text生成的CRLF字节与LF-only encode比较而拒绝；generate_v1.py、generation-command.json及原stderr保留，无新回执输出。修正为按平台os.linesep计算精确存储字节，不剥离/归一化实际文件；generation-verify-v2.ps1重新生成比较14份文件，全部与原SHA256一致。没有修改生成合同或降低指令/栈判据。

本批无新宿主、QEMU或构建。核对报告56封存、全部当前源输入和原始产物后复用：host`20261025-000906-7de030`为Rust302次/292不同测试体、Python78；MPU debug`000920-dad36e`/release`001423-f3682e`各27组/89次/103输入；调度`000818-contract-ac383d`/`000849-contract-674bba`各13+1；兼容`20261025_000658`六构建/两既定SKIP，native layout/core双profile及默认layout保留原构建范围。Q八位/测试I/O、DebugMonitor不支持刺激等既有F411缺项不因此补齐。

本包audit/summary/seal核对精确身份/偏移、合同AST主体、完整调用递推、输入/固件/map/原始日志及源码/文档快照。current_run_certificate_relocated/current_irq_certificate_relocated/current_window_certificate_relocated为true，窗口仅限上述debug UART边界；完整预算/峰值/全局嵌套/正常APP/实机仍false。下一步直接补运行期SVC/交付、故障/NMI、完整PSP及正常main父链，不重复重做普通run。未枚举探针、打开串口或烧录，历史批准不作当前授权，W01和普通APP守卫保留。

## 58. 运行期SVC与实际异常入口 2026-10-25

归属W01、N03/N06/N18/N20/N22、K03/K06/K09/K11/K14。执行Codex，独立签收待安排。固定ELF仍为报告56的native layout release`20261025_000436_dd3c5a_f411-nucleo_release_mpu-layout`与debug`20261025_000519_6e8cb8_f411-nucleo_debug_mpu-layout`，不可运行/烧录。本批不改生产src、正式脚本、H/Q夹具、权限/掩码/调度、布局/栈/guard/容量或普通APP守卫，只有N01关闭。

### 58.1 完整运行期普通SVC链

`runs/mpu-runtime-handler-audit/20261025-v1/`先保留原严格图的SVC与故障null清单，再对八个具体函数九张TBB/TBH建立字节、类型/索引、SP与完整调用依据。ELF重复命名的`$d`/`$t`逐符号读取，不以丢失重复项的字典猜数据边界；五份生产源码类型绑定以SHA256固定。索引合法性保留Operation1-29/240及所有原调用，错误Result表的填充不视为合法变体。

release解码/原生分派/RPC接受的调用分别0→5、16→43、14→17；debug版本分派/解码20→58、3→107，权限表0个、两个错误转换各1个，另核对release断言包装的8 B驻留及实际不返回终点。逐指令CFG检查每处SP深度、完整调用/条件调用和恢复出口，未知成本/递归/gap不能隐去。普通不返回终点的被调链成本仍完整保留，BKPT/UDF触发的硬件处理另计。

| 当前普通软件根 | release | debug |
|---|---|---|
| `__cortexos_syscall`上界 | 1412 B | 5040 B |
| 完整覆盖函数 | 87 | 1136 |
| 未解普通成本/gap | 0 | 0 |
| 故障Rust/输出链 | null | null |

release最深经send_inner、pump、copy_packet和memcpy；debug经内核分派、log_submit、publish/pump、等待者选择与比较器。完整逐函数递推独立复算，不按一个局部帧或固定请求大小代替整条链；不是硬件异常嵌套、WCET或水位测量，详细账见[资源24](MPU_RESOURCE_BUDGET_v1.md#24-运行期svc与实际异常入口)。

### 58.2 实际向量与未解故障

SVCall槽11真实PSP分支仅`mrs r0,psp; mov r1,lr; b.w __cortexos_syscall`，额外MSP软件0 B、不重置MSP或重走启动；任务32/104 B硬件帧及对齐在PSP。四故障向量选择MSP/PSP帧指针后尾跳Rust入口，汇编额外分配0 B，但没有应急栈/复位，绝不代表故障C/硬件成本为0。

NMI槽2实际DefaultHandler_为8 B保存后自循环，无新RAM首故障记录、不喂狗，不承诺恢复或已执行CPU NMI刺激。限定加一次108 B最大硬件现场及8 B软件，SVC+NMI部分界release1528 B/debug5156 B，从run入口计的普通/UART+NMI部分界3524/7884 B。SVC/UART同级0不互抢，SysTick/PendSV同0xF0，不套用Q八位策略。未含故障Rust/升级/全嵌套、真实正常main或完整PSP，不能据7884 B签收8 KiB或将差额当可用余量。

故障`core::fmt::write`两profile各有五个未知间接调用，debug另有0x0800B3E8处原子compare-exchange的表缺口；它不是此前u8实例，不能按名字套合同。fault_ordinary_upper_bytes仍null。后续优先有限绑定或保持诊断字段/传输上界的固定有界编码，再按实际故障优先级/驻留父帧合成；不扩大8 KiB或删guard/缩容量，未知不等于已证明安全或已观测溢出。

### 58.3 执行、保留失败与复用

review.ps1完成specs/SVC/entries后，首版69项开发控制中的debug-panic-halt-must-not-return失败：控制误以为debug解码也有release式trap落空。保留controls_v1.py、controls-final.json、命令索引和原stderr；v2先检查原始正向证据，再对debug直接测试实际不返回证明，release仍验证变异后落入trap的拒绝。review-v2.ps1的69项开发控制及原null清单重现均通过，没有修改固件、索引、SP判据或原失败。

清单首版因严格reachable遇未知callee停止，改用仅枚举已知边的清单遍历，但最终预算仍用严格bound，未知故障成本仍null。SVC读取器前两版把slice_index_fail视为会返回，落入UDF误报；保留svc_chain_v1/v2.py及原错误，最终按实际callee的CFG证明不返回，保留其全部成本。合法ProbeScalar索引239没有被删掉；主表中间回执仍有缺口，补RPC/错误转换后才取得上述完整普通SVC量。

69项控制涵盖正向链、未知/空成本/gap/递归、八函数表/帧/索引/新SP/原调用、实际向量/银行/尾跳、非法枚举、不返回终点、断言驻留及源码哈希。仅变异内存读取视图，实际ELF与原自动20根图不变；开发控制不累加CPU用例。

本批无新宿主/QEMU/native构建或硬件执行。完整输入与原始产物哈希核对后复用报告56：host`20261025-000906-7de030`的Rust302次/292不同测试体及Python78；MPU debug`000920-dad36e`/release`001423-f3682e`各27组/89次/103输入；独立调度`000818-contract-ac383d`/`000849-contract-674bba`各13+1；兼容`20261025_000658`六构建/两既定SKIP，native layout/core双profile及默认layout保留原构建范围。Q测试I/O、八位优先级、DebugMonitor不支持刺激等F411缺项不因此补齐。

本包audit/summary/seal核对既有封存、ELF/图、完整输入/原始日志、独立成本、调用保留、69控制及源码/文档快照。runtime_svc_ordinary_verified、exception_entry_bindings_verified、nmi_ordinary_prefix_verified为true；fault_ordinary_verified、complete_budget_verified、runtime_peak_verified、interrupt_nesting_verified、normal_app_verified、hardware_access均false。下一批补故障Rust/输出链与全嵌套、完整PSP/正常main及CPU边界；普通APP守卫、W01/W02、F411与独立签收全部保留。未枚举探针、打开串口或烧录，历史批准不代替当前授权。

## 59. 固定故障文本与普通故障调用链 2026-10-25

归属W01/W03、N03/N18/N19/N22、K06/K14。上一批关闭运行期SVC普通链，本批针对已确认的故障通用格式化缺口修改生产实现；执行Codex，独立签收待安排。普通APP守卫、权限/调度/掩码、64/8/56 KiB及五栈/guard/业务容量不变，只有N01关闭。

### 59.1 生产改动与等价契约

新增`src/task/fault_text.rs`，以固定ASCII片段、20 B十进制/8 B十六进制数组和静态内核Sink输出MPU_FAULT。`protection.rs`仍先claim并发布同一个Record，再由`log::fault_write_record`消费本地记录和尝试取得的权限描述；不读取故障任务私有字符串，不接受用户回调，不需要堆或整行缓存。原字段顺序、Some/None、Trusted/Protected完整域/栈/权限描述、数字格式及CRLF逐字节保持。

FaultWriter共享原4,194,304次状态读取预算，首失败直接结束，不输出后续片段/重试/重新给预算。正常日志、兼容模式、探针结果的既有可信格式化接口保留；没有把业务闭包或fmt::Arguments增加为系统调用参数。最小记录仍76 B，安全现场范围、持锁不等待、停机和不喂狗策略不改。契约见[故障基线](FAULT_DIAGNOSTICS_v1.md)。

### 59.2 新正式执行

| 范围 | 不可变目录 | 实际结果 |
|---|---|---|
| 宿主 | `runs/host-tests/20261025-014918-6675c9/` | Rust308次/298不同测试体、Python78项PASS，90输入 |
| 先行故障专项debug | `runs/qemu-mpu/20261025-015006-48fda0/` | 六场景PASS，单ELF；与后续完整矩阵分列 |
| MPU完整debug | `runs/qemu-mpu/20261025-015523-a8cb4d/` | 27组/89次/27 ELF/104输入PASS |
| MPU完整release | `runs/qemu-mpu/20261025-020026-7edf4f/` | 27组/89次/27 ELF/104输入PASS |
| 独立调度两profile | `runs/qemu-scheduler/20261025-015436-contract-179e7c/`、`20261025-015506-contract-1062c2/` | 各13确定性+1真实闭环PASS，contract_gaps=0 |
| 五板可信APP/Bench兼容 | `runs/regression/20261025_015314/` | 六构建PASS、两既定SKIP，无硬件smoke |
| native layout/core两profile及默认layout | 本包formal-commands.json所列五个目录 | 新构建PASS，layout不可运行/烧录 |

以上均为本批新执行，不沿用旧CPU结果冒充当前通过。六项新增宿主测试覆盖数值/权限极值、完整域描述与usize不截断、全部32种有效位、每个片段失败停止、整条文本的逐轮询预算边界及禁用/TXE/TC失败。原并发首记录/无效帧/同步/业务回归保留，部分共用内部测试在不同目标重复执行仍不计新独立测试体。

Q六故障参数继续真实MPU/异常/生产记录/LOG_LOCK及有界UART算法，四种成功传输逐字节比较旧格式，同时断言polls=writes+calls。新正向UsageFault为275字节/40片段/315次状态读取，guard为261/38/299，持表136/24/160，持日志156/26/182；禁用0读/0写，永久忙恰4,194,304读/0写，后二者仅尝试首片段。测试参考formatter和512字节捕获区只在Q观察夹具，不属于native生产故障链。

Q仍是八位优先级/测试I/O，不是物理UART、F411四位策略、10秒产品停机或IWDG复位验收。DebugMonitor不支持刺激、真实BusFault/NMI/全部帧与服务矩阵等既有缺项保留，不将27组通过视为全部N/K关闭。

### 59.3 当前native故障链

固定新layout为release`runs/build/20261025_015042_c82bc3_f411-nucleo_release_mpu-layout/`与debug`20261025_015128_d67da7_f411-nucleo_debug_mpu-layout/`。Text为121608/375336 B，Flash137304/391096 B，内核静态RAM27804/27928 B；Flash较旧增加6124/356 B，布局/容量不变。

新故障根无可达core::fmt格式化器或未知间接调用。release普通根148 B/13函数，C局部80 B；debug在原自动图保留三处原子表null后，具体检查32位load/store/compare-exchange的五种Ordering、真实表映射、全部SP/调用和不返回出口，普通根1364 B/133函数，C局部400 B。三处局部88/88/152 B，比较交换核对15个宽字LDREX/STREX体，不按同名套旧u8合同。独立逐函数递推核对，不改原自动20根或把人工结果传播到其他根。

具体指令、原始缺口、逐函数算术和开发控制归`runs/mpu-fault-text-audit/20261025-v1/`的native-final/fault-final/controls-v2-final及审查命令原始日志。首版34项控制中load/store的两个不返回反例有错误预期：这两个函数的平衡SP合同不必依赖panic不返回；CAS终末调用则依赖。保留controls_v1.py、controls-final.json及原命令/日志，v2对前两者直接检查实际不返回端点，CAS保留全表终末落空拒绝；检查器、生产代码、预算和已证明成本没有放宽。细节与待合成条件见[资源25](MPU_RESOURCE_BUDGET_v1.md#25-固定故障文本与新elf故障链)。

正式controls-v2.ps1的34项开发控制PASS：两profile正向根、未知/空成本/gap/递归、格式化器可达性、三表/帧/索引/新SP/原调用、非法Ordering填充、不返回端点及宽字独占体变异。它们仅变异读取视图，不改实际ELF或累加CPU用例。

### 59.4 退出与未验收

本包audit/summary/seal核对报告58封存、明确源码增量、新H/Q/正式构建输入、ELF/map/原始日志、独立成本及源码/文档快照。fault_ordinary_verified为true，但仍不含故障发生时的驻留父帧、硬件现场、升级/NMI/全嵌套、正常main或完整PSP。其他run/IRQ/窗口/运行期SVC旧绝对地址证书在新ELF尚未重新绑定，对应current_*_certificate_relocated为false；不直接拼接旧7768/7884 B和新1364 B作当前签收或实测溢出结论。

complete_budget_verified/runtime_peak_verified/interrupt_nesting_verified/normal_app_verified/hardware_access仍false。下一步重新绑定其余具体合同并完成真实阶段/故障嵌套与完整PSP/正常main，不扩大8 KiB或删guard/缩容量。普通APP守卫、W01/W03、N19和全部F411门槛保留；未枚举探针、打开串口或烧录，不沿用历史批准。

## 60. 致命故障MSP重基与限定预算 2026-10-25

归属W01/W03、N03/N06/N18/N19/N22、K01/K06/K11/K14。执行Codex，独立签收待安排；只有N01关闭。上一批完成固定故障文本，本批先复核其余旧地址合同，再根据明确的保守预算阻断修正致命故障入口；不改变普通APP守卫、8 KiB预算或业务容量。

### 60.1 改造前依据

`runs/mpu-exception-budget-audit/20261025-v1/`在报告59固定ELF重新生成14模块/216常量并执行两profile普通run/首SVC/IRQ/UART窗口，95开发控制PASS。数值仍2760/7156 B及3408/7768 B启动UART部分，故障根仍148/1364 B，四故障前缀未重基。

debug普通run叠最大故障硬件帧和诊断为8628 B；启动UART叠一次故障与NMI为9356 B，保守界超过8192 B。该结果没有证明独立最深分支必同时可达或已发生实际溢出，但不能支持资源门槛；msp-before.json及原ELF/依据保持不变，不改容量/判据消除阻断。

### 60.2 实现与CPU新场景

`src/arch/cortex_m/fault.S`四入口在任何Rust帧前屏蔽普通IRQ，保存原MSP/PSP帧指针及EXC_RETURN到R0/R1，将MSP设为既有链接_stack_start、ISB后尾跳Rust。没有push/C调用或新内存，不改PSP/CONTROL/返回编码；旧MSP父链被丢弃、可能覆盖、不析构、不恢复。原始地址仍写记录，但MSP帧不被当作安全任务帧读取，规范PSP规则保留。这是全系统fail-stop，不支持域恢复，也不能补救未能进入入口的硬件压栈失败/lockup。契约见[故障基线](FAULT_DIAGNOSTICS_v1.md)。

Q fault-matrix保留0-5，追加6/7。Thread/MSP在启动前无当前PID，IRQ37 Handler/MSP则由可信任务实际触发；二者把MSP置0x2001E100后UDF/FORCED HardFault，原帧均0x2001E0E0。CPU断言F9/F1、重基后采样MSP高于0x2001F000、链接顶部0x20020000、PC未知、原哨兵不变及tick/feed不推进；Handler还核对NVIC活动IRQ37=32。原六项持锁/坏PSP/有界输出保留，六种成功传输逐字节保持旧文本。Q普通故障观察门面还核对传入Record与已发布RAM完全一致。

### 60.3 正式新执行

| 范围 | 不可变目录 | 结果 |
|---|---|---|
| 宿主 | `runs/host-tests/20261025-022719-d1aa1d/` | Rust309次/299不同测试体、Python78项PASS，90输入 |
| 先行故障专项debug | `runs/qemu-mpu/20261025-022426-7df273/` | 八参数PASS，单ELF，另列不冒充完整矩阵 |
| MPU完整debug | `runs/qemu-mpu/20261025-023203-68ad28/` | 27组/91次/27 ELF/104输入PASS |
| MPU完整release | `runs/qemu-mpu/20261025-023710-14fd87/` | 27组/91次/27 ELF/104输入PASS |
| 独立调度两profile | `runs/qemu-scheduler/20261025-023116-contract-b62277/`、`20261025-023146-contract-6f79a1/` | 各13确定性+1真实闭环PASS，contract_gaps=0 |
| 五板可信APP/Bench | `runs/regression/20261025_022955/` | 六构建PASS、两既定SKIP，无硬件smoke |
| native layout/core双profile及默认layout | 本包formal-commands.json的五目录 | 新构建PASS，layout不可运行/烧录 |

宿主新增深MSP参数/返回编码/哨兵边界一项，原三项selector覆盖扩至八参数，原业务/同步/文本/FP/IRQ回归保留。Q仍为八位优先级/测试I/O和观察后退出，不替代F411四位、物理UART/IWDG、10秒停机或性能/长稳；DebugMonitor等原必需F缺项不因此关闭。

### 60.4 当前ELF与限定合成

`runs/mpu-fault-stack-audit/20261025-v1/`的当前native为release`20261025_022733_a273e5_f411-nucleo_release_mpu-layout`和debug`20261025_022817_fc28b7_f411-nucleo_debug_mpu-layout`。Text121660/375388 B、Flash137356/391148 B、内核静态RAM27804/27928 B；Flash各增加52 B，原64/8/56 KiB、五栈/guard及容量不变。

当前14模块机械绑定与原AST主体一致，全部普通run/首SVC/IRQ/UART窗口合同重新执行。八函数九张SVC表及三张原子表保留尺寸/帧/前缀/合法索引，重新核对实际表/索引字节、原调用与新增调用/SP及不返回依据；合法ProbeScalar编码未删。普通run2760/7156 B、SVC1412/5040 B、故障148/1364 B均由当前ELF独立递推。

实际四向量逐条验证捕获顺序、MSP链接常量、银行/屏障/尾跳及无前缀分配，运行期SVC仍只走PSP尾跳，NMI仍为8 B默认停机体。故障根所有Thumb区间核对无FP指令，真实literal/data映射另记，不解释为lazy支持。重基前保守计两层故障/升级硬件现场和一次NMI，重基后诊断/再升级/NMI独立计算，不叠加已丢弃的旧MSP父帧。

| 限定阶段 | release | debug |
|---|---|---|
| 启动/UART重基前 | 3408+3×108+8=3740 B | 7768+3×108+8=8100 B |
| 诊断重基后 | 148+2×108+8=372 B | 1364+2×108+8=1588 B |
| 运行期SVC重基前 | 1412+3×108+8=1744 B | 5040+3×108+8=5372 B |
| 三阶段最大 | 3740 B | 8100 B |

这仅从run入口计，不含真实正常main父链、完整PSP、全部异常/来源矩阵或实测水位；92 B差额不能称系统余量。原始图仍20根且完整预算标记false，具体人工依据不写回原图。明细归[资源26](MPU_RESOURCE_BUDGET_v1.md#26-致命故障msp重基与限定预算)。

### 60.5 开发控制与退出边界

当前95项基础控制及145项跨根/表/入口控制PASS，共240项，不累加CPU用例。后者覆盖SVC/故障未知/空成本/gap/递归、十一函数表/索引/帧/新增SP/原调用、四向量原指针/返回保存、错误PSP/MSP银行/链接顶部/屏障/尾跳/额外push、运行期SVC、NMI返回、FP指令及超预算拒绝。变异仅内存读取视图，原ELF/源/失败不改。

组合检查首版误将debug SVC中的16 B纯Arguments::new_const叶子当成故障formatter；该叶子原已在报告58，无调用/用户回调。保留after_v1.py及原失败，修正为故障根禁止fmt、SVC只允许该精确常量叶子。第二版附加FP扫描误解码panic_bounds_check末尾8 B字面地址；原after_v2.py/日志及精确$t/$d诊断保留，第三版按全部真实映射分别解码代码和记录数据，仍拒绝未知代码/FP。生产代码、成本、合法索引和8192 B判据未为这些误报放宽。

本包audit/summary/seal核对报告59封存、六项明确源码增量、改造前证据、新H/Q/构建/日志/ELF/map、AST主体、独立算术/索引及源码/文档快照。四项current_*_certificate_relocated、fault_ordinary_verified和run_handler_partial_envelope_verified为true；complete_budget_verified/runtime_peak_verified/interrupt_nesting_verified/normal_app_verified/hardware_access仍false。下一步直接补完整PSP、正常main父链、水位和剩余CPU边界；只有N01关闭，W01/W03与全部F411/独立签收门槛保留，未枚举探针、打开串口或烧录。

## 61. 静态任务入口与普通PSP子链 2026-10-25

### 61.1 实现与范围

五固定业务镜像改用`StaticTask::ENTRY`和`BootImage::zeroed_static<T>`，新`enter_static<T>`只读取原头的state指针，直接调用编译期worker，不调用可写entry。原头/镜像描述、零有效性/所有权前提、arena/栈/guard、授权/调度及业务容量不变；旧可信动态构造及同类型不同入口语义保留。没有新增SVC注册/特权业务闭包或正常APP开放。

宿主新增三个测试：五类型实际进入正确worker/state、以同ABI合法函数替换RX头内entry后仍进入固定worker、非法布局/容量拒绝及末项优先级错误无RAM写入。Q观察器继续核对真实头/TCB/初始帧、40项负向观察和首交接快照，另检查关联常量及新trampoline。这不是state指针只读、通用控制流完整性或恶意任务任意SP修改的保证。

### 61.2 当前native普通入口

| profile | 仅链接目录 | Text / Flash / 内核静态RAM |
|---|---|---|
| release | `runs/build/20261025_032724_f9fc90_f411-nucleo_release_mpu-layout/` | 121660 / 137356 / 27804 B |
| debug | `runs/build/20261025_032809_faf829_f411-nucleo_debug_mpu-layout/` | 375308 / 391068 / 27928 B |

layout仍不可运行/烧录。相对报告60，release大小不变、debug Flash少80 B，静态RAM不变；指令及ELF哈希已改变，不按相同尺寸继承旧具体合同。

每profile五个类型化DWARF与实际直接BL均核对；从首次入口开始的RX普通软件上界为376/1764 B、TX为136/1612 B，已含release8 B/debug24 B入口驻留。命令/健康/Sender的格式化间接调用/表分派仍null，Idle可信timer callback仍未知，不以空队列猜想代替证明或禁用旧功能。

仅按现场描述另算基本候选RX/TX为release452/212 B、debug1840/1688 B；最大扩展候选588/348 B及1976/1824 B。`context_composition_verified=false`，不把这些候选、差额或短测水位当完整PSP/安全余量。初始帧异常返回后已释放，不重复叠加。具体成本/全部普通边和类型/指令回执归`runs/mpu-psp-audit/20261025-v1/psp.json`及[资源27](MPU_RESOURCE_BUDGET_v1.md#27-静态任务入口与普通psp子链)。

### 61.3 正式回归

本包`validation.ps1`/`regression.ps1`只串行调用正式入口；最终四阶段退出码均0，原始stdout/stderr及命令索引保留。

| 范围 | 本次新执行 | 结果 |
|---|---|---|
| 宿主 | `runs/host-tests/20261025-032712-85c38b/`，90输入 | Rust312次/302不同测试体及Python80项PASS |
| MPU Q debug | `runs/qemu-mpu/20261025-033204-c5a511/`，104输入 | 完整27组/91次/27 ELF PASS |
| MPU Q release | `runs/qemu-mpu/20261025-033713-68c130/`，104输入 | 完整27组/91次/27 ELF PASS |
| native | 双profile layout/core，另默认依赖layout，共五构建 | PASS；layout仍非运行镜像 |
| 多板兼容 | `runs/regression/20261025_032954/` | 六构建PASS、两既定SKIP；未做硬件smoke |
| 调度debug | `runs/qemu-scheduler/20261025-033116-contract-6e2754/` | 13确定性+1实际闭环PASS，contract_gaps=0 |
| 调度release | `runs/qemu-scheduler/20261025-033147-contract-d3b376/` | 13确定性+1实际闭环PASS，contract_gaps=0 |

新Python两项覆盖静态普通入口的父子驻留和未知调用保留；原局部字/范围/IT/前缀/现场/条件合成测试不删。28项独立开发控制覆盖两根/两profile的正向成本、未知调用/gap/null/负数/递归拒绝和调用者驻留，不累加CPU次数。

### 61.4 保留的失败与未签收项

首轮宿主Rust312/Python78通过后，旧布局报告仍要求五个动态`enter<T>`前缀，`runs/build/20261025_032416_13a732_f411-nucleo_release_mpu-layout/`以`Missing entry candidate records`失败。现提取器另记静态完整普通根，报告要求恰好五静态或五旧动态集合，缺失/混合仍拒绝；旧前缀候选在静态模式保持unknown，不放宽完整预算位。原构建、元数据/日志、首轮命令及v1脚本保留，不改写为PASS。盘点器早期误以为release仍有独立dispatch符号的失败也保留；该符号实际内联到Idle，修正盘点未将callback填零。

归档检查首版误将N编号视为checkbox同行内容，实际手册使用N标题及下一行状态；原audit_v1.py/失败回执保留。修正读取器核对全部25组标题/状态且仅N01关闭，未改手册验收状态、生产输入或预算。

本次新ELF的旧MSP普通/IRQ/窗口/SVC/故障合同尚未重绑，`current_msp_certificate_rebound=false`；报告60的3740/8100 B只属旧ELF，不与本次入口值拼成系统结论。完整三任务/Idle、CPU现场合成、正常main、运行水位、剩余服务/设备/异常矩阵及新版F411验收继续待办。complete_budget_verified/full_psp_verified/runtime_peak_verified/normal_app_verified/hardware_access均false，只有N01关闭，W01及普通APP守卫保留。本包audit/summary/seal保存当前输入、源码/文档副本、ELF/map和原始日志哈希；独立签收待安排，未枚举探针、打开串口或烧录。

## 62. 业务枚举表与格式化绑定基础 2026-10-25

### 62.1 同一输入与具体合同

本批未改生产源、配置、通用分析器、正式脚本或固件，继续使用报告61 release/debug的同一native ELF/map/图，不重新链接、不运行layout。原64/8/56 KiB分区、五栈/guard/容量、原静态入口和普通APP守卫不变。证据包为`runs/mpu-worker-stack-audit/20261025-v1/`。

终版覆盖release四个、debug十一个具体业务函数，共18张表、111条普通调用边。按实际DIE的完整变体/值、namespace/CU/DIE、原始表映射/索引前缀及完整普通SP/IT/调用重新遍历，不将同名Request或相邻数据作为合法类型域；原自动图及全部验证位不改。

优化ControlOp按1..5分别分析并合并全部调用：op5 StartNoReset从前表直接进入reset体，不访问末尾四项表，不读取相邻Thumb字节作为第五项。Response默认Snapshot niche通过实际嵌套类型定位到byte134的`__0.link_ready`一字节bool，有效0/1，加Unit2/Load3/Rejected5，实际前缀映射成四索引；sender_reply先另分出Result Err6。规则和ABI/有效Rust值前提详见包内`INDEX_BINDINGS.md`。

恢复调用后发现此前未遍历的`cnc_rpc::error_code`和`SenderCommandError::as_str`两表，继续补齐后才生成最终清单；不是仅清空最初可达图的gap。按13函数/16表生成的中间结果保留，最终文件为`tables-complete.json`和`after-complete.json`。

### 62.2 有限普通子链与剩余缺口

| 普通子链 | profile | 上界 |
|---|---|---|
| 命令ServiceIo::sender | release | 548 B |
| Engine::validate_control | debug | 88 B |
| Request::from_command / encode | debug | 40 / 540 B |
| Response::encode | debug | 1068 B |
| SenderState / MachineState / SenderCommandError::as_str | debug | 各24 B |
| cnc_rpc::error_code | debug | 16 B |

子链保留完整普通callee及调用者驻留，独立递推复核；不是整体Sender/命令任务、内核SVC、异常现场或实测峰值。RX/TX静态根保持376/136 B与1764/1612 B。三任务根仍null：debug当前已知未解函数集中到`core::fmt::write`，release还包含内联writer回调和`Formatter::pad/pad_integral`flags表，未给未知成本填零。

### 62.3 实际格式化绑定的有限范围

debug有十一种保留的Arguments构造叶子，实际38 B函数逐指令核对了24 B局部帧、函数指针/数据的写入位置及十个不同Thumb callback目标；类型声明通过实际linkage符号绑定，不因声明缺low_pc就虚造地址。一个未链接声明仍保留为无地址，release内联也未伪造独立构造器。

Record::write_fmt实际在调用`core::fmt::write`前加载只读虚表0x08052C00，size16/align4，三方法槽write_str/write_char/write_fmt及真实目标均核对。该事实只覆盖此具体receiver；尚未证明全部worker Arguments来源、fmt回调及Formatter底层writer都只属于这些集合，也未验证release全部内联绑定。`format-bindings.json`明确worker_format_domain_complete/release_format_bindings_verified=false，不据十目标白名单关闭三任务预算。

### 62.4 开发控制与正式证据复用

`review.ps1`串行生成完整子链清单和86项开发控制，两个进程退出码均0，保存命令/原始stdout/stderr。控制包括各具体函数缩/扩索引及错PC、变体判别变化/源码变化拒绝、十一构造器原值与错误帧前缀/回调写入槽，以及虚表原值/size/方法目标；变异仅独立读取视图，不改ELF或生产文件。初版80项属于此前十三函数范围，原样保留，不累加为CPU执行或最终覆盖数。

没有新的H/Q/构建/调度执行。本包核对报告61 seal及当前正式输入哈希/固件/map/原始日志后复用：宿主`20261025-032712-85c38b`的Rust312次/302不同测试体与Python80；Q debug`033204-c5a511`/release`033713-68c130`各27组/91次；五native构建、兼容六PASS/两既定SKIP，以及调度双profile各13+1/零contract_gaps。复用不是本批增加运行次数，开发控制不替代这些CPU/H/F环境。

### 62.5 原始拒绝与退出条件

首盘点脚本名inspect.py遮蔽Python标准库，触发Capstone循环导入；原程序以survey_v1.py及失败回执保留，更名后才读取成功。加强Response默认字段核对时，读取器错误预期runtime_online，实际DIE为link_ready；tables_v2.py与原拒绝保留，终版仍要求byte134存在唯一一字节bool并记录其真实路径/有效值，没有扩大合法域或修改预算。其余中间源码、盘点/构造器清单保留，不改写为更广通过结果。

当前仍缺三任务格式化完整闭包、release flags表、Idle、PSP现场合成、当前MSP合同/正常main、水位、剩余服务/设备/CPU矩阵和F411验收。complete_budget_verified/full_psp_verified/runtime_peak_verified/current_msp_certificate_rebound/normal_app_verified/hardware_access均false；只有N01关闭，W01和普通APP守卫保留，独立签收待安排。包内audit/summary/seal保存源码/文档副本、证据哈希和原日志引用；未枚举探针、打开串口或烧录。

## 63. 五任务Sender容量边界 2026-10-25

归属W05、N10/N14/N15/N21及K10/K12。按调整后的开发顺序推进业务预集成，不继续扩展栈分析器。只修改测试、选择器和正式测试入口；与报告61 Q输入逐项哈希比较，原生产输入均未变化。普通APP守卫、全部预算、权限/优先级及100 ms阶段截止不变，无硬件操作。

新增protected-startup参数16/17，均由共享生产startup/register和五个真实worker/ServiceIo处理串口输入。独立刺激为128条8 B行（1024 B，先耗尽行数），或68条120 B加1条32 B行（69行/8192 B，先耗尽字节）。额外一条1 B行必须ERR job_full；拒绝后的三行快照保持原行数、loading=1、sent/acked/inflight=0。再START NORESET，逐个核对CNCOUT的序号和完整载荷，逐条经命令/RPC ACK，注入Idle后快照须全部sent/acked、零inflight/error。观察器不读写私有JOB。

随后继续原16步协议、两行作业、STAT/TASK、两RPC、健康报告和两处可等待状态；Bridge序号跨作业保留，不为旧观察器清零。原64字栈告警阈值和末尾缓存检查未放宽，但短测水位仍不是最坏栈证明。

| 执行 | 样本目录（runs/下） | 结果 |
|---|---|---|
| 宿主正式入口 | host-tests/20261025-171235-77ee26 | 315次/305不同测试名PASS，92输入；新增三项纯刺激检查，未运行Python |
| Q release | qemu-mpu/20261025-171220-7fd2f9 | 四组/21次/4 ELF/106输入PASS |
| Q debug | qemu-mpu/20261025-171542-a4cc1d | 同上四组/21次PASS，保留此前同ELF失败见下文 |

四组仅为protected-startup、command-worker、boot-pending、boot-rollback，新增18参数含原16参数，未执行本批完整27组。release ELF SHA256为`5178497A9D2967655997FF13DA3BFB18AF0E6AB907980B1736079B67AE008434`；debug为`07074A9D1C00AC73A0E48F9547EC06EEBF78BD03F2C0E7F51B49B50804E5077D`。每个Q样本保留命令/配置、源码哈希、ELF哈希和原始日志；结束后复核全部106输入无变化。没有新的native、多板、独立调度或工具测试，不将旧PASS计为本批执行。

两profile均取得`CAPACITY_RESULT limit=lines loaded=128 stored_bytes=1024 wire_lines=128 wire_bytes=1024 acked=128 rejected=1 snapshots=2 valid=true`及对应bytes的69/8192回执。末尾wait计数守恒、pending=2且对应原空闲队列，五任务心跳年龄小于1000、全扫计数0。debug两容量样本RX历史空闲88字、TX108字，保持原阈值；这不关闭完整PSP/MSP或实机预算。

原始失败不改写：`qemu-mpu/20261025-170831-783aeb`在16将health_sample日志误当命令回复，属夹具分类遗漏，补分类后独立重跑。`171008-08fc77`是中间18参数release PASS，额外行尚为7 B；最终刺激改为精确1 B，以上最终样本另建，不合并计数。初次宿主`host-tests/20261025-170814-50d53b`为314次/304不同测试名，未含后来新增的1 B刺激用例。

**未解释反例：** debug`qemu-mpu/20261025-171246-ac5894`在16的首条LOAD LINE输出ERR outcome_unknown，16行先PASS、该行失败，17及其后未运行。其protected-startup ELF与最终debug PASS哈希完全一致，输入也未改变。失败发生在同时运行release作业期间，后一次单独运行未复现，但尚无请求/截止时序证明因果；不归为已修复夹具问题，不放宽截止或盲重试。下一批先记录提交/接收/执行/回复/截止/恢复以定位，不能仅凭重跑通过签收稳定性。

本批仅取得两个容量场景的通过证据，不宣称完整K12、持续负载、CPU时延、普通保护APP或F411验收通过。W/N整体状态不变，无探针枚举、串口访问或烧录；计划和下一动作归手册1.61及11.10节。

## 64. RPC截止观察与未知结果确认 2026-10-25

归属W04/W05，K08/K10/K12。本批未修改任何生产源码、100 ms阶段截止、优先级、授权、布局或普通APP守卫。按源码，Reply等待被完成并丢弃时返回OutcomeUnknown及请求ID；它不承诺业务未执行。已确定旧容量peer“每条装载必为OK”的预期不完整，但旧debug失败没有请求现场，无法还原其错过截止的具体原因，不宣称已找到或修复某个内核时序缺陷。

新增startup专用观察器：SVC包装无条件委托生产dispatcher，仅对完整范围检查后的基本帧/请求读数，RAM固定标量记录submit/wait/registration/accept/reply/delivery/selection/continuation和状态；已有scheduler trace钩子定位登记与实际交付，首次未知结果冻结。观察点不打印、不接受用户回调、任务不写特权RAM。accept返回与reply入口给业务区间，非精确内部执行点；新观察ELF会改变时序/栈，不能与旧无仪器ELF等同或用于native峰值签收。

peer仅在LOAD LINE的ERR outcome_unknown后发一次CNC STAT，要求行数恰为已确认数+1、loading/零sent/acked/inflight/error正确，才推进原命令游标；不重发该业务。确认超时/不一致或其他错误仍失败。观察所有LOAD LINE SVC提交，要求128行场景129次、69行场景70次，包含唯一溢出尝试；结合全部逐字节输出和ACK计数检验无重复装载，不是吞掉未知错误。

新startup18在第一次真实RpcAccept/copy之后，以固定可信测试刺激令Sender睡眠110 tick；原worker随后照常dispatch和reply，未改变等待截止、优先级或权限。必须观察接受早于截止、交付恰在登记+100、业务后迟到回复StaleRequest，且只读查询确认首行一次、完整128行/协议/健康继续。该确定性用例校准观察器和契约，不解释历史非确定性原因。

| profile | 请求ID | 登记 / 截止 / 交付 | 接受 / 迟到回复 | 选择 / 后续SVC | 状态 / 回复状态 |
|---|---|---|---|---|---|
| debug | 3 | 152 / 252 / 252 | 160 / 273 | 253 / 253 | 17 / 18 |
| release | 3 | 40 / 140 / 140 | 41 / 151 | 140 / 140 | 17 / 18 |

以上单位仅逻辑tick，不能作为F411微秒性能依据。两profile均unknown=queries=1、submissions=129、128行/1024 B全部流送/ACK；16/17原独立容量场景及0-15启动/晚期失败断言也保留。

| 执行 | 样本目录（runs/下） | 结果 |
|---|---|---|
| 宿主 | host-tests/20261025-173901-af5f52 | 315次/305不同测试名PASS，92输入；无Python执行 |
| startup debug完整组 | qemu-mpu/20261025-174700-460f05 | 19次/1 ELF/107输入PASS |
| startup release完整组 | qemu-mpu/20261025-174844-5672a7 | 19次/1 ELF/107输入PASS |

最终debug ELF SHA256为`E8DE05EB170D597CABAA8FE2D9FF4D6EDDF44FD0A32FE1C5F048BA2DF17CACF0`，release为`0DBF597AB3DB6507B7EC9516DFF5CFEE30F1E74498518AF35196432187413558`；正式入口保留配置/命令/原日志、输入及ELF哈希，结束复核无源变化。配置的完整默认矩阵现为27组/94次/107输入，本批未执行其余组，不将报告63的四组或更早全量结果累加为本批通过。

保留观察器初版重导出可见性编译失败`qemu-mpu/20261025-173005-d5c4dc`，修正测试模块导出，不改生产可见性。先行debug16/17样本`173114-1f9683`和18样本`173625-7eb6cc`独立保留，不累计正式组次数。前一版完整19参数debug`173915-dae3c1`/release`174125-4fd259`也保留；收尾将观察器word读取改为四次u8 volatile读取，避免对RPC字节缓冲作u32对齐假设，重跑得到上表最终样本。新StartupIndex仅过滤明确子集，不改默认清单；`174201-61d795`（错组）及`174205-8788ea`（重复索引）均启动CPU前明确拒绝，results为空，不计RTOS失败或通过。

历史报告63原失败和其时序归因限制保留；本批修正的是测试peer的契约分支，并取得确定性截止/迟到回复/查询不重放证据，不保证任何负载必在100 tick内回复。完整服务/异常/持续业务、普通保护配置、PSP/MSP和F411验收未关闭；无native、多板、独立调度或硬件执行。下一批按既定顺序补Fake Bridge控制场景，不继续为历史无现场样本扩展通用工具。

## 65. 五任务Bridge控制交错 2026-10-25

归属W05、N10/N14-N16/N21，K10/K12/K13。本批只增加测试串口peer/刺激、startup19及正式入口断言/输入哈希；与报告64输入比较，生产src文件没有变化。原五域/栈/guard/容量、优先级/授权/100 ms阶段截止及普通APP守卫保持。

可信启动仍是生产protected_startup/register，命令/RX/TX/健康/Sender为同一正常worker/ServiceIo，非特权与五域首帧/身份观察保留，无保留任务或额外PROBE/FPU权限。peer只发原串口协议，不读写私有JOB；元数据观察只用于心跳/健康进度。

| 阶段 | 刺激与必须成立的观察 |
|---|---|
| 装载与起流 | 32条独立64 B归一化行，2048 B；START NORESET后仅一行65 B在途，另一行将超过原127 B窗口 |
| 暂停 | 首行后PAUSE；ACK释放窗口，再取两次Hold快照，隔至少500 tick仍sent=acked=1、inflight=0且无第2行；排除因窗口满而未流送的假通过 |
| 进度 | 上述暂停窗口内五任务各自心跳时间都更新，members/progress=62，健康feed计数增加；仅证明这个有限窗口，不外推持续负载无饥饿 |
| 恢复 | RESUME的~控制记录后第2行载荷/序号连续；ACK2后第3行进入在途 |
| 中止 | ABORT、两个Hold状态输入，观察控制序列! / ~ / ! / 0x18；reset观察距提交ABORT小于1000 tick，排除强制超时兜底；Aborting快照sent3/acked2/inflight65 B/1行 |
| banner后 | Grbl banner使状态Idle，保留32行作业但sent/acked/inflight全零；隔至少500 tick的第二快照仍不流送、不自动重启 |
| 后续 | 原16步协议、两行作业、STAT/TASK、健康及两空闲等待；跨作业序号不清零 |

发出的三条G-code均按完整字节及单调序号核对，四条控制记录按顺序核对。LOAD LINE出现OutcomeUnknown时只能只读查询确认行数恰增1，不重发；其他错误/确认失败仍FAIL。新peer结果中的submissions=32计实际发出的装载命令，非Engine内部执行次数；完整行数/快照和输出联合约束副作用。本批两个profile的unknown/queries均0，确定性未知结果仍由18独立覆盖。

| 执行 | 样本目录（runs/下） | 结果 |
|---|---|---|
| 宿主 | host-tests/20261025-180403-583c5c | 316次/306不同测试名PASS，93输入；新增控制作业刺激的独立/归一化/命令边界用例 |
| Q debug | qemu-mpu/20261025-180531-e9d95e | 四组/23次/4 ELF/109输入PASS |
| Q release | qemu-mpu/20261025-180917-d60004 | 四组/23次/4 ELF/109输入PASS |

四组为startup完整20参数和command-worker、boot-pending、boot-rollback；原容量/确定性截止、启动拒绝/pending/回滚及角色授权观察均保留。配置的全默认矩阵为27组/95次，不是本批全套执行。先行19专项`qemu-mpu/20261025-180243-a12b38`单独保留，不累计正式回归次数。本批无新增失败样本，不改写历史失败。

两profile均有唯一`BRIDGE_CONTROL_RESULT loaded=32 wire_lines=3 acks=2 controls=4 snapshots=5 pause_ticks=500 quiet_ticks=500 progress=62 feeds_advanced=true unknown=0 queries=0 submissions=32 valid=true`。最终pending=2且为原空闲队列，full_scans=0，五任务心跳年龄小于1000；debug19样本RX/TX历史空闲80/108字，仍满足原64字检查，不当作最坏栈证明。

startup debug ELF SHA256为`69F3A7673ADE9724AEE85CC79D38C40AE31AA02E4E0E9DC52EE0AD29770A9327`，release为`7B610316E817833C3F40C0C8F24AA55526351C922F846AF16FF4BA4C2F194B04`。正式入口保存配置/命令/原日志、完整源/ELF哈希，结束复核109输入未变；未执行Python、native、多板、独立调度或硬件测试。

这是五任务测试I/O中的一个控制交错，不是PC工具串口/物理GRBL、真实运动或安全停机验收；Bridge reset是协议记录，不是MCU/watchdog复位。慢TX/日志压力、其他错误/控制组合、完整W05/K12、正常配置和PSP/MSP/F411仍待验收。下一批只补慢TX背压，不扩展通用审计工具。

## 66. 五任务慢TX背压与恢复 2026-10-25

归属W05，关联K10.1/K11.4/K13.3的有限场景；不是这些条目整体关闭。新增startup20及固定串口peer，使用同一生产启动/五worker/ServiceIo、五域/栈/guard和正常授权。与报告65的源清单比较，所跟踪71份生产src输入均未变；仅增加测试刺激、观察器、入口校验和相应文档。

先核算容量，再编写状态机：16条独立ECHO，176 B载荷/178 B完整回复，182 B输入命令。1024 B测试UART可容纳5条，TX私有缓冲1条，可靠队列8条；16条足以超出输出容量。即使诊断占用UART，可靠队列8条、一个阻塞命令和命令队列8条仍可容纳本批输入。只在RX环为空时注入下一条，不直接写私有状态或预填特权队列。

| 阶段 | 必须成立的断言 |
|---|---|
| 填充 | 暂停测试串口排空；真实TaskBlock事件的受检PSP整数帧分别对应命令QueueSend/OUT和TX UartWaitTx/APP；另见实际TX-ready等待，不以慢输出或普通Blocked状态冒充背压 |
| 保持 | 全部16条已送入后，再保持500逻辑tick；待发890 B始终不减，无法再容纳178 B记录；命令/TX有限等待均再次阻塞；五任务心跳时间推进、健康feed计数增加 |
| 恢复 | 恢复原每tick最多64 B排空；16条编号载荷严格按序且恰一次，CRLF逐字节检查，共2816 B载荷/2848 B完整回复；未知输出/重复/交织/缺失均失败 |
| 后续 | 等UART清空和原两空闲队列等待，再运行既有16步协议、Bridge两行作业、STAT/TASK/健康；STAT仍要求line_drop=cmd_drop=0，后续编号记录视为迟到重复而失败 |

只读帧观察限SVC/IPSR11、当前PID及已验证的自有栈完整32 B整数帧，要求8 B对齐和非FP策略。它只记录固定计数，不打印、不执行用户闭包、不改变等待结果/超时/调度，不向任务开放额外权限。五任务原基本帧/身份/首交接和共享回归断言全部保留。

| 执行 | 样本目录（runs/下） | 结果 |
|---|---|---|
| 宿主 | host-tests/20261025-182424-ca3ae9 | 317次/307不同测试名PASS，94输入；新增刺激唯一性、输入/输出长度和流水线容量检查 |
| Q debug | qemu-mpu/20261025-182542-daeb3b | 四组/24次/4 ELF/111输入PASS |
| Q release | qemu-mpu/20261025-182830-1c4fc2 | 四组/24次/4 ELF/111输入PASS |

四组仅startup完整21参数及command-worker、boot-pending、boot-rollback，不是完整27组。配置全套现为27组/96次/27 ELF/111输入，不声明本批全套通过。先行20专项`qemu-mpu/20261025-182437-fbe904`单独保留，不累计正式次数；最终版额外收紧CRLF检查并执行上述双profile。无新增失败样本，历史失败不改写。

两profile均有唯一SLOW_TX_RESULT：sent=received=16，payload_bytes=2816，wire_bytes=2848，hold_ticks=500，tx_pending=890，progress=62，feeds_advanced=true，valid=true；窗口内command_retries分别4/4、tx_retries21/25。最终pending=2且只为原空闲队列，full_scans=0，五任务心跳年龄小于1000。debug20 RX/TX历史空闲88/108字仍高于原64字告警，但不作为完整PSP/MSP或峰值证明。

startup debug ELF SHA256为`C54EC2E199A2F3DE111C6341E2C0B9B492CF5F11E480DAEB9D6AD85FD4B78BD3`，release为`1213D988AD8A0A578099B27784EEABE11AF26F76B75786EFE7D2258C0F120D81`。正式入口保存配置/命令、原始输出及完整源/固件哈希；运行结束检查和收尾人工复核的111/111/94输入均无变化。本批未执行Python、native、多板、独立调度或硬件测试。

该窗口只证明有限背压下五任务心跳及健康服务推进，不是Sender持续业务无饥饿、两通道公平、日志池耗尽或物理UART吞吐/watchdog验收。完整资源、服务/异常矩阵、普通保护APP及F411仍待验收，仅N01关闭。下一批先设计可靠/诊断双积压的有界公平场景及Sender业务进度断言，不扩展通用审计工具或放宽既有门槛。

## 67. 五任务输出公平与实际Sender进度 2026-10-25

归属W05，补K11.2/K11.4/K13的有限五任务场景，不关闭其完整矩阵。先固定两条链路：APP UART形成可靠/诊断积压；独立CNC UART执行8行作业，避免只用Sender心跳证明业务进度。所有业务仍经生产启动、原五worker/ServiceIo及正常授权，不预填内核队列、不读写私有JOB/统计、不改容量/优先级/截止或普通APP守卫。

| 阶段 | 刺激与断言 |
|---|---|
| 准备 | 串口装载8条独立64 B G-code，等正常健康报告后START NORESET；开始前排空旧状态查询，但不提前接收作业或注入ACK |
| 双积压 | APP暂停排空，16条ECHO通过真实RX/命令/复制队列形成背压；既有受检TaskBlock观察确认命令QueueSend/OUT、TX UartWaitTx/APP；随后12条193 B超长行加LF由真实RX触发LogSubmit，实际基本返回帧须8次接受/4次拒绝 |
| 真业务窗口 | APP待发量保持不变500逻辑tick。窗口前CNC RX为空、尚无ACK，CNC TX仅65-127 B，不能预存两条65 B作业行；窗口中逐载荷/CR校验并ACK至少4行，排除只排空预缓存。五心跳时间及健康feed也须推进 |
| 公平恢复 | 恢复APP排空。固定测试后端仅在实际完整UART提交成功后记录事件；只要已接受诊断尚未提交，连续第9条可靠提交即失败。要求真实出现完整8条burst，避免没有可靠积压的空泛通过；16条ECHO与8条ERR line_drop按内容/顺序/CRLF收齐 |
| 作业与后续 | CNC最终复制快照为completed/idle，8行sent=acked=8、inflight/errors=0；之后原16步协议、Bridge两行作业、STAT/TASK/健康继续，STAT精确要求line_drop=12及cmd_drop=0；后续继续清空CNC查询，终态两CNC环均空 |

公平oracle按成功提交计算，不将UART预缓存的线字节当作新的可靠burst，也不把尝试/就绪提示当作成功。独立宿主正反控制覆盖第8条允许、第9条拒绝、诊断重置、无待发诊断时不施加该上限，以及无来源/重复诊断拒绝。RX LogSubmit观察只读自有栈完整32 B基本帧，要求非FP返回及8 B对齐，始终委托生产dispatcher；测试UART的固定观察函数不向用户开放注册能力。

| 执行 | 样本目录（runs/下） | 结果 |
|---|---|---|
| 宿主 | host-tests/20261025-184310-026552 | 319次/309不同测试名PASS，95输入；新增两项oracle及刺激边界测试，无Python执行 |
| Q release | qemu-mpu/20261025-184951-f7c6d8 | 完整现配置27组/97次/27 ELF/113输入PASS |
| Q debug | qemu-mpu/20261025-185714-28715b | 完整现配置27组/97次/27 ELF/113输入PASS |

先行21专项`qemu-mpu/20261025-184322-05ac48`和四组debug`184542-14ca54`分别保留；后者25次通过。最终输入增加窗口前CNC缓存上限和无旧ACK检查后，因共享测试UART有变化扩大到默认全套；先行次数不累计到最终全套结果。未删除旧失败，本批无新增失败样本。

两profile21回执均为echo16、attempted12、accepted8、dropped4、diagnostic8、max_run8、reliable_pending11、hold_ticks500、sender_held8、sender_lines8、progress62、feeds_advanced=true、unknown=queries0、valid=true。窗口前sender_queued分别为release66/debug67 B，只能容纳一条完整作业行，因此至少7条作业行在窗口内新提交到UART；8条实际ACK并由最终快照确认。最终pending=2且为原空闲队列，full_scans=0；debug21 RX/TX历史空闲88/108字不作为峰值/完整资源证明。

startup ELF SHA256：release为`6E7394AE85BF688BFF319568E4D6B3E308FD43028F6CB35C8A435F31734B18F4`，debug为`8821B28A44A1708517FE72E30F91AC095DCC68718F85D1D9C02E28EE26A6381F`。每组独立保存ELF和配置/命令/源哈希/原始stdout及stderr；参数化组每个参数使用新QEMU进程，完整组数/次数以result.json为准。

与报告66比较，清单中71份生产src输入均未变；双profile结束和收尾各113输入及宿主95输入核对无变化。诊断12=8+4是实际SVC接受/拒绝守恒，不是额外读取全局LogStats.dropped；health_sample.log_drop是健康任务自身丢弃，不应用它否定RX的4次拒绝。Q仍使用真实MPU/八位优先级模型及测试设备，不是F411四位/物理串口/watchdog或PC Fake Bridge验收。

完整PSP/MSP、正常main/配置、逐操作/异常未编码格、分类10000次压力、F411性能/至少1小时长稳仍待验收。现有fixture全套不等于第8节全部K矩阵，只有N01关闭。本批未运行native、多板、独立调度或硬件。下一批回到2.6节实验入口门槛及8.2节逐操作缺口，按实际阻断选择实现，不默认继续增加串口测试参数或扩展通用审计工具。

## 68. 实验入口复核与UART严格截止 2026-10-25

归属W04/N05/N08，补K08.4中操作13-16的基本帧确定性路径，不关闭完整N/K。先按手册2.6八个门槛核对源码/证据，结果落在新增2.15表：真实五入口/装配及专项已有实现，完整PSP/MSP/普通main、正常配置身份和完整逐操作矩阵仍阻断实验入口。选择的具体缺口是原uart组仅普通成功/超时/迟到数据，没有四种操作的完整三点及先成功晚恢复CPU验证；没有新增APP串口参数或修改生产实现迎合分析。

新增12个同进程阶段：0-2读、3-5写、6-8 RX-ready、9-11 TX-ready，各按D-1/D/D+1。通过原CNC测试端固定控制字节配置可信peer，客户端仍走原SVC/MPU/等待/完成路径；不接受业务回调、不写TICKS。固定可信Thread actor优先级0、2 KiB测试栈，在D-1被真实唤醒并占CPU到D+5，迫使优先级1调用者晚运行；不是在Handler等待，也不改变生产五任务优先级或冻结arena/栈。

登记时既有TaskBlock钩子核对当前protected任务、对齐及完整32 B整数帧和实际操作/句柄，记录与生产临界区相同的登记tick；超时为20 tick。TaskUnblock时只读已交付的R0/R1，ContextSwitch记录首次再次选中。真实SysTick在指定tick注入1字节或释放64 B TX空间，并调用生产uart_irq；调用位置在普通tick扫描前。D事件前仍有一条原等待，完成路径自身先过期，不能因数据/空间已存在而误授予。D+1则观察到已在D完成超时且等待已移除。

| 断言 | 实际检查 |
|---|---|
| 早成功晚运行 | 每种操作D-1成功，交付tick为D-1；选中不早于D+5，任务侧仍取得原成功值 |
| 严格到期 | D及D+1返回TimedOut；写返回TimeoutNotSubmitted，不混淆已提交结果未知 |
| RX副作用 | 成功读恰1 B且其余缓冲不变；超时不写旧缓冲，后续Poll恰读到该字节；就绪等待不消耗数据 |
| TX副作用 | 满环后仅释放64 B；早成功写4 B后待发964，超时仍960且不迟交；后续不同NEXT写可成功 |
| 重复与守恒 | 每行额外调用一次重复IRQ，状态/占用不再变化；12行共12次重复；终态16次登记=6授权+10超时，失败/取消/等待均0；总传输7692 B、校验和672147，包含原路径和六次满环、一次EDGE/两次NEXT，不含任何过期EDGE |

debug样本0为登记63/D83/事件82/交付82/选中88，成功值1；样本4写为登记267/D287/事件287/交付287/选中292，status15、pending_before1、tx960；样本11为D644/事件645/交付644/选中649，status8、pending_before0。全部12行由正式入口独立核对操作/偏移/时间/状态/值和剩余资源，不只看最终PASS。

| 执行 | 样本目录（runs/下） | 结果 |
|---|---|---|
| 宿主 | host-tests/20261025-191958-8dc5ff | 321次/311不同测试名PASS，96输入；新增用例组合和回绕公式两项，无Python执行 |
| Q debug | qemu-mpu/20261025-192403-b82c2d | 四组/4次/4 ELF/115输入PASS；uart内部12行及1个summary |
| Q release | qemu-mpu/20261025-192701-c7ab82 | 同上 |

四组为uart/output/tx-worker/rx-worker。12阶段是uart单次执行内部路径，不将本批计为16次CPU或新增默认组。配置仍为27组/97次，源清单变为115；本批没有重跑全套，报告67的113输入全套只对其归档有效。原四次等待、配置拒绝/权限/范围/保存区、复制及RX/TX独立worker断言均保留。

保留初版失败`qemu-mpu/20261025-192008-742ac2`：前三读边界通过后，在写成功后的夹具后续Poll要求64 B空间，而刚释放64又写入4实际仅余60，line147触发result65683。核对客户端已成功写4且待发964，属于夹具错误，后续改查下一步实际需要的4 B，不改目标操作64 B条件、不放宽任何截止或生产实现。修正后单组`192141-0cc270`及上述最终双profile分别保留，不累计执行次数。

UART ELF SHA256：debug `8C306D332089FA1E8C90900A85E68D8188D15F7D66222849C492753E32763322`，release `983A360D2138044ADBE8C53564F28E8F8BEE43DB287A0EBE550EC182CE5957E6`。正式入口保存配置/命令/全部原始行和源/ELF哈希；收尾核对双Q各115输入及宿主96输入无变化，两个profile源清单相同，对比报告67所跟踪71份生产src均未变。

这是专用PROBE适配、基本帧与固定测试I/O中的实际生产完成路径，不是物理USART IRQ/F411，也不是正常五任务授权/性能结论。宿主回绕公式不代表CPU tick回绕已验证；多等待者/全部等待模式/授权/参数/扩展保存区交叉组合、RPC回复三点及完整资源/普通APP/F411仍待验收，只有N01关闭。未运行native、多板、独立调度或硬件。下一步按2.15补RPC实际回复截止等真实服务缺口，不绕过2.6或扩大通用分析工具。

## 69. RPC真实Thread回复截止与恢复 2026-10-25

归属W04/N05/N08/N10，补K08.4/K10的基本帧合同。为保留原rpc组的路由/队满/短缓冲/17请求检查，新增独立Q rpc-deadline组，不修改生产probe或RPC实现。两个受保护actor使用原Sender/命令arena，另有固定2 KiB可信阻塞actor；诊断优先级0/1/2和PROBE只属于此组，不替代正常五任务授权。原生产100 ms阶段截止、内存预算/guard和普通APP守卫不变。

六次实际调用顺序为D-1边界/新请求恢复、D边界/恢复、D+1边界/恢复。实际服务器Thread通过SVC RpcReply回复，真实SysTick唤醒服务器；可信Thread阻塞actor使客户端首次再次选中不早于D+5。观察器只读受检完整对齐基本帧、自有请求字节并使用生产Request::decode，不手写等待编码或从Handler发RPC。旧计数在客户端Thread通过原PROBE读取，包装观察真实返回，Handler最终核验不嵌套SVC。

| 场景 | 断言与实际结果 |
|---|---|
| D-1 | 回复实际发生/交付于D-1，客户端D+5后仍取得原8 B内容、ID及未写尾部 |
| D未扫描 | 只对此组、此边界、此tick延后一次周期扫描，输出RPC_DEADLINE_DEFER。RpcReply SVC入口仍有1条到期原等待，生产expire/路由判定交付OutcomeUnknown及原ID，服务器获StaleRequest |
| D+1 | 普通D扫描已交付结果未知并清除匹配；D+1服务器回复仍StaleRequest，入口pending0，不写旧输出 |
| 三次恢复 | 新ID严格递增；新等待存在时先回复旧ID及16 B长载荷，必须StaleRequest，新等待仍1条、全部200 B输出仍0xCC且未交付；随后当前ID的4 B正确回复成功，尾部不改 |
| 重复与释放 | 每次当前ID重复回复16 B均StaleRequest，客户端结束后轮询旧ID仍StaleRequest且不写缓冲；共6次接受只推进私有计数6次，不重投旧请求；终态12次登记=10授权+2超时，取消/失败/等待均0，实际stale回复11次 |

唯一扫描延后是明确的测试刺激，不是跳过SVC到期裁决或写测试时钟；其余tick正常转发。传输时间为本组20逻辑tick，不冒充APP端到端100 ms或F411时延测量。私有计数仅证明专用服务器接受次数，不外推CNC业务幂等或实际作业；真实业务未知结果的只读确认仍见报告64。

debug三边界分别为登记4/D24/回复交付23/选中29；登记54/D74/回复交付74/选中79、status17/value3/server18/pending_before1；登记104/D124/回复125/交付124/选中129、status17/value5/server18/pending_before0。release对应D21/71/121，回复20/71/122、交付20/71/121、选中26/76/126。正式入口独立核对6行中的ID/边界/时间/状态/值、重复/旧回复数量及唯一defer/summary，不只检查末尾PASS。

| 执行 | 样本目录（runs/下） | 结果 |
|---|---|---|
| 宿主 | host-tests/20261025-195235-e323c9 | 323次/313不同测试名PASS，97输入；新增配对/载荷边界及回绕公式两项，无Python执行 |
| Q debug | qemu-mpu/20261025-195930-8f3cd7 | 四组/25次/4 ELF/117输入PASS |
| Q release | qemu-mpu/20261025-200446-c0e4d5 | 同上 |

四组为rpc-deadline、原rpc、uart及startup完整22参数；不称为完整28组。新组单次执行含6阶段，不按6个新CPU进程累计。默认配置变为28组/98次/28 ELF/117输入，配置数量不是本批全套结果；报告67的旧113输入全套仍只对其归档有效。

初版失败`qemu-mpu/20261025-195244-31d11b`保留：观察器将有限等待模式误写为2，实际编码为1，在首等待登记assert失败；不是生产RPC违约。改为使用生产ABI解码并语义匹配Wait::For(20)，另将stale读取固定在Thread、Handler仅观察返回，不改ABI或内核。修正单组`195504-4a15fe`及最终双profile分别保留，不累计次数。

新组ELF SHA256：debug `B7A4A5272FE181C931CD649F6A94B713BCA45EF204B6BA8ACB7CF8268E17E8FE`，release `CAB7D0A9F6D440B3B0ABC39B63CC43285252FBA9B80B2CFFD0B0829F87C9CC6D`。原始逐行输出、配置/命令、扫描延后标识和完整源/固件哈希归正式目录；双Q各117输入/宿主97输入收尾无变化，两个profile源清单相同，与报告68所跟踪71份生产src未变。

仅本组使用转发包装和延后扫描，原rpc及正常startup回归不使用该延后。参数/授权/短输出/全部等待模式、多客户端/耗尽/CPU回绕、扩展帧/保存区和实机仍按完整矩阵验收。本批未运行native、多板、独立调度或硬件，完整PSP/MSP、正常main/配置和F411仍缺，只有N01关闭。下一批优先回到W01的Idle及RX/TX PSP/现场依据；其他服务缺项继续分列，不用追加协议脚本代替资源收口或扩大通用分析器。

## 70. 正常配置Idle普通栈与资源风险 2026-10-25

归属W01/N03/N18/N22的局部证据，不关闭完整N/K。本批只审查固定native候选，不修改生产代码/配置/分析器，不开放普通APP，不进行探针枚举、串口或烧录。正式构建入口原有产物复核，不是新增构建；本批没有新增宿主、QEMU或独立调度执行。

| 复核对象 | release | debug |
|---|---|---|
| native目录（runs/build/下） | 20261025_032724_f9fc90_f411-nucleo_release_mpu-layout | 20261025_032809_faf829_f411-nucleo_debug_mpu-layout |
| ELF SHA256 | E985180C78ED03026E88C2024C1D8E802B22346DE713FF7079CFAF948D58B664 | 66156EB91F5B74FD6E0A860126DAE909C4FBB2A16B3CB588BB5D2B2DC560EE6B |
| 构建输入与当前匹配 | 128/128，含完整112文件src树 | 同左 |
| 正常无注册配置Idle普通界 | 40 B，10个普通函数 | 300 B，32个普通函数 |
| 仅算术扩展现场候选/容量 | 252/512 B | 512/512 B，无余量依据 |

两份map/调用图/布局哈希亦复核。生产初始化把TIMERS全设None并清空PENDING；唯一注册实现通过kernel兼容门面调用，其全src现有调用者只有本配置排除的Bench。SysTick只对Some(timer)入队，空pop返回None，因此正常配置保持无待分派回调。没有用CPU短测未触发回调代替状态不变量；注册函数未链接只是补充，源码完整调用/状态入口审查是必要依据。

固定release `0x08015E48: b047 / blx r6`及debug `0x0803C8E4: 8847 / blx r1`，使用既有stop_at重算切点函数局部8/24 B，原全部直接调用及驻留成本逐条保持，包括保守panic路径。普通40/300 B只适用于已审查正常配置；通用可信回调根及原自动图的unknown不改，不以白名单或未知成本0取得通过。

执行入口为`powershell -NoProfile -ExecutionPolicy Bypass -File runs/mpu-idle-context-audit/20261025-v1/review.ps1`。开发正反控制16项通过，覆盖切点PC/字节、原直接成本、未知/未证状态/递归拒绝及源/ELF漂移拒绝，不计入宿主或CPU数。命令/原始stdout/stderr、result、源码快照和两层哈希封存均在该目录；`development-observations.json`另记最初内联命令引号和inspect.py遮蔽标准库的工具配置错误，不冒充固件失败样本。

资源风险变化：Idle普通未知减少，但debug最大扩展算术候选恰好512 B，不能签收，也不能据此断言真实溢出。普通界仍保留可能不可达的panic路径，实际支持现场也未裁决。下一批应先检查FPCA/EXC_RETURN、基本/扩展现场同时占用与路径可达性；不直接扩大栈，亦不先假定扩展不可达。RX/TX复用报告61普通界及候选，debug RX最大扩展1976 B距2016 B仅40 B，仍是未验证差额。

`context_composition_verified/full_psp_verified/complete_budget_verified/runtime_peak_verified/normal_app_verified/hardware_access`均false；当前MSP合同未重绑，报告60旧3740/8100 B不可拼入本候选。三任务格式化、正常main父链、完整异常/服务/压力及F411仍缺。报告69四组/25次和报告67旧全套不变，不宣称本批重跑或当前117输入全套PASS。只有N01关闭，W01保持待完整验收。

## 71. 基本现场与三个静态PSP子项 2026-10-25

归属W01/N03/N18/N22。本批没有修改生产/测试源码、正式入口、授权、栈、布局或通用分析器。复核报告61同一native debug/release的各128输入、ELF/map/调用图；原报告70源码快照/不变量合同仍匹配。将架构规则、实际汇编、三条完整普通路径与定向CPU证据合成，不直接把已有候选标成通过。

| 当前native正常路径 | release普通 / 静态PSP / 差额 | debug普通 / 静态PSP / 差额 |
|---|---|---|
| 可信Idle，512 B栈 | 40 / 116 / 396 B | 300 / 376 / 136 B |
| RX，2016 B可用 | 376 / 452 / 1564 B | 1764 / 1840 / 176 B |
| TX，2016 B可用 | 136 / 212 / 1804 B | 1612 / 1688 / 328 B |

按ELF Thumb/data映射检查完整普通函数集合，两profile六个根集合均没有FP/通用协处理器指令或CONTROL写入；各根函数/指令数量与完整字节记录保存在审查结果中。结合基本初始化及当前权限，正常Thread不会自行激活FPCA。Idle还使用报告70无注册不变量，不能将这个合同推广到任意可信回调。两个官方原版PDF的URL/章节和SHA256归档于`primary-sources`及result：DAI0298A的FPCA/EXC_RETURN说明、DUI0553A的异常/栈规则支持Handler与Thread分账；实际行为另由Q回归支持，不以参考手册代替CPU执行。

两个native PendSV的21条指令核对了bit4条件、S16-S31、R4-R11/CONTROL/LR、MSP临时push及恢复；首SVC恢复路径亦核对。当前三根为基本任务，PSP最多叠加32 B硬件、40 B软件和4 B填充；嵌套Handler用MSP，尾链复用帧，初始72 B不再次加到普通链上。合成为`max(72, ordinary+76)`，18项开发正反控制另记，不计CPU。相应根的context_composition_verified/selected_static_psp_bound_verified为true，完整预算位不改。

| 实际执行 | 样本目录（runs/下） | 结果 |
|---|---|---|
| Q debug | qemu-mpu/20261025-204810-c03ef0 | 四组/7次/4 ELF/117输入PASS |
| Q release | qemu-mpu/20261025-204959-3f1df7 | 同上 |
| 固定native开发审查 | mpu-context-composition-audit/20261025-v1 | 18项控制PASS；选定三根合成，非新native构建 |

正式命令为`run_qemu_mpu.ps1 -Case irq-context,fp-context,fp-denied,fp-revoked`，PowerShell调用须以四元素数组传Case，release加`-Release`；本批实际通过独立`powershell -NoProfile -ExecutionPolicy Bypass -Command`进程调用正式入口，未更改机器执行策略。irq-context四参数各含FP/basic任务64轮，覆盖MSP基本/扩展、0/4 B填充、真实IRQ37、SVC阻塞/恢复、完整整数/FP恢复及CFSR0；fp-context三角色为65/64/64轮且mismatches0。两次权限负向实际NOCP，CFSR=0x80000、CPACR=0x500000、EXC_RETURN=FFFFFFFD，有授权先初始化和换域撤销分别检查。

Q irq-context SHA256：debug `7E58DAE98FAC254918C769CEFF12A7AA700E4F4FA467092D508492F6ED36EE1B`，release `AFEEC209F8E5090785390D4F33B1EB51187102830D55730B8AD8423674874308`。八份Q ELF完整哈希、两个native哈希、命令/逐行原始日志、117输入及收尾校验见正式目录和审查result/seal。两profile源清单完全一致且全部匹配当前；普通源未变，不增加新的宿主用例。

debug Idle先前512 B扩展候选在当前正常基本路径中已解释，实际支持静态界为376 B；不是删掉浮点支持或扩大栈。以后加入FP/CONTROL写入、修改权限/回调或初始化后该依据失效，须重新核算。Q不是native Idle业务/峰值或F411行为，静态差额也不是未来改动承诺。环境启动策略和Windows下载TLS信任错误单列`development-observations.json`，最终PDF用正常证书验证的WSL HTTPS下载，不记录为固件失败或绕过TLS。

本批未运行宿主/native构建/独立调度/硬件，未跑默认28组/98次全套。当前MSP合同/真实正常main、命令/健康/Sender格式化、峰值、全部服务/来源/异常/业务/压力及F411仍缺，full_psp_verified/complete_budget_verified/runtime_peak_verified/normal_app_verified/hardware_access保持false。仅N01关闭，下一批先处理当前MSP/正常main，再继续三任务格式化，不重复已绑定三根或开放普通APP守卫。

## 72. 当前MSP合同重绑与正常main边界 2026-10-25

归属W01/N03/N18/N22。本批重新执行报告60的具体合同，目标为报告61当前native release/debug ELF，不直接搬旧3740/8100 B结论。当前两份ELF/map/图/配置及各128输入匹配工作区，源清单覆盖完整src树；相对旧MSP候选改变的是四份生产文件和两个提取脚本，本批未再修改这些文件。

17份既有合同/驱动按函数身份和偏移机械重定位216处引用，原指令/SP/调用与策略断言保留，随后重放run、首SVC、IRQ、临界区窗口；实际八SVC函数/九表/三原子函数重绑后计算运行期SVC和致命路径，实际向量/MSP重基/NMI/无FP规则重新检查。不是新建通用分析器或按函数名给未知成本0。

| 当前native限定值 | release | debug |
|---|---|---|
| run普通 | 2760 B | 7156 B |
| 首SVC基本/扩展，从run算起 | 212/284 B | 736/808 B |
| SysTick / USART普通 | 280/540 B | 1460/1792 B |
| PendSV软件MSP | 144 B | 772 B |
| 运行期SVC / 故障普通 | 1412/148 B | 5040/1364 B |
| 重基前 / 重基后 / 运行期SVC阶段 | 3740/372/1744 B | 8100/1588/5372 B |
| 限定阶段最大值 | 3740 B | 8100 B |

当前`current_msp_certificate_rebound=true`；数值相同是重算结果，不是继承旧地址。正常Reset/main父链仍null，完整MSP未签收。debug92 B只是在扣该局部界后留给未证明父链与额外余量的容量差额；16项开发控制包括未知父链拒绝、96 B父链超容量和92 B无正差额拒绝，不将显式0 B开发控制当作实际父链。

原重放失败保留`debug.stderr.log`及`debug/registration-v1.py`：旧动态构造器要求SP+32，当前静态描述符实际位于SP+24、DWARF字段偏移4，因此存储为SP+28。补查全部五个静态构造器的字面指针、目标初始化函数、实际store和完整64 B复制后才更新该具体槽位检查；未去掉字段匹配或改生产代码。

另保留聚合审查初版`audit.stderr.log/audit-v1.py`：夹具误用了历史Reset界和8 B Reset驻留假设。实际当前调用图为Reset→main→entry→layout_audit::halt，边驻留0/8/8 B，审计Reset普通96/260 B；它不调用正常run，故不能把这些数值拼到正常启动。首版封存包含仍在输出的stdout产生一处哈希漂移，`audit-v2.py`和原输出保留，最终由进程结束后的外层封存覆盖活跃输出，内层只封存稳定输入；均为开发夹具问题，不是CPU/固件失败。

原始重放命令及stdout/stderr、生成器/旧版本、ABI/表/向量/普通函数链、当前源/ELF/map/图哈希与最终封存归`runs/mpu-msp-rebind/20261025-v1/`。`check-commands.json`保留release0/debug1，`check-commands-v2.json`保留修正debug/bindings/composition全0；最终`audit-v3-command.json`为0，开发控制16项，不另计原报告240项或CPU执行。

本批无新增native构建、宿主、QEMU、独立调度或硬件执行，没有改正式入口/普通守卫。需要身份明确且仍不可运行/烧录的真实正常Reset/main编译依据，再合成当前MSP；现有halt根不能替代。完整三任务格式化、峰值、全部服务/异常/压力矩阵、普通APP及F411仍待验收，`normal_main_parent_verified/full_psp_verified/complete_budget_verified/runtime_peak_verified/normal_app_verified/hardware_access`保持false，仅N01关闭。

## 73. 正常入口隔离审计与实际父链 2026-10-25

W01/W02新增显式F411 `mpu-entry-layout`，继承原只链接内存/数据描述，编译正常保护main的同一主体。build.rs仅在此模式使用GNU风格Reset包装和独立ELF入口，原Reset以只读`__real_Reset`引用保留；实际产物的向量/入口、6 B CPSID/WFI循环、原Reset引用和双标记均由后链接检查验证，不把链接选项当作已生效。普通仅启用mpu的编译拒绝原样保留，无内核服务、权限、业务容量或映射变更。

| 新入口候选（runs/build/下） | SHA256 | 正常父链 |
|---|---|---|
| 20261025_213749_980429_f411-nucleo_release_mpu-entry-layout | 8005EF11B5622F2BD4A5BBA2435085345C7F48DD7C32471D29126B8BC44F9154 | 16 B |
| 20261025_213940_b36b53_f411-nucleo_debug_mpu-entry-layout | 4D4D24093E639BDD2C364C94380B0609087AF796D3FB8109D836E0537EE6213B | 16 B |

实际原Reset→main→Rust entry→run驻留0/8/8 B，三个BL目标/图和完整包装体字节匹配，Reset无SP写。DefaultPreInit实际为6 B平衡push/mov/pop、峰值8 B，已返回后再进入main，单列互斥阶段而非累计24 B。14项固定ELF开发控制拒绝错误向量/ELF入口、缺CPSID、错误Reset引用/标记和未知父成本，不计CPU。实际复位不执行这些正常根，normal_main_parent_verified仅是审计候选的静态子项，normal_app_verified仍false。

| 其他实际执行 | 样本目录（runs/下） | 结果 |
|---|---|---|
| 旧layout release/debug | build/20261025_215040_af1831_f411-nucleo_release_mpu-layout；215127_c94347_f411-nucleo_debug_mpu-layout | 两构建通过，保留原Reset/旧模式行为 |
| entry无Python | build/20261025_215216_a7549d_f411-nucleo_release_mpu-entry-layout | 通过，隔离检查仍启用，stack_evidence为空 |
| 可信F411 release/debug | build/20261025_215242_25365a_f411-nucleo_release_app；220005_8a809c_f411-nucleo_debug_app | 两构建通过，无包装/审计标记，向量/入口仍为原Reset |
| 可信F103 release | build/20261025_215505_3962cd_f103c8-bluepill_release_app | 构建通过，原无MPU兼容路径 |
| 宿主 | host-tests/20261025-214350-2d0b33 | 323次/313不同名PASS，97输入，无Python单元执行 |

含两主候选共八个构建通过，各129输入覆盖完整113文件src树，收尾匹配当前；每份ELF/map/配置/原始编译输出均保留。新入口Flash载荷release137428/debug391144 B，内核静态RAM27804/27928 B，冻结64/8/56 KiB和五栈/guard不变。新ELF地址/保留图变化，旧报告72的8100 B不得与新16 B直接拼接；下一批固定entry候选重绑原合同，不用halt候选来回替换。

六配置拒绝包括正式入口非F411模式拒绝，以及负向cargo check的普通mpu、entry+Bench、entry+MPU probe、entry+UART probe和entry+F103；后者只验证非法特性，不生成可运行固件，不作为多板构建旁路。两份entry ELF复制改名且无元数据后，正式flash入口均在创建烧录目录前拒绝；PATH固定到无硬件where.exe替身并验证解析路径，未枚举或访问真实探针。没有QEMU、独立调度、串口或实机执行，未宣称全部兼容矩阵通过。

额外F103 debug APP `build/20261025_215258_6b7404_f103c8-bluepill_debug_app/`失败保留，链接器最后报告超过64 KiB Flash 66752 B；该目录没有固件快照。原默认多板矩阵要求F103 release，本次release另行通过，不改容量/缩业务、不将debug改记PASS，也不在未比较旧源码前追溯断言历史原因。N23完整验收仍未关闭。

原父链验证器误猜DefaultPreInit为2 B/0栈，`entry-v1.py`及重复确认的原失败保留，改按实际6 B/8 B完整返回体检查。聚合读取器曾把Windows PowerShell控制台stderr强按UTF-8解码，`audit-v1.py/audit.stderr.log`保留；改为匹配原始字节中的ASCII拒绝标记，不重写日志。全部命令、正反控制、源码快照和最终两层封存归`runs/mpu-entry-layout-audit/20261025-v1/`。

当前交付是正常入口审计和静态父链，不是普通保护APP开放。新候选current_run_handler_certificate_rebound/complete_budget_verified/runtime_peak_verified/normal_app_verified/hardware_access仍false；三任务格式化、完整服务/异常/压力、实际BSP与F411仍待验收，只有N01关闭。

## 74. 同一entry-layout资源合同重放 2026-10-25

本批按先规划后的A批次，只处理报告73两份固定entry-layout候选的既有合同重放与合成。各129个输入匹配当前完整113文件src树，release ELF SHA256 `8005EF11B5622F2BD4A5BBA2435085345C7F48DD7C32471D29126B8BC44F9154`、debug `4D4D24093E639BDD2C364C94380B0609087AF796D3FB8109D836E0537EE6213B`不变；没有生产/测试源码、正式脚本、通用分析器、栈/guard、映射或容量变更。

| 真实执行的固定ELF审查 | 结果及范围 |
|---|---|
| 初始化/注册/run/首SVC及IRQ/屏蔽窗口 | 两profile通过；run2760/7156 B，debug已分区的启动UART局部7768 B，均未加父链 |
| 运行SVC/故障 | 八SVC函数/九张表、三个原子函数重新绑定，SVC普通1412/5040 B、故障普通148/1364 B；实际向量/重置MSP/无FP诊断检查通过 |
| 正常父链和隔离复位 | 重验同一ELF的0/8/8 B驻留、默认pre-init返回及实际隔离向量/入口 |
| Idle/RX/TX | 实际类型入口、worker BL、空队列前提、完整普通成本、编译指令及基本现场合成通过；PSP仍release116/452/212 B、debug376/1840/1688 B |
| 合成 | 启动前重置局部加入16 B，重置后/运行期不加；局部MSP3756/8116 B，相对8 KiB差额4436/76 B |

这里的76 B只对应被审查阶段的局部包络，不签收完整MSP/IRQ/SVC生命周期或运行水位。默认pre-init8 B及其保守故障候选340 B单列，不重复加到main/run。五任务完整PSP尚未成立，命令/健康/Sender格式化未知仍阻断完整预算；普通APP不开放。

迁移最初被原检查拒绝：Rust特性改变单态化hash，不能把同名函数顺序当作类型身份；debug有两个Primask副本及重排的临界区实例。补用完整DWARF名称/命名空间/CU或唯一实际调用者与BL目标，嵌入的atomic-store符号片段同样绑定实际类型，保留原逐字节/表/帧/调用检查。五个初始化目标只是重新排序期望列表，未删目标或放宽ABI。运行期额外断言包装器和故障原子类型也分别重绑，不选任意同名实例。

九次归档拒绝/启动错误及读取器旧版本见`development-observations.json`与对应原始stdout/stderr；另有一次PowerShell路径预检的标量/数组问题在启动子进程前修正。它们是开发审查失败，不是CPU运行结果。最终Idle原16项控制、四项PendSV反向控制、六根编译基本状态检查和四项阶段合成控制通过，计数分别保留，不合并为H/Q测试数。

原始命令/退出码、逐函数/表/指令、源码快照、输入与ELF/map/图哈希及两层封存归`runs/mpu-entry-resource-audit/20261025-v1/`。最终summary检查418个文件，外层在进程结束后核对输入并封存包括stdout/命令回执的产物，避免给活跃日志提前计算最终hash。

本批新构建/宿主/QEMU/独立调度/硬件执行均为0。两个选定合同重绑位为true，complete_budget_verified/full_psp_verified/runtime_peak_verified/normal_app_verified/hardware_access仍false；只有N01关闭。后续B批次从健康任务单个格式化点开始，不重复已闭合A批次，不将历史完整矩阵或F411验收补记为本批通过。

## 75. 健康快照格式化单点静态审查 2026-10-25

按有界B批次，仅处理`health_line`快照有效时的一个18参数输出点；固定报告73/74同一entry-layout双profile，各129输入覆盖当前全部113文件src，ELF/map/图不变。不重跑A批次，不改生产/测试源码、正式入口、通用分析器、栈/guard、权限或业务容量；审计产物仍不可运行/烧录，普通mpu守卫保留。

| 实际静态核对 | 结果与限定 |
|---|---|
| 类型及参数对 | 两profile各18对、五种目标：u64/&str/bool/u32/Value<u32>；debug构造器完整类型/叶子体/复制及release每字存储/指针/DWARF分别核对，不依赖地址顺序 |
| 文本与descriptor | 各18段只读文本、个数18及fmt=None；debug具体new_v1完整体与只读None常量，release显式descriptor通过 |
| 接收者 | release inline Record、debug output::line/Record::write_fmt实际路线；16 B/4 B只读虚表、方法槽及512 B任务侧缓冲通过 |
| 顶层分派 | 实际fmt::write五个分派点按Record槽或已核对callback绑定；`cost.json`保留内部padding/虚调用原未知，不冒充完整界 |
| 默认上下文 | 仅本点fmt=None、flags=0xe0000020、width/precision=0及固定callback/Record条件，核对活动分支与接收者/选项保持；冷门padding/表不可达而非成本0，原通用图保持未知 |
| 普通调用成本 | formatter340/828 B，emit396/1300 B，加health_line驻留296/760 B，得到该点692/2060 B；严格递推无未解callee或递归 |
| 指令集合 | scoped emit普通集合21/103函数、1931/4333条指令出现数，无FP/协处理器或CONTROL写入；Thumb/data分开读取 |

该点界不包含enter_static、protected_app/worker/cycle父帧、PSP软硬件保存/对齐/guard，也不是整个健康任务预算、运行水位、WCET或F411实测。保守保留write_prefix和Record::write_char潜在成本，tail仅在实际恢复后按0驻留分账；不把这一上下文的默认选项推广到其他格式化点、类型或writer。

23项开发反向检查通过，分为参数/类型六项、分派上下文四项、默认选项四项及内存内指令/数据变异九项。变异拒绝错误参数字、复制目的、新v1个数、Record尺寸、文本长度及Formatter帧，实际ELF未修改；不计宿主H套件、Q或目标CPU执行。原`point-command.json`/`point-v1.py`保留release读取器误套旧debug helper的失败；原helper不改，release按实际调度后的指令和inline receiver独立核对。

原始命令/退出码/stdout/stderr、类型/字节/调用路径、源和本地rust-src辅助快照、ELF/图哈希及封存归`runs/mpu-health-format-point/20261025-v1/`。本地rust-src仅为可查辅助依据，实际ELF的类型、descriptor、分支和调用检查独立绑定；不以源码路径或编译器版本代替机器码检查。内层封存329份输入，外层在过程结束后复核并覆盖最终日志/命令回执，不提前对活跃stdout封存。

本批新构建/宿主套件/QEMU/独立调度/硬件执行均为0。selected_point_input_domain_verified/selected_point_ordinary_bound_verified仅在本点成立，worker_format_domain_complete/full_psp_verified/complete_budget_verified/runtime_peak_verified/normal_app_verified/hardware_access仍false，只有N01关闭。下一批盘清健康任务其余生产者/参数/选项、满足条件后复用并合成worker；命令/Sender、完整异常/水位、普通APP及F411仍待验收。

## 76. 正常健康worker完整静态PSP 2026-10-26

本批由报告75单点继续完整健康格式化域/入口，不重建或切换候选。仍固定报告73的两份F411 entry-layout ELF，各129输入覆盖当前全部113文件src，源/ELF/map/图不变；本批25日启动、26日收尾，证据归`runs/mpu-health-worker-audit/20261025-v1/`。无生产/测试源码、正式入口、通用分析器、栈/guard、分区、权限或业务容量修改，普通APP守卫和审计禁止运行/烧录边界保持。

### 76.1 完整闭域，不作单点外推

固定源码/子模块/调用者人工审查与实际根可达调用者清单一致：五个生产函数、十个emit点、每profile72参数，全部fmt=None；文本计数仅是人工审查佐证，不宣称Rust解析器。debug核对每个具体Display构造器、完整参数对复制、具体Arguments叶子/None值及文本；release核对全部descriptor、只读片段/计数及72个callback字。

八个源类型对应七目标。usize在release仅保留u32符号；实际ELF32、DWARF宽度4及同一u32目标核对后才承认该平台别名。新增i32的实际符号位提取与pad_integral正/负入口，以及Value<bool>的完整None/Some实例分别核对；只有此前证明的零width/无alternate/固定Record条件被复用，未知类型和非默认选项不被接纳。机械复用产物明确替换为十个真实生产者/72参数/七目标前提，不伪造一个18参数descriptor，也不修改原字节/SP/槽位检查。

### 76.2 实际结果

| 正常完整HealthPrivate静态根 | release | debug |
|---|---|---|
| 普通软件界 | 1060 B | 3636 B |
| 普通函数集合 | 43 | 402 |
| 编译指令出现数 | 4418 | 17019 |
| 基本PSP界（普通+32+40+4，初始72取max） | 1136 B | 3712 B |
| 扣guard后可用栈 | 4064 B | 4064 B |
| 相对该静态界差额 | 2928 B | 352 B |

根为同一ELF已核对的HealthPrivate enter_static，包含全部protected_app/worker/cycle/诊断父帧，不再以692/2060 B单点值充当整任务预算。严格递推没有未解callee或递归；完整集合按Thumb/data映射扫描，无FP/协处理器或CONTROL写入。当前权限0、初始基本状态、同一ELF的基本40 B软件/32 B硬件/最多4 B对齐规则分别核对/复用，Handler/MSP保持独立。debug最深保守路径经过诊断TaskInfo解码及其检查/错误链，release经过周期健康输出；没有删panic路径或改变容量凑数。

### 76.3 控制、封存与限制

16项开发反向检查通过：两profile分别拒绝生产者缺失、非默认描述、参数总量变化、额外callback、未审查范围、通用根冒充已解及错误符号位提取；另拒绝release错误Option<bool> niche和非终止POP被当作退出块。内存内变异不修改ELF，不计H/Q或目标CPU执行。原通用core::fmt::write图仍有五个未知分派，未写回通用白名单。

两次原拒绝和读取器版本保留：第一次线性回看寄存器错误包含提前退出的POP-PC恢复，只排除实际结构确认会退出的恢复序列，非终止POP仍拒绝；第二次依赖release已被合并掉的usize符号，改用上述实际字宽/目标依据，不按顺序猜函数。另一次临时诊断导入路径错误未产生证据输出或固件，单独记录。全部命令/退出码/stdout/stderr、类型/descriptor/帧/路径、源码快照、原始候选哈希和两层封存均保留，内层334份输入核对，外层在过程结束后覆盖最终日志/回执。

本批新构建/宿主套件/QEMU/调度/探针/串口/实机执行均为0。Health正常格式化域、完整普通根和基本静态PSP子项成立；Idle/RX/TX既有子项不变，命令/Sender仍未闭合。352 B不是运行水位或整体系统余量，full_psp_verified/complete_budget_verified/runtime_peak_verified/normal_app_verified/hardware_access仍false；完整MSP/服务/业务/兼容/普通APP/F411待验收，只有N01关闭。下一批转命令worker完整闭域，不重复已闭合子项。

## 77. 正常命令worker源码闭域与静态PSP 2026-10-26

本批只处理正常CommandPrivate/ServiceIo完整静态入口，固定报告73两份native entry-layout，不修改生产/测试源码、正式入口或通用分析器。各129输入覆盖当前全部113文件src；Flash/分区/权限/栈/guard/业务容量及审计不可运行/烧录边界不变，普通保护APP仍拒绝。原始证据归`runs/mpu-command-worker-audit/20261026-v1/`。

### 77.1 源码合同与实际编译核对

人工审查command_worker/command_output/cnc_output、入口/ServiceIo/Record路线，共25源码生产点、23文字/类型族、53参数；均为默认选项，Echo输入只作&str。六个源类型&str/bool/u32/命令Value/usize/u16对应五个实际callback，usize经实际ELF32/4 B DWARF和目标相同核对，不依赖符号顺序。

debug核对全部53个具体Display构造器及25个完整Arguments叶子、只读文本/族与默认None值。release核对21个可见Display常量及十个实际fmt::write调用的Record虚表；同一只读24 B虚表和旧单点证据哈希与当前两ELF再次交叉核对。**release未逐字解码全部内联/合并descriptor，本结果采用固定源码及类型化编译合同，不宣称全量descriptor字节级证明。** 原core::fmt图五处未知仍保留，仅对该源码域的默认上下文覆盖。

当前ELF的三/九个相关枚举表函数重验通过且未丢原调用；Sender engine不在命令PSP执行。新增u16实际最终调用参数/Formatter寄存器、命令Value完整Some/None分支分别核对。Value的release Some保留16 B普通调用u32，None为无帧Record尾调；debug两分支32 B。没有误套健康Value的不同机器形态。所有选项和固定Record保持依据及失效条件见产物`source-review.md`。

### 77.2 静态结果与控制

| 正常CommandPrivate完整静态根 | release | debug |
|---|---|---|
| 普通软件上界 | 1140 B | 3396 B |
| 普通函数集合 | 53 | 482 |
| 编译指令出现数 | 6178 | 20730 |
| 基本PSP界（初始72与普通+32+40+4取max） | 1216 B | 3472 B |
| 扣guard后可用栈 | 4064 B | 4064 B |
| 相对该静态界差额 | 2848 B | 592 B |

严格递推从当前具体enter_static根开始，包含入口/worker/服务/RPC与检查/panic路径；未知/递归仍拒绝。最深保守链经unknown_fields的Sender RPC/Response解码，debug继续进入slice前置检查/panic，不是单个格式化调用成本。完整普通集合无FP/协处理器/CONTROL写入，基本状态、权限0和现场成本与同一ELF前证据相符；没有删panic或扩大栈使其通过。

28项开发拒绝控制全部通过，覆盖未审查范围、生产点/文字族/参数总量、未知类型/缺失callback、非默认flags/width、错误Record槽、通用根未知、u16参数、Value判别、实际默认初始化及尾片段参数数/文本长度。内存内变异不改ELF，不计宿主H套件、目标CPU、Q或实机执行。

### 77.3 原始失败、封存及未验收项

原辅助脚本拒绝均保留日志/命令回执和版本：release常量加载被调度交错而非相邻、debug同名泛型符号不唯一、Arguments尾片段叶子原仅支持(2,1)，以及本批两次局部指令预期（CBZ操作数字段、完整体指令数）和一次Windows路径分隔计数。修正局部读取依据后重新执行，不改内核/业务代码，不把这些辅助失败报告成CPU缺陷。

353输入封存及初次190产物复核零漂移；最终独立检查重新核对全部输入/早期产物、旧Record证据、两个实际虚表和完整113源文件集合，最终197产物封存。原ELF/map/源/类型/调用链、逐函数帧、所有阶段stdout/stderr/退出码和失败版本均在目录内。命令入口为该目录`review.ps1`及`verify_final.ps1`；它们只作开发侧静态审查，不是普通固件运行入口。

本批新构建/宿主套件/QEMU/调度/探针/串口/实机执行均为0。Idle/RX/TX/Health/Command已有五个正常基本静态子项，不表示五个APP任务均完成；Sender、完整MSP生命周期/水位、普通APP、服务/业务/兼容全矩阵及F411仍待验收。release_descriptor_words_all_decoded/full_psp_verified/complete_budget_verified/runtime_peak_verified/normal_app_verified/hardware_access仍false，只有N01关闭；下一批独立审查Sender，不重复健康/命令或更换native候选。

## 78. 正常Sender非默认格式化与六根静态PSP 2026-10-26

本批固定报告73同一两份F411 entry-layout，完整正常SenderPrivate/ServiceIo入口及源码域独立核对；没有生产/测试源码、正式入口、通用分析器、配置或容量/栈/guard变化，审计产物仍不可运行/烧录。各129输入匹配当前全部113文件src，原始证据归`runs/mpu-sender-worker-audit/20261026-v1/`。

### 78.1 格式化不是全默认

源码可达生产者仅output::bridge_line/realtime两点、四参数、三个实际目标；LINE的u32/&str默认，RT的u32默认及u8 {:02X}非默认。debug四个具体参数构造器、完整new_v1<3,2>和非泛型new_v1_formatted叶子/调用参数/参数对复制核对。release RT在Engine::realtime中，LINE在Sender run中内联；实际Record/Formatter构造、文字及两个虚调用按当前SP偏移绑定。没有把Sender误当作另一个全默认格式化任务，优化descriptor未全量逐字解码的源码/类型化编译合同限制继续保留。

两profile各有真实只读48 B选项表。DWARF证明24 B Placeholder字段重排及8 B Count布局；第0位置默认/Implied宽精度，第1位置flags0xe9000020、字面width2、Implied精度。实际fmt::write的Count分支/逐参数选项覆盖、位置到callback及错误立即退出核对，默认/非默认分派目标集合分别固定，不能让&str接受hex选项。

u8 UpperHex实际读取字节/大写查表、一至二位数、非负pad_integral参数核对。补零分支和Record.write_char('0')、成功后选项恢复分别核对；错误可不恢复但调用者立即退出。泛用alignment表不可达的依据为默认零宽或实际零补位选项，不是将其当零成本；保守成本仍包含完整体所有直接/Record callee，包括冷门调用。全部映射体SP写入、固定epilogue和虚表槽逐项检查，未修改通用图未知或添加全局白名单。

### 78.2 完整静态结果

| 正常SenderPrivate静态根 | release | debug |
|---|---|---|
| 普通软件界 | 1548 B | 3876 B |
| 普通函数集合 | 39 | 435 |
| 编译指令出现数 | 5011 | 18700 |
| 基本PSP界 | 1624 B | 3952 B |
| 扣guard后可用栈 | 8160 B | 8160 B |
| 对该静态界差额 | 6536 B | 4208 B |

当前一/四个枚举表函数在实际候选重验，release五种ControlOp全部并集，未丢任一原调用。严格递推由具体enter_static根开始，包含protected_app/worker/ServiceIo/Engine及检查/panic；最深保守链经serve、控制与RT格式化，debug进一步进入复制前置检查/panic。普通集合无FP/协处理器/CONTROL写入，无旧可信cnc_sender/logger适配器可达。按当前权限0/基本状态和同一ELF现场依据取max(72,普通+32+40+4)，没有扩大栈或删失败路径。

同一ELF的Idle/RX/TX/Health/Command旧依据经原哈希和具体根核对后合并，`normal-basic-roots.json`及[资源37](MPU_RESOURCE_BUDGET_v1.md#37-正常sender及六个基本静态psp入口)给六个正常基本静态入口完整表。它不包括任意FP/回调策略、实际运行水位或完整MSP，也不构成开放普通APP的批准。

### 78.3 控制、原失败及证据范围

37项开发拒绝及三项正向控制通过，覆盖生产域/点数/参数/类型、默认与非默认目标交换、width/zero-pad/参数位置、实际u8读取、补零分支、选项恢复、冷热虚表槽、未审查SP写入和formatted Arguments存储；正向核对两类分派未被删除及release全部五种ControlOp并集。内存内指令/数据变异不修改ELF，不计宿主套件/目标CPU/Q/实机执行。

两次辅助失败/旧版本保留：沿用Command单case假设遇到Engine五case，并集已补且正向控制证明未丢调用；完整pad_integral体SP检查原只接受POP-PC epilogue，补实际POP-LR/BX尾调形态后通过。没有为使读取器通过改业务或编译参数。原始命令/哈希/退出码/stdout/stderr、源码快照、DIE/选项字节/调用链、350输入及174产物封存复核均归该目录。

本批新构建/宿主套件/QEMU/调度/探针/串口/硬件执行均为0。all_normal_basic_static_roots_reviewed=true限定冻结正常五域无FPU授权及固定可信Idle；all_descriptor_words_decoded/full_psp_verified/full_msp_verified/complete_budget_verified/runtime_peak_verified/normal_app_verified/hardware_access仍false。当前仅N01关闭；下一批转完整MSP生命周期/嵌套及debug局部8116/8192 B差额风险，普通APP/服务/业务/兼容/F411门槛不变。

## 79. 正常支持拓扑的条件静态MSP生命周期 2026-10-26

固定报告73双profile entry-layout，各129输入覆盖当前113文件src；源/ELF/map、原容量/栈/guard不变。旧MSP字节/表合同按原封存复核复用，七个普通根/profile独立严格递推，debug有完整PRIMASK体依据的可中断界重算5868 B；未宣称重跑全部旧合同。证据归`runs/mpu-msp-lifecycle-audit/20261026-v1/`。

### 79.1 条件和结果

生产F411四位、PRIGROUP0使SysTick/PendSV同为0xf0，SVC/两UART同为0；正常Handler无SVC，生产策略须验证成功且保持不变。九种正常链最多两层，不用Q八位值或将同级pending/tail-chain当嵌套。架构依据为既有归档ARM DUI0553A 2.3.6-2.3.7，原PDF哈希保留；不是实测IRQ优先级。

首SVC和四故障入口实际字节/原哈希重验，核对首任务MSP丢弃后无软件栈帧/C调用、PSP/CONTROL先于BASEPRI释放；故障软件前缀零压栈，重基后不加旧父帧。运行Thread硬件帧归PSP，PendSV的PSP软件区不加MSP；NMI为实际8 B默认停机体，保留重基前332 B、重基后108+108+8 B保守项，未删除panic/未知路径。

| 条件静态MSP阶段 | release B | debug B |
|---|---|---|
| 启动/UART/故障，含16 B父帧 | 3756 | 8116 |
| 运行SVC，含保守故障/NMI | 1744 | 5372 |
| SysTick+UART，含保守故障/NMI | 1260 | 3692 |
| PendSV+UART，含保守故障/NMI | 1124 | 3004 |
| 致命诊断重基后 | 372 | 1588 |
| 全16阶段条件静态最大值 | 3756 | 8116 |
| 8192 B内静态差额 | 4436 | 76 |

完整16阶段见`lifecycle-checked.json`和[资源38](MPU_RESOURCE_BUDGET_v1.md#38-正常支持拓扑的条件静态msp生命周期)。新增正常嵌套没有抬高旧最大值，debug峰值经启动policy构造（局部2592 B）及迭代/复制，不是任务运行期；未复现生产溢出或证明必须改代码。正常Flash复位/有效可信状态是前提，不外推任意初始IRQ/回调/SP破坏、Rust初始化前诊断或物理存储失效；四致命入口本身均纳入，压栈失败/lockup仍待独立验收。

### 79.2 控制与限制

40项开发拒绝/两项正向控制通过：错误位数/优先级/分组/IRQ集合、未知或重复父帧、缺根/成本/对齐/NMI、混算PSP/MSP、无依据PRIMASK排除及丢弃/NMI体变异均拒绝；无排除的debug保守模型超8192 B，不能偷偷删除中断。九种链及丢弃后无父帧有正向断言。内存内变异不改ELF，不计宿主套件/目标CPU/Q/实机执行。

首版端到端已通过，随后加强独立合成前置条件与丢弃后零帧断言，以新版本再算同值；旧版/原命令/退出码/stdout/stderr保留，无新增生产失败。319输入/154产物封存复核零漂移，源/候选/逐阶段/旧合同依据/主参考PDF哈希齐备。无新构建、宿主套件、QEMU、调度、探针/串口或实机操作。

normal_supported_static_msp_lifecycle_reviewed=true仅为条件静态子项。complete_msp_verified/complete_budget_verified/runtime_peak_verified/interrupt_nesting_cpu_matrix_verified/normal_app_verified/hardware_access仍false，76 B不是实测水位/接受余量。下一批转有界MSP水位观测设计及共享启动Q验证，F411和其余矩阵另验；普通APP守卫及仅N01关闭状态不变。

## 80. MSP有界观测与专项验证 2026-10-26

本批先冻结[MSP契约](MSP_WATERMARK_v1.md)，再实现共享pre_init涂色和SysTick末尾采样，保留原8 KiB MSP、64/56 KiB内核/用户分区、五栈/guard及业务容量。非特权直接调用在读取内核状态前拒绝，可信查询只复制缓存，无新SVC/业务权限/协议。实际加载在同一汇编块内比较实时MSP，地址不低于MSP时不读活动帧；最多32位置/步。旧128 B底部测试守卫只读，不再重涂。

### 80.1 当前专项与原始记录

| 环境 / 范围 | runs下目录 | 实际结果 |
|---|---|---|
| 宿主完整Rust套件 | host-tests/20261026-031305-f56bee | 326次/316不同测试体通过；含三项新MSP几何检查，未指定Python提取器套件 |
| Q release：msp-watermark、startup0/6 | qemu-mpu/20261026-031647-c36c32 | 两组/三次通过 |
| Q release：core、fp-context、irq-context四参数、fault-matrix八参数 | qemu-mpu/20261026-031821-fbab82 | 四组/14次通过 |
| Q debug：msp-watermark、startup0/6、core、fault-matrix八参数 | qemu-mpu/20261026-031657-16a078 | 四组/12次通过 |
| Q debug：fp-context、irq-context四参数 | qemu-mpu/20261026-031811-fb6e08 | 两组/五次通过 |
| native release仅链接 | build/20261026_031010_adcbcb_f411-nucleo_release_mpu-entry-layout | 构建/布局/正式栈提取通过，不可运行/烧录 |
| native debug仅链接 | build/20261026_031205_76eba8_f411-nucleo_debug_mpu-entry-layout | 构建/布局/正式栈提取通过，不可运行/烧录 |

每profile六组/17次为最终匹配输入下的定向范围，不是完整29组/99次Q。宿主不执行MRS/pre_init/权限；Q真实MPU/异常不能替代F411。早期定向通过及Handler拒绝断言加强前的回执均保留，不重复累计为新覆盖。

### 80.2 可观察断言与水位

专用msp-watermark只创建一个有ClockSleep授权的非特权actor：snapshot/step返回WrongContext，直接调用涂色入口后仍为CONTROL=3，随后至少64次真实阻塞恢复；当前release/debug分别127/126次，CFSR=0。启动时缓存None、临时缺cookie的step返回NotPainted且保持未知；Handler临时将cookie置0后调用入口，必须保持0再恢复原值，使错误重涂不能因标记相同而漏检。没有修改或恢复栈canary来制造峰值。

共享startup0/6仍为原五worker/正常授权/身份1-5，无额外actor/原型权限，保留16步协议、两RPC/Bridge、健康和pending首次切换断言。缓存历史free不回升，轮数不倒退，未知/有效状态、位置预算及实际进度逐tick核对；最终回执唯一且由正式脚本校验数值关系。

| Q样本 | 总量字 | free字 | 使用痕迹 B | max_positions |
|---|---|---|---|---|
| release startup0 / startup6 | 2048 | 1166 / 1166 | 3528 / 3528 | 32 |
| debug startup0 / startup6 | 2048 | 245 / 245 | 7212 / 7212 | 32 |
| release / debug专用拒绝actor | 2048 | 1668 / 501 | 1520 / 6188 | 32 |

使用痕迹是已改变canary的历史观察，不是瞬时SP或最坏上界；包含观测器开销。专用actor负载与五任务业务分别记账。active-boundary本次为false，只有源码/实际ELF的比较和跳过加载依据，不声称已在CPU触发该分支。Q策略有效八位、测试I/O与逻辑tick限制保持，不签F411四位策略、物理UART/IWDG或微秒时延。

### 80.3 新候选、原失败和剩余工作

native release SHA256为473625CA0023E4D94C37087377E56CA7B8E5E12A437EC76B9735E1ED7AAE8BAE，debug为F2C1A3A384AE8BA2617E71326F17EC811D8C6131ED882F26CB72B94DD259C6EB。Flash138172/394200 B、内核静态RAM27872/27996 B；采样状态64 B、.uninit标记4 B，各比前一候选增68 B。实际ELF强pre_init及0局部栈/painter98 B体、Reset首BL、固定范围/标记位置及采样加载序列已核对；其余局部帧归[资源39](MPU_RESOURCE_BUDGET_v1.md#39-msp观测实现与当前候选边界)，不把它们当完整采样链。

原native构建`build/20261026_030232_1aa92a_f411-nucleo_release_mpu-entry-layout`及Q构建`qemu-mpu/20261026-030206-9d155d`因context中新msp模块与寄存器导入同名而失败，未执行Q；使用寄存器别名修复，原日志/失败状态不改。原外部-File数组传参仅记录startup6，最终用真实PowerShell数组明确执行0/6，不以旧元数据声称两项通过。无新的运行期失败；早期重复专项与加强Handler可观察性的回执原样保留。

源码快照、源/固件/配置/日志哈希、局部帧和反汇编归`runs/mpu-msp-watermark/20261026-v1/`。旧报告79和六根PSP只保留原候选适用范围；生产源码/固件已变，当前完整PSP/MSP/临界区时延尚未重定，不能沿用旧8116 B或旧全量PASS。独立调度、配置拒绝/多板兼容、其余MPU组/服务/业务矩阵、F411水位/接受余量/性能/长稳仍待验收。本批未枚举探针、打开串口或烧录；普通APP守卫和仅N01关闭状态保持。

## 81. 采样调用链掩码与回归阻断 2026-10-26

本批复用报告80固定native，不改生产src、主构建、优先级、100 tick阶段截止、容量/guard或MPU策略。只补采样分支依据、Q掩码夹具/回执和完整回归，不开放普通APP，不操作硬件。证据归`runs/mpu-msp-sampler-audit/20261026-v1/`。

### 81.1 新增分支与临界区

原严格递推器源码哈希固定，仅调用reachable/bound；release9/debug66个普通函数直接可解，无overlay或未知赋零。on_tick软件界88/892 B，release实际从SysTick恢复后尾调（驻留0），debug包装/内体8+16 B驻留，故该分支软件界88/916 B。包含检查/panic最大链，不是整个SysTick/异常嵌套、硬件现场或完整资源。16项内存内负向控制拒绝，不计CPU/宿主测试体；完整函数/指令/最深路径和工具命令归release.json/debug.json/checked.json，原native ELF/source/map/图哈希再核对，未重建。

正常返回的free闭包只访问内核缓存和固定MSP，每步最多32位置、每位置最多一读，忙立即返回；不等待设备/服务或执行用户回调。源码引用为锁定cortex-m 0.7.7 interrupt.rs/primask.rs，原始文件另存。panic可保持PRIMASK停机，32位置不代表≤100 us/WCET；F411周期、完整嵌套和接受余量仍缺。

Q专用msp-watermark新增原始PRIMASK 0和1下的成功step，以及1下NotPainted拒绝；均保持入口掩码和预存PendSV/已有pending。首版`runs/qemu-mpu/20261026-033017-0ca91a/`因把is_active误读为“已屏蔽”而失败，原ELF/日志保留；库的Active实为可配置异常允许（原始位0），后改MRS原始位检查，生产free无修改。定向`033145-d23f25`及完整/补验中的同case通过，新MSP_WATERMARK_MASK唯一回执由正式脚本校验，原权限拒绝/阻塞恢复/预算断言未删。

### 81.2 实际执行范围

| 环境 | runs下目录 | 结果 |
|---|---|---|
| 宿主Rust/提取器 | host-tests/20261026-033544-886a83 | 326次/316不同Rust测试体，Python80项通过，分列计数 |
| Q完整release | qemu-mpu/20261026-033348-5d4538 | 29组/99参数行全通过，121输入 |
| Q完整debug尝试 | qemu-mpu/20261026-033337-cc5db6 | 38行37PASS/1FAIL，startup16后停止；不能写完整通过 |
| Q独立debug尾部 | qemu-mpu/20261026-034055-e65540 | 59行58PASS/1FAIL，含原首轮未执行的FP/跨域/故障/IRQ/MSP和startup19/20/21；21失败 |
| 调度debug contract | qemu-scheduler/20261026-033358-contract-56dec0 | 13确定性+1真实闭环，contract_gaps=0 |
| 调度release contract | qemu-scheduler/20261026-033643-contract-4b5ba7 | 13确定性+1真实闭环，contract_gaps=0 |

两次debug为同一121输入集合、97个不同参数行，合计95PASS/2FAIL；startup17/18未执行，不以release或旧profile补记通过。未改CPU核心实现或新建native，当前native/布局只按完整生产输入哈希复核报告80原构建，不计新执行。多板兼容/配置拒绝未重跑；Q模型DebugMonitor缺项仍为required-F411，不算硬件通过。

### 81.3 两个未解释失败

两失败均使用debug startup ELF SHA256 0607B71F4467A8BF612E9023DB3EBBA76303DBDD4DF2139A7EC28BBE77D5F58C，原报告80 startup0/6亦为该ELF；不是重建后混配结果。

1. startup16：128行装入、job_full拒绝、启动成功并观察CNCOUT LINE 1-14，随后ERR outcome_unknown；capacity_fixture.rs:124要求OK而停止。阶段代码提示流送ACK的InjectResponse（业务opcode11）值得优先观察，但原失败没有发布pending/opcode/ID，不能当成已证实。现有RPC_TIMING只跟踪LOAD opcode3，最后id132成功及status0不足以证明本次请求越过截止或完成丢失。
2. startup21：output_fairness_fixture.rs:228在Logs阶段断言cnc.tx_pending属于LINE_BYTES+1..127失败，尚未进入500 tick Hold测量。实际pending值/当时Sender状态未打印，不能断言是0、满环、Sender饥饿或公平算法损坏。该前置用于避免预缓存两行冒充真实Sender推进，必须保留目标。

这两项阻断debug完整回归/普通APP入口签收，但尚不是已验证的内核缺陷。下一批先固定失败ELF和输入，补最小只读现场：容量pending/业务opcode/关联ID、提交/接受/等待/截止/回复/交付及副作用；公平阶段/pending/队列/等待和Sender进度。然后按既定契约判断生产修复或夹具异步预期修复；不扩大100 tick、不盲重发ACK、不允许两个预缓存行、不改优先级/容量/判据，也不以单次重跑通过抹掉失败。完整取证卡见failure-cards.json。

only_sampler_ordinary_branch_verified=true；full_msp_budget_verified/critical_section_microseconds_verified/debug_full_regression_passed/normal_app_verified/hardware_access仍false。只有N01关闭，完整资源/服务/业务/兼容、F411性能/水位/watchdog/长稳继续待验收。下一批不重复MSP工具，先解释这两个回归失败。

## 82. ACK未知结果与公平交错收尾 2026-10-26

本批按手册11.12节只收尾报告81的业务回归阻断。未改生产src、主构建、MPU/内存布局、容量、100 tick阶段截止、优先级或调度策略；未开放普通APP，未枚举探针/打开串口/烧录。新增刺激和观察只在Q专用启动二进制，仍执行生产五worker及正常授权，不增加业务actor或用户特权回调。证据汇编归`runs/mpu-debug-regression/20261026-v1/`。

### 82.1 ACK的两个步骤与确认边界

源码`command_worker::unknown_fields`对原始Bridge响应先做Snapshot（业务opcode12），成功确认Bridge后才做InjectResponse（11）。因此原始ok收到ERR outcome_unknown，不能推断ACK已执行，也不能直接重发。已有失败后的单次重跑通过不作修复依据。

容量串口peer现用后续同客户端CNC STAT确认：此查询经过同一请求FIFO和单Sender同步dispatch/reply，成功快照一定在之前的请求完成业务之后；前提还包括本测试无其他ACK生产者。acked恰好多1表示已执行，禁止重放；acked未变才允许显式CNC RX ok补发；跳变/重复/计数溢出均拒绝。LOAD未知仍不重放。只读快照自己在输出前返回OutcomeUnknown时，整个前导最多允许8次只读重试，部分输出/其他错误仍失败。此规则不外推多客户端通用去重，也未给生产API增加自动重试。

新增startup22在真实接受/复制后、未修改的业务执行前分别让Snapshot和InjectResponse延后110 tick。观察器原来要求RpcAccept载荷长度>=1，漏掉合法零载荷Snapshot；现改为成功状态、非零关联ID及受检完整头匹配，不改变生产RpcAccept返回值。两份记录均要求完整已知时间线、不同ID、accept在原deadline前、D=registered+100精确交付17、迟到reply返回18及实际重新选中/继续。

完整debug样本：Snapshot id136注册8054、接受8096、D8154交付、reply8207；InjectResponse id140注册8367、接受8370、D8467交付、reply8489，均满足110 tick延后与StaleRequest。最终unknown/queries=2/2，已执行不重放1次、确认未执行后补发1次，129次接受InjectResponse恰为128个ACK加最终Idle；128行/1024 B全部流送并ACK，原后续协议/健康检查保留。

### 82.2 公平窗口的真实起点

Logs完成并不保证低优先级Sender已经获得流送机会。夹具现保留APP输出压力，等待第一条完整65 B CNC行实际进入队列后才开始原500 tick Hold；进入时仍要求<=127 B，禁止两行预缓存，Hold中至少4行真实推进、全部心跳及健康feed推进、最大8条可靠提交后诊断机会等原断言不减。

新增startup23在真实StartNoReset成功回复后暂停Sender，Logs就绪时记录CNC pending=0，再释放Sender。完整debug回执initial_pending=0/released=true，窗口开始pending=66、Hold500 tick内8行推进，progress=62、feed推进，16条ECHO及8条诊断完整，max_run=8。该确定性反例证明原前置缺少调度顺序保证，不证明旧未记录pending的原样本恰好也是0。

### 82.3 执行范围与保留失败

| 环境 | runs下目录 | 结果 |
|---|---|---|
| 定向Q debug startup22 | qemu-mpu/20261026-043002-98c892 | PASS，两类截止见证及计数守恒通过 |
| 完整Q debug | qemu-mpu/20261026-043059-1943c6 | 29组/101行PASS，121输入，包含startup0-23；不是仅补两个场景 |
| 完整Q release | qemu-mpu/20261026-043934-945353 | 29组/101行PASS，121输入，包含startup0-23 |
| 宿主Rust/提取器 | host-tests/20261026-044727-182eab | 328次/318不同Rust测试体及Python80项PASS，分列计数 |
| 调度debug contract | qemu-scheduler/20261026-044749-contract-5311fb | 13确定性+1真实SVC/SysTick/PendSV闭环PASS，contract_gaps=0 |
| 调度release contract | qemu-scheduler/20261026-044840-contract-b6c204 | 13确定性+1真实SVC/SysTick/PendSV闭环PASS，contract_gaps=0 |

报告81原debug16/21失败ELF与日志原样保留。新增最小消息后的debug16/21单次通过`040026-fde183`/`040015-22864c`不能用于抹掉旧失败。ACK观察初版`040455-701ba9`通过但只跟踪11，不足以解释前置12。新增22的`041041-cf4243`、`041553-5ebb99`和`042210-1bb2d7`均FAIL：分别遇到尚无完整时序的ACK路径未知、LOAD后的确认查询也未知，以及零载荷接受被观察器漏掉；最后一项业务虽完成但两份截止记录无效，仍判失败，不能宣称此前已经触发预定刺激。确定性23的`041051-094bc3`在原Logs条件明确记录pending=0后失败，修正窗口前置后`042220-73b558`通过。全部保留原配置、源码/ELF哈希与原始日志，不混作当前全套结果。

两profile共享121项Q输入，完整参数ID各101个且无重复。当前debug/release启动ELF SHA256分别为5CE7F555AB1FDA96BDD6C1516D5C31981EC997C0EC0E551C7E915DB34E9F3381和10C1789FF044A976823FBD3AD24D391A327FCAE9DE07EA3426598969BB8DD983。release22同样unknown/queries=2/2、applied/replays=1/1、InjectResponse129；23同样初始pending0、Hold500 tick内8行及progress62/feed推进。native沿用报告80两份，每profile132生产/构建输入及原ELF哈希复核无漂移，不计新构建；没有重做静态资源工具。

原样本精确RPC时间线/原公平pending未记录，不能通过新ELF反推。当前证据支持源码可达的失效类别、确定性重现与新候选回归，不宣称逐指令重放旧现场。Q八位优先级、逻辑tick、测试I/O和新增仪器开销仍区别于F411四位策略/实际后端/原生资源。完整资源、服务/异常全矩阵、普通APP及F411性能/水位/watchdog/长稳仍缺，只有N01关闭。下一批按手册11.12节转普通启动/实际BSP门槛，不继续扩展同类测试工具。

## 83. 普通启动门槛与独立固件身份 2026-10-26

本批先核对真实main/BSP/register/五入口，未发现需要重写已有worker的理由。按手册2.6形成八项缺口表，归装配v1第13节及`runs/mpu-boot-identity/20261026-v1/normal-gates.json`。只勾选第1项的源码/专用证据就绪条件，不关闭新的N条目，不开放普通保护APP。原优先级、MPU/等待/上下文算法、64/8/56 KiB分区、栈/guard和容量均不变，无探针/串口/烧录操作。

### 83.1 实现范围

新增32 B只读Flash身份，区分可信APP/Bench、UART probe、MPU probe、两种链接审计及保留的普通保护角色。build.rs共享纯模型生成，main只保留静态记录，构建后核对实际ELF/模式/case。烧录读取器检查结构、唯一只读ALLOC节与PT_LOAD映射、版本/标志/板型范围，先拒绝错误板型/审计镜像，再允许接触探针；文件只读共享句柄保持检查至下载字节稳定。

无身份旧ELF默认拒绝，只有AllowLegacyImage可显式警告兼容；损坏新身份/错误板型和旧链接审计标记不能被此开关绕过。身份是未认证用途描述，不是签名、MPU已运行或验收凭证。专用HIL同样在构造/打开串口前要求passed回执和实际probe身份，复制后再核对哈希；本批只做源码/AST核对，未执行HIL或声称该硬件流程通过。详见固件身份v1。

兼容矩阵发现原独立UART模式不编译kernel/task，却仍链接引用__cortexos_validate_bootstrap/__cortexos_syscall的RTOS汇编。现仅对该模式停止编译boot/PendSV，不添加假内核入口或放宽MPU组合；实际四板UART ELF均无RTOS首任务/SVC owner符号。它仍是可信独立诊断，不是受保护任务。

### 83.2 已执行与复用范围

| 检查 | 原始路径 | 结果 |
|---|---|---|
| Rust宿主/提取器 | host-tests/20261026-050930-1b11b9 | 331次/321不同Rust测试体、Python80项PASS；新增3体覆盖64 feature组合、schema和板型/角色/变体边界 |
| 正式新构建 | 本批build-matrix-final.json | 16项PASS：五板可信release APP、F411 release Bench、四板release UART probe、F411 entry-layout双profile/layout release/probe core双profile及sender release |
| 身份/烧录拒绝离线测试 | firmware-identity/20261026-053011-963cb1 | 56项命名检查PASS，其中40项结构/配置/文件租约/CLI检查及16个实际ELF；合法组合22种包含在一个正向检查内，不计22个CPU运行 |
| 编译守卫 | 本批guards.json及四份stderr | 普通mpu仍被原main拒绝；mpu+bench、mpu+UART、非F411 probe均明确拒绝，四项预期拒绝PASS，无可运行普通固件 |
| PowerShell语法 | 五个生产/测试脚本AST | 通过；不是实际下载、串口或设备验证 |
| 原Q/独立调度 | 本批reused-regressions.json | 报告82 Q双profile各121输入、调度各20输入逐项匹配，原101行/13+1证据仅复用，未重跑，不覆盖新native链接/身份/独立UART运行 |

CLI负向检查实际执行flash_board拒绝分支，子进程无探针工具PATH且上传进程启动被tripwire拦截；包含板型错误、审计/改名、无身份、legacy不能绕过损坏身份/旧审计标记。每次拒绝后检查文件可重新独占打开。正向身份/结构夹具和只读租约不等于正向烧录或实际板型检测，合成ELF不是板卡固件。

### 83.3 新native与保留失败

当前entry-layout为release `build/20261026_051706_74dc60_f411-nucleo_release_mpu-entry-layout`，SHA256 50B1EBAF327CA678EDF17C001FB17A017D52A17FCE29563F01D39F47DB168EB3；debug `051752_bd2447_f411-nucleo_debug_mpu-entry-layout`，SHA256 02989B0FC84C87F860CE3791A61ACAF119382EF073D82961FE4D30E98A5CE407。每份135输入，正式布局/20根提取通过，仍不可运行/烧录。Flash138204/394232 B，内核静态RAM27872/27996 B，较报告80仅Flash增加32 B；完整当前PSP/MSP/运行峰值和接受余量仍未签收，不直接继承旧绝对地址依据。

首份`050306_ecf1da_f411-nucleo_release_mpu-probe`编译链接成功但后处理FAIL：读取器未允许Rust实际SHF_GNU_RETAIN属性。修正为只允许ALLOC及可选RETAIN，不接受WRITE/EXEC，旧失败元数据/ELF不改。初始矩阵`build-matrix.json`在`051430_cfab0f_f407vet6-c63a_release_uart-probe`因上述缺失RTOS符号失败；修正并重新冻结后完整16项另记final，不覆盖原矩阵或拿其前半段充当新候选。

早期身份测试`050559-1a2fa3`/`050610-a21174`因夹具数组转换和条件组合错误失败，原result保留；早期通过仅为当时子范围。一次执行策略拒绝未启动套件；一次嵌套命令引号丢失只执行了空Images离线子范围`052347-790d56`，不能宣称验证16个镜像。最终正式BuildMatrix明确绑定16个已通过回执、实际路径/哈希/期望身份，`053011-963cb1`为本批签收范围。其余中间样本保留不重复累计。

本批闭合的是身份/兼容构建子范围及门槛盘点，不是W02整体、普通APP或N23/N24关闭。下一批聚焦门槛6的UART多等待者/等待边界缺项，继续完整来源/上下文收敛，再固定资源候选；不再新增同类身份工具，不把新描述表当作CPU隔离证据。完整服务/业务/资源、正常配置与F411时延/水位/watchdog/长稳仍待验收。

## 84. UART多等待者与恢复前资源复核 2026-10-26

本批限定为W01早期风险复核及W04/N11多等待者子项。不改变生产src、布局、调度/等待算法、正常五任务授权或业务容量，不开放普通APP，不操作硬件。手册11.12补入先排资源红线、每批五项输入及遇阻处理规则；早期排雷不冒充完整预算签收。

### 84.1 实际交错与判据

独立`uart-multi`使用一个协调者和四个非特权basic-frame actor，分别拥有私有域。可信启动显式安装专用UART/时钟/start-done信号授权，不向正常APP授予这些测试能力。actor通过真实信号SVC登记，再在生产UART/共用WAITS阻塞；固定SysTick控制器改变测试ring条件并调用真实UART完成门面，不写TICKS、不强选赢家或改优先级。

八轮覆盖Read/Write/WaitRx/WaitTx：优先级组先登记低优先级pid2再登记高优先级pid3，实际完成3,2；同级组刻意按反PID顺序登记5,4，实际完成5,4。消费操作每次只给一个资源，两次事件间隔5 tick；Read验证对应字节/未改尾部，Write验证完整1024 B填充和两个写者字节顺序，任务返回后改写源为EE也不改变已提交数据。

WaitRx/WaitTx是level就绪观察，不预留资源；一个字节/一个空槽允许两个等待同时成功，条件本身仍保留。后续Read/Write需重新裁决，不能承诺就绪返回后一定可消费。ABI2.3只澄清现有语义，不增加运行接口或修改N01的D/C边界。

每轮登记后发送一次空条件通知，要求帧、资源、grant及pending不变；每次资源事件后在Thread恢复前立即重复通知，同样检查，累计8次空条件和12次重复。实际TaskBlock/TaskUnblock识别登记/唯一完成，保存回复在真实解阻塞时读取；32 B基本硬件帧先经过本域栈/对齐/FP策略校验。最终核对32次started/granted、零pending/timeout/cancel/failure、RX6/TX4100/checksum368838。32包含16次start信号等待，不等于32次UART竞争。

八轮固定Wait::For(100)，事件均在截止前，未延长原uart的20-tick D-1/D/D+1或改写其统计。它不覆盖混合Read/WaitRx、不同空间需求的队头策略、票据陈旧完成、CPU tick回绕、取消、扩展帧或F411物理IRQ。UART通知无请求ID，当前条件就绪时可合法完成新等待；空条件/重复通知不能替代旧票据身份检查。

### 84.2 保留的夹具失败

`runs/qemu-mpu/20261026-060042-d47ea9`在fixture128行错误断言阻塞帧R0仍是调用selector而FAIL。生产SVC在等待登记后写入临时零回复，再经PendSV切走；零值也不是完成证据。夹具改为登记时识别selector，随后检查真实等待owner/解阻塞及结果，不修改生产分派。

`060252-a6154f`在fixture130行unwrap cached diagnostics而FAIL。该接口依赖栈采样记录，本夹具没有HealthSpec/采样预热，None不证明TCB缺失。改用实际等待表pending数和登记/解阻塞轨迹，不新增全栈扫描、采样器或伪诊断值。两个原始FAIL/ELF/日志及已记录源码哈希保留；不声称已恢复其未快照的旧源码全文。

### 84.3 执行与复用范围

| 检查 | runs下目录 | 当前结果 |
|---|---|---|
| 定向uart-multi debug | qemu-mpu/20261026-060604-a6e8cb | 八轮、8空条件/12重复和完整守恒PASS |
| 定向uart-multi release | qemu-mpu/20261026-061024-90551a | 同一八轮及守恒PASS |
| 完整MPU debug | qemu-mpu/20261026-061124-fd0be5 | 30组/102不同参数行PASS，123输入，包含原uart及startup0-23 |
| 完整MPU release | qemu-mpu/20261026-061932-768b38 | 30组/102不同参数行PASS，123输入，与debug同一完整输入集合 |
| 宿主Rust/提取器 | host-tests/20261026-061108-74d7d0 | 334次/324不同Rust测试体及Python80项PASS；新增三体只核对场景定义/顺序/字节流，不算CPU证明 |
| 原独立调度 | qemu-scheduler/20261026-044749-contract-5311fb、044840-contract-b6c204 | 两profile各20输入匹配，复用原13确定性+1真实闭环，未重跑 |
| 当前native entry-layout | build/20261026_051706_74dc60及051752_bd2447 | 两profile各135输入及原ELF匹配复用，不计新构建/运行/资源签收 |

默认矩阵现配置为30组/102次执行，新增八轮在一个独立进程内，不是额外八行。双profile均完整执行且无重复参数ID/失败；uart-multi ELF SHA256为debug F5819FD635C9F12DA3A92923B3E175B7EEDBE12C09EC7BE5A20B33537368946E、release 2EBEBD3B7B57F265C9924AE7C7BF8115798B24BC3202C06B6DAC19E82196BD32。本批证据目录为`runs/mpu-uart-multi/20261026-v1/`，包括输入快照、原始运行/失败日志和独立封存复核；不从配置行数推导未执行的其他矩阵PASS。

### 84.4 资源决策与剩余阻断

当前native仍为报告83原哈希，Flash138204/394232 B、内核静态RAM27872/27996 B；静态容量未显示越界。历史debug RX1840/2016 B、MSP8116/8192 B分别只余176/76 B，属于旧候选条件值，既不是当前完整预算，也没有运营接受依据。完整当前PSP/MSP、运行水位及接受余量继续阻断门槛3；新actor负载不用于签收资源，见资源42及本批resource-triage.json。

下一批先完成生产操作1-29适用性与C01-C20来源缺格账，区分UART level通知、旧票据和RPC ID，再补真正缺失的必需用例；混合队头行为在测试前明确既有契约。ABI没有通用取消入口，不为填表新增取消/删除API。实现收敛后固定当前资源候选，2.6全部满足才开放普通配置；完整服务/上下文/业务、持续联合负载、F411及所有最终验收仍未完成，只有N01关闭。

## 85. 逐操作适用性与正常来源缺格账 2026-10-26

本批按手册11.12复核实际StaticTask、五个具体ServiceIo、kernel门面、复制分派/固定服务与BSP/旧可信适配，建立29个生产操作+240和C01-C20的有限工作表，归`runs/mpu-service-surface/20261026-v1/operations.json`、`calls.json`及装配v1第14节。各行区分正常授权、实际调用、请求长度、载荷/等待适用性、对端裁决、已有代表H/Q和未签缺口；无载荷仍须校验非空请求，非阻塞生产者也可能裁决对端截止。缺口家族只索引既有N/K，不新增内核需求或降低完整矩阵。

### 85.1 两项实际审查结论

操作22复用QueueReceive、29复用TaskDiagnostics：命令虽实际只调用7/26，却也获准在COMMANDS/HEALTH调用22/29。TX的22授权只在OUT，不能读取LOG/RPC邮箱；29不仅返回只读信息，还更新有界采样缓存。不能从rg无调用推断无授权，也不应为此擅自收紧冻结策略。新增一个宿主测试以真实ABI映射组合独立角色预期，遍历2520种五身份分配核对这两个别名，未修改生产策略或接口。

现有Q工程默认features包含mpu-probe。普通Manifest的PROBE权限0不等于二进制未编入原型分派：240在此拒绝为Denied，非probe路径应在读取请求前UnsupportedOperation。当前H/源码/probe-feature Q不足以签这一非probe CPU分支。正常无授权的3/4/5/15/18/21应测拒绝，不为正向覆盖补权；正常无Signal对象，4/5使用既有非Signal句柄应WrongType而非强求Denied。通用服务正向样本仍另验。

### 85.2 当前原生已知边与未解范围

固定报告83两份entry-layout原ELF/各135输入，以已有提取结果记录20根中的五个protected_app入口已知可达集合，不改图、不重做分析器或将未知成本归零。release五根已知函数数为40/12/7/25/36，缺口站点8/0/0/5/16；debug为446/166/134/381/409，缺口11/0/0/5/8，顺序命令/RX/TX/健康/Sender。已知直接边未命中旧app/cnc_sender/BSP/platform/log/锁/monitor/旧kernel/scheduler前缀，已识别SVC均为svc1。

具体缺口PC/函数保留在review-final.json，含命令/Sender跳转表与core::fmt::write间接调用，不能由空命中外推完整图。RX/TX零缺口也只限当前普通入口集合，不覆盖trampoline、异常现场、任意Flash跳转、完整PSP/MSP或正常构建运行。whole_binary_reachability_verified/full_matrix_verified/normal_app_open始终false；2.6原勾选状态和仅N01关闭不变。

### 85.3 执行、复用与下一出口

| 范围 | 证据 | 结果 |
|---|---|---|
| 新宿主完整执行 | host-tests/20261026-063623-019cb5 | 335次/325不同Rust体及Python80项PASS；只新增一个别名组合测试，不把2520绑定数量算2520个CPU样本 |
| 原完整MPU Q | qemu-mpu/20261026-061124-fd0be5、061932-768b38 | 双profile各123输入匹配，复用原30组/102行，未重跑；特征仍是probe，不签非probe新分支 |
| 当前native | 报告83 release051706_74dc60/debug051752_bd2447 | 各135输入及ELF/图哈希匹配，只读取原图，无新构建/运行或资源签收 |
| 来源/适用性核对 | 本批review-final.json及两JSON表 | 29+1操作、20调用项及代表H测试确已执行/引用Q组存在；只是人工来源/适用性与已知边审查，不是自动完成全部参数组合 |

无生产src、MPU/等待/调度/授权、布局/容量、正式Q入口或硬件变更。初版review.json保留在共同证据目录；最终补充非probe适用性后另存review-final及其两工作表哈希，不覆盖旧分析。原有失败样本不改写，旧Q/原生仅按明确输入复用，不外推普通固件运行。

下一小批先实现真正关闭mpu-probe的独立Q配置，使用原正常Manifest/权限0，取得六拒绝操作、240及22/29边界的CPU证据；用有界可信观察，不依赖PROBE_RESULT，不增加Signal对象/原型权限。恶意actor只签权限边界，不冒充五真实worker运行。随后按账补完整参数/现场/等待、当前资源/持续负载和F411；普通APP守卫及最终标准不变。

## 86. 非probe正常授权CPU闭环 2026-10-26

本批交付报告85明确的W03/W04、N04-N06/N17/N20、K03-K05/K15-K16子范围。新增同一Q package的required-feature独立二进制，正式runner选择它并关闭默认特征；旧默认二进制显式选择原bin，非probe名称不成为board profile或普通APP模式。生产src、正常Manifest/权限、布局/栈/guard/容量、普通APP守卫均不变，无硬件操作。

### 86.1 实际CPU执行与观察边界

五个非特权基本帧actor使用原五域/优先级、实际TaskIds和完整正常Manifest/HealthSpec；数据为私有200 B测试状态，不是五生产worker的业务状态/循环。每角色六个正常拒绝操作3/4/5/15/18/21、240与旧NOW，另TX两项22拒绝，共42条。CLOCK上的Signal操作返回WrongType5，其他无授权返回Denied3，240返回UnsupportedOperation2，旧NOW返回原型DENIED；detail均0。非空请求传地址1，结合真实源代码确认拒绝优先级/复制顺序，不据此声称已测有权调用的全部坏地址。

观察器先验证实际PSP32 B/对齐、基本EXC_RETURN及域权限0，再调用同一生产dispatch，之后只读实际R0/R1并核对指定状态。没有软件模拟MPU、覆写回复或接受业务闭包；不读取请求地址1。拒绝前后等待/七队列占用、trace、PendSV、UART数据/占用、设备调用不变；信号令牌false、共享COPIES全零、drain调用数0，actor私有缓冲未改。它不证明整个内核逐字节相等或未观测的参数/资源组合。

正向别名为命令/健康29和命令/TX22，共四项，汇总mask15不是15次执行。命令真正阻塞于COMMANDS，RX经授权QueueSend提交5 B，生产完成先交付保存帧0/5，再选择命令恢复验证内容/未写尾部；TX从OUT取3 B并核对尾部。随后全部角色合法心跳/时钟/睡眠成功，最终共享等待1/1/0、七队列空、CFSR0、测试watchdog1 start/1 feed。完成由可信SysTick观察，不调用PROBE_RESULT；不证明正常APP、物理串口/IWDG或完整帧/资源/性能。

### 86.2 执行与配置拒绝

| 检查 | runs下路径 | 结果 |
|---|---|---|
| 定向非probe debug | qemu-mpu/20261026-070709-13d76a | 42条拒绝、四别名、阻塞恢复及守恒PASS |
| 定向非probe release | qemu-mpu/20261026-071012-02fb60 | 同一子范围PASS |
| 完整MPU debug | qemu-mpu/20261026-071248-7b17bc | 31组/103不同参数行PASS，126输入 |
| 完整MPU release | qemu-mpu/20261026-072101-db9ed7 | 31组/103不同参数行PASS，同一126输入；旧uart/startup0-23/FP/故障/IRQ保留 |
| 宿主/提取器 | host-tests/20261026-071141-29d2e6 | 337次/327不同Rust体及Python80项PASS；新增两定义测试不算CPU样本 |
| 非法特征组合 | 本批guard-final.json及stdout/stderr | 保留默认mpu-probe并启用normal-abi，构建脚本以指定原因拒绝；126输入绑定，非工具缺失或随机链接错误 |
| 原native/独立调度 | 报告83两native/各135输入及调度044749/044840各20输入 | 哈希匹配复用，未重建/重跑，非新实机或资源证明 |

normal-abi的实际Cargo参数为独立bin、--no-default-features及normal-abi特征，入口/build.rs双守卫防止默认特征继承；错误组合不会被runner拿旧ELF继续运行。完整Q的normal ELF SHA256为debug 336A50079FBEE2CA19C9F01BD8E557D993315BFE73FAB88B8FD059D2797F68A6、release BEE625438C3BA5E8BD6FC57EA6F342EF20315D25795A20C1B6F78AEC765E6851。42个检查在一个进程，不增加42个Q执行行。

初次guard.json保留命令/日志但无独立输入表，不作为最终源绑定签收；同一预期拒绝另用guard-final记录126输入。没有改写早期记录或新生产修复。原始源/ELF/配置、失败/预期拒绝与独立封存复核归`runs/mpu-normal-abi/20261026-v1/`；对报告85工作表仅记录coverage-delta，不抹掉完整矩阵false。

### 86.3 剩余出口

非probe拒绝分支CPU缺口已补，普通APP守卫和2.6勾选不变，只有N01关闭。下一小批沿同一入口对23个正常有权操作展开外层请求长度与地址错误两类，再验合法恢复；无请求操作的非零指针按InvalidArgument处理，不伪造BadAddress，detail按ABI精确核对。仅局部夹具/解析/H变更先做定向双profile与H，不声明新输入的全31组已重跑；共用配置/内核变化或候选冻结时再完整回归。

内部载荷/输出完整范围、扩展/填充帧、RPC提交截止/UART混合/旧完成/CPU回绕、当前完整来源与PSP/MSP余量、持续负载和F411仍缺。正常优先级、等待期限、业务容量及最终验收不放宽；本次基本actor结果不填补这些未知。

## 87. 有权操作外层请求校验 2026-10-26

本批按手册11.12的有界任务卡推进W03/W04、N04-N06/N17/N20的K03-K05子范围。前置复核报告83双native各135输入及ELF哈希无漂移；静态容量仍在预算内，完整PSP/MSP及接受余量仍false，旧176/76 B差额不作为当前界。只改现有normal-abi夹具、纯定义、runner该case解析及两项H测试；无生产src、正常Manifest/权限、布局/栈/guard/容量/截止或硬件变更。

### 87.1 断言与适用范围

23个正常有权操作为1/2/6-14/16/17/19/20/22-29；每操作由有正常授权的角色/句柄调用两次，不为测试增权。第一次使用期望长度+1及地址1，精确返回InvalidArgument6/detail=期望字节；第二次使用正确长度及地址1，19个非空请求返回BadAddress7/detail0，四个零请求操作1/8/23/24返回InvalidArgument6/detail0。合计46行、27/19；不测内层载荷/输出指针，也不把零长度错误写成读坏地址。

纯定义以独立H表核对真实ABI selector/长度、固定角色句柄及2520种动态身份的实际授权；正常六拒绝操作仍无正向授权。可信观察器在实际dispatch前后取得真实回复、检查指定状态，46份回复存可信静态测试RAM，不改帧或执行用户回调；actor自身缓冲保持。原等待/队列/trace/PendSV/UART/设备/副本不变量沿用，不声称全内核逐字节无变。长度先于地址的顺序另由生产源码核对，CPU结果不单独证明总线上完全无读。

原42拒绝、四个合法别名、命令真实阻塞/保存帧交付/恢复均保留。RX新增检查在原5 B消息交付之后，原20 tick等待不延长；TX坏请求前OUT有3 B队头，随后合法取出原文/尾部不变。各角色继续合法时钟/心跳/睡眠，最终1 started/1 granted/0 pending、七队列空、CFSR0、测试watchdog1/1。不声称23个操作的合法服务路径均已新增执行，也不签真实五worker或物理IWDG。

### 87.2 实际执行

| 检查 | runs下路径 | 结果 |
|---|---|---|
| 定向normal-abi debug | qemu-mpu/20261026-074747-8d87b7 | 一进程PASS，126输入；42原拒绝+46请求错误+四别名/阻塞恢复 |
| 定向normal-abi release | qemu-mpu/20261026-074806-d350e9 | 同一子范围PASS，同一126输入 |
| 宿主/提取器 | host-tests/20261026-074817-bf9ab2 | 339次/329不同Rust体及Python80项PASS，104输入；新两定义测试非CPU |
| 实际runner解析块 | mpu-abi-request/20261026-v1/parser-controls.json | AST取得正式normal-abi解析块，2正向/28篡改拒绝通过，非CPU执行 |
| native/独立调度 | 报告83双native135输入、044749/044840调度20输入 | 输入/ELF复核复用；未重建、重跑或执行硬件 |

normal-abi ELF SHA256：debug 285D410AFDC5B89CC5F113135E9FF24A03C74E0E591BD4580B1CE0B956B251C6；release 4BA455DE443B6D9392AB4FEB3D4E508138C6B10A49C45D2A7093ED64D30E63AB。每profile仍仅一次执行，88条负向检查不是88进程。解析控制覆盖缺行/重行/index/role/operation/kind/bytes/status/detail/unchanged/畸形marker/summary、零请求错误分类和期望长度detail。

完整31组/103行本批未重跑。报告86完整debug071248-7b17bc/release072101-db9ed7的旧126输入与本批夹具/解析输入不同，只保留历史范围，不作为当前全量PASS。默认矩阵仍31组/103行，没有删旧场景；局部改动先定向验证，生产共用路径变更或候选冻结再完整回归。

### 87.3 交付与剩余门槛

源码/配置/ELF及原始日志、逐行结果、资源复核与解析控制绑定归`runs/mpu-abi-request/20261026-v1/`，保留报告86旧样本不改写。只签23操作外层长度/地址两类子项；内层缓冲/最大长度/短输出、全部帧/来源/截止/旧完成、当前资源余量、正常配置/持续负载和F411仍待验收。普通APP守卫、2.6勾选及仅N01关闭不变。

下一批先沿已有账冻结队列收发内层复制的最大/最大+1、完整范围、短输出保留队头和拒绝后继续断言，再补既有入口；不为填矩阵新增服务、权限或分析工具。出现真实生产缺陷先保留失败、说明违反的不变量及复验影响，不放宽容量/截止。

## 88. 正常授权队列内层与真实帧目标 2026-10-26

本批按报告87下一卡推进W03/W04的K03-K05/K07/K09相关子项，先冻结五条实际授权路径与62错误/七正向检查，再修改原normal-abi夹具、定义及其解析。无生产src、正常Manifest/授权、arena/栈/guard、队列/业务容量或截止改动；仅TX测试镜像新增524 B私有记录。普通APP守卫保留，无硬件操作。

### 88.1 冻结的子矩阵

| 正常授权路径 | 拒绝项数 | 关键断言 |
|---|---|---|
| 命令发送OUT | 10 | 八类静态坏地址、实际基本帧、513 B拒绝/detail512；后续合法Flash512 B发送 |
| RX发送COMMANDS | 10 | 同类地址/基本帧，193 B拒绝/detail192；后续私有192 B发送 |
| 命令包接收COMMANDS | 14 | 坏输出含Flash/实际帧/104 B前缀，7 B短头需8、521超上限需520、199短队头需200 |
| TX原始接收OUT | 14 | 同类输出范围，513需512、2 B短原3 B队头、511需512 |
| TX包接收OUT | 14 | 同类输出范围，7需8、521需520、519需520 |

八类静态坏地址为null、1、内核、别域、当前guard、MMIO、当前arena最后4 B却声明8 B、0xFFFFFFFC+8溢出。所有外层请求合法，授权来自原Manifest；五路径真实编解码/长度与2520动态身份授权另由独立H预期核对。共51 BadAddress/detail0、5 InvalidArgument/最大值detail、6 BufferTooSmall/所需值detail；不是完整1-29内层矩阵或所有地址组合。

观察器验证外层请求完整可读后，按实际selector/handle/编码/指针/长度/Poll分类，再调用原生产dispatch、比较真实回复及指定状态。原42拒绝/46外层错误/四别名不删除；新增负向检查仍核对用户原字节、队列占用、等待/trace/PendSV、UART/设备调用和共享副本/信号。它不是整个内核内存相等证明。

七个正向位是两条不同内容/标签的Flash512 B OUT发送、RX私有192 B发送、命令192 B包接收、TX原始512 B及带头520 B接收、阻塞短接收错误恢复。TX在坏地址/短输出后依次取回原3 B/A5×512/5A×512，标签/内容/FIFO/尾部不变；Flash发送实际地址必须位于共享Flash。命令原5 B/20 tick成功等待先完成，再以199 B缓冲Forever等待192 B消息；到达时内核交付保存帧14/200、失败唤醒但保留队头，恢复后再次短Poll拒绝，再以200 B取回0xC0DE/原192 B。没有扩原等待、放宽原长度或把失败当成功。

最终2 started/1 granted/1 failed/0 pending，超时/取消0、队列空、CFSR0、watchdog1/1；mask127表示七项而非127次执行。新增无限等待仅为独立受控夹具场景，进程仍有原200 tick总期限，不构成生产服务截止语义变更。

### 88.2 失败发现与真实目标取证

| runs/qemu-mpu样本 | 原始结果与适用范围 |
|---|---|
| 20261026-080134-6ec6ea | 计数断言FAIL，实际队列场景未全部被观察器匹配 |
| 20261026-080211-f91a47 | 增加具体断言后FAIL：group0/ordinal8，定位实际帧地址刺激 |
| 20261026-080304-f1d6c7 | 直接地址核对FAIL：实际4294967288(0xFFFFFFF8)，期望536976224；不是预期的异常帧 |
| 20261026-080337-003ab5 / 080357-fc2e25 | 修正R13后debug/release首次通过，但还没有独立目标回执，不作最终目标证据 |
| 20261026-080514-a6b27c / 080530-d1c365 | 最终debug/release通过，八个目标地址/帧/相对关系可从原始日志核对 |

初版从旧测试沿用MRS PSP。此非特权线程读取得0，减8得到0xFFFFFFF8，BadAddress本身不能证明当前帧重叠；新增观察器严格匹配真实frame+24，因此原错误被发现而非误计PASS。最终在SVC指令处用R13形成地址，r12输出与offset输入不重叠；观察器匹配实际基本PSP和完整请求，并在可信静态存储保存八对值，收尾才打印，不在SVC中输出时序日志。

目标index8/18/29/43/57必须address=frame+24；30/44/58必须address=frame-104。runner要求八行唯一、实际frame按8 B对齐且在该角色栈/guard之外，并核对真实地址差；附加解析控制将旧0xFFFFFFF8、错误delta/错域/非对齐帧均拒绝。这只覆盖本批基本帧/无对齐填充，不能外推扩展/填充帧。

旧`src/task/probe.rs:1144/1156`两处同样在非特权调用中使用MRS PSP。本批未修改/独立重跑旧站点；其历史BadAddress回执不能作为实际帧重叠已证。明确登记这两站点的刺激有效性缺口，不把它扩大为所有旧IRQ/FP/MPU用例无效，也不把该夹具错误说成生产user_buffer缺陷。下一批优先修订和复验，不降低当前匹配判据。失败样本保留ELF、126项原输入哈希/配置和原日志；不声称三个失败时刻的修改文件全文均已原位快照。

### 88.3 当前执行及未执行

| 检查 | runs下路径 | 实际结果 |
|---|---|---|
| 最终定向debug | qemu-mpu/20261026-080514-a6b27c | 一normal-abi进程PASS，126输入；62内层/八目标及原42/46/四别名 |
| 最终定向release | qemu-mpu/20261026-080530-d1c365 | 同一126输入、同一范围PASS |
| 宿主/提取器 | host-tests/20261026-080412-2bc2e2 | 341次/331不同Rust体及Python80 PASS；104输入与最终工作区匹配 |
| 实际runner解析块 | mpu-normal-queue/20261026-v1/parser-controls.json | 2正向/38篡改拒绝PASS，含旧42/46存在性和实际帧关系；非CPU次数 |
| 原native/独立调度 | 报告83双native/044749及044840调度 | 各135/20输入及产物匹配，仅复用，不记重建/运行或新资源签收 |

最终ELF SHA256：debug 84ED2C0CED6EBF0D376B5812E322EC5D755E13F977031F1FFF2F25309499C70E；release 49AF16325098F942672F271490B8E30FFDC59B499186ED458F3BF0382DD77B22。当前全套31组/103行未重跑，报告86及报告87仍各保留旧输入/子范围，不自动继承当前全绿。静态布局/历史176/76 B风险没有新增运行余量结论。

证据与失败/中间样本归`runs/mpu-normal-queue/20261026-v1/`，对原逐操作账仅新增覆盖差异，不改旧归档。普通APP守卫、2.6勾选与仅N01关闭不变。全来源/帧/等待/旧完成、其他服务内层、当前资源/持续业务/F411均未签；无探针、串口或烧录。

## 89. 旧probe真实扩展帧目标及runner前缀修复 2026-10-26

本批按11.12下一卡修订报告88的两个旧probe刺激缺口；涉及W03/W04、K04/K06/K09子范围。仅probe-only汇编、Q六用例固定观察器和runner改变，无生产SVC/MPU/权限/等待/调度策略、域/栈/guard/容量或截止变更。所有旧失败保留，不将本批当前Q证据回填为历史旧刺激已有效。

### 89.1 原两个站点及实际帧

`queue_address_tests`中的输出200 B及输入4 B两处SVC改用R13-8。QEMU core/kernel/cross-domain/peripheral/guard/execute六个既有用例，通过固定可信before/after观察器验证实际任务/完整帧与外层请求、SECOND_QUEUE句柄/操作/编码、目标和实际回复；没有改写帧/回复或提供用户回调。输入使用唯一既有tag702；输出目标必须命中真实帧，缺项/重复最终拒绝，不能只凭BadAddress判通过。

旧owner原本有FPU授权，实际EXC_RETURN=0xFFFFFFED、硬件帧104 B。按实际xPSR对齐位计算padding，目标必须为frame+104+padding-8；当前六用例均padding0，不能外推已在这两站点运行padding4。整段输出200 B/输入4 B还必须完整属于本域，排除因地址越域而误计帧重叠。实际R0/R1=7/0、等待统计/未完成数、trace/PendSV不变；原actor继续核对队头/原缓冲并完成原用例或指定硬件故障。每profile六用例共12目标回执，在结果/故障收尾输出，不在SVC时序中打印。

这补齐当前Q旧两站点的真实扩展帧目标证据。报告88另有正常权限基本帧+24/软件前缀-104子范围；两者都不签完整来源/全部帧模式/异常嵌套或F411，也没有新增FPU授权。

### 89.2 原始失败与归因

| runs/qemu-mpu样本 | 原始结果与后续处理 |
|---|---|
| 20261026-081435-30044a | 观察器初版pendsv表达式缺括号，编译失败，无新CPU执行；修正夹具语法 |
| 20261026-081458-f6567d | 观察器误假定基本帧，实际ED而非FD；保留失败，按原FPU契约及真实硬件帧修正，不改任务权限 |
| 20261026-081604-8d7b3f / 081631-1d2ada | 修正后的定向core双profilePASS，两个真实目标；输入127，runner仍为前缀修复前版本 |
| 20261026-081651-38ea2b / 081707-0fac20 | 同阶段定向normal-abi双profilePASS；不证明后续case可继续 |
| 20261026-081737-912acf / 082009-e8a3ee | 各13个不同参数执行PASS，output已构建但路径转换前失败；整轮FAILED，未执行项不算PASS |

两个全量失败的原stderr为`/bin/bash: line 1: null: command not found`。单独wslpath原命令曾成功，但再次全量在同位置失败，说明不能归因随机WSL故障。源码定位为报告88的normal-abi解析将全局WSL `$prefix` 覆盖为`null/one/kernel/...`地址名表，下一个case遂把null当命令。现改名为queueNamesPrefix，不加忽略错误或环境重试。四项实际解析块控制同时证明新前缀保持，以及注入原冲突时即使解析PASS也会破坏前缀；原两份失败不改写。

开发控制初版另遇预期变量与被测块同名、AST边界同时匹配if表达式与语句两项检查错误，修正为独立变量/唯一语句体选择后取最终回执；不计作新增CPU或宿主Rust测试。52项最终控制包括14正向/34篡改拒绝的实际目标解析和上述四项前缀作用域控制。覆盖缺行/重行/操作/index/长度、旧FFFF FFF8、错误帧长/EXC_RETURN/填充/状态/detail、错域/对齐/delta、畸形marker及非相关case不应有probe回执。

### 89.3 当前完整回归

| 检查 | runs下路径 | 当前结果 |
|---|---|---|
| 完整MPU debug | qemu-mpu/20261026-082321-c77c90 | 31组/103不同参数执行PASS，127输入，零失败 |
| 完整MPU release | qemu-mpu/20261026-083135-2dc3a1 | 同一31组/103行/127输入PASS，零失败 |
| 宿主/提取器 | host-tests/20261026-083833-d162be | 341次/331不同Rust体及Python80 PASS，104输入；本批无新Rust测试体 |
| 实际parser/作用域控制 | mpu-probe-frame/20261026-v1下两controls.json | 48+4开发控制PASS，不计CPU执行 |
| F411 entry-layout release/debug | build/20261026_083551_dc6eb5及083642_452653完整目录 | 两构建PASS，各135输入；正常双ELF与报告83逐字节相同 |
| F411 probe core release/debug | build/20261026_083732_a5908a及083804_e01896完整目录 | 两构建PASS，各135输入；未烧录/运行 |
| 独立调度 | qemu-scheduler/20261026-044749-contract-5311fb及044840-contract-b6c204 | 各20输入/原产物复核复用；原13确定性+1真实闭环，不计新执行 |

完整Q保留normal-abi原42拒绝/46外层错误/62内层/四别名/八实际基本帧目标，真实worker及startup0-23、40域参数、FP、八故障和四IRQ原判据。六probe目标每profile12条，不新增12个进程；完整参数仍103行。完整core ELF SHA256分别31676FF28ADECC0152AF72AC3DDED2D54FD18F6DBFD1B9756E45B9E2393EF19C、C56C898F039D41471B497FFF242D29DD45787B021F591A4F03C8D2F8C05021F6；normal双ELF仍为报告88最终84ED2C0C.../49AF1632...，完整值见各result/seal。

entry-layout两ELF仍50B1EBAF327CA678EDF17C001FB17A017D52A17FCE29563F01D39F47DB168EB3/02989B0FC84C87F860CE3791A61ACAF119382EF073D82961FE4D30E98A5CE407；135源表仅probe.rs哈希不同，因此不是旧135输入完全未变。probe-only模块不编入正常镜像，重建和相同ELF为身份依据，不签当前完整资源或余量。probe core ELF为19D6C4EED68233C465291707CBCC9CE06A58F311955F946CBEB128AD52D75F28/AC7E93D358282042A7F05ED96416A3ED01509E151CC3C642F088809DC35CED42。

### 89.4 交付与剩余门槛

源码/配置/原始日志、固件/源哈希、失败/部分运行、控制和新布局/图归`runs/mpu-probe-frame/20261026-v1/`；旧失败的输入哈希与ELF/日志保留，不声称修改文件在每个失败时刻均有全文快照。正常SVC和保护策略未改，不把脚本修复当新OS服务。

普通APP守卫、2.6勾选和仅N01关闭保持。下一卡回到同一正常ELF的当前MSP生命周期/采样驻留与余量红线，复用具体合同而非扩建工具；证实预算不可容纳时优先处理具体实现。完整服务/来源/帧/竞争/压力、普通配置与持续业务、兼容候选及F411性能/故障/watchdog/长稳仍待验收，无探针/串口/烧录操作。

## 90. 正常授权构造临时栈与采样生命周期 2026-10-26

本批推进W01/N02/N03/N18/N22资源子项。先复核当前正常ELF的具体驻留关系，再对证实的大临时对象作局部调整；不以旧8116 B/76 B差额作为当前上界或接受余量。唯一生产改动为`src/protected_app_config.rs::policy`十处固定数组/身份数组改借用遍历，避免owned-array迭代临时帧。没有新API/静态scratch/闭包、grant或对象变化、额外屏蔽区、布局/栈/guard/容量/截止调整；普通APP守卫保留，无硬件操作。

### 90.1 当前生命周期与具体子链

prepare安装BASEPRI发生在注册之前，SysTick配置时未启用counter/interrupt；注册后Prepared::arm只记录时钟意图，首SVC验证hook才在原屏蔽状态启钟。当前native实际SVCall先MSR MSP、再装PSP/CONTROL，最后解BASEPRI，中间无push/C调用；不能把新的SysTick采样叠加在旧注册帧上。运行期保护/调度/采样为同Handler先后子调用，已返回子帧不相加。正常UART可抢占窗口、致命重基前/后和NMI依然是未免除的完整预算项。

复用原严格Review递推及具体Operation::kind叶表检查，不改通用分析器/原图；debug仅该确定叶表需具体合同，完整policy可达集合其他local/callee/live均已知无gap。父链逐实际直接边/caller-live核对，不把已返回初始化函数加入注册路径。前后脚本相同，来源为各自135输入及ELF/图；policy-before.rs保留旧源码，拒绝误用当前源码给旧ELF补证。

| 普通软件子项 B | release前/后 | debug前/后 |
|---|---|---|
| policy本地帧 | 568/568 | 2592/2000 |
| 完整policy根 | 652/652 | 3012/2232 |
| 仍驻留run/注册等父帧 | 2016/2016 | 2856/2856 |
| 选定run到policy子链 | 2668/2668 | 5868/5088 |
| SysTick到sampler子链 | 88/88 | 916/916 |

debug本地减少592 B，含其完整复制/错误子链后减少780 B；十条owned-array into_iter调用边变0，policy函数集合69→48，release4个普通函数及成本不变。原始模型对未知local、gap、递归、未知live、负live前后双profile共20拒绝控制通过，非CPU或新Rust测试体。完整run其他分支/完整SysTick根没有在本检查中签收，不能将780从旧全局最大值直接相减作为新MSP界。

### 90.2 新候选与回归

| 检查 | runs下路径 | 当前结果 |
|---|---|---|
| 变更前具体子链 | mpu-policy-stack/20261026-v1/before.json；报告89两native | release652/debug3012 B及父链复核通过，旧源码快照绑定 |
| 变更后具体子链 | mpu-policy-stack/20261026-v1/after.json | release652/debug2232 B及父链通过；20前后拒绝控制 |
| 新entry-layout release | build/20261026_085539_1cc844_f411-nucleo_release_mpu-entry-layout | 正式构建/链接/图PASS，135输入；Flash138204/kernel RAM27872 B |
| 新entry-layout debug | build/20261026_085443_2a0726_f411-nucleo_debug_mpu-entry-layout | 正式构建/链接/图PASS，135输入；Flash393276/kernel RAM27996 B |
| 完整MPU debug | qemu-mpu/20261026-085755-9168fa | 31组/103不同参数行PASS，127输入，零失败 |
| 完整MPU release | qemu-mpu/20261026-090650-d76622 | 同一31组/103行/127输入PASS，零失败 |
| 宿主/提取器 | host-tests/20261026-085740-c88c06 | 341次/331不同Rust体及Python80 PASS，104输入；含原正常授权/2520动态身份预期 |
| 旧解析/独立调度 | 报告89 parser52；044749/044840调度 | 原runner哈希/52控制及调度20输入复核复用；未记新执行 |

新native SHA256分别BD77F8D783C21D0DB653D893451DFA5C3DA47C02FED968DEE55AD158AED62293、1FC5AB4E3BBCE169C632FD705A56939F6B63842A7752003108418B79FA68B08E；均不再是报告89 ELF。源表唯一个生产变化为protected_app_config.rs，原64/8/56 KiB、五栈/guard及全部池/业务容量不变，静态数据布局通过，完整预算标志仍false。

normal-abi ELF为debug DB1931D0FB349E6FD5E85804C799DBA2DDAEC9025DE2D2BF88EAE784B592CC32、release 31A127EE5E66B85527214A96557F00D6A6D294617267364F58569F1FB5660715。完整Q保留原42/46/62/别名/八目标、六probe扩展帧目标、startup0-23、FP/域/故障/IRQ等原判据，授权/错误/失败无发布边界不改。没有新增Rust测试体或以增权使夹具通过。

一次after审查命令填入不存在的构建目录，工具在读取build_meta前拒绝，未写after结果；更正为实际正式构建路径后通过，没有改固件或放宽检查。前后审查数据/对应源码与原始构建/Q/H日志保留，不把该操作路径错误当作固件运行失败。

### 90.3 没有改善的观测与剩余门槛

共享真实五worker的Q startup0/6，debug仍free245字/使用痕迹7212 B，release仍free1166字/使用痕迹3528 B，与报告89范围相同。它们不是F411 BSP/完整最坏界，不证明整体峰值减少780 B；本批只改善被核定的policy子链，未把其他峰值/旧余量签收。其他原CPU竞争/进度门槛同样没有降低。

源码/新旧ELF/图/配置与证据归`runs/mpu-policy-stack/20261026-v1/`和资源44；没有改写旧归档或抹掉普通APP/硬件缺口。下一卡在本批新双ELF上继续完整普通启动其他分支、运行SVC/Handler、首启动/致命重基和支持嵌套的绑定合成，不重复已闭合policy/sampler或开发通用工具。W01及完整PSP/MSP/余量、其余服务/来源/业务/兼容与F411仍未签，只有N01关闭，2.6勾选不变。

## 91. 当前运行期Handler与条件MSP包络 2026-10-26

本批为W01/N02/N03/N18/N22的运行期资源子项，不改生产源、配置、正式runner或固件。固定报告90正常native release085539_1cc844和debug085443_2a0726，各135输入，完整ELF SHA256仍分别BD77F8D783C21D0DB653D893451DFA5C3DA47C02FED968DEE55AD158AED62293、1FC5AB4E3BBCE169C632FD705A56939F6B63842A7752003108418B79FA68B08E。

### 91.1 具体检查与支持条件

沿原Review严格递推、SVC具体CFG/表/原子和Handler检查器，重新检查六根所有可达local/live/callee、SP写入及调用/返回；不存在未解释gap/间接边后才合成。固定Handler检查器原绝对地址键改为同名/相对位置键，原六个调用数量、两个release条件调用偏移及其他断言保持；不改原检查器、旧自动图或移植旧成本。

typed前缀实际变化来自BL目标编码和只读对象地址。直接调用须绑定同一具体mangled身份，MOVW/MOVT须相同寄存器/形状、固定允许位置和只读对象大小；184 B Request索引表逐字节相同，诊断对象的字符串/长度/其他元数据一致，剩余指令不允许任意变化。新前缀通过上述核对后仍由原完整CFG检查器重新执行，不仅是比较旧成本或换哈希。

debug trace只在正常初始化、4 B BSS hook、实际init写零、实际读取同对象、零分支直接平衡返回、setter未链接、无后续可信重配置下排除唯一BLX未知边；不适用于probe/安装回调。正常四位F411拓扑需成功生产验证且之后不再改变：SVC/UART为0，SysTick/PendSV为0xf0，PRIGROUP0。九正常链/最大两层，首Thread硬件现场在PSP，嵌套Handler按108 B，重基前332 B保守预留；四致命入口和实际PendSV/SVC/NMI向量/指令重查，致命重基后独立加224 B。

### 91.2 结果与反例

| 当前普通软件成本 B | release | debug |
|---|---|---|
| SysTick | 280 | 1460 |
| USART1 / USART2，各自 | 540 | 1792 |
| 切换C根；PendSV另加MSP保存8 B | 136 | 764 |
| 普通SVC | 1412 | 5040 |
| 致命诊断C根 | 148 | 1364 |
| 含支持嵌套/预留的运行期最大包络 | 1744 | 5372 |
| 致命丢弃旧MSP后独立路径，含预留 | 372 | 1588 |

其中SysTick+UART为1260/3692 B，PendSV+UART为1124/3004 B，均没有超过SVC包络；采样88/916 B是SysTick先后调用之一，不与已返回子帧累加。具体每个阶段、完整根和路径存于runtime-final.json。

52模型负向控制均拒绝：双profile各八类未知/负成本/调用/gap/递归、六类表/前缀/帧破坏、七类拓扑破坏、两类绑定破坏，加debug六类trace前提破坏。它们不是CPU新执行、硬件MPU测试或新Rust测试体。初版common导入失败、旧前缀重定位拒绝、旧Handler绝对地址键以及误用另一profile表地址拒绝均属审查适配问题，原回执保留；最终重新执行通过。没有通过改固件、成本填零或放宽未知来修脚本。

### 91.3 证据复用与未签范围

报告90归档243输入/1548产物先复核无漂移；当前native两份135输入、Q085755/090650各127输入/31组103不同参数行、host085740的104输入及独立调度044749/044840各20输入重新核对，旧产物/固件哈希仍匹配，全部仅复用未重跑。未执行新构建、完整Q/H、多板、探针枚举/串口/烧录或F411测试。本批仅执行具体静态审查和52模型控制，原Q痕迹7212/3528 B不新增观测结论。

源/ELF/图/配置、检查器、失败/最终回执与归档校验归`runs/mpu-current-handlers/20261026-v1/`。完整启动run所有分支、真实Reset/main、首SVC/屏蔽和可抢占窗口尚未与本批合成，运行期1744/5372不是整体上界或余量签收。下批只补启动侧，不重复运行根或policy/sampler；2.6勾选、普通APP守卫和仅N01关闭保持，其余服务/来源/业务/兼容及F411门槛不变。

## 92. 当前启动与限定正常MSP生命周期 2026-10-26

本批沿W01/N02/N03/N18/N22资源卡，不改生产源/配置/固件。仍为正常审计ELF release085539_1cc844/debug085443_2a0726，各135输入；SHA256分别BD77F8D783C21D0DB653D893451DFA5C3DA47C02FED968DEE55AD158AED62293、1FC5AB4E3BBCE169C632FD705A56939F6B63842A7752003108418B79FA68B08E。审计Reset仍隔离、不可运行/烧录，不改名为普通APP。

### 92.1 启动与边界依据

复用已有具体检查器，按当前名字/相对位置适配后重查初始化表、原子25组合、调度终端和有限静态初始化目标，不复制旧成本。release67/debug1479可达函数的完整run均无未知local/live/callee、gap或递归。debug实际外层PRIMASK事务、保存恢复分支、原始禁/启中断与比较辅助函数及全部被排除子树重查；窗口只排除已证明屏蔽的调用，不改变普通根成本。当前源与报告90相同，SysTick仍在首SVC内、BASEPRI解除前启动，不加入旧注册驻留栈。

真实Reset/main两wrapper驻留16 B。旧DefaultPreInit合同首先拒绝当前强pre-init，原stderr保留；新独立合同检查实际98 B涂色汇编、全部字面量/区域/cookie和无SP写入/压栈/C调用，普通成本0、有效路径返回，不与main重叠。首SVC验证根56/428 B，基本/扩展从run计212/284及736/808 B；重新核对MSP丢弃→PSP/CONTROL→解除BASEPRI及致命重基，不把已丢弃旧帧计入之后C诊断。

### 92.2 当前合成结果

| B | release | debug |
|---|---|---|
| initialize普通根 | 500 | 4328 |
| register普通根 | 2712 | 7044 |
| 完整run普通软件 | 2760 | 7156 |
| run可抢占窗口 | 2760，未排除分支 | 5088 |
| 普通启动加父帧/预留 | 3108 | 7504 |
| 可抢占窗口加UART/硬件/父帧/预留 | 3756 | 7336 |
| 与九运行链/首次重基等16阶段合成最大值 | 3756 | 7504 |
| 对8192的静态差额，未签余量 | 4436 | 688 |

debug普通软件根未下降，当前主导阶段是关中断普通启动；旧8116不能直接减780，新整体条件包络实际相差612 B。16阶段/每条路径、当前函数成本和具体合同归startup-final.json，fresh初始化/正常静态目标/trace关闭、成功不再重配的四位F411拓扑及支持的非返回故障策略仍是前提。该结果不覆盖任意初始IRQ/可信内存或SP破坏、完整FP/调试状态矩阵、DMA或实际F411水位。

31启动模型负向控制均拒绝：双profile各14项涂色代码/文字池/成本/调用、缺失或错误独立pre-init依据、未知main父帧、错误硬件/NMI预留、错误生命周期/超预算、缺失首SVC丢弃和变化初始化函数；debug另三项掩码恢复、被排除子树提前解屏蔽及禁中断辅助函数失效。它们不是CPU执行或新Rust测试体，未增加通用分析框架。

### 92.3 复用与下一交付

报告91归档先复核367条源/快照记录（243规范化不同路径）及1722产物，无漂移；本批全部生产输入不变。报告90完整Q双profile各31组103行/127输入、host341次/331不同Rust体及Python80/104输入、相同native和旧调度各20输入/原产物复核复用，均未重跑；无新构建、硬件枚举/串口/烧录。完整静态PSP/接受余量、普通配置/服务/业务/兼容及F411仍未签，Q水位不新增结论。

源/ELF/图/配置、具体检查器、旧pre-init拒绝/最终日志及控制归`runs/mpu-current-startup/20261026-v1/`，资源46同步。下批按手册11.12回到旧完成身份的实际服务缺格，先辨别等待票据、无身份UART通知和RPC RequestId，不新增取消/删除API；固定资源阶段只复核受影响合同，不重复已核验16阶段。普通APP守卫、分区/栈/guard/容量/截止及2.6勾选不改，仅N01关闭。

## 93. 旧完成身份与UART超时后重新等待 2026-10-26

本批为W03/W04、N07/N08/N10/N11的确定性服务子项。先核对适用性，再沿现有UART入口补真实缺失交错；没有生产源、SVC操作、等待/驱动、权限、arena/栈或截止变更，不新增取消/删除接口，也不操作硬件。

### 93.1 三类身份不能混用

| 完成来源 | 实际身份/行为 | 当前CPU证据及限制 |
|---|---|---|
| core队列 | 同pid的Ticket含不可复用sequence；旧ticket不能命中新pending | 新双profile均六截止、六重复及五次新等待中的旧票据拒绝；不是UART物理IRQ重放 |
| RPC回复 | 静态启动周期唯一RequestId，按server/回复对象/客户端路由 | rpc-deadline均六阶段、三次新等待期间旧ID拒绝，客户端缓冲保持；总11 stale=六重复+三旧回复+两迟到，不是11个新等待 |
| UART通知 | 无Ticket参数；服务每次重查当前ring条件与当前pending | 新四操作先超时再立即重等；空条件通知不完成，晚到有效字节/空间可完成新等待，不应丢弃为“旧数据” |

core和RPC的既有身份用例已存在，本批重新执行相关CPU回归，不新建第二套票据/取消API。当前UART缺格是同一任务超时后立即重新登记期间的通知和资源行为，不能用旧多等待者夹具的空通知计数冒充此交错。

### 93.2 新增四UART交错

Read/Write/WaitRx/WaitTx各先以原20 tick等待到期，旧返回码分别8/15/8/8，旧值0；线程不经额外睡眠立即Forever重新等待。新登记+1的通知没有RX字节/TX空间，保存的8字基本帧、等待统计和ring不变；+3实际输入一个字节或释放64 TX字节，生产IRQ路径只完成新等待；随后重复通知不再改帧/计数或消费资源。

只读可信trace记录实际登记/交付/选择并验证基本帧范围，任务自身核对旧RX区0xCC、新区及尾部。新Read直接得到晚到字节，WaitRx后合法Poll取回；这不把level提示变成资源预留。TX全线缆逐字节匹配填充和唯一NEW!，OLD!不能迟到入队。新增2052 B、校验和184587；最终总9744 B、856734。没有容量、时间片/优先级或原20 tick变更，诊断角色/授权不外推到普通APP。

原12个D-1/D/D+1/晚恢复场景及重复通知保持；其16 started/6 granted/10 timed_out/pending0在新阶段前独立断言和输出。新阶段增加八次等待，终态24/10/14/pending0，取消/失败0。四UART_REWAIT_RESULT行不是四个新QEMU进程；新字段按唯一index、操作、旧截止/结果、新事件/交付/选择、空/重复通知和线缆数精确解析。

### 93.3 实际执行

| 检查 | runs下路径 | 结果 |
|---|---|---|
| UART debug/release | qemu-mpu/20261026-102829-0a629a、103036-d17986 | 各一CPU执行PASS，128输入；原12行及新四行保持 |
| core/RPC debug | qemu-mpu/20261026-103246-9c4d69 | 两组/两CPU执行PASS，128输入 |
| core/RPC release | qemu-mpu/20261026-103337-42e7d2 | 两组/两CPU执行PASS，128输入 |
| 宿主/提取器 | host-tests/20261026-103503-6014de | 343次/333不同Rust体及Python80 PASS，104输入；新增两案例/线缆定义体，不是CPU测试 |
| 实际runner块控制 | mpu-uart-rewait/20261026-v1/parser-controls.json | 60项PASS：两真实日志正向，58缺行/重复/错结果/时间/计数等拒绝，WSL prefix保持；不计CPU执行 |

UART ELF SHA256为debug C984DBF30136F8D14AC9079D4499121E86668899F8E6A9409CE5ACCE8987C6A1、release F0DFD3930F33137AB67067EFA8EFD110E8837DA5EA293519AEDC8D94165BA2B4，其余四ELF完整哈希见各result/seal。初次直接运行两Case脚本被PowerShell执行策略在脚本入口前拒绝，没有新run目录或固件执行；改用既有Bypass封装并保留数组后成功，记录为调用环境错误而非固件失败。

### 93.4 未签范围

本批共三组/每profile三CPU执行，非完整31组/103行。原报告90全量127输入保持历史范围，不能签新增128输入全绿；原native两份135输入/ELF、调度各20输入仅匹配复用，没有重建/重跑，报告92限定MSP3756/7504 B与未接受静态差额不变。源/配置/原日志/ELF、解析控制和复核归`runs/mpu-uart-rewait/20261026-v1/`。

核查还发现uart_fixture检查522及probe.rs ECHO两处旧非特权MRS PSP构址。原BadAddress可来自无效地址，不能当真实帧/前缀命中证明；本批新重等只核验自身实际基本帧，不回填这两站点或泛化全部旧样本失效。下一卡修两处夹具并增加真实目标观察。混合队头、CPU tick回绕、完整浮点/现场/来源/服务矩阵、持续业务/兼容和F411仍待验收；普通APP守卫、2.6勾选及仅N01关闭不变。

## 94. 剩余ProbeScalar与UART真实帧刺激 2026-10-26

本批为W03/W04、N05/N06/N18的具体帧子项。先纠正报告93中的名称误称：probe.rs检查94实际是版本化ProbeScalar240，外层请求4 B，不是旧原型ECHO4；普通配置仍拒绝240，未新增服务或授权。UART522原始请求是1 B输出，未改为64 B或缩小生产容量。

### 94.1 原失败与修复

| runs/qemu-mpu下运行 | 观察与结论 |
|---|---|
| 20261026-105250-fba4b2/core | 新观察器运行旧MRS代码，actual=0xFFFFFFF8、expected=frame+96；目标不符，整轮FAILED保留 |
| 20261026-105421-200710/uart | 首版观察器误按64 B匹配，实际1 B，末尾缺目标而FAILED；不能以原截止/重等阶段通过当整轮通过 |
| 20261026-105733-042db3/uart | 按实际1 B修正观察器后，旧地址0xFFFFFF90而非frame-8；目标不符，FAILED保留 |
| 20261026-105953-7a603d | 修正源刺激后的debug core/uart两组定向PASS，非最终全量 |

两处改用活动R13。ProbeScalar保留-8/4 B，完整请求落在真实104 B扩展帧尾；UART保留1 B，偏移从112改40，使目标frame-8完整位于实际40 B基本软件保存前缀、与32 B硬件帧不重叠。仅把寄存器改R13而沿用112会落在保守104 B预留内、实际40 B前缀外，不能作为实际基本保存区证明。内核user_buffer的保守预留规则和所有范围检查未改。

可信只读观察器核对保护域、完整本域跨度、真实EXC_RETURN/硬件长度/xPSR填充、输入外层或输出内层地址，以及拒绝7/detail0。它不改写回复；前后逐目标数据、等待统计/pending、trace、既有PendSV及UART指定统计不变。只在原六相关case及UART编入，其他case禁止出现该回执。实际新目标padding0，不把宿主32/36/104/108几何测试当作新CPU填充帧覆盖。

### 94.2 当前执行

| 检查 | runs下路径 | 结果 |
|---|---|---|
| 完整Q debug | qemu-mpu/20261026-110121-b877c8 | 31组/103不同参数执行、128输入PASS，零未解释失败 |
| 完整Q release | qemu-mpu/20261026-110948-b40702 | 同一31组/103行、128输入PASS |
| 宿主/提取器 | host-tests/20261026-111925-d6d5ff | 345次/335不同Rust体及Python80 PASS，104输入；两新增几何定义体，不是CPU执行 |
| 实际帧解析块 | mpu-remaining-frame/20261026-v1/parser-controls.json | 90控制PASS：18实际日志正向、72缺失/重复/错操作/错误帧/旧MRS地址/数据状态等拒绝，WSL prefix保持 |
| F411正常审计release/debug | build/20261026_111950_ee8a01及112143_5829ce完整目录 | 各135输入、正式链接/图PASS，两ELF与旧正常基线完全相同 |
| F411 probe core release/debug | build/20261026_112406_4a7822及112455_cc2a58完整目录 | 各135输入编译PASS，未烧录/运行 |

每profile六个相关probe过程各新增一条240目标、UART过程一条13目标，共七条LEGACY_FRAME_TARGET，不是七新增进程；旧12条队列目标保持。原正常ABI42拒绝/46外层/62内层/四别名/八基本帧目标、四UART重等、原截止/10,000信号握手、FP/域/八故障/四IRQ及startup0-23判据均保留。DebugMonitor在Q不支持的原回执仍单列F411待验，不据配置套件通过关闭完整必需环境矩阵。

当前core ELF SHA256为debug BAB71E77EFFB03550F2643754B880113871C81AFC5741FC64129161FE17524A9、release 6C412219FF327D8AB8567AC878C705CB6375F8DD6E6F63C487312ED95A9AE4CF；UART为C83A4F5C9EFAA95C5C2B98A4124D6995A8C729F59E5D12F0669FE202135CB247、B211D57684699BCA0909FCE393C9C56E82776EA072A38FCDE43FAAFD440F9C14。normal-abi当前两ELF及全部完整哈希归result/seal，不因未编入probe便假定其Q二进制哈希相同。

### 94.3 正常镜像与剩余门槛

正常entry-layout两ELF仍为BD77F8D783C21D0DB653D893451DFA5C3DA47C02FED968DEE55AD158AED62293、1FC5AB4E3BBCE169C632FD705A56939F6B63842A7752003108418B79FA68B08E。其135源只有probe.rs变化，正常features不编入该模块；与其余134输入/实际策略源相同及完整ELF同字节一起，支持复用原条件MSP3756/7504 B、未接受差额4436/688 B，不是重做资源分析或135源全部未变。当前Q startup0/6痕迹仍7212/3528 B，非F411峰值；独立调度各20输入仅复核复用未重跑。

probe release首次错误传入仅link-only可用的StackAuditPython，被正式入口在构建前拒绝；去掉错误参数后编译成功，未改模式校验，属调用错误非固件失败。所有源/配置/原失败与最终日志/ELF/控制/图哈希和失败时源快照归`runs/mpu-remaining-frame/20261026-v1/`。无硬件枚举/串口/烧录，普通APP守卫与仅N01关闭保持；完整来源/帧/服务/资源接受余量/业务/兼容/F411仍未签，下一卡转混合UART队头。

## 95. 混合UART已有队列的观察消费与队头 2026-10-26

本批先冻结`runs/mpu-uart-mixed/20261026-v1/work-card.md`再扩展原uart-multi，不修改生产服务/调度/内存策略。源码事实是pump在端口/方向内按有效优先级/票据选择，条件不足停止该方向；begin另行尝试新调用。ABI2.3明确该边界，不能把已有队列顺序外推为全局FIFO。新调用立即路径及无新设备事件的队头超时推进未在本批验证。

原八轮及其32 started/32 granted、RX6/TX4100/checksum368838仍在独立边界验证；随后同一进程运行六轮。同级2的actor按5后4登记，与PID顺序相反，100 tick、角色授权、arena/栈/guard和ring256/1024保持。只有专用actor私有写缓冲从1增至512 B，旧Write仍仅提交首字节；正常五worker及其布局不受影响。新启动信号采用轮询，不增加等待表记录。

| index / head→tail | 资源事件，间隔5 tick | 每次累计完成 | 总线上字节 |
|---|---|---|---|
| 0 Read1→WaitRx | RX1、RX1 | 1、2 | 0 |
| 1 WaitRx→Read1 | RX1 | 2 | 0 |
| 2 Write512→Write1 | TX空闲+1、+511、+1 | 0、1、2 | 1537 |
| 3 Write512→WaitTx1 | TX空闲+1、+511、+1 | 0、1、2 | 1536 |
| 4 WaitTx512→Write1 | TX空闲+1、+511 | 0、2 | 1025 |
| 5 WaitTx512→WaitTx1 | TX空闲+1、+511 | 0、2 | 1024 |

每轮注册后的空通知不完成等待；13次资源事件各紧接重复通知，线程尚未恢复时核对原始帧/资源/等待统计不变。TaskBlock先验证本域/完整基本帧，TaskUnblock记录实际回复和交付tick，ContextSwitch记录选中。未完成帧保持原字节，完成严格早于原100 tick截止，选中不早于交付。四TX轮仅有1 B空闲时，后继1 B请求/观察也不绕过既有512 B队头；WaitRx/WaitTx不消费或预约资源。

演员核对Read值和未使用尾部；每个发送字节按完整1024 B填充及原长度512/1的私有载荷顺序验证，输入缓冲在返回后重用。新增发送5122 B/checksum472270，终态RX9/TX9222/checksum841108、44 started/44 granted、pending/timeout/cancelled/failed均0。六结果与13事件行不是额外六/十三CPU执行，也不代表持续负载公平性或最坏栈。

| 执行 | 不可变样本 | 结果 |
|---|---|---|
| 定向Q debug | qemu-mpu/20261026-114812-cc3cde | 一组/一进程、128输入PASS |
| 定向Q release | qemu-mpu/20261026-114854-4ceadb | 一组/一进程、128输入PASS |
| 宿主 | host-tests/20261026-114944-ab31e3 | 347次/337不同Rust体、Python80、104输入PASS |
| 实际runner解析块 | mpu-uart-mixed/20261026-v1/parser-controls.json | 96控制，2正向/94拒绝PASS；非CPU执行 |

ELF SHA256：debug `F31049C250BE52373594FBF7EB1B3972F9E87A5B8F9BD81BB528B43406ECDDDC`，release `455C2695E7FAB5D6EEBA008CAA87BAEFC84DE1E43B83D87B6F9F20355FECDF72`。新增两宿主测试仅检查冻结场景/资源算术，不取代生产CPU运行。解析控制从当前脚本AST提取整个uart-multi块；缺失/重复/错误长度、顺序、值、时序、事件、终态及旧汇总均拒绝，WSL prefix保持。

本批未出现新固件失败。报告94原完整Q各128输入有且仅有两fixture文件及runner变化，均属于uart-multi；当前只跑定向，31组103执行不声明重新通过。正常native release111950_ee8a01/debug112143_5829ce各135输入及完整ELF按原哈希复核，未重建/重做资源；独立调度未改，未重跑。条件MSP3756/7504 B、未接受余量及原全部限制保持，不能把Q额外演员预算移入普通固件。

源快照/配置/固件哈希、原日志及复核归`runs/mpu-uart-mixed/20261026-v1/`。仅W04混合已有队列子项退出，不关闭完整服务/来源/现场/资源/业务或F411；普通APP守卫及仅N01关闭不变，无硬件枚举/串口/烧录。下一卡核对并验证新调用和队头到期推进，不重复本批六轮。

## 96. UART到期队头后继推进与新调用 2026-10-26

### 96.1 复现与生产修复

先冻结`runs/mpu-uart-progress/20261026-v1/work-card.md`。修复前debug `runs/qemu-mpu/20261026-120340-17c8b3`运行原八轮及混合六轮后，在追加Write512→Write1场景失败：头登记791、尾793，D891头已返回15，D+1仍只有一次完成，tail交付未知、pending1、TX1023；最后IRQ886。失败来自实际CPU断言，而非仅runner仍使用旧六轮格式。128份对应源、原ELF/日志保留，不回填PASS。

生产只改`protection::expire`和UART私有辅助：到期记录清理时累积对象位图，先移除本次全部到期所有者/副本，再在原临界区执行受影响UART的既有pump。位图容量编译检查，至多16对象/8任务，每项沿原有有界驱动操作，不等待硬件、不递归expire、不增加持久资源或公共API。11处expire调用都在获取对应运行态可变借用前，SIGNALS借用不会被UART重入；copy_packet不借用通道STATE。调用/借用/调度审查归expiry-review.md。原优先级、时间片、期限、授权、容量、arena/栈/guard均不变。

### 96.2 两条新增交错

原八轮独立32/32、混合六轮顺序/消费/字节检查保持，追加同级2、登记5后4、各100 tick的两轮。每轮尾原截止为头D+2。当前结果字段用completed_order而不是granted，以免把头超时误称授权。

| 追加轮 | 设备事件与新调用 | 无新IRQ后的实际结果 |
|---|---|---|
| 6 Write512→Write1 | D-5释放1 B，通知/重复通知不绕过头；之后不再通知 | D头15/0，尾0/1；TX1024 |
| 7 Write512→WaitTx1 | D-8释放1 B；新协调者Poll写0xA5成功且两旧帧/等待不变；D-3再释放1 B，之后不再通知 | D头15/0，尾0/0；TX1023，观察不预约 |

夹具在D+1、该tick生产expire之前只读观察实际保存回复/交付tick/等待/ring，要求头尾均在D交付，尾早于其原D+2。未注入D时IRQ、强选任务或改写TICKS。线缆逐字节限定新增2050 B/checksum184594，过期512 B载荷不得出现；所有混合轮终态48 started/46 granted/2 timed_out、pending/cancelled/failed0、RX9/TX11272/checksum1025702。共8空通知/16事件重复；就绪和新调用语义不外推全局公平性。

### 96.3 当前验证与资源边界

| 执行 | 样本 | 结果 |
|---|---|---|
| 修复后初步debug | qemu-mpu/20261026-120534-b8d026 | 定向一进程PASS；结果字段更名前，不是最终全量 |
| 定向release | qemu-mpu/20261026-120637-d98d7f | 当前字段格式PASS |
| 完整Q debug | qemu-mpu/20261026-120733-047ff3 | 31组/103不同参数执行、128输入PASS |
| 完整Q release | qemu-mpu/20261026-121559-e9bebb | 31组/103不同参数执行、128输入PASS |
| 宿主 | host-tests/20261026-122349-098ba3 | 348次/338不同Rust体及Python80、104输入PASS |
| 实际解析块控制 | mpu-uart-progress/20261026-v1/parser-controls.json | 158控制，2正向/156拒绝PASS；非CPU次数 |
| F411正常审计release | build/20261026_122419_e07900_f411-nucleo_release_mpu-entry-layout | 135输入构建PASS，runnable/flash_allowed均false |
| F411正常审计debug | build/20261026_122609_1dd2ec_f411-nucleo_debug_mpu-entry-layout | 同上 |

当前uart-multi ELF：debug `8AAB4159774A13B078B2EBFE3711EAFFB8CB7F84C45B9ADBB69D3A5D47BA8DA5`，release `D6F7CBC5510071BA368D3FCA2AF78DE72BD095826BD76FEAF0EB590FDDA280B4`。原core截止/10k握手、正常ABI、RPC/UART截止与重等、启动0-23、FP/域/故障/IRQ等原判据保持。解析控制一次在release UART日志生成前调用失败；等待同一运行终态后重试，未重启套件或改变解析断言。

新正常ELF/静态容量见资源48。生产新增expire→after_expire→pump进入SVC/SysTick/UART父链，旧3756/7504 B及具体成本只能作历史证据，不能以4 B掩码或Q痕迹不变继承上界。当前startup0/6痕迹debug7212/release3528 B非最坏界或F411测量；下一卡重核受影响根及嵌套，完整PSP/MSP/接受余量仍未签。独立调度20输入匹配复用，未重跑；本批未重建五板可信APP/Bench/probe，不外推它们的新候选验收。

所有源/配置/原失败及精确源快照、ELF/日志/控制/资源失效账与封存复核归`runs/mpu-uart-progress/20261026-v1/`。仅修复并退出本服务子项；真实tick回绕、其他来源/帧/参数及业务/普通保护APP/F411仍未完成，仅N01关闭。无硬件枚举/串口/烧录，不移除编译守卫。

## 97. 当前过期分支与条件MSP生命周期 2026-10-26

固定报告96正常审计双ELF/各135输入，复用已有具体表/指令/图审查，没有修改生产源、正式runner或生成新固件。原protection源pin明确拒绝新源；新合同将旧源与当前源哈希绑定，只允许expire事务和UART私有辅助插入，其余文本逐段相同。原debug只读Location因9行插入从901变910、列15不变；源文件名为22 B反斜杠路径，不含NUL。诊断及首次错误匹配的旧审查版本/原stderr保留，未放宽其他前缀、表、别名或未知成本。

### 97.1 当前普通调用成本

| 根/子链 B | release | debug | 相对报告91 |
|---|---|---|---|
| expire，含新子链 | 572 | 1784 | 当前图独立递推，不加旧值 |
| SysTick | 620 | 1888 | +340 / +428 |
| USART1、USART2各自 | 604 | 2032 | +64 / +240 |
| 切换C根 | 136 | 764 | 不变，PendSV另含8 B手工MSP |
| 普通SVC | 1468 | 5040 | +56 / 0 |
| 致命C根，重基后 | 148 | 1364 | 不变 |

release的after_expire内联入expire，原pump普通508 B；debug辅助1656 B、closure1600 B、pump1544 B，expire本地128 B。每根均包含当前过期/泵路径，未解析local/live/callee、负值、递归或gap继续拒绝，原自动图不改写。debug总SVC没有增长不表示新子链无成本，只表示其他分支仍主导该根。实际调用/PC/本地与调用时驻留、route及代码哈希见expiry-subchains.json。

### 97.2 保守生命周期合成

正常四位F411/PRIGROUP0、SVC/UART优先级0、SysTick/PendSV0xf0，原九正常链与致命重基合同按当前代码重核。初始Thread硬件帧计PSP，不重复计MSP；嵌套108 B、重基前332/后224 B预留保持。条件运行期包络1800/5372 B，SysTick被UART打断1664/4360 B；切换/致命路径未变化。

真实保留父链16 B、独立零栈涂色、首SVC丢弃和掩码窗口合同重新执行。run普通2760/7156 B、register2712/7044 B、initialize500/4328 B及debug掩码外窗口5088 B不变。16阶段最大为3820/7576 B，距8 KiB4372/616 B，均未接受为运行余量。debug普通启动仍7504 B，但保守启动加当前UART根变7576 B；不是启动软件帧增加72 B。

这里在启动阶段叠加完整UART普通根，没有利用尚无UART等待来收紧新增分支，因此是有效保守包络而非最紧界或实测同时发生。结论仍限定fresh正常Flash、成功且无后续可信重配置、trace零BSS/实际初始化/未链接setter，以及支持的致命不返回重基；不覆盖任意初始IRQ状态、回调、SP破坏、DMA、lazy FP或全部异常矩阵，不证明硬件峰值。

### 97.3 验证与复用

52原Handler+17过期增量+31启动共100模型反例拒绝通过，覆盖严格成本、拓扑、源pin、Location长度/行/列、涂色/父链/首SVC及掩码/超预算；不是100次CPU或Rust执行。原失败/诊断与最终runtime-final.json、expiry-subchains.json、startup-final.json、comparison.json及控制归`runs/mpu-expiry-resource/20261026-v1/`。

报告96完整Q双profile各31组103执行/128输入、H348次/338不同体/Python80/104输入、native各135及独立调度各20输入和原产物按哈希匹配，仅复核复用，未重跑或重建。Q startup0/6痕迹7212/3528 B保留观测范围，不签新静态界或F411。资源49记录当前条件成本；完整PSP/资源汇合、接受余量、普通APP与F411仍未完成，仅N01关闭，无硬件操作。下一卡核对当前六根PSP，不重做本批。

## 98. 当前六个正常基础PSP根 2026-10-26

固定报告96正常审计双ELF，使用既有具体入口/严格成本递推及格式化/类型化枚举审查器核对当前图，不改生产或正式runner。Idle保留所有直接调用，只在正常fresh初始化且无注册入口的合同下排除软定时器回调；RX/TX当前链直接闭合。健康十个生产点/72参数、命令25源码点/23族/53参数、Sender两生产点/四参数及五ControlOp分支重新检查实际目标、类型与接收者。优化描述字未全部解码的限制仍保留，不将源码合同写成任意程序证明。

资源50列出当前六根普通链/基本PSP/可用量。基础静态PSP release/debug依次为Idle116/376、RX452/1840、TX212/1688、健康1136/3712、命令1216/3472、Sender1624/3952 B；含40+32+4 B挂起现场，未重复计已返回的初始帧，当前普通链无FP/CONTROL写入。均未见本范围静态超限；尤其RX debug176 B、Idle136 B差额不能据此接受为运行余量。

控制结果为直接根52、健康16、命令28、Sender37项拒绝，共133项，以及Sender3项正向控制，全部通过；是宿主开发模型控制，非新增Rust/CPU执行。首次清单工具误用严格遍历遇到未知间接边而失败；改为原清单遍历后，实际接受仍用严格递推。Sender首轮适配器在inventory.prepare重读旧图，按新根查询失败；原版本/输出及部分产物保留，修正当前reader后重新求值，未搬旧成本、覆盖旧失败或修改固件。

结果/每次脚本哈希与原stdout/stderr、当前helper/源/ELF/图绑定归`runs/mpu-current-psp/20261026-v1/`。无新构建、H/Q或硬件操作；旧运行仍取各自快照范围。当前基础六根不再排队重做，条件MSP取报告97；完整资源汇合、运行峰值/余量、剩余服务/上下文矩阵、普通APP及F411仍待验收。手册2.15区分实际缺实现与缺证据，守卫及仅N01关闭保持。

## 99. 资源汇合及五任务联合负载 2026-10-26

### 99.1 范围与实现

生产源、调度/等待策略、五域/栈/guard、12对象/授权及100 tick均不改。新增joint_load_program/fixture及两个宿主计划测试；protected-startup参数24先执行原16步协议/Fake Bridge/STAT/健康，再跑10000逻辑tick联合负载。十个1000 tick窗口各停APP TX400 tick，40 tick输入槽/最多8条在途，混合128 B唯一ECHO、Sender快照RPC和193字符坏行；排空另限2000 tick。

每窗核对回复、实际Sender RpcReply尝试、RX/TX字节、五心跳与成功feed推进；最终逐条有序响应、RPC成功/过期分类、日志accepted/drop/实际输出、输入字节和等待/队列/副本闭合。只读SVC观察计数不代写回复或执行用户回调。OutcomeUnknown不计快照成功，不重放有副作用请求；观察到server StaleRequest必须与客户端未知结果核对。

首个聚合debug镜像超Flash9168/9184 B，未运行CPU。正式脚本因此保留原0-23与独立joint-load编译家族，两者仍使用原512KiB/64+8+56KiB图；24不链接无关容量actor，不删除旧测试或生产worker。初版遗漏rpc_timing的一处容量引用导致编译失败，后修复。混合模式最初错误记录24的build为原家族；原记录保留，随后按实际家族保存build/执行ELF，144805-ffc2c8按24→0验证参数、家族切回和哈希。当前配置31组/104执行/32 ELF不是本批全量通过数。

### 99.2 当前执行结果

| 执行 | 样本（runs/下） | 结论 |
|---|---|---|
| 宿主 | host-tests/20261026-141303-a2c283 | 350次/340不同Rust体及Python80，106输入通过；输入匹配复用，不因后续Q-only修订重跑 |
| 原0/16/21/23 debug | qemu-mpu/20261026-143621-f93c36 | 四次CPU通过，130输入，不是25行或31组全套 |
| 原四项及初版24 release | qemu-mpu/20261026-143944-98f531 | 五次CPU通过，130输入；24的build字段后来发现错误，不回填旧元数据 |
| 混合家族24→0 release | qemu-mpu/20261026-144805-ffc2c8 | 两次CPU通过，真实feature/build/执行ELF/hash匹配；事件模型修订前范围 |
| 当前按事件通知的24 release | qemu-mpu/20261026-150201-a306ed | 一次CPU通过，130输入，下面的完整联合回执 |
| 当前按事件通知的24 debug | qemu-mpu/20261026-145829-9852c0 | 原协议收到ERR outcome_unknown而停止，未进入联合阶段；不算联合负载通过或已复现当前饥饿 |
| 实际runner解析控制 | mpu-joint-load/20261026-v1/parser-controls-current.json | 119项：6正向/113拒绝通过，非CPU次数；旧112控制保留原runner范围 |

当前release ELF为`79226D7B1D0F851E60DBA4B1872600DAD332DA23E5D5960B46760553B54476E8`。210请求=183 ECHO+27成功快照，未知0；237诊断全部输出、无丢弃，RX70743/TX32474 B，71次真实TX阻塞、成功feed40。712个TX事件+447个RX事件=1159次通知，空闲/CNC伪通知0。实际服务器27成功/0 stale与客户端对应；队列空、COPIES全零、仅命令/TX两个有效接收等待。MSP痕迹3528 B、任务历史空闲771/420/432/750/1733字均仅为该Q样本，不是native峰值或接受裕量。

### 99.3 失败归因与未签范围

CPU失败及各130份精确源快照保持在本批failures/，原ELF/日志留原run。141924首先将合法未知回复误当成功快照要求；142232按客户端每窗成功判断失进度。后来明确改为实际服务器完成尝试的活性判据，客户端成功/未知分别计数；这不是原客户端每窗成功要求已通过，也未改变生产截止。142647首窗server_replies0；143434第三窗feed0但Sender有推进。补实际feed观察后，144430首窗server0、feed尝试1/成功1/拒绝0，未观察到硬件喂狗拒绝；不能把不同运行数据拼成一条时间线。

旧夹具在无收发事件时仍每tick通知两UART，并每tick初始化暂存。当前只在实际输入或排空字节时通知，且只在输入槽构造缓冲；不降低输入槽/背压/在途上限或放宽截止/窗口。修订后的debug145829却先在原16步协议收到OutcomeUnknown，尚未进入联合阶段。因此旧模型的窗口失败仍是风险线索，不能直接外推当前模型、生产调度饥饿或F411将复位。下一步固定该失败，确认实际操作/提交/回复/恢复时间线，通过只读快照裁决业务效果；不能盲重放、把未知算成功、延长100 tick或改优先级求绿。

资源51/resources.json核对两native各135输入及ELF/map，汇合14个实际owner25972 B和其他1900/2024 B，与内核27872/27996 B闭合；逻辑池/ring/副本不双算，当前基础PSP/条件MSP复用报告97/98，不新建候选或重求链。没有新native、独立调度、多板/Bench或硬件执行；当前完整31组未重跑。普通APP、debug联合进度、接受余量/完整矩阵及F411仍未签，仅N01关闭。所有本批输入/源码快照/原始日志/失败/固件哈希和复核归`runs/mpu-joint-load/20261026-v1/`。

## 100. 原协议未知ACK确认与联合进度收尾 2026-10-26

### 100.1 改动与契约

仅修改Q夹具、宿主定义/确认器测试和正式Q编排/判读，不改生产src、MPU/上下文、授权、优先级、内存图、容量或100 tick截止。原16步、两条精确G-code、三个ACK/状态输入、STAT/TASK、健康及静止等待检查保留。未知结果不自动算成功，也不重发副作用；同客户端后续只读请求穿过原FIFO和单Sender后，完整快照必须证明本步效果。确认器只针对固定两行基线作业，拒绝未应用/额外行或ACK/错误/截断结果；只读查询重试至多8次。不能推广为任意客户端幂等/去重或所有ACK失败阶段恢复。

参数25在九个实际副作用（10,1,3,3,4,6,11,11,11）和首个只读确认（12）RpcAccept成功后，使Sender按原调度睡眠110 tick。没有Handler忙等、TICKS写入或伪造帧返回；共享受检reader先检查实际基本帧、所属域与完整请求范围。十个独立ID分别记录提交、等待登记、接受、D、交付、选中及迟回复：接受<D、交付=D、状态17、回复至少晚110 tick且状态18。九效果实际各提交一次；unknown=confirmed=9、queries=10、query_timeouts=1、replayed=0。ACK序列逐条等结果，最后Idle独立发送。

读时序/固定刺激仅在24/25家族链接，原0-23保留总回执及旧专项观察器。24/25去除不适用的容量、Bridge、慢TX/公平性actor；这些旧场景仍在原家族执行，不删除测试/生产路径。有限oracle使用完整固定线格式与标准数字解析，避免通用字段/数组泛型聚合；没有改debug优化策略或扩大512KiB。新的聚合先遇Flash4800/11776 B等超限及一次cfg引用遗漏，后续有限整理的各失败日志均保留，不能算CPU执行。早期153401的u32/raw类型错误亦保留。可匹配时取得的132份精确源码另存，不声称所有早期编译失败均有完整快照。

### 100.2 实际执行

| 执行 | runs/样本 | 结果与范围 |
|---|---|---|
| 当前保护启动debug | qemu-mpu/20261026-155633-10533d | 26/26 PASS，132输入，含旧0-23、24联合负载及25确定性未知确认 |
| 当前release相关四组 | qemu-mpu/20261026-160100-864829 | 29/29 PASS，132输入：三组command-worker/boot-pending/boot-rollback及启动26行 |
| 当前debug共享三组 | qemu-mpu/20261026-160531-4abd80 | 3/3 PASS，132输入，不重新算作一次启动26行 |
| 逆序混合25→0 release | qemu-mpu/20261026-160840-c77300 | 2/2 PASS，实际家族/feature/ELF/hash匹配；返回原家族无错绑 |
| 宿主 | host-tests/20261026-160705-9bc3f1 | Rust355次/345不同体、Python80 PASS，108输入；五项确认器测试含有限合法流送位置、0-96 B长度及非规范/溢出拒绝 |
| 实际runner解析 | mpu-baseline-ack/20261026-v1/parser-controls.json | 218项PASS：52正向/166篡改拒绝；真实解析块，含十行缺失/重复/错误ID/操作/截止/交付/回复及查询与效果ID混用，WSL前缀保持；非CPU次数 |

参数24 debug为162请求=141 ECHO+21快照，unknown0；229坏行全部诊断输出，15次TX阻塞、32次成功feed，RX63509/TX25868 B。release为212=185+27、unknown0；239诊断，80次TX阻塞、40次feed，RX71399/TX32764 B。两者十个窗口业务/实际Sender回复、字节、五心跳及feed均推进，最终队列空/副本0/两个有效接收等待，守恒成立。速率差异属于实际Q逻辑时序，不解释为F411吞吐。

早期针对25的debug154454-020f11、24的debug154527-1f38d1已通过但源随后整理，仅保留其各自快照；最终结论取上表。最终debug联合ELF为`D8825A9AB25166AD3FB61359DED77BCA54954A304B01A4AEC272ECBB008AC92A`。相同输入普通0在debug出现一次合法未知并经查询确认，不能据此补写报告99未记录的具体操作/时间线。

### 100.3 退出与保留项

本批消除的是错误测试假设导致的前置停止和当前双profile专用联合进度缺项；未发现需要改生产服务的新缺陷。当前默认配置31组/105执行/32 ELF，本批仅受影响四组各29行和逆序两行，不标完整31组全绿。正常native各135输入及两ELF逐哈希匹配复用，没有重建、重求PSP/MSP或继承Q峰值。Q的MSP痕迹、五任务低水位及逻辑tick均不签native最坏界、接受余量、F411性能/watchdog/一小时长稳。

完整服务/异常帧/CPU回绕矩阵、正常配置/BSP来源及实际入口、接受余量、F411与最终候选仍未签。下一卡按手册2.15只收口门槛2/4/5的有限来源/实际预检/无测试旁路映射，复用有效样本且只补实际缺项；不重做已闭静态根或扩展通用工具。普通APP守卫及仅N01关闭保持，无探针/串口/烧录操作。原始日志、固件/输入/快照及复核记录归`runs/mpu-baseline-ack/20261026-v1/`，报告99旧失败不改写。

## 101. 有限正常入口来源与预检收口 2026-10-26

### 101.1 有界改动与来源复核

生产src及正常候选未改。复用报告98具体目标合同，将C01-C20、五StaticTask/ServiceIo、main/cfg、单次启动/SVC/PendSV和固定F411后端合并；entry-review.json的P01-P25逐组注明宿主、CPU、冻结配置不适用/不可达及可信兼容边界。两native各135输入和原ELF逐哈希匹配，各五正常入口存在，所列Q/probe/测试I/O符号0。没有新栈求值、通用CFI工具或任意跳转证明，完整优化描述字解码限制不变。

现有boot-rollback保留0-6，新增7日志几何、8末通道缺失、9错误对象类型、10末RPC路由、11末UART重复、12正常池多8 B、13有Health但无spec；12精确ResourceCapacity，其余InvalidResource。每次14336字arena及发布/就绪/策略/等待/claim/控制/watchdog/时钟保持，最终只提交一次并继续原五worker业务。MPU初始化前的五图像预览UnsupportedProtection与运行后的零图像预览AlreadyStarted另有真实CPU检查。原core主体/身份/通道/独立预算拒绝作为补充，不把失败后arm停机当回滚。

### 101.2 观察器开销与固定刺激修正

debug165751-f84b0c正式PASS但协调任务低水位42/256字且stack_warn=1，保留精确源/ELF/日志，不作最终接受基线。布尔断言避免大调试临时副本，运行期状态回执移到最终可信观察；170005-cda4e6/170420-34bd55保留各自整理阶段。最终协调任务独立要求原256字容量、低水位>64且不改阈值；debug66/release213字无告警。它们是测试协调者，不签native安全余量。

扩大debug170732-e7703b为29 PASS/1 FAIL，最后25断言接受时已经到原登记截止，尚未执行固定延迟；没有可补写的完整原始时间线。原刺激隐含接受在截止前，并非足够确定，不能归因生产内核或重跑碰绿。保留该轮132份精确源码及全部30行日志，报告100旧PASS不改写。

25现采用固定两方握手：提交成功后暂挂客户端，实际RpcAccept成功后暂挂Sender并放行客户端；原RpcWait登记后到登记+110才释放Sender，Handler不等待、不改TICKS/返回帧/优先级/100 tick。十次client/server hold/release独立计数；逐ID提交≤接受≤登记、D=登记+100恰交付17，实际释放=登记+110，之后回复18。九副作用各提交一次并只读确认，unknown=confirmed=9/queries10/query_timeouts1/replayed0。该握手只属Q的25，不加入正常配置；不改变原业务或推广为通用恢复。

### 101.3 当前执行与退出范围

| 执行 | runs/样本 | 结果 |
|---|---|---|
| debug相关五组 | qemu-mpu/20261026-173227-f387b2 | 30/30 PASS，132输入：core、command-worker、boot-pending、boot-rollback及启动26行 |
| release相关五组 | qemu-mpu/20261026-172802-a3be2f | 30/30 PASS，132输入，同一范围 |
| 新握手debug专项 | qemu-mpu/20261026-172532-eb1c0b | 25单行PASS，后续取上表当前组合结论，不累计为全套通过 |
| 回滚实际解析 | mpu-entry-gates/20261026-v1/parser-controls.json | 132控制PASS：2正向/130拒绝 |
| 基线实际解析 | mpu-entry-gates/20261026-v1/baseline-parser-controls.json | 270控制PASS：52正向/218拒绝，含接受晚于登记、过早回复、缺失/错误握手回执；不是CPU次数 |

本批解析共402项（54正向/348拒绝），直接执行实际runner的两个解析块，WSL前缀保持。原宿主160705-9bc3f1的355次/345不同体、Python80/108输入匹配复用，未重跑；两正常native未重建。独立调度、多板、其他Q组未新执行，31组/105行配置不能写成本批全套通过。

当前24 debug为148请求/129 ECHO/19快照、209诊断、7 TX阻塞/34feed，RX58003/TX23666 B；release211/184/27、233诊断、73阻塞/40feed，RX70101/TX32544 B。两者十窗进度及最终等待/队列/副本守恒成立；Q水位/速率不签F411性能或native最坏界。

手册2.6的1/2/4/5/7离线前置就绪，3资源接受依据、6完整服务/现场/回绕、8实际模式仍缺，普通APP守卫及仅N01关闭保持。下一卡先补真实SysTick跨回绕，再补RPC提交/接收等待；不重复有限来源/已核静态根。全部原样本/源码/固件哈希与复用依据归`runs/mpu-entry-gates/20261026-v1/`。无探针枚举、串口或烧录，F411待验收。

## 102. RPC回复等待的实际CPU回绕 2026-10-26

### 102.1 范围与观察

Q-only rpc-wrap复用原rpc-deadline两个受保护actor及可信Thread blocker，三进程各跑一个D-1/D/D+1主调用和一个新调用恢复。启动前SysTick停止时仅一次将TICKS设为4294967285，再初始化scheduler超时轮；生产clock/SVC/MPU/PendSV/调度未改。真实SysTick观察IPSR15、逐次wrapping+1、一次Max→0及最终tick/计数关系，不在运行中改TICKS，不以纯公式替代CPU。

selector通过可信GET_CMDLINE严格解码，发布后/启动前只复制到各域现有私有标量，Thread不读观察器内核RAM。原20 tick等待、各域/栈/guard/优先级/服务授权均不变。D点仍仅延后一次周期扫描，让生产RpcReply自行判到期；Handler不忙等或调用用户闭包。每次TaskUnblock明确计数且只能一次；回复/旧ID轮询/重复拒绝、输出与尾部、晚选中及最终等待资源统计均检查。

| profile | 主登记 / D | 主回复D-1/D/D+1 | 主交付 / 选中 | 恢复登记 / D / 回复 / 选中 | 实际ticks / wraps / last |
|---|---|---|---|---|---|
| debug | 4294967289 / 13 | 12 / 13 / 14 | 12或13 / 18 | 18 / 38 / 37 / 43 | 54 / 1 / 43 |
| release | 4294967286 / 10 | 9 / 10 / 11 | 9或10 / 15 | 15 / 35 / 34 / 40 | 51 / 1 / 40 |

各进程两个等待分别恰一次完成；D-1成功，D/D+1交付17/原ID且服务器回复18。恢复先发更长旧ID回复仍pending且200 B输出全CC，再接受正确短回复；重复拒绝且尾部不变。最终started4、granted4/3、timed_out0/1、failed/cancelled/pending0，stale3/4。原rpc-deadline仍单进程六阶段、12/10/2/pending0/stale11。

### 102.2 执行与失败保留

| 执行 | runs/样本 | 结果 |
|---|---|---|
| debug定向五组 | qemu-mpu/20261026-192240-9c98a3 | 7/7 PASS，132输入；rpc-wrap三行及rpc-deadline/core/fp-context/normal-abi |
| release同范围 | qemu-mpu/20261026-192434-16d02c | 7/7 PASS，132输入 |
| 宿主正式入口 | host-tests/20261026-191915-fb3ed4 | 358执行/348不同体、109输入及Python80 PASS |
| 实际runner函数控制 | mpu-rpc-wrap/20261026-v1/parser-controls.json | 258 PASS：6正向/252拒绝；非CPU次数 |

191634-2ee1c0因SYST状态读取需要可变借用而编译失败，132源快照/原错误保留，无CPU执行。191717-831a6f为早期两组debug专项，随后补唯一完成回执。191905-5ab78a/192049-823131各五组7行通过，旧runner及其132源快照保留；负控制发现旧函数接受伪造恢复ID999，因为只验递增。固定两个实际提交必须ID1/2后，取上表终轮正式结果；旧控制脚本/失败记录保留在failures/parser-v1。此为判读缺口，不是生产内核失败；本批未发现需修改生产实现的缺陷。

### 102.3 有效性与剩余项

正式默认矩阵加入新组三个进程，当前32组/108执行/33 ELF只是配置，不是全量本批PASS。其他Q组、独立调度和多板未新执行；双正常审计native各135输入及ELF匹配复用，未重建或重求资源，原布局/调用链适用范围保持。源码/ELF/配置/原始日志及解析控制归runs/mpu-rpc-wrap/20261026-v1；父seal只钉住身份，不声称本批重验全部历史工件。

本批只补RpcReply/RpcWait的实际CPU回绕三点与恢复，不覆盖其他等待回绕、RpcSubmit/RpcAccept等待矩阵、完整来源/帧或物理UART。门槛6仍未关闭，门槛3资源接受依据和8正常模式、普通APP与F411继续待验收，仅N01关闭。未枚举探针、打开串口或烧录。

## 103. RpcAccept等待模式、回绕与迟到请求 2026-10-26

### 103.1 合同与CPU观察

新增默认rpc-accept组六个独立进程，复用一次可信启动seed及真实SysTick连续观察。服务器在Sender arena优先级2，生产者在命令arena优先级0，可信Thread blocker优先级1；这些是显式诊断角色，非正常APP授权或优先级。静态创建/MPU/SVC/通道/等待/超时轮均为生产实现，代码及正常候选未改。首个阻塞accept登记在回绕前、事件在回绕后，IPSR15/逐次+1/一次Max→0/最终计数关系成立。

| selector | 实际刺激 | 结果及恢复 |
|---|---|---|
| 0 | 20 tick等待，D-1实际Thread提交 | 截止前完成，D+5后才选中仍成功；新有限accept成功 |
| 1 | D提交，故意延后一次后台扫描 | 原D交付8，提交前仍有到期待等；请求留队1，Poll消费一次且旧输出不写；新accept成功 |
| 2 | D+1提交 | 原D交付8，提交前等待已移除；请求留队1，原始零超时消费一次且旧输出不写；新accept成功 |
| 3 | Forever，登记+35才提交 | 超过有限20 tick仍不超时，deadline不可用；event+5后选中成功，再新有限accept |
| 4 | 空队列Poll | 8/0、不登记等待、输出CC；新有限accept成功 |
| 5 | 空队列API For(0)，再原始mode1/ticks0 | 两者8/0且不登记等待/不写输出；新有限accept成功 |

实际API For(0)在编码时变成mode0，原始mode1/ticks0也解码为Poll。宿主新增生产编码/解码断言，CPU观察先检查完整基本帧/请求/域范围再读原始模式；不从归一化后的Wait重建来源。RPC_ACCEPT_IMMEDIATE的unchanged指等待统计不变，空调用还检查输出不变；就绪消费允许正常写目标。场景1/2分别取得Poll/原始零的就绪路径。原始调用只使用既有SVC和授权，无新API/回调。

每进程随后都实际登记新的20 tick accept，每个阻塞accept只一次TaskUnblock。每次请求/回复包含固定3 B载荷和完整尾部哨兵；新客户端回复等待中长旧ID回复保持等待/保存帧/200 B输出，正确回复随后完成，重复回复Stale。两阶段进程4 started，主超时场景3 granted/1 timed_out，其余4/0；单阶段进程2/2/0。所有最终failed/cancelled/pending/请求队列/回复邮箱均0，实际stale分别3或1。每profile六进程共十个阻塞accept阶段，不计成十个额外CPU执行。

### 103.2 实际执行与归因

| 执行 | runs/样本 | 结果 |
|---|---|---|
| debug相关六组 | qemu-mpu/20261026-204121-e02e27 | 13/13 PASS，134输入；rpc-accept六行、rpc-wrap三行、rpc-deadline/core/fp-context/normal-abi |
| release同范围 | qemu-mpu/20261026-205425-761d73 | 13/13 PASS，134输入 |
| 宿主正式入口 | host-tests/20261026-204131-88c78b | 362执行/352不同体，111输入及Python80 PASS |
| 实际函数负控制 | mpu-rpc-accept/20261026-v1/parser-controls.json | debug六份原始输出的404控制PASS：6正向/398拒绝，非CPU次数 |

debug有限三点主D分别11/11/12，提交10/11/13，选中16/16/17；release主D均9，提交8/9/10，选中均14。Forever debug登记4294967287/事件26/选中31，release登记4294967285/事件24/选中29，均完整35 tick；后续恢复实际成功。其余逐行时间线以原始RPC_ACCEPT_RESULT为准，不把不同布局的登记时刻强行设为相同。

早期203425-c9d31f六行通过，保留原输入及134源快照，刺激较窄。补强后的203715-53ffe9为2 PASS/1 FAIL：场景2实际操作成功、各行valid=true，但观察器将归一化后的Poll误分为非零路径，汇总false；尚未运行其余场景/组。134份精确源/ELF/原始日志保留。改为检查原始编码并分别刺激包装器/原始零，不修改生产ABI。此前host203435-a65f6b/203725-044eaa保留原模型范围，取终轮host为当前依据。本批未发现生产缺陷，无需重定正常固件。

### 103.3 退出与未验收

正式默认配置为33组/114执行/34 ELF，不是本批全部通过。其他Q组、独立调度、多板本批未新执行；双正常审计native各135输入及原ELF匹配复用，未重建或重求栈。原分区/guard/五栈/容量/正常优先级/100 tick均不变。当前来源、参数、固件哈希及原始日志归runs/mpu-rpc-accept/20261026-v1，父seal只钉住身份，不称重验全部历史工件。

只退出RpcAccept等待模式/回绕/迟请求保留子项；RpcSubmit队满等待、其他等待回绕、完整参数/授权/扩展现场/压力、资源接受余量、正常APP及F411仍未验收。门槛3/6/8和N02-N25未关闭，仅N01关闭，无探针枚举、串口或烧录。下一卡沿实际缺格推进提交等待，不重复本批十个接收阶段。

## 104. RpcSubmit队满等待与夹具MSP修复 2026-10-26

### 104.1 实际队满、截止与副本

新增默认rpc-submit六个新进程，以四个受保护镜像/一个可信Thread blocker完成实际通信。请求depth2/payload16匹配正常RREQ几何，但三诊断客户端/三回复邮箱使队满可达；正常RREQ两客户端与SREQ深8/一客户端在单活动请求约束下不走此队满分支。角色优先级0/1/2/3/4、四原arena及既有栈均显式固定，不改变普通授权/配置，不通过缩减正常容量造测试。

两个填充者分别实际提交并Forever等回复，队列确有两条，再由被测客户端提交。一次可信启动seed后真实SysTick跨回绕；有限等待仍20 tick，Forever等待35 tick。服务端Thread在D-1/D/D+1消费第一条，D点延后一次后台扫描，生产RpcAccept先裁决过期再释放空间；Handler不忙等、不写TICKS/完成帧。

| 场景 | 被测结果 | 实际副作用/恢复证据 |
|---|---|---|
| D-1 | 成功ID3，D+5后才运行仍成功 | 第一条消费后队列仍2，内核副本已清；服务端接受ID3/原3 B载荷 |
| D/D+1 | 原D交付TimeoutNotSubmitted15/0 | 原ID3预留撤销、不迟入队；第一条消费后只剩1，服务端没有ID3；随后新队满提交ID6成功 |
| Forever | 登记+35释放空间后成功，无截止 | 跨回绕及超过有限区间，新有限提交继续成功 |
| Poll | 队满15/0，无等待登记 | 原ID3不复用且Stale，新有限提交ID4成功 |
| API零/原始零 | 两次队满15/0，原始mode1/ticks0另独立检查 | API零归一为Poll，ID3/4撤销，新有限提交ID5成功；填充者提供就绪Poll/API零/原始零路径 |

十个被测阻塞提交阶段各恰一次TaskUnblock；登记时复制内容/未写尾部被核对，完成前512 B副本清零。两阶段进程包含4个填充者回复等待，共6 started，主超时为5 granted/1 timed_out，其余6/0；单阶段为3/3/0。原/新请求与回复均核对ID、opcode、3 B载荷和尾部；旧/重复回复及客户端旧ID轮询拒绝。最终failed/cancelled/pending/请求队列/邮箱均0，所有复制区0；实际stale为7/4/5。复制/不迟交/可重新提交由真实SVC证明，不插队列或模拟授权。

### 104.2 失败定位与共享修复

212114-ce40f7编译失败：PolicyBuilder第二维应是既有8任务上限，而非12条授权；没有扩大内核表。随后五个CPU失败分别保留136源/ELF/日志：212216-73a92c首次选中task4拒绝初始前缀；212703-74b409缩到影像后正常/栈设置后坏；213027-9b983c进一步确认私有标量写后正常、singleton后即坏，尚未创建blocker；213353-b7616a将singleton独立成函数仍破坏MSP底字；213726-b85665静态取得修复阶段0，但策略/影像调用仍改变边界。

原ELF的singleton闭包固定push16、sub8192、sub56，局部8264 B已超过8192 MSP，未计父/被调函数。父debug rpc-wrap/rpc-accept ELF也保留相同反汇编，UART deadline同源512字模式。替换新提交、RPC deadline、RPC accept、UART deadline四处为共享OnceStack：已初始化静态数组、8字节对齐、原子一次取得，无reset或可写别名；原512字不变。新夹具另外分离策略构造与镜像提交的临时驻留，不调整MSP/arena/映射、业务容量或生产API。

五个受影响组现在必须同时有QEMU_BOOT_STACK/QEMU_RUNTIME_STACK：实际MSP范围、涂色cookie、底字保持。提交另四启动阶段验证四保护现场。终轮均通过；它们仍不是完整峰值/最坏余量证明。旧相关PASS缺少该约束，不能继承为当前满足8KiB边界的验收依据；以本轮新回归替代，原日志不改写。未据夹具失败断言正常APP发生同样损坏，也未把修复扩展到未核对的实例。具体原ELF/工具/反汇编/诊断记录在本批runs目录。

### 104.3 实际执行与有效性

| 执行 | runs/样本 | 结果 |
|---|---|---|
| debug八组 | qemu-mpu/20261026-214822-6f447d | 20/20 PASS，137输入：submit6/accept6/wrap3/deadline/uart/core/fp-context/normal-abi |
| release同范围 | qemu-mpu/20261026-215535-fe6316 | 20/20 PASS，137输入 |
| 宿主正式入口 | host-tests/20261026-214444-b59047 | 368执行/358不同体、115输入及Python80 PASS |
| 实际解析函数 | mpu-rpc-submit/20261026-v1/parser-controls.json | 1594控制PASS：40正向/1554拒绝；含缺失/伪造启动及结束边界，非CPU次数 |

214434-ee29ac为新静态存储/启动边界的20行中间PASS，终轮另强制运行结束边界。旧host212124-6812eb为新提交模型/ABI范围，当前改取包括一次取得与八线程唯一竞争的终轮H。Debug提交场景0实际主登记4294967289/D13/释放12/选中18，新等待18/D38/释放37/选中43；release对应4294967286/D10/释放9/选中15，恢复15/D35/释放34/选中40。其他逐行原时间线保持各场景自己的登记值。

当前默认34组/120执行/35 ELF仅是配置，不是本批全套PASS。其他Q组、独立调度与多板未新执行；双正常native各135输入/原ELF匹配复用，未重建/重求静态根，生产源与普通APP守卫未变。父seal仅钉身份/所用旧ELF，不宣称重验全部历史工件。精确源码/配置/原始日志/固件哈希及复用依据归runs/mpu-rpc-submit/20261026-v1。

本批退出RpcSubmit队满等待的当前模式/回绕/恢复与已识别夹具初始化问题。其他适用等待回绕、完整参数/权限/FP现场/IRQ/压力、资源接受余量、正常APP/F411仍未验收；门槛3/6/8及N02-N25未关闭，仅N01关闭。无探针枚举、串口或烧录；下一卡不重复RPC三路径或已核静态根。

## 105. UART四种有限等待的实际CPU回绕 2026-10-26

### 105.1 契约与实际执行路径

新增uart-wrap组，十二个独立QEMU进程覆盖Read/Write/WaitRx/WaitTx各D-1/D/D+1。复用原UART deadline演员、生产MPU/SVC/UART/等待及调度，保留20 tick等待、既有诊断授权/优先级和原arena/栈；不是正常APP授权或物理USART验收。每进程主阶段之后实际登记同种新的有限D-1等待，不以一种恢复代替其他种类。

可信启动在SysTick停止且scheduler初始化前只seed一次4294967280，实际SysTick核对IPSR15/每次+1/一次Max到0和最终时钟计数。主等待必须在回绕前登记、回绕后到期；没有运行中写TICKS、改返回帧或延长截止。专用包装器只绕过与本场景无关的旧UART前置刺激，原uart组仍独立完整回归。首个主等待debug登记4294967286-4294967288/D10-12，release登记4294967284/D8；具体时间以各原始RESULT为准。

| 检查 | 自动判据 |
|---|---|
| 严格截止/晚运行 | D-1交付成功，D及D+1在原D交付8（Write为15），选中不早于D+5；每等待恰一次TaskUnblock |
| 重复通知 | 同次条件改变后的再次生产uart_irq不二次交付，不改环占用；每进程两次重复检查 |
| RX读与就绪 | 超时旧输出/尾部保持CC，迟到字节仍在环内并由新的Poll取得一次；WaitRx本身不消费 |
| TX写与就绪 | 真实两次512 B填满环；过期EDGE不迟入队，新Poll写NEXT；WaitTx只报告空间不提交数据 |
| 完整wire | 每个实际发出字节核对次序。Write两阶段2056 B，主成功checksum184874，主超时184916；WaitTx2048 B/184320；RX两类无TX |
| 新等待与资源 | 同种新有限等待成功；最终两等待均完成，cancelled/failed/pending、RX/TX环及所有内核复制区为0 |
| 夹具栈边界 | 保留报告104静态一次取得及BOOT/RUNTIME两回执；非完整峰值/接受余量证明 |

每profile十二进程包含24个被测阻塞阶段、八次主超时，不计作24个额外进程。RX类各进程实际接收2 B，TX类0 B。主成功为2 started/2 granted，主超时为2/1及1 timed_out；两阶段独立输出核对，接收恢复不复用旧缓冲结果，发送恢复不借校验和掩盖字节乱序。未发现本范围生产缺陷，没有生产src改动。

### 105.2 实际样本与判读验证

| 执行 | runs/样本 | 结果 |
|---|---|---|
| debug九组 | qemu-mpu/20261026-224028-72742c | 32/32 PASS，137输入；uart-wrap12、uart、rpc-submit6、rpc-accept6、rpc-wrap3、rpc-deadline/core/fp-context/normal-abi |
| release同范围 | qemu-mpu/20261026-224334-95c312 | 32/32 PASS，137输入 |
| 宿主正式入口 | host-tests/20261026-223428-e250e3 | 371执行/361不同体，116输入及Python80 PASS |
| 实际解析函数 | mpu-uart-wrap/20261026-v1/parser-controls.json | 2278控制PASS，64正向/2214拒绝；非CPU次数 |

最初debug223419-b997f3十二行PASS保留其范围，本批无新FAIL。新宿主三项测试只证明selector/两阶段wire定义及可选seed的TickAudit，实际回绕由上述CPU样本取得；旧RPC默认seed不变且相关组重跑。解析控制从当前正式runner AST提取实际Test-UartWrapOutput/Test-FixtureStackOutput，原始双profile输出均接受，缺失/重复/篡改边界、时钟、阶段、状态、长度/校验和/资源或错误selector均拒绝。不以解析负控制替代CPU。

### 105.3 复用边界与下一步

双正常native各135输入/原ELF/map匹配复用，未重建/重求六根或MSP；审计镜像仍不可运行/烧录。其他Q组、独立调度与多板未新执行；默认35组/132执行/36 ELF只是配置，不宣称本批全量通过。父报告104 seal只钉身份，不重验其全部历史工件。完整源码/配置/参数/原始日志/固件哈希及复核归runs/mpu-uart-wrap/20261026-v1。

资源报告当前摘要及第51节已纠正滞后的debug前置状态，报告100/101的未知ACK确认和十窗进度已通过；原报告99失败保留，不新增资源余量接受声明。仅退出UART四种有限等待回绕/新等待子项；队列/信号/调度睡眠的独立回绕、其余模式/参数/权限/基本扩展现场/物理IRQ/分类压力仍需对应证据。下一卡限定队列收发实际CPU回绕，不重复RPC/UART或静态根。

门槛3资源接受、6完整服务矩阵、8正式模式及普通APP/F411/N02-N25保持未签，仅N01关闭；无探针枚举、串口或烧录。原分区/栈/guard/容量/正常授权/优先级/时间片/截止及APP编译守卫不变。

## 106. 队列四种路径的实际CPU回绕 2026-10-26

### 106.1 真实SVC交错与断言

新增queue-wrap十二个新进程：操作6 QueueSend、7 QueueReceive、22 QueueReceiveBytes、20 LogDrain各D-1/D/D+1，随后同种新有限D-1等待。两保护任务位于原Sender/Command arena，peer优先级0、可信512字blocker优先级1、被测任务优先级2；这些是显式诊断角色，不改变正常五任务授权/优先级。queue/log均depth8/payload512，实际载荷3 B，各填充tag/轮次可区分；不是最大载荷/所有参数矩阵。

发送场景由被测Thread通过八次真实Poll QueueSend填满队列，peer通过QueueReceive消费第一条；接收场景等待空对象，peer实际QueueSend或LogSubmit一条。没有直接消息池写入、缩容量或伪造完成。停止时钟阶段一次seed4294967280，之后实际SysTick/IPSR15/连续+1/一次Max到0及末值计数都核对。主登记在回绕前、D在回绕后，仍20 tick；D场景只推迟一次后台扫描，由生产peer SVC先expire再裁决。

| 路径 | D-1结果 | D/D+1结果及恢复 |
|---|---|---|
| QueueSend6 | 0/0，peer消费后队列仍8；原预先复制内容提交一次 | 原D为15/0，副本清零且不迟提交，peer后队列7；原填充逐条/按tag排空，新同种满队列等待成功 |
| QueueReceive7 | 0/3，8 B头/tag及3 B载荷，尾部不变；队列0 | 原D为8/0，旧64 B输出不写，迟消息留队1；新Poll消费一次且旧输出仍不变，新有限带头接收成功 |
| QueueReceiveBytes22 | 0/3，仅3 B载荷/无头，尾部不变 | 同样超时保留迟消息，由实际22 Poll消费，新22有限等待成功 |
| LogDrain20 | 0/3，仅日志载荷/无头 | 同样迟消息保留/实际20 Poll消费及新有限等待；最终日志sent/received/drop为2/2/0 |

所有被测等待恰一次TaskUnblock，选中不早于D+5。每轮交付后将旧Ticket交回真实WaitTable.finish，必须StaleTicket且保存帧/统计/对象/副本不变；第二次等待活动期间再重放第一票据也拒绝，新等待仍由正确peer完成。这是可信测试的身份拒绝检查，不提供任务侧取消能力，也不冒称物理IRQ重放。发送登记时核对待发3 B副本/零尾部，交付时清零；接收没有待发副本，copied/cleared表示预期零状态，实际复制输出由任务逐字节检查。

每profile十二进程有24个被测阻塞阶段、八主超时、四次D扫描延后；每进程两次完成后重复检查/一次旧票据对新等待。发送进程填充16条、合法主消息2或1条，peer共取2条，任务再取16或15条，每条tag/载荷/FIFO均核对，最后两次空Poll不登记等待且输出不变。接收进程两条消息均被消费，超时场景一次由后续Poll取得。最终两对象/等待/复制区0，started2、granted2或1、timed_out0或1，cancelled/failed0。

### 106.2 原失败与修正范围

初版release230538-bd7733为3 PASS/1 FAIL，场景3主登记4294967280等于seed、D4、peer3/交付3/选中9，恢复同样成功；所有RESULT均valid=true，但汇总拒绝。原因是夹具及runner误要求registered>seed。首tick前登记本来允许，修正为>=并在宿主覆盖setup0，不改变20 tick、回绕/截止/时钟连续性或生产实现。最终release有八个首登记等于seed的真实CPU正样本。

原139输入在修正前逐份捕获并核对，ELF/原始日志保留。debug230127-369e2f十二行、230233-5a7904十二组46行虽PASS，仍绑定同一旧输入，不充当修正后最终结果。旧host230137-5160d2的118输入中一个测试范围行在归档时按原哈希恢复精确字节，其他直接匹配；重建来源记入archive-provenance.md，不声称该文件编辑前已捕获。原失败或日志未改写，本范围未发现生产缺陷。

### 106.3 当前执行与未验收

| 执行 | runs/样本 | 结果 |
|---|---|---|
| debug十二组 | qemu-mpu/20261026-231719-bf38f9 | 46/46 PASS，139输入；queue-wrap12、uart-wrap12、uart、submit6/accept6/rpc-wrap3、deadline/core/fp-context/normal-abi/output/tx-worker |
| release同范围 | qemu-mpu/20261026-230912-b26fb7 | 46/46 PASS，139输入 |
| 当前宿主 | host-tests/20261026-230922-998501 | 374执行/364不同体，118输入及Python80 PASS；包括setup0 |
| 实际runner函数 | mpu-queue-wrap/20261026-v1/parser-controls.json | 2858控制PASS，92正向/2766拒绝；不是CPU次数 |

解析从当前AST提取Test-QueueWrapOutput/Test-FixtureStackOutput；双profile原输出、DEFER适用性、两个阶段及所有字段/唯一标记均有正反控制。BOOT/RUNTIME边界保持，不当作native完整峰值/余量。最终其他组保留各自原断言，例如tx-worker末尾合法接收等待1不强行要求所有进程pending0；新queue-wrap自身必须pending0。

正式默认36组/144执行/37 ELF只是配置，不是全量当前PASS。双正常native各135输入/ELF/map匹配复用，未重建/重求栈；其他Q、独立调度及多板未新执行，生产src/普通APP守卫不变。父报告105 seal只钉身份，不重验其全部历史工件。源码/参数/固件/配置/原始输出/失败及复用依据归runs/mpu-queue-wrap/20261026-v1。

仅退出队列四路径有限回绕/恢复子项；信号/调度睡眠回绕、其他模式/参数/权限/基本扩展现场/分类压力、资源余量及正常APP/F411仍未签。门槛3/6/8及N02-N25不关闭，仅N01关闭，无探针枚举、串口或烧录。下一卡限定信号及调度睡眠回绕，不重复RPC/UART/队列或静态根；ClockSleep走scheduler，不套WAITS的Forever或新取消API。

## 107. 信号与调度睡眠实际CPU回绕 2026-10-26

### 107.1 两条独立的完成路径

新增wait-wrap四个独立进程：三个SignalWait/Give有限D-1/D/D+1场景，以及一个ClockSleep20场景；各自再执行第二次真实同种操作。两保护actor沿用Sender/Command arena、显式诊断授权和peer0/blocker1/client2角色，blocker是原512字静态一次取得存储。信号配置才有Signal对象；正常Manifest和sleep配置没有。双方检查CONTROL非特权，真实MPU/SVC/等待表/调度代码不替换。

可信启动只在停止时钟/scheduler初始化前seed4294967280一次，随后IPSR15/每次+1/一次Max到0和最终计数均由实际SysTick观察。允许主登记等于seed但必须在回绕前，截止在回绕后，原20 tick不延长。blocker在D-1就绪，阻止被测任务运行到D+5；没有修改运行TICKS、保存返回帧或生产优先级/时间片。

| 路径 | 实际断言 |
|---|---|
| Signal D-1 | 第一Give在D-1完成旧等待，token仍false；被测任务D+5后运行仍返回0/0 |
| Signal D/D+1 | 原D交付8/0，首次迟Give留下token=true；D只推迟一次后台扫描，实际Give SVC必须先裁决过期 |
| 后续合法Give | 每轮共三次，后两次产生/合并为一个二值令牌，不再次完成旧等待；一次Poll消费、下一Poll为8/0，四次即时调用不增加等待 |
| 旧信号票据 | 每轮完成后重放一次，第二等待中再重放第一票据，真实WaitTable返回StaleTicket；帧/等待统计/令牌/副本不变，新等待随后正常完成 |
| ClockSleep | TaskSleep登记；D-1为Sleeping且超时链恰一成员/就绪链0；D仅一次TimeoutExpire；D+1为Ready且就绪链恰一成员/超时链0，D+5或之后选中仍0/0 |
| 新睡眠与资源 | 第二次真实ClockSleep成功，最终被测任务Running且两链成员0；睡眠路径WAITS started/granted/timed_out全0，不伪造共享完成或手动唤醒被测任务 |

Signal每profile六次被测阻塞阶段、两次主超时、18次实际Give、12次即时Poll；每等待恰一次TaskUnblock。不是把后续Give当成重复操作错误：它们合法改变二值令牌，但不能重复完成旧等待。sleep每profile两次TimeoutExpire，明确不是TaskUnblock；Q-only有界遍历实际超时桶及就绪链，状态位与成员计数一同核对，TimeoutExpire钩子只记录原先已验证的帧，避免借用中的任务表。最终等待/token/副本0；peer的长期停驻睡眠不冒称全系统超时轮为空。

### 107.2 当前执行与证据

| 执行 | runs/样本 | 结果 |
|---|---|---|
| debug十三组 | qemu-mpu/20261026-233623-3e666a | 50/50 PASS，141输入；wait-wrap4及queue/UART/RPC各现有组、core/FP/normal-abi/output/tx-worker |
| release同范围 | qemu-mpu/20261026-233949-273f5d | 50/50 PASS，141输入 |
| 宿主正式入口 | host-tests/20261026-233454-9a6415 | 377执行/367不同体，120输入及Python80 PASS |
| 实际runner函数 | mpu-wait-wrap/20261026-v1/parser-controls.json | 1640控制PASS，100正向/1540拒绝；非CPU次数 |

debug Sleep主登记4294967283/D7/TimeoutExpire7/选中12，第二登记12/D32/到期32/选中37；release主登记4294967280/D4/到期4/选中9，第二9/D29/到期29/选中34。首tick前登记是合法CPU正样本。Signal首Give精确在事件tick，后两Give可能跨一tick，独立要求不早于首次且不晚于选中，不强迫多个真实SVC在同一tick。原始逐行结果为准。

初版debug233444-31e0a9四行PASS保留本身范围，本批无新FAIL。三项宿主仅检查规范selector、setup0..15回绕算术及Signal/睡眠不同计数，不替代CPU。实际解析函数从当前AST提取，原双profile日志均接受，缺失/重复/篡改时钟、阶段/状态、token/give/票据、sleep pre/ready/wakes、错误selector或不适用DEFER均拒绝。各相关组BOOT/RUNTIME边界保持，不签完整峰值/余量。

### 107.3 退出与剩余范围

当前同一Q候选已重跑手册2.15表内RPC/UART/队列/Signal/ClockSleep的有限回绕组，不能再笼统记“所有CPU回绕缺失”；只关闭该有限子维度，Forever/零超时/全参数/基本扩展及填充现场仍按逐操作账另验。下一卡固定操作1-29已有精确断言/实际缺格/不适用依据，不重建调用表、重复同类回绕或开发CFI工具；覆盖表本身不等于服务验收。

默认37组/148执行/38 ELF是配置，不是本批全套PASS。双正常native各135输入/原ELF/map逐哈希匹配复用，未重建/重求六根或MSP，审计镜像仍不可运行/烧录；其他Q、独立调度及多板未新执行。父报告106 seal只钉身份，不重验全部历史工件。完整来源/参数/配置/固件/原始日志及复用依据归runs/mpu-wait-wrap/20261026-v1。

生产src、正常授权、布局/栈/guard/容量、优先级/时间片/截止和普通APP编译守卫不变。门槛3资源接受、6完整服务矩阵、8正式模式及普通APP/F411/N02-N25仍未签，仅N01关闭。无探针枚举、串口或烧录。

## 108. 正常授权固定快照输出边界 2026-10-27

### 108.1 范围与断言

本批从操作1-29/240的现有证据中选择17/25/26/29固定输出，复用非probe normal-abi及正常Manifest，不增加授权。命令/健康各六形式：UART40、health52、trace36、task64、task-list32、StackSample32。每形式先拒绝null/one/kernel/peer/guard/MMIO/跨arena末端/32位回绕/Flash输出/实际基本帧/保存前缀，再按适用形式拒绝零/短/长容量、无效kind或pid。合计144次错误：132 BadAddress、12 InvalidArgument；精确detail由实际ABI/长度核对。

24实际现场目标分别为frame+24及frame-104，由Thread的R13在SVC处构造，不用非特权MRS PSP；观察器和runner同时检查所属真实栈、整段范围、对齐与偏移。24合法恢复分别写入原200 B私有缓冲的offset0/1，按生产DTO解码，返回精确字节数或任务数6，未写前缀/尾部保持0xCC。没有新增actor缓冲、扩大arena/栈或删除guard。

拒绝前后比较既有等待/队列/trace/PendSV/UART/设备/副本状态及所有任务实际采样元数据，拒绝不能触发扫描；合法StackSample只允许pid0记录前进，其余记录保持。UART/health/trace/task/list合法输出也不改变采样记录。预热用有界用户StackSample SVC，不从可信观察器修改缓存。原42拒绝/46外层/62队列错误、八队列目标/七正向和四别名恢复继续成立，新增快照不是144个独立CPU进程。

新命令阶段在登记原20 tick消息等待前完成；原200 tick总守卫、等待及正常Manifest保持。当前是两个角色/六形式/基本帧的子矩阵，不外推其他调用者、相邻地址边界、扩展/填充现场、完整参数或任意内核字节全等。

### 108.2 实际执行与失败保留

| 执行 | runs/样本 | 结果 |
|---|---|---|
| debug九组 | qemu-mpu/20261027-004330-a22d68 | 12/12 PASS，144输入；normal-abi/health/uart/health-worker/command-worker/fp-context/irq-context四项/core/protected-startup0 |
| release同范围 | qemu-mpu/20261027-004838-190f76 | 12/12 PASS，144输入 |
| debug实际负向 | qemu-mpu/20261027-005133-1aa058 | kernel及fp-denied两项预期故障PASS，144输入 |
| release实际负向 | qemu-mpu/20261027-005242-1ecc21 | 同上两项PASS，144输入 |
| 宿主正式入口 | host-tests/20261027-004343-aaf7d3 | 380次/370不同体、122输入及Python80 PASS |
| 实际runner函数 | mpu-snapshot-buffers/20261026-v1/parser-controls.json | 4437控制PASS：2正向/4435拒绝，非CPU次数 |

两项真实负向分别读取内核RAM产生MemManage/CFSR0x82和未获FP授权产生UsageFault/NOCP0x80000；不是将受保护任务返回0当作预期故障通过。正向包含真实FP及四种IRQ现场，但不把它们当新快照输出在所有FP/填充组合下的证据。解析控制从正式脚本AST提取实际函数，两个原CPU输出接受，逐条缺失/重复、数值/布尔/role/kind篡改及空输出全部拒绝，不替代原normal-abi其他解析块的控制或CPU执行。

最初normal-abi单进程000547-5ddbcc通过，初host000557-a6ac55为379/369/Python80通过。扩大debug000932-5ae911后已有11次CPU通过，随后protected-startup聚合镜像链接失败：.data超52 B、.gnu.sgstubs超64 B；启动0没有执行，不计第12次CPU失败。修改前保留143精确Q源和121精确H源，首单进程143输入逐项与失败快照绑定。所有原始构建/CPU日志和ELF保留，不改写FAIL。

修正只将专用main原24名成功判定由目标端字符串matches改为build.rs确定的cfg；[等价回执](../../runs/mpu-snapshot-buffers/20261026-v1/classification-equivalence.json)钉旧源及新模块哈希/相同24名集合，宿主另核对全部37名中的24正/13非成功类别及异常名称。原result/各fixture verified条件仍保留，不增Flash、不删worker/selector；新debug启动0已实际链接并运行，随后负向两项双profile重新验证。该修正不是生产资源超限或生产权限修复。

### 108.3 退出与下一交付

装配v1第21节/[覆盖交叉表](../../runs/mpu-snapshot-buffers/20261026-v1/coverage.json)在原30操作账上列已有外层/队列/有限回绕和本批快照的具体子范围及剩余类，full_operation_verified/normal_app_verified全部false。下一卡只补9-12正常授权RPC内层长度/地址/ID/保存输出及合法恢复，不重复已交有限回绕或当前六根栈分析。覆盖表本身不是CPU验收，不为正常无权操作新增grant。

双正常native各135输入、ELF/map逐哈希匹配复用，未重建/重求预算；仍不可运行/烧录。当前正式默认37组/148执行/38 ELF未全套重跑，其他Q、独立调度及多板未新执行。父报告107 seal只钉身份，不声称重新复核全部父工件。来源/配置/固件/原日志、历史精确快照、解析控制、采集与独立哈希复核归runs/mpu-snapshot-buffers/20261026-v1（批次26日开始，执行与收口27日）。

生产src、正常授权/布局/栈/guard/容量/优先级/时间片/截止及普通APP守卫不变。门槛3资源接受/6完整服务/8正式模式和N02-N25仍未签，仅N01关闭；普通五任务/F411/微秒指标/运行峰值不能据此通过。未枚举探针、串口或烧录。

## 109. 正常授权RPC内层与短缓冲恢复 2026-10-27

### 109.1 适用路径与断言

复用non-probe normal-abi/正常Manifest：命令在两服务Submit/Wait，健康在RX服务Submit/Wait，Sender/RX在各自服务Accept/Reply，共十路径。新增141拒绝：100 BadAddress、31 InvalidArgument、10 BufferTooSmall，精确参数与detail；十五目标命中实际基本帧+24和输出保存前缀-104，Thread使用SVC处R13构造。输入可读Flash和非live保存前缀，不把输出禁写规则误用成输入拒绝。

非法整段地址/长度/头/零ID/等待编码不改变既有等待/队列计数/设备/trace/PendSV/复制区及私有canary；额外比较公开的真实RPC Call记录。Q-only透明facade只显式转发configure/reserve/submitted/accepted/replied/clear，执行原生产方法后立即复制记录，无unsafe、无DerefMut、无跨借用裸指针。只读方法经Deref调用原模型；不改返回值、服务策略、生产源码或授权。观察的是记录的ID/service/opcode/phase，不声称直接读取私有sequence或完整bank统计；正向ID连续1/2/3另证本批非法调用没有消耗ID。

| 正向事务 | 输入/回复 B | 短缓冲与恢复 |
|---|---|---|
| 命令→Sender，ID1/opcode40961 | Flash192/192，完整模式字节 | Accept203立即14/204；命令Wait199实际阻塞后14/200，再以204/200完整缓冲成功 |
| 健康→RX，ID2/opcode40962 | Flash16/32，完整模式字节 | RX Accept12实际阻塞后14/28；健康Wait39立即14/40，再完整恢复 |
| 命令→RX，ID3/opcode40963 | Flash16/32，完整模式字节 | RX Accept12及命令Wait39均实际阻塞，分别14/28、14/40，再完整恢复 |

四次阻塞失败均由真实TaskBlock/TaskUnblock/ContextSwitch观察：14/detail先写实际保存帧，再选中恢复；用户缓冲在失败后保持0xCC。完整重试只消费原请求/邮箱一次，核对ID/opcode/全载荷/未写尾部；每事务重复Reply及已收取后的Wait分别18/0，仅三次主动重复Reply使stale_replies=3。最终RPC Call、七队列、等待与副本空。新增四失败等待，合并原队列两等待后6 started/1 granted/5 failed，无超时/取消/pending；原队列子摘要仍2/1/1。

原200 tick守卫、20 tick别名成功等待、42拒绝/46外层/62队列/144快照及原全部目标/别名断言保留。Sender使用208 B局部PSP测试包承载204 B请求，原Actor持久记录/arena/栈/guard不变；其他角色复用200 B缓冲。三事务等是一个normal-abi进程内的断言，不是另增独立Q进程或真实业务验收。

### 109.2 当前结果与历史范围

| 执行 | runs/样本 | 结果 |
|---|---|---|
| safe facade debug七组 | qemu-mpu/20261027-012340-067304 | 10/10 PASS，147输入；normal-abi/rpc/rpc-deadline/core/fp-context/四irq-context/protected-startup0 |
| safe facade release同范围 | qemu-mpu/20261027-012620-890d5b | 10/10 PASS，147输入 |
| 宿主正式入口 | host-tests/20261027-011547-8d19e8 | 382次/372不同体、123输入及Python80 PASS |
| 实际runner函数 | mpu-normal-rpc/20261027-v1/parser-controls.json | 3813控制PASS：2正向/3811拒绝，非CPU次数 |

解析控制从当前正式脚本AST提取实际Test-NormalRpcOutput，接受双profile原输出，拒绝逐条缺失/重复、数值/布尔/角色/类型篡改及空输出。只验证新增RPC判读函数，不冒充原其他normal-abi解析块的新控制或CPU次数。

首CPU011410-5b0696在夹具期待RpcWait long-cap detail520时收到生产200，正式FAIL。原因是误用通用消息MAX_PAYLOAD512；RPC实际MAX_PAYLOAD192，Accept/Wait上限含头为204/200。修正仅定义/runner预期，H新增直接绑定生产常量，147精确Q源与123初host源在修改前保存。初host011420-de52bf也曾通过，但未检查这条生产常量关系，不能当错误预期正确的依据。

修正上限后的单debug011538-972414及双profile011712-951596/011922-f8c684各十行PASS保留其147输入/ELF/日志。归档前将初版缓存裸表地址观察器替换为上述safe forwarding，避免依赖跨Runtime借用的指针别名/来源假设；三份输入均先完整保存。旧normal-abi PASS不作为新观察器证明，当前两profile十行重新执行。H来源123逐项仍匹配，Q-only facade不是宿主输入；其他生产源未变，不为观察器复核重复H或native栈提取。

### 109.3 退出边界

当前只退出正常十路径/基本帧的内层拒绝及三事务恢复子项，不签全部模式/相邻地址/支持现场、来源/句柄类型/状态组合或完整操作矩阵。原有限回绕/通用Accept与Submit模式已有独立证据，本批未重复17个相关进程。下一卡13/14/19/20正常UART/日志内层按行为不同的适用等价类补缺，禁止机械扩成全部角色×全部帧×全部参数；共享校验可复用时注明代码/既有CPU依据，不因代码经过就签覆盖。

双正常native各135输入、原ELF/map逐哈希匹配复用，不重建/重求六根或MSP，仍不可运行/烧录。默认37组/148执行/38 ELF未全套重跑；独立调度、多板及其他Q未新执行。父报告108 seal只钉身份，不声称重验全部历史工件。完整来源/配置/固件/原始日志、历史精确快照、解析控制与独立哈希复核归runs/mpu-normal-rpc/20261027-v1。

生产src、正常授权/布局/栈/guard/容量/优先级/时间片/截止和普通APP守卫不变。门槛3资源接受/6完整服务/8正式模式、普通APP/F411和N02-N25仍未签，仅N01关闭。没有探针枚举、串口、烧录或物理输出/看门狗验收。

## 110. 正常UART与日志内层边界 2026-10-27

### 110.1 正常授权与拒绝断言

原normal-abi/正常Manifest的九路径为RX APP/Sender CNC读、TX APP/Sender CNC写、命令/RX/健康/Sender日志提交及TX raw日志取回。新增123次拒绝：94 BadAddress、21 InvalidArgument、6 Denied、2 BufferTooSmall，十二真实基本帧+24/输出前缀-104目标，由SVC处R13构造并核对所属栈/完整范围。空指针/越界/Flash输出/现场、生产64/512/192上限、无效wait编码及正常缺失的次级等待授权分开判定；不开放15/18/21。

非Poll读和Sender写对坏地址1先返回Denied，错误wait编码先返回InvalidArgument。Read容量0/65为6/64；合法空写/空日志与非法empty-one分开。Raw LogDrain0/511面对512字节头必须14/512并保留头，不误用packet头或零容量规则。

全部拒绝比较原等待/队列/设备/trace/PendSV/副本状态和私有canary，并新增实际驱动read/write次数、完整LOG ChannelStats（含sent/received/dropped/high-water）。无unsafe透明MessageBank门面把原stats结果复制到Q观察记录，数据操作仍由原生产模型执行；正常角色没有得到LogInspect21或测试回调权限。不是任意内核内存全等证明，也不签扩展/强制填充帧或实际设备IRQ。

### 110.2 正向与真实阻塞恢复

可信测试I/O在时钟启动前各注入64字节。RX/Sender真实Poll调用将各自64字节写入非对齐私有输出，头尾不变；随后空Poll返回8/0。TX APP512及Sender CNC192 Flash写和canonical空写成功，各端口两次实际read/两次write；最终可信TX pop逐字节核对512×0x5A/192×0x6B及完整计数/无剩余，不冒充物理UART或时延。

日志初始八条为512、empty、六条3字节，命令第九条与RX随后一次合法提交在满队列仅增加dropped；TX初始短/零容量保持512头，再完整取回。健康/RX/Sender各发布512和empty。共14记录/2066字节（含四empty），sent/received14、dropped2/high-water8、最终queued0；内容/长度/头尾和FIFO逐条核对，空记录只消费一次。

| 保存帧授予 | 对应drain序号 | 返回/内容 |
|---|---|---|
| 0 | 8 | health512，0/512，完整0xC7 |
| 1 | 9 | health empty，0/0，输出保持 |
| 2 | 10 | RX512，0/512，完整0xD8 |
| 3 | 12 | Sender512，0/512，完整0xE9 |
| 4 | 13 | Sender empty，0/0，输出保持 |

RX的empty在drain11之前已排队，立即消费，不伪记第六个等待。其余五次均实际TaskBlock/TaskUnblock/ContextSwitch，生产完成先写真实保存帧和用户字节，再选中返回。新增5 started/5 granted；与原队列/RPC合计11 started/6 granted/5 failed，无超时/取消/pending，最终全部队列/Call/副本空。原42/46/62/144/141、八/24/15目标及别名/RPC恢复保持，200 tick守卫与20 tick原等待不改。

### 110.3 栈故障与当前样本

首debug014753-d19b9a发生TX栈底故障：PSP0x2001D7F8、MMFAR0x2001D81C、CFSR0x92。PC无效，不能据此补猜具体指令或精确峰值。修改前150个Q/124个初H精确输入、ELF和原日志保存。固定失败ELF的实际普通prologue为TX344 B、errors464 B、Case::name384 B；后者在debug栈构造多个字符串数组。借用静态切片后name56 B，旧TX阶段336 B先返回，新24 B入口再进IO，避免旧阶段与新深链叠加。原2 KiB栈、arena、guard、容量和全部场景保留。

前后实际指令归before-stack.txt/after-stack.txt；不从局部差值推算完整PSP/MSP或接受余量。首修正单debug015140-e7c039已通过，随后以同一当前源码执行下表；初host014803-677c47虽通过但不证明ARM栈足够，其原124源仍保留。

| 当前执行 | runs/样本 | 结果 |
|---|---|---|
| debug九组 | qemu-mpu/20261027-015335-ad7c57 | 12/12 PASS，150输入；normal-abi/uart/output/tx-worker/rpc/core/FP/四IRQ/protected-startup0 |
| release同范围 | qemu-mpu/20261027-015637-199baa | 12/12 PASS，150输入 |
| 宿主正式入口 | host-tests/20261027-015150-8fad5e | 384执行/374不同体、124输入及Python80 PASS |
| 实际runner函数 | mpu-normal-io/20261027-v1/parser-controls.json | 3043控制PASS，2正向/3041拒绝，非CPU次数 |

解析控制从当前AST提取真实Test-NormalIoOutput：双profile原输出接受，逐条缺失/重复、数值/布尔/role/kind篡改及空输出拒绝。只验证新增IO判读，不冒充其他解析块的新控制或新的CPU进程。

### 110.4 退出与剩余

装配v1第21节13/14/19/20行更新有限子范围；下一卡审查1/2/8/16/23/24/27/28实际标量/不可用条件及共用机制复用依据，只补真实适用缺格，不机械展开每操作×所有角色×所有现场。既有内层/有限回绕/六个栈根不重复；仅代码经过不能作为覆盖。当前不关闭完整服务门槛6或任何N条目。

双正常native各135输入/原ELF/map逐哈希匹配复用，未重建/重求栈，审计镜像仍不可运行/烧录。默认37组/148执行/38 ELF未全套重跑；独立调度、多板及其他Q未新执行。父报告109 seal仅钉身份，不声称重验全部父工件；源码/配置/固件/原始日志、失败快照、指令与独立哈希复核归runs/mpu-normal-io/20261027-v1。

生产src、正常授权/布局/栈/guard/容量/优先级/时间片/截止和普通APP守卫不变。门槛3资源接受/6完整服务/8正式模式、普通APP/F411、性能/长稳和N02-N25仍未签，仅N01关闭。未枚举探针、串口或烧录。

## 111. 正常八操作标量边界与有限复用 2026-10-27

### 111.1 刺激及实际观察

正常Manifest下固定1/2/8/16/23/24/27/28八操作，新增48拒绝：16 InvalidHandle、16 WrongType、10 InvalidArgument、6 Denied。每操作以非规范前缀、越界slot、错误kind-tag和真实错类对象四种句柄配地址1，证明先授权后解引用；另验Inspect OUT/WaitTx CNC同类方向错误、四非manager喂狗拒绝。标量拒绝为Sleep超半范围、WaitTx空间0/513及模式/期限、LED3/MAX、PWM101/MAX；观察精确status/detail及原等待/队列/设备/PendSV/复制区和全部实际心跳登记/阈值/时间戳不变。

14合法恢复覆盖Now实际tick、空COMMANDS计数、自心跳、LED0/1/2、PWM0/100/0、TX空间1/512的就绪Poll/Forever/For1及睡眠后推进的自心跳。控制最终LED off/PWM0、调用3/3；fake watchdog start/feed1/1。读取的是实际测试后端状态，不是GPIO/PWM波形或IWDG复位验证。

ClockSleep0放在原命令队列/RPC/IO之后，保留原20 tick别名等待。真实TaskSleep登记D、TimeoutExpire在D、选中后返回，再更新仅current心跳。最终以i32MAX ms进入Sleeping，核对正确deadline及in_timeout_queue=true；只证明最大合法时长接受/登记，未等待其完成。Sleeping的has_timeout=false是既有S7契约，WAITS合计仍11 started/6 granted/5 failed且无pending/timeout/cancel；最大睡眠的超时轮成员是有意停驻，不是服务等待泄漏。

### 111.2 失败保留与当前执行

初debug022610-8885ba因夹具期待Sleeping的has_timeout=true而失败；实际元组为(Sleeping,181,false,true)。原152精确输入/ELF/日志已保存，生产实现和生命周期基线已有一致语义，未修改TCB或睡眠期限。首修正单debug022949-168d47通过后保存其152源，再把观察器重复全表搜索改为时钟前仅预建每角色next-case游标；没有提前运行SVC、预热生产缓存或删用例。

| 当前执行 | runs/样本 | 结果 |
|---|---|---|
| debug八组 | qemu-mpu/20261027-023348-fbccc7 | 11/11 PASS，152输入；normal-abi/health/health-worker/uart/core/FP/四IRQ/protected-startup0 |
| release同范围 | qemu-mpu/20261027-023844-4a8a39 | 11/11 PASS，152输入 |
| 宿主正式入口 | host-tests/20261027-022620-715c4e | 386执行/376不同体、126输入及Python80 PASS |
| 实际runner函数 | mpu-normal-scalar/20261027-v1/parser-controls.json | 1519控制PASS，2正向/1517拒绝，非CPU次数 |

H126输入在后续Q-only修正后仍逐哈希匹配；不因观察器变化虚构H重跑。解析控制提取当前AST的Test-NormalScalarOutput，双profile原输出接受，每条缺失/重复、数值/布尔/role/kind变异及空输出拒绝。final debug零睡眠登记179/D180/返回180、最大登记180/deadline2147483827，自心跳从16推进到180。首修正单debug为167/D168，两者不能当性能改善对照；原200 tick上限不变，不签测量余量或WCET。

health与health-worker组本批重跑：实际1001 tick stale后抑制feed、其他成员重新确认后恢复及worker负载抑制。正常启动要求控制/UART/watchdog绑定就绪，保护ABI无reset/unbind；固定F411控制后端的布尔结果也不是物理输出确认。有限复用裁决区分启动不可用与通用运行期异常，不宣称已覆盖所有后端失败。

### 111.3 退出范围

review.json按八操作列明无内层载荷、共用来源/授权/请求校验和既有有限回绕的精确适用性。原42/46/62/144/141/123及全部目标/别名/RPC/IO断言保留；200 tick守卫、20 tick原等待、正常授权/布局/arena/栈/guard/容量/优先级/截止及生产src不变。

K04.3仍明确未满足：输出7/10/12/13/17/20/21/22/25/26/29的紧邻现场合法地址及支持的扩展/填充场景，25/26含多形式，21正常拒绝但通用有权诊断义务保留。基本帧+24/-104拒绝不替代合法相邻或扩展输出；默认五域无FPU也不消除通用支持义务。下一卡只补这些有限缺格，不重复内层/有限回绕/六根，不创建通用审计框架或新取消API。

源码/固件/配置/原日志及失败快照归runs/mpu-normal-scalar/20261027-v1。双正常native各135输入/ELF/map匹配复用，未重建/重求栈，link-only不可运行/烧录。默认37组/148执行/38 ELF未全跑，其他Q/独立调度/多板及硬件未新执行；门槛3资源接受/6完整服务/8正式模式、普通APP/F411/性能/长稳和N02-N25未签，仅N01关闭。

## 112. 固定快照四现场与真实相邻输出 2026-10-27

### 112.1 有限场景与判据

新增独立snapshot-context非probe二进制，四个规范selector分别选择基本对齐、基本填充、扩展对齐、扩展填充；硬件帧实际为32/104 B、xPSR填充0/4 B，EXC_RETURN实际为FD/ED。一个显式诊断任务复用F411命令域原8 KiB arena/4 KiB栈，仅浮点两场景设置Domain::FPU，Health成员/manager、UART和Clock静态授权走生产create_boot_system_with_health。不改正常Manifest、worker、五域FPU=false或生产权限策略。

六形式为UartStats40、HealthRead52/trace36、TaskDiagnostics64/list32和StackSample32。设F为实际硬件帧起点、H为硬件长度、P为填充、L为输出长度，每形式执行以下四条真实SVC：

| edge | 实际地址 | 判据 |
|---|---|---|
| 0 | F-104-L | 输出结束于未来保存区起点，成功 |
| 1 | F-103-L | 仅一字节进入未来保存区，7/0 BadAddress |
| 2 | F+H+P | 输出紧接硬件帧/填充末端，成功 |
| 3 | F+H+P-1 | 仅一字节进入硬件帧或填充，7/0 BadAddress |

汇编叶函数在原PSP栈内保留96 B临时区，再按selector增加4 B对齐刺激；同一段汇编用R13计算并初始化目标后执行SVC，不在其间调用Rust复用下方空栈。上方临时区容纳最大64 B输出及packet指针，未扩大任务栈/arena/guard。低侧目标也须实际位于本域有效栈内，可信观察核对真实PC标签、请求地址/字段、硬件帧范围、输出完整范围及生产user_buffer判决。

拒绝时逐字节保持SVC进入后所见输出和两侧canary；初始硬件压栈本身可能写入重叠字节，因此不错误要求它仍为压栈前0xCC。除结果R0/R1之外的完整硬件字段保持，包括扩展S0-S15/FPSCR现场。合法输出解码并核对关键字段/返回长度，列表余项均MAX；只有成功StackSample允许pid0缓存推进，拒绝全部采样记录不变。用户每次返回核对R4-R11、CONTROL=3/7及浮点时全部S0-S31/FPSCR；不是仅由可信观察器推断用户已恢复。

### 112.2 实际执行与原失败

| 执行 | runs/样本 | 结果 |
|---|---|---|
| debug七组 | qemu-mpu/20261027-030842-5043e7 | 13/13 PASS，156输入；新四context、normal-abi/core/FP/四IRQ/protected-startup0/health |
| release同范围 | qemu-mpu/20261027-031135-eeccd1 | 13/13 PASS，156输入 |
| 宿主正式入口 | host-tests/20261027-030818-840a62 | 390执行/379不同体、128输入及Python80 PASS |
| 实际runner函数控制 | mpu-snapshot-context/20261027-v1/parser-controls.json | 3690 PASS，8正向/3682拒绝，非CPU次数 |

每profile新四进程共96次SVC，48合法/48单字节重叠拒绝。BOOT/RUNTIME MSP边界及paint cookie/guard均通过；不是native运行峰值或接受余量。宿主三项新测试检查selector、228 B Packet全部汇编偏移及四现场96边界的生产user_buffer模型；另一个wait模块内部测试重复执行，故总执行增4、独立体增3。宿主不冒充CPU帧/浮点恢复。

Q首030630-85cb2f在编译时因新入口缺kernel再导出、误写独立StackSample权限失败；H首030753-7c7044因新测试缺service_policy依赖编译失败。两者尚未执行对应CPU/测试体，156/128精确源与原编译日志保留。修正夹具连接后单debug030710-1de4c8四场景通过，再取得正式双profile和H结果，无生产修复或预算扩大。解析控制提取当前真实Test-SnapshotContextOutput/Test-FixtureStackOutput，逐行删除/重复、每个数值/布尔变异、错context及空输出均拒绝。

### 112.3 退出与剩余

只退出17/25/26/29六固定快照的立即输出现场子项；K04.3仍缺7/10/12/13/20/21/22及其适用阻塞路径。21正常无权保持拒绝，通用有权诊断另验；实际消息、RPC对端、UART驱动事件、保存帧交付与唯一完成不能用立即快照替代。不声称所有角色/配置交叉组合、任意FPU/IRQ状态或完整内存全等。

正式默认新增一组四进程，配置总数38组/152执行/39 ELF，非本批全套PASS。双正常native各135输入/原ELF/map逐哈希匹配复用，不重建或重求六根；独立调度、多板、其他Q及硬件未新执行。生产src、普通APP守卫、布局/栈/guard/容量/优先级/时间片/截止保持；资源门槛3、完整服务6、正式模式8、普通APP/F411/性能/长稳及N02-N25仍未签，仅N01关闭。

源码/固件/配置/原日志、两编译失败快照及独立哈希复核归runs/mpu-snapshot-context/20261027-v1；父报告111只钉seal身份，不重验其全部父工件。后续只补剩余输出现场，不重复固定六形式、标量/内层/有限回绕或开发通用审计框架。

## 113. 数据输出四现场与真实延后授予 2026-10-27

### 113.1 场景和实际完成路径

新增data-context独立非probe二进制，显式诊断调用者/生产者使用原命令/健康域和优先级1/2。只有调用者的浮点两场景设置FPU，正常五任务Manifest/FPU不变。四selector覆盖基本32/扩展104 B与实际0/4填充；每形式两合法相邻目标和两个单字节重叠，地址严格为F-104-L、F-103-L、F+H+P、F+H+P-1，沿用报告112的受保护区定义。

| form / 操作 | 输出容量 | 实际数据与路径 |
|---|---|---|
| 0 QueueReceive7 | 11 B | 8 B tag/len头及3字节逐次不同载荷；Thread真实QueueSend |
| 1 QueueReceiveBytes22 | 3 B | 同一真实队列的纯载荷接收 |
| 2 LogDrain20 | 3 B | Thread真实LogSubmit，日志通道保持固定8×512配置 |
| 3 UartRead13 | 3 B | 可信SysTick读取生产者私有测试请求、注入测试设备、调用生产uart_irq；非物理USART IRQ |
| 4 RpcAccept10 | 15 B | Thread真实RpcSubmit，12 B请求头/ID/opcode及3字节；调用者Reply后生产者实际Wait消费 |
| 5 RpcWait12 | 11 B | 调用者实际Submit，生产者实际Accept/Reply，8 B回复头及3字节；只消费一次 |
| 6 LogInspect21 | 24 B | 真实完整统计快照，仅即时；正常配置仍无此授权 |

前六各含就绪Poll和空后阻塞两阶段；LogInspect不虚构阻塞，共52被测调用/现场。即时数据由独立信号握手准备；阻塞时调用者先通知但不yield，在原优先级下先进入生产等待，生产者随后才运行。下侧阻塞使用For100、上侧Forever，均实际Granted，不改tick、不手动唤醒、不直接写完成帧或伪造RPC结果。

TaskBlock捕捉真实活动PSP；TaskUnblock核对结果/完整字节已发布；ContextSwitch在真正恢复前核对保存R4-R11/CONTROL/EXC_RETURN及扩展S16-S31，地址为F-40或F-104。硬件除R0/R1外全字段/实际填充保持；调用者随后逐次验证GPR/CONTROL及全部浮点寄存器/FPSCR。合法低侧输出末端canary可能属于正常PendSV保存区，此时核对保存寄存器，不错误要求仍为旧0xCC；真正输出及外侧尾部始终保持边界。

拒绝比较SVC入栈后的完整输出、真实六通道统计、等待/trace、信号/PendSV/UART计数、复制区及公开Call记录。MessageBank无unsafe透明门面只复制真实stats返回；RPC复用已审查的无unsafe显式转发门面，不缓存跨借用裸地址。合法内容由可信观察与实际用户两侧核对；汇编返回前复制至私有Packet，避免Rust复用下方空栈使验证失真。

### 113.2 结果与原失败

| 执行 | runs/样本 | 结果 |
|---|---|---|
| debug十组 | qemu-mpu/20261027-033500-c580b8 | 19/19 PASS，161输入；数据/快照各四、normal-abi/rpc/uart/output/core/FP/四IRQ/protected-startup0 |
| release同范围 | qemu-mpu/20261027-033823-cb2d3c | 19/19 PASS，161输入 |
| 宿主正式入口 | host-tests/20261027-033440-641828 | 394执行/382不同体、130输入及Python80 PASS |
| 实际新runner函数 | mpu-data-context/20261027-v1/parser-controls.json | 10282控制PASS，8正向/10274拒绝，非CPU次数 |

每profile新四CPU进程共208次被测SVC，104合法/104重叠拒绝；48次真实延后授予。每场12被测阻塞/交付/选择，实际总服务等待24 started/24 granted，零失败/超时/取消/pending；队列8条、日志4条及UART12字节已消费，两RPC Call/邮箱、信号和副本空。新三项宿主定义测试覆盖四selector/52行、272 B Packet全部汇编偏移及生产ABI/208边界模型，另重复一个wait内部体，不冒充CPU恢复。

原失败完整保留：032949-5a6744仅编译失败，误写信号包装名；033032-51ef99在提交前被Services(InvalidResource)拒绝，因专用日志配置不满足生产固定8×512；033119-952393已装配但未启动任务，BOOT MSP边界为false。三份161精确源码、日志及已有ELF均保存，未放宽预检或容量约束。

失败ELF实际register prologue为32+4480=4512 B；将策略构造独立为不内联函数，构造返回后才深提交。修正后register24+2064=2088 B、policy16+2416=2432 B，构造时两帧可叠加，但深提交时policy帧已释放；不把局部差值当完整峰值或新余量。前后指令记录保留，单debug033321-9e50c9四进程及最终双profile的BOOT/RUNTIME边界重新通过；8 KiB MSP/原栈/guard均未扩大，无生产修改。

10282解析控制提取当前Test-DataContextOutput/Test-FixtureStackOutput，原八输出接受，逐行缺失/重复、每数值/布尔变异、错selector和空输出拒绝；单例/时间关系/地址公式与统计均严格检查。不是新的10282次CPU执行或其他解析器的新控制。

### 113.3 退出与有限余项

coverage.json按K04.3维度分列已有与缺失：全部输出操作已有有限正向相邻/支持现场，但本批延后仅Granted。五短缓冲形式7/22/20/10/12的即时/延后失败和UART13空/TimedOut输出的扩展/填充、晚数据恢复仍缺；其余错误按精确共用冻结路径有限裁决。成功和直接BadAddress不代替OutcomeFailed/TimedOut，不用旧基本帧短包结果签全部上下文，不机械扩成角色×参数×现场无界积。

默认配置39组/156执行/40 ELF不是本批全量结论。双正常native各135输入/原ELF/map逐哈希匹配复用，未重建或重求六根；独立调度、多板、其他Q和硬件未新执行。生产SVC/调度/布局/栈/guard/容量/优先级/截止、普通APP守卫与正常授权保持。门槛3/6/8、K04.3整体、普通APP/F411/性能/长稳及N02-N25未签，仅N01关闭。

源码/配置/固件/原日志/三失败快照/前后指令/有限覆盖与复核归runs/mpu-data-context/20261027-v1。父报告112只钉seal身份，不重验全部父工件；下一卡只补失败完成维度及其余错误有限裁决，不重复已交成功/内层/标量/回绕或重建审计工具。

## 114. 失败完成四现场与保留重试 2026-10-27

### 114.1 实际错误与恢复

新增data-errors独立编译族，复用数据入口/叶汇编及原双诊断actor，仅改变纯用例定义和错误后实际恢复。正常Manifest/五域FPU、生产代码、原布局/栈/guard/容量/期限及APP守卫不变。Packet只在原末尾追加4 B私有恢复计数成为276 B，原汇编字段偏移不变，返回前复制输出以免下方空栈被Rust合法复用。

| 形式 | 被测容量/要求 | 实际判据 |
|---|---|---|
| QueueReceive7 | 10/11 B | 14/11，原头保留；完整接收后再Poll为空 |
| QueueReceiveBytes22 / LogDrain20 | 2/3 B | 14/3，原载荷保留；完整接收唯一消费 |
| RpcAccept10 | 14/15 B | 14/15，原请求保留；完整Accept/Reply及对端实际Wait |
| RpcWait12 | 10/11 B | 14/11，原邮箱保留；完整Wait后旧ID为Stale |
| UartRead13 | 3 B | 空Poll和实际For2超时均8/0；生产者先睡4 tick，再经可信测试设备事件注入，新接收取得全部3字节 |
| LogInspect21 | 23/24、25/24 B | 14/24或6/24先于地址检查，因此重叠目标也先得到大小错误；正确24 B辅助调用正常 |

四场为基本32/扩展104 B与实际0/4填充；短数据形式同样有即时Poll和真实延后失败、两合法相邻边界与两单字节重叠。每场56调用：24 BadAddress、24 BufferTooSmall、4 TimedOut、4 InvalidArgument。12被测阻塞为10 OutcomeFailed和2 WaitTable实际超时，空Poll另外两次8返回不计等待超时；每场24完整恢复。

TaskUnblock前结果已写真实保存帧，ContextSwitch再核对保存GPR/CONTROL/EXC_RETURN/upper FP，用户实际返回复核全FP/FPSCR、原输出和尾部；完整恢复后第二次接收为空或旧Wait为Stale。For2完成tick必须为登记+2，晚数据的新接收另行登记，不把调度睡眠轮的TimeoutExpire事件套到服务等待。不合成tick、伪造回复/交付或手动唤醒，也不修改生产超时语义。

### 114.2 执行结果

| 执行 | runs/样本 | 结果 |
|---|---|---|
| debug十一组 | qemu-mpu/20261027-040052-b848bd | 23/23 PASS，162输入；失败/Granted/快照各四、normal-abi/rpc/uart/output/core/FP/四IRQ/protected-startup0 |
| release同范围 | qemu-mpu/20261027-040511-7ef6c9 | 23/23 PASS，162输入 |
| 宿主正式入口 | host-tests/20261027-040027-060af1 | 399执行/385不同体、132输入及Python80 PASS |
| 实际共用runner函数 | mpu-data-errors/20261027-v1/parser-controls.json | 21420控制PASS，16正向/21404拒绝，非CPU次数 |

每profile新增四CPU进程共224被测SVC、40短Failed/8实际等待超时/96完整数据恢复。每场总等待26 started/14 granted/10 failed/2 timed_out，零cancel/pending，含准备握手和新UART恢复等待；queue8/log4/UART12字节及两RPC、信号/副本均清空。BOOT/RUNTIME8 KiB MSP边界通过，不签native峰值或余量。原Granted共享族重新通过，不能直接沿用旧Packet/新分支之前的CPU结果。

宿主三新独立体固定56行分类/错误优先级/For2、生产ABI/224范围模型及真实MessageBank短包保留/完整重试；另重复message/wait两个内部体，故执行增5、独立体增3。首单debug035908-03a021四场通过并保留原范围，本批无新FAIL；没有重写任何父批失败。

21420控制从当前AST提取同一个Test-DataContextOutput及MSP判读，两个编译族均验原输出、逐行删除/重复/同总数重复、数值/布尔、错族/错selector。错误族另将UART超时完成/选中一致改为D+1，仍须拒绝，不能只依赖不一致时间字段的偶然错误。共用解析改动的旧Granted判读也实测，不把控制次数计入CPU次数。

### 114.3 有限现场退出与剩余

coverage.json按字面K04.3维度记录实际固定/变量、即时/延后、Granted/Failed/TimedOut、相邻/重叠和调用者恢复，并明确其余错误复用依据：health读/任务缓存/采样及UART快照的无效kind/pid/size/缓存缺失，在output/copy_packet前返回；统一versioned dispatch只写核心R0/R1。channel/RPC discard退休等待/副本而不写旧输出，统一deliver写结果。现有语义样本与当前真实四现场错误返回构成冻结路径的有限组合依据，不声称本批再次CPU执行所有NotReady/DeviceUnavailable/取消状态，不外推新增分支。

已列有限H/Q输出现场补验子项退出；K04.3的必需F411和完整逐操作服务矩阵仍未签。下一卡按1-29/240与8.2一次裁决正常授权、编码/范围、立即/等待模式、截止/副作用、资源及精确证据，只对实际缺格新增冻结刺激，不反复创建相同现场/回绕或CFI工具。

默认配置40组/160执行/41 ELF非本批全套通过。双正常native135输入/原ELF/map逐哈希匹配复用，不重建/重求六根；独立调度、多板、其他Q及硬件未新执行。门槛3/6/8、普通APP/F411/性能/长稳和N02-N25仍未签，仅N01关闭。源码/配置/固件/原始日志/有限复核与独立哈希校验归runs/mpu-data-errors/20261027-v1，父报告113只钉seal身份、不重验全部父工件。

## 115. 有限服务裁决与完整矩阵重绑定 2026-10-27

### 115.1 逐操作而非组名推定

本批按手册8.2一次遍历生产1-29及probe240，沿当前Manifest/ABI/分派/范围/通道/RPC/UART/健康/等待/保存帧源码，将正常授权、编码/范围、适用模式、截止/副作用、资源及H/Q证据分别列入runs/mpu-service-disposition/20261027-v1/decisions.json。每行的实际profile/selector/日志/ELF哈希绑定在coverage.json；人工源码复核与执行证明明确分开，不把检查脚本本身称为语义证明。

共同入口及For0归一化只复核一次，输入与输出方向不混同；六固定/七数据输出四现场和其余无复制返回的源组合分开。正常无权3/4/5/15/18/21、非probe240只签正常拒绝，不补grant。RX/Sender读、Sender写只Poll，TX/APP额外有WaitTx；通用阻塞测试不等于正常授权。正常发布前固定绑定/缓存预热和不可删除/解绑约束排除缺配置/缺缓存防御分支的正常可达性，不声称新执行其错误CPU状态。完整适用性依据见装配v1第22节。

### 115.2 启动登记竞态及原失败

首次完整debug042353-6adc66运行到第55次uart-multi失败，前54次通过；原八UART场景逐项均有效、字节/选择顺序/校验和正确，但汇总started/granted31而原合同32。没有越界/迟交或生产等待表失效的证据。旧协调者用固定睡眠推进，未在首次给启动token前确认四actor均已登记SignalWait；令牌先到可合法被立即消费，因而该统计前提并不稳定。

在任何改动前保存该run全部162输入快照/原ELF/日志/失败JSON。修正仅在uart-multi协调者首轮之前，通过既有PROBE_WAIT_STATS pending查询和最多100次1-tick睡眠建立登记屏障；可信trace确认四actor的实际对应SignalWait TaskBlock。首轮必须唯一输出UART_MULTI_STARTUP started4/granted0/pending4/actors15，不能只凭等待表数量推断来源。原2000-tick guest guard、100-tick服务等待、优先级、后续事件及32/48统计均不变；不修改生产调度或把期望降为31。

修正单debug043036-35165a通过后，再运行当前完整双profile。原八场景独立32 started/32 granted，混合终态48 started/46 granted/2 timed_out、pending0，RX9/TX11272/checksum1025702保持。新runner要求唯一精确启动回执；18实际AST函数解析控制为2正向/16拒绝，覆盖缺失/重复/各字段/空输出和原失败无屏障日志，不计作CPU执行。

### 115.3 当前执行与接受范围

| 证据 | runs/样本 | 结果与限制 |
|---|---|---|
| 完整debug Q | qemu-mpu/20261027-043117-1825ca | 40组160/160、162输入、41 ELF PASS |
| 完整release Q | qemu-mpu/20261027-044227-48dfc6 | 相同完整范围PASS |
| H与Python匹配复用 | host-tests/20261027-040027-060af1 | 399执行/385不同体、132输入与Python80，全部当前来源及原快照匹配；未新运行 |
| 正常native匹配复用 | build/20261026_122419_e07900_f411-nucleo_release_mpu-entry-layout及122609_1dd2ec对应debug | 各135输入/原ELF/map匹配，仍link-only；未重建/重求六根 |
| 当前启动解析 | mpu-service-disposition/20261027-v1/parser-controls.json | 18控制PASS，非CPU次数 |

本批完整矩阵包括全部26生产启动场景、40域关系、8故障、四上下文各族、回绕/旧完成/混合等待、真实业务循环与FP/IRQ。各组仍只证明其明确断言，不外推任意组合；Q的DebugMonitor使能刺激仍标unsupported-required-F411。测试I/O、采样痕迹和解析PASS不签物理USART/watchdog/输出、native最坏峰值或微秒性能。

门槛6的有限集成前H/Q前置退出，未新增需要另建夹具的正常服务语义路径；完整操作矩阵/N/K/F签收位仍false，分类CPU压力和一小时F长稳保留。下一卡直接转门槛3资源接受/支持边界与门槛8正常模式准备，不再循环本次逐操作/现场/六根复核。原64/8/56 KiB、五栈/guard/容量/截止、正常授权和APP守卫保持；未新运行独立调度/多板或触碰硬件，仅N01关闭。

源码/配置/固件/原始日志、首次失败完整快照、修正单样本、30行人工裁决/逐格证据及独立哈希复核归runs/mpu-service-disposition/20261027-v1。父报告114仅钉seal087AC661CDCDF8F1B2DE26A56073AA900382960C3AB00330A8B85083B2C6D7BD，不重验全部父工件或覆盖旧失败。

## 116. RPC回复直接编码与RX栈路径 2026-10-27

### 116.1 改动及线格式

原debug RX最长静态普通链到达rpc_reply→encode_rpc_reply→encode_send→encode_wait及debug拷贝检查。RpcReply没有等待字段，旧实现借send构造20 B临时请求再取前8 B。现直接生成12 B ID/地址/长度小端字节，地址/长度仍受检转u32，二者同时溢出仍先BadAddress；没有删debug断言、引入unsafe、改变授权/ABI编号/截止或收缩容量。

新增两独立H测试：64组三字全宽组合与原send前缀/实际Request解码一致，另验64位宿主地址/长度及双溢出的错误优先级；64组合不是64个独立测试体。物理地址、ID、权限和缓冲区完整范围仍由原调用/分派执行，编码器不擅自新增资源授权。

### 116.2 新native与有限RX证据

正式入口分别重建debug145404_2a8ed3/release145701_e9ce71的mpu-entry-layout，各135输入并提取当前ELF/map/DWARF/图/反汇编。两者仍为quarantined link-only，不能运行/烧录。release ELF A6FB4E860C745D82F20AE0E03537A356234CDB382A0ECBC0C3C9EF818467FDA3，debug B3E03430F32AC2DC84DA605C40061F40B76946C804E28388BB91B2A0C967918F；Flash138540/393760 B、内核RAM27872/27996 B，原arena57344/MSP8192 B及初始化布局保持。

复用已有提取器/具体静态入口/成本递推/Thumb映射/PendSV保存检查，只重核变化所涉及的实际RX根。当前typed DIE、真实BL、无未解普通调用与全可执行区无FP/CONTROL写入通过；基本现场仍40软件+32硬件+最多4对齐，初始72 B不重复叠加，32 B guard从2016 B中已扣。

| RX | 旧release/debug B | 新release/debug B | 说明 |
|---|---|---|---|
| 普通完整链 | 376 / 1764 | 352 / 1660 | 包含该编译图的debug检查及异常终止调用成本 |
| 基本PSP合成 | 452 / 1840 | 428 / 1736 | max(72,普通+76) |
| 可用2016 B内静态差额 | 1564 / 176 | 1588 / 280 | 不是已接受运行裕量 |

debug新回复编码器普通链236 B且无encode_send/encode_wait后代，但全RX最深路径已转input→command→queue_send→encode_send/encode_wait及debug拷贝检查；整体只减104 B，不能从局部节省直接扣旧上界。release最深点在input→uart_stats→memclr，整体减24 B。不声称SVC耗时、CPU性能、F411峰值改善或所有PSP/MSP完成。

### 116.3 执行及范围

| 执行 | runs/样本 | 结果 |
|---|---|---|
| 新H与提取器 | host-tests/20261027-145628-54f9ec | 401执行/387不同体、132输入及Python80 PASS |
| 定向debug Q | qemu-mpu/20261027-145454-32f1c3 | 15组42/42、162输入 PASS |
| 定向release Q | qemu-mpu/20261027-145945-36d518 | 同范围PASS |
| 新native | build/20261027_145404_2a8ed3_f411-nucleo_debug_mpu-entry-layout及145701_e9ce71对应release | 两正式构建/布局/提取通过；仅RX有限栈合同重核 |

Q含normal-abi、rpc/rpc-deadline/rpc-wrap/rpc-accept/rpc-submit、真实rx-worker/command-worker/health-worker、protected-startup0/6/24/25、snapshot/data/data-errors四现场、fp-context与四irq-context。真实请求/回复、短Failed/超时/旧ID、完整载荷/字节与保存现场、原协议/双RPC/联合进度保持；不是默认40组160次全套重跑。报告115的完整旧编码器样本不冒称当前全源全量通过。

早期H145320-4df057仅执行相同401个Rust检查，未传StackAuditPython，不能记Python通过；最终正式H显式传Python参数后实跑80测试。两源变化为生产syscall_abi.rs与宿主对应测试，runner/夹具不变；本批无新FAIL，旧失败保持。未新执行独立调度/多板、未操作硬件。

新候选使旧native成本/绝对地址不再自动可用：stack.json明确other_roots_rebound/complete_budget_verified/accepted_margin/runtime_peak_verified均false。余根/MSP/同候选总账和支持边界/完整观测/接受依据仍待重绑；下一卡限受影响既有合同，不建通用分析器或重复服务笛卡尔积。普通APP守卫、布局/权限/容量/期限保持，门槛3/8及完整普通APP/F/N02-N25未签，仅N01关闭。证据与源码/固件/原日志/实际路径及独立复核归runs/mpu-reply-stack/20261027-v1，父115只钉seal身份。

## 117. 当前六根与条件MSP资源汇合 2026-10-27

### 117.1 输入与实际执行

生产源码和116双native冻结，未新优化/构建。使用原具体检查器，固定新ELF读者和唯一源pin扩展：旧syscall_abi.rs哈希97D14ECD...、当前A87819E4...，最后encode_rpc_reply之前全部文本相同；原表/跳转/类型/字节/未知成本拒绝不放宽。正常入口隔离/启动掩码/首SVC/故障重基与普通格式化合同在当前实际目标重跑，不靠地址差换算。

| 当前检查 | 产物或原始执行回执 | 结果 |
|---|---|---|
| 运行Handler及过期/交付路径 | runtime.json / runtime-20261027-151749-465fee | 双profile通过；条件运行MSP1800/5372 B |
| 正常启动及16阶段合成 | startup.json / startup-20261027-151911-387074 | 双profile通过；条件生命周期MSP3820/7576 B |
| Idle/RX/TX基本PSP | direct.json | release116/428/212 B，debug376/1736/1688 B |
| 健康/命令/Sender完整基本PSP | health.json、command/worker.json、sender/worker-checked.json | release1136/1216/1624 B，debug3712/3472/3952 B |
| 既有拒绝控制 | runtime-controls.json、startup-controls.json、direct-controls.json | 52+31+52=135模型拒绝PASS；非CPU/新增Rust测试 |
| 同候选资源汇合 | resources.json | 两135源及原ELF/map/图/布局匹配，14owner/域/池闭合，无当前支持范围静态超限 |

全部新执行退出0，原始stdout/stderr和命令回执保留。健康/命令/Sender的旧拒绝套件没有重跑，不把报告98的133项计入本批；其具体正向检查及格式化生产点在新ELF实际执行。没有新增分析器、关闭debug检查或调整布局/栈/guard/业务容量。

### 117.2 观测复用与结论边界

116的H145628-54f9ec仍401执行/387不同体/132输入及Python80；Q debug145454-32f1c3/release145945-36d518各15组42次/162输入，启动0/6/24/25。按当前输入/原产物复核复用，未新执行H/Q/独立调度/多板或连接硬件；不是完整默认40组160次新回归。

原联合负载24双profile十窗均有效，debug完成150请求/131 ECHO/19快照/207诊断/33 feed，release213/186/27/236/40；最终副本为零。MSP痕迹7284/3528 B，五任务历史空闲分别768/416/432/712/4532及3084/1640/1744/3032/6896 B，细目与原始来源归observations.json。它们属于八位IRQ/测试I/O镜像，不是同一个native编译图；Q release TX实际使用272 B大于native静态212 B，不能跨镜像据此判定native溢出，也不能概括成全部观测小于静态界。

当前native Flash138540/393760 B、内核RAM27872/27996 B；具名25972 B及其他1900/2024 B闭合。五arena57344 B、数据已用11304 B、栈预留20480 B与guard160 B保持。六根仍限定无FP正常任务，MSP限定固定四位F411正常拓扑/无可信回调重配及致命重基策略；未外推任意FP/IRQ/回调/SP破坏或DMA。

本批退出“当前ELF静态证据/总账未绑”，不签完整资源门槛或运行余量。RX debug280 B、Idle136 B和MSP616 B现为有新证据的静态差额，不是接受值。下一步按装配v1第23节准备正式模式并裁决运行支持/观测缺项，不再重复相同静态根或服务矩阵。普通APP守卫与N02-N25/F待验收保持，只有N01关闭。证据/快照/原始日志/适配/复核归runs/mpu-reply-resource/20261027-v1；父116保持原样。

## 118. 正常模式候选与联合负载停止点 2026-10-27

### 118.1 代码与真实候选

在117完整支持静态模型基础上裁决实验构建前置，详见本批resource-disposition.md；不签最终native余量或2.10。新增F411 protected-app模式选择mpu并复用role7/真实protected_startup::run，无worker/服务/调度/授权/布局/容量变化。首release Cargo已完成，但wrapper等待未返回；多次确认无存活编译器/子进程后保存135输入，只停止该wrapper，原build155044_712041回执保持incomplete。构建改为直接Cargo句柄等待、异步双流读取/保存、隐藏窗口，保留环境恢复、源漂移、退出码和ELF身份检查。修订后正常release产物与首次原始链接ELF完全相同，不能把等待滞留记成内核故障或把不完整回执记PASS。

| 实际normal候选 | release | debug |
|---|---|---|
| runs/build目录前缀 | 20261027_155919_20bc68 | 20261027_160016_1ef3fa |
| 输入 / 实际身份 | 135 / F411 role7 variant0 flags3 | 同左 |
| ELF SHA256 | 8E4893596D4FED260F0593E8C9457618CB9B40CC51DCB8D7ACA9B6AC3CEE0295 | AC89ABDB503F4C6D014686C5BE3B302D0F45DECAA654C7830D436A6BA79AF5D1 |
| Flash加载跨度 B | 137228 | 392944 |
| 内核静态跨度 B | 27872 | 27996 |

normal-elf.json核对真实Reset向量/ELF入口、0x20020000 MSP/8 KiB预留、role7/正常用途、五入口/生产启动/必要SVC和IRQ、ALLOC范围以及无审计/probe/旧业务owner。独立BSP函数可能被内联，不以未保留审计强制根为由改为假BSP。相对117只有main/board_profiles/build_board三输入变化，其他生产源码相同；新编译图没有自动继承旧PSP/MSP地址或成本，完整资源验证仍false。候选在停止发布前已保存共同135输入；不能称恢复守卫后的当前HEAD正常构建成功。

### 118.2 已执行与未执行

| 执行/样本 | 实际结果 |
|---|---|
| regression/20261027_160305 | 五板可信APP release、F411 APP debug与Bench release，共7 PASS/0 FAIL；F103 debug默认禁用和SkipSmoke两项明确SKIP，没有硬件检查 |
| firmware-identity/20261027-161103-c46d25 | 49/49检查PASS，含9实际候选与合成/错误板/改名审计/lease/探针前拒绝，不是烧录批准 |
| host-tests/20261027-160640-dc2054 | 401执行/387不同体/132输入及Python80 PASS，无新增测试体 |
| 正常模式预构建拒绝 | 7类PASS；wrapper修订前后分别执行，不能称14个不同条件 |
| qemu-mpu/20261027-160751-783c53 debug | 计划5组11次，实际执行5次：core/normal-abi/startup0/6共4 PASS，startup24 FAIL；其余6次及release Q未执行 |
| 原ELF固定指令时钟诊断 | icount shift3十窗有进度，随后原2000 tick排空上限FAIL；非正式runner通过，不签Q默认时钟/F411性能 |
| 恢复守卫后的build161811_d74c17 | 预期编译拒绝，原退出码101及joint-load pending信息保留 |

新的模式构建未替代F411运行；独立调度未新执行。最初ELF检查器命名inspect.py遮蔽Python标准库，改名后实际检查通过；初版身份输入缺status在测试前拒绝，新v2输入49项实跑；首时钟诊断因WSL全参数引号返回127，没有执行CPU，修订调用后才得到排空失败。各工具/输入错误及原版本保留，不当作内核漏洞或额外CPU场景。

### 118.3 失败事实与发布决策

默认时钟debug联合第6窗replies16、snapshots0、server_replies0、RX6758/TX2117字节、feed2、累计unknown3；Sender Ready、心跳年龄494、请求队列2，喂狗17次尝试均成功。它证明这一窗口未满足原进度判据，不足以断言永久死锁、硬件饥饿或喂狗拒绝。失败ELF哈希CBA496BE7D2D9661197CBCF89921E10B1E3ACC2D4F751EBA79898A85FFCEE358与116 debug通过ELF完全相同，不能归因于新模式生产字节变化。

固定指令时钟仅是同ELF对照诊断：十窗进度后在joint_load_fixture.rs原排空断言失败，没有最终RESULT。不能把它写成PASS或认定仅宿主时钟问题；当前原排空观察器没有输出哪个复合条件未满足，根因仍未确定。不得靠放宽1000/2000 tick、业务截止/容量/优先级或随机重跑覆盖失败。

门槛7因此重新打开，普通编译守卫已恢复并验证拒绝；模式8保留待发布选择/候选实现，不宣布正常保护配置可用，不烧录归档候选。下一卡限失败路径最小只读诊断，定位等待/队列/副本/串口/解析/完成计数，之后才决定修复对象，不重新铺服务/静态分析矩阵。完整资源/普通运行/F411与N02-N25未签，只有N01关闭；本批无探针枚举、串口或硬件操作。源码/全部候选/原失败/工具版本与哈希归runs/mpu-normal-mode/20261027-v1，117父封存保持。

## 119. 联合负载观察器修复与剩余默认窗口失败 2026-10-27

### 119.1 排空失败的具体原因

新增不内联失败辅助，只在原窗口/排空断言触发时只读记录等待、七队列/副本、UART、请求/回复/诊断及解析字段，不在每tick打印。原生产/构建135输入与118恢复守卫基线逐哈希一致；只改Q夹具及纯计划/对应宿主测试，不改授权、调度、业务、分区/栈/guard/容量或任何时间判据。

首默认debug163219-95d105在合法diag: health行被原观察器误判为ECHO而失败，162输入及原日志保留；新失败辅助尚未执行。使用同ELF和118诊断的icount shift3配置后到达原排空断言，得到：pending0、Command/TX均非等待；除LOG一条外七队列均空；UART pending0、副本全零；sent=received=201、snapshots=server_success=26、unknown0；bad=accepted216、diagnostic215，解析part/len均0。

源码显示joint_storage在排空每个SysTick完整扫描4096 B COPIES，即使廉价条件已明确未排空。现拆分只读队列/副本检查：廉价条件全部成立后仍执行原完整副本断言，窗口只取队列而不计算被丢弃的副本扫描结果。没有跳过最终副本/等待/字节守恒或增加排空时间。

同指令时钟对照的十条JOINT_LOAD_WINDOW逐字相同；修订前最后一条诊断未排空且截止失败，修订后仍201/201、26快照、216接受，diagnostic变为216、pending2/queues0/copies_zero，所有原完成断言通过。drain-comparison.json保存对照。它证实该排空失败的观察器开销原因，不证明默认时钟窗口问题已修复。中间默认debug164116-9fe60d也完整通过，保留确切源码版本，不以一次PASS关闭整体风险。

### 119.2 健康输出分类

真实health_worker可输出health/health_sample/health_task及diag: health/trace/task，原联合观察器漏掉后面三族。纯计划新增六个明确前缀分类，健康行不消费命令回复或RX line_drop计数；其他未知diag/业务回复/错误不被忽略，心跳新鲜度/窗口进度与最终守恒仍检查。两个新增独立H体覆盖实际健康家族及未知/不完整前缀、业务错误和256个既有JOINT载荷。不是放宽业务协议或将过期回复当成功。

### 119.3 当前执行与未关闭项

| 样本 | 结果与范围 |
|---|---|
| host-tests/20261027-164503-f956b8 | 403执行/389不同体、132输入及Python80 PASS；新增2体，组合循环不虚增独立测试数 |
| qemu-mpu/20261027-163219-95d105 | debug诊断首样本1 FAIL：合法健康输出分类错误，精确源/日志保留 |
| qemu-mpu/20261027-164116-9fe60d | 中间延后扫描版本debug startup24单次PASS；不是最终源全套 |
| qemu-mpu/20261027-164559-05cae7 | 最终debug计划5组11次，前4 PASS，startup24第6窗FAIL，后续未在此运行 |
| qemu-mpu/20261027-165514-ff9ee7 | 同162最终源补测startup25/FP/四IRQ，共6/6 PASS；debug选定11次合计10 PASS/1 FAIL，非全绿 |
| qemu-mpu/20261027-165156-0491bc | 最终release同范围5组11/11、162源PASS，非默认40组160次全套 |
| clock-control.json / clock-control-deferred.json | 同钟排空对照：FAIL与PASS，前十窗相同；非正式runner或F411性能 |
| clock-control-health.json | 最终debug同一ELF改指令时钟完整PASS，仅对照，不替代该ELF默认回归失败 |

最终release联合负载215请求/188 ECHO/27快照、239诊断、75次TX阻塞、40次feed，最终等待2/队列0/副本零；实际原协议/双RPC及保存现场回归保留。最终debug固定时钟204请求/178 ECHO/26快照、212诊断、39 feed且完整守恒，但默认时钟仍第6窗Server回复为零。默认现场为Sender Running/心跳年龄541、SREQ2、可靠输出1/诊断4/UART RX134；106/108已回复、7快照/7unknown，Server12=7成功+5过期，另两条请求尚在队列。此时尚未排空，不能断言丢失、永久死锁或仅宿主问题。

本批签收两个夹具缺陷及失败诊断，不签默认debug窗口、门槛7、普通APP、完整正常栈/资源或F411。没有修改正式runner的时钟默认值或挑选诊断配置替代验收；没有重跑同一失败版本直到PASS。未新构建native/多板/独立调度或操作硬件，普通守卫及仅N01关闭保持。下一卡只解释默认Q时钟/负载与有限Sender RPC执行时间线，改变测试时钟模型必须先说明依据及与F411关系，不直接改内核策略。全部阶段源/ELF/原始日志/时钟参数与复核归runs/mpu-joint-drain/20261027-v1，118原封存保持。

## 120. RPC完成阶段与默认窗口执行证据 2026-10-27

### 120.1 排空完成条件修正

171655-4955b1首次有界RPC观察到达原末尾断言时，服务成功/过期回复为17/4，客户端快照/未知结果为17/5。队列、UART和客户端已排空，不代表Sender已结束其取走的私有工作。随后只增加末尾失败打印的172132-e268ac单次通过，记录请求34在15025被接受、15048客户端超时、15314服务回复StaleRequest；请求39在16793客户端超时后，到17283才被接受。这符合已提交超时不取消执行的原契约，不是重放或完成丢失证据。

排空就绪增加server_replies_pending：观察到的服务回复少于客户端快照加未知结果时，在原2000 tick内继续等待。精确成功/过期、总回复、完整副本、等待及字节守恒断言均保留；过多或类型错误的回复仍进入原断言失败，不被等待条件隐藏。两项新增H体检查私有在途工作、平衡/过量计数和加法溢出。未改生产RPC、截止、调度、优先级、授权、容量或测试刺激。

### 120.2 默认窗口不是单一Sender无调度

完成检查版本173406-38e54b在第十窗排空前失败：Sender回复2，但feed尝试0，既有18次feed全部成功。新观察保存五角色每窗SVC进入/实际ContextSwitch选择次数、最后受检健康SVC，以及16条有界RPC提交/接受/等待交付/重新选中/回复时间线。固定数组，仅原失败/最终回执打印；不改变现场、调度或资源。基本帧仍经过已有栈范围校验，阻塞交付取真实Unblock而非尚未完成调用的R0。

观察器首构建173717-f28914因健康记录误放在TX trace作用域编译失败；其源码/编译输出完整保留，没有CPU执行。修正后的173800-43ec76在原心跳断言失败，未走原failure打印；随后仅为该既有断言增加失败回执，原断言保持。最终173905-332392在第5窗失败：健康9次SVC、12次选择、最后HeartbeatOwn selector1129840919/tick12498，但本窗feed尝试0；Sender15次SVC/4次选择、本窗回复2。它排除了该窗健康完全未获选择，不证明每次选择有充足CPU，也不证明单一死锁、仅宿主问题或内核正确。

该窗CURRENT模差和8472414仅是相位诊断值，不是周期、耗时下界/上界、完整ISR占比或F411 WCET。QEMU的过期计数可暂钳到零；输出lower_bound只修饰观察到的phase_wraps事件，不把modulo_ticks用于性能签收。第一个窗口样本999、以后1000，均不含当前窗口后续打印和全部内核tick尾部。串口测试后端原本每次最多发送64字节，不是每tick完整排空1024字节；本批未改变其预算。

### 120.3 时钟解释与独立对照

正式runner仍无icount。对最终失败ELF预先冻结shift2/3/4、align=off、sleep=off三组，全部执行并归档；三组均退出0，分别207/204/183个完整请求、26/26/23快照、237/217/199诊断、40/39/28次feed，未知结果均0，原十窗/排空/守恒全部通过。这是同ELF指令预算敏感性证据，三组都只记诊断，不选择其中一组覆盖默认FAIL或解除正常守卫。

QEMU明确不提供周期精确仿真；icount以指令数换算虚拟时间，不代表F411指令耗时。[官方说明](https://www.qemu.org/docs/master/devel/tcg-icount.html)。核对并归档8.2.2源码的虚拟时钟、ptimer与SysTick路径；netduinoplus2固定SYSCLK168 MHz，夹具160000计数/逻辑1000 tick不能直接当作F411毫秒或吞吐能力。默认虚拟时钟与主机单调时间相关的源码路径支持环境敏感性解释，但尚未将单一失败归因于具体主机调度事件。[时钟入口](https://github.com/qemu/qemu/blob/v8.2.2/system/cpus.c)、[时间基准](https://github.com/qemu/qemu/blob/v8.2.2/system/cpu-timers.c)、[计数器](https://github.com/qemu/qemu/blob/v8.2.2/hw/core/ptimer.c)、[板时钟](https://github.com/qemu/qemu/blob/v8.2.2/hw/arm/netduinoplus2.c)。

### 120.4 本批范围与停止点

H172837-6f911e为405执行/391不同测试体、132源与Python80 PASS。最终release174025-bf07ed为core/normal-abi/startup0/6/24/25/FP/四IRQ，5组11次、162源全部PASS；联合212/212请求、27快照、242诊断、81次TX阻塞、40次feed，末尾pending2/七队列0/副本零。它不是默认40组160次全套，也不是F411实机或正常native栈余量证明。

最终debug默认startup24仍FAIL；174410-e226af对相同162源的其余10次全PASS，选定11次合计10 PASS/1 FAIL，不用中间172132单次PASS替换。阶段源/失败/ELF/原日志、预先冻结的三时钟对照及当前复核归runs/mpu-joint-timeline/20261027-v1。135生产/构建输入保持118恢复守卫基线；未新构建native/多板/独立调度，未枚举探针、开串口或烧录。正常发布、完整资源/业务/F和N02-N25不签收。

下一步先裁决Q功能验证的可复现时钟/执行预算合同与默认宿主吞吐观察的职责，保留已有默认失败和全部原窗口/截止/负载。若继续要求无执行速度下限的默认时钟满足逐窗服务保证，必须先给出可检查的环境前置，不能无限新增观察器或重跑至PASS。功能时钟的选择须独立说明，而不是以本批某个PASS shift为依据；目标板性能仍由预先冻结的F411测量验收。普通编译守卫保持，仅N01关闭。

## 121. 显式QEMU功能时钟与完整矩阵 2026-10-27

### 121.1 时钟合同与代码边界

先冻结[时钟合同v1](QEMU_CLOCK_CONTRACT_v1.md)，再执行新模式。正式runner增加ClockMode host/instruction，host仍默认且无icount；instruction固定shift0/align off/sleep off，不提供调参/自动回退。shift0选择最小整数单位一指令/一虚拟纳秒，不取120已通过的2/3/4，也不校准F411。它可能提供远多于目标板的执行预算，进度通过只属于该功能模型，不证明实际CPU无饥饿。原访客ELF、负载/容量、窗口/排空/截止、优先级、时间片及所有判读保持。

helper独立生成新参数向量和版本1的clock元数据，正式输出在顶层/每执行同时记录模式、精确参数与非目标性能范围。实际参数须一致，无MPU或不支持指令计数明确失败，原60秒宿主超时不增加。没有将新模式传入Cargo特征/固件配置；161个原Q输入不变，只改runner并新增helper，Q来源从162增加为163。参考8.2.2的icount_to_ns直接左移换算已保存，指令计数不是周期精确仿真。[换算源码](https://github.com/qemu/qemu/blob/v8.2.2/accel/tcg/icount-common.c)、[官方说明](https://www.qemu.org/docs/master/devel/tcg-icount.html)。

### 121.2 离线模式检查与首CPU执行

qemu-clock-tests/175558-4551f6的17项PowerShell检查全PASS，四个输入有哈希；覆盖默认host空数组/拼接无空参数、固定指令向量、scope/JSON、实例独立、大小写、五种非法模式、不可调shift及正式参数声明/默认值。它们不是17项Rust或CPU测试，不访问QEMU/探针/串口。

正式instruction debug startup24首样本175611-696525一次PASS，十窗/原排空/全部守恒成立，214/214请求、27快照、235诊断、40feed。ELF为D03A44E3619101A5BE69B8B335EFAC7F957BCDBBFBCD5DB346C316D39291C4FD，与120默认失败173905-332392完全一致。新模式完整debug矩阵再次执行同参数，11056 B stdout逐字节相同，哈希278112FD28663FDA143670F5F0341A2374BC6BABFFBC103E9FBBB1D4974D016E。不是随机重试至PASS；第一次专项后按预先工作卡进行全量回归。

### 121.3 当前执行范围

| 样本 | 时钟 / 范围 | 结果 |
|---|---|---|
| qemu-clock-tests/20261027-175558-4551f6 | 离线17项 / 4输入 | PASS，不计Rust/CPU |
| qemu-mpu/20261027-175611-696525 | instruction debug startup24 / 163输入 | 1/1 PASS，同旧失败ELF |
| qemu-mpu/20261027-175703-e13f37 | instruction debug完整40组/160次/41 ELF / 163输入 | 160/160 PASS |
| qemu-mpu/20261027-180900-d4c556 | instruction release完整40组/160次/41 ELF / 163输入 | 160/160 PASS |
| qemu-mpu/20261027-182453-442de6 | 不指定ClockMode的默认host debug core / 163输入 | 1/1 PASS，实际无icount |
| host-tests/20261027-172837-6f911e | H405/391不同体、Python80 / 132输入 | 逐哈希复核复用，未新执行 |

两profile完整矩阵均包含原严格截止/回绕、基本/扩展/补齐现场、旧映射、恶意调用、故障诊断和五真实任务/容量/未知ACK/背压/公平/联合窗口，不是仅联合测试通过。原boot-pending的DebugMonitor刺激仍unsupported-required-F411，不能因本表Q全过替代F。与120可比的debug/release各11个执行ELF逐字节相同，共22个匹配；release联合也为214/214、27快照、235诊断、40feed、75次TX阻塞及原完整守恒。默认host只补core单项确认无额外时钟参数，不重跑联合至PASS。

### 121.4 未关闭与下一交付

本批135生产/构建输入未变，没有新native、多板、独立调度、宿主Rust/Python或硬件执行。没有追加观察器、改访客负载、放宽断言、删除普通APP编译守卫或改写118-120默认失败。当前默认host联合仍未验收；新模式提供单独的可复现功能结果，不宣称默认问题已修复、正常APP已可用、完整资源/性能/F或N02-N25已签收。

证据归runs/mpu-clock-contract/20261027-v1。下一包对门槛7/显式正常实验入口作明确放行或不放行裁决，列出功能模型、host未解释失败与目标资源/性能的不同责任及残余风险；如不放行，必须指出还缺的具体性质或前置，而不是再要求同一时间线、重复静态根或反复默认运行至PASS。F411真实性能、串口/Fake Bridge、watchdog/故障及1小时长稳仍为最终必需，只有N01关闭。

## 122. F411显式正常实验构建开放 2026-10-27

### 122.1 有限放行与代码变化

修改代码前保存gate-disposition：121固定功能模型的完整双profile结果足以进入显式正常实验构建，不证明目标CPU成本或关闭118-120的host联合FAIL。没有冻结宿主执行速度下限，host窗口不是目标性能模型；证据也没有唯一确定宿主根因。原F411 release的SVC≤100 us、掩码≤100 us、可运行等待≤20 ms、分类压力和至少1小时真实负载仍为最终要求，不能以Q通过豁免。先生成正常固件是取得其物理测量的必要前置，不把实验生成签成运行认证。

仅将src/main.rs全面joint-load pending停止改为原F411-only正常模式限制。其他134生产/构建输入未动，当前全部135输入与118归档正常候选一致；没有改BSP/五worker/服务/调度/MPU/授权、64/8/56 KiB布局、栈/guard/容量、优先级或期限。默认app/Bench仍可信，不将保护请求静默降级，不把probe或审计镜像改名冒充APP。

### 122.2 实际正常固件

| 正式构建目录 | ELF SHA-256 | Flash / 内核静态 |
|---|---|---|
| 20261027_183517_ecf528_f411-nucleo_release_protected-app | 8E4893596D4FED260F0593E8C9457618CB9B40CC51DCB8D7ACA9B6AC3CEE0295 | 137228 / 27872 B |
| 20261027_183647_23c1e4_f411-nucleo_debug_protected-app | AC89ABDB503F4C6D014686C5BE3B302D0F45DECAA654C7830D436A6BA79AF5D1 | 392944 / 27996 B |

两次实际构建和后处理passed，身份为F411/role7/variant0/flags3、runnable且非dedicated/link-only；主路径为正常Reset/真实BSP/protected_startup::run。既有normal_elf检查器只替换两构建目录，对真实向量、MSP边界、五任务/服务/IRQ根、Flash/RAM ALLOC/LOAD范围及无probe/审计/旧CORE/JOB/CMD_POOL重新核对。两ELF与118候选逐字节相同；这些段跨度不是PSP/MSP峰值或实际余量，检查器明确runtime_tested/complete_resource_budget_verified=false。未移植旧审计绝对地址/栈数字，也未新建分析框架。

### 122.3 执行与复用

| 样本 | 结果与范围 |
|---|---|
| regression/20261027_183839 | 7 PASS/0 FAIL/2 SKIP：五板可信APP release、F411 APP debug及Bench release；F103 debug默认禁用、SkipSmoke明确跳过，FlashOnSmoke=false |
| mpu-experimental-app/20261027-v1/rejections.json | 七项在构建前拒绝，均无新build目录：四非F411、错误MpuCase、不适用审计Python及混合模式 |
| firmware-identity/20261027-184221-bddf9c | 49项PASS，含9个真实镜像、损坏/误选/重命名/只链接与离线flash拒绝；hardware_access=false |
| normal-elf.json / elf-equivalence.json | 两实际正常结构通过；全部九个新构建ELF与118对应候选相同，135输入一致 |
| 121双profile Q / H / 时钟检查 | 实际消费源163/132/4逐哈希复核无漂移，main均不在清单；复用Q各40/160、H405/391/Python80及17模式检查，未新执行 |

主main不在Q/H消费清单不代表其运行已经通过；本批对该入口的证据是实际编译/身份/向量/根和与已归档候选的字节比较，不是CPU执行。旧host联合失败、原失败ELF/日志/封存不改写。没有新独立调度或硬件操作，没有枚举探针、开串口、烧录或复位。

### 122.4 当前可用范围与剩余项

2.6仅在“允许F411显式实验构建”的范围签收；正式命令为build_board.ps1 -Board f411-nucleo -Mode protected-app。默认app/Bench不变，不支持配置仍拒绝，构建身份不是部署批准。正常固件实际非特权/私有域、完整资源/运行余量、协议/Fake Bridge/分类压力及F411性能/watchdog/故障/1小时负载仍待验收，N02-N25未关闭，只有N01关闭。

下一项为手册2.17：现有smoke/soak没有保护模式/构建来源约束，先扩展正式入口的mode/role7/不可变ELF/hash预检与无硬件正反例；不能用PONG或旧mpu-probe样本签正常APP。随后按原范围推进正常候选资源、每类10000次竞争和物理验收；不重复已交时钟、门槛裁决或旧静态根。实际硬件工作仍须当次板/探针/串口及运动设备断开确认，本批不提供批准。源/配置/九镜像/原日志及复核归runs/mpu-experimental-app/20261027-v1。

## 123. 正常APP镜像来源预检 2026-10-27

### 123.1 改动与设备边界

smoke/soak增加Mode app/protected-app及BuildMeta，共享app_test_image复用现有board profile和ELF解析。保护模式在任何串口/探针/下载/复位前要求F411成功构建、合法board/feature/target/chip/profile、同目录归档快照、源hash清单与实际ELF hash；现有解析器确保正常role7/variant0/flags3，不信文件名或回执自称。显式镜像允许字节相同副本，不允许不同镜像或可变target回退。原回执/源清单/ELF及复制文件保持只读lease，保护下载调用正式flash_board；来源、工具源码快照及未验收范围分列。

默认可信无镜像串口-only流程保留，来源not-verified；显式/待烧录镜像必须匹配所选板的app身份，Bench/无身份镜像不再冒充APP。可信soak原Chip覆盖和下载边界保留；保护配置拒绝其他Chip及RetryLimit>0，默认0以免不确定完成后重放副作用，可信默认2。健康未观测字段改null，零命令/命令失败/fault非零退出。未执行协议分支不因此取得验收；soak既有行噪声归一化、完整原始串口记录和Fake Bridge未知完成处理仍须专门核对。

### 123.2 离线执行与失败保留

最终runs/app-image-tests/20261027-192547-c7d40c：77/77项PowerShell检查、八个工具输入，completed=true。使用122九个真实构建及两个历史probe/只链接审计ELF；不新编译或运行这些镜像。覆盖可信五板/双profile相应输入、保护双profile、错误回执/类型/路径/哈希/来源、读lease/复制/释放/拒绝覆盖，以及真实错误角色字节即使改名并伪造成功回执仍由ELF拒绝。

实际smoke/soak CLI在子进程运行：负例必须先拒绝且没有设备stub访问；正例刻意在串口构造或正式flash调用前由stub失败，检查首设备动作、正式脚本路径、本次归档ELF及其hash。无伪造PONG/SerialPort对象或物理通过，protocol_executed/isolation_verified均false；正向CLI生成的未完成目录保留，不能作为smoke/soak通过。

191635的PS5 JSON数组展开错误、191652的收窄PATH缺git、191725的断点动作未阻止无效端口Open，以及192215的flash参数观察失败分别保留。早期Open因无效OFFLINE_FORBIDDEN端口名拒绝，没有实际COM设备打开；最终改为明确New-Object及命令stub，并加入可触达边界的正控制，不能沿用早期断点保护结论。191819、192000及192325是各自源码版本的中间通过，不替代最终八输入结果。所有阶段结果/源码/命令/原日志进入本批归档，不改写失败样本或记作内核缺陷。

### 123.3 复用与尚未验收

当前生产/构建135、完整Q每profile163、H132和时钟4输入逐哈希复核不变，相关旧样本仅复用，未重跑Q/H/native/多板或独立调度。正常release/debug仍为122的8E489359.../AC89ABDB...；本批没有探针枚举、真实串口打开、烧录或复位。归档与消费输入核对见runs/mpu-app-preflight/20261027-v1。

只退出2.17的来源预检工具子项，既不证明板上运行该镜像，也不验收任务实际权限/域、完整PSP/MSP资源、性能、watchdog、分类竞争或一小时负载。旧host联合FAIL及N02-N25保持。下一项按2.10列正常候选资源缺项，并核对协议原始记录/损坏行与Fake Bridge来源及未知完成重试；cnc_bridge/start_24h_soak仍非保护验收入口，不能据本次预检跳过完整原计划。

## 124. 正常固件图与两个基本PSP子范围 2026-10-27

### 124.1 实际输入与提取

对122正常release183517_ecf528/debug183647_23c1e4核对原135输入、ELF/map及role7/variant0/flags3，复制后保持原固件字节，未新构建或操作硬件。原有stack_audit.py在锁定Python/Capstone5.0.9/pyelftools0.33下提取实际正常21根，release245函数、debug3460函数；原命令/stdout/stderr、根/标签、图和来源均保存。两次提取及固定汇合执行成功，不计为42次CPU测试。

正常镜像不保留审计CORTEXOS_CONTEXT_LAYOUT/LAYOUT_RECORDS，自动context/PSP候选为空；编译模式改变Rust符号hash，旧具体地址/成本不能直接绑定。没有修改提取器或为适配它暗改业务。原审计135输入及六PSP/MSP合成只保留旧作用域，不作为正常完整资源证书。

### 124.2 新绑定子范围

| 正常证据 B | release | debug |
|---|---|---|
| Flash加载跨度 / 内核静态 | 137228 / 27872 | 392944 / 27996 |
| 14实际owner / 其他owner填充 | 25972 / 1900 | 25972 / 2024 |
| RX入口完整普通链 / 基本PSP | 352 / 428 | 1660 / 1736 |
| TX入口完整普通链 / 基本PSP | 136 / 212 | 1612 / 1688 |
| RX / TX静态差额，未接受 | 1588 / 1804 | 280 / 328 |

两profile在真实enter_static→worker的直调用上绑定五角色，对RX/TX保留普通callee逐函数核算并使用既有Thumb映射扫描，无FP/CONTROL写入；正常PendSV指令序列由既有具体检查器重放，基本合成仍max(72,普通+40+32+4)。2016 B可用已扣32 B guard，SVC的MSP不塞进PSP数值；这是冻结正常无FP配置/ABI前提下两个角色的静态子范围，不是运行峰值、实际调度/权限或接受余量。

五私有状态从正常ELF DWARF重新读取尺寸/对齐及CU/DIE，均匹配原状态账：8940/908/624/276/516 B，对齐4/4/4/4/2。14 owner逐当前符号校验尺寸、地址及不重叠，25972 B内含通道/副本/UART/等待/采样等原载荷及元数据，不重复累加。没有从类型匹配推导正常CPU已经初始化各域头/填充。

### 124.3 缺口及下一硬件批次

normal-resources.json按根列出函数/PC/原因。命令/健康/Sender/Idle的可达缺口release为8/5/16/1，debug为11/5/8/1；共同缺口重复出现在多个根，不能当独立bug总数。剩余表分派、格式化/回调、noreturn落空及跨栈写需要具体合同在正常字节重绑，不是溢出或内核缺陷证据；其他PSP、完整启动/Handler/MSP及真实余量保持未知，不填0或复制审计数字。

生产135、Q各163/H132/时钟4，以及123预检八输入逐hash复核不变，旧CPU/宿主/预检结果只复用未重跑。本批仅新执行两次图提取和一次固定汇合，没有native/多板/独立调度或硬件执行。原布局/栈/guard/容量/优先级/截止、host联合FAIL及仅N01关闭保持。

本次用户已在当前线程确认NUCLEO-F411RE/ST-Link/虚拟串口、运动设备断开，并允许后续烧录/复位/验收；原答复和范围记录hardware-authorization.json，本批仍离线。下一硬件批先核对实际当前设备身份，再用正常release的正式smoke/BuildMeta取得首启动和基础协议样本；依122有限实验前置，不以尚需测量的最终资源指标阻止首次取证，亦不豁免最终PSP/MSP/实际权限/性能/watchdog/故障/1小时。详见first-run-scope.md，首失败保留、不盲重试或整片擦除；旧Fake Bridge的CNC RX ACK混合/重试不能直接签保护业务通过。

证据归runs/mpu-normal-resource/20261027-v1和资源55；完整原生MPU/五任务APP目标未完成。

## 125. 已授权实机前置与SWD停止点 2026-10-27

### 125.1 授权及可确认身份

当前用户重新确认只有NUCLEO-F411RE/ST-Link/虚拟UART、运动设备断开，并允许后续烧录/复位/验收。124离线资源批已独立封存验证后，进入runs/mpu-normal-hil/20261027-v1，不改写其hardware_access=false范围。

probe-rs0.30.0实际识别唯一ST-Link V2-1 0483:374b:02290191523200213638414B，工具SHA256为8576A37FC7B1A8063176443AD5843B6DBDF25DA994C4D0149D2D7BEA4CA1B52D。Win32_SerialPort和Pnp父设备确认COM6属于USB同一序列号；COM10/11/12是蓝牙端点，不选用。.NET端口枚举重复出现COM6，不据数组第一项选端口。只枚举，未构造/打开串口。probe的dry-run/preset/erase-all等相关环境未设置。

### 125.2 实际失败及未执行项

| 实际命令 | 结果 | 含义 |
|---|---|---|
| info，显式F411/probe/SWD/100 kHz | 进程退出0，但正文目标探测失败、JtagNoDeviceConnected | 工具退出0不能视作实际目标识别PASS |
| 普通read b32 0xE0042000 1 | 退出1，设置100 kHz时JtagNoDeviceConnected | 未取得设备ID，目标身份门槛未满足 |
| 一次同地址read加connect-under-reset | 退出1，同类错误 | 是不同连接条件的有限诊断，不是重试相同条件直到PASS；实际NRST是否到达目标未知 |
| MPU_TYPE读取、实际芯片/MPU验证 | 未进入/未取得值 | 不能将缺失值记0或认为MPU不存在 |
| normal release flash/reset/capture/smoke | 未进入 | 没有烧录或协议/正常任务运行结果，不以预加载固件的PONG替代 |

读取DEV_ID的预期来自[ST RM0383](https://www.st.com/resource/zh/reference_manual/dm00119316.pdf)及[ST HAL/LL手册](https://www.st.com/resource/en/user_manual/dm00105879-description-of-stm32-hal-drivers-stmicroelectronics.pdf)，但本批没有读到该值，不声称已验证芯片。MPU_TYPE门槛取现有生产后端，而非软件模拟。原命令、开始/终止回执、stdout/stderr、枚举、工具hash和授权保留。

### 125.3 结论与后续

仅定位到ST-Link USB侧已存在、其与目标MCU的SWD连接未建立。供电、CN2、复位、当前目标状态或其他物理/调试因素尚未区分，不能断言跳线错误、芯片损坏、正常MPU故障或纯软件问题。已请求用户核对CN2两枚跳帽、目标供电/RESET并提供局部近照，不指导短接未知针脚。没有整片擦除或新固件写入；原始首次失败不覆盖，外部状态变化后才另建诊断样本。

本批没有生产/构建/模型/固件变化，135生产、Q/H/clock及来源预检消费输入复核复用未重跑。124正常图/owner及RX/TX条件基本PSP证据保持；完整PSP/MSP/实际权限/协议/Fake Bridge/分类压力/目标时延/watchdog/故障/1小时和host联合FAIL仍未签，只有N01关闭。硬件前置等待不代表整体目标已无可推进工作：下一离线包处理原始串口/损坏行、Fake Bridge来源、CNC RX ACK与未知完成，不用重复硬件失败代替推进。

## 126. 严格串口工具与正常APP首轮实机 2026-10-27

### 126.1 工具与离线范围

smoke/soak使用共享严格行检查：保护模式不裁剪空格或清除损坏字节，仅去最多一个终末CR；Latin-1解码保留高位字节供拒绝。serial.jsonl在校验前保存完整ReadLine值，区分tx-attempt/tx-written及回复归属，不是部分读/线路完整捕获。默认可信旧归一化/重试单独保留。

bridge增加同一Mode/BuildMeta/lease及工具快照，保护模式只允许PC Fake GRBL。标准.NET FIFO分别登记命令/CNC RX，异步CNCOUT/健康记录不完成ACK；STAT收齐三条有序合法行。单调PC截止在D拒绝、有界64个在途令牌不是原生容量；错误/未知完成停止，不盲重放。ERR outcome_unknown不证明没有副作用，尚未实现自动只读协调，不宣称恢复矩阵完整。

| 实际离线结果 | 范围 |
|---|---|
| app-protocol-tests/20261027-204603-2c340d：61/61、12输入、completed=true | 44纯工具/17真实CLI设备前控制；损坏行、原样记录、ACK双向归属、快照、截止/回绕序号/溢出/未知完成及可信兼容；不执行固件 |
| app-image-tests/20261027-204434-290217：77/77、9输入、completed=true | 当前smoke/soak来源/身份/lease/正式烧录边界与可信旧路径，所有设备动作明确stub |

203209-b4f5ff的只读Error变量冲突及203256-1f7786的cli内建别名冲突原样保留，是测试脚本失败而非内核缺陷；203331-563f27的61通过是中间版本，最后纠正旧LOAD幂等注释后另跑最终61，不改写历史输入。普通生产135、Q各163/H132/clock4逐hash复核复用，未新native构建、CPU或Rust宿主执行。

### 126.2 连接诊断与实际身份

用户补充“都正常”并提供当前NUCLEO-F411RE近照后，新建mpu-normal-hil/20261027-v2；保留125的v1全部失败。未发现PATH上的其他调试程序，随后找到既有Zephyr SDK OpenOCD0.12.0-g91bd278，未新安装工具。进程检查未见列举的调试器正在占用；不由此推断所有USB占用都被排除。

独立OpenOCD固定同一序列号，禁TCP服务和原配置写调试/时钟的examine/reset钩子，无显式halt/reset/erase/flash。100 kHz样本退出0、识别M4/电压3.276830 V但Unable to set adapter speed且无两项数据，不计身份通过。根据新速度错误证据，采用ST-Link驱动默认1800 kHz和显式read_memory标记，读到IDCODE=0x10006431、MPU_TYPE=0x00000800，电压3.271995 V；probe-rs0.30.0同速两次寄存器读取一致。DEV_ID低12位0x431为F411，MPU为8区，满足当前后端门槛。默认速度参照[OpenOCD源](https://github.com/openocd-org/openocd/blob/master/src/jtag/drivers/stlink_usb.c)，接口/复位语义参照[官方适配器文档](https://openocd.org/doc-release/html/Debug-Adapter-Configuration.html)和[复位配置](https://openocd.org/doc/html/Reset-Configuration.html)；本次读值来自保存的原始日志，不由文档代替。

当前唯一ST-Link序列号02290191523200213638414B及COM6 USB父设备重新核对一致。当前SWD链路已可用，原失败与100 kHz设置相关，但不是所有低速、所有固件版本或全部历史原因的唯一证明。没有要求用户短接未知针脚、升级探针固件、整片擦除或改保护位；未修改全局100 kHz默认，以下显式1800。

### 126.3 正常固件有限实机样本

依据当前已有的F411/运动设备断开/烧录复位授权，核对135输入、当前77工具输入、实际芯片/MPU/端点后，使用正式smoke/Flash/BuildMeta而非旁路刷写。release原归档ELF SHA256=8E4893596D4FED260F0593E8C9457618CB9B40CC51DCB8D7ACA9B6AC3CEE0295、role7/variant0/flags3；flash/20261027_204720_f411-nucleo下载并verify成功，serial先打开再单独复位捕获。

smoke/20261027_204718_a3d68a_f411-nucleo退出0，PING/ECHO/LED/PWM/STAT五项通过。boot_seen=true、task_banner_seen=false，启动含旧待发送内容与复位后banner混合；不能据banner证明执行镜像身份，也不回填task_banner为true。STAT只匹配前缀，样本wd=true/feeds12/hb5/stale0/stack_warn0不是全部任务/健康接受。LED/PWM返回OK不验证物理输出。

随后用同一正常固件及最终61工具输入，真实串口PC Fake GRBL/默认安全$I作业，保持原800 ms ACK、6000 ms运行窗口及单次尝试：bridge/20261027-204844-f98ad7退出0，11主机令牌/11完成/0待决，未poison或重放。三行最终快照state=completed、machine=idle、loading=0、runtime=online、link=bridge；lines/sent/acked=1/1/1，inflight/inflight_lines/errors/last_error=0。一次健康输出wd=true/feeds20/hb5/stale0/stack_warn0，采样known6/unknown0/stale0只是短样本。未连接真实GRBL/运动设备，未执行新故障固件或长稳。

来源和完整原始stdout/stderr、解码读行/写入/归属记录在runs/mpu-normal-hil/20261027-v2、smoke/flash/bridge目录，由runs/mpu-app-protocol/20261027-v1汇编封存。运行镜像认证、完整正常权限、PSP/MSP预算/实际余量、性能、分类10000竞争、watchdog/专用故障和1小时仍未签，host联合FAIL不因此关闭，只有N01关闭。下一包先冻结完整正常协议/健康断言及资源测量边界，再继续针对性取证，不重复未变构建或连接排查。

## 127. 完整STAT与正常健康短时观察 2026-10-27

### 127.1 实现与离线范围

在原soak增加显式FullHealth，仅protected-app/F411、STAT启用、至少15秒观察；原可信和基本路径不升级为完整验收。共享app_health校验固定字段/单位/布尔/u32，复用三行CNC解析的boolean报告形式；要求完整header、三CNC、六个不同TASK才完成。按正常优先级/可用栈几何绑定角色，不假定非Idle PID顺序；TASK记录分时取得，不做原子全系统快照或保护位推断。

唯一ECHO同步、固定15000 ms采样预热后接受观察；原1800 ms命令截止不变，主机单调时间在D拒绝，未知/缺失/重复/异常/到期不重放。周期健康、全六新鲜采样、心跳/缓存栈/每流计数前进均检查；忽略的diag/health_task只保留不计验证。流式完整stat_frames.jsonl，失败时会话已有内容和首错误写health_summary。

| 最终离线结果 | 范围 |
|---|---|
| app-health-tests/20261027-210830-dbe743：64/64、14绑定源 | 手写生产格式的纯解析/事务控制，含完整/坏字段、六角色、D-1/D/D+1、回绕/倒退/重复/未知、覆盖与feed冻结；非CPU |
| app-image-tests/20261027-210850-516f7d：81/81、11源 | 当前来源/lease及实际CLI设备前控制，新增FullHealth可信/无STAT/短时拒绝及正设备边界 |
| app-protocol-tests/20261027-210940-a5b7fe：61/61、12源 | 原bridge协议及CLI回归，numeric默认行为不变；不是新硬件作业 |

初健康工具210730-502d04的46项虽PASS，但手写首数组表达式折叠使15变异未执行，D-1函数起点也不正确；保留为覆盖不足样本，不据它签64项。最终增加数组计数及正确起点/回绕/缓存增大/PID变更控制。生产135、Q各163/H132/clock4源未变，按哈希复用，不重跑native/CPU/Rust宿主。

### 127.2 实际Flash校验与读回冲突

当次唯一授权探针/COM6父设备重新核对，未新烧录。probe-rs0.30.0 standalone verify打印Verification failed: contents do not match却退出0；[官方对应版本verify.rs](https://raw.githubusercontent.com/probe-rs/probe-rs/v0.30.0/probe-rs-tools/src/bin/probe-rs/cmd/verify.rs)确实对Mismatch仅打印后返回Ok，因此不以退出0签校验。其Flash小读全0，独立OpenOCD HLA却读到匹配的向量/role7身份、MPU_CTRL=5；不据任一小样本推断全镜像一致。

OpenOCD首dump_image退出1/空文件；首32位循环因Jim Tcl不支持min表达式而未读即停，修正语法另命名执行。运行中完整字读537块/137228 B，四段中仅text三个字不符，均0xF0042110；这是保留的不符样本，不判永久Flash损坏、唯一低功耗/传输原因或用预期字节补洞。

随后在独立有界调试卡暂设DBGMCU_APB1_FZ调试喂狗冻结、halt/wait，重新读同一整段；四个PT_LOAD的137228文件字节全部匹配8E4893596D4FED260F0593E8C9457618CB9B40CC51DCB8D7ACA9B6AC3CEE0295正常ELF，没有未比洞/BSS或运行RAM比较。冻结保存原0、恢复读0并resume，之后退出调试器；不将调试暂停算正常watchdog/性能。单字节变异控制退出1。原失败和所有读回独立保存，未重烧或升级探针，不将运行中失败改成PASS。

完整Flash一致证明该候选加载字节在暂停读回时相同，不是运行时完整镜像认证或全部MPU权限证明。两工具/运行状态冲突唯一根因未定，旧126的正式download/--verify退出0与其当时有限协议事实保留；本轮用新的整段独立一致样本满足观察前置，不依赖有歧义的standalone verify返回码。

### 127.3 正常60秒接受观察

同一已比较正常release，正式soak/20261027_212439_4fc7e3采用NoFlash、授权reset、FullHealth/StatEvery1/DurationSec60；接受区间不连接调试器或冻结看门狗。固定预热后负载及尾部61848 ms，222命令全部通过、零重试/失败，111完整STAT、13周期健康/13采样通过；boot_seen=true/task_banner_seen=false不回填成另一身份保证。

STAT uptime18683→79075、feeds74→315，周期uptime20042→80242、feeds80→320；live6/hb5，零stale/stack_warn、UART错误/恢复/溢出、命令/行/日志丢弃。CNC正常默认uart/disconnected/unknown、零作业/错误是此基本命令负载的预期，不是新Fake Bridge作业。全六缓存采样known6/unknown0/stale0，受生产10000 ms新鲜界约束。

最低缓存空闲字Idle108、命令722、RX408、TX458、健康764、Sender1736，对应观测使用B为80/1176/384/184/1008/1216，见资源56。不是最坏界、即时SP、完整基本/浮点现场或MSP观测；RX采样runtime0不能代替心跳/I/O证据解释为未运行。既有正常静态缺口和完整余量接受未被本负载消除。

证据归runs/mpu-normal-health/20261027-v1，原始serial.jsonl/session.log、111帧和健康摘要保留；当前工具/固件哈希及失败一并封存。完整业务容量/错误恢复/未知完成协调、实际权限、完整资源/分类压力/目标性能、watchdog拒绝/专用故障/1小时仍未签，host联合FAIL保持，只有N01关闭。下一包在同候选展开业务容量/恢复及完整资源测量，不再重复已交解析器或未变构建。

## 128. 正常双容量与明确拒绝后的新作业 2026-10-27

### 128.1 输入与工具边界

保持同一正常release 8E4893596D4FED260F0593E8C9457618CB9B40CC51DCB8D7ACA9B6AC3CEE0295及135生产源，无板级重编/新Flash/容量或调度修改。PC夹具导出器直接编译包含既有capacity_program.rs，并调用生产cnc_gcode预处理；导出128x8=1024 B和68x120+32=8192 B/69行，分别先耗尽不同界。G1仅为Fake-only测试数据，未连接运动设备。

既有bridge增加CapacityFixture：在设备前检查类型、数量/字节、规范ASCII/唯一性，持有lease并归档。四类明确业务拒绝只能绑定合法命令的当前令牌；默认ERR仍停，OutcomeUnknown/超时不是可期待成功。先确认bridge，再检查空作业、未装载写入、121字节行和满后额外一字节，验证前后快照不变；完整流送逐字/逐序比较，最后清空并完成新$I作业。非完整协议或未知结果协调。

初协议214904-b0c918为44通过/1失败、completed=false，期待数组拼接错误原样保留；85项214938-11075a先通过后进入v1。最终220355-656b6f为88/88、16绑定源，新增持久writer内容/AutoFlush/append/关闭/有界；其中编译一个PC夹具导出器、执行两次，并非88次固件。健康220405-5136d8为64/14，来源220410-7f40e8为81/11。135生产/Q各163/H132/clock4源复核复用，未重跑H/Q全套；127旧60秒实机按当时工具保留，本批未重跑它。

### 128.2 首失败与主机修正

v1及bridge/20261027-215449-c779a4中，128行、四明确拒绝及满后不变快照已观察，但流送第11输出附近触及主机800 ms截止：154登记/143完成/11待决，poisoned，未执行字节例或新作业恢复。这里未收到固件ERR outcome_unknown；是主机未及时观察到RX回复的未知结果，不能回填已完成。

时间线约80 ms/输出，独立原记录函数200条耗5959.9336 ms、最大单条266 ms。改为有界会话StreamWriter、逐条AutoFlush/不丢内容并清理释放，同200条283.0149 ms、最大107 ms；是主机基准，不是F411微秒/WCET。2500 ms被动排空没有任何写/复位，也未产生可靠迟到ACK归属；原失败不恢复。新增唯一ECHO边界使新复位前残留CNCOUT只记录不转发，不让旧序列污染新epoch；不是据此断言v1根因唯一。

新v2是明确复位/丢弃旧测试作业后的独立样本，不重放原未知请求。先核对同探针/COM6，再复用127的暂停读回/解码/ELF比较：137228 B/四段全部匹配，调试冻结原0恢复0并resume，之后接受区间无调试器。v2曾因原PnP查询尚未结束/输入缺失在设备前退出，等同句柄终结后继续，没有重启查询。ACK800/单次尝试/命令间隙120 ms、响应/RX间隙0、主窗10000/恢复6000均不改变。

### 128.3 两个完整实机结果

| 独立样本 | 容量及完整输出 | 完成及恢复 |
|---|---|---|
| v2 lines；bridge/20261027-220724-2bfa5d | 128行/1024 B，额外一字节job_full；前后13字段快照一致；128逐行载荷/发送/确认，零在途/错误 | 282/282回复、四明确业务拒绝、零待决；清空后新$I一行/2 B、1发送/1确认 |
| v2 bytes；bridge/20261027-220843-016011 | 69行/8192 B，额外一字节job_full；前后快照一致；69逐行载荷/发送/确认，零在途/错误 | 164/164回复、四拒绝/零待决；新$I一行/2 B、1发送/1确认 |

每例四拒绝分别为no_job/not_loading/line_too_long/job_full；两个不同容量共享wire错误名，判据是规范载荷几何/额外一字节和完整后续内容，不由错误字符串推断到底耗尽哪个界。完成回复计数包含明确拒绝，不等于业务成功数。总CNCOUT LINE分别129/70（含新作业），原容量作业和恢复作业快照分开；summary最后一行作业不是把128/69缩成1。健康背景原样记录但未作为本容量例的完整健康/资源接受。

结果支持主机记录开销为首失败的重要因素，不以新PASS改写v1或解释默认host联合FAIL。证据由runs/mpu-normal-capacity/20261027-v2封存，含v1失败、原始串口/命令/输出/夹具/编译器及固件hash、原样startup和新epoch。完整协议/暂停恢复中止/错误注入、未知协调、慢TX/并发公平/分类压力、实际权限/完整资源/目标性能/watchdog故障/1小时仍未签，仅N01关闭。下一包补剩余控制和资源，不再重做已证容量生成器或未变构建。

## 129. 正常确定性暂停恢复中止与GRBL错误 2026-10-27

### 129.1 冻结输入和工具

保持正常release 8E4893596D4FED260F0593E8C9457618CB9B40CC51DCB8D7ACA9B6AC3CEE0295、135生产源及原容量/优先级/栈/guard/等待契约，无新板级编译或Flash。现有cnc_bridge增加显式ControlFixture/ControlCase，仅protected-app/PC Fake，复用既有bridge_program.rs和生产预处理；32行各64字节，65字节wire行使最多一行在途。peer只控制响应可用时刻，不模拟Sender业务状态。

工作卡先冻结首行/暂停/错误/中止/恢复断言：ACK800、单次尝试、命令间隔120 ms、响应/RX间隔0、恢复6000 ms；暂停/Faulted及Idle静止至少500 ms。中止后注入两条Hold，必须在从主机发出ABORT起1000 ms内观察软复位，先验Aborting再给banner，不能靠超时fallback或先给banner掩盖中间态。未知完成/额外输出/不符停止、不重放。

app-protocol-tests/20261027-223215-4ea30c最终102/102、19消费源，原88保留，新增6个纯控制检查和8个真实CLI设备前拒绝/正边界；一个PC导出器编译/三次导出，不是102次固件执行。app-health-tests/220405-5136d8的64/14、app-image-tests/220410-7f40e8的81/11逐消费hash复核复用，未重跑。Q instruction双profile各40组160次/163源、H405执行391不同体/Python80及132源、clock17/4源同样复用；旧host联合FAIL未关闭，127的60秒健康未重跑。

### 129.2 两个独立实机场景

当前唯一授权ST-Link序列号02290191523200213638414B与COM6父设备再次一致。复用封存暂停字读/解码/比较器，完整137228 B/四PT_LOAD全部匹配同一ELF，调试冻结原0恢复0并resume、调试器退出后才开始串口接受。每例独立reset、唯一ECHO epoch，不将混合startup当当前业务证据；没有新烧录、升级探针或运动连接。

| 实际样本 | 受控业务和快照 | 计数及恢复 |
|---|---|---|
| bridge/20261027-224015-b88e6f，hold-abort | 首行未确认时Pause，确认后Hold sent1/acked1/零在途，500 ms静止；Resume后第2/3载荷精确，第三未确认时Abort；Aborting sent3/acked2/65 B/一行，banner后Idle运行计数归零、保留32行，再静止500 ms | 3作业输出、2成功终结响应、1显式取消；非查询RT顺序21/7E/21/18。63/63主机回复、零待决/意外拒绝，8检查快照；新$I完成1/1/零在途/错误0 |
| bridge/20261027-224050-8ad275，grbl-error | 首行收到error:7，Faulted sent1/acked1/零在途/errors1/last7，500 ms静止；Abort/两Hold/软复位，Aborting仍last7，banner后Idle运行计数清零、errors1/last0，再静止500 ms | 1作业输出、0成功/1错误终结响应、0取消；RT21/18。59/59回复、零待决/意外拒绝，7快照；新$I完成1/1/零在途，errors1/last0保持 |

从主机ABORT起至观察软复位分别273/266 ms，符合预先1000 ms界；这是串口/主机观察，不是F411执行时延或WCET。acked计终结响应、包含error；errors累计不因运行态重置和CLEAR归零，last_error重置为0。错误例最后completed/errors1不代表没有过错误，也不是MPU内存故障。背景健康原样保留，未作为本控制例的完整健康/资源验收。

### 129.3 范围与下一步

硬件及原始顺序复核归runs/mpu-normal-control/20261027-v1，包含源快照、夹具及工具hash、完整命令/原始serial/归属、独立Flash、两份control_summary。首封存后，执行入口0.5节的过时状态文字修正与封存并发，导致v1当前输入复核在TODO文档漂移处退出1；仅文档发生变化，不能签v1当前全部输入一致。保留v1原seal/快照和失败，在v2单独核对允许的文档更新、全部原产物与当前输入后封存；不重跑硬件或改写实机结果。原128首失败/容量及127健康保持，不借新功能解释host失败。

仅两个正常功能子范围通过，完整协议/未知完成协调、慢TX/并发公平/分类10000竞争、实际权限/完整PSP/MSP余量、目标性能/watchdog拒绝/故障/1小时和N02-N25未签；只有N01关闭。下一包优先补同一正常ELF的命令/健康/Sender/Idle及MSP资源绑定，逐根列已知/未知和最小后续检查，不重做未变工具或容量/控制夹具。

## 130. 正常六任务基本现场与支持MSP重绑 2026-10-27

### 130.1 输入和具体方法

使用124提取的正常release/debug原图及同一8E489359.../AC89ABDB... ELF/map，各135当前源核对。五任务、原64/8/56 KiB分区、栈/guard/容量/优先级/截止均不改，无新固件构建、H/Q全套或硬件访问。复用原具体读图、表/格式化、PendSV、普通成本及生命周期合成，不改通用分析器或自动图的未知值。

正常没有审计context/layout描述。角色/权限/guard/可用量只继承哈希不变的domain/image/boot源码策略约束，并核对实际正常私有类型；不把旧描述或地址塞入正常ELF，不据此签初始化CPU或实际权限。Rust符号hash变化及泛型同名通过完整DWARF类型/命名空间或实际worker边唯一绑定，保存generic-bindings.json；不靠大小或旧地址差选择目标。原具体生产点/格式化类型/接收者/编译指令合同仍逐项执行。

### 130.2 实际结果

| 条件静态上界 B | release | debug | 独立限制 |
|---|---|---|---|
| 基本PSP：Idle/RX/TX | 116 / 428 / 212 | 376 / 1736 / 1688 | 可用512/2016/2016；Idle只对正常空定时器队列 |
| 基本PSP：健康/命令/Sender | 1136 / 1216 / 1624 | 3712 / 3472 / 3952 | 可用4064/4064/8160，原guard已扣 |
| 条件运行MSP | 1800 | 5372 | 实际六Handler根、固定四位IRQ及故障重基支持模型 |
| 16阶段支持MSP合成 | 3828 | 7576 | 容量8192，差额4364/616尚未接受 |

基本合成max(72,普通+40+32+4)，实际可达普通代码无FP/CONTROL写；不推广任意任务/异常帧，SVC成本属于MSP。健康10格式点/72参数、命令25点/53参数、Sender default及:02X两选项域均在正常字节重验；不是通用格式描述符证明。完整分账/条件见资源57，原55的未知前沿是当时历史而非本轮结果。

正常release内联prepare_checked到run，500 B代码/56 B帧；旧审计单独函数不再保留。完整重扫两BASEPRI、所有20调用和SP写，保留现有检查器约束，首SVC父链从run起120 B而非旧112 B；正常16阶段上界由实际模型算为3828而不是3820。debug重复的两份掩码helper不猜旧地址身份，验证整个family的完整体并按实际BL配对is_active/eq，实际临界区窗口仍单独核对。真实Reset/向量/首SVC丢弃/故障重基与paint均重绑。

| 新执行的主机模型检查 | 结果 |
|---|---|
| direct/健康/命令/Sender拒绝 | 52 / 16 / 28 / 37，均通过 |
| Handler运行/启动拒绝 | 52 / 31，均通过 |
| 新泛型身份拒绝 / Sender正向控制 | 2 / 3，通过；合计218拒绝，不是218次CPU执行 |

六个正向审查阶段和六组既有拒绝套件均执行；另一次具体启动反汇编调查与汇合/泛型检查，无新CPU、Rust宿主全套、Q或F。初direct路径分隔符、首health同名泛型、两次startup的内联目标缺失/双份helper歧义，合计四失败原样保留；均为具体适配停止，不判内核缺陷、不放宽未知为零。成功后另建输出/源码快照，原图和ELF不改写。

### 130.3 当前接受范围

本批只退出实际正常六个基本PSP根和固定支持模型下MSP阶段的静态未绑定问题。原内核静态27872/27996 B、14 owner25972 B和五域容量保持，完整运行余量/PSP/MSP峰值、最大载荷/背压、支持IRQ/FP边界、目标时延、实际权限/分类压力/watchdog故障/1小时仍未签；旧host联合FAIL不关闭，仅N01关闭。

证据归runs/mpu-normal-bounds/20261027-v1，包含实际图/ELF/hash引用、阶段源码快照、四失败、全部原stdout/stderr、具体转换文本及218拒绝/3正向控制。初封存另因把复用清单的数字sources数量当哈希对象而在Count路径拒绝，未创建seal；原脚本/终结观察保持，改为明确结构类型/哈希形状筛选，不重跑模型或硬件。129原硬件控制、128容量、127健康及H/Q/clock按消费输入复核复用，未重跑；不能从本轮静态结果外推CPU权限或性能。下一包冻结正常/最大载荷/背压的PSP/MSP运行测量及余量裁决，直接复用本批根，不再循环静态格式化/夹具重建。

## 131. 正常release三负载PSP与MSP实机观测 2026-10-28

### 131.1 冻结契约与首失败

同一正常release8E4893596D4FED260F0593E8C9457618CB9B40CC51DCB8D7ACA9B6AC3CEE0295/135源，原预算/容量/优先级/截止不变，无新Flash或固件实现。本批固定正常60秒、满8192 B作业及NoReset后15秒、十窗四STAT响应放大三个负载；每请求1800 ms/原桥ACK800/单次尝试，未知结果不重放。只在已结束串口负载后暂停，原DebugFreeze0恢复0并resume，不将暂停计入正常时延/watchdog观察。

前置从正常DWARF读取真实Mutex/RefCell/State/Sample偏移，另确认汇编cookie四字节.uninit；初始st_size错误假设及PowerShell字面量AST提取失败原输入/工具观察保留，没有访问目标。20261027-v1的正常FullHealth60秒通过，但首RAM读器在get_reg xpsr处退出1：当前OpenOCD0.12.0实际名为xPSR，与新主线文档不同，未读取RAM、不得签资源。其原始stderr确认冻结0→0恢复/resume，没有固件错误或复位结论。依据[0.12.0官方源](https://raw.githubusercontent.com/openocd-org/openocd/v0.12.0/src/target/armv7m.c)只修寄存器拼写/规范化，新20261028-v1独立复位样本，不覆盖旧失败或改变期限/预算。

48个合成读取控制、15个四请求FIFO/完整STAT控制通过，均非CPU执行。覆盖两遍一致性/完整地址/数字/布尔、cookie/借用忙/缓存年龄与回绕、实际Thread/Handler寄存器口径、静态界/警戒以及原截止D拒绝。源与输入冻结后访问硬件；未改共享64健康/81来源/102协议工具，按消费源复用而非新重跑，H/Q/clock同理。

### 131.2 三个当前实机场景

当前唯一授权ST-Link及COM6父设备再次核对；暂停Flash四段137228 B全匹配同一候选，冻结恢复0/resume。以下串口接受区间没有调试器，LED/PWM返回不计物理输出验证，也未连接真实GRBL或运动设备。

| 正常固件场景 | 实际业务/观测 | 原始/缓存MSP |
|---|---|---|
| soak/20261028_000624_947acd，reset+FullHealth60 | 312/312命令、156完整STAT、13健康/13采样，负载/尾部61721 ms；零失败/重试/告警/丢弃 | 2768 B / 2768 B，缓存age21 tick、1968轮 |
| 满8192 B/69行PC Fake及新$I后，soak/20261028_000832_1cff63 NoReset+FullHealth15 | 原满作业完整输出/发送/确认、四明确拒绝、清空后$I完成；随后75/75命令、37完整STAT、3健康/3采样，16760 ms，全部保持completed单行状态 | 2768/2768 B，age10、1715轮 |
| pressure-20261028-000918-d372b7，reset+预热15秒 | 十窗每窗四个预登记STAT，40/40完整header/三CNC/六TASK，零待决；UART TX待发送峰值1018 B、命令队列峰值3 | 2768/2768 B，age32、623轮 |

每例已完成负载后，以实际正常DWARF定位缓存和七个固定栈区；逐区两遍共58192 B一致，借用标志0、cookie有效、observer_boundary=false。最后UART快照与暂停tick差5558/5715/4041均≤10000，原32位置步进缓存年龄合法；三例均一次取得，不触发预先限定的忙借用重采样。寄存器包括pc/MSP/PSP/CONTROL/xPSR，Handler的SPSEL0不是异常；没有扩大CPU映射或读用户传入地址。

六任务使用字节（基线/满字节作业后/响应放大）：Idle80/80/80、命令1176/1176/1176、RX384/384/384、TX184/184/184、健康1008/952/952、Sender1216/1440/1224；本批缓存与暂停原始前缀相同，详见资源58。不跨复位强行要求水位单调，也不将可用栈中的guard算两次。压力器复用正式完整STAT解析，每窗四个请求分别保存原始发出期限，不能收完首帧再给下一帧重置期限；背景健康不消费回复。它证明此响应放大负载有队列占用，不证明所有内部阻塞路径/FullHealth时长或分类10000次竞争。

### 131.3 范围与下一步

证据runs/mpu-normal-watermarks/20261028-v1包含旧v1失败/基线、当前三负载原始串口/命令/逐帧/两遍RAM词、DWARF/工具/ELF/源及时间关联。全程未新烧录或修改生产/构建代码；PSP/MSP使用只是历史canary与缓存观测，不是瞬时SP或最坏峰值，低于57节条件静态界也不自动签运行余量。

本批退出正常release这三个负载的PSP/MSP观测缺口，不退出完整2.10或N02-N25。debug实机/支持IRQ与FP边界、完整资源与余量裁决、实际权限/分类压力/日志公平、目标100us/100us/20ms、watchdog故障/1小时及旧host联合FAIL仍未签；只有N01关闭。下一卡直接作支持/余量与目标测量入口的有限裁决，不重跑已经交付的静态根/三个样本来代替缺项。

## 132. 正常配置的目标测量入口裁决 2026-10-28

### 132.1 输入与实际执行

同一正常双profile ELF/各135输入逐hash匹配，父证据为131封存5000545A4CCD7774834282177A226572F41F4C30D7013C84A41CB1B89DAA3195；无生产修改、新正常构建或硬件操作。新批次runs/mpu-measurement-entry/20261028-v1，不重跑130静态根、131三负载或旧协议场景。

12个纯控制覆盖代码/字面量分区、顺序/别名/冲突/缺映射、布尔/越界几何、空/截断Thumb解码及CPS/MSR/睡眠/SVC分类。实际正常可执行区按$t/$d全覆盖解码release41693/debug131567条，敏感指令要求唯一函数范围，保留原字节/地址/别名。这是指令清单，不是全路径/执行频率或WCET证明。

两profile普通CPS指令各2个，均在__cpsid/__cpsie；直接5个CPSID分别位于四个致命入口与MSP paint的拒绝分支。release BASEPRI两处在内联run、一处在首SVC；debug在set_mask和首SVC。普通FFI直接调用点release165/168、debug2/2，计数不要求相等，也不能用来推导动态嵌套次数。

另用当前arm-none-eabi-gcc及rust-lld汇编/链接两个独立对象，不是产品固件、不含向量/Reset，也未运行CPU。四个重定位实际检查：BL/尾跳到wrap，wrap的__real尾跳回原实现。工具二进制、参数、对象/ELF和日志归档。只退出链接机制是否可用的不确定性，未来完整测量ELF仍须逐调用/敏感指令核对，不能自动标linker_wrapping_validated。

### 132.2 裁决与拒绝外推

[目标测量契约v1](MPU_TARGET_TIMING_v1.md)记录当前正常域无FP授权、固定四位IRQ拓扑/不返回故障/无任意可信回调的支持条件；真实运行寄存器尚未本轮读取。当前TraceHook部分晚于就绪发布且只有tick，不能直接用于准确响应开始点；切换通知先于线程恢复，不能冒称首次线程指令。

资源消费原封存的130总账与131三摘要，确认三例MSP2768 B与release启动普通分配数值相同；包含启动的历史痕迹不能定位为独占运行峰值。新静态4096 B/新增支持链64 B仅为后续实现预算；算术筛查release Idle332/MSP4300 B，debug Idle72/RX216/MSP552 B，不是运行余量接受。

冻结正式独立身份、DWT/TIM2分工、完整SVC/外层PRIMASK端点、真实就绪epoch与两种响应指标、分库发布/计数/回绕/量化/未完成规则及受影响回归。ready→首合法SVC为晚于恢复的保守上界，不称精确唤醒延迟；任何长时间无标记/跨代/超龄均保留，不删慢样本变绿。100us/100us/20ms原门槛不变。

### 132.3 工具失败与剩余任务

初入口inspect.py遮蔽标准库inspect，capstone导入循环，未开始ELF检查；原源码及工具观察保存，没有另造原始stderr。改名后首runner打印12项成功，但未先持有Process Handle便WaitForExit/Refresh，ExitCode为null而拒绝继续，实际日志/结果保存。保留输入，改为同一Handle等待/明确终结码，新12项与双ELF退出0；不是内核错误、CPU失败或重启活进程。

旧H/Q/clock及102协议/64健康/81来源检查按消费源复核复用，未重新执行。仅本批有限入口/预算合同退出；测量模式/时基/统计尚未实现，完整资源/余量/debug实机、实际权限/FP矩阵/分类压力、目标微秒时延/watchdog故障/1小时及旧host联合FAIL仍未签，仅N01关闭。下一批直接实现契约8节，不重复清单或已交负载。

首封存因工作区内artifact限制拒绝已安装的外部gcc/lld路径而退出1、未生成seal，原脚本与终结观察保留。改为先核对原二进制hash、复制到本批tool-binaries后归档，不放宽工作区路径限制、不重跑控制或修改结果。

## 133. 计时纯核心与ARM对象几何 2026-10-28

### 133.1 实现与范围

新增src/task/timing_state.rs、host_tests/tests/timing_state.rs，正式run_host_tests消费列表补两文件。它是无unsafe/分配/寄存器的固定容量纯核心；尚未从task::mod/SVC/PendSV/BSP连接，未引入测量feature/固件身份/计数器，不把host通过当CPU隔离或性能通过。

SVC按29操作及未知拒绝分类返回/拒绝/阻塞；16桶只给分位区间，样本数为64位和，不以截断平均值签门槛。原始墙钟差值加量化上界与CPU周期向上换算取大，保留最大样本原始数；无效/过长/停止计数器/溢出不成为零延迟，故障粘滞。Stamp的实际扩展/校准/同boot可信性是后端前置，不由纯构造器证明。

mask每上下文独占，原PRIMASK位0开始、位1嵌套不重基；take_before_enable之后仍publishing，直到匹配样本提交才清除，防止CPSIE到发布之间被抢占形成假排空。原位错误/未登记/重复/旧样本明确拒绝且保留待决。核心自身不执行中断开关，也不证明汇编保存现场正确。

五角色保留queue_since/response_since，重新排队前未遇首SVC时合并旧response但每次选择仍独立记账。重复就绪不重基，超龄按原截止逐tick识别一次；代数严格递增、拒绝回绕，退役取消显式守恒。readiness分列排空、覆盖角色数及未完成；零样本或只覆盖一任务的排空不算完整性能。

### 133.2 实际检查

正式命令为run_host_tests.ps1 -StackAuditPython runs/tooling/stack-audit-py312/Scripts/python.exe。最终runs/host-tests/20261028-011825-29ec33退出0，Rust443执行/429不同名、134消费源，新增38项；Python80、零失败。前两版011140-ca380f及011623-b193b3分别434/441执行、29/36计时项，均通过；各旧核心/测试快照与原hash对应，不作为当前38项替代证据。本轮没有执行失败样本。

新检查覆盖16桶边界/分位区间、独立SVC类别、原始mask/嵌套/发布间隙、重入/重复/旧样本、单次饱和原子拒绝、CPU回绕/长跨度/量化边界、五角色重复/重新选择/超龄/取消/旧代数/未完成及两种固定种子轨迹。一个10000轮模型和一个10000事件独立参考时间线比较选择/响应计数和最大值；不是CPU完成竞争或适用分类10000次验收。

真实thumbv7em-none-eabihf no_std对象编译并读取ELF符号/编译器尺寸表：SVC库2424 B、每mask库112 B×6、Ready880 B，合计3976 B、对齐8。含mask活动/发布epoch和各库故障状态；仅余120 B给后续时钟/控制。该对象没有产品向量/Reset、不是正式固件、未执行CPU；没有据此签新增≤64 B驻留或完整4096 B探针状态。

### 133.3 证据和下一交付

证据runs/mpu-timing-core/20261028-v1包含当前/两前版输入绑定、正式H/Python日志与ARM对象/工具版本/hash/尺寸核对。原正常双ELF及其135输入未改，新纯模块不在旧消费集中；适用旧Q/clock/102/64/81按原消费源复核而未重跑，不把它们当新核心CPU证据。无native产品构建、Flash或硬件操作。

下一包直接接正式独立测量身份、可信时基和真实钩子及CPU回归，不重复纯模型/132清单或旧三负载。完整资源/余量/debug、实际权限/FP矩阵、分类竞争/目标100us/100us/20ms、watchdog故障/1小时及旧host联合FAIL仍未签，只有N01关闭；完整目标未完成。

## 134. 独立测量身份与可信计数器启动 2026-10-28

### 134.1 实现与限制

正式build_board新增F411-only protected-app-timing/feature mpu-timing，使用role8/variant0/flags7。与Bench/UART probe/MPU probe/两审计模式互斥，正常五worker、布局/栈/guard/容量/优先级/截止/服务授权和watchdog不变；不启用测试I/O。回执明确timing_stage=clock-startup-only/timing_verified=false；正常smoke/soak仍要求role7。

生产可信启动在任务发布前消费TIM2、调用架构DWT初始化，核对真实RCC、TIM2无IRQ/DMA/输出及Sleep门控和计数前进，保留64 B内核记录；错误停于发布前。不支持TIMPRE=1、未知HSE、改频或切源中间态，不猜频率、不软件模拟或降级。详见目标测量10节。当前没有运行期一致扩展时间戳、SVC/mask/ready统计钩子、停止/排空协议或实机频率/WFI校准，不宣称已测得性能。

### 134.2 实际离线结果

证据根runs/mpu-timing-clock/20261028-v1；正式编排offline-20261028-015118-3756ff。

| 本批实际执行 | 结果与范围 |
|---|---|
| 正式native构建 | 双测量/双正常及七兼容，共11；均编译、归档和身份检查通过，不是CPU运行 |
| 非法配置拒绝 | 四非F411 timing、错误MpuCase、五种Cargo混合模式共10；均在预期配置边界拒绝 |
| ELF身份/来源 | firmware-identity/20261028-015449-b04617共55检查；app-image-tests/20261028-015505-1324d6共89，包含实际双测量改名/伪回执和两个CLI设备前拒绝；无设备访问 |
| 协议/健康/时钟工具 | app-protocol-tests/20261028-015652-11b35f为102、app-health-tests/20261028-015808-1a8a56为64、qemu-clock-tests/20261028-015814-8fd4b6为17；零失败，无实机协议/计时执行 |
| 全宿主 | host-tests/20261028-015816-d32f8e：460执行/446不同名、136输入；新增17配置/轮询检查，原38纯统计保持；Python80通过 |
| 带特征启动host doubles | host-tests/20261028-015915-a44dc2独立10项，包含计时失败不配置SysTick/不发布；其中既有9项在另一特征配置重验，不当10个全新独立测试体 |
| QEMU instruction debug | qemu-mpu/20261028-014737-7229c7：40组160次通过，保留基本/扩展现场、阻塞恢复/域/IRQ等原范围；未启用测量feature，不证明F411时基 |
| QEMU instruction release | qemu-mpu/20261028-020147-fe9dec：40组160次通过，163输入；与debug分别验收，未启用测量feature，不提供F411性能证据 |

本批QEMU遇到共享源码mpu-timing的check-cfg未声明警告，分支实际未启用；原始编译警告保留，不以它声称计时配置已经CPU验收。后续实际钩子CPU包须显式处理该测试配置边界。

### 134.3 二进制、资源与证据

双测量ELF分别87F4A3C3FBF54213469E66FC0BDC2E200AAD45A2B92C817112C3B47DDEF48236和E1C9631EA085145AD1FE3BC17A6435E4075B33836CEFF639338741C4FAF9815C。Flash138464/400488 B、内核静态27936/28060 B；CORTEXOS_TIMING_CLOCK均64 B且在内核RAM，正常及七兼容镜像均无该符号。原纯统计3976 B尚未接入，4040 B合计只是下界、仅余56 B，完整4096/新增驻留64 B和测量PSP/MSP未签。

双正常ELF重生成为DE55BA125E4E19F875F721E3B625A3B2A47CDE6ADD6C6CC10E9EBCC9E1DEFDAC与8C0F3F2B2D85898DB97E217741D066C0ED0D1E4080CBEE8845EBBB105EF5F945；Flash/内核静态仍137228/27872及392944/27996 B。与旧镜像逐ALLOC及PT_LOAD地址/字节比较，release全部相同，debug仅.rodata不同，.text/.data等一致；debug不能不审查数据依赖就套用旧调用图，不以相同段大小代替比较。实际比较与各source清单由最终audit.json记录，旧实机不改写为测量镜像运行。

首离线编排因PS别名优先解析Get-Process而在任何新build前失败，原脚本/result保留offline-20261028-015055-8b21e6；更名Invoke-Script后新run完成。首次审计在仍活编排未写result.json时误调用而FileNotFound，未生成审计结果，也未重启原作业；tool-observations保留。两项均非固件故障，原始固件失败不改写。

本包仅交独立身份、可信时基启动代码及离线边界，不访问硬件、不关闭N。下一卡直接接一致扩展运行时基和SVC/mask/ready钩子、结束协议，验证完整4096/64 B和CPU回归后再当次核对F411设备进行校准；不重做身份/纯模型/旧三负载。完整资源/余量/debug、实际权限/FP、分类压力/100us/100us/20ms/watchdog故障/1小时和旧host联合FAIL均保持，只有N01关闭。

## 135. 可抢占运行时基与真实异常组件测试 2026-10-28

### 135.1 实现范围

在role8增加12 B原子Clock及4 B真实源地址，可信BSP安装实际TIM2 CNT，SysTick经平台门面核验RCC/TIM2/DWT和门控/冻结条件并维护锚点。时基接口按Start/End夹取保留抢占延长，无运行期锁、CAS或重试；写者完成及初始化发布不能清除失败。详细算法、服务间隔和独立长停顿界见目标测量11节。回执阶段改为runtime-clock-no-metric-hooks；三个统计钩子和窗口/排空尚未接入，没有F411校准或性能声明。

### 135.2 实际执行

证据runs/mpu-timing-epoch/20261028-v1，正式编排offline-20261028-025337-3ae748。

| 范围 | 实际结果及限制 |
|---|---|
| 完整H | host-tests/20261028-024239-ada2db：479执行/465不同名，138输入，新增19时基测试，Python80通过 |
| 时基H | 19项含前后夹取、两种抢占、停止/陈旧/中断/回绕/耗尽、初始化/写者不可复活；7200000次检查点的两小时逻辑轨迹跨一次完整32位回绕，不是两小时实机/长稳或完成竞争 |
| 正式native | 双测量/双正常、F411可信release APP和Bench共6构建通过；其余四板本轮未重跑，不把134的七兼容当本轮全部构建 |
| 身份/来源/时钟工具 | firmware-identity/20261028-025455-2a144c：50；app-image-tests/20261028-025509-d91a0c：79；qemu-clock-tests/20261028-025641-fd1388：17，全通过；数量较134减少来自本轮选择六个F411镜像，不是删除断言 |
| 独立启动H | host-tests/20261028-025642-1c3982：10项通过；host doubles，不证明硬件计数器 |
| Q debug/release | qemu-mpu/20261028-024928-c04c2e及025347-0058a8，各5组6次/165输入通过：timing-epoch、core、protected-startup仅0/6、msp-watermark、fp-context；未重跑完整默认矩阵 |
| 既有工具复核 | 102协议/64健康的当前输入hash与134封存匹配，仅复用未重跑，无新串口或Fake Bridge执行 |

新增timing-epoch独立组件以同一Clock和可信测试I/O运行真实SysTick/SVC：4次SysTick、一次在SysTick写者暂停时的SVC读者；另有Thread读者被SysTick写者抢占、32位回绕和陈旧拒绝。精确输出reader1048578、writer1048580、wrapped4294967299和target_timing=false。此二进制未启用MPU，不能作为真实内存隔离或DWT/TIM2测试；旧真实MPU场景仍分别验收，不软件模拟其权限。默认入口新增此组后为41组/161次，本轮只执行所列5组/6次，不能拼成当前全量PASS。Q check-cfg显式认识但不启用产品mpu-timing，原警告已消除。

### 135.3 资源与失败保存

双测量ELF为F851D4DA3D62AE96FE0C2F30145242BCD863DB9AA7A418AAF475CA284C330CD4与B631247E696C75BEEF7E08C6A191C549BB7A45EB495B32C82514ED43891EAAFA；Flash138952/403412 B、内核静态27952/28076 B。64/12/4 B三个记录符号均在内核RAM，非测量镜像均无这些符号。3976+80=4056 B仍只是完整探针下界；新增驻留栈和剩40 B是否足够尚未签，不扩大预算。正常release全部ALLOC/PT_LOAD与134相同，debug仅.rodata变化，不能据段大小直接签新测量预算。

首H runs/host-tests/20261028-023725-b3cb7d在时基组16通过/1失败，原错误要求Interrupted，而刺激在第一次墙钟读前已触发Gap。原源码/日志保留initial目录及正式run；新测试精确要求Gap，另增加墙钟夹取间的多锚点Interrupted独立拒绝，不放宽为任意错误。同时审查补强写者及初始化发布后的阶段检查，防止覆盖抢占方失败；新19项和CPU验证采用当前源码。首次中间native和单组Q样本保留，不作为最终来源匹配证据。

最终audit.json复核当前输入/原失败快照、实际ELF及精确父依赖；父封存以hash引用，不递归声称全祖先审计或N25验收。无硬件访问。下一包直接接SVC/mask/真实ready及窗口、发布/排空和完整4096/64 B/CPU验证，再实机校准；不重做时钟组件。实际权限/完整FP、资源/debug余量、分类压力、100us/100us/20ms、watchdog故障/1小时及旧host联合FAIL保持，只有N01关闭。

## 136. 实验测量钩子与debug资源失败 2026-10-28

### 136.1 实现边界

role8接普通SVC、原就绪队列端点和链接级CPSID/CPSIE观察，增加32 B窗口；首启动SVC单独处理。按context独占库，不并发借用聚合统计；截止后停止新epoch、保留已有写者与待响应，排空或失败后冻结。完整契约取目标测量第12节，代码仍为metric-hooks-experimental-unvalidated，不改业务、静态授权、容量、调度/截止或原栈/映射。

### 136.2 当前消费源匹配的执行

| 范围 | 结果与限制 |
|---|---|
| 完整H：host-tests/20261028-040807-cc3f94 | 493执行/479不同名、140输入，新增14窗口边界；Python80通过。不是CPU/物理时延 |
| 独立测量启动H：040936-b9a415 | 10项通过，含窗口先于五镜像注册；host doubles |
| F411正式构建 | 双测量/双正常四项通过；测量内核静态31968/32092 B，正常27872/27996 B；其他板/Bench未重跑 |
| 非测量Q instruction：041225-0b52d9 / 041350-363a4a | debug/release各4组5次、171输入：core、protected-startup仅0/6、FP、MSP通过；不是默认41组161次全量，也不是钩子FP验证 |
| 测量Q release：041140-65888c | 真实MPU/五个生产worker、正常授权/16步协议通过；456 SVC、70阻塞、4320 mask，83发布/83选择、83响应起始/83完成，零待决、五角色、守恒，invalid=false |
| 测量Q debug：040203-0e47d9 | 同源启动0失败，未完成协议/窗口；测试失败陷阱定位sender_worker.rs:118的服务错误退出。不能签双profile测量功能 |

Q测量明确使用可信测试序列和10000序列单位窗口，而不是DWT/TIM2或微秒；权限仍由真实MPU执行。产品main拒绝该测试cfg，无软件权限模拟。首次SysTick额外检查嵌套free保留原PRIMASK和已挂起PendSV。当前debug失败与release通过均逐171消费源hash匹配，不靠重跑到绿；所有测量功能结果均不能推导100us/100us/20ms。

### 136.3 资源拒绝与根因范围

七计时符号4088 B，两个测量ELF相对正常内核静态净增均4096 B，已经包含8 B净对齐影响。debug native mask before/begin/take/end局部帧分别88/88/160/200 B，另有24 B包装和更深调用；已足以否定新增链64 B，不等于取得完整图上界。原分析器保持未解析边，不把未知成本写0；完整预算/运行余量拒绝签收。

原debug故障先显示Sender服务错误，随后非特权panic访问可信诊断latch导致二次MemFault；固定失败陷阱只属于Q夹具，不放入产品或正常服务。带临时错误输出的040313-089389另观察到RpcAccept Denied；未把此输出反填原样本，也未断定原授权策略本身有缺陷。Idle512 B PSP与下邻SERVICES的栈破坏风险优先调查，但唯一根因尚未证明。不得以扩大Idle/arena/MSP、关闭mask观测或只保留release解决验收。

### 136.4 归档和后续边界

证据runs/mpu-timing-hooks/20261028-v1：audit_hooks.py/facts.json、双profile原生ELF与debug图、当前源快照、正式H/Q/build原始产物与哈希，父引用为135的精确seal，不声明递归祖先/N25审计。初审计驱动inspect.py遮蔽标准库的失败脚本保留initial；修正命名后重新执行，非内核故障。

Q 035523-cfb6b3、035611-72f2aa、035757-5c7915的编译/Flash失败保留；仅对本次固定正常场景去除不适用的替代测试peer引用，不扩大512 KiB Flash或删除16步协议。035846-6ef5c4/040036-d0c952的二次panic故障及040121-500710的中间诊断、035640-165baf中间release通过均保留，不冒充最终输入结果。

本轮未访问探针/串口或烧录；已确认资源失败的测量版本不进入实机验收。下一卡先修真实钩子调用链成本和定位debug首错误，再重新执行双profile端点/掩码/排空/覆盖与预算。实际权限/完整FP、分类压力、物理校准/时延、watchdog故障/1小时及旧host联合FAIL仍未签；最终1.2完整范围不变，仅N01关闭。
## 137. 后端独立优化与debug功能恢复 2026-10-28

### 137.1 实现与范围

可选timing_runtime包只对观察后端固定dev优化，业务/调度不改profile。SVC起点与报告留原32 B窗口，以二参C分派和裸桥避免大父帧；mask起点留bank，End采集/提交分开。时基32位比较后合成选定端点，空/未对齐源明确失败；样本计数饱和规则、业务/授权/容量/栈/guard/截止均不变。详细边界见目标测量13/资源64。

### 137.2 最终执行与可复用范围

| 范围 | 实际结果 |
|---|---|
| host-tests/20261028-055559-e75cb2 | 505执行/491不同名、140输入/Python80通过；较136新增12检查。5000等价序列/72000字序比较是纯逻辑，不算完成竞争或物理时间 |
| 独立启动H：055614-96c973 | 10项host doubles通过 |
| 正常/测量native | 双profile四构建通过；SHA/静态数取facts.json；其他板/Bench未重跑 |
| 非测量完整Q：051427-b39754 / 052629-c0eb2a | instruction两profile各41组161次/174输入通过。随后只改被cfg排除的timing_state.rs与timing_fixture.rs，按不变feature/源守卫及所有实际ELF无后端/夹具符号证明复核复用，未重跑完整矩阵；旧输入hash不改写 |
| 测量Q：055720-434e72 / 055755-6ddf15 | 两profile各启动0/6两次、174当前输入匹配，通过原16步/五角色/冻结/零待决/守恒；正常489 SVC/76阻塞/4218 mask与90发布/选择/响应起始/完成；pending512/78/4220，97发布/选择、96响应起始/完成（合并一次） |
| 测量缓存栈 gate | 两场debug最小69字、release108字，均大于64；只读缓存，full_scans=0。不是即时SP/完整最坏峰值 |
| 原调度 | qemu-scheduler的两profilecontract各13确定性+1真实闭环，contract_gaps=0；保留12个未知mpu-timing cfg警告，不称无警告 |
| 假计数源产品拒绝 | negative-test-io记录cargo check非0及指定E0080断言；构建前拒绝依赖test-io，不访问硬件 |

测量CPU仍是真实MPU加明确测试计数序列/缩短窗口，不证明DWT/TIM2、微秒或完整FP/权限验收。SVC外部协议不变，内部显式C ABI的非测量影响由完整基本/扩展帧、IRQ、服务及调度回归分别覆盖。

### 137.3 资源与失败保留

当前mask包装链debug56/56、release56/60 B，均含24 B包装且零未知边。SVC begin/end子链32/40与32/44 B；但debug tick/selected/valid_svc仍104/96/88 B，完整新增64 B明确未过。release tick已内联，SVC整体图仍有debug5/release1个未知点；不能填0或用Q水位签原生资源。七符号4088 B，静态净增release4096/debug4092 B。

043246-680091/043629-f11fb6保留授权丢失诊断；只读PSP探针点仍在Idle内，不宣称捕获了破坏首写点。043917-4b2129/044345-be5047保留中间警戒；后端/接口收敛后不再复现业务退出。054206-8daaa1保留因新测试误用整栈扫描导致full_scans=6的失败，改只读缓存而不放宽原零扫描断言。050920-af8dfd保留u32类型推断编译失败，051013-1d29b9保留等价测试包含零周期但继续复用未完成bank的夹具错误；分别显式类型、正周期序列并保留独立坏时钟测试。初源/哈希和日志归initial，未覆盖原失败。

还保留release LTO外提Result闭包造成mask链128 B的中间ELF/图；改为显式内层记录后重新四构建、H与测量Q。旧完整非测量Q仅作上述排除证明的有限复用，不伪造当前全部输入相等。

### 137.4 结论

证据runs/mpu-timing-stack/20261028-v1。父seal只按精确hash引用，不递归声明祖先/N25审计。全程无探针/串口/烧录；debug功能恢复和mask子链收敛不是完整测量交付。下一卡仅缩三条debug链并核父链/SVC未知边，随后才校准。完整1.2、实际权限/FP、分类压力、目标时延、watchdog故障/1小时与旧host联合FAIL均保持，仅N01关闭。

## 138. 就绪观察分段与两条子链收敛 2026-10-28

### 138.1 交付与输入

先封存137：317当前输入、1799产物，seal SHA为470A3B9CA087EE84A85CDE683D92E77AFA410B617C7CC3516D7F68DC1EC19C2A。本轮只改timing_runtime/engine.rs和timing_state.rs的生产输入：End捕获与统计尾阶段隔离，tick分段；截止以u32位图暂存后事务提交，保留checked_add和错误顺序。正常配置/ABI/业务/布局/guard/优先级/截止不变。

### 138.2 当前实际执行

| 范围 | 结果与边界 |
|---|---|
| H：host-tests/20261028-063102-c4b57c | 507执行/493不同名、140输入/Python80通过；新增1024种只读状态和2048种截止事务的两项纯参考检查，不算CPU压力或完成竞争 |
| 启动H：063255-39b9ec | 10项host doubles通过 |
| 四个native | timing debug063001_5575aa、release063031_1f1e47；正常debug063112_c08dbe、release063148_15e084通过；实际完整目录、SHA和静态数见facts.json |
| 测量Q：063052-5f78e7 / 063138-0be848 | 两profile各protected-startup的0/6两次，174当前输入匹配通过；真实MPU/生产五worker/既有pending、16步业务/五角色/冻结/守恒/零待决/full_scans=0 |
| 功能计数 | 两profile正常489 SVC/76阻塞/4218 mask、90发布/选择/响应起始/完成；pending512/78/4220、97发布/选择与96响应起始/完成，合并1次；invalid=false |
| 缓存栈检查 | debug69字/release108字，均>64、无警戒；不是即时SP或完整原生最坏界，MSP缓存7284/3536 B也非整体接受证据 |
| 非测量完整Q复用 | 保留051427-b39754/052629-c0eb2a双profile各41组161次原执行；当前仅timing_state.rs、timing_runtime/engine.rs和timing_fixture.rs三个未编译输入不同，cfg/其他源及全部实际ELF无后端/夹具符号重新核对。本轮未重跑，不称174输入全部相同 |
| 未重跑范围 | 原调度contract13+1两profile及12个cfg警告保留137范围；多板/Bench、身份/协议/来源工具和产品test-io负向检查未重跑；不拼为本轮全量PASS |

Q计数源仍为trusted-test-io，target_timing=false；真实MPU不被软件替代，但不证明DWT/TIM2、物理微秒、完整权限/FP或F411运行。

### 138.3 当前资源与撤回候选

debug selected/valid_svc从96/88降到56/56 B，两profile均零未知边；release由36/32增至56/56 B，不宣称速度改进。mask仍debug56/56、release56/60 B，含24 B包装。tick由104降到96 B：捕获48、截止60、窗口80+16 B，尾阶段不叠加但窗口仍超64。release tick仍须实际内联父链核对，SVC整图未知仍5/1处；完整新增预算明确拒绝签收。

七符号4088 B、内核静态净增debug4092/release4096 B；正常两ELF所有ALLOC与137地址/尺寸/内容相同，不据此继承完整资源验收。保留中间采集tick128、分段120、分族求和104/112和size优化mask292 B的构建/图，未执行为功能通过；最终撤回更小优化级别和分族只读算法，两个Manifest恢复3、只读守恒保持原式。中间current-*图不是最终图，以facts绑定的final-*为准。

### 138.4 剩余交付

证据runs/mpu-timing-ready/20261028-v1；父seal按精确hash引用，不递归签祖先/N25。本轮无硬件访问，下一卡只处理debug窗口96 B及其后实际父链/release内联/SVC未知边，不重做捕获/截止/时基/身份。完整1.2、分类压力/权限/FP、物理校准及100us/20ms、正常watchdog故障与1小时、旧host联合FAIL继续未关闭，仅N01关闭。

## 139. 守恒残量与有限观察子链上限 2026-10-28

### 139.1 实现与当前输入

仅改变timing_state.rs和timing_window.rs两个生产输入。只读守恒改为受检残量，保留完整u64 count接口与所有实际计数的饱和规则；窗口公开service协议不变，内部三态与参数排列避免额外出参区。没有新增静态状态、寄存器访问、业务回调或权限，五任务/布局/栈/guard/容量/截止/profile不变。

父138 seal为CC554FCA9E4CD3462F7767A523B84F5D8BC1EA458BF099135294EEC2DC9C359C，仅按精确hash引用，不递归签祖先/N25。当前证据在runs/mpu-timing-conservation/20261028-v1，源/ELF/图绑定取facts.json；accepted-*是有限子链图，不代表完整资源通过。

### 139.2 实际验证

| 范围 | 结果与限制 |
|---|---|
| H：065105-2059b4 | 511执行/497不同名、140输入/Python80通过；新增两项残量边界/宽参考与两项窗口分类/原协议参考检查。32分类、3240窗口配置各两次调用、36个桶总计边界组合及1728平衡比较均为纯模型，不算真实CPU竞争或实机时间 |
| 独立启动H：065408-3c638c | 10项host doubles通过 |
| 四个native | timing debug065006_551b65、release065151_791394，正常debug065116_002f53、release065212_be3187通过；完整目录/SHA/静态数见facts.json |
| 测量Q：065202-e6dd7d / 065358-e2dff3 | 两profile各正常0/待决6两次，174当前输入匹配通过；真实MPU/生产五worker、原16步/五角色/冻结/守恒/零待决/full_scans=0及既有PendSV保留 |
| 计数与缓存 | 正常489 SVC/76阻塞/4218 mask、90发布/选择/响应起始/完成；pending512/78/4220、97发布/选择与96起始/完成、合并1次。invalid=false；缓存最小debug69/release108字无警戒，MSP缓存7284/3560 B，不是原生最坏界 |
| 原完整非测量Q | 保留051427-b39754/052629-c0eb2a各41组161次原执行；当前四个被排除的测量源state/window/engine/fixture变化，经cfg、其余输入及所有实际ELF无后端/夹具符号复核复用，本轮未重跑，不称174当前hash全部相同 |
| 未重跑 | 原调度contract13+1与12个cfg警告、多板/Bench、身份/来源/协议/健康工具及产品test-io负向检查保留原范围，不拼本轮全量PASS |

Q仍明确trusted-test-io、target_timing=false，真实MPU不被软件模拟；不证明DWT/TIM2、物理微秒、完整FP/权限或F411性能。

### 139.3 子链与父帧对照

debug tick由96降至64 B，selected/valid_svc两profile56/56 B；mask仍debug56/56、release56/60 B。当前所有可解析独立观察子链均<=64 B。release无独立tick_masked，后端tick_at普通子链60 B只覆盖该后端，未将调用者内联捕获算0。SVC完整图仍有debug5/release1处未知。

新增normal-debug实际12根图，与当前Time图按ELF绑定。push局部96->144、pop72->96、tick闭包128->128、dispatch288->312 B，正常SVC包装16 B、测量分派桥8 B。选定帧组合筛查96/80/64/72 B不能直接当完整峰值差或溢出证明；还缺原路径竞争峰值、调用前缀、祖先及未解边合成，完整新增64 B预算未签。不能因子链全过提前校准，也不能仅凭筛查盲目重构。

七状态符号4088 B、净增debug4092/release4096 B，正常两ELF全部ALLOC与138相同；不继承完整资源接受。初两种72 B布局/中间功能样本及原构建/源hash/图保留，最终用紧凑三态在u64时间前的内部调用排列收敛到64 B，未放宽限制。

### 139.4 后续与结论

下一卡仅绑定当前实际父链/原有子链峰值/支持前缀和release内联捕获/SVC未知边；已有有限子链不重复开发。必要实现变更以完整路径证据为依据，不按选定父帧筛查代替峰值比较。全程无硬件访问；完整1.2、权限/FP/分类压力、物理校准与100us/20ms、watchdog故障/1小时及旧host联合FAIL未关闭，仅N01关闭。

## 140. 当前运行父链与异常支持阶段重绑 2026-10-28

### 140.1 实际输入与方法

本批无生产源/构建修改、无新H/Q/固件/硬件执行。使用139四个既有正常/测量ELF及其当前消费源；父seal EEC1D7770D1CB442868BF1319B4C7BD684037DF3E58BD8F0C51AD9C68D6AAEF5，父当前完整性验证在修改本批文档前执行通过，不递归签祖先/N25。四镜像SHA分别为正常debug67E66C3ACA7758FED9D2C91F26A631697028CE9791F493279938A14B688C171F、测量debug0A617F62FC97125448E8240451B28A52274B9F9D19FAAEF3D6ECD322A1B501D4、正常releaseE9969561682D4F09F4A245AD9B4B67C0486620E3510648EA3090A02B0E1CF77D、测量releaseFDA87385C810A0311AE06DCA92D8DAB8CD78D7D9F496E6017B1292C54CBBBF63。

复用既有具体原子Ordering、枚举CFG、noreturn和fresh-init/no-TraceHook检查方法；每个合同在当前完整类型/DWARF、实际表/前缀/SP及所有普通调用边重验，不用旧地址、同名或相同尺寸直接签收。正常release新增原始图；原debug5/release1未知标记保持，完成合同的派生副本与原图分开，不填0。静态上界相减不声称逐动态路径或真实峰值差。

release测量C入口不再内联dispatch，新增具体两表合同，Operation生产者全体66 B受检，第一表覆盖1..29及240拒绝目标；权限后第二表收费全部29生产操作。自动图停在第一表，第二张TBH按当前代码/完整ELF映射边界显式发现后才重建。RpcAccept的新96 B帧/766 B体及实际Result<(),RpcError>生产者重新验证，不套旧104/794 B合同。

### 140.2 普通根与支持运行包络

| 实际普通上界，正常 -> 测量 B | debug | release |
|---|---:|---:|
| SVC C入口 | 5040 -> 5056 | 1468 -> 1484 |
| SysTick | 1888 -> 1888 | 620 -> 668 |
| USART1 / USART2 | 2032 -> 2032 | 604 -> 604 |
| switch_context，不含PendSV手动8 B | 764 -> 764 | 136 -> 200 |
| 致命诊断C根 | 1364 -> 1364 | 148 -> 148 |

debug ready_push_back188->236 B、ready_pop_highest276->300 B，差48/24 B；不是旧选定帧筛查96/80 B。SVC两个profile差16 B；release SysTick/切换差48/64 B已包含内联捕获。原路径竞争峰值保留，未盲目修改内核。

四ELF的实际PendSV/向量/基本与扩展软件现场、SVC尾、四故障捕获与重基、NMI及SysTick/UART向量重新检查。沿生产4位优先级/PRIGROUP0、SVC/UART0、SysTick/PendSV240的既有支持合同，九正常链加致命重基共十阶段逐项合成；每项上界差<=64 B，运行包络debug5372->5388、release1800->1816 B。嵌套硬件108 B和致命前332/后224 B沿原架构模型；不是新的CPU嵌套、任意初始配置、FP矩阵或运行余量验收。

### 140.3 执行与拒绝控制

最终离线collect.ps1四入口退出0，各有命令/源码hash/起止/原始stdout和空stderr：queue30、debug runtime124、release runtime44、entries32次模型拒绝执行。套件有重复函数/刺激，不相加为不同CPU测试。覆盖旧合同前缀、表、额外未知、typed producer/index、第二表，以及PSP来源、PendSV/故障/NMI/向量变异；不向实际固件写入变异。

初release适配七次拒绝和入口首次变异控制失败保留各版本源码及终端观察摘录；摘录不冒充完整原始进程日志。涉及debug/release表选择、outlined函数无旧身份、隐藏第二表、重复映射符号及新RPC帧，均为分析适配停止，不是固件CPU故障。入口首次MRS首字节变异未被语义检查拒绝，改用实际PSP->MSP寄存器选择变异后通过，原失败保留。

139的H511执行/497名/Python80、独立启动10项、测量Q两profile0/6和四构建只作为父批原记录，本轮未重跑；当前四构建消费源逐hash核对，正常/测量代码未改。不以此拼接新的全量H/Q/F PASS。

### 140.4 结论与下一动作

证据归runs/mpu-timing-parents/20261028-v1，queue/runtime/release/entry-bounds.json分别定义接受范围，原svc-bounds.json仅为早期SVC子集观察，不作为最终运行证据。当前只退出运行父链/实际入口/固定支持阶段重绑，不签启动16阶段、六PSP根、逐动态路径、完整新增预算、运行余量或物理性能。

下一卡只补当前启动阶段/真实父前缀及PSP完整入口，再裁决全部4096/64 B；不重复本批运行根或按旧局部帧筛查改内核。全程无硬件访问，完整1.2、实际权限/FP、分类压力、100us/100us/20ms、watchdog故障/1小时及旧host联合FAIL保持，只有N01关闭。

## 141. 当前六基本PSP重绑与启动前沿 2026-10-28

### 141.1 实际范围与输入

无生产/APP/构建修改，无新H/Q/native/硬件执行。使用139/140的四个正常/测量ELF，逐hash核对各自消费源和实际ELF；140父seal 27F642128F1E90F415465E7A275BBE8A91ACF9446B27B5EF788BE6AEF34C2D39在本批文档更新前重新验证193输入/268产物通过，不递归签祖先/N25。

八个正向进程分别执行normal/timing的direct、health、command、sender，均含debug/release，重验四ELF各六个基本PSP根。复用原具体检查器，保持fresh-init空定时器、健康十点/72参数、命令25点/53参数、Sender默认和:02X、实际接收者及枚举全分支合同；不以同名、旧地址/尺寸或旧上界签收。

### 141.2 条件静态结果

| 基本PSP，正常 -> 测量 B | release | debug | 可用B |
|---|---:|---:|---:|
| Idle | 116 -> 144 | 376 -> 376 | 512 |
| RX | 428 -> 428 | 1736 -> 1736 | 2016 |
| TX | 212 -> 212 | 1688 -> 1688 | 2016 |
| 健康 | 1136 -> 1136 | 3712 -> 3712 | 4064 |
| 命令 | 1216 -> 1216 | 3472 -> 3472 | 4064 |
| Sender | 1624 -> 1624 | 3952 -> 3952 | 8160 |

五业务任务上界不变，仅release Idle增加28 B。实际可达指令的无FP/CONTROL写检查保留，基本合成max(72,普通+40+32+4)；不推广任意FPU/软定时器/格式化参数/Bench或外部可信内存修改。域几何取未变生产源约束，不在正常ELF伪造审计描述符；这些不是新的实际MPU授权或峰值水位证明。

### 141.3 执行、失败与控制

每个进程有独立名称、命令、实际适配源码副本/hash、起止、退出码及原始stdout/stderr。首normal-command在缺名称sidecar时退出，第二次在末尾缺layout_report时退出；后者已交枚举/生产者，仍不标整轮通过。仅适配正常native的可选名称读取和源约束入口后，新进程完整重验通过。role控制首namespace缺__file__退出亦保留，修正后独立执行。三个失败均为离线适配停止，不是固件故障。

早期direct/health四正向与两控制保留各自真实执行的适配版本，后续只加sidecar/role加载修正，不回填成最后版本全量运行。四个生产固件未改变；不把分析适配版本一致性混同于固件候选一致性。

测量版拒绝套件：direct52、health16、command28、Sender37，共133；Sender另3正向控制。覆盖未知/负成本/递归/无空队列前提、非法基本现场/FP写、生产者/参数/类型/接收者、格式化默认/宽度/补零与指令变异。均为主机模型，不计CPU或10000次竞争；正常版未新跑拒绝套件，不混入本批计数。

### 141.4 当前启动前沿与下一步

另一个离线进程按当前图登记启动前沿，未删除未知或计算有限上界：正常release/debug为1/9、测量2/10个函数；debug各有一个BootImage初始化器间接边。新增分别是timing::configure和其closure的枚举分派。原BASEPRI、DMA/stopbits/ResetReason枚举、原子store/CAS、终止路径及类型化初始化器保持待重绑。

run局部帧正常/测量release均56 B、debug均112 B；体积正常500/126、测量504/130 B，不能从局部不变推导整链不变。下一卡复用原启动检查，补具体前沿、真实main父前缀/首SVC/可中断窗口及16阶段合成；不重做140运行根或本批六PSP。

证据runs/mpu-timing-lifecycle/20261028-v1，实际结果归对应result/worker及controls，startup-frontier.json仅前沿。139的H511/497名/Python80、启动10项和Q两profile0/6仅为父批原记录，本轮未重跑。完整新增64 B、运行余量、实机频率/性能、权限/FP、分类压力、watchdog故障/1小时及旧host联合FAIL保持未签；完整1.2不变，仅N01关闭。

## 142. 当前启动生命周期与支持静态测量预算 2026-10-28

### 142.1 输入与具体重绑

同139-141四ELF，生产/APP/构建代码不变；无新H/Q/native/硬件执行。141父seal 98B25532DC0CD79F1F84A6A6CACF37B5296BB262F36AD59EA046AEC32E415A97在文档变更前复核356输入/513产物通过，不递归签祖先/N25。当前最终普通/生命周期和拒绝控制命令、实际源码副本及原始stdout/stderr分别保存，不把中间进程当最后适配器全量执行。

当前BASEPRI、原子Ordering、初始化枚举、无正常返回路径和有限静态初始化器重验。新计时配置的Error四值由实际DWARF引用绑定；debug同名多closure/重复enum定义使用实际参数error定位，release Result的Ok=4 niche和错误0..3全部收费。两个配置分派的完整CFG/SP/调用保留。

测量release编译器把初始化器放入r8；验证当前BootImage字段offset4、layout28、entry56，memclr前后callee-saved寄存器、布局副本与实际BLX参数后，复用原有限五类型/合并初始化器合同，不套旧r2假设。新变异控制暴露原绑定不验证调用者保存前缀，补明确debug80/release400 B前缀校验，原未检出样本保留，不判固件故障。

### 142.2 启动与生命周期结果

| 正常/测量相同的条件静态B | release | debug |
|---|---:|---:|
| run普通根 | 2768 | 7156 |
| run可中断部分 | 保守使用2768 | 5088 |
| 首SVC校验C根 | 56 | 428 |
| Reset-main父前缀 | 16 | 16 |
| 16阶段MSP生命周期 | 3828 | 7576 |

原8192 B内的差额4364/616 B不是运行余量接受。debug实际PRIMASK恢复菱形、嵌套free和无清屏蔽子树继续核对；测量版检查两个24 B wrapper的完整指令、目标、原屏蔽读取及恢复分支，不把它们排除为0。首SVC MSP丢弃、PSP/CONTROL安装顺序及致命重基沿实际字节/既有架构合同，非新CPU/FP矩阵。

最终正常生命周期20261028-092700-cdc29f、测量092839-cb6e86退出0；早期普通run两profile同值及中间生命周期保留原范围。启动六阶段差均0；运行阶段差与140一致，release SVC16、SysTick48、PendSV64 B，debug仅SVC16 B，其余列明阶段0。结合141的12个基本PSP对照，全部冻结支持入口/阶段上界差<=64 B，非精确动态峰值差或任意代码保证。

实际四ELF重新读取符号/ALLOC和源码hash：七跟踪符号4088 B，静态净增debug4092/release4096 B，全部在原64 KiB内核区，MSP顶/底及8 KiB不变。与本批支持栈界汇合后，静态测量前置满足原4096/64 B，不以同尺寸、旧地址或Q缓存水位代替。

### 142.3 模型控制与拒绝记录

测量版092404-54eed0退出0：31项原启动模型拒绝，加48项当前前缀/表/间接寄存器/额外未知控制，均通过。覆盖paint/父帧/硬件及NMI模型、超预算、MSP丢弃、初始化器字节、恢复分支、排除子树清屏蔽及wrapper，以及新配置/现有Ordering表；不向实际固件写变异，不计作CPU/压力次数。正常版仅完整正向重绑，未新跑拒绝套件。

四个初期适配拒绝（assert终止包装、release内联初始化器、r2/r8差异、重复DWARF定义）及首次未检出调用者前缀变异有独立命令/源码/原始日志，未改写；最终按完整源/ELF和检查器版本重新执行。未将错误归为RTOS运行故障，也未删除guard、扩大栈或放宽截止。

### 142.4 有限裁决与后续

汇合入口runs/mpu-timing-startup/20261028-v1/gate.py及facts.json绑定最终两个生命周期进程、控制进程、141基本PSP、140运行阶段和139四ELF；只复核消费输入/指定父seal，不递归签全祖先。139的H511/497名/Python80、启动10项和Q两profile0/6按父批范围保留，未重跑，不拼新全量H/Q/F PASS。

当前可退出的是冻结支持模型的静态测量预算前置，准备有界物理时基校准。完整资源/运行余量、实际频率/WFI/回绕与100us/100us/20ms、权限/FP、分类压力、watchdog故障/1小时及旧host联合FAIL均未关闭；物理校准协议和当次安全确认先于设备动作。下一卡不重做静态根/来源或重新开发时基，完整1.2不变，只有N01关闭。

## 143. 有界只读采集核心与实际测量镜像读计划 2026-10-28

### 143.1 范围与已有批次收尾

新增Python离线工具，无生产内核/APP/构建修改，无新H/Q/native/硬件执行。142的capsule封存并独立verify通过319输入/409产物，seal 5EAD14998E005146C950338598129A44D1D8090884CD095A505093DBF55533DF。该完整性观察在本报告文档变更前，不递归签祖先或N25；保留142原始验证文件，不把后续文档修改当原批执行。

使用139已有测量release FDA87385C810A0311AE06DCA92D8DAB8CD78D7D9F496E6017B1292C54CBBBF63、debug 0A617F62FC97125448E8240451B28A52274B9F9D19FAAEF3D6ECD322A1B501D4。正式回执/消费源/ELF逐hash核对，实际Flash身份为role8/variant0/flags7，无测试计数器符号；三计时对象按DWARF变量地址/字段及所在可写非执行内核段绑定。没有使用旧地址或伪造固件描述。

### 143.2 实现与冻结判据

只读库仅接受固定数值read_memory，调用者持有loopback Tcl socket；不启动/关闭OpenOCD，不连接板卡，不发暂停/复位/寄存器写入。每轮17个子读/42词；17轮/500 ms、总接受15秒、有效跨度至少7秒，每轮PC前后读回宽度最多50 ms。传输最多1秒/16 KiB，EOF/异常/格式/配置/停计数错误后不重试；先交原始读回和时间给日志，再作拒绝裁决。

相对PC的频率上下界用完整请求时间区间和1 tick量化，以精确有理数计算；整个区间须在冻结980000..1020000 Hz内。该2%只为粗核查，不是振荡器认证或放宽既有性能门槛；PC时钟准确性、后续保守换算、WFI/停止/配置变化和回绕硬件拒绝仍独立。睡眠位只计观察次数，DWT只保留原值；顺序epoch读回不称原子快照，不读取活动统计库，不以DHCSR粘滞位证明无复位。

### 143.3 实际离线执行

| 执行 | 产物目录 | 结果与范围 |
|---|---|---|
| 最终release测试 | runs/timing-calibration-tests/20261028-095933-e25bb5 | 35项通过，含30协议/区间/模拟采集和5实际ELF/变异检查 |
| 最终debug测试 | runs/timing-calibration-tests/20261028-100010-8d895c | 同35测试体通过，实际debug符号/DWARF另绑定；不是新增35种用例 |
| 最终release准备 | runs/timing-calibration-preparation/20261028-100053-95093e | 152输入/实际归档ELF读计划，physical_calibration/hardware_authorized=false |
| 最终debug准备 | runs/timing-calibration-preparation/20261028-100058-8edc71 | 152输入/实际debug读计划，同样不授权设备 |
| 普通role7准备 | runs/timing-calibration-preparation/20261028-100108-0dab6b | 退出1，measurement receipt identity mismatch，预期拒绝而非物理失败 |

测试覆盖超时/截断/多帧/非法数值和Tcl注入拒绝、失败粘滞/不重试、超宽/逆时/停计数/复位及模回绕算术、原始失败样本保留、配置变化即时停止；实际ELF变异含角色/架构/符号范围与尺寸/DWARF字段顺序。均在内存副本和模拟连接上执行，不改实际固件或访问设备，子参数不累计成不同CPU竞争次数。

早期30测试及初版双读计划保留各自源码快照。一次测试前置在Windows源清单反斜线与POSIX必需路径比较处拒绝，尚未启动测试；规范化实际Path后最终两profile重跑。该次只有终端观察和保留目录，不冒充完整原始日志/源码归档；非固件故障。后续runner会显式记录前置失败。普通role7拒绝的结果回执不冒充完整失败输入胶囊。

### 143.4 结论与下一步

交付的是可测试的采集核心和当前双镜像离线读计划，不是可直接启动硬件验收的编排器，也没有物理频率结论。下一卡接当次F411/唯一探针与串口/安全确认、正式烧录、区间外完整Flash比对/新复位epoch及非停核OpenOCD配置，再有界观察；不重做静态根或时基。

完整资源/运行余量、实际权限/FP、分类压力、100us/100us/20ms、watchdog故障/1小时及旧host联合FAIL均保留，只有N01关闭。入口scripts/test/prepare_timing_calibration.md，契约目标测量19；本批不引用估计百分比作为任务关闭依据。

## 144. 正式时基HIL编排的离线验证 2026-10-28

### 144.1 实现与范围

新增scripts/lib/timing_hil.py及run_timing_hil_tests.py，在原run_mpu_hil.ps1显式TimingCalibration分支编排role8测量镜像。默认probe分支原硬件动作保持，新增参数不令其接受普通APP或测量镜像。板参数来自profile，烧录复用flash_board.ps1，禁止SkipVerify/Legacy降级/擦除旁路；无生产内核/APP/构建输入修改，也没有新H/Q/native/硬件执行。

143父seal 4602E1CB530D658A5E04F6C7B9C5974C193AAAFA03135A971D003F3A89C478F4在本批文档更新前复核176输入通过，不递归签祖先/N25。当前测量release/debug仍为139相同归档ELF及消费源；只读核心、静态预算和原4096/64 B不变。

### 144.2 执行协议与失败边界

实际后端先验证来源/ELF/DWARF与已审查工具/config，再核对唯一ST-Link V2-1及所选COM的PnP父设备；当前不打开串口，不宣称串口APP通过。随后正式verify烧录/复位，区间外暂停全file-backed Flash读回/比对并恢复freeze/resume，再独立复位新epoch，最后以非停核observer采集17轮。OpenOCD默认examine/reset钩子被覆盖，work area=0，GDB/telnet禁用，Tcl仅loopback，采集命令仅固定read_memory。

完整Flash读取的暂停和watchdog冻结严格在接受区间外。所有阶段失败停止、不换探针或重试数据；如中断读取有原freeze=0记录而未恢复，可作一次有界清理，仍不启动接受。未知原始值不被清零；清理未确认则保留板上状态未知。子命令和observer有超时/所属进程终止和日志，设备真实行为尚待首次执行，不能据软件模拟声称硬件清理可靠。

本机OpenOCD0.12.0-g91bd278的四配置已读源核对，二进制hash与131历史工具一致；无target配置的help bindto/shutdown终端观察确认命令存在，没有设备初始化。该观察不算板卡连接或正式原始日志样本。

### 144.3 当前离线结果

| 执行 | 产物 | 范围 |
|---|---|---|
| release编排测试 | runs/timing-hil-tests/20261028-102236-611e7e | 当前23项通过；实际归档ELF/源/工具文件，模拟设备阶段 |
| debug编排测试 | runs/timing-hil-tests/20261028-102431-3aa88e | 同23项通过，独立实际debug ELF/DWARF绑定，不计作新增23种CPU测试 |
| 正式PS语法 | 当前Parser::ParseFile终端观察 | 无语法错误，不计实机或持久化全日志执行 |

测试覆盖当前probe/COM父绑定与注入拒绝、所有阶段失败即停、正式flash命令和所选profile reset、当前ELF全load比对/字节不符/截断/重复/恢复缺失拒绝、原freeze有据/未知时的清理分支、所属进程超时及observer在成功/失败后终止。三个正式PowerShell拒绝实际执行，但均在设备对象/后台前拒绝；其余Popen/socket/枚举/Flash/计数动作均模拟。实际preflight仅读本机文件，不访问板卡。

早期14项及21项通过样本保留各自执行源码/日志，不回填为最终23项结果。没有新固件运行失败、没有物理时钟/清理结果，也没有重跑143原35项或Rust H/Q；本批源码/ELF/工具和配置hash随最终测试归档。

### 144.4 当前裁决

正式软件编排的离线检查就绪，尚无本模式实机执行。下一步在当次安全确认后核对实际端点并首次执行该正式模式；失败保留原始日志并停止，不能挑选样本。即使粗核查成功也只记counter-rate-observed-remaining-calibration-pending，不能签完整物理校准或100us/20ms性能。

完整1.2、实际权限/FP/分类压力、运行余量、WFI/回绕/停止/配置变化硬件拒绝、watchdog故障/1小时及旧host联合FAIL保持，只有N01关闭。入口run_mpu_hil.md的显式模式，契约目标测量20；本批不改变任何最终交付条件。

## 145. HIL启动与超时终止失败回归 2026-10-28

### 145.1 先复现后修正

检查现有invoke发现日志/回执只在communicate之后写出。用模拟Popen启动失败、子命令超时后taskkill自身超时，复现两个提前抛出且丢失阶段回执的路径：runs/timing-hil-tests/20261028-103259-158b6e，25项中2错误，保留旧后端/新增测试及真实测试进程日志。错误属于主机编排模型，不是CPU或固件故障。

将子命令stdout/stderr直接绑定文件，wait有界等待；finally在成功/启动失败/终止失败时记录started、PID、退出码、parent_live、清理错误及进程树状态。保留taskkill原始或超时前部分输出；其失败后尝试通过所属父句柄有界kill/wait，但不据父退出证明后代已退出。process_tree_unknown粘滞并禁止后续设备命令，Flash读清理也不得在旧子树未知时新附着；OS拒绝终止的模型明确保留存活/未知，而不是写已停止。

### 145.2 当前执行范围

| 执行 | 产物 | 结果 |
|---|---|---|
| 修正前注入 | runs/timing-hil-tests/20261028-103259-158b6e | 25项/2错误，启动失败和taskkill超时复现 |
| 中间修正 | runs/timing-hil-tests/20261028-103440-de6da8 | 28项通过，保留该版范围 |
| 最终release | runs/timing-hil-tests/20261028-103556-3910e1 | 29项通过，0失败/错误 |
| 最终debug | runs/timing-hil-tests/20261028-103715-7190e6 | 同29项通过，独立实际debug ELF预检 |

最终测试在原编排覆盖上增加启动失败、tree kill超时/非零、父kill失败、wait错误及未知树禁止清理/后续命令等模型，原成功/失败流程全部重跑。适配原成功终止mock到wait/文件输出，不降低旧断言。跨profile重复不算58种CPU用例；模拟PID和kill均不操作实际系统进程。三个原正式PS前置拒绝仍实际执行且在设备前停止，其他硬件/子进程故障为模拟。

两固件、消费源、OpenOCD/config及核心读回判据均未变；无新H/Q/native/硬件执行。原35项核心与旧23项证据只保留原批范围，未重跑前者，不把所有结果拼成全量PASS。所有本轮执行的源码/ELF/hash及测试日志位于相应runs目录。

### 145.3 下一步与限制

编排失败路径已作离线修正，尚未执行本模式实机。当前仍需当次安全确认后核对端点并首次正式执行；不再追加工具扩展替代设备验证。若实际出现parent_live/process_tree_unknown，必须检查所记录PID/实际进程和板上debug状态，不能仅凭阶段退出或文件存在恢复验收。

完整1.2、实际权限/FP/分类压力/资源余量、物理校准/WFI/硬件拒绝/100us/100us/20ms、watchdog故障/1小时及旧host联合FAIL保持，只有N01关闭。

## 146. 首次时基实机与采集不确定性停止 2026-10-28

### 146.1 授权、镜像与原失败保留

本轮用户确认当前只连接NUCLEO-F411RE板载ST-Link/VCP、运动设备断开，允许核对端点后烧录/复位。记录runs/mpu-timing-authorizations/20261028-064853-adfbb7/authorization.json。实际唯一探针0483:374b:02290191523200213638414B；COM6在线父节点与该探针一致，不打开串口，不计串口协议/Fake Bridge验收。

固定139归档release role8/variant0/flags7、非test-io镜像：runs/build/20261028_065151_791394_f411-nucleo_release_protected-app-timing，ELF SHA256 FDA87385C810A0311AE06DCA92D8DAB8CD78D7D9F496E6017B1292C54CBBBF63。生产源码及四正常/测量ELF未改，没有新Rust H/Q或native构建。

| 实际执行 | 结果与范围 |
|---|---|
| runs/mpu-timing-hil/20261028-144913-d3c6fe | probe-list成功；PowerShell Get-PnpDevice清单20秒超时，所属进程树终止；board_state=untouched，未烧录/复位 |
| runs/mpu-timing-endpoints/20261028-145642-8d3a51 | 修正后的只读在线节点诊断，COM6状态OK、problem0、实际USB父匹配；非串口功能验收 |
| runs/mpu-timing-hil/20261028-145742-dc1e0f | 正式verify烧录、全145492 B Flash匹配、恢复freeze/resume、新epoch及17轮；原程序退出0，但后审发现主机时间量化遗漏，撤回频率接受 |
| runs/mpu-timing-hil/20261028-150421-a9086c | 修正QPC后正式全流程；15轮原始数据落盘，index14读回52.9187 ms超过原50 ms，立即停止，未生成counter-rate.json |

### 146.2 主机工具修正与离线验证

PnP查询替换为只读注册表候选加cfgmgr32 NORMAL在线节点查询、状态和真实父绑定；不能使用PHANTOM或仅凭历史注册表记录接受端点。保留原20秒上限及错误父节点/问题状态拒绝。API依据为[CM_Locate_DevNodeW](https://learn.microsoft.com/en-us/windows/win32/api/cfgmgr32/nf-cfgmgr32-cm_locate_devnodew)与[CM_Get_Parent](https://learn.microsoft.com/en-us/windows/win32/api/cfgmgr32/nf-cfgmgr32-cm_get_parent)。原20秒provider超时不归为固件失败。

本机Python3.12.4报告monotonic实现GetTickCount64、分辨率15.625 ms；旧17轮中最大原括号47 ms，加入两端分辨率后78.25 ms，不能据旧程序成功接受。复核记录runs/mpu-timing-clock-review/20261028-150142-6ae60d/review.json，保留旧result与原始数据不改写。改用perf_counter_ns/QPC，设备前验证单调/不可调/分辨率<=1 us，本机100 ns；原时间与两端各扩展100 ns后的区间同时保留。分辨率不代表准确度，依据[Python时间API](https://docs.python.org/3.12/library/time.html)及[Microsoft QPC说明](https://learn.microsoft.com/en-us/windows/win32/sysinfo/acquiring-high-resolution-time-stamps)。

| 最终离线执行 | 产物 | 结果 |
|---|---|---|
| 核心release | runs/timing-calibration-tests/20261028-150222-b7e7e6 | 41通过，0错误/失败 |
| 核心debug | runs/timing-calibration-tests/20261028-150305-a827a6 | 同41通过，独立实际debug ELF变异检查 |
| 编排release | runs/timing-hil-tests/20261028-150316-473cf0 | 33通过，0错误/失败 |
| 编排debug | runs/timing-hil-tests/20261028-150345-3ce88b | 同33通过，独立实际debug ELF预检 |

核心包含36协议/模型及5实际ELF检查，新增粗/可调/非单调时钟拒绝、分辨率向上取整、默认QPC选择及向外括号不能把边界读变绿。编排在原29项上增加4项在线节点模型检查；真实硬件仅表146.1中的release执行。跨profile重复不相加为不同CPU用例。provider修正后、QPC修正前的各33项样本145434-cc0117/145649-caf23f保留原版本，不作为最终来源。

### 146.3 当前裁决与下一工作

最终采集index0-13的完整读回为33.1776..37.7261 ms，index14为52.9187 ms；保留该轮全部原词和QPC时间后按原界拒绝，index15/16未执行。观察到计数前进、相应原词无halt/freeze，但不足17轮、没有接受频率，不删除超限样本或报告前缀通过。具体延迟来自USB、OpenOCD还是主机调度尚未区分；不据此推断CortexOS的SVC超过100us或内核故障。

该执行的正式Flash记录runs/flash/20261028_150428_f411-nucleo；file-backed PT_LOAD全部145492 B一致，debug freeze恢复0并resume后独立reset，暂停不计入采样。observer所属进程已终止、process_tree_unknown=false，无继续附着或第三次测量重试。板上保留测量固件，未恢复普通APP，结束后的运行态未额外认证，不能以工具退出替代长期健康证明。

下一卡先预算和诊断该具体读回链路，缩短事务时明确冻结新协议及等价判据；原17轮/15秒/50 ms/2%与100us/100us/20ms不放宽，不盲目重复烧录挑样。不重做未变静态根或扩展通用分析框架。完整物理校准、WFI/硬件回绕/停止/配置变化拒绝、PC准确度、冻结负载性能/资源余量、实际权限/FP/分类压力/watchdog故障/1小时及旧host联合FAIL均保持，只有N01关闭。

本批索引runs/mpu-timing-hil-validation/20261028-150626-c5f31a/summary.json，SHA256 A4A85C836DC9B56909E6DB8DC618780345E3EAB529C9C10D84FC1319AD475BB7，绑定1201文件及最终测试/实机消费输入核对；不递归签N25或把旧失败改为当前通过。目标测量21/手册1.144保持完整1.2不变。

## 147. 固定只读延迟诊断与相邻事务合并 2026-10-28

### 147.1 先冻结工作卡，再只读诊断

先记录目标测量22节：复用正式run_mpu_hil.ps1，显式TimingCalibration加TimingReadDiagnostic，当前授权/来源/工具/端点仍核对，不烧录/halt/reset/resume/写寄存器，不以历史Flash读回认证当前运行镜像。固定三轮21 RPC：无目标expr 1、单CNT、boot16词、原完整42词、原17个span逐个请求；共63 RPC/303目标词，10秒请求预算，异常/解析/截止失败即停不重试，结果不计算或接受频率。

实际runs/mpu-timing-diagnostic/20261028-151913-c83f36退出0（仅诊断完成），请求跨度0.3334821秒。probe/COM6在线父绑定重新核对，63原始回复和向外QPC括号均保留，没有Flash/reset命令或counter-rate.json，observer已终止。

| 类别 | 三轮完整PC括号范围 |
|---|---|
| 无目标传输基线 | 0.3361..0.7642 ms |
| TIM2 CNT单词 | 1.9045..2.9916 ms |
| boot16连续词 | 6.1334..8.1523 ms |
| 原17子读/42词 | 42.9457..46.6098 ms |

结果支持优先处理带目标读取路径的成本，不证明SWD、USB、OpenOCD输出或主机调度内部的精确分摊，不能用独立RPC之和冒充完整请求内部计时。不是calibration或性能通过。合并前核心各48/编排各36的离线结果及输入保存在151612-65f6ac、151750-3a18f2、151649-6c001d、151836-25b69a，均属该版范围。

诊断索引runs/mpu-timing-read-diagnostic-review/20261028-152056-4e708b/summary.json，SHA256 EA1085F68500479A334B5577B3300F20180061E7AC03560A171F1D1027762BDB，802文件。只记录诊断及其源/ELF，不关闭N或重写146失败。

### 147.2 有序地址等价与当前离线回归

随后先冻结目标测量23节。当前实际两ELF唯一相邻逻辑span是CCER(0x40000020,1词)与CNT/PSC/ARR(0x40000024,3词)；wire_spans只合并立即相邻的读，当前17逻辑span变16底层read_memory，42词与输出顺序完全不变。独立重放诊断归档版与当前版展开的有序地址列表逐项相等，保留重复epoch读，没有新增EGR/SR等空隙寄存器、缓存BootRecord、删检查、改SWD时钟或移动50 ms界。

| 当前执行 | 目录 | 结果 |
|---|---|---|
| 核心release | runs/timing-calibration-tests/20261028-152302-2ca353 | 50通过 |
| 核心debug | runs/timing-calibration-tests/20261028-152329-abf2b7 | 50通过 |
| 编排release | runs/timing-hil-tests/20261028-152409-8cd5c8 | 36通过 |
| 编排debug | runs/timing-hil-tests/20261028-152436-a2ed35 | 36通过 |

核心45协议/模型+5实际ELF检查，包括目标地址有序等价、无空隙读取、数值/形状粘滞拒绝、诊断固定63次与预算和错误即停、原频率/配置/量化/停止判据；编排包含新诊断无Flash/reset回退、owner清理两模式及四个实际PowerShell设备前拒绝。设备/进程故障注入为模拟，跨profile重复不算100/72种CPU用例。没有新Rust H/Q/native构建，生产源码、布局/容量/guard、原四ELF及100us/100us/20ms均不变。

### 147.3 一次正式采集仍被原界拒绝

等价性和回归后只运行一次正式TimingCalibration：runs/mpu-timing-hil/20261028-152514-57d664，使用146相同release role8 ELF FDA87385C810A0311AE06DCA92D8DAB8CD78D7D9F496E6017B1292C54CBBBF63。当次授权继续有效、端点重新核对；正式verify烧录runs/flash/20261028_152521_f411-nucleo及145492 B全Flash一致，区间外freeze恢复0/resume并独立reset后才采样。

index0括号53.8429 ms超过原50 ms，先保存42原词和原始/外扩QPC时间再拒绝，余16轮未读，无counter-rate.json；没有重跑挑样。observer已终止、process_tree_unknown=false，板上仍为相同测量固件，最终运行态未认证。减少一次API调用不等于已证明物理性能改善；不能把该主机读回时间当作SVC/内核关中断耗时。

当前索引runs/mpu-timing-coalesced/20261028-152712-b54031/summary.json，SHA256 8DE3407F9D30DDA6BCFC13EC537D730D5CC2C239D5DBF210486B5951FEE0FB86，绑定822文件、当前输入与有序42地址，另核对诊断父802文件哈希，不以其旧根目录源码签当前结果。

下一卡先推导CNT时间端点与完整配置审查分离的新协议、误差和拒绝边界，不能暗中把原整轮50 ms改成仅CNT界后称旧协议已通过；不继续循环烧录、削检查或提高SWD。146/147原失败、完整物理校准/WFI/硬件拒绝/性能/资源/权限/FP/压力/watchdog故障/1小时、旧host联合FAIL与完整1.2保持，只有N01关闭。

## 148. 显式endpoint-v2与有效粗频率实机观测 2026-10-28

### 148.1 先冻结协议与推导

目标测量24节先定义新协议，再实现scripts/lib/timing_endpoints.py及正式TimingProtocol选择。默认full-v1及其50 ms/失败记录不改，endpoint-v2必须显式选择，不能与只读延迟诊断混用。每轮完整审查A、单CNT端点P、完整审查B；所有原42词与配置/源/MPU/halt/freeze/epoch新鲜度检查均在A/B执行，不缓存或删除字段。

新合同固定P括号<=10 ms、A/B各<=100 ms、完整A/P/B<=250 ms，QPC原时间与分辨率外扩都保留。17轮/目标500 ms/最少7秒端点跨度/最多15秒完整窗口及2%频率界不变；51 RPC/34完整审查/17端点/1445目标词。独立CNT必须位于两侧审查的CNT之间，模增量之和<=255001；原始时间顺序、所有BootRecord一致、任何错误/超限即停，不重试或补轮。

频率仍用精确有理数，由P完整括号及计数差加减1 tick推导，不取PC中点、不减通信开销。审查数据与P分别保留，不能把A/B内的CNT替换成P而伪装原子快照，也不把P外的审查耗时当作P读取时刻的不确定性。增加审查次数不是整轮提速声明；新结果不代表full-v1通过或完整物理校准。

### 148.2 当前离线回归

| 执行 | 目录 | 结果 |
|---|---|---|
| 核心release | runs/timing-calibration-tests/20261028-153546-9a454c | 66通过，0失败/错误 |
| 核心debug | runs/timing-calibration-tests/20261028-153801-043cf7 | 66通过，0失败/错误 |
| 编排release | runs/timing-hil-tests/20261028-153641-acfa9c | 38通过，0失败/错误 |
| 编排debug | runs/timing-hil-tests/20261028-153904-21274f | 38通过，0失败/错误 |

核心含61协议/模型与5实际ELF变异，新增16端点用例：全部原坏字段传播到两侧、审查与端点各自预算/顺序/计数夹取/量化、快慢停止/复位/宽频率、完整51请求及各阶段失败即停。明确测试60 ms审查可被新合同接受但仍由旧v1拒绝，full_v1_accepted保持false。编排新增独立协议预检/元数据、三种collector严格选择、owner成功/失败清理及六个真实PS设备前拒绝；设备/进程故障注入仍为模拟，跨profile重复不计132/76种CPU用例。

timing_calibration.py只将原硬件字段检查提为共用validate_words并增加固定单CNT读取；旧validate_sample仍先执行50 ms界。新模块/入口/采集计划均记录版本与独立预算，不把v1计划的max_read_ns误记为新协议。生产源码和139四个正常/测量ELF不变，没有新Rust H/Q/native构建或目标权限/布局/容量/guard变更。

### 148.3 一次实机与独立重放

当次用户授权继续覆盖本轮，实际唯一探针0483:374b:02290191523200213638414B与COM6在线父绑定再次核对。只执行一次显式endpoint-v2：runs/mpu-timing-endpoint-v2/20261028-154013-775ee5。正式verify烧录runs/flash/20261028_154019_f411-nucleo；145492 B file-backed Flash全匹配，ELF SHA256 FDA87385C810A0311AE06DCA92D8DAB8CD78D7D9F496E6017B1292C54CBBBF63，freeze恢复0/resume后独立reset新epoch，暂停不在采样内。

| 实际观测 | 结果 |
|---|---|
| 完整性 | 17端点、34完整审查、51 RPC及1445目标词均保留；没有重试或删样 |
| CNT请求括号 | 1.2704..2.8895 ms，已含两端各100 ns的QPC分辨率 |
| 完整审查括号 | 最大37.2688 ms；全部原硬件字段检查在两侧通过 |
| A/P/B整轮 | 66.7086..76.1376 ms；完整窗口8.067242秒 |
| 相对PC频率区间 | 下界40605155000000/40005793 Hz，上界27070110000000/26656771 Hz，约1014981.880..1015505.967 Hz，完整在980000..1020000 Hz内 |

独立重放将每个原始Tcl词映射回结构记录，核对51条读取与17个组合轮次的关联、两端外扩、阶段顺序/预算和计数夹取；独立Fraction计算首末与16个相邻区间，均与结果一致。另复用产品evaluate复核全套条件，不把同实现重跑单独冒称独立数学证明。

索引runs/mpu-timing-endpoint-v2-review/20261028-154245-e71cca/summary.json，SHA256 E7AD7F5EFF440853BBB3D977BB2DD26EA0108C594BFC6374DB57F6AC6C471BE9，绑定829文件；附independent-replay.json SHA256 4737F8EB4B6B2F4E29E674837B46218BD004D75830203D8874E3102A3266615C。源码、当前测试消费输入、ELF、工具/config及原始日志均可追溯。observer已退出、process_tree_unknown=false，板上保留测量固件，结束运行态未额外认证。

### 148.4 接受范围与下一卡

仅endpoint-v2相对PC粗频率观测取得接受；full_v1_accepted、physical_calibration_verified、WFI/硬件回绕拒绝、reset_absence_proven、性能/完整资源及complete_goal均false。没有将1 tick当作精确SI微秒；PC准确度、WFI跨越、硬件停止/配置变化/回绕/复位拒绝仍须各自刺激和证据，旧v1失败不改写。

下一卡先冻结上述剩余校准刺激与误差预算，不重做已交的读取优化或静态根，不在普通APP随意写计数器补硬件用例。完整权限/FP/分类压力/资源余量、100us/100us/20ms、watchdog故障/1小时及旧host联合FAIL继续待验；完整1.2不变，只有N01关闭。

## 149. 四种可信时基刺激固件离线交付 2026-10-28

### 149.1 实现与边界

目标测量25先冻结四case，再新增独立timing_probe crate，直接path引入生产f411_timing/timing_clock及配置/epoch，标准可信Thread/MSP运行，无调度器或任务隔离声明。真实SysTick调用共享on_tick；四case分别验证16次WFI窗口、停止TIM2、PSC83改84以及关闭TIM2LPEN的睡眠对照。每次tick/TIM2/CYCCNT/SLEEPCNT原始值与capture/配置保存在576 B结果，status发布后不再修改；无实际睡眠证据必须失败。DWT模8位变化不推算完整睡眠时长。

正式build_board.ps1新增F411-only timing-probe和TimingCase；独立role9/flags5不可冒充role7/8或MPU probe。共享解码只在role9增加timing_case，旧角色对象形状保持。44项共享依赖版本/来源/checksum与根锁文件一致；不配置UART/GPIO/PWM/DMA，不在该夹具启动watchdog，正常固件健康/watchdog未变。硬件watchdog选项及正式HIL执行仍待验证。

### 149.2 当前构建与离线执行

| 当前正式构建目录（runs/build下） | 用途 | ELF SHA256 |
|---|---|---|
| 20261028_162253_e3c64e_f411-nucleo_release_timing-probe | wfi | BFF5FD8B11B3CC8A66B99F06E15E666B366FD2224BA3DB3F2E02D26DE891B4C6 |
| 20261028_162303_f69993_f411-nucleo_release_timing-probe | stopped | BC2774D21D6D3D7BE9D835014A8BC459276086EE55E1D81B0F4160D387B96C3D |
| 20261028_162314_d79d5e_f411-nucleo_release_timing-probe | prescaler | 8752CF3405B87526C4E9150285F79AF8BC7808B388797C9B5E905F9525BC0D9B |
| 20261028_162323_7dea73_f411-nucleo_release_timing-probe | sleep-gate | 18735083D181AC4277F977B5C56B35EC25319369D2F41C6E91765F31DD5C5474 |

正常/测量release/debug新回执分别为162218_f75f90、162244_af1ab6、162142_e7f9f8、162209_0b00ac；四完整ELF各与139原版逐字节相同。生产调度/MPU/SVC/APP/时基未改，未扩大栈/arena/guard/容量，不重做未变静态图。新回执绑定当前构建/身份源，旧回执保留历史范围。

| 执行 | 产物（runs下） | 结果 |
|---|---|---|
| Rust宿主 | host-tests/20261028-160737-665a82 | 515执行/501不同名称通过，含四新刺激合同测试 |
| 身份/八实际ELF | firmware-identity/20261028-162700-ed53b4 | 56项通过，27合法配置组合及旧对象形状/角色隔离/正式烧录前拒绝 |
| 配置与错误角色 | timing-probe-config-tests/20261028-163055-7ca38f | 9项通过：五PS早拒绝，四role9不能作为role8准备 |
| 时基核心release/debug | timing-calibration-tests/20261028-162816-633183、20261028-162934-4ca3dd | 各66通过 |
| HIL编排release/debug | timing-hil-tests/20261028-163216-136982、20261028-163404-6f01ff | 各38通过，设备/进程行为为注入，不是硬件通过 |

八个正式构建均通过；未新执行Q、Python80静态审计或实机。中间锁文件/解码器构建保留，当前只采用上表最终回执。离线复核首版误设身份55项而实际56项，原runs/mpu-timing-probe-offline/20261028-163653-918991/review-failure.json保留；修正复核计数后归档，不把元数据复核失败算作固件故障。

### 149.3 证据与下一卡

索引runs/mpu-timing-probe-offline/20261028-163751-9fcab5/summary.json，SHA256 F2493B9F9BF50E3FA6033472C36F43EA48FC6B4A83766F417E92B5F2DEFCC2E6，253当前输入及785产物哈希，含八构建、四字节等价对和测试输入核对。hardware_access/fixtures_flashed/WFI/hardware_rejection/physical_calibration/performance/complete_goal均false。

本卡未枚举端点、打开串口、烧录或复位；板上最后有据镜像仍为148的测量固件，当前运行态未复核。现有run_mpu_hil.ps1有意拒绝role9；下一卡只扩展该正式入口的显式夹具模式，先验证角色/来源/端点/看门狗前置、全Flash/恢复/新复位以及576 B稳定记录的独立逐字段裁决与失败停止，再做四case实机。不能以固件自报成功替代原始样本复核。

148粗频率结果和146/147旧full-v1失败保持；硬件回绕/复位、PC准确度、完整性能/资源/权限/FP/压力/watchdog故障/1小时及旧host联合FAIL仍未签。完整1.2不变，仅N01关闭。

## 150. 四种时基刺激实机与受控复位 2026-10-28

### 150.1 正式入口及原失败

先冻结目标测量26，再在run_mpu_hil.ps1增加显式TimingProbe；timing_hil复用原来源/工具/端点、正式烧录/全Flash/恢复及observer，只增加准备/采集钩子和可信夹具后端。timing_probe.py绑定实际role9/case/DWARF的576 B记录及当前完整消费源；烧录前只读检查软件IWDG选项和DBGMCU_CR=0，不改option bytes。默认/校准入口仍拒绝role9，固定两份完整记录、100 ms间隔、每次1秒/总3秒，不轮询或重试。

| 原样保留的观察 | 原因与裁决 |
|---|---|
| timing-hil-tests/20261028-165831-412cd6 | 新错误文案由requires变require，旧入口断言失败；恢复分模式文案，不改安全门槛 |
| mpu-timing-fixtures/20261028-170112-a33feb | 观察器误读APB1ENR而非APB1LPENR，现场配置不匹配；数据不足，不能改判通过 |
| mpu-timing-fixtures/20261028-170454-9708e1 | 修正地址后程序曾接受WFI，但尚未保证刺激开始前DBGMCU_CR=0；后审暂停最终WFI接受，原结果不改写 |
| mpu-timing-fixtures/20261028-170518-22aa66 | stopped固件status0x80000006、记录DBGMCU_CR=7而现场0，显示复位调试干扰；停止剩余case |

修正的是夹具启动流程，不放宽DBG_SLEEP/freeze约束，不改生产或夹具ELF。可信夹具专用OpenOCD reset halt后强制读PC/SP并匹配真实Flash初始向量，确认停在Reset入口；仅接受调试原值低三位0/7及无其它位，恢复烧录前已知0、确认freeze0并校验恢复后resume，100 ms后才附着observer。该暂停在刺激外；正常role8仍走原独立复位。源码/原始日志/所有失败按各run保留，不循环刷未改实现挑样。

### 150.2 当前离线与四case实机

当前timing-probe-tests/20261028-170851-5a2b17为24项通过，涵盖四实际ELF/DWARF变异、来源/配置/逐头/逐样本/稳定性/时限、APB1LPENR偏移交叉、看门狗/调试前置及复位向量/恢复/失败marker。原编排release170936-4c3c8f/debug171009-c21550各38通过，含原校准/诊断/端点/Flash/失败清理路径。设备/进程故障注入仍是模拟，不当作CPU执行；无新Rust H/Q/native构建。149未变宿主/身份/核心消费源保持原范围，不记成重跑。

用户本轮安全/连接与烧录复位确认有效，每次正式执行重新识别唯一0483:374b:02290191523200213638414B及COM6的在线状态/真实USB父关系。修正启动后固定四case各一次如下（目录均在runs/mpu-timing-fixtures下）：

| Case / 目录 | 原始结果与独立判定 | 全Flash匹配 |
|---|---|---|
| wfi / 20261028-171056-206630 | 16窗tick差均1、TIM2差均1000；1个窗口有非零Sleep模8位差，前后capture成功 | 8032 B |
| stopped / 20261028-171119-23ad86 | 2 SysTick、CNT差0、CR1=0、capture Failed | 6996 B |
| prescaler / 20261028-171146-9bea0a | 2 SysTick、PSC84/CEN1、CNT差1997、capture Failed；不声称缓冲PSC已重装或物理频率变化 | 6968 B |
| sleep-gate / 20261028-171220-5a826f | 16窗tick差均1、TIM2差1..2；16个睡眠差，LPEN关闭、capture Failed | 8032 B |

四个ELF仍是149原哈希。每case两份144词记录完全相同，另有每次12个现场词，独立重放全部原始回复/配置/各样本及未用槽，核对实际向量停核/调试恢复和所有file-backed Flash字节。采集现场CFSR/HFSR0且非halt；不据结束现场断言任意历史瞬态均不存在。Sleep仅是发生证据，不推算完整睡眠时长，也不声称WFI的16窗都观察到非零Sleep差。

### 150.3 恢复、证据和边界

四case后通过正式TimingCalibration endpoint-v2恢复role8五任务测量固件：runs/mpu-timing-endpoint-v2/20261028-171248-2f59f3，ELF FDA87385C810A0311AE06DCA92D8DAB8CD78D7D9F496E6017B1292C54CBBBF63，145492 B全Flash匹配、freeze恢复/resume及新epoch；17端点/34审查/51 RPC通过。P最大3.0369 ms、审查最大37.9162 ms，相对PC区间约1014528.658..1014986.987 Hz，旧full-v1失败不改写。正常固件健康/watchdog保持；此处未另签健康/协议/长期运行，最终镜像是测量role8而非普通role7 APP。

索引runs/mpu-timing-fixture-review/20261028-171457-fefa96/summary.json，SHA256 DF02F17678E33FC60F8A518D118FD645E0553A8175BF1BC88DA516BFFFF7A010，180输入/2305产物哈希；独立replay SHA256 35728407BF111C2C06E04D306993E188B13109621F041B002DA433EA68B98D61。重放不调用产品validate；逐项核对原词、独立模算术、实际向量/Flash、当前离线输入及两份稳定记录，不是新增设备执行。所有所属observer已退出，process_tree_unknown均false，结束后运行态未额外认证。

仅退出专用可信WFI与三个具体拒绝/对照子项。正常APP WFI观察、硬件回绕/复位、PC准确度、完整SI校准/性能/资源/权限/FP/分类压力/watchdog故障/1小时及旧host联合FAIL保持未签；下一卡转回绕/复位与PC误差预算，再进入既定性能/资源/压力路径，不重复本批或未变静态根。完整1.2不变，仅N01关闭。

## 151. 受控复位拒绝与自然回绕观察失败 2026-10-28

### 151.1 范围与离线检查

先冻结目标测量27，再扩展正式入口的TimingCalibration/endpoint-v2/TimingBoundary reset或natural-wrap。仅role8、与可信夹具及诊断互斥，继续核对当前来源/唯一探针及COM6父关系、正式烧录、全file-backed Flash、调试恢复和新epoch。自然模式不写CNT或加速回绕；专用复位reader只增加一条固定reset run，普通ReadOnlyTcl无写入口。生产Rust、权限、布局和实际ELF均未改。

| 离线执行 | 结果 |
|---|---|
| runs/timing-boundary-tests/20261028-172800-d66a4e | 13通过；实际role8预检、模式/源/边界拒绝、自然回绕模型及固定复位挑战；传输错误不当成功、不重试 |
| runs/timing-hil-tests/20261028-172936-9f2956 | release原38项通过 |
| runs/timing-hil-tests/20261028-173024-909225 | debug原38项通过 |
| runs/timing-error-budget-tests/20261028-173555-ff43f6 | 10通过；精确尺度/漂移/量化/成本及未知拒绝，独立模块无设备访问 |

没有新Rust宿主、QEMU或native构建；149的未变核心/身份/宿主证据保留原范围，不写成重跑。误差预算模块不是正在运行观察器的依赖，长运行绑定输入未被编辑。

### 151.2 两次正式F411实机结果

两轮均使用FDA87385C810A0311AE06DCA92D8DAB8CD78D7D9F496E6017B1292C54CBBBF63的release role8，当前用户安全/烧录复位确认有效；每轮重新核对唯一探针COM6，145492 B Flash全部匹配后独立复位。目录均位于runs/mpu-timing-boundaries：

| 目录 / 协议 | 观察及裁决 |
|---|---|
| 20261028-173220-8c4ae3 / controlled-reset-v1 | 旧CNT2750429，经固定reset run后新CNT107465；两份完整配置各自有效，普通连续性区间因停止/复位/不相容拒绝。只签此次跨MCU复位区间拒绝，不证明任意复位均可识别 |
| 20261028-173317-89445c / natural-wrap-v1 | 前276次完整审查有效，index276第277次104.7922 ms超过固定100 ms；前有效最大70.1627 ms。跨度约2771.789秒，最后CNT2817926429、coarse2687，尚未TIM2回绕。FAIL并停止，无补样/重试、不提高上限 |

自然失败原始回复42词完整，来源/配置与epoch可独立重放；但超时样本不被追认为有效。当前只定位观察时效违反，不能据此证明内核、MPU或计数器故障，也不能排除未观测状态。55次原始CYCCNT下降不替代真实TIM2跨界或微秒指标。约46分钟测量不是正常协议联合1小时长稳通过，不能累计不同运行凑足。

两所属observer已退出，process_tree_unknown=false。最终板保留role8测量固件而非普通role7，结束后未另作运行态认证；没有追加连接、复位、烧录或更改RCC/RTC来获取后续回绕样本。

### 151.3 误差边界、证据及下一步

用户当前无外部计时参考。QPC100 ns是分辨率不是SI准确度，DWT/TIM2同源不是独立参考。目标测量28及独立纯计算模块仅提供在明确尺度/漂移/成本假设下的有理数区间；未知拒绝，零输入也不认证为零误差。ST DS10314、UM1724、C04原理图及Abracon ABS25规格PDF及哈希保存在runs/mpu-time-reference-research/20261028-v1；仅支持板载LSE/MCO候选调查，不证明本板子版、实际器件/负载/温压/老化或物理准确度。工程误差界与可追溯计量认证分开，不额外要求用户购置校准仪器。

独立重放不导入产品validator，逐个解析两轮原始42词、时刻外扩、配置、计数/epoch、全Flash及自然失败点/停止记录，复核177输入/886产物共1063项哈希。索引runs/mpu-timing-boundary-review/20261028-183257-3c5eb2/summary.json，SHA256 7EA4422F2A4320B1B3D7DD083343E145D8E0A0EDAB4E5856F86D4315D90CD52F；independent-replay.json SHA256 7F0592A6570A3A0D51EAD92D863FF7D734A71D4FE0E74ABEAB7EF482522ADDE9。首版review仅因外部工具路径不在仓库而失败，183240-950fbe保留，修正路径快照后离线复核；没有硬件重跑。

自然回绕仍待验收。下一卡先分析长窗口观察协议可靠性与独立参考可行性，写明时效/误差/拒绝合同再实施，不能提高100 ms、删除校验或原样重跑挑样。原其它隔离/协议/资源缺项可独立推进，不因缺外部计时冻结完整目标。完整校准/100us/100us/20ms、完整资源/权限/FP/压力/watchdog故障/1小时及旧host联合FAIL均未签；完整1.2不变，仅N01关闭。

## 152. 正常APP组帧与错误恢复离线及实机验收 2026-10-28

先冻结MPU_APP_FRAMING_VALIDATION_v1，针对N15/N21/N24、K12.1实现八场景，不继续原样长跑时基。正式run_app_smoke.ps1新增显式FramingValidation，仅正常protected-app/role7允许；套件位于原PING/ECHO/LED/PWM之后、STAT之前，默认五命令行为保留。生产Rust/权限/arena/guard/栈/容量/实际ELF均未改。

八场景是192 B合法命令、四片写且LF单独发送、三行合并、空行/CR、00/7f/80既有过滤、四解析错误及fence、193 B溢出恢复、溢出后同一残行PING必须丢弃。每轮nonce、完整片段Base64、attempt/本地written、严格原始解码接收行及逐例结果保存；可靠回复按序/精确次数，line_drop诊断可在其前后但仅一次。每例3000 ms、片段40 ms与结束80 ms观察，任何错误/超时即停、不重发，最后安静空读跨截止也拒绝。主机分片不签IRQ/chunk边界，有限窗口不证明任意未来无迟到，健康背景不计健康通过。

| 当前离线样本 | 结果与范围 |
|---|---|
| runs/app-framing-tests/20261028-184902-395ec1 | 41通过；计划/字节/精确有序回复/独立诊断/负向、五种完整编排及实际CLI早拒绝/设备构造stub |
| runs/app-image-tests/20261028-184939-c01037 | 79通过；当前smoke/soak实际CLI、可信默认、错误用途/镜像/回执/lease/正式烧录边界。使用实际归档ELF矩阵，不声称重建或执行这些固件 |

三个初版FAIL保留：184509-0bb43d为ValidatePattern大小写行为与合同不符，显式case-sensitive补强；184523-9de90b为旧C#编译器不支持属性初始化，改兼容字段；184537-68bc2f为Cli碰撞Clear-Item别名，改唯一函数名。184553-54b583的40 PASS属于安静窗截止补强前工具。镜像184741-a90b67原79 PASS不改写，但收尾与helper修改重叠，不作为当前冻结输入证明；冻结后重执行184939-c01037。全属离线工具，不是内核失败或硬件重跑挑样。

证据runs/mpu-app-framing-review/20261028-185130-1a4745/summary.json，SHA256 70E46DAF560773B996195DBA73A73A5B5C2941AD5749627DD2B6BD973C96B5A2，164输入/718产物；校验当前测试源快照及正常release E9969561682D4F09F4A245AD9B4B67C0486620E3510648EA3090A02B0E1CF77D完整构建消费源匹配。无新H/Q/native执行、端点枚举、串口打开、烧录或复位。当前板态不另断言，沿151最终role8未认证状态。

上述为设备动作前的离线索引，不改写hardware_access=false。随后收到本轮正常APP安全确认，执行结果追加如下。

### 152.1 正常role7 F411一次执行

runs/mpu-app-framing-hil/20261028-185537-270856保存当前用户授权、唯一ST-Link和COM6在线/USB父关系及工具/源哈希，复用正式run_app_smoke.ps1 -FramingValidation -Flash。正式flash记录runs/flash/20261028_185543_f411-nucleo：STM32F411RETx、1800 kHz、--verify、同一role7 E9969561682D4F09F4A245AD9B4B67C0486620E3510648EA3090A02B0E1CF77D。随后打开串口并独立复位，无重试或其它刺激。

正常协议目录runs/smoke/20261028_185541_ba456c_f411-nucleo，五基本命令和八组帧场景均通过。nonce178b84、12写片段、14业务回复、2个line_drop，最大192 B命令完整187 B载荷回显；四片LF前无业务回复，三行合并输出有序，噪声按既有规则过滤，四个解析错误逐项返回后恢复。两处溢出恰各一个诊断，后续恢复ECHO正确，残行PING没有PONG；诊断与可靠回复按独立数量而非假定先后判定。末STAT头部实际line_drop=2、cmd_drop=0，只作本次字段观察，不签完整健康/资源。

启动第一条解码行混有复位前health残片及boot ok，原始记录保留，不将其清洗或作为干净启动、镜像或权限证明；task_banner_seen=false不补成true。固定nonce的新协议响应及正式烧录/verify分别作证，不用混合boot行替代。主机分片/有限安静窗、ReadLine而非线级完整捕获等限制保持；主机elapsed_ms不是RTOS时延。

### 152.2 独立重放与退出范围

不导入产品validator，独立按合同重建八个固定字节输入，核对计划Base64/byte数组、实际attempt/written、所有新活动后的严格接收行、顺序/精确次数及禁止LF前/残行回复，核对当前源/角色/ELF、端点、授权和正式flash_meta。索引runs/mpu-app-framing-review/20261028-185828-9b546b/summary.json，SHA256 286E1631AEE1FE5B99EC4745C58D6DD648C5A33F88D6ED12AE5C9F0D591BD8C4，174输入/920产物；independent-replay.json记录12片段/14业务回复/2诊断/五命令，五条启动行不认证。

全子进程退出，process_tree_unknown=false；板保留普通role7而非role8测量固件，结束运行态未额外认证。仅退出本批正常组帧/错误恢复F子项，不重复本批或旧静态根。下一批优先补五任务实际权限/代表性拒绝的最小实机闭环；完整K12、实际隔离/资源/性能/压力/watchdog故障/1小时、完整1.2及旧host联合FAIL未签，151自然回绕FAIL与未校准尺度保持，仅N01关闭。

## 153. 五角色隔离专用固件离线交付 2026-10-28

先冻结MPU_APP_ISOLATION_PROBE_v1，新增独立app_isolation_probe crate而不在正常protected_app中加入故障开关。直接引入生产BSP/内核/故障、五私有类型/实际worker包装和Manifest，原域/栈/guard、优先级、对象/通道/UART/RPC及服务授权保持。专用受控入口替代正常静态trampoline绑定，选定角色先验证Thread/CONTROL/PSP、自有数据/栈/Flash和正常CLOCK、伪造句柄/无权限操作拒绝，全部通过后才进入单一汇编故障指令；未选角色进入真实worker。故障检查失败另用UDF站点，不冒充目标拒绝。仅此专用Manifest的watchdog_ms=None，正常Some(1500)不改。

正式build_board增加F411-only app-isolation-probe、AppActor/FaultCase及独立target/source manifest/env恢复，role10/flags7、variant1..30对应五角色×六case。旧角色编码和身份对象形状保持；普通Features选择不产生role10。180 B只读APP_ISOLATION_SPEC列五域/栈/状态/scratch，实际DWARF交叉尺寸/成员偏移/长度；LDR/STR/BX与失败UDF按ELF实际指令检查。它是专用入口插桩，不是正常role7或两简化actor，不能据此签普通zeroed_static、所有服务或最终隔离。

| 本批执行 | 结果 |
|---|---|
| runs/mpu-app-isolation-offline/20261028-v1/build-20261028-191945-fa6352 | 34正式构建通过：30专用release、normal/timing双profile4个 |
| 四个普通/测量重建 | 完整ELF仍为E9969561682D4F09F4A245AD9B4B67C0486620E3510648EA3090A02B0E1CF77D、67E66C3ACA7758FED9D2C91F26A631697028CE9791F493279938A14B688C171F、FDA87385C810A0311AE06DCA92D8DAB8CD78D7D9F496E6017B1292C54CBBBF63、0A617F62FC97125448E8240451B28A52274B9F9D19FAAEF3D6ECD322A1B501D4，与原基线字节相同 |
| runs/host-tests/20261028-191541-8ac2c7 | 517执行/503不同名称通过，含新合同及身份边界；无新Q或Python栈审计 |
| runs/firmware-identity/20261028-192505-801b50 | 54检查/1实际专用ELF通过，合成57合法组合包括30新变体 |
| runs/app-isolation-tests/20261028-193406-371c5c | 2模型测试、30实际ELF和7用途/参数拒绝通过；正常smoke、默认HIL及两时基预检均拒绝role10，设备stub未触发 |

30 ELF均检查专用身份、45词描述、冻结布局/容量/guard、自有scratch与五实际类型DWARF、真实LDR/STR/BX/UDF及预期PC/地址；这是离线故障预期，不是CPU已发生故障。第一次191220-f4ff45构建因Sender scratch层级s.response_buf误写失败，修正为s.core.response_buf，原失败日志/回执/源hash保留。初始自动锁的较新转依赖已对齐，47 registry项与根锁版本/source/checksum一致，原锁保存在initial-lock；未执行硬件重跑。

证据runs/mpu-app-isolation-offline/20261028-193825-fea436/summary.json，SHA256 4E4AEE96961E38628EE3A3AF6E7E2DC514FE94437E59A4E4B657FED49D7C6712，259当前输入/400产物。正常生产MPU/SVC/调度/业务路径未改，普通ELF相同不等于专用固件资源已签；原静态依据按原范围复用，不重复未变根。没有端点枚举、串口打开、烧录/复位或新Q执行，板态仍沿152普通role7结束未认证状态。

下一卡先为正式run_mpu_hil增加显式独占role10，核对软件watchdog选项、当前来源/端点、正式烧录及实际故障任务/域/CFSR/地址有效位/PC，非停核观察至少10秒。入口/解析/清理离线门槛及当次专用故障确认满足后才烧录；默认HIL仍拒绝，不通过直接调试器旁路补样。30格hardware_access/fixtures_flashed/isolation/stable_halt均false。完整K02/K03/K14、普通APP最终权限、资源/性能/FP/压力/watchdog/1小时、完整1.2及旧host联合FAIL保持未签，151时基FAIL保留，仅N01关闭。

## 154. 正式隔离HIL首格失败及夹具修正 2026-10-28

### 154.1 编排与离线门槛

新增run_mpu_hil.ps1的显式独占-AppIsolationProbe，仅F411 release role10；普通smoke、默认HIL及计时模式继续拒绝。新后端复用原工具/来源/端点、正式Flash、全Flash及向量复位；不改原时基模式或生产内核。实际符号/DWARF绑定首记录、tick/trace/健康字段，支持已知常量地址偏移和优化片段，未知位置拒绝。串口所属子进程先就绪、PID/token匹配并原子arm，再独立复位；原始字节与pre-reset分开，64 KiB/90秒上限，错误停止并有界清理，无串口或清理证据不能整体通过。

采样固定三点、5.5秒间隔、单读1秒/总16秒、首读结束至末读开始至少10个保守PC秒；不签绝对计时。CFSR/HFSR与MMFAR/BFAR分开读取，不能跨DFSR间隙误配。DHCSR读清位原始保留，S_RESET_ST/S_RETIRE_ST不作逐位相等；后续实际观察复位、HALT/LOCKUP/SLEEP、调度/记录变化仍拒绝。观察器只许绑定读取，不通过写寄存器修复采样。

| 实际离线执行 | 范围 |
|---|---|
| app-isolation-observation-tests/20261028-202308-52f28b | 初版最终13模型/30真实ELF绑定；合成记录不计CPU |
| app-isolation-hil-tests/20261028-202318-efb735 | 初版最终11项编排、实际离线preflight、CLI拒绝/AST/所属进程替身 |
| timing-hil-tests/20261028-201831-63bdc9 | 38项共享端点/Flash/复位/observer/失败清理回归，无硬件 |
| app-isolation-tests/20261028-202131-c2db4c | 2模型/30 ELF/7用途拒绝，默认路径未误接role10 |

初始200547-099928因ELFStructs误传DWARF解析器失败，201609-1f999a因测试run字段遮蔽unittest方法失败，201625-cb4eda的AST白名单/外层PS退出码断言失败，均保留源码/错误。早期201006等通过只对应旧字段/相等判据，不作最终采样依据；未用其打开设备。

### 154.2 F411首格与停止

用户明确当前板为独立测试板、仅板载串口且无外接设备，允许后续测试并要求不重复询问运动断开；授权原文在runs/mpu-app-isolation-batch/20261028-v1/authorization.json。每格仍自动核对唯一ST-Link 0483:374b:02290191523200213638414B及COM6在线父关系。

固定批次run-20261028-202552-085092仅执行第一格command/peer-read。实际HIL目录runs/mpu-app-isolation-hil/20261028-202559-e39c81：软件IWDG选项允许，正式1800 kHz verify烧录旧1B0F4DF58B9D66D629D79918ACEA9A2C02D81A75F168B836D66A9BD5828C6E05，全Flash137640 B匹配，向量PC=0x08000198/SP=0x20020000核对，debug/freeze归零后独立软件复位。

首份RAM在19.6853 ms往返完成，但发布记录为pid1/命令域、exception6、CFSR0x10000/HFSR0、有效位19、PC0x0801bfe6；406 B原始串口同样是一条UsageFault记录。PC对应独立app_isolation_failed的UDF#1，而非目标LDR0x0801bfdc。后29格未执行，第一份即拒绝，未取得10秒稳定窗口；不能因真实MPU启用或fault出现而算跨域拒绝。该批FAIL保持，无自动重试或普通APP恢复。

serial.process.json确认exit0/closed、observer.result.json确认所属进程停止，process_tree_unknown=false；observer的受控终止exit1不当固件故障。板上保留旧专用故障镜像，watchdog从启动未启用，等待后续明确批次复位；不是普通健康APP运行状态。

### 154.3 离线修正与剩余范围

源码及实际反汇编显示前置入口非特权读取MRS PSP，再要求其落在栈内。按特殊寄存器权限语义不能用此值检查活动栈，修为MOV ip,SP并保留Thread/CONTROL和范围检查；故障Handler的可信PSP读取不改。没有直接采样故障前MRS返回值，不虚构r12=0的实测。另核对scheduler初始化先创建Idle、随后TRACE_COUNTERS.reset，五APP产生5个创建事件；原观察预期6错误，不是OS漏建Idle。观察协议升级app-isolation-observation-v2，不放宽目标异常/PC/地址或10秒要求。

新正式代表构建runs/build/20261028_202942_90c2ff_f411-nucleo_release_app-isolation-probe通过，ELF A6BD04901E24724664C982AC6E042E445F2F0647B8C70A75B291F319CCB614E7。新旧完整消费源集合相同，仅stimulus.rs哈希变化，生产MPU/SVC/调度/业务/权限/容量未改；before函数228→226 B，实际活动SP指令已变，未重建普通role7/8或新执行Rust宿主/QEMU。

独立复核runs/mpu-app-isolation-review/20261028-203217-b7c963/summary.json直接解析原始词/串口、对照UDF符号、核对创建计数/清理，并保存新旧objdump/消费源差异；不调用产品validator，不访问设备。当前v2测试203058-710d14为13模型/30合成变体但仅1个实际ELF计划、matrix_complete=false；203108-688cdb为11项编排通过。旧30格已因源码变化失去当前可验收资格，不能把这一个修正版或合成变体凑成30格。

下一批须重新构建30格、完成当前v2的完整ELF/来源/指令和编排门槛，再另开硬件批次，不从第二格续跑。修正版未烧录，原失败不改判。完整K02/K03/K14、普通APP最终权限、资源/性能/FP/压力/watchdog/1小时与完整1.2仍未签，151自然回绕及旧host联合FAIL保持，仅N01关闭。README无新增普通产品入口，本批同步架构/手册/测试范围和开发/测试日志。

## 155. 隔离矩阵离线重建与首版范围修订 2026-10-28

### 155.1 实际离线结果

报告154的活动SP/创建计数修正后，使用原正式构建入口重建完整矩阵，不将一个实际ELF和30合成变体混算。以下运行均结束，无新硬件访问。

| 执行与原始证据 | 结果与边界 |
|---|---|
| `runs/mpu-app-isolation-offline/20261028-v1/build-20261028-203932-0463e7/` | 34正式构建完成：30专用release及normal/timing双profile4个；hardware_access=false |
| `runs/app-isolation-observation-tests/20261028-205435-ef0bc9/` | 13模型、30实际ELF读计划，matrix_complete=true；不是硬件故障记录 |
| `runs/app-isolation-tests/20261028-205445-5b5a6f/` | 2模型、30实际ELF身份/布局/DWARF/指令及7用途拒绝通过；设备stub未触发 |
| `runs/app-isolation-hil-tests/20261028-205455-b44184/` | 11编排/CLI/离线preflight检查通过，hardware_access=false |
| `runs/mpu-app-isolation-offline/20261028-v2/20261028-205644-a228c4/summary.json` | 独立Capstone/ELF审查34回执、完整消费源及实际ELF；30入口检查MRS CONTROL/IPSR后MOV活动SP，无MRS PSP，保留30份原始反汇编；不导入产品validator或操作硬件 |

独立审查摘要SHA256为45AD2C6350E01E65A1DDE2A0470E2EE33E1351EBED42367E46FF01DA7DC34F7B。command/peer-read修正版完整ELF为A6BD04901E24724664C982AC6E042E445F2F0647B8C70A75B291F319CCB614E7。normal release/debug与timing release/debug四完整ELF依次仍为E9969561682D4F09F4A245AD9B4B67C0486620E3510648EA3090A02B0E1CF77D、67E66C3ACA7758FED9D2C91F26A631697028CE9791F493279938A14B688C171F、FDA87385C810A0311AE06DCA92D8DAB8CD78D7D9F496E6017B1292C54CBBBF63、0A617F62FC97125448E8240451B28A52274B9F9D19FAAEF3D6ECD322A1B501D4，与原基线字节相同。

共享HIL的38项沿报告154未变消费源范围复用，未新执行Rust宿主、QEMU或栈审计。未枚举设备、打开串口、烧录或复位。板仍保留154旧专用故障镜像、watchdog关闭；首格UDF不是目标MemManage的原FAIL保持，新矩阵isolation/stable_halt/complete_goal均未通过。

### 155.2 批准的范围决定，不是运行结果

用户明确确认“移出首版必选，保留可选回归”。CNC业务、Sender迁移N14、GRBL/作业容量/Fake Bridge成为OPTIONAL；不删除源码、固件或旧失败，也不将其记PASS。任务/域隔离、SVC/权限/浮点现场、严格截止、复制消息与通用RPC、UART/IRQ、日志公平、控制/健康/watchdog、资源/性能、H/Q/兼容/F411及1小时负载仍必选。100 us/100 us/20 ms、适用10000次交错、专用至少10秒停机与正常硬件复位门槛未降。

手册1.160修订最终条件、N/K适用性与签收，11.13明确下一卡先盘点命令/RX/TX/健康对Sender依赖，冻结CNC独立正常清单/权限/预算/身份，再作最小实现和受影响复验。当前无已验收的新参考固件，不把role7/8/10改名或把专用actor当正常任务。原五域内存/容量/授权仍属于可选CNC基线，本轮未改布局或回收Sender空间。

旧host联合FAIL含健康进度问题，151自然回绕FAIL属通用时基，不能据CNC可选自动解除；绝对尺度无外部计时参考的限制仍保留。仅N01原契约交付关闭，新候选适用性尚待补充；整体仍部分交付，N25不关闭。本轮同步架构/手册/TESTING/开发及测试日志，README不新增未交付产品能力。

## 156. 四任务参考清单与契约冻结 2026-10-28

### 156.1 交付与适用范围

按手册11.13第一卡盘点真实源码，确认普通STAT必查Sender、未知GRBL文本可走转发、命令ServiceIo强制Sender端点、启动固定五镜像及BSP非Bench路径双UART初始化，不能仅删Sender任务。RX/TX/健康生产循环无Sender业务状态依赖，可复用。服务契约第8节固定保留命令/边界、参考STAT差异、CNC拒绝行为及实际所有者/权限/资源；这些行为尚待运行实现，不作实测结果。

新增`src/reference_app_config.rs`，四角色顺序命令/RX/TX/健康、优先级1/2/3/4、原四域地址/栈/guard、动态身份与正常健康成员。九对象、五通道、单AppUart和一个RX统计RPC，客户端为命令/健康、服务端为RX；旧CNC槽2/6/7未定义、不重用。只健康有ClockNow，命令不授未使用LogSubmit；无原型/PROBE/FPU权限。正常watchdog仍Some(1500)。

五通道有效载荷9824 B、28槽，仍在原11552 B/37槽池内；这是配置容量，不是静态RAM节省。原Sender32 KiB分区保留未分配，不调整链接/内核/MSP/guard，传输COPIES/元数据/驱动静态驻留仍按未来实际ELF核对。模块当前仅被host直接编译，未接main、静态入口、四镜像事务或BSP。protected-reference/mpu-reference/role11是冻结的后续入口选择，脚本/身份尚未实现，不能误报构建或烧录支持。

### 156.2 实际宿主执行

正式命令`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_host_tests.ps1`，产物`runs/host-tests/20261028-211413-8b9b10/`，exit0，525执行/509不同名称，146项来源哈希。新增套件实际8执行：六个清单测试和两个引入生产核心的内联测试，不将840种参数分配计为840个测试体。

| 新清单H检查 | 断言 |
|---|---|
| 全部840合法四身份分配 | 独立预期授权表×实际任务/空槽×九对象×27权限逐项一致；旧CNC三句柄所有操作均InvalidHandle，未分配TaskId无权限 |
| 全部840身份的资源绑定 | RX服务器、命令/健康两客户端、唯一AppUart及四健康成员/唯一manager准确；未绑定UART/错误CNC槽拒绝 |
| 身份拒绝 | Idle、重复、8/31/32/usize::MAX在构造和移位前拒绝 |
| 容量与隔离存储 | 五通道固定深度/上限、28槽/9824 B；分别恰满后额外发送Full，其他已入队通道计数不变 |
| 域与host类型布局 | 四域精确地址/栈/32 B guard、原型权限0、域互不重叠且不借Sender；生产ImageLayout按host类型规划可容纳 |
| 线级对象编码 | 九句柄与原对象槽/类型编码一致，未重编号填补CNC空槽 |

不把host 64位Bootstrap布局当ARM布局或CPU权限验证；没有调用镜像初始化写物理内存，未执行新native/QEMU、Python栈审计、设备枚举、串口、烧录或复位。旧CNC/可信宿主测试保留执行，不因移出首版而删除。原五任务运行源码、MPU/SVC/调度/布局未改；当前新增数据配置不能继承旧固定ELF或F411通过结论。

### 156.3 下一动作与未关闭条件

下一卡先实现参考命令路径：STAT只取RX/健康/UART/队列及实际任务，CNC命令词返回ERR unsupported，未知GRBL文本不查Sender；适配结构不保留伪造/无效Sender句柄。然后接四类型静态入口/事务、所需UART及中断策略、正式模式/身份/来源边界，逐步验证，不改原可选CNC行为或调度/截止契约。

板仍为报告154旧专用故障镜像、watchdog关闭；首格UDF仍FAIL。旧host联合健康进度、151自然回绕FAIL及无外部计时参考限制保持，不因清单H通过而豁免。N01原契约关闭记录保持，本次补实现输入，不关闭N02-N25适用必选部分；整体仍部分交付，N25不关闭。同步手册1.161、架构、服务契约、TESTING与开发/测试日志，README无新增未实现入口。

## 157. 无 Sender 命令路径与旧配置回归 2026-10-28

### 157.1 生产改动与边界

按手册11.13第二卡先解除命令侧耦合。`command_worker::Io`只保留公共命令/输出、RX统计、控制、健康/UART/任务查询与心跳/睡眠，Sender请求移到`SenderIo: Io`。旧handle/cycle/run要求SenderIo，新增reference_handle/reference_cycle/reference_run仅要求Io；以私有静态协议类型共用8条批次、20 ms首接收/后续Poll、私有line复制、心跳和批后sleep1 ms，不新增运行期函数指针或用户闭包，更不进入SVC执行业务。

参考STAT只取RX/健康/UART/队列和实际任务，不调用Sender或输出CNC行。首个完整命令词CNC按大小写/空白规则输出ERR unsupported，包含无子命令及错误子命令；未知GRBL文本/CNCX等输出ERR unknown，无查询/注入。基础命令、控制错误、RX未知/必要错误和只重试未提交记录的背压语义共用原实现。长度/UTF-8验证先于服务调用。

服务适配改为`ServiceIo<S>`：SenderEndpoint显式含两个真实句柄，NoSender为无字段类型；只有前者实现SenderIo，不用哨兵填充。原protected_app继续构造SenderEndpoint；参考类型尚未接正常四任务入口。类型限制防误接线，不替代内核MPU/身份/逐操作授权；猜句柄或构造其他调用仍须CPU/SVC负向验证。

本批没有改CommandPrivate、域/栈/guard、对象授权、SVC ABI、内核等待/调度/MPU或BSP。生产命令泛型与调用图已变，新ELF不是原完整二进制；旧固定地址/栈合同及报告155三十格仅保留原输入范围，不作当前候选通过。待正常接线收敛后重绑受影响根，不现在重做未变内核或重建旧CNC整矩阵。

### 157.2 实际执行

| 正式执行与产物 | 结果及范围 |
|---|---|
| `runs/host-tests/20261028-212907-8582d2/` | 532执行/516不同名称通过，146来源；命令套件19执行，原12保留，新增7个参考行为测试 |
| `runs/qemu-mpu/20261028-213003-55def2/` | debug，host时钟，command-worker单进程PASS；真实MPU/生产SVC/PendSV、五实际worker与测试I/O |
| `runs/qemu-mpu/20261028-213119-e4e803/` | release，同一有界旧CNC用例单进程PASS；不是新参考路径CPU样本 |
| `runs/build/20261028_212918_87b908_f411-nucleo_release_protected-app/` | F411原正常role7 release正式构建通过，未烧录 |
| `runs/build/20261028_213013_68ac54_f411-nucleo_debug_protected-app/` | F411原正常role7 debug正式构建通过，未烧录 |

命令均使用现有正式run_host_tests、run_qemu_mpu和build_board入口；没有直接cargo或设备旁路。两F411完整ELF依次为6716664D5CFB1C6B451415F9227098EEF5C1D0D82F6116B3382775DF27965FB8、B3BCBDFFF9CFA7FC9FEA04123325A59EA716B2CAFED10F302D8F8F31D21BE28D，构建回执/map/来源与日志在各自目录。原role8/专用30ELF未重建，不将其旧source receipt视为当前。

七个新增H测试使用仅实现Io、不实现SenderIo的测试类型，覆盖：基础命令/设备操作；15个CNC完整词输入与11个未知/相似前缀/GRBL文本；STAT实际pid0/2/3/5/7和无CNC记录；两个RX超时未知、权限错误及9项任务列表拒绝后恢复；LED/STAT背压无重执/重取；20条积压只消费8条且sleep；192 B完整ECHO/下一PING、193/usize::MAX坏长度与无效UTF-8无新增服务副作用。H调用假设备，不证明SVC权限或物理输出。

Q两次各保留原16步旧CNC/控制/完整STAT/TASK和健康，动态APP pid2-6、零原型权限，协议/等待与启动断言由原正式验证器检查；测试watchdog启动一次，debug/release分别观察feed28/29。该计数不是物理看门狗复位、无饥饿或WCET证明。debug命令最终采样栈低水位190/1016字只属于该Q镜像和负载，不移植到F411或当完整余量；没有重跑完整Q/多板/性能/1小时。

### 157.3 后续与保留问题

命令子项实现和H、旧配置定向Q/构建已交，四任务正常发布/BSP和正式protected-reference/mpu-reference/role11仍未实现。下一卡接既有四私有类型的静态入口/整批预检发布、所需UART及中断策略、正式模式/身份/来源拒绝，再运行真实四线程CPU闭环；旧CNC入口/身份不改名冒充新候选。新参考服务适配尚无CPU样本，不能由旧五任务Q通过外推。

没有枚举设备、打开串口、烧录或复位，板仍为154旧专用故障镜像/watchdog关闭；首格UDF仍FAIL。旧host健康进度/151自然回绕FAIL、外部计时准确度、完整资源/性能/故障/watchdog/1小时仍未签，N02-N25适用必选部分不关闭。同步命令说明/服务契约、手册1.162、架构、TESTING及开发/测试日志，README无新增未实现命令。整体仍部分交付。

## 158. 四任务生产启动与独立正式配置 2026-10-28

### 158.1 生产入口、BSP 与身份

新增reference_app，将CommandPrivate/RxPrivate/TxPrivate/HealthPrivate的StaticTask固定到四实际生产入口，逐入口确认非特权Thread；命令调用reference_run/ServiceIo<NoSender>，其余复用原run/ServiceIo。reference_boot用原DOMAINS/优先级及zeroed_static描述四镜像，动态规划身份后构造Manifest，调用现有create_protected_health_system全资源事务；描述阶段不写arena，完整预检/初始化/提交仍由内核负责，不新建另一套TCB/MPU流程。

共享protected_startup按可信构建选择reference_boot，保持BSP/核心配置、MPU、prepare、发布、启动顺序；注册启动正常watchdog后不追加日志/等待。原protected_app/protected_boot和可信CNC应用模块在参考配置不装配，默认APP/Bench/role7不改名。主工程新增mpu-reference隐含mpu，正式build_board支持F411-only protected-reference，独立role11/variant0/flags3；混合probe/layout/timing/Bench/uart-probe或不支持板型拒绝，不静默降级。

参考BSP不配置PA9/PA10串口、不初始化USART1；只启动应用USART2，完整InterruptPolicy只允许IRQ38。原模式仍使用37/38，控制与健康watchdog、原时钟和核心异常策略不变；内核SVC/MPU/调度/严格截止未改。原kernel64/MSP8/USER56 KiB及四域/guard保持，Sender32 KiB未回收；旧CNC驱动静态存储是否被链接按ELF计，不凭单UART宣称节省全部RAM。

### 158.2 实际离线执行

| 正式执行与原始产物 | 结果与限制 |
|---|---|
| `runs/host-tests/20261028-214505-052d4a/` | 540执行/522不同名称，149来源，exit0；新增reference_boot套件7执行（五个专属测试、两个核心内联项），另增加一个单UART策略测试 |
| `runs/host-tests/20261028-214611-f1a169/` | ReferenceStartup焦点10项通过；同一protected_startup源码、参考boot/设备/提交host doubles，不是CPU |
| `runs/build/20261028_214354_c20a71_f411-nucleo_release_protected-reference/` | 新参考release正式构建通过，未烧录 |
| `runs/build/20261028_214516_9eee4d_f411-nucleo_debug_protected-reference/` | 新参考debug正式构建通过，未烧录 |
| `runs/build/20261028_214700_57a397_f411-nucleo_release_protected-app/` | 原五任务role7 release兼容构建通过，未重跑全部多板/全部配置 |
| `runs/firmware-identity/20261028-214821-6c872d/` | 59检查/两个实际参考ELF通过；合成合法组合58种，错误板型/flags/variant/用途拒绝，原身份对象形状保持 |
| `runs/mpu-reference-build/20261028-v1/boundaries-20261028-214954-39198f/` | 五项实际正式CLI拒绝及原始日志：不支持板、两类probe参数、旧CNC smoke、默认专用HIL；无设备启动tripwire触发 |

新参考release/debug完整ELF为A5E7C381DB83682519593DDEBAF21ABD77B77F93E4421425CD8CCD4EA332856D、7482515B6925229E30EB7347E38B263C25A83839B030F89742FB4A76C6E244AD；旧role7 release为1C3BB576A015FB05603BC8EEBE9CF8E44BD7357D826669910B8CA31610EE3601。构建目录各有回执、来源hash、map、原始日志及ELF。参考两ELF的nm日志确认四reference_app入口、reference_boot注册、生产首次启动/SVC存在，无旧APP/Sender/probe入口；不由符号存在推导其实际执行或权限安装成功。

reference_boot H使用生产四镜像描述和ImageLayout/plan_batch纯逻辑，保留Idle及一个无关可信槽，实际规划pid2/3/4/5并核对全部通道/RPC/UART/授权/健康参数；测试末镜像重叠、槽容量、规划错误、非法身份及提交double错误后的重试。任务入口是不会进入的host函数，提交double不初始化物理内存；这些结果不替代内核实际事务原子性或ARM启动。

共享身份纯模型覆盖256种特征组合；PowerShell读取器实测角色11的实际Flash只读记录及两种profile入口结构。正常CNC smoke和默认专用HIL仍拒绝role11，不放宽旧判据，也没有新参考串口验收。原watchdog启用是源码/配置事实，尚无该固件的物理启动/喂狗/复位证据。

早期失败保留：host214403-a21220因新测试在泛型N上下文直接比较固定4数组而编译失败，修为切片比较，不改生产内核或放宽断言；原stderr/回执/源hash保持。首次identity子命令未指定会话ExecutionPolicy，脚本被PowerShell阻止，未进入测试；补齐与正式入口一致的参数后执行上述独立样本，不将未启动计通过。

静态段早期核对仅为范围检查：参考release/debug的.data+.bss+.uninit合计27864/27996 B；包含原固定池/驱动驻留，不含任务arena/MSP运行峰值。map/链接通过不是完整运行余量、异常嵌套或时限签收，不从旧固定ELF继承绝对地址合同。

### 158.3 未执行与下一卡

本轮无新QEMU执行、设备枚举、串口、烧录或复位；板仍为154旧专用故障镜像/watchdog关闭，首格UDF FAIL保持。旧host健康进度、151自然回绕FAIL和外部计时准确度限制不因构建成功而解除，完整资源/性能/故障/watchdog/1小时未签，N02-N25适用必选部分不关闭。

下一卡通过正式QEMU入口运行同一reference_app/reference_boot/共享启动、真实MPU/SVC/PendSV与设备测试适配，验证四真实循环、参考协议/192边界、双客户端RX统计、健康/watchdog调用、持续进度及pending保留；测试I/O替代设备而不复制简化任务。CPU结果也不替代F411。之后再固定受影响候选资源/来源和参考smoke/soak工具，避免先重做旧静态根或CNC三十格。手册更新1.163，架构/服务/命令/身份/脚本/README/测试基线及开发/测试日志同步；README只声明已验证的实验构建，不宣称发布。

## 159. 四真实任务参考配置 CPU 闭环 2026-10-28

### 159.1 范围与实际执行

正式run_qemu_mpu新增reference-app/独立cortexos-qemu-reference二进制，只启用mpu-reference，不编译mpu-probe。直接引入完整生产kernel/task/timer、四reference_app入口、reference_boot与protected_startup；板适配和UART/LED/PWM/watchdog为可信测试I/O，任务循环/私有类型/服务授权、SVC/切换汇编及等待协议均为原生产源码，没有复制简化actor或修改生产src。

启动涂色全部原五arena，在第四TaskCreate验证四真实私有状态清零、动态身份/优先级、R0/PC初始帧。每次SVC的链接包装器先检查身份/基本PSP帧完整范围/非特权、实际Flash/当前arena/guard编码及额外区域禁用，再调用未变生产分派；只写测试计数和MPU区域选择寄存器并恢复选择，不改用户帧、映射、CONTROL或操作结果。额外观察器占用MSP/执行时间，不是目标资源或性能证据。Q实际支持8位优先级，显式区分F411产品4位，未模拟4位硬件。

| 正式入口与原始产物 | 实际结果 |
|---|---|
| runs/qemu-mpu/20261028-221922-b867a7 | host时钟debug，普通0/pending1两个进程通过，183输入；feeds21/22、ticks6011/6006 |
| runs/qemu-mpu/20261028-222004-1f2a6c | host时钟release，普通0/pending1两个进程通过，183输入；feeds23/23、ticks6007/6003 |
| runs/host-tests/20261028-221940-a5784f | 默认完整H544执行/526不同名称、151输入通过；新增四项纯参考selector/刺激/回复测试，不是CPU验证 |
| runs/qemu-mpu/20261028-222103-7124e6 | 原配置debug command-worker、protected-startup参数0/6共三进程通过；定向兼容，不称完整矩阵 |
| runs/mpu-reference-cpu/20261028-v1/parser-controls.json | 实际正式解析函数144控制通过：四原文正向及140缺失/重复/错误角色/身份/数值/权限/selector拒绝 |

新Q debug/release完整ELF分别为B3273AE592E9E1B97025F18F8A9B30856E500A804E42805E757D034EBCD4AA05、5F4B87263A405B41099F3B0F9EA326071C0793EB59165C157414B118A025F946；各两进程使用同一profile ELF。原始命令、stdout/stderr、版本/时钟、来源hash和结果在各目录。汇总runs/mpu-reference-cpu/20261028-v1/summary.json复核399不同当前输入和94原始产物；不是新增399测试。F411参考双构建的149输入逐项未变、ELF hash匹配报告158，复核复用，不另称新构建或烧录。

### 159.2 有限断言与保留失败

每进程17步：PING/ECHO/LED/PWM及错误、三个完整CNC词明确不支持、CNCX/GRBL文本不转发、双命令组帧、四碎片组帧、192 B完整命令、193 B丢弃及同输入后续PING恢复、完整STAT和Idle加四实际TASK。精确23条可靠记录，无额外可靠回复；line_drop1/cmd_drop0，健康live5/hb4/stale0及采样输出。四角色均调用心跳和睡眠；command/health各通过实际RX RPC提交/等待一次，句柄绑定仅RX路由；等待started守恒、failed/cancelled0、最终pending2，预留Sender32 KiB未被改写。不是高压公平、10000交错、1小时、所有等待模式或完整取消/未知结果验证。

pending1在任务发布后tick0挂起SysTick/PendSV，首切换同command身份、没有新PendSV请求及任何任务SVC，初始PC/CONTROL3/EXC_RETURN基本帧保留；实际首切换tick均2。原“≤1 tick”不是生产契约：较高优先级SysTick可在host时钟下重挂，不能用该上界判断PendSV丢失。最终按零新请求/零SVC/初始现场证明既有请求被执行，不以时间拟合代替因果；普通0不是预置pending用例。

保留两个初始失败：221617-4432f8的特权观察器试读当前command guard，实际MemManage/DACCVIOL/MMARVALID、MMFAR20019000、EXC_RETURN FFFFFFF1，发生在Handler最终检查而非任务越域；修为读MPU寄存器，不关保护或放宽区域。221803-05f667的普通0已过，pending1因夹具自加≤1 tick断言失败；上述因果断言替代，原生产策略、阶段12000 tick及主机60秒期限不变。失败日志/ELF/源码快照和hash留原目录，不改判为PASS。首个解析控制命令被本地ExecutionPolicy阻止，未启动测试；正确Bypass子进程执行一次并保存144控制回执。

### 159.3 尚未验收

未枚举设备、打开COM、烧录或复位，板仍为154旧专用故障镜像/watchdog关闭。本轮未跑参考F411、浮点/越域故障矩阵、完整Q/调度/多板矩阵或Python栈审计；Q低水位仅属于带观察器镜像/该负载，不签目标运行余量、物理UART/IRQ、LED/PWM、watchdog复位、微秒或时钟准确度。

旧host联合健康进度、151自然回绕、154首格UDF FAIL及外部准确度限制均保持；新参考短时通过不能关闭旧失败或整体N/K。下一卡限四任务候选资源与必选覆盖重绑定，再适配参考正常smoke/soak工具和后续实机；不重做未变静态框架或旧CNC三十格。手册1.164/1.157及架构、服务/启动/命令、正式测试说明和日志同步，仅N01原契约关闭，整体仍部分交付。

## 160. 参考候选资源与四个基本PSP根 2026-10-29

### 160.1 固定输入与原生实际资源

本批从10月28日晚持续到29日，归runs/mpu-reference-resource/20261028-v1。只复核报告158的实际protected-reference/role11双ELF，149构建输入、完整ELF/map与身份一致；没有新构建、生产修改、Rust H/Q执行或硬件操作。复用现有stack_audit、Thumb映射/基本现场合成及具体Idle/健康检查器，不新建通用分析引擎、不用旧ELF地址填当前预算。

正式原生ELF仍为release A5E7C381DB83682519593DDEBAF21ABD77B77F93E4421425CD8CCD4EA332856D、debug 7482515B6925229E30EB7347E38B263C25A83839B030F89742FB4A76C6E244AD。extract.ps1分别保存构建回执/源码、ELF/map、nm/labels/20个实际根、完整原始图及工具/命令/退出记录。release218/debug3163个有尺寸函数；原图未知保留，不以派生条件去修改原提取结果。

| 原生资源/条件基本PSP B | release | debug | 结论边界 |
|---|---:|---:|---|
| Flash加载跨度 | 123156 | 347756 | 512 KiB内，非性能或运行批准 |
| 内核静态跨度 | 27864 | 27996 | 14具体owner25972 B，其余1892/2024 B；不含PSP/MSP峰值 |
| Idle | 116 | 376 | 可用512 B，仅fresh-init/无定时器回调注册 |
| RX | 428 | 1736 | 可用2016 B，完整实际静态入口/普通callee |
| TX | 212 | 1688 | 可用2016 B，完整实际静态入口/普通callee |
| 健康 | 1136 | 3712 | 可用4064 B，十生产者/72参数/实际接收者/限定formatter |
| 命令与完整MSP | 未闭合 | 未闭合 | 不转移旧命令值或旧3828/7576 B生命周期 |

reference-resources.json核对实际ALLOC/LOAD、正常Reset和MSP2001E000..20020000、role11记录、无旧APP/Sender/probe入口、14静态owner范围/不重叠。四私有状态原生DWARF分别908/276/516/624 B，对齐4/4/2/4；头共同8 B由两个32位指针及实际保留DIE/冻结源对应，不伪造优化器未保留的逐T DIE。几何是来源绑定的生产ImageLayout约束，不是注入域描述符或F411初始化结果。

原64/56/8 KiB分区、四任务arena合计24 KiB及Sender32 KiB预留不变；五通道用28槽/9824 B，内核池仍37槽/11552 B。CNC rings272/1040 B仍链接，不能宣称已回收RAM。USART1函数仍在向量图中，但当前策略不使能IRQ37；预算支持拓扑必须取真实F411四位/单IRQ38，不沿用Q八位或旧双UART。

### 160.2 实际分析执行与失败保留

- survey-20261028-223157：原生布局/owner/ABI、实际PendSV序列及RX/TX条件基本PSP双profile通过；先前223109错误要求每T的Bootstrap DIE均存在而拒绝，源/回执保留。修为共同两指针结构+原生保留DIE，同时四状态ABI仍分别严格核对，不放宽容量。
- direct-20261028-223501：Idle空队列/已初始化无链接注册合同、实际回调前缀、所有直接callee、无FP/CONTROL写及基本现场合成双profile通过；六个额外frontier/错误gap/回调指令反例拒绝。此合同不覆盖Bench/任意可信注册或DMA。
- health-20261029-000004：重新解析当前native构造实例后，十格式点/72参数、实际参数副本/常量/回调/Record接收者、全部受限格式化和完整入口成本双profile通过。health-controls-20261029-000138复用原16项来源/参数/回调/签名/Option<bool>等拒绝控制通过，不是16次CPU竞争。

四个健康适配失败原样保留：223733要求原CNC配置的全部构造器可按旧标识绑定；223828仅换DWARF绑定仍拒绝本镜像未链接的旧实例；235719/235836的新清单漏收new_display，后者diagnostic定位diagnostic_health的13参数而pending为空。最终沿原库存规则完整收集当前new_display/new_v1/new_const，由原生产者/类型/常量检查逐点核验，非删参数或把未知成本填0。初健康空输出目录和所有失败stderr/入口源码仍保留；没有证据将这些工具失败记为固件越域或溢出。

summary.json汇合来源/实际ELF/原始执行、22拒绝控制及当前四根，159的399输入/94产物逐hash复核复用，不重跑H/Q或声称新通过。各阶段入口版本按其entry.py/回执绑定，不能宣称初始失败也由最终脚本执行。

### 160.3 下一卡与未签收

下一卡只补新参考命令：release的五个fmt::write间接站点、debug另一个reference_handle枚举表；限定当前生产者/默认格式/Record接收者与全部枚举分支，再绑定当前完整MSP生命周期和运行支持边界。已绑Idle/RX/TX/健康不重做，旧五任务命令/启动/MSP绝对地址不继承。

四条件值虽小于容量，不等于已接受运行余量、真实峰值/WCET或全部CPU现场。必选覆盖、跨域故障/FP、参考测量身份/4096与64 B增量、性能/准确度、watchdog/1小时和完整N/K仍未签。无枚举/串口/烧录/复位，板仍为154旧专用无watchdog故障镜像，所有旧FAIL保持。手册1.165/1.158及资源70、架构/服务/测试日志同步，整体仍部分交付。

## 161. 参考命令条件基本PSP与当前五根汇合 2026-10-29

### 161.1 当前固定输入与判据

本批只补160未闭合的参考命令PSP，归runs/mpu-reference-command/20261029-v1，继续使用158实际role11双ELF和未变149构建输入；无新生产修改/构建/Rust H/Q/F。参考release/debug完整ELF仍为A5E7C381DB83682519593DDEBAF21ABD77B77F93E4421425CD8CCD4EA332856D、7482515B6925229E30EB7347E38B263C25A83839B030F89742FB4A76C6E244AD，不以旧命令值或Q水位填新候选。

catalog.json固定reference_handle/basic/parse_error/tasks与command_output五生产者的人工源码审查域：16格式点/14族/36参数，仅&str/bool/u32/command_output::Value四个Display目标。源文件仍包含八个可选CNC格式点，但实际参考静态入口不可达相应SenderIo/GRBL路径。此为冻结源码/真实编译点交叉核对，不冒称用文本计数实现Rust解析器，也不将可选源码删掉当验证。

debug reference_handle表从旧handle的+174变为当前+168，重新关联实际DWARF的12 B Result<ParsedCommand,ParseError>：tag偏移0/Err值17、错误字段偏移1；真实BL parse_command的sret栈地址、tag读取/相等守卫、错误字节到r1索引完整核对，ParseError五种0..4全收费。现有具体表/CFG/SP/只读映射检查器保留所有旧可达调用，不缩枚举范围、不忽略未知。

### 161.2 实际执行与结果

| 原始产物目录/回执 | 结果与范围 |
|---|---|
| review-20261029-001559 | 双profile生产者/接收者/枚举及完整命令普通链通过；debug16构造点/36参数，release13个Display字面量站点/六个Record格式调用，四目标闭合 |
| controls-20261029-001952 | 28个现有命令来源/类型/参数/默认格式/实际指令/字面量反例及4个新枚举/来源反例通过；不是CPU或压力次数 |
| review-20261029-001247 | 初始工具FAIL保留：实际当前生产者已核验，formatter却仍要求旧五目标，当前精确域是四目标；未改判原执行 |

当前命令普通链release884/debug2972 B；检查全可达指令无FP/CONTROL写，沿实际静态入口和PendSV基本软件40/硬件32/最多4 B对齐合成为960/3048 B。相对4064 B可用量，静态差额3104/1016 B不是接受余量、WCET或真实运行峰值。`worker.json`保留所有函数/调用点驻留/条件回调与实际字节，原始160图仍保持未知，未将局部模型写成全局证明。

源域变化只排除当前不可达的CNC生产者/usize/u16族；原编译字节/参数/默认格式规则不放宽，formatter目标数改为当前精确四个后通过。原28控制的计数改为当前16/14/36，缺类型/unsigned-sign刺激改用实际u32；原尾片段/字面量反例作用于当前STAT tail，不虚构CNC覆盖。另4项错误Err标签、丢失相等守卫、把Result tag误当错误索引、五变体缩成四变体均在对应判据拒绝。

160的其余四基本根和布局/owner依同一ELF/原始100产物与当前来源复核复用，不再执行分析。汇合当前五基本PSP的release/debug：Idle116/376、RX428/1736、TX212/1688、健康1136/3712、命令960/3048 B。适用性仍限无FP/CONTROL写的固定正常生产域及基本保存；不是测量/Bench、任意Arguments/可信回调或全部CPU上下文。

### 161.3 下一步与边界

下一卡限当前MSP六普通运行根、真实SVC/PendSV/故障入口、F411单UART支持拓扑与完整启动生命周期。不能直接继承旧五任务3828/7576 B，不重做这五个PSP；接着仍需运行余量/必选覆盖、正常验收工具与参考测量身份/实际压力。

无设备枚举/COM/烧录/复位，板仍为154旧专用无watchdog故障镜像；旧host健康进度、151自然回绕、154首格UDF等FAIL均保持。完整MSP/资源、FP/权限/时序/性能/准确度、watchdog/1小时及全部必选N/K未签。手册1.166/1.159、资源71、架构/命令/测试和日志同步，仅N01原契约关闭，整体目标保持未完成。

## 162. 参考运行期 MSP 与启动分析前沿 2026-10-29

### 162.1 固定输入与运行期结果

批次runs/mpu-reference-msp/20261029-v1继续使用158的role11实际release/debug ELF（A5E7C381DB83682519593DDEBAF21ABD77B77F93E4421425CD8CCD4EA332856D、7482515B6925229E30EB7347E38B263C25A83839B030F89742FB4A76C6E244AD）与149构建输入。只运行当前字节/CFG/类型/向量的离线检查；没有生产代码、通用分析器或固件改动，没有新构建/Rust宿主/QEMU/设备操作。160-161的PSP不重分析。

| 当前普通C根 B | release | debug |
|---|---:|---:|
| __cortexos_syscall | 1468 | 5040 |
| SysTick | 620 | 1888 |
| USART1 / USART2，各 | 604 | 2032 |
| __cortexos_switch_context | 136 | 764 |
| __cortexos_memory_fault | 148 | 1364 |

runtime-release-20261029-003038与runtime-debug-20261029-003120分别通过21/62个既有save-prefix、table、extra-gap反例拒绝。entries-release-20261029-003832与entries-debug-20261029-003905核对当前SVC/PendSV基本/浮点保存分支、CONTROL/EXC_RETURN、致命重基/NMI与向量，并各拒绝10个相应指令/向量/实际策略数据反例。共103项分析拒绝，不是103次CPU/中断或完整物理FP验收。

当前只读InterruptPolicy记录由实际DWARF字段、唯一只读结构及启动引用绑定：4位优先级、PRIGROUP0、SVC和USART2=0、SysTick/PendSV=240、唯一IRQ38。USART1虽保留向量与软件根，当前参考BSP不使能IRQ37，不计入正常运行嵌套；此条件依赖生产策略验证成功且可信代码不再重配，registers_measured=false，不伪称读过硬件NVIC。

正常链为SVC、USART2、SysTick、SysTick→USART2、PendSV、PendSV→USART2；相同优先级不互相抢占、Handler不发SVC，嵌套硬件帧按108 B。每链保守致命升级/NMI预留332 B，致命重基后诊断另加224 B；七阶段条件运行期包络release1800/debug5372 B。首次Thread硬件帧属于PSP，不重复计MSP；这些值不是完整启动MSP或接受余量。

### 162.2 启动分析限额与未关闭项

frontier-release-20261029-004427保留原始图的analysis_step_limit：原默认20000步仅解码3855地址、111个调用。对该实际四任务事务，使用同一未修改分析器及明确100000步工作限额重分析一次，实际21333步、pending=0、5592状态；所有旧调用保留，完整库存114调用/4082解码地址。局部观察峰值368 B，唯一剩余gap是134256140处初始化间接调用。原图不改写；新增派生图也不把该回调填零或直接赋有限局部上界。

frontier-debug另存九个当前启动前沿，包括HAL/ResetReason枚举、原子写/比较交换、BootImage回调、BASEPRI、scheduler终末和Step终末。release当前run的BASEPRI缺口仍阻止完整递归成本；先前五任务的400 B事务/112 B debug run与旧MSP生命周期不能替代当前368/104 B帧。工作限额增加只影响分析完成度，不改变OS时间/内存接受标准，也不表示发现运行期溢出或固件启动失败。

下一卡只闭合已归档启动前沿、四image来源、实际Reset/main父链、首SVC与debug掩码窗口，再合成全生命周期；不重复PSP/运行期入口或开发新通用引擎。本批没有新生产/构建/H/Q/F，完整资源/运行余量、必选服务与故障覆盖、参考测量/性能、watchdog/1小时和N/K仍未签。板仍154旧无watchdog故障镜像，旧host健康进度/151自然回绕/154前置UDF FAIL均保留；CNC仍可选，整体目标未完成。

## 163. 当前四任务参考启动静态生命周期 2026-10-29

### 163.1 真实初始化与父链

本批runs/mpu-reference-startup/20261029-v1沿用158实际role11双ELF（release A5E7C381DB83682519593DDEBAF21ABD77B77F93E4421425CD8CCD4EA332856D、debug 7482515B6925229E30EB7347E38B263C25A83839B030F89742FB4A76C6E244AD）及未变149输入。162已收敛事务图作为当前派生输入，原自动图保持未知；没有新生产/通用分析器修改、构建、Rust H/Q或设备操作。

实际BootImage为64 B、初始化函数在+4、域+8、layout+28、entry+56。release四个构造对象从r5字面量分别分片存储初始化地址；真实回调前缀将Image+4装入sl、entry装入sb，经__aeabi_memclr后恢复正确layout/entry并BLX sl。不是旧r2/r8绑定。debug四个zeroed_static构造器的实际字面量/存储与四个固定初始化函数一一覆盖，当前BootImage::initialize字段加载/复制/BLX完整核对。有限回调域限定当前冻结的可信reference_boot::images，不扩展到任意BootImage或回调注册。

普通链继续用既有具体BASEPRI、枚举/原子/终末检查器闭合：release run2576 B/debug6812 B，事务局部368/888 B。首SVC校验软件56/428 B；实际run→kernel→scheduler驻留120/256 B（debug run104 B），合入8 B手工前缀及硬件/对齐后，首SVC从run算基本220/728 B、扩展292/800 B。Reset/main常驻另外16 B；零栈涂色preinit此前返回，不叠加进run。

### 163.2 支持生命周期与反例执行

| 当前静态阶段 B | release | debug |
|---|---:|---:|
| run普通链 | 2576 | 6812 |
| 允许UART抢占的run子界 | 2576 | 4688 |
| 启动普通链含父栈/致命预留 | 2924 | 7160 |
| 启动可抢占链含UART/硬件/父栈/致命预留 | 3636 | 7176 |
| 首SVC扩展路径含父栈/致命预留 | 640 | 1148 |
| 全13阶段条件MSP包络 | 3636 | 7176 |
| 距8192 B静态差额，非接受余量 | 4556 | 1016 |

debug从实际四任务事务闭包的唯一free调用者绑定屏蔽窗口，完整辅助函数/保存mask/恢复分支核对；645节点的保守半字扫描及19个嵌套free的恢复路径均没有重新开中断/换栈。仅排除已证明PRIMASK屏蔽的调用边，原局部与调用成本不改，得到4688 B；不能任意用6812减某个局部帧。沿当前正常Flash/已验证单IRQ38策略、首SVC在安装PSP后才放开tick/PendSV、支持致命重基与NMI预留合成13阶段，不用旧双UART的16阶段或旧数值。

ordinary-release005713/debug005726、lifecycle-release005950/debug010006及controls-release010252/debug010313均通过；后两控制进程保存最终模型的完整正向结果和release28/debug51共79拒绝。控制覆盖当前初始化函数/四对象存储/回调寄存器、额外未知、表/原子/BASEPRI/SP、涂色/父链、首SVC重基、错误硬件/NMI、超预算、双UART误用及debug恢复/开中断辅助。不是CPU/IRQ竞争或物理FP次数。

保留两个工具失败原样：ordinary-release005644由新survey模块名遮蔽既有survey导入而失败，改用唯一startup_scope模块名；controls-release010238括号语法失败，未执行分析。原入口副本/stderr/退出记录不改判，均非固件运行失败。生命周期两初始正向执行对应各自entry.py，随后控制版仅增加显式硬件/NMI参数拒绝，最终控制正向模型仍为同数值。

### 163.3 验收边界与下一卡

当前支持模型的静态启动生命周期已闭合，结合160-162的布局/owner/五基本PSP，静态重绑定卡退出；完整资源运行验收/接受余量仍未签。下一卡只接正式smoke/soak的正常role11模式、来源/身份、四任务STAT/健康与错误/边界协议，先跑设备前拒绝及旧app/role7兼容离线控制，不另建泛用分析器或重复静态根。

未枚举设备、打开串口、烧录或复位；板仍154旧无watchdog故障镜像。旧host健康进度、151自然回绕和154前置UDF FAIL保持，不能因CNC可选免验。参考测量身份/性能、实际水位/压力、全部必选服务/权限/FP/故障、watchdog及1小时仍待验收，仅N01原契约关闭，整体目标未完成。

## 164. 正式参考 smoke/soak 工具离线适配 2026-10-29

### 164.1 实现与固定范围

正式run_app_smoke/soak_default_app及共享app_test_image/app_serial新增显式protected-reference，F411成功回执/归档ELF要求role11/variant0/flags3；与旧protected-app/role7互斥。保留只读lease、实际复制镜像、正式flash入口、设备前身份/类型/来源哈希预检；缺回执不回退可变target，重填回执哈希不掩盖实际ELF用途。source_contents_verified/authenticated/runtime_image_attested等不伪造为真。

参考FullHealth仍严格解析全部字段、u32回绕/主机单调时钟、截止和唯一完成：live=5/hb=4、Idle+命令/RX/TX/健康五角色和known=5，TASK按优先级识别动态PID，不期待Sender或CNC；参考CNC报告和多余尾行直接失败。旧默认会话保留live=6/hb=5/known=6、Sender及三行CNC。两模式都要求零告警/溢出/丢弃、完整样本、足够观察和uptime/feeds持续进展。

组帧仍八场景、12次有界字节片段及192/193边界；仅参考CNC BOGUS使用实际ERR unsupported，旧role7为ERR cnc。计划/结果携带模式，ASCII/控制字节校验、禁止自动重放、零重试保持；没有修改固件/生产服务或扩内存/期限。

### 164.2 实际离线执行

| 正式结果目录 | 检查数 | 结论范围 |
|---|---:|---|
| app-image-tests/20261029-011821-5b4ce3 | 199 | 八实际ELF矩阵及两额外probe/audit，参考双profile和旧app/role7兼容；两CLI错误用途/坏回执/哈希、串口与正式flash stub边界、零重试及FullHealth前置 |
| app-health-tests/20261029-011518-2c56a4 | 77 | 手写生产格式记录；两种角色/快照完成、严格截止、缺/重复/额外任务、样本及喂狗进度拒绝 |
| app-framing-tests/20261029-012239-728502 | 46 | 八场景/旧模式控制保留，参考模式准确错误/全编排、实际smoke的role11构造stub及role7互拒 |
| app-protocol-tests/20261029-013331-9f7adb | 104 | 共享严格串口层/参考192合法与193及换行零写入；原Fake Bridge工具兼容保留为可选回归 |

矩阵实际为F411 role8/role7双profile、可信app/Bench release及role11双profile，不是新多板编译；另两额外镜像为实际probe/只链接审计。正向设备边界由明确stub阻止，负向不得碰stub；实际串口打开/烧录/复位均为零。协议套件为宿主夹具生成调用rustc，不是新内核宿主H、QEMU或固件执行，亦不模拟MPU。

失败保留：初image011539-8e2dd5因Check的Name遮蔽外层name导致测试读取错误expected，后明确捕获mutation再验；初framing012206-f66790依赖英文pattern错误文本，在中文参数绑定错误处失败，修为限定Get-AppFramingPlan的精确ParameterArgumentValidationError ID，未改变产品Nonce校验。初协议012316-eca9fc因调用方提供不存在的TrustedBuildMeta失败；实际worker已退出但外层Start-Process -Wait未结束，核查无活动worker后只终止外层等待并单记terminal/未知worker退出码，随后从实际矩阵解析有效回执，以Process.WaitForExit等待工作进程。所有原日志/源码和失败结果保持，不拼成初轮全绿。

归档runs/mpu-reference-tools/20261029-v1还保留未消费的初矩阵嵌套数组形状文件；正式成功矩阵有八个扁平记录。当前源码/实际输入与各suite快照/hash汇合，不将CLI的未完成stub目录记为协议成功。

协议012604-30b64e的104检查完成，但Start-Process返回对象未保留可读ExitCode，归档初核拒绝null退出码，未擅自当零。保留该正向结果与缺失回执状态，最终用直接Diagnostics.Process保留进程句柄，独立再执行相同正式协议套件，013331-9f7adb和整数退出码作为本轮规范结果；不计两次为208个不同检查，也不改写初始失败/未知退出码。

### 164.3 仍未验收

原参考双ELF/149生产输入逐哈希不变，163静态账复用，不重复分析或重新构建；工具修改不算内核行为修复。未枚举设备/打开COM/烧录/复位，板仍154旧专用无watchdog故障镜像。下一卡按既有独立板授权自动核对唯一端点，正式恢复正常role11，分开执行短时烟雾/组帧与清洁复位后的完整健康；故意line_drop不能污染健康零丢弃判据。

旧host联合健康进度、151自然回绕、154前置UDF FAIL及外部准确度限制保持。运行余量/压力、完整服务/权限/FP/故障、参考测量/性能、正常watchdog复位与至少1小时仍未签，CNC仅可选；手册1.169/1.162，整体目标保持未完成，仅N01原契约关闭。

## 165. 首参考 F411 烟雾失败与启动准入边界 2026-10-29

### 165.1 当前端点与首轮停止

按既有独立板授权，probe-rs list只有0483:374b:02290191523200213638414B；windows_serial原生注册表/正常设备树给出COM6状态OK及该探针唯一USB父关系。复用timing_hil.endpoint核验，不打开串口作探测。当前role11双ELF/149输入及164的离线工具输入在烧录前逐hash不变，输入/原始清单归runs/mpu-reference-f411/20261029-v1。

正式run_app_smoke以protected-reference、release回执、1800 kHz、-Flash -RequireBootBanner执行。flash/20261029_014010_f411-nucleo完成正式--verify下载，ELF仍A5E7C381DB83682519593DDEBAF21ABD77B77F93E4421425CD8CCD4EA332856D；smoke/20261029_014008_8abcf9_f411-nucleo打开串口后独立probe-rs reset。首条原始解码ReadLine为14个NUL前缀及boot ok (F411)，APP_SERIAL_PROTOCOL严格检查拒绝，工作进程退出1；业务tx记录0，五个后续release组帧/健康及debug阶段均未执行。

批次按首错停止，没有重新烧录、复位、打开串口补样或恢复旧镜像。该样本证明未同步首行含非法字节，不能证明其来自UART复位、电气、MCU输出或MPU/调度问题；没有读取故障寄存器或执行任务的证据。RequireBootBanner用例保持FAIL，不删前缀后改判。原始serial.jsonl/flash日志/回执、入口副本及stopped.json留存。

### 165.2 仅离线修复会话建立

PC串口层新增显式启动观察状态：仅在任何请求前、原启动窗口内允许把非法行原样记startup-quarantined，不能转换成合法横幅或回复。窗口结束即关闭该入口，先发送一次新的随机ECHO，精确回显后才进入业务；旧ECHO/PONG不能完成此准入，不重放准入或业务命令。smoke与soak共享该边界，业务接收函数仍严格调用原Convert-AppSerialLine；健康/组帧也不接受坏字节，不复位丢弃/健康计数，不延长原期限。显式RequireBootBanner仍缺合法行就失败，ECHO不替代横幅或固件认证。

固定四条正式离线套件由runs/mpu-reference-startup-admission/20261029-v1/offline-tests.ps1顺序编排，直接保留子进程句柄及整数退出码，设备均由原测试stub阻止：

| 实际正式结果目录 | 检查数 | 当前范围 |
|---|---:|---|
| app-protocol-tests/20261029-020207-5031a7 | 108 | 原104及NUL原样/不伪造横幅、一次性随机ECHO、关闭后/业务仍拒绝、真实命令函数无隔离调用的AST控制 |
| app-health-tests/20261029-015045-51c5ca | 77 | 两种角色/STAT/截止/喂狗与样本规则不变 |
| app-framing-tests/20261029-015050-9c5246 | 46 | 原八场景/边界及两模式完整编排、设备前拒绝 |
| app-image-tests/20261029-015112-21ac26 | 199 | 原实际镜像/两profile参考CLI及来源/错误用途/正式flash和串口stub边界 |

四套completed=true、failed=0、工作进程退出0；不是硬件或内核H/Q执行。协议初014942也完成108检查，随后只为来源清单补入两份实际AST检查的正式命令脚本，再执行相同108取得020207的完整输入绑定；两次不合计成216种检查。初端点预检工具因UTF-16 BOM日志误读为UTF-8失败，按实际BOM严格解码后通过，原字节/初源及失败记录保留；没有重做或改写设备清单。原164及163证据保留，当前149生产输入和双ELF不变，未新构建或重分析静态栈。

### 165.3 板态与下一批

板已从154专用无watchdog镜像变为普通role11 release。镜像配置正常健康/watchdog启用，但本轮未验证运行、喂狗、串口业务或完整STAT；不能继续称板上仍是旧专用故障固件，也不能仅凭下载成功称正常运行。

下一卡另开硬件批次并重新核对端点，使用新工具的默认通道准入，明确报告boot_seen/隔离数；默认不要求横幅的用例不关闭本次显式横幅FAIL。再独立组帧及清洁复位后的FullHealth，原零丢弃/严格期限保持；本轮没有实机复试，旧host健康进度/151回绕/154前置UDF及本次首行FAIL保持。完整权限/FP/资源余量/压力/性能/故障/watchdog复位/1小时仍未验收，手册1.170/1.163，仅N01原契约关闭，整体目标未完成。

## 166. 参考 release 短时实机与 debug 准入失败 2026-10-29

### 166.1 独立新批与 release 子项

runs/mpu-reference-f411-channel/20261029-v1保存新当前唯一ST-Link/COM6正常父关系、固定六阶段计划、新工具187输入及原双ELF/各149输入核验。沿既有独立板授权，固定编排只调用正式smoke/soak/flash，不用专用HIL冒充normal；默认不要求横幅，原165的显式RequireBootBanner FAIL不改判。release仍为A5E7C381DB83682519593DDEBAF21ABD77B77F93E4421425CD8CCD4EA332856D，三个阶段分别复位，组帧丢弃计数不流入健康观察。

| 正式实际目录 | 本轮结果 |
|---|---|
| smoke/20261029_020723_7e8613_f411-nucleo；flash/20261029_020725_f411-nucleo | 正式--verify下载/复位，五基本命令5/5，新ECHO准入，boot_seen=true、启动隔离0行 |
| smoke/20261029_020741_bcba67_f411-nucleo | 独立复位，五基本命令5/5及八组帧场景通过，12片写入/14业务回复/2 line_drop；192合法、193拒绝及错误后恢复保持 |
| mpu-reference-f411-channel/20261029-v1/soak/release-health | 清洁复位，FullHealth实际31579 ms，165/165命令、零重试、82完整STAT、7周期健康/7样本；五角色/四心跳、零告警/错误/溢出/丢弃 |

完整健康周期记录的uptime20041→50099 ms、feeds80→200，wd=true；角色PID为Idle0/命令1/RX2/TX3/健康4，由各实际优先级识别而非预先假定槽位。最小缓存空闲字为108/818/408/458/778，仅属于该负载下采样，不是最坏栈或接受余量。replay-health.ps1从serial.jsonl重新核对tx-attempt/tx-written、完整回复所有权和82/7/7及全部角色/水位；重放原始UTC跨度31135 ms仅用于次序/原1800 ms协议期限，不签F411频率或微秒。

本轮release启动行干净、隔离数0，故新ECHO流程有实机证据，但坏首行隔离分支仍只限165离线测试。下载/短时健康不证明CPU内存权限、浮点现场、物理LED/PWM、故障后看门狗、时延/资源余量或1小时；原summary的runtime_image_attested/isolation/resource/timing/one_hour等保持false。

### 166.2 debug 停止点

下一阶段正式--verify下载原debug 7482515B6925229E30EB7347E38B263C25A83839B030F89742FB4A76C6E244AD，flash/20261029_020844_f411-nucleo及smoke/20261029_020842_57934d_f411-nucleo均留原记录。独立复位后启动记录含旧release半行health前缀与boot文本，但未作为运行身份证明。

实际唯一tx-written为ECHO admit-dc5663056eb74b9daa2366f81eeebed2（CRLF），接收ERR unknown；正式CLI工作进程退出1，准入失败、五基本命令未发送。编排立即停止，debug组帧/健康未执行，没有自动重发、继续或失败后硬件读回/复位补样。不能把该ERR归因于UART丢字节、MPU或解析器；主机本地写入完成不证明MCU实际接收字节，当前没有RX错误计数或实际缓冲区内容。

仅离线prepare-debug-capture.py从该实际ELF生成受限捕获计划：三项4 B内核UART计数位于内核RAM；CommandPrivate为908 B，line偏移512/192 B、incoming偏移704/200 B，固定私有状态20018008，范围在命令arena数据区。该计划未执行目标读取、不是根因证明。下一卡在正式run_mpu_hil增加显式role11只读诊断、源/身份/失败nonce/端点/固定范围和设备前拒绝控制，禁止写串口、烧录、复位、停核或冻结狗；默认专用HIL仍拒绝role11，不用旁路命令补样。

### 166.3 当前板态与边界

板现为普通参考debug，配置正常健康/watchdog；本轮未认证debug运行/喂狗，不能沿用release成功状态。没有生产代码修改、新固件构建、内核H/Q或静态重分析，160-163静态账依同ELF/输入复用。旧host健康进度、151自然回绕、154前置UDF、165显式横幅及本次debug FAIL保持；release短时通过不关闭完整N/K或以上旧失败。手册1.171/1.164，整体目标仍未完成，仅N01原契约关闭。

## 167. 正式只读诊断与 debug 损坏消息现场 2026-10-29

### 167.1 实现与离线范围

正式run_mpu_hil新增互斥ReferenceReadDiagnostic/FailureEvidence，默认专用HIL仍拒绝普通role11。后端reference_diagnostic仅接受166封存摘要FDFFF8F6BFFB95F6F3B321DE03D040FEF2126A371D6CDD568AC5ABAC4F0F4F27及原debug 7482515B...；检查失败单次nonce/原回复、回执/ELF/当前149生产源、实际role11身份、UART符号/非执行RAM、CommandPrivate与Bootstrap指针的真实DWARF。不是通用地址读取器或新的设备入口。

源/工具校验、唯一端点核对和观察进程管理复用原HIL；端口不打开，不烧录/复位/停核/恢复CPU/冻结狗，不跟随可写头里的任意指针。固定两次105字快照含三UART计数、bootstrap头、line/incoming、DHCSR和debug freeze，首样本前置不符即停止，不补样。所有原始回复/时间括号先写journal，解释结果不冒充原子快照或时延验收。

原正式run_timing_hil_tests支持显式reference-meta/failure-evidence分支；023434-bc7e86的15测试通过，hardware_access=false，timing_suite_executed=false。含实际CLI默认role11拒绝/十组用途边界、真实ELF/头布局、失败哈希/nonce/错误镜像/源码漂移、固定范围、错误/超长/不完整回复及失败不重试、非法指针/停核/冻结状态、禁止烧录复位、失败阶段停止，以及实际观察函数成功/坏样本时的进程清理。初023315-6da4f0的12测试通过保留，不与15相加计不同测试数。

最初023247-12428d试用旧role8时基回执，在设备前因build.rs source drift拒绝；未改旧清单、未执行其测试或新建计时固件。显式参考分支不把这一失败改为通过，也不声称旧时基套件已重跑。首次直接DWARF开发检查发现旧数组大小助手不处理省略byte_size的指针，局部改为核对DW_TAG_pointer_type/编译单元4字节地址/CommandPrivate指向，不放宽通用类型解析或实际字段契约。

### 167.2 实际只读观察

正式mpu-reference-diagnostic/20261029-023540-8b66ca按既有独立板授权执行，前置仍为唯一0483:374b:02290191523200213638414B及COM6正常父关系。入口退出0只表示诊断捕获完成；没有重发原请求或改变板固件。

| 字段 | 两次原始快照及解释 |
|---|---|
| APP_RX_ERRORS / OVERFLOWS / BYTES | 14 / 0 / 16，均稳定；错误计数未区分PE/FE/NE/ORE，字节计数是成功入软件环，不是线缆总字节 |
| Bootstrap state指针 | 0x20018008，固定绑定，不据其值派生新读取 |
| command incoming | tag=0、len=15、载荷EC m-5367d261ed，hex4543206d2d35333637643236316564 |
| command line | 前15字节与incoming载荷一致，缓冲稳定，但均不同于原完整ECHO admit-dc5663056eb74b9daa2366f81eeebed2 |
| DHCSR / freeze | 0x01010001 / 0，两次未见S_HALT或watchdog冻结位 |
| 观察进程 | 所属OpenOCD已终止并wait，owned_process_stopped=true；Windows主动终止退出1，不冒充OpenOCD自然退出0 |

现场说明任务拿到的是残缺文本且复制结果一致，排查重点前移到接收/损坏行边界，不优先修改命令解析器。但无逐字节抓取、原失败前后的错误增量或复位epoch证明，仍不把所有14错误归因某一类硬件事件，也不宣称已证明丢字节根因。非原子缓冲观察、正式下载记录和ELF身份均不等于运行期Flash全验证或正常debug验收。

### 167.3 后续修复边界

当前IRQ把四种错误合并计数但仍入队DR字节；RX在读前发现新错误且组帧器为空时不置丢弃状态。此源码风险与残缺消息现场相容，但不等于证明该分支就是本次唯一原因。多行和跨批次错误位置未知，不能只把batch改true就承诺所有损坏输入不分派。下一卡先冻结错误标记/队列边界及恢复契约并建立宿主反例，再作有界修改；同时核查SVC/USART2同优先级0与PRIMASK窗口的接收服务延迟。不能用降波特率、主机逐字节节流、延长期限或重试换绿，也不未经嵌套/资源分析就改中断优先级。

本轮无生产代码改动、新固件构建、内核H/Q或静态重分析。149生产输入及160-163账保持，板仍普通参考debug、运行/喂狗未认证。原166准入FAIL与165横幅及全部旧FAIL保持；release有限短测不替代完整服务/权限/FP/资源余量/压力/性能/watchdog复位/1小时。手册1.172/1.165，整体目标未完成，仅N01原契约关闭。

## 168. 有序接收损坏传播与最终离线回归 2026-10-29

### 168.1 实现与保证范围

依据167现场，未将残缺文本归因解析器，也未先改中断优先级、波特率或超时。新增生产RxStream及IRQ包装，以u16槽保留gap-before/受损DR两种元数据，字节容量仍各256。PE/FE/NE/ORE的DR样本从驱动初始化起标记，包括claim前；受保护AppUart消费时该样本只产生gap，错误LF绝不成为恢复界。无RXNE错误和队列溢出用pending gap保留位置，无须空闲marker槽或累计计数差。

UartRead只复制下个gap前的可信前缀；gap单独以status21/RxDiscontinuity完成、不写用户输出。请求/授权/活动现场范围校验及原唯一截止协议不变，未加入任意回调或跨域借用。RX取消当前行（包括空组帧器），直至可信LF；重复gap在同一受损行内不重复line_drop，rx_gap_events与丢弃计数饱和。正常循环减少两次猜位置的UartStats调用，保留统计RPC/心跳及1/20 ms有限退避，不据此推导物理时延改善。

可信旧字节API和可选CncUart使用明确raw适配，原DR字节不因新元数据丢失；不承诺它们取得同样的损坏行保证。新保证仅覆盖已报告/标记的错误与软件丢失，不是CRC、未报告位错误检测或通用可信串口。初候选只在claim后标错误的不足在接管边界审查中修正，旧中间ELF/测试不当最终候选。

### 168.2 当前最终证据

| 入口/实际目录 | 当前结果与范围 |
|---|---|
| host-tests/20261029-025957-41ac7a | full-host退出0，558执行/540不同名称；环的10测试、worker的空/部分/多行/重复gap/无后续字节/错误LF，以及原服务/协议回归 |
| qemu-mpu/20261029-030108-4ffcf5 release | instruction模式5行全过：rx-worker、reference-app普通/pending、uart、normal-abi |
| qemu-mpu/20261029-030502-6b15b4 debug | 同5行全过；真实CPU/MPU/SVC和生产worker，测试I/O，不是F411 IRQ/微秒或完整Q矩阵 |
| mpu-rx-gap/20261029-v1/final-build | 五项正式编译退出0：F411 reference双profile、可信app release、可选protected-app release、F103C8 app release；不是多板完整回归或可选CNC实机通过 |

UART CPU用例在原late前缀后注入有序gap/tail，验证前缀4字节、错误21时整缓冲canary不变、下一次独立取tail；原截止、保存现场拒绝、唯一完成/恢复不放宽。小环1/2/7各10000步与抽象事件队列对照只是纯模型操作，不冒充10000次调度/中断竞争或形式化证明。

最终原生release为build20261029_030325_823a31，SHA816511878EE39792AA2971F742AA0463246F53FA3A0F53A7A4064042B82978B1；debug为030349_930b2e，SHAF83758445CF48B0B4B879CFD275DBF7A51178DC450240F77C4993ECD3D343255。各150输入逐hash绑定，原149输入/旧ELF不改写。内核静态release28384/debug28516 B，较旧候选各+520 B；两个RX环272到532 B，保留256字节容量；RX私有状态仍276 B。Flash加载分别122968/348696 B。layout-final.json仅签存储/类型，不继承160-163受影响旧栈界或签完整资源余量。

初host024613-39c0d0在旧错误码21应未知的断言失败，更新明确新错误码测试后024804-8daa58的555执行通过；最终加接管前/错误DR反例后558通过，不相加计覆盖。初Q024926-3c47bd在reference独立bin漏接模块、025100-2e5cbc在normal-abi独立bin同类编译失败；依赖最终由共享测试驱动自身接入，失败原样保留。中间Q025207-d5d55c双配置前一组debug、025647-aed41f release及初五构建/布局均为中间版本，不冒充最终150源范围。命令行数组/执行策略的启动前用法错误无CPU执行，不计固件失败或新增成功样本。

### 168.3 进度与下一卡

本轮确实修改了生产接收链，但未烧录、复位、打开串口或执行新实机诊断；板仍167所观测的旧普通参考debug，运行/喂狗未认证。166原准入、165显式横幅及全部旧FAIL不改判，也不把旧release短时F转签新ELF。接收延迟及具体错误来源仍需核查，之后集中冻结修复、重绑受影响预算并做新独立F；不新增通用分析框架或重做未变根替代该问题。

按用户要求给出原台账关闭率：N14为可选，24个必选N中只有N01原契约关闭，1/24约4.2%；不是代码完成度、新范围N01适用性或最终参考配置验收比例。本轮不新增完整N关闭。整体目标、权限/FP/资源/性能/适用竞争/故障/watchdog复位/1小时仍未完成，手册1.173/1.166。

## 169. UART 空等待早退与 debug 首准入失败 2026-10-29

### 169.1 实现和离线回归

uart_runtime::pump直接检查pending全空，提前跳过端口/优先级遍历；on_irq同样提前跳过全局超时/pump/抢占查询。无新权威缓存或生产计数，真实UART等待仍先到期后授予，begin重查设备，SysTick全局超时保持；不改优先级/时间片/截止、MPU或arena。测试专用计数及helper仅在UART夹具配置链接，helper验证空IRQ不改等待统计且不清已有PendSV。

| 实际入口 | 结果与边界 |
|---|---|
| host-tests/20261029-031801-96af70 | full-host退出0，558执行/540不同名称；不是ARM临界区耗时测试 |
| qemu-mpu/20261029-031928-43a5d5、032157-9b2a05 | debug/release instruction各19行PASS：UART、12回绕选择、多等待者、ABI、RX、reference普通/pending及启动pending；各skipped546/serviced340/empty_preserved=true，原截止/重等断言保留；测试I/O非目标性能 |
| build/20261029_032643_88e755...、032708_690507...及本批旧protected-app release | 三正式构建PASS，各150输入；参考release 76FE96E8165ECE2C0044A8FCF26313FFCE2A23F7C31BE561D6A0DC5D1CFF1106，debug E7E0CB1470555B9E4954AEA7A1366D0DB34721BF544C4A7D20B03984A0BE7968 |
| runs/mpu-uart-idle-irq/20261029-v1/storage.json | 内核静态28384/28516 B、RX私有276 B不变，测试IRQ计数未链接；Flash122816/348944 B。不继承旧受影响栈界，不签完整资源/性能 |

### 169.2 唯一有界实机批次

先检查离线输入及唯一ST-Link 0483:374b:02290191523200213638414B/COM6父设备，正式smoke/20261029_032950_532589_f411-nucleo调用flash/20261029_032952_f411-nucleo下载新debug并verify，随后由smoke独立复位。115200，默认不强求完整banner，以新nonce建立通道；非发布签收或资源测试。

仅一次写入ECHO admit-5853ad4b891044e8967a2d24c3e928d3，等待其回复时收到ERR line_drop。正式入口退出1，首错停止：五项业务命令0、后续debug组帧/30秒健康未执行；无自动重发、再烧录或恢复其他镜像。原始serial.jsonl含复位前旧health及与boot拼接的旧片段，其中rxerr14不归于本nonce，不能用于证明当前具体错误、当前喂狗或同一epoch。SerialPort写完成也不是线缆抓取。

ERR line_drop与损坏拒绝预期一致，但协议错误不带nonce，且尚未读取当前错误类型/状态，不能据此确认本nonce走了特定gap分支或认定丢字节根因。已证明两处空路径优化不足以恢复当前debug接收；166 ERR unknown和本次失败分别保留，不改判。

### 169.3 当前板态与下一步

板现为上述E7E0CB14...普通保护参考debug，正常配置含健康/watchdog，但本次运行/喂狗未认证。批次停止后未再操作硬件。下一卡先取得实际错误类型及连续UART不可服务区间；整段versioned SVC的PRIMASK、SVC/UART同优先级、实际pump及切换临界区仅为源码候选。使用有界、身份明确的现有测量机制，不在IRQ打印，不以重试/降波特率/主机节流掩盖问题；原始周期不宣称外部校准微秒。

封存入口runs/mpu-uart-idle-irq/20261029-v1/summary.json。手册1.174/1.167；原必选N关闭率仍1/24约4.2%，无新增完整N关闭，完整权限/FP/资源/性能/竞争/故障/watchdog/1小时仍未验收。

## 170. F411 错误来源记录及离线布局 2026-10-29

### 170.1 实现范围

新增BSP纯RxErrorCounters，App/Cnc分别保存8个固定原子u32：samples、parity、framing、noise、overrun、without_rxne、first_status、last_status。只复用驱动已读SR，在原有DR读取后的错误分支追加；不增加SR/DR读取、不在IRQ打印、不接受回调、不改UartStats/STAT/SVC编码。旧累计错误及gap行为保持，首SR非零粘滞，计数饱和；多错误可同时计数，samples不是丢失字节数。每端ISR是其记录唯一运行写者，live调试读仍非原子快照。

### 170.2 实际执行

| 证据 | 结论 |
|---|---|
| host-tests/20261029-034454-aa9a6e | full-host退出0，563执行/545不同名称PASS。新增5测试覆盖30种错误/RXNE组合、清洁状态不变、首末SR、饱和、端口独立/字段偏移 |
| runs/mpu-rx-error-detail/20261029-v1/build-*.command.json | F411 reference双profile及旧protected-app/app release共4正式构建PASS，各151生产输入；均保留源码/ELF/回执 |
| build/20261029_034527_d567b6...、034551_b6ee49... | reference release 6E7F3BE950E2239C8FBED6F00F09104DB6AA1498F4770B3FE2E6EDC099EA9E11；debug 46E43BFCC14586CE35C0ECD4B2AE2FC074609046AAFBB85CCE248CCFA1FDDB6F |
| 本批audit.json | 每端32 B、字段0..28及初始化零经实际ARM符号/DWARF确认；内核28448/28580 B，各+64 B；Flash125172/350960 B，RX私有276 B。仅固定App计数/错误明细/DHCSR/freeze共13词的离线布局，正式读取后端未集成 |
| 169 Q debug031928-43a5d5/release032157-9b2a05 | 各19行、各184消费输入逐哈希仍一致，复核复用未重跑；它们不编译真实F411 BSP新错误分支，不作为本分支ARM行为/耗时测试 |

### 170.3 尚未取得的证据

本轮未枚举端点、打开串口、烧录、复位或读取目标；板仍169 E7E0CB14...普通参考debug，运行/喂狗未认证，新46E43BFC...未上板。新原子更新会改变错误分支开销，尚无目标耗时、当前错误类型/首次错误epoch或连续不可服务区间；不能从布局或宿主组合测试推导实际ORE/具体根因。旧165/166/169及其他原FAIL保持。

下一步为已有正式只读诊断增加明确的新镜像/151输入/独立失败原始记录绑定与固定读取拒绝边界，离线通过后独立新批采集，禁止直接套167旧地址和149输入；再依错误类型量化不可服务区间并修复。未扩大串口期限/降波特率/节流或重试。资源76/手册1.175/1.168，证据封存runs/mpu-rx-error-detail/20261029-v1/summary.json；无完整N新增关闭，整体仍未完成。

---

## 2026-12-02 原生 MPU 首版 F411 实机收尾与 N25 终签结论

- **终签结论**：**满足冻结手册（`MPU_IMPLEMENTATION_TODO.md` §10）限定的原生 MPU 首版验收**；**`N14` 及 CNC/Fake Bridge 专属子项显式单列 `OPTIONAL`**（不作阻断、不伪造关闭）。完整报告见 [MPU_FINAL_SIGNOFF_REPORT_2026-12-02.md](MPU_FINAL_SIGNOFF_REPORT_2026-12-02.md)，§9.6/§9.7 机器可验证总账见 `runs/n25-final-signoff/20261202-v1/candidate_acceptance_ledger.json` 与 `case_acceptance_worksheet.json`（1,605 份实存文件哈希校验 0 漂移）。
- **冻结候选基线（168 份生产源零漂移）**：普通 Release `3F158DE1`、普通 Debug `569F04B6`、计时 Release `71F52ACA`，以及同源编译的 43 个 `reference-fault-probe` Release 镜像 + 1 个 `context-probe`（`irq-fp-padded`，`7748F09D`）镜像。两份冻结文档 SHA-256（`AAC6FDF5...` / `24F5FF02...`）零修改。
- **关键同候选实测闭合**：
  - 离线：86 套件 / 813 宿主测试 PASS、双 Profile 调度契约 PASS（0 差异）、464/466 QEMU MPU 运行 PASS（2 项保留失败如实建账）、7/7 多板与 Bench 构建 PASS、双配置静态栈预算（Debug MSP `7,848 B` / Release `4,304 B`）。
  - F411 实机：N22 路线 1 物理时序（`77.93 μs / 80.88 μs / 8,458.87 μs`，4 类 HIL 419,049 SVC + 三运营商 NTS+LSE）、`K13.1` 1 小时耐力（`3,600 s` / `29,676 STAT` 零错）、Release 同周期 MSP 水印（`3,096 B ≤ 4,304 B`，15.64 h 零复位）、控制引脚（`164815`/`164914`）、192/193 B 组帧恢复（`165023`/`165030`）、双停喂看门狗 IWDG 复位恢复（`172150`/`172259`）、5 角色栈采样（`172406`，条件物理最长轮 `≤ 2,795.49 ms`）、Debug `569F04B6` 60 s 基线 + 真实串口背压与 MSP 观测（`174436`，Debug MSP `6,620 B ≤ 7,848 B` / TX PSP `1,584 B ≤ 1,688 B`）、43/43 格全角色故障隔离/≥10 s 停机/IWDG 复位/诊断失效边界 + 1/1 `context-probe`（`closeout-v3`）。
- **最终板上状态**：已恢复普通受保护参考固件 Release `3F158DE1`，全 Flash 回读 `123,592 / 123,592 B` 匹配，严格启动冒烟（`runs/smoke/20261202_190657_62867e_f411-nucleo`）与收尾在线温热 5 命令冒烟（`runs/smoke/20261202_193321_bb566f_f411-nucleo`，`uptime=1610252ms`, `feeds=6415`, 0 错）均通过。
- **残余保证边界**：首版保证限定于已验证的 Cortex-M4 CPU 内存权限、静态多任务与受控服务边界，不包含 DMA、故障域恢复、设备安全停机、实体 CNC 运动、光学/示波器波形测量或形式化证明。
- **v1.0 最终架构与工程状态汇总**：[CORTEXOS_V1_ARCHITECTURE_AND_STATUS.md](CORTEXOS_V1_ARCHITECTURE_AND_STATUS.md)（2026-12-03 整理，基于本验证记录与 2026-12-02 终签报告）。
