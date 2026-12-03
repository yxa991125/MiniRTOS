# 普通 Release 背压资源实机样本

日期：2026-11-01。本轮已通过正式 HIL 取得普通 F411 Release 的一次真实 TX 背压现场及关联栈资源，并完成原 60 秒负载。冻结手册 2.10 的该有限子范围新增实机证据；不代表完整背压矩阵、整体资源余量或 MPU 首版签收。

## 本轮结果

- 当前普通镜像 `F1AB9BACFC02716D7F25278DB64E5B4A1C49D91B5075DFA017F924898AB9CA83` 的 123416 B Flash load 全部匹配；唯一探针及 COM6 父关系核对通过。未修改生产 Rust、重建、烧录、复位或重涂栈。
- 实际 `0x0800C104` 硬件断点现场：pid3、票据 1046443、TxReady 请求空间 141 B、TX ring 占用 1018 B，剩余空间确实不足。等待表、UART 动作、Blocked 状态、SVC 帧/请求和有效截止相符，两份固定范围读取一致。
- TX PSP 水位 184 B，既有条件静态界 212 B；MSP 水位 3096 B，瞬时 SP 占用 288 B，既有条件界 4264/8192 B。不把水位当最坏峰值，不自动接受剩余余量。
- 原负载完成 61644 ms、129 组突发和 516 条完整 STAT，周期健康/采样各 12 条，零错误和重试。原 3000 ms 突发截止与 100 ms 节奏不变；队列峰值 3、TX pending 峰值 1020 B，不宣称满队列或日志饱和。
- 已撤销断点并恢复 FPB enable、debug freeze 和 CPU 运行。负载进程正常退出；OpenOCD 在采样结束后由所属进程管理器终止，其退出码 1 不等于固件失败。随后无烧录、无复位的普通 smoke 新通道准入及五命令通过。

## 工具修正与证据边界

首次实机采集因解码器混淆保护域保留栈和 TCB 可用栈而失败。生产 `ImageLayout::for_state` 将 TCB 起点设为跳过 guard 后的 `0x2001D820`；Domain 仍记录 `0x2001D800`。域初始化先清零整个 arena，再只填充可用栈，因此 guard 初值为零，不是栈填充值。已按源码修正离线独立夹具、解码器和拒绝用例，没有改固件。

首次失败原样保留，其负载被停止，不能追溯转签为 60 秒通过。旧原始现场只作为离线内容回归；本轮通过来自后续独立新批次。现有解码测试 15 组、新 HIL 离线测试 15 组，以及原资源观察回归 17 组均通过，不与 Rust 宿主 623 次执行相加。

观察窗口读取原第二组写入记录，并延后观察 10 ms，但不延后工作负载；它不证明线缆已空或捕获恰好属于第二组。主机采集调用区间包含本地来源哈希、传输等待及读取，不是 CPU 停核时长。本样本明确受调试器干扰，不能用于微秒性能、无干扰运行或将 Idle 原 FAIL 改判为通过。

## 结果入口

- [完整报告、命令及有限重放](../../runs/mpu-reference-backpressure/20261101-v2/REPORT.md)
- [正式实机结果](../../runs/mpu-reference-backpressure-hil/20261101-053455-f706bc/result.json)与[关联现场/负载](../../runs/mpu-reference-backpressure-hil/20261101-053455-f706bc/backpressure-observation.json)
- [保留的首次失败](../../runs/mpu-reference-backpressure-hil/20261101-052944-45ef93/result.json)
- [暖运行 smoke](../../runs/smoke/20261101_053732_fc48cf_f411-nucleo/summary.json)
- [封存字节索引](../../runs/mpu-reference-backpressure/20261101-v2/closeout.json)：1206 文件，SHA256 `360AAEB5A5AFA7DEEAEE2676AC000AE80DECAA765CC023ADFAA8C4FCB5C34B81`。

下一步是普通 Debug 背压/栈关联，再处理剩余支持异常动态资源及整体余量接受。冻结 Idle 性能 FAIL 和最终 N/K 签收仍开放，不新增 N 关闭或调整完成率。冻结 Goal/架构文件保持不变；正式新入口及测试边界已同步，README 默认产品行为未变，无需修改。
