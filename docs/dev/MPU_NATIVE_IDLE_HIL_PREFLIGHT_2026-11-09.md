# 原生 FP/Idle 实机批次的预检停止与恢复

## 结果

2026-11-09 20:35–20:36（北京时间），收到同一 F411 已接回的确认后，使用新的 `20261109-v2` 目录续接既有两份 Debug/Release 候选。未覆盖此前无设备的 `v1` 记录，未重新编译或重复离线测试。

唯一探针 `0483:374b:02290191523200213638414B` 和 COM6 核对通过；串口父设备包含相同探针序列号，设备状态正常。既有封存的 2233 项实际输入逐项校验通过；资源清单逐字节复用，观察器、恢复流程及阈值未改动。

首个 Release 正式 HIL 在烧录前停止：`watchdog-precondition` 的 OpenOCD 输出含 `Error: Unable to set adapter speed`。虽然命令退出码为 0，且读出了 Cortex-M4、目标电压 3.273020 V 和三个配置寄存器，原检查器仍按错误行拒绝继续。本批没有执行候选烧录、候选 Flash 回读、寄存器轮次观察或栈水位读取；Debug 未启动。新增候选实机通过数为 0，不能算上下文恢复或资源验收失败，也不能算通过。

普通保护 APP 恢复已完成：正式 `flash_board.ps1` 烧录并校验既有 ELF `43E00BF47343C68BD7D28A03CD3D5F05D4FCEF720B29F7790AE436EFF36E4159`，全量 123624 字节 Flash 回读一致，新的复位后 smoke 取得启动横幅及五条命令 5/5 通过。恢复不改判本批失败，不认证完整隔离、资源或物理性能。所有子进程均已结束，未出现未知所有权。

## 已知事实与未证实原因

- 历史成功样本 `20261104-052134-7fadc7` 使用同一预检 Tcl、OpenOCD 二进制及配置。Tcl 固定请求 1800 kHz，未改变速率或调试传输。
- 历史与本次日志均识别 `STLINK V2J31M21`、Cortex-M4 及相同的 `OPTCR=0FFFAAED`、`DEBUG=0`、`FREEZE=0`；本次额外出现设置速率错误。
- 随后的普通 APP 恢复使用 probe-rs 1800 kHz 成功；恢复回读的 OpenOCD 固定配置也成功，未报告同一错误。这证明链路在本批后续操作中可用，不证明首次失败的具体原因，也不允许补算未执行的候选测试。
- 当前没有证据把此错误归因于 MPU、PendSV、栈界或新候选代码。是否属于 USB/ST-Link 初始化的瞬态失败仍是待验证假设，不以推测修改生产内核或检查器。

## 后续边界

保持本批首错停止，不自动重试、不更新探针固件、不修改 Option Bytes、不整片擦除，也不忽略 OpenOCD 错误。下一设备批次仍需独立新目录和新端点记录；先明确诊断或重试安排，再进行候选观察。当前普通 APP 已恢复，无需为保留此失败再次烧录。

两份冻结 Goal 未变，原有性能 FAIL 保留；本批不新增 N 关闭，不宣布 N18、完整资源或整个 MPU Goal 完成。

## 证据

- [前置计划及离线结果](MPU_NATIVE_IDLE_HIL_2026-11-09.md)
- [本批结果](../../runs/mpu-native-idle-hil/20261109-v2/physical-result.json)
- [实际端点](../../runs/mpu-native-idle-hil/20261109-v2/physical/release-fp-context/endpoints.json)
- [正式 HIL 首错](../../runs/mpu-context-resource-hil/20261109-203515-b1a4f1/result.json)
- [OpenOCD 原始错误](../../runs/mpu-context-resource-hil/20261109-203515-b1a4f1/watchdog-precondition.stderr.log)
- [恢复 Flash 对照](../../runs/mpu-native-idle-hil/20261109-v2/restore-release/flash-comparison.json)
- [复位后普通 APP smoke](../../runs/smoke/20261109_203639_da2aca_f411-nucleo/summary.json)
- [本批封存](../../runs/mpu-native-idle-hil/20261109-v2/closeout.json)
