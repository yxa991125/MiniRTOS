# N04 静态句柄与逐任务授权验收

## 单项结论

**N04 通过，限定为冻结手册 0.0 节的四任务参考配置。** 普通 Debug B50F1EC8、Release 43E00BF4，计时 6DA946B1 保持不变。原 N04 条款与逐条决定见独立 [acceptance.json](../../runs/mpu-n04-acceptance/20261110-v1/acceptance.json)，不回写冻结文档复选框。

本项接受静态对象和任务授权，不代替 N05 的完整缓冲区/ABI、N13 的全部健康服务、N22 的物理性能或最终发布签收。CNC 保持可选。

## 实际对象与权限

可信启动创建九对象、五复制通道、一个 UART 和一组 RX 统计 RPC。句柄表示对象，不是可转让权限；内核从当前 TCB 取得调用者。下面为空的角色不获该对象相应权限。

| 对象 / 句柄 | 命令 | RX | TX | 健康 |
|---|---|---|---|---|
| Clock `C0010700` | Sleep | Sleep | Sleep | Now、Sleep |
| APP UART `C0010301` | Stats | Read、Stats | Write、WaitTx | Stats |
| Controls `C0010403` | LED、PWM | 无 | 无 | 无 |
| Health `C0010504` | OwnHeartbeat、Read、Diagnostics | OwnHeartbeat | OwnHeartbeat | OwnHeartbeat、Read、Diagnostics、Feed |
| Commands `C0010205` | Receive、Inspect | Send | 无 | Inspect |
| OUT `C0010208` | Send | 无 | Receive | 无 |
| Log `C0010609` | 无 | Submit | Drain | Submit |
| RX request `C001020A` | Submit | Accept | 无 | Submit |
| RX reply `C001020B` | Wait | Reply | 无 | Wait |

ABI 的原始接收和栈采样分别复用对应的 Receive、Diagnostics 权限，没有额外授权。未使用的 CNC 槽 2/6/7 保持未定义。业务状态位于各自 arena，授权、等待与传输元数据留在内核；不传跨域业务引用或闭包。

## H/Q 依据

- 完整宿主 686 项及栈审计 80 项按实际来源复用；Policy 的全部操作、对象类型、句柄位翻转、越界主体、方向及存储容量测试保留。参考 Manifest 的两种构造路径覆盖全部 840 种合法任务 ID 分配。
- 当前四角色 SVC 定向检查双 profile、正常/pending 共 80 个拒绝，原帧与已列出的队列/等待/设备/调度字段保持；原请求及后续任务进度通过。它是可信参数注入，不改称额外用户指令。
- 既有完整 Q 的 kernel、normal-abi、health 双 profile 复用实际未变的生产模块、原始输出及 ELF；normal-abi 的 42 个拒绝与标量 16 InvalidHandle、16 WrongType、6 Denied 等记录仍属于原五 actor 配置，不冒充新四角色矩阵。两类证据共同验证同一生产授权机制和当前精确授权表。
- 正常 ABI 无创建任务、安装策略、重配 MPU 或注册回调操作。PolicyBuilder 在发布前消费，安装策略与保护创建有来源检查；直接写特权配置/回调存储仍受 CPU 内存权限限制，不通过 SVC 接受业务函数指针。正常配置的 ProbeScalar 被明确拒绝。

## 四份实机证据复用

已有四角色 peer-read/disabled 固件在目标访存之前，实际执行下列检查：ClockNow 的角色权限、合法 ClockSleep(0)、伪造句柄拒绝、无权限 Feed（前三角色）或 QueueSend（健康角色）拒绝。

本批通过正式入口重建原四选择，每份 168 项当前来源匹配。其**完整 ELF、全部 Flash 字节和观察绑定均与原实机样本相同**；旧回执的三个身份/构建选择来源版本另行保留，不改哈希。

| 角色 | 原实机目录后缀 | 四个结果检查值 | 原稳定观察保守跨度 |
|---|---|---|---:|
| 命令 | `021621-087b97` | 3 / 0 / 4 / 3 | 10.9827388 s |
| RX | `022029-709929` | 3 / 0 / 4 / 3 | 10.9817184 s |
| TX | `022528-3dd1a5` | 3 / 0 / 4 / 3 | 10.9832365 s |
| 健康 | `023025-d98045` | 0 / 0 / 4 / 3 | 10.9830849 s |

四段实际机器码均显示：上述调用与结果比较/拒绝分支支配最终目标 LDR 调用。原始故障 PC 精确落在该 LDR，CFSR=0x82、任务身份与域匹配，而检查失败会走另一 UDF 站点。**前置调用成功是机器码与实际 PC 的控制流推论，不伪造逐次 SVC 跟踪。** 52 个内存副本分析反例拒绝错误比较值、缺失调用/拒绝分支及跳过前置检查的路径，不计为 CPU 实验。

重新解码原始串口、三次非停核 RAM 和完整 Flash 文本均一致；未新增实机或 QEMU 执行。它们是使用真实 BSP、相同 Manifest/服务实现的专用检查，正常四 worker 装配与运行仍由已有 N17、普通串口和长稳记录单列支持。

## 保全与后续

旧物理样本的五个已变化工具/选择器版本均找到精确历史字节；当前与原 Flash 解码函数 AST 相同。原输入不改写。首个构建命令误传仅限链接审计的 StackAuditPython 参数，已在 Cargo 前拒绝；分析器的 IT 前缀处理和审查误套 Release tick 值的拒绝也保留，不改成系统故障或新通过样本。

本批四次构建结束，无生产代码、设备、复位或烧录操作。两冻结 Goal 哈希不变，原性能 FAIL 保留。下一步继续 N05/N06 及相关剩余验收，物理时基与性能按原门槛独立推进。

证据：[当前构建/原始重放/逐条签收](../../runs/mpu-n04-acceptance/20261110-v1/acceptance.json)、[四段实际指令与控制](../../runs/mpu-n04-acceptance/20261110-v1/native.json)、[普通装配依赖](../../runs/mpu-n04-acceptance/20261110-v1/dependency-review.json)、[封存](../../runs/mpu-n04-acceptance/20261110-v1/closeout.json)。
