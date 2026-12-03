# 当前最大输入资源与组帧边界

日期：2026-11-01。对应冻结 TODO 2.10、K04/K11/K12。当前普通 Release CFFDF5D4、Debug D9A7E8AF 分别完成合法 192 字节输入与关联资源观察，随后各通过原八项组帧/错误恢复测试。没有修改生产、构建、容量、刺激协议或性能门槛。

本轮补当前候选的有限子范围，不关闭完整 N15/N03/N18/N22、完整资源余量或整体 Goal；N01 历史与 N02 单项关闭状态不变。

## 顺序与来源

完整候选哈希及固定容量见[静态资源记录](MPU_CURRENT_STATIC_RESOURCE_2026-11-01.md)。各 156 项编译输入、原普通条件预算、工具及正式入口核对后执行；58 项组帧、55 项压力离线检查按未变输入复用，不算本轮新增执行。

Release 在仍连续运行的既有一小时周期内先做完整 Flash 比较，不烧录、不复位；先 MaxLineValidation，再正式资源观察自己的 60 秒负载/读取，最后 FramingValidation。复用[既有整小时证据](MPU_CURRENT_RELEASE_ENDURANCE_2026-11-01.md)，不重跑一小时。

Debug 单独烧录当前普通镜像、完整 Flash 比较、新启动 MaxLineValidation，通过原 60 秒基线及正式资源入口另一个 60 秒负载/读取后，再执行 FramingValidation。192 字节后的基线、资源负载及读取之间无复位/栈重涂。

主动 193 字节溢出会累计 line_drop，因此放在零错误健康/资源负载之后，不清计数、不把错误刺激后正常负载的失败改为通过。两种配置均保留原 115200 baud、3 秒用例截止、60 秒资源负载及零重试。

## 组帧与协议

| 原用例 | 当前 Debug / Release |
| --- | --- |
| 合法192字节，ECHO内容187字节 | 各先独立MaxLineValidation通过，八项组帧中再验证一次 |
| 分片/粘包、空行/CR、00/7f/80过滤 | 各按原字节刺激及完整预期回复通过 |
| 未知命令、LED/PWM错误、CNC不支持 | 各按原错误回复通过；不宣称LED/PWM物理输出验收 |
| 193字节后恢复 | 各一次明确line_drop，恢复ECHO完整返回 |
| 超长尾部丢弃 | 尾部PING不产生PONG，后续合法ECHO返回，各一次line_drop |

每份完整组帧样本为8用例、12次分片写入、14条业务回复、2次预期line_drop；末尾STAT确认累计line_drop=2，其余UART错误/溢出、cmd_drop、失活、栈告警为0。合法最大输入样本末尾line_drop=0。

正式入口用主机单调计时判定原3秒截止；用例实际观察范围Release140–323 ms、Debug155–339 ms，不作为SVC/关中断微秒性能。原始串口文件是已完成读行/写入记录，不伪称UART总线波形或部分字节到达时刻。

样本：[Release最大行](../../runs/smoke/20261101_191508_a9937e_f411-nucleo/summary.json)、[Release八项](../../runs/smoke/20261101_191700_f30151_f411-nucleo/framing-result.json)、[Debug最大行](../../runs/smoke/20261101_191744_5bb64d_f411-nucleo/summary.json)、[Debug八项](../../runs/smoke/20261101_192111_9232ee_f411-nucleo/framing-result.json)。

## 资源与持续进展

| 观察 | Release | Debug |
| --- | ---: | ---: |
| 最大输入后资源入口负载 ms / 完整STAT | 61884 / 520 | 61639 / 360 |
| Debug另行基线 ms / 完整STAT | 不重复旧一小时 | 62116 / 364 |
| 每个60秒负载的周期健康/采样 | 12 / 12 | 12 / 12 |
| 原始两遍MSP/缓存使用 B | 3096 / 3096 | 6620 / 6620 |
| 既有条件MSP界/容量 B | 4264 / 8192 | 7824 / 8192 |
| MSP缓存年龄 tick / 负载到停核 tick | 32 / 3976 | 5 / 3771 |

每份负载五角色都有运行进展、四路心跳和正常watchdog推进，未记录错误、重试、失活或栈告警。所有PSP历史低水位在原条件界内：

| 角色 | Release缓存使用/条件界/可用 B | Debug缓存使用/条件界/可用 B |
| --- | ---: | ---: |
| Idle | 80 / 84 / 512 | 160 / 240 / 512 |
| 命令 | 816 / 960 / 4064 | 2904 / 3048 / 4064 |
| RX | 304 / 332 / 2016 | 1504 / 1672 / 2016 |
| TX | 184 / 212 / 2016 | 1584 / 1688 / 2016 |
| 健康 | 1008 / 1136 / 4064 | 3352 / 3712 / 4064 |

PSP来自生产缓存的历史低水位，不是原始PSP全扫描。MSP虽有两遍原始读取，也仍为执行过路径的水位，不是全部最坏界或余量自动接受。资源读取发生在合法192字节之后、主动溢出之前，因此不能据此签收193字节错误路径的MSP峰值。

正式观察：[Release](../../runs/mpu-reference-resource-hil/20261101-191517-4fb0f9/resource-observation.json)、[Debug](../../runs/mpu-reference-resource-hil/20261101-191920-7468a8/resource-observation.json)。冻结Idle性能失败、完整异常/FP资源及全部压力要求保持开放。

## 收尾与复核

最后重新核对唯一ST-Link/COM6父关系，恢复普通Release CFFDF5D4，123460 B完整Flash匹配；[新启动五命令](../../runs/smoke/20261101_192134_205482_f411-nucleo/summary.json)和[无复位暖运行五命令](../../runs/smoke/20261101_192139_ac345b_f411-nucleo/summary.json)通过。所有本批所属进程终态退出、调试恢复；没有擦除或Option Bytes改动，板上为普通健康/watchdog配置，不是专项故障固件。

本批原始执行、逐字节输入/逐行回复重放、三份负载内容审计、两份MSP重放、14项损坏串口记录拒绝及来源封存位于`runs/mpu-current-input-resource/20261101-v1/`。没有失败输入重放，恢复普通镜像不计作测试样本重试。

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -B runs/mpu-current-input-resource/20261101-v1/finish.py --verify
```
