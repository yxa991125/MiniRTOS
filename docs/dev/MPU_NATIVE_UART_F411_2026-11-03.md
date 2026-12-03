# 当前原生保存路径的 UART 截止实机回归

## 结论与边界

2026-11-03 23:22:39 至 23:33:42（北京时间），完成当前十二个 Release UART 专用镜像的 F411 实机回归，全部通过；随后恢复普通四任务保护参考 APP，完整 Flash 文件承载段比对及独立复位后的五命令烟测通过。本批无失败、无自动重试，不修改生产源码、冻结 Goal、计时端点或阈值。

本批证明这十二个镜像在**实际编译并执行原生 PendSV 保存前校验路径**时，指定 UART 截止与完成协议未回退；不外推完整 UART 服务矩阵、普通 APP 隔离、动态栈余量、FP 资源预算、物理微秒精度、完整性能、watchdog、长稳或整个 N18/MPU 目标关闭。新增 N 关闭数为 0。

## 输入与设备

- 前置离线资源矩阵：[封存清单](../../runs/mpu-uart-native-matrix/20261103-v1/closeout.json)，SHA-256 `AC01675726EECF45A27525B70456FF273987E93243E37D800CD04A43A43472D0`；3223 个输入在批前及批后重新校验。
- [精确镜像与资源索引](../../runs/mpu-uart-native-matrix/20261103-v1/resource-index.json)：每格绑定独立 ELF、构建元数据、资源证明及其哈希。条件静态 MSP 上界 4812/8192 B，不等于实测最大水位。
- 沿用独立 F411 测试板的既有授权。批前及每个正式 HIL 子批自动核对唯一探针 `0483:374b:02290191523200213638414B`、COM6 及其 USB 父设备；[首个端点回执](../../runs/mpu-uart-native-f411/20261103-v1/physical/endpoints.json)。
- 用户提供板卡标识为 **MB1136 rev C**；未取得 C-02/C-04 等具体子版本及 X2 的进一步证据，不能据此确认板载计时参考精度，也不假定存在外部校准参考。
- 硬件执行仅通过 `scripts/test/run_mpu_hil.ps1 -UartDeadlineProbe -UartResourceEvidence`，复用正式烧录、全 Flash 读回、专用复位和受控采集。没有修改 Option Bytes、另建设备访问旁路或运行 QEMU。

## 十二格结果

每格使用真实 UART/IRQ、生产等待完成路径、MPU 和任务上下文切换。`D` 为登记后第 20 tick；事件分别位于 `D-1/D/D+1`。三次非停核 RAM 观察覆盖至少 10 秒，串口原始字节与 RAM 独立交叉检查；本批最短保守跨度为 10.9466068 秒。

| 操作 | D-1 | D | D+1 |
|---|---|---|---|
| UART Read（13） | 成功，读取 1 B | TimedOut（8） | TimedOut（8） |
| UART Write（14） | 成功，追加 4 B `EDGE` | TimeoutNotSubmitted（15） | TimeoutNotSubmitted（15） |
| RX Ready（15） | 成功 | TimedOut（8） | TimedOut（8） |
| TX Ready（16） | 成功 | TimedOut（8） | TimedOut（8） |

四种成功均在登记后第 19 tick 交付；到期路径均在第 20 tick 唯一裁决，任务随后恢复。截止后的 RX 字节通过后续轮询取回，不被该次超时等待消费；截止/截止后的 Write 不追加 `EDGE`。不把等待恢复时刻当成新的授权截止。

六个 RX 类用例各由所属采集进程在启动登记后发送一次 `0xD3`，共 6 B；TX 类不发送宿主刺激。六个 TX 类实际载荷合计 6148 B，包含各 1024 B 预填充及唯一成功 Write 的 4 B。每格严格验证新启动记录、受控输入日志、完整载荷及单个终态结果。

每格还检查实时 MPU、无故障记录、登记栈内 PSP、任务生命周期、无 watchdog 启用/喂狗和稳定终态。专用固件按既有合同禁用 watchdog；这不是正常 APP 的 watchdog 复位试验。

## 恢复与证据

- [本批结果及十二个子目录索引](../../runs/mpu-uart-native-f411/20261103-v1/result.json)；[一次性编排源码](../../runs/mpu-uart-native-f411/20261103-v1/run.py)。首错即停，不在失败后切换固件继续采样；本批全部成功后才恢复普通 APP。
- 每个子目录保留 ELF、配置、输入哈希、原始烧录/读回日志、端点、复位日志、三次原始 RAM 读取、串口原始数据与分块日志、输入归属及进程清理回执。
- 普通 APP ELF SHA-256：`43E00BF47343C68BD7D28A03CD3D5F05D4FCEF720B29F7790AE436EFF36E4159`。恢复通过正式烧录入口，123624 B 文件承载 PT_LOAD 字节全部比对一致；[读回回执](../../runs/mpu-uart-native-f411/20261103-v1/restore-release/flash-comparison.json)。
- [新复位五命令烟测](../../runs/smoke/20261103_233335_cd509c_f411-nucleo/summary.json)：boot_seen=true，5/5，通过协议检查。该回执明确不签运行镜像持续证明、隔离、资源或计时验收。
- [文件级复核入口](../../runs/mpu-uart-native-f411/20261103-v1/finish.py)重新解释 36 份 RAM 原始快照、串口与归属记录，并重放 13 个镜像的原始 Flash 比对日志，不再次访问硬件；[封存清单](../../runs/mpu-uart-native-f411/20261103-v1/closeout.json)绑定报告和全部输入/产物。

## 后续范围

下一步对照冻结的 2.11 节及现有原生上下文实机证据，补齐受影响的扩展 FP 现场资源论证；性能、日志压力、watchdog、长稳及其他必选项仍分别验收。已有失败证据保留，不因本批十二格通过而改判，不增加或降低冻结条件。
