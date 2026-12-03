# F411 嵌套计时调用精简

## 改动范围

在配对计时正常负载采集之后，检查计时包装器自身的开销。
`src/arch/cortex_m/timing_mask_reference.S` 的四个屏蔽包装器增加一条条件分支：
已经处于屏蔽状态的嵌套进入路径，不再调用必然返回零的
`__cortexos_timing_mask_before(original=1)`，直接执行原来的屏蔽写入和
`__cortexos_timing_mask_begin`。

保留 `begin` 的嵌套状态检查，不跳过未跟踪屏蔽、发布未完成等错误检查。
首次进入、最终退出、原始时钟读点、统计发布、任务权限和 100 us 门槛均保留。
该汇编仅用于参考计时配置；普通 APP 未启用它。

## 已取得的结果

| 检查 | 结果 |
|---|---|
| F411 Debug / Release 计时配置构建 | 两者通过 |
| 四包装器的原生指令比较 | 两个 profile，共 8 项通过 |
| 修改分支、参数、屏蔽写入、栈分配及保留检查的反向测试 | 56 项全部拒绝 |
| 真实 MPU QEMU，Debug / Release | 各 normal、pending 两个选择器通过 |
| 包装器驻留栈 | 保持 32 B |
| ELF 静态 RAM 区域地址及大小 | Debug / Release 均与各自前候选一致 |
| `.text` 增量 | 各 8 B，四包装器各增加 2 B |
| 普通 Release 重新构建 | ELF 仍为 `9F488E17A04E5B4B085E354CDAEFDEABF91C6AD5A7E8705B1292B076DB56AA68` |

原生比较覆盖完整包装器控制流：去掉新增分支后，原来的本地跳转、外部调用、
参数、屏蔽指令、屏障和出入栈指令一致；同时检查被省略回调的实际机器码，
确认该路径不读取时钟或统计状态，返回零。

每次嵌套进入比原路径少执行 8 条指令。这里描述的是执行指令数量，
不是已测得的周期或微秒收益。QEMU 用于检查行为，不提供 F411 周期结论。
四个 QEMU 运行均保留配对记录、冻结不可变性、状态守恒和既有 PendSV 请求检查。

## 与性能验收的关系

前候选 `4925AFF6...` 的正常负载实机配对最大值为 8516 cycles，
关中断最大值为 88 个 TIM2 计数单位，原始采集与普通 APP 恢复已经封存。
这些值不转签本次精简后的新计时候选。

本批没有烧录或复位板卡。新计时候选的完整资源准入、正式采集器精确绑定和
对应实机负载测量尚待完成；局部包装器栈证明不替代完整 MSP/PSP 预算。
完整 SVC 的异常进入、首读点前缀、最后记录与退出、异常返回成本，
以及适用负载窗口的可信频率下界仍需收敛。

Arm Cortex-M4 手册给出的零等待状态异常周期不能直接作为本板 Flash、总线及
中断条件下的完整时间上界，因此本批没有据此补一个固定周期常数。
整体关闭率保持 18/24，即 75%。

## 证据入口

- 原生比较及本批封存：`runs/mpu-mask-nested-fastpath/20261117-v1/`。
- Debug 计时构建：`runs/build/20261117_162151_4c68dd_f411-nucleo_debug_protected-reference-timing/`。
- Release 计时构建：`runs/build/20261117_162206_e0600a_f411-nucleo_release_protected-reference-timing/`。
- Debug QEMU：`runs/qemu-mpu/20261117-161615-b95093/`。
- Release QEMU：`runs/qemu-mpu/20261117-162326-a7d04b/`。
- 普通 Release 当前来源回执：`runs/build/20261117_162930_f88add_f411-nucleo_release_protected-reference/`。
- 前候选实机结果：[配对计时普通负载采集](F411_SVC_DEFERRED_LOAD_2026-11-17.md)。

两份冻结 Goal、根目录正式日志及历史样本均未改动。此次技术记录单独保存。
