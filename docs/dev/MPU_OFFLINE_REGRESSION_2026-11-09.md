# 当前源码的完整 MPU QEMU 与兼容构建复核

## 范围与执行原因

本批只执行离线回归，不修改生产代码、冻结 Goal、计时端点、阈值或旧结果，不枚举设备或操作 F411。

先核对旧样本的实际输入，而不是按日期决定重跑：

- 2026-11-02 的完整 MPU QEMU 双 profile 各记录 208 个输入，当前各有 8 个不同：共享 mixed/FP 测试源码与构建入口，以及 `timing_state.rs`、`timing_window.rs`、`timing_runtime/engine.rs`、`protection.rs`、`channel.rs`。涉及公共实现，不能直接转签旧全量结果。
- 原调度双 profile 各 25 个输入与当前相同，原结果通过，因此本批复核复用，不重新执行。
- 最近完整宿主记录的 193 个输入与当前相同，退出码为 0；原始日志有 76 条成功汇总、655 次 Rust 测试执行。本批不重跑或把它们计作新执行；该样本未运行分析器套件，不能借此宣称新增分析器通过。
- 最近六格多板构建均有 6 个输入不同，包括构建入口、固件身份实现与计时模块，因此通过原正式入口重新构建。

## 新执行结果

| 范围 | 新结果 | 原始目录 |
|---|---|---|
| 完整 MPU QEMU Debug | 42 组、173 次 CPU，全通过 | `runs/qemu-mpu/20261109-195045-3f563b/` |
| 完整 MPU QEMU Release | 42 组、173 次 CPU，全通过 | `runs/qemu-mpu/20261109-200320-bff317/` |
| 五板 Release APP 与 F411 Release Bench | 6 PASS、2 明确 SKIP | `runs/regression/20261109_201941/` |

QEMU 使用原 `netduinoplus2` 实际 MPU 模型、`Ubuntu-24.04`、指令时钟及每次 60 秒上限；未缩减原 42 组、Fault Matrix 编号或断言。每 profile 的 208 项当前来源及其正式输入快照核对一致；每次 CPU 记录的固件哈希都能关联到保留的 ELF，各 profile 有 43 个不同 ELF。两次合计 346 次新 CPU 执行，不是 F411 执行次数。

工具记录仍为 QEMU 8.2.2、Rust 1.92.0。指令时钟是功能模型，`hardware_performance_accepted=false`；不换算成目标周期或物理微秒。

多板矩阵沿用 `-BuildMatrixSource BoardSpec -IncludeBench -SkipSmoke -FlashOnSmoke false`：F411、F407、F303、F103C8、F103RCT6 的可信 Release APP，以及 F411 可信 Release Bench。每个新构建均核对当前来源、构建成功状态及实际 ELF/map 哈希。两个 SKIP 分别为原默认未启用的 F103 Debug 和硬件 smoke，不计通过；Bench 不声明隔离。

## 证据完整性

没有覆盖旧目录或把旧失败改为成功。旧样本与当前来源的差异写入独立适用性清单；新命令、完整标准输出/错误、退出码、输入快照、配置、ELF/map 和结果保留在新目录。父级进程有界执行，退出后进程树状态明确；没有自动重试。

两份冻结参考文件 SHA-256 保持：

- TODO：`AAC6FDF5AB667808B582E00A122D1A7C8C75138DE1B732078CDDF7A6A0AA8885`
- 架构：`24F5FF02A0FCB9CA506AF9C344BC78F34AA05F304B32C2A1D4802B0BE62227AC`

## 尚未完成

本批补齐的是当前公共输入下的完整默认 MPU QEMU 和原六格可信编译，不宣称完成全部参数化压力选项、所有生产授权、保护配置构建身份、资源/性能或 N18/N23。10000 次压力条件不能仅凭 10000 tick 或本批 CPU 次数推定满足，仍须按对应入口和输入证据核对。

旧调度与宿主样本的复用只代表其原范围及记录输入，不把宿主模型当 MPU 隔离，也不把未运行套件记为通过。默认 QEMU 中不支持而要求 F411 的行为继续保持实机待验收。

上一批[原生 Idle HIL 接入](MPU_NATIVE_IDLE_HIL_2026-11-09.md)因未发现探针/串口在设备前停止；该失败保持，本批不重新确认板上运行状态。两份混合 FP/Idle 新固件、watchdog、物理 UART、性能及相应长稳/资源剩余要求仍按冻结清单推进。普通 APP、八格实验和一小时样本不因本批回归而盲目重做。

未新增 N 关闭，未更新全局发布通过基线，整个 Goal 仍未完成。

## 入口

- [本批目录](../../runs/mpu-offline-regression/20261109-v1/)
- [QEMU/调度/宿主输入适用性](../../runs/mpu-offline-regression/20261109-v1/applicability.json)
- [完整 QEMU 新结果](../../runs/mpu-offline-regression/20261109-v1/regression-result.json)
- [旧多板输入差异](../../runs/mpu-offline-regression/20261109-v1/compatibility-applicability.json)
- [新多板结果](../../runs/mpu-offline-regression/20261109-v1/compatibility-result.json)
- [封存](../../runs/mpu-offline-regression/20261109-v1/closeout.json)
