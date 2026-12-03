# N03 历史来源与当前回执绑定

## 1. 本批结果

前批发现的 23 个历史输入变化已逐个找到**原哈希对应的保留字节**，全部位于既有 `runs/mpu-release-gate-debug-resource/20261103-v1/source/`，且原证据清单已绑定这些文件。没有用当前内容替换旧哈希，没有删除旧依赖或改写旧结果。

新视图位于 `runs/mpu-n03-resource-admission/20261110-v1/`：

- `normal-budget.json`：保留所有原预算数值、容量、假设和未验收标志，仅明确历史来源路径并绑定当前构建回执。
- `debug-historical-evidence.json`：原 62124 ms 健康负载的同镜像回执视图，不是本日新负载。
- `release-historical-evidence.json`：原 3601599 ms 长稳的同镜像回执视图；所需健康/摘要文件按原字节复制，tick、reset 和时长不变，不冒充新 epoch。
- `publication.json`：23 项版本映射、两份完整 ELF 相等证明、5729 项审查输入与双 profile 实际准备结果。

当前 Debug B50F1EC8/Release 43E00BF4 与预算原 02:47/02:46 回执中的**完整 ELF 文件完全相同**；当前 18:36/18:37 回执及各 156 项当前编译输入单独核对。不是只比较角色、符号地址或加载段，也没有把旧源码称作当前源码。

## 2. 实际离线回归

| 正式入口 | 本批结果 | 证据 |
|---|---|---|
| `scripts/test/run_reference_resource_tests.py` | 22 项通过，0 失败/错误 | 本目录 `resource-tests/` |
| `scripts/test/run_reference_backpressure_hil_tests.py` | 25 项通过，0 失败/错误 | `runs/reference-backpressure-hil-tests/20261110-064442-990672/` |

两组都传入新预算/历史证据视图和当前双普通构建回执。覆盖实际 ELF/DWARF、普通与 Debug 预算分支、坏配置/来源/证据拒绝、原始现场解码、真实 Tcl 在内存目标上的执行、首错清理和正式入口冲突拒绝；包含实际 Backend 的离线 preflight。没有执行 identify/readback/observe 硬件阶段。

精确命令、退出码、日志位置见本目录 `commands.json`；工具查询见 `tool-query.json`。之前 40 项背压工具测试及 34 项静态控制按其未变输入保留，不计为本批新执行。

## 3. 最大行覆盖的澄清

前批记录了“未单独请求 MaxLineValidation”。这只是入口标志的事实，**不能据此推出最大合法行功能未测**。

既有 Release `runs/smoke/20261103_050413_0167c2_f411-nucleo/` 与 Debug `050507_5845b6_f411-nucleo/` 的组帧计划都含 `max-192`。本批从原始 `serial.jsonl` 复核：各一次 192 字节合法命令（加 CRLF 共194字节）的发送尝试/完成、精确187字节 ECHO回复及先后/截止关系均一致；原 case 用时190/222 ms，无该 case 的 line_drop。结果见 `maxline-replay.json`。

这两份旧记录自身的 `runtime_image_attested` 仍为 false，且没有本 case 独立 PSP/MSP 采样；本批不改这些标志。功能输入覆盖、实际镜像绑定与资源峰值关联分别判断。后续不能仅为补一个入口标志重做协议实验；若资源采集确需最大输入刺激，应明确补的是采样关联，而非声称该协议从未运行。

## 4. 仍未完成的边界

**已解决：** 精确历史来源缺失绑定、旧/新回执路径与完整 ELF 关联、当前双 profile 的正式离线资源/背压准备及回归。

**尚未解决：** 本轮物理资源采集所需的真实运行 epoch 及精确背压样本、完整运行余量的最终签收。既有 Release 小时级资格有效，但不证明当前运行延续那个 epoch。原检查及 tick/reset 值均保留，禁止等待 uptime 超过旧数字或凭同为 software reset 就推定连续性。

下一有限批优先使用现有 Debug 60秒协议建立当批普通健康证据，再进行定向资源/背压补验；Release 的同镜像耐久资格与新采集 epoch 必须明确区分后再进入设备阶段。只沿用正式入口并自动核对唯一板卡端点，不重复八格或一小时，不修改性能计时端点/100 us/100 us/20 ms 门槛，也不把旧性能 FAIL 改为通过。

本批无生产/正式工具修改、固件构建、QEMU CPU 或 F411 操作。N03、完整资源余量、性能与整体 Goal 仍未签收。两份 Goal 和旧候选/失败/封存未改；根文档追加前版本另存，最后实际恢复记录仍为普通43E的03:49样本，不当作实时板卡身份。README 发布能力不变。
