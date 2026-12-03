# 当前候选背压资源实机观察

日期：2026-11-01。对应既定资源/背压缺项，本批没有改动生产 Rust、固件、容量、告警线、时间片或性能契约；两份冻结目标文档保持不变。

## 本批接线与离线检查

实际 ELF 的 UART pending-copy、block_current 调用和返回指令已重新检查。新 Release `9214A18D...` 的调用/返回为 `0x0800C118/0x0800C11C`，Debug `41B5901C...` 为 `0x08022DB8/0x08022DBC`；不能沿用旧 F1/CBE 地址。原生布局继续按实际符号/DWARF 解析，读取固定范围，不跟随任务指针扩展采集。

既有正式背压入口接收已封存的普通基本现场预算，与旧配对计时预算分开。Tcl 生成前要求镜像哈希、profile 与返回 PC 的精确绑定，不仅检查地址列表。历史镜像仍可离线解析，但不能冒充当前来源或复位周期。

- 实际双 ELF 解码测试 17 组通过，包括 8 处指令修改、132 个登记现场损坏拒绝、错误调用地址及旧镜像布局控制。
- 真实 Tcl 事务/编排测试 21 组通过，包括部分失败清理、既有调试状态拒绝、交叉 profile 拒绝、错误镜像/地址绑定、原负载/截止及实际 CLI 拒绝。
- 历史负载重放使用其原计划；另检查它不能作为新候选负载。历史输入覆盖按清单并集精确核对，不再以文件数量代替覆盖。

## F411 结果

正式 `run_mpu_hil.ps1 -ReferenceBackpressureObservation` 核对唯一 ST-Link/COM6 父关系、当前来源及 123492 B Flash load。继续使用板上普通 Release 与此前同镜像一小时周期，没有烧录、复位、重涂或重复一小时负载。

| 项目 | 实际结果 |
| --- | --- |
| 阻塞现场 | TX pid 3，TxReady 票据 665191，请求 211 B，环占用 1018 B |
| 截止 | 剩余 20 tick；原 3000 ms 回复截止及零重试保持 |
| 上下文 | 两份固定范围快照一致；保存 SVC、请求、等待/TCB/ring 与寄存器现场匹配 |
| TX / MSP 水位 | 184 / 3096 B；对应条件界 212 / 4264 B |
| 暂停时 MSP 占用 | 288 B；不是最坏峰值 |
| 原负载 | 61762 ms，129 突发 / 516 条完整 STAT；健康/采样各 13 |
| 错误与恢复 | 零错误、重试、丢行或告警；断点撤销、原 FPB enable/freeze 恢复、CPU 继续运行 |
| 收尾 | 无复位暖运行五命令通过，保留普通 Release `9214A18D...` |

原始串口、突发、帧和暂停快照另行重放，与回执和保存字节核对。OpenOCD 观察服务由既有后端在样本结束后主动终止，原始退出码为 1，回执明确 `owned_process_stopped/termination_outside_samples=true`；不把它改写为自然退出 0。正式 HIL、负载及暖运行完成，观察器已退出。

## 剩余边界

本批只补齐当前 Release 的一个实际背压现场，不证明所有队列恰满、所有负载/异常峰值或非干扰性能。当前 Debug 的原生背压与动态 MSP 仍缺，旧 Debug 负载在后来 Release 烧录之前，不能用于新的实机复位周期。

整体资源余量接受、冻结 `100 us / 100 us / 20 ms` 性能和最终 N/K 签收仍开放，未新增 N 整项关闭。生产消费源码的 365 个 pin 保持，未重跑 Rust 宿主、完整 QEMU、多板构建或故障矩阵。此前普通 MSP 证据继续保留，不拼接成完整资源 PASS。

## 证据入口

- [本批计划、机器码与封存索引](../../runs/mpu-current-backpressure/20261101-v1/)
- [正式实机结果](../../runs/mpu-reference-backpressure-hil/20261101-083232-3b5c8c/result.json)与[关联现场](../../runs/mpu-reference-backpressure-hil/20261101-083232-3b5c8c/backpressure-observation.json)
- [原始 Tcl 回复](../../runs/mpu-reference-backpressure-hil/20261101-083232-3b5c8c/capture-response.bin)、[负载](../../runs/mpu-reference-backpressure-hil/20261101-083232-3b5c8c/load/ordinary/summary.json)及[暖运行](../../runs/smoke/20261101_083423_066018_f411-nucleo/summary.json)
- [解码测试](../../runs/reference-backpressure-tests/20261101-083043-4420c0/result.json)与[事务/编排测试](../../runs/reference-backpressure-hil-tests/20261101-083129-f39018/result.json)
- [此前当前候选普通 MSP 观察](MPU_PROGRESS_2026-11-01_CURRENT_MSP.md)
