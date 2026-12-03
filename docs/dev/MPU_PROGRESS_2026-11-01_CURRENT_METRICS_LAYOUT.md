# 当前计时候选 ABI 与覆盖控制

日期：2026-11-01。本轮只做离线准备，没有访问探针/串口、烧录、复位或修改计时端点/阈值。两份冻结文档不变，最后一次板上确认仍是此前恢复的普通 Release `9214A18D...`，不是本轮计时固件。

## 实际构建与存储

复用正式 `build_board.ps1 -Mode protected-reference-timing`，构建当前源码对应的两个 role13/variant0/flags7 专用计时镜像；不把它们当普通 role11 APP。各自与当前普通镜像的编译来源清单完全相同，配置身份分开保存。

| 项目 | Release | Debug |
| --- | --- | --- |
| 计时 ELF SHA256 前缀 | `B98C2E00` | `02488C38` |
| 普通 / 计时内核静态段 | 28400 / 32496 B | 28572 / 32664 B |
| 实际静态增量 | 4096 B | 4092 B |
| 原增量限额 | 4096 B | 4096 B |
| 计时 Flash load | 131296 B | 371620 B |

实际 ELF 身份、时基记录及计数结构的符号/DWARF、字段、范围与互不重叠检查通过；四类计数存储合计 4008 B。另保存三个实际 Idle/dispatch 指令摘录，仅作为后续审查输入，不把局部反汇编当作完整可达性或栈界证明。

**静态段在限额内不等于配对栈预算通过。** 当前普通预算的 PSP/MSP 不能直接移用到计时镜像，原 64 B 插桩栈差额前置尚未重绑。没有修改预算状态或填入旧数值取得 HIL 准入。

## 解码与拒绝检查

在两份实际新布局上，各执行原测试类中的 10 个既有纯解码用例及 1 个新增控制，共 22 次执行通过；这不是完整 metrics/传输/负载套件，也不是 22 项交付关闭。

新增控制构造所有 SVC 类、四个 runnable 角色和其他掩码上下文均有合法阈值内样本，仅 Idle 银行为空的情况。生产解码器仍必须返回 `mask_contexts=[idle]`，覆盖与性能接受均为 false。补齐合成 Idle 样本后，缺项列表虽清空，合成读出仍不能接受物理性能。既有 101 us 和 20001 us 超标、坏计数、坏编码、未完成发布等拒绝控制保持。

四个实际准入检查也通过：每个新 profile 分别拒绝普通-only 预算及旧配对预算。前者没有插桩栈证明，后者未绑定新 ELF；不能用重命名或历史同名样本绕过。

首轮适配器从错误模块捕获 Refusal，导致 AttributeError；原失败/栈保留在 v1。v2 只修正异常命名空间，不改变拒绝条件。最初构建命令误传仅适用于 link-only 的 StackAuditPython，正式入口提前拒绝，随后以正确参数构建；未放宽构建守卫。

## 剩余工作

下一步对当前普通/计时对重新建立实际 PSP、生命周期 MSP 与阶段差额依据，复用现有检查器，不重新扩大证明框架。只有满足原配对前置后才能进入正式计时验收。

Idle 空路径修正后的掩码覆盖仍需单独核对；零 Idle 样本不能记 PASS。本轮没有豁免该上下文、缩减覆盖要求或修改解码器生产逻辑。原性能失败、Debug 背压失败、完整资源余量及最终 N/K 签收继续开放，未新增 N 整项关闭。

生产源码及既有普通候选输入保持不变，未重跑 Rust 宿主、完整 MPU/调度 QEMU、兼容构建或实机测试。新增控制已加入正式离线 metrics 测试类，但完整入口仍须匹配的新配对证据，不能用本轮纯解码选择执行替代。

## 证据入口

- [当前布局、存储及 22 次控制结果](../../runs/mpu-current-metrics-layout/20261101-v2/result.json)与[测试日志](../../runs/mpu-current-metrics-layout/20261101-v2/tests.log)
- [实际 Idle 指令摘录](../../runs/mpu-current-metrics-layout/20261101-v2/native-idle.json)、[适配说明](../../runs/mpu-current-metrics-layout/20261101-v2/ADAPTER_NOTES.md)及[初次失败](../../runs/mpu-current-metrics-layout/20261101-v1/result.json)
- [Release 构建回执](../../runs/build/20261101_090700_a255e6_f411-nucleo_release_protected-reference-timing/build_meta.json)
- [Debug 构建回执](../../runs/build/20261101_090736_593f9c_f411-nucleo_debug_protected-reference-timing/build_meta.json)
- [最后一次普通 Release 恢复记录](MPU_PROGRESS_2026-11-01_BACKPRESSURE_PRECONDITION.md)
