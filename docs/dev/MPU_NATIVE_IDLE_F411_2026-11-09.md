# 两份原生混合 FP/Idle 候选的 F411 实机结果

## 结果与范围

2026-11-09 21:30–21:35（北京时间），既有 Release/Debug 两份原生 `fp-context` 候选各执行一次正式 HIL，均通过。每份固件包含三个受保护 actor、一个可信混合基本/浮点任务及 Idle；这是上下文专用固件，不是四任务普通 APP，也不是完整 N18 或资源验收。

本批复用已完成的精确 ELF 静态证明和七方法/三十九拒绝检查，未重新构建，未修改生产代码、MPU 布局、观察器、判定标准、两份冻结 Goal 或旧失败。正式设备入口仍为 `run_mpu_hil.ps1 -ContextProbe -ContextResourceEvidence`。未重复八格实验或一小时长稳。

| 项目 | Debug | Release |
|---|---:|---:|
| ELF SHA-256 | `006F784C705501707CB0A72C216DC4690DBDAA29697837013E383F2444EB2B27` | `02A80E77BF22A2692F1C5CC4DDBF5F226C89F7E4C404411BFF92DA1369E9116D` |
| 原始非停核观察跨度 | 10.8347451 s | 10.8211884 s |
| 受保护 actor 最小已完成轮数 | 95 | 95 |
| 可信混合完整轮数/原始保存/恢复 | 64/64/64 | 64/64/64 |
| MSP 水位下界 / 条件静态界 / 容量 | 4888/7604/8192 B | 1160/1860/8192 B |
| Idle 水位下界 / 保守静态界 / 容量 | 124/376/512 B | 80/220/512 B |
| FPONE 水位下界 / 静态界 | 392/576 B | 208/236 B |
| FPTWO 水位下界 / 静态界 | 300/576 B | 208/236 B |
| BASIC 水位下界 / 静态界 | 72/76 B | 72/76 B |
| TRUSTED 水位下界 / 静态界 | 656/896 B | 280/316 B |

原检查器要求的完整整数/浮点寄存器银行、可信任务基本到扩展帧转换、Idle/IRQ 进度及无意外故障均满足。可信普通路径计数仍按实际记录为保存 64、恢复 63，不改写成 64/64；原始混合浮点保存/恢复各为 64。

每个候选都经过唯一探针/串口父关系检查、原 watchdog 配置预检、正式烧录与全 Flash 对照。三个非停核上下文快照一致，达到原至少十秒跨度后才进行固定八区段、每块至多 64 字、两遍停核栈读取；读取后 debug freeze 恢复并继续 CPU。结果再次从原始上下文、Flash 和栈传输日志独立重解码。

水位仍是下界：canary 碰撞未排除，未写栈帧也可能被漏计；静态差值不是已证明的运行余量。`runtime_margin_accepted`、`full_resource_accepted` 和物理微秒验收标志均保持 false，不把有限成功样本称为最坏峰值或 WCET。

## 上次链路失败与本批端点

上批 `v2` 在候选烧录前出现 `Unable to set adapter speed`，该原始失败继续保留。本批重新安排的依据是其随后普通 APP 恢复、同配置 OpenOCD 全 Flash 回读和新 smoke 已成功，而不是把旧失败忽略后直接补算通过。

本批核对的仍是探针 `0483:374b:02290191523200213638414B` 和 COM6，串口父设备包含同一序列号。两次预检均未再报告速率错误，原工具、1800 kHz 配置和拒绝规则不变。链路本次可用不证明旧错误根因已定位，不声称做了驱动、探针固件或内核修复；没有修改 Option Bytes 或自动整片擦除。

所有权收尾按原协议进行。非停核 OpenOCD 观察进程在采样后主动结束，其回执记录退出码 1、`owned_process_stopped=true`、`termination_outside_samples=true`；不把该退出码写成 0，也不把它误当采样内失败。串口采集进程正常关闭、退出码 0；主批及烧录/读回/复位命令正常退出，无未知进程树。

## 普通 APP 恢复

两份候选完成后，恢复既有普通保护镜像 `43E00BF47343C68BD7D28A03CD3D5F05D4FCEF720B29F7790AE436EFF36E4159`。正式烧录/verify 后，全量 123624 字节 Flash 与 ELF 一致；重新复位的 smoke 取得启动横幅，串口命令 5/5 通过。

恢复是独立收尾证据，不代表普通 APP 的完整隔离、资源、时延、watchdog 故障或长稳重新验收。板上最终为普通保护 APP，不留专用无 watchdog 夹具。

## 剩余边界

本批只接受上述两个当前候选的专用上下文/栈观察。其余原生 IRQ、故障/权限、全部资源与物理性能矩阵仍须按冻结条件分别核对，不能用这两个代表样本签整个组。旧候选、旧 Debug Idle 进度失败、无端点停止及速率预检失败均不改写。本批不新增 N 关闭，不宣布整个 MPU Goal 完成。

## 证据

- [前置静态及观察器接入](MPU_NATIVE_IDLE_HIL_2026-11-09.md)
- [上次预检停止与恢复](MPU_NATIVE_IDLE_HIL_PREFLIGHT_2026-11-09.md)
- [本批固定计划](../../runs/mpu-native-idle-hil/20261109-v3/plan.json)
- [本批结果](../../runs/mpu-native-idle-hil/20261109-v3/physical-result.json)
- [Release 正式 HIL](../../runs/mpu-context-resource-hil/20261109-213055-d3cc43/result.json)
- [Debug 正式 HIL](../../runs/mpu-context-resource-hil/20261109-213239-0029b3/result.json)
- [恢复 Flash 对照](../../runs/mpu-native-idle-hil/20261109-v3/restore-release/flash-comparison.json)
- [复位后普通 APP smoke](../../runs/smoke/20261109_213515_54b925_f411-nucleo/summary.json)
- [本批封存](../../runs/mpu-native-idle-hil/20261109-v3/closeout.json)
