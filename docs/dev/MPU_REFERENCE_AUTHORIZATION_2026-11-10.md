# 四任务参考配置的授权拒绝补验

## 本批结果

补充冻结 N04/K03 的当前四任务授权证据。生产代码、普通 B50/43E、计时 6DA 及两份冻结 Goal 均未改变；没有设备枚举、串口、烧录或复位。

| 执行 | 最终结果 |
|---|---|
| 完整宿主 | 686 项通过，其中新增一个授权计划测试体；原栈审计 80 项通过 |
| 授权计划 | 使用真实 Manifest/Policy，在全部 840 种任务 ID 分配下检查预定拒绝类型 |
| 输出检查器 | 86 项正反例通过，拒绝缺失、重复、错序、错误结果、伪造进度及越期回执 |
| 正式 CLI | 8 种错误组合在 Cargo/WSL/CPU 执行前拒绝 |
| 新授权 QEMU | Debug/Release 各正常及已有 pending 启动，共 4 次 CPU；80 次拒绝及 16 次原请求成功 |
| 默认参考 QEMU | 双 profile 各正常/pending，共 4 次 CPU，通过原业务基线，无授权插桩回执 |

完整宿主是实际重新执行，不把既有 660 项和后续独立时基套件的计数混用。首次完整运行遗漏新 Case 文件的来源登记，保留其结果；正式入口补登记后重跑，最终使用 `20261110-200314-4bb864`，不累计两轮数量。

## 具体覆盖

每个真实任务完成原业务基线后，在其 HeartbeatOwn 的实际 SVC 硬件帧中，由可信测试包装器依次替换 R0-R3：

1. RX 请求未授予的 UART 写，其余三角色请求未授予的 UART 读，返回 Denied。
2. 伪造句柄返回 InvalidHandle。
3. 已移出参考配置的 CNC 槽返回 InvalidHandle，不成为现有对象的别名。
4. 将 UART 句柄用于时钟操作，返回 WrongType。
5. 未启用 mpu-probe 的参考配置拒绝 ProbeScalar，返回 UnsupportedOperation。

故意使用地址 1、请求长度 0，确认拒绝发生在载荷读取前。调用者仍取自当前受保护 TCB；域、优先级、登记 PSP、CONTROL/EXC_RETURN 和真实 MPU 银行沿用原入口检查。

每次拒绝比较五队列占用、等待统计/数量、九项 UART 统计、LED/PWM/watchdog 调用统计、调度 trace 和 PendSV；R2/R3、R12/LR/PC/xPSR 保持。unchanged 指这些观测字段，不表示比较全部 RAM。恢复原八字硬件帧后，原 HeartbeatOwn 必须成功，随后各任务至少再出现两个心跳及新的 sleep/block 事件。实际四次均在 500 个逻辑 tick 完成，原上限 2000 未变。

这是实际 SVC 内的可信参数注入，不是额外用户指令或生产业务。只在显式 ReferenceAuthorization 开启，禁止与 timing/preflight/isolation/pressure 混用；默认运行拒绝其回执。

## 首次失败与修正

Debug 首轮已取得 20 个正确拒绝和四个原请求成功，随后恢复断言失败。测试要求所有任务在空闲期增加 sleep；生产 TX 此时使用有限接收等待，只有四记录提交或设备退避时才 sleep。

原源码、ELF、输出与 FAIL 保留。修正测试为真实 TaskSleep/TaskBlock 及至少两个新心跳；未改 TX、等待或调度。仍在原 500–2000 tick 区间判定，后继四次为独立新运行。

汇总审查另保留两处拒绝：误用旧宿主总数、误假设 Release 存在 `.debug_frame`。两代 Release 均无该节，保持 CFI 缺项事实；没有为汇总纠正重跑 CPU。

## 候选及剩余工作

三个生产候选的各 156 项来源和完整 ELF 均匹配。默认 QEMU 双 profile 的全部函数字节、地址及尺寸与原样本相同；身份比较仅消除 LLVM 本地符号后缀，未屏蔽指令差异。Debug `.debug_frame` 相同，Release 两代均无该节。完整 PT_LOAD 不同，不声称整个 ELF 相同；默认控制已新执行。其他用例的生产模块未改，不重复全故障或小时实验。

另确认生产 `protection::dispatch` 已有外层掩码 epoch；不能将 `send_inner` 的四个静态临界区调用点理解为四次运行期解除再屏蔽。本批没有据此做推测性性能改动。

N04 尚需完整条款及 F411 代表性授权拒绝的适用性核对，本批仅补当前 Q 子集。物理时基、完整 SVC 端点成本、K11.5、N22 和最终签收仍开放，旧性能 FAIL 保留。板上最后已验证为 19:16 普通 43E 恢复，本批未实时查询。

## 复现与证据

```powershell
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case reference-app -ReferenceAuthorization -ClockMode instruction -TimeoutSeconds 300
# Release uses the same command with -Release.
```

- [本批结果](../../runs/mpu-reference-authorization/20261110-v1/result.json)、[封存](../../runs/mpu-reference-authorization/20261110-v1/closeout.json)
- [首次 CPU 失败](../../runs/qemu-mpu/20261110-195655-7ecff2/result.json)
- [最终 Debug](../../runs/qemu-mpu/20261110-195922-b82663/result.json)、[Release](../../runs/qemu-mpu/20261110-200001-b73a99/result.json)
- [默认 Debug](../../runs/qemu-mpu/20261110-200105-e31bc9/result.json)、[默认 Release](../../runs/qemu-mpu/20261110-200148-171859/result.json)
