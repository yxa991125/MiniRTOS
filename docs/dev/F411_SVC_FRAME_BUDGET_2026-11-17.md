# SVC 查询边界与调用链成本

## 本轮实现

在上一候选的单次任务表查询基础上，将 `current_frame_privilege` 设为独立调用边界
`#[inline(never)]`。本轮生产代码净修改只有这一条属性；`protection.rs` 已恢复为上一批
通过回归的内容。栈范围、权限、FP、填充、指令及服务检查不变。

先比较了两种取消 `Option::expect` 的写法。两者均未降低 Release 的 176 B 局部帧，
其中一种让 Debug 再增加 16 B，因此都未采用。源码、五份构建及比较结果保留。

## 当前编译结果

| 函数局部驻留 | 上一候选 | 独立调用候选 |
|---|---:|---:|
| Release 计时 dispatch | 176 B | 168 B |
| Release 普通 syscall | 144 B | 168 B |
| Debug 计时 dispatch 闭包 | 376 B | 376 B |
| Debug 普通 dispatch 闭包 | 352 B | 352 B |

局部帧不能代表完整成本。对当前四个 ELF 重新生成栈图，并核对类型分派、实际跳转表、
寄存器/私有槽位来源、调用驻留和不返回路径，得到：

| 完整 C 调用链 | 普通 | 计时 | C 链差值 |
|---|---:|---:|---:|
| Debug `__cortexos_syscall` | 4484 B | 4500 B | 16 B |
| Release `__cortexos_syscall` | 1020 B | 1060 B | 40 B |

查询辅助函数自身的完整链为 Debug 332 B、Release 24 B。上述四根均无未解决图缺口。
新编译结果中的 Operation、Request、Completion 来源及 BASEPRI 包装检查另通过
7 项正向和 43 项有实际语义变化的字节变异控制。

这里没有把普通 Release 增长的 24 B 隐去，也没有把 C 链差值当作完整测量栈增量。
下一步须将这些结果与当前异常汇编、IRQ/NMI/故障嵌套及其余生命周期阶段合成，
继续执行原 64 B 附加链、8192 B MSP、4096 B 静态存储限制。
当前还不是完整静态预算签收，不用于正式 HIL 准入。

## 回归

- 当前源码的 MPU QEMU 完整矩阵：Debug/Release 各 43 类、175 次运行通过。
- 定向查询/授权和 SVC/LSE/嵌套观察：两 profile 分别执行，均通过。
- 调度双 profile：13 项确定性、运行压力及原可信同步/唤醒回归通过。
- 五板 Release APP 与 F411 Bench 六项构建通过；原 F103 Debug 和实机 smoke 两项跳过。
- 普通/计时 F411 双 profile 构建通过。宿主 756 项和分析器 80 项按全部相同消费输入复核复用，未重跑。

旧模板对当前 trace getter、Release 槽位及 RPC 变体的拒绝和分析器对齐错误均保留。
修订只针对实际新 ELF 的匹配与证明，没有改生产协议、资源阈值或旧结果。

## 候选与证据

普通 Release 为 `43BA35DEE6C6FFFE0B84FE9F4CD1FB884373D89A6B37A2835BA0F80D0758B2E6`；
计时 Release 为 `6AAA45F0DB7A32132D54EBEA360B7A794FF34062A606758CCE473E548E2ACF77`。
两者仍为离线候选，本轮没有板卡访问、烧录或复位。

完整记录位于 `runs/mpu-svc-frame-budget/20261117-v1/`，包括试验源码、ELF/map 引用、
配置、原始输出、栈图、控制样本及关闭清单。上一批封存仍为
`runs/mpu-svc-frame-lookup/20261117-v1/closeout.json`，未覆盖。

完整 SVC 区间外成本、可信频率下界及原性能门槛仍待完成；本轮没有新增 N 项关闭，
也没有转签旧候选的实机长稳、watchdog 或资源结果。冻结 Goal 和根目录正式文档未修改。
