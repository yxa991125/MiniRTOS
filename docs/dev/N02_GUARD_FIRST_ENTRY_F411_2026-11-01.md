# Guard 修复候选的 F411 初始化复验

## 结论

最新普通 Debug D9A7E8AF 与 Release CFFDF5D4 已分别通过正式 F411 首次入口验证。八个真实任务入口均确认：预置非零私有状态被初始化为零、32 B guard 哨兵保留、合法初始化头及状态参数匹配、非特权 Thread 使用所属 PSP。没有用专用 worker 替代正常任务。

普通 Release CFFDF5D4 已留在板上；新启动及无复位暖运行各五命令通过。这补足 guard 修复后当前普通候选的初始化/真实入口实机证据，不继承旧候选 8E78F24B 的板态。本批不签完整资源余量、性能、长稳、物理故障矩阵或 N02 整项，不改冻结文档。

## 采集边界

沿用 `run_mpu_hil.ps1 -ReferenceEntryObservation` 正式独占模式、唯一 ST-Link/COM 父设备核对、正式烧录及完整 Flash 回读。端点为序列号尾部 3638414B 的板载 ST-Link 与 COM6，沿用独立板、仅板载串口/调试连接的用户授权；无擦除或 Option Bytes 改动。

协议 v2 仅接受已审查的两份 guard 修复普通镜像及对应 ARM 布局。实际 Reset PC/MSP 已核对、CPU 停在复位入口后，首次 resume 之前，将固定私有状态写成 `0xA5A5A5A5`、guard 写成 `0x47554152`，每段至多 64 字且逐段回读。未涂写内核 RAM、初始化头、可用栈或由目标指针指定的范围。

随后四个硬件断点捕获真实入口首指令，检查完整私有状态为零、八个 guard 字保持、R0/头/栈/权限/故障与 MPU 状态，再移除本批断点并恢复调试状态。首坏即停、没有重试。守卫哨兵保持是初始化写集合证据，**不是本轮新执行的 MPU 越域或 guard 访问故障测试**。

## 实际结果

| 角色 | 状态地址 | 状态字节 | Debug 入口 PSP | Release 入口 PSP |
| --- | --- | --- | --- | --- |
| 命令 | 0x20018008 | 908 | 0x20019FE8 | 0x20019FF8 |
| RX | 0x2001C008 | 276 | 0x2001CFE8 | 0x2001CFF8 |
| TX | 0x2001D008 | 516 | 0x2001DFE8 | 0x2001DFF8 |
| 健康 | 0x2001A008 | 624 | 0x2001BFE8 | 0x2001BFF8 |

所有入口 CONTROL=3，MSP=0x20020000，BASEPRI/PRIMASK/FAULTMASK 为零，Thread/Thumb 状态有效，故障状态为零，MPU_TYPE=0x800、MPU_CTRL=5。完整 Flash 比较分别为 353848 B / 123460 B；没有只比较固件标识。

- Debug 正式样本：[154505-1f46ff](../../runs/mpu-reference-entry-hil/20261101-154505-1f46ff/result.json)。
- Release 正式样本：[154553-ebd14f](../../runs/mpu-reference-entry-hil/20261101-154553-ebd14f/result.json)。
- Release 新启动：[154614_40fb4c](../../runs/smoke/20261101_154614_40fb4c_f411-nucleo/summary.json)，有效启动横幅及五命令通过。
- 无复位暖运行：[154619_c72c1c](../../runs/smoke/20261101_154619_c72c1c_f411-nucleo/summary.json)，五命令通过；两次 smoke 均未烧录。

正式观察子进程及父批次均已退出，无未知进程树。断点、FPB enable、debug/freeze 配置恢复且 CPU 已运行，最终普通 APP 非专用故障停机固件。

## 工具验证与证据

新增固定初始化挑战和 guard 回读，保留原入口、权限、范围、第一处失败停止及清理断言。离线 [154241-e6ceec](../../runs/reference-entry-tests/20261101-154241-e6ceec/result.json) 的 13 项通过；增加原始记录先后顺序拒绝后，最终 [154346-c57416](../../runs/reference-entry-tests/20261101-154346-c57416/result.json) 的 14 项通过、零失败/错误。仅最终版本进入实机批次；合成目标不是 CPU 权限或实机证明。

新旧协议分开：v1 记录不能冒充 v2 的非零状态挑战或 guard 保持。旧失败与历史报告不改写。预算复核仍为[当前四镜像条件预算](MPU_GUARD_PSP_BUDGET_2026-11-01.md)，本批未改生产源码或固件、未重新运行 Rust 宿主/QEMU/兼容构建。

父批次与原始输入见[本批结果](../../runs/mpu-guard-first-entry/20261101-v1/result.json)、[独立回放及封存](../../runs/mpu-guard-first-entry/20261101-v1/closeout.json)。后续按冻结条款复核 N02 全项及其环境证据，不把 N03/N18/N22 先关闭新增为 N02 的隐含依赖；完整运行余量、Debug 背压及冻结性能失败继续独立保留。
