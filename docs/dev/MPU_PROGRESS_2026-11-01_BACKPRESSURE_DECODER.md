# 普通 APP 背压现场解码准备

日期：2026-11-01。本轮推进冻结手册 2.10 的普通 F411 背压状态与栈资源关联，不调整目标、容量、调度、截止或性能门槛。交付的是两个现有普通候选的离线触发点、类型布局和现场一致性解码器，不是实机背压验收。

## 已交付

- `reference_backpressure.py` 核对实际 UART `begin` 中等待记录复制、调用 `block_current` 及返回指令。Release 触发 PC 为 `0x0800C104`，Debug 为 `0x08022DB0`；不是任意时刻读到非空记录就认定发生了背压。
- `reference_backpressure_event.py` 从 ARM DWARF 提取等待、UART、TCB、权限及 ring 字段，核对保存帧与请求的完整范围。快照范围固定为 12912 B，包括 TX 栈与 guard、异常栈及必要元数据，不跟随现场提供的地址读取设备。
- 等待票据、UART TxReady 动作、Blocked 状态、有效有限截止、版本化 SVC 帧、请求及 ring 剩余空间必须相符。实际临界区的 BASEPRI 为 `0x10`，不能用延后 IRQ 的优先级 `0x20` 代替。
- 在选定 PC，PendSV 尚待处理，TCB SP 仍是上次切换保存值。解码使用实际 PSP 与经过范围检查的交付帧，不要求旧 TCB SP 等于本次 PSP。
- 两个 `Option<Pending>` 的空值编码分别为 2、4，并与内层截止/动作字段共用存储；TCB Option 的空值编码为 2。解码不按通用 0/1 标签猜测，也不将 None 的残留载荷当有效记录。

## 验证及来源

最终执行：[20261101-051451-74ea24](../../runs/reference-backpressure-tests/20261101-051451-74ea24/result.json)，15 组通过。包含双候选原生布局、8 处内存 ELF 指令修改拒绝，以及登记在结果中的 130 个寄存器/记录/保存帧损坏拒绝；另覆盖快照不完整或不一致、ring 恰好可容纳与不足、tick 回绕、栈尾对齐补字范围。测试内存是明确合成的，不是板卡采样，也不加入 Rust 宿主套件 623 次执行的计数。

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -B scripts/test/run_reference_backpressure_tests.py `
  --build-meta runs/build/20261031_213859_10fdc5_f411-nucleo_release_protected-reference/build_meta.json `
  --build-meta runs/build/20261031_213852_bd8d6f_f411-nucleo_debug_protected-reference/build_meta.json
```

原始输出、实际 ELF 布局和本轮工具原字节保存在同一结果目录。测试前核对两候选完整编译来源及 ELF 哈希；本轮没有重建普通固件。

| 对象 | SHA256 |
| --- | --- |
| 普通 Release ELF | `F1AB9BACFC02716D7F25278DB64E5B4A1C49D91B5075DFA017F924898AB9CA83` |
| 普通 Debug ELF | `CBEACBC1E6C980FAF5F6D6A500CA3BB375B575C223E8F53F52CBFF09DEF58666` |
| 最终 result.json | `038122C43FC796B5735E680AEDCE8BEEE767908482CA0A44700494B4EF5363FE` |
| event-plans.json | `DDF28E7124A63ECBF570C9D9E86B6E6412768DD9A1AF172D0B7CBCF1051ECDA8` |

前期三个预检失败目录 `050052-fc95d9`、`050214-9a7d83`、`050234-9c2b59` 保留在 `runs/reference-backpressure-tests/`：分别涉及优化后 CURRENT_PID 符号后缀、DWARF variant 内的判别字段、多个 Debug begin 闭包的选择。它们是工具准备失败，没有操作板卡。中间 7 组及 14 组成功结果也保留，不与最终 15 组相加。

## 未交付及下一步

离线解码只能说明输入字段符合该事件，不能证明输入来自已停止的 CPU、同一次硬件事件或当前板卡。因此结果始终保留 `hardware_verified=false`、`halt_ownership_verified=false`；尚无正式硬件入口，不能凭两次相似的运行中读取推断快照一致性。

下一步在现有 `run_mpu_hil.ps1` 内接入有界硬件断点采集：核对候选/唯一端点及完整 Flash，拥有原 60 秒参考压力进程，在已验证触发点读取固定范围，并在所有退出路径撤销断点、恢复 debug freeze 和 CPU。保留原 3000 ms 突发回复截止及零重试；停核影响导致负载失败时如实保留失败，不延长截止。此样本仅作为停核资源观察，不用于无干扰运行或微秒性能验收。

本轮生产 Rust、正式 HIL、冻结 Goal/架构均未改；没有设备操作，也未重跑完整 H/Q/兼容/性能。F411 普通背压关联、支持异常动态资源、整体余量接受、Idle 原性能 FAIL 和最终 N/K 签收继续开放，不新增 N 关闭，不上调进度百分比。README 的产品默认行为和入口未改变，无需修改。
