# role13 正式时基绑定与观察器辅助栈

本批继续冻结手册的既有 N22 路径。目标文档及既有四份开发/测试入口文件的六个哈希未变；没有修改 Rust/汇编固件、重建候选、访问板卡或改变时限/容差。

## 时基绑定

现有 `timing_calibration_image.py` 按正式构建记录选择匹配身份：旧 `protected-app-timing` 对应 role8，新 `protected-reference-timing` 对应 role13。直接调用解析器仍默认严格要求 role8，不能拿 role13、普通参考或其他诊断镜像代替。role13 另外要求参考启动及 BASEPRI 汇编源在当前构建清单内。

保留原 ARM ELF/只读加载身份、符号/内核 RAM 范围、DWARF 大小与偏移、时钟寄存器、逐项源码哈希及测试计数器排除检查。读地址和协议没有扩大；正式 HIL 通过原 `TimingCalibration` 入口复用该绑定，未添加旁路。

| 离线验证 | role13 | 旧 role8 |
|---|---:|---:|
| 校准协议/算术/实际 ELF 与元数据拒绝测试 | 67 通过 | 67 通过 |
| HIL 后端/端点/全读回/复位/清理测试 | 38 通过 | 38 通过 |

合计 210 次离线执行，不是新 CPU 或实机次数；部分通用测试在两种实际 ELF 上重复。跨身份、修改后的时钟字段和 ELF 元数据、错误传输与重试拒绝继续覆盖。读取绑定通过不等于物理时基、微秒指标或运行镜像认证已通过。

## 辅助入口预算

沿用现有栈分析器和严格调用链递推，只选择新观察器入口，不重复普通参考配置已闭合的 CFG 根。当前 release 真计数器镜像 SHA256 仍为 `D1C736C8B37BD571D46DD1CA8D339601859BD958BEB6E540D713282E181EAA64`，156 个固件构建输入全部匹配。

| 普通 C/汇编链 | 上界 B |
|---|---:|
| PRIMASK 禁用包装 | 64 |
| PRIMASK 启用、BASEPRI_MAX、BASEPRI 恢复包装 | 各 68 |
| SVC 开始 / 结束观察 | 32 / 44 |
| ready_start / ready_commit | 32 / 32 |
| selected / valid_svc | 56 / 56 |
| tick_at | 60 |
| 时钟 configure，包括真实初始化被调链 | 168 |

共 22 个实际入口取得非空上界。分析器对两个 BASEPRI 包装的保守未知保持在原始图中；新派生证据逐条验证固定 32 B 手工帧、分支不重复分配、不离开函数、所有直接调用及仅允许的 BASEPRI 写入，再补全其调用链。未修改通用指令模型，也没有把未知当零。

时钟 configure 的单一表跳转缺口由当前 `Result<(), clock::Error>` 的 DWARF、成功 niche=4、四个错误值 0..3、返回值到索引的实际指令及完整 CFG 核对关闭，包含全部五个合法值，不只选择成功分支。12 项汇编边界与 6 项初始化/类型元数据静态反例均拒绝；不是 CPU 竞争测试。初始部分结果及原始图保留。

## 尚未完成

这些数字不包含完整插桩镜像的核心调用者驻留、任务 PSP、启动/异常嵌套合成及接受余量。不能将 68 B 简单叠加旧总数后签收，也不把逻辑时钟 QEMU 水位当真实计数器的 native 上界。

下一步在同一候选上完成该合成，再接入冻结指标 bank 的正式读出与既有负载流程。原时基回绕/复位、误差折算、F411 微秒门槛及外部参考缺席的精度限制保持；不会因时基读出接通而提前签 N22 或更改验收条件。

## 证据

- 批次：[runs/mpu-reference-timing-readout/20261029-v1](../../runs/mpu-reference-timing-readout/20261029-v1)；执行前 `plan.json`、命令、原始日志、源码快照均保留。
- `summary.json` 核对 883 个输入/产物；`observer-raw.json`、`observer-bounds-v1.json`、`observer-bounds-v2.json` 区分原始未知与后续有依据的关闭。
- `stack-input.json`、`observer-roots.json`、`observer-labels.json`、`normal` 配置的[既有加载等同性记录](MPU_PROGRESS_2026-10-29_REFERENCE_TIMING.md)用于保持镜像与作用域清晰。

本批未烧录；板上最后已知仍是上一轮普通 release。完整资源、时延/隔离/FP/故障矩阵、watchdog 和一小时验收不因此关闭，Goal 保持未完成。
