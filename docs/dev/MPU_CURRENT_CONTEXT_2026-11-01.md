# 当前异常与浮点现场复核

日期：2026-11-01。冻结 TODO N18/K05/K06 的既有八类 ContextCase，双配置重建16份、既有观察器20项检查及Release八次F411执行通过，最后恢复普通CFFDF5D4。没有生产、夹具、协议、栈容量、性能门槛或冻结文件改动。

## 当前证据

此前最新16份现场固件消费166项输入，其中`image.rs`与`scheduler.rs`已变化，因此先重建、检查实际Flash及观察绑定，而非按相同提交号继承。当前16份构建均绑定现行输入，正式FP9/策略5/IRQ6观察器检查使用全部实际ELF通过；Debug只取得构建和离线绑定，不记为Debug实机运行。

| Release子项 | 实际结果 | 原始F411样本 |
| --- | --- | --- |
| FP上下文 | 三actor，至少64轮；首/后任务初始S0-S31/FPSCR全零、后续完整模式保持，含可信SysTick噪声与Idle | [fp-context](../../runs/mpu-context-hil/20261101-193604-ff1336/result.json) |
| 未授权FP | 基本帧actor真实NOCP，准确任务/域/FP指令，未完成非法bank捕获 | [fp-denied](../../runs/mpu-context-hil/20261101-193637-c58452/result.json) |
| FP权限撤销 | 已授权actor后切到未授权actor，真实NOCP；可信IRQ自身FP使用不授予线程权限 | [fp-revoked](../../runs/mpu-context-hil/20261101-193710-2897ff/result.json) |
| 中断策略 | 18项准备拒绝及2项晚期只读拒绝，含实际DebugMonitor使能检测、三NVIC银行、4位优先级，随后混合帧执行通过 | [irq-policy](../../runs/mpu-context-hil/20261101-193743-e73cc4/result.json) |
| 基本帧/无填充 | 嵌套硬件帧32 B，MSP差32 B | [basic-aligned](../../runs/mpu-context-hil/20261101-193817-7b87b5/result.json) |
| 基本帧/填充 | 帧32 B加4 B，MSP差36 B | [basic-padded](../../runs/mpu-context-hil/20261101-193852-3c3a45/result.json) |
| 扩展帧/无填充 | 帧104 B，MSP差104 B | [fp-aligned](../../runs/mpu-context-hil/20261101-193927-9f2bf8/result.json) |
| 扩展帧/填充 | 帧104 B加4 B，MSP差108 B | [fp-padded](../../runs/mpu-context-hil/20261101-194001-8657ed/result.json) |

每格有完整Flash比对、独立复位、严格串口验证与三次非停核RAM快照，最短保守观察10.9158918个PC秒，不作目标时钟精度或微秒性能测量。四种IRQ格各含195次真实IRQ6抢占、390次Handler来源拒绝、首次指令前真实pending尾链，以及至少64轮基本/FP actor阻塞恢复；指定R4-R11、S0-S31/FPSCR、CONTROL、EXC_RETURN和返回MSP符合原断言。

硬件帧/填充差值不含其后的汇编手工压栈和Rust父链；MSP底部哨兵不变不是完整峰值预算。专用内核actor不冒充普通四任务worker，也不外推所有lazy/嵌套模式。

## 发现的复用误判

实际八份Release的文件支持Flash字节与前批相同，原始观察绑定在JSON表示下也相同，但旧编排直接比较`image.prepare`产生的Python元组与归档JSON数组，八格均被误判为绑定不同，因此重新跑了板。

这是编排工具的假阴性，不是MPU/浮点功能退化，也不能算八个新功能交付。原记录如实保留为八次新执行，不追溯改成复用。该问题需在本批封存后单独修正，并验证真实地址/布局/协议变化仍拒绝；不得只忽略字段或放宽绑定。诊断见`runs/mpu-current-context-refresh/20261101-v2/reuse-diagnosis.json`。

## N18仍未整体关闭

当前已证明上述既定物理子矩阵，但原条款还有不能由这些结果直接推导的内容：

- 普通Idle和可信IRQ不等于一个独立可信任务的整组寄存器模式验证。现有原生FP/IRQ主actor都用`TaskSpec::protected`；其他QEMU用例虽有可信blocker，仍需核对其是否实际覆盖冻结要求的可信/受保护混合现场。不能据任务存在即宣称全模式已测，也不要求新增任意笛卡尔积矩阵。
- 损坏SP/EXC_RETURN、帧尾和伪造来源的既有H/Q/F样本仍须按其真实候选核对。此八格不是全部恶意现场或诊断故障矩阵。
- 2.11要求的扩展现场资源边界仍须与完整调用链预算对应；正常四任务零FP条件预算不能自动接受专用FP/异常固件的全部运行余量。不能借此要求所有其他N先关闭，亦不能跳过N18自己的必需证明。

本轮不新增N关闭，不改100 us / 100 us / 20 ms或已有Idle性能FAIL。当前完整宿主/QEMU的未变消费输入结果保持原范围，未重复整套执行。

## 收尾

全部通过后核对唯一ST-Link/COM6，正式烧录普通Release CFFDF5D4；[新启动五命令](../../runs/smoke/20261101_194035_04e0cf_f411-nucleo/summary.json)、123460 B完整Flash比对及[无复位暖运行五命令](../../runs/smoke/20261101_194054_826866_f411-nucleo/summary.json)通过。所有本批所属进程终态退出、串口释放，板上不是专项停机固件。没有擦除或Option Bytes改动。

当前批次目录`runs/mpu-current-context-refresh/20261101-v2/`保存完整源/ELF/map/工具绑定、20项观察器检查、八份原始现场及封存。复核入口：

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -B runs/mpu-current-context-refresh/20261101-v2/verify.py
```
