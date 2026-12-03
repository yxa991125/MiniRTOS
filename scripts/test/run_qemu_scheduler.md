# QEMU 调度器验证入口

`run_qemu_scheduler.ps1` 构建并执行独立的内核测试固件。该固件运行于 QEMU `netduinoplus2`，直接包含仓库中的调度器、Tcb、时间模块、异常入口及切换汇编，只将日志替换为 semihosting。

这不是新增产品板卡 profile，不运行默认 APP、HAL/BSP 初始化或 CNC，不经过串口 fixture，不进行任何实体硬件操作。现有多板构建、烧录和回归入口保持不变。

## 环境

- Windows PowerShell，Rust `thumbv7em-none-eabihf` target，以及 `arm-none-eabi-gcc`。
- 原生 `qemu-system-arm`，或者已安装 QEMU 的 WSL 发行版。
- 所选 QEMU 必须包含 `netduinoplus2` 模型并支持 semihosting。
- 首次构建需要取得 Cargo 锁文件指定的依赖。测试使用的 `cortex-m`、`cortex-m-rt` 和 `cc` 版本与当前产品锁文件对应版本一致。

## 执行

从仓库根目录运行，WSL 示例：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_scheduler.ps1 -WslDistribution Ubuntu-24.04
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_scheduler.ps1 -WslDistribution Ubuntu-24.04 -Mode contract
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_scheduler.ps1 -WslDistribution Ubuntu-24.04 -Release
```

原生 QEMU 示例：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_scheduler.ps1 -Qemu 'D:/Tools/qemu/qemu-system-arm.exe'
```

`-Qemu` 默认为 `qemu-system-arm`。使用 WSL 时，它表示发行版内的命令名或可执行文件路径。`-TimeoutSeconds` 默认 30 秒，仅限制固件执行，不代表虚拟 tick 的物理时长；构建另有限时。

## 模式与退出码

| 模式 | 判断内容 | 退出码 |
|---|---|---|
| `characterize` | 当前实现是否符合已经推演的行为 | 完整通过为 0；可同时报告 `CONTRACT_GAP` |
| `contract` | 到期任务不应仅因同级或低优先级就绪而提前触发轮转 | 符合为 0；完成执行但仍有契约差异为 1 |
| 任一模式的运行错误 | 构建失败、panic、缺少完成摘要或运行超时 | 2 |

`contract` 模式的退出码 1 不能写成测试通过，也不能将其与 QEMU 启动失败混淆。2026-10-21 原始样本存在四个契约差异；2026-10-22 修补后，行为刻画基线同步为新的到期调度规则，原始失败样本保留，不重写历史结果。

当前矩阵为 13 个确定性场景和 1 个真实闭环。除原始场景外，增加低优先级阻塞超时、保留已有 PendSV 请求及当前任务不可运行的检查；同级到期场景还继续推进 tick，确认只在当前时间片耗尽后轮转。默认模式和契约模式都检查修补后的规则，不再将原始无条件调度作为正确基线。

此外，两种模式均执行 12 个可信同步兼容场景，直接包含生产 `Semaphore`、`BlockingMutex`、`IrqMutex` 和 `Event`，不复制同步算法。覆盖计数/容量、阻塞授予、超时清理、手动复位事件的 set/clear、互斥锁所有权/重入拒绝及优先级继承和撤销。三个有限等待场景明确验证：到期后、线程恢复前到达的令牌/事件/锁移交仍可成功，这是旧可信接口的兼容语义，不是受保护等待的严格截止契约。

两种模式还执行六个主动唤醒场景，直接调用生产 `unblock()`：高优先级、同级且有同级候选、低优先级、低优先级且有同级候选，以及同级/低优先级唤醒前已挂 PendSV。检查原剩余时间片、下一任务、请求数、超时记录清理及重复唤醒不重复入队。仅高优先级就绪产生新的抢占请求，已有 PendSV 不被清除；不改变旧可信等待的迟到授予语义。

## 验证层次

第一层在屏蔽中断的情况下构造受控任务状态，调用生产 `tick_at()`，读取真实 PendSV pending 位，再按需直接调用生产 `context_switch()` 检查下一任务。这层不实际执行 fixture 的任务入口，不能单独证明异常切换。

第二层创建真实高低优先级任务，经生产 SVC 启动，启用模拟 SysTick，让高优先级任务两次睡眠并恢复，检查低优先级任务取得执行机会及上下文切换计数。真实闭环不替代第一层对所有优先级组合的状态断言。

第三层继续使用这两个真实线程，停用硬件 SysTick，由低优先级可信驱动调用生产 `on_tick/tick_at` 精确推进一个 tick，再调用实际同步接口。PendSV 和线程栈恢复仍由 CPU 执行；到期和授权之间用真实临界区禁止线程提前恢复。被提升到同级的锁持有者显式请求让出 CPU，不据此新增同级抢占规则。低优先级驱动保持轮询，不依赖停用后的 SysTick 离开 WFI。这些样本不测物理时间、不覆盖任意多锁嵌套/所有交错，也不作为受保护服务或 F411 验收。

fixture 通过包含源码后的私有测试子模块访问内部状态，不为产品调度器增加公开测试接口，也不复制另一套调度算法。每轮 fixture 重置任务表后才复用其专用栈。

实时闭环使用较长的模拟 tick 间隔，避免 debug 测试代码本身跨越多个短 tick；不把其 tick 等同于产品的 1 ms，不测量芯片切换周期或真实响应时间。

## 产物

每次执行在 `runs/qemu-scheduler/<时间>-<模式>-<标识>/` 保存：

- 构建产物及 stdout/stderr 日志。
- QEMU 版本、Rust 版本和固件执行日志。
- `result.json`：模式、profile、基准提交、源码与固件 SHA256、实际命令、退出码和结果状态。

每个可信同步场景必须恰好出现一个匹配 PASS，且 `SUMMARY trusted-sync cases=12 completed=12` 完整；缺项、重复、panic 或超时均失败。源码清单包含三个生产同步模块和 `trusted_sync.rs`，`trusted_sync_cases` 单独保存用例名，不将其计入原 13 个确定性调度场景。

每个主动唤醒场景也必须恰好出现一个 `PASS trusted-wakeup <名称>`，用例名单独保存在 `trusted_wakeup_cases`，不计入原 13 个场景。该新增强制检查缺失或出现 `CONTRACT_FAIL` 时，当前入口按错误退出 2；原始输出中的契约差异仍保留，不将其误记成 QEMU 未启动。

`runs/` 不纳入版本控制。长期结论应同时保留测试矩阵和对应样本路径；单个 PASS 不外推为完整板级支持、实机验证、FPU 上下文正确性或所有交错正确。

详细矩阵和本轮结果见 [调度器 QEMU 验证报告](../../docs/dev/QEMU_SCHEDULER_VALIDATION.md)。
