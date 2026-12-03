# 原生混合 FP/Idle 资源观察接入

## 当前状态

2026-11-09，完成两份[既有新候选](MPU_NATIVE_IDLE_MSP_2026-11-04.md)的正式资源观察计划接入与离线回归；本批不重新编译固件。实机批次在端点核对阶段停止：`probe-rs list` 返回 `No debug probes were found.`，串口清单为 `[]`。

**没有启动烧录、Flash 回读、复位、停核或 CPU 观察。** 两个候选均仍待实机验证。本次没有执行恢复烧录，也不重新认证板上当前镜像；上一次普通 APP 恢复仍属于此前的实际样本。

## 开发变更

仅修改主机侧 `scripts/lib/context_resource_observation.py`，未修改内核、架构汇编、正常 APP、MPU 区域、权限、调度、等待、计时端点、阈值或两份冻结 Goal。

- 保留原十镜像清单入口，新增显式 schema 2 的两候选清单，只接受 Debug/Release 各一个 `fp-context`、受控 Idle 窗口和原 64 轮要求。
- MSP、actor PSP 和 Idle PSP 必须逐一等于同 ELF 的已封存依据，不能因为一个更小的数也装得进栈就接受。
- 当前 Idle 采用完整扩展帧保守界，Debug 376/512 B、Release 220/512 B；实际固定读取范围、每块最多 64 字、两遍停核读取和 debug freeze 恢复协议不变。
- 历史依赖逐项保留哈希。唯一主机读取器版本重绑定指向此前逐字节保存的 `before/scripts/lib/context_resource_observation.py`；不忽略旧哈希，不把新工具内容充当历史执行版本。外部工具单独记录并核对原路径及哈希。
- 新计划的 Idle 水位具有静态比较值，旧计划仍返回 `Idle_static_bound_missing=true`。动态余量、物理微秒、完整资源及 Goal 完成标志保持 false。

正式设备入口仍是 `scripts/test/run_mpu_hil.ps1 -ContextProbe -ContextResourceEvidence ...`。批次只编排两个现有 ELF，沿用原观察、首错停止、进程所有权及普通固件恢复逻辑，没有新增硬件旁路入口。

## 离线结果

| 项目 | Debug | Release |
|---|---:|---:|
| ELF SHA-256 | `006F784C705501707CB0A72C216DC4690DBDAA29697837013E383F2444EB2B27` | `02A80E77BF22A2692F1C5CC4DDBF5F226C89F7E4C404411BFF92DA1369E9116D` |
| 已绑定条件 MSP | 7604 B | 1860 B |
| 已绑定保守 Idle PSP | 376 B | 220 B |
| 固定读取区段 | 8 | 8 |

七个离线测试方法通过，共三十九次拒绝检查：包括旧十份计划的合成传输、扫描/哨兵与异常记录拒绝，旧 Release 实机栈记录的精确重解码，新两份实际计划的合成传输，以及错误 ELF/profile、缩小但仍容得下的预算、缺失/错配证明、历史版本、外部工具和 Idle 超界拒绝。

`script`、`scan` AST 与保留版本相同；`decode` 仅替换 Idle 是否缺静态界的返回表达式，其他 AST 保持一致。合成传输不计 CPU 运行；旧实机重放不计新实机通过，也没有宣称原十镜像在当前变化后的来源树上重新 prepare 通过。

## 设备停止与后续

批次预检已核对离线候选、来源及恢复固件，随后按既有唯一探针/串口规则拒绝无端点状态。两个枚举命令均正常退出，没有未知进程树；没有创建 HIL、烧录、观察或恢复命令。目标探针仍限定原独立 F411 的 `0483:374b:02290191523200213638414B`，原串口为 COM6，不改为任意可见设备。

后续等待该板接回后重新核对端点，使用新运行目录执行两候选；任何首错保留并停止，不自动重试。真正触及设备后，只有所有权清楚时才按既有流程恢复普通保护 APP 并核对新启动及五条命令。

本批没有新增 N 关闭。全局 README/TESTING 通过基线不变；开发变更和本批测试事实在本独立记录中分列，未改写冻结手册或历史结果。

## 证据

- [前置 Idle PSP 依据](MPU_NATIVE_IDLE_PSP_2026-11-04.md)
- [本批目录](../../runs/mpu-native-idle-hil/20261109-v1/)
- [精确候选清单](../../runs/mpu-native-idle-hil/20261109-v1/resource-index.json)
- [两份计划](../../runs/mpu-native-idle-hil/20261109-v1/preparation-result.json)
- [七方法回归](../../runs/mpu-native-idle-hil/20261109-v1/checks-result.json)
- [设备前置停止](../../runs/mpu-native-idle-hil/20261109-v1/physical-result.json)
- [封存](../../runs/mpu-native-idle-hil/20261109-v1/closeout.json)
