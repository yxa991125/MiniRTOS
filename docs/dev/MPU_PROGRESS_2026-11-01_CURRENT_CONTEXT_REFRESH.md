# 当前候选 F411 浮点与 IRQ 现场复验

日期：2026-11-01。本批复验原有八个 ContextCase，不新增矩阵维度，不改生产上下文、MPU/IRQ 策略、栈、计时端点或阈值。两份冻结目标文档不变，独立测试板授权沿用，每次正式入口核对唯一探针与 COM6 父关系。

## 构建与离线检查

正式构建当前 Debug/Release 共 16 份专用镜像，实际 ELF/类型/指令检查通过。原 FP、策略、IRQ 观察器套件分别 9/5/6 项，共 20 项通过，绑定 6/2/8 份实际 ELF；FP 套件中的四项入口拒绝检查保留。

当前 release Flash/观察绑定与原物理样本不满足完整复用条件，因此八格全部为新 F411 执行，无物理复用、无重试。原浮点/策略批次恢复失败及 IRQ 判据失败继续保留，不改写旧结论。没有重建未变化的普通/计时镜像，也未重跑完整宿主、QEMU 或多板矩阵。

## 实机结果

| 场景 | 当前结果 |
| --- | --- |
| FP 完整现场 | 两个授权 FP actor 与基本帧 actor 至少完成 64 轮；首次银行为零，私有 S0-S31/FPSCR 模式在阻塞恢复和可信 IRQ 扰动后保持 |
| 首次未授权 FP | 实际 UsageFault/NOCP，任务/域及指令 PC 匹配，未完成 FP 捕获 |
| 切换撤权 | 授权 actor 后的未授权 actor 在可信 IRQ FP 扰动后仍被硬件拒绝，实际 CPACR 与基本帧故障记录匹配 |
| 中断策略 | 18 个准备期、两个晚期只读拒绝符合预期；真实 MON_EN 使能被拒绝并恢复，采用实际四位优先级 |
| basic-aligned / padded | 嵌套硬件帧 32 B、填充 0/4 B，对应 MSP 硬件差值 32/36 B |
| fp-aligned / padded | 嵌套硬件帧 104 B、填充 0/4 B，对应 MSP 硬件差值 104/108 B |

四个嵌套场景分别记录 195 次真实 IRQ6、390 次 Handler 来源拒绝，包含首次任务指令前 pending 尾链，完整 R4-R11、S0-S31/FPSCR 私有模式及线程 CONTROL/EXC_RETURN/PSP 现场符合判据。基本与扩展异常返回值分别为 `0xfffffff1` / `0xffffffe1`，对应被抢占的 SysTick Handler；不将其误当线程异常返回值。

八格均经过独立复位、完整 Flash 回读、严格串口检查及三次非停核固定范围 RAM 观察，最短保守 PC 观察跨度 10.9167628 s。MON_EN 的配置拒绝不证明 DebugMonitor 处理器投递；真实嵌套证据来自四个 IRQ6 场景，而非策略场景。

上述 MSP 差值仅为硬件帧及对齐填充，不含汇编手工压栈和 Rust 调用链，不是完整栈余量、微秒性能或 WCET 证明。场景使用共享生产启动/创建、SVC、PendSV 与故障路径，但专用 actor 不等于四个正常业务 worker。

## 恢复与封存

全部通过后，经正式入口恢复普通 protected-reference Release `9214A18D20A5069E4D4A4BF1D5D8727FED56736F0692D580C7A581B6EB282D0C`。完整启动横幅、五命令及全部 123492 B Flash load 对照通过，随后单独无烧录/无复位暖运行五命令通过；所属进程退出、串口释放。板上最后确认为普通 APP，不是停机探针固件，不算新一小时或 FullHealth。

封存初版直接比较原生 tuple 与 JSON 数组而拒绝；实际 ELF 哈希一致，经完整 JSON 结构规范化后检查所有字段相等。原脚本/日志保留，没有删字段、放宽正式观察器或重跑硬件。最终 2501 个输入文件只读复核通过，包含实际构建 ELF/map、源码、原始快照、门槛与恢复回执。

## 剩余边界

本批接受的是当前八格子矩阵，不自动关闭完整 N18/N24 或整体目标。不承诺 lazy-FP、任意 IRQ 拓扑/可信任务组合、DMA 隔离、完整资源余量或冻结性能。Idle 覆盖、旧性能失败、Debug 背压及最终逐项签收保持开放，不因样本数增加抬高正式关闭率。

## 证据入口

- [构建、门槛及八格原始索引](../../runs/mpu-current-context-refresh/20261101-v1/result.json)
- [实际现场与封存输入](../../runs/mpu-current-context-refresh/20261101-v1/closeout.json)
- [普通启动](../../runs/smoke/20261101_105601_534b5b_f411-nucleo/summary.json)、[完整 Flash](../../runs/mpu-current-context-refresh/20261101-v1/restore/flash-comparison.json)、[暖运行](../../runs/smoke/20261101_105620_afb613_f411-nucleo/summary.json)
- 复核：`runs/tooling/stack-audit-py312/Scripts/python.exe -B runs/mpu-current-context-refresh/20261101-v1/verify.py`
