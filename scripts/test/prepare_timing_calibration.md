# 计时时基离线准备与只读采集核心

## 入口

在仓库根目录使用已有 stack-audit Python 环境：

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe scripts/test/prepare_timing_calibration.py --build-meta <正式测量构建目录>/build_meta.json
& runs/tooling/stack-audit-py312/Scripts/python.exe scripts/test/run_timing_calibration_tests.py --build-meta <正式测量构建目录>/build_meta.json
```

不带 `--build-meta` 的测试只运行协议、区间运算和模拟采集；带参数再检查实际 ELF 及其变异。两个入口均不打开串口、探针或 socket，不烧录、不启动 OpenOCD、不复位。

准备结果进入唯一的 `runs/timing-calibration-preparation/` 子目录；测试进入 `runs/timing-calibration-tests/`。正向准备和测试保存实际输入快照/hash，另存计划、结果及测试日志，不覆盖旧结果。准备计划不是硬件授权、运行中镜像证明或性能通过。

## 计划约束

- 只接受正式 `f411-nucleo/protected-app-timing` 的 passed、可运行、可烧录构建回执，以及其自身归档 ELF；没有可变 `target/` 回退。
- 核对实际消费源和 ELF 哈希、数值 role8/variant0/flags7 的只读 Flash 身份、无测试计数器符号。身份与哈希是来源检查，不是密码学认证。
- 三个计时对象从实际符号、所属可写非执行内核段及 DWARF 变量地址/字段偏移绑定。BootRecord 64 B、epoch 12 B、source 4 B，彼此不重叠；不按旧地址或 Rust 字段声明顺序猜布局。
- 每轮保留固定17个逻辑span、42词，只将地址立即相邻的span合并为底层请求；当前两实际ELF为16次read_memory（CCER与CNT/PSC/ARR合并）。有序词列表必须逐项不变，不跨空隙或缓存字段。输入对象地址必须是数值且位于内核 RAM；命令不接收用户 Tcl 文本。

## 有界采集

`scripts/lib/timing_calibration.py` 提供full-v1采集核心和调用者持有的loopback Tcl适配器。设备编排接入[正式TimingCalibration模式](run_mpu_hil.md#explicit-timing-observation)。报告146/147的v1两次QPC采集分别在index14/0超过50 ms拒绝，原结果不改写；报告148的显式endpoint-v2已有一次粗频率观测，但不是v1或完整校准通过。不得手工连接设备绕过当次安全和来源核对。

帧边界依据[OpenOCD Tcl RPC 文档](https://openocd.org/doc/html/Tcl-Scripting-API.html#Tcl-RPC-server)的双向 `0x1a` 终止协议；读请求依据[官方 read_memory 文档](https://openocd.org/doc/html/General-Commands.html#Memory-access-commands)。这是接口依据，不代表已验证本机探针的运行中访问行为。

固定 17 轮，目标间隔 500 ms，总接受区间不超过 15 s、有效跨度至少 7 s，每轮完整请求的 PC 单调时钟区间宽度不超过 50 ms。传输总等待上限 1 s，回复最多 16384 B；EOF、超时、异常、非法回复或配置变化后不重试。每轮原始词和请求前/完成后时间先交给日志 sink，再判定；sink 错误也不继续采集。

默认使用perf_counter_ns，设备动作前检查单调、不可调和分辨率<=1 us；主机实现及分辨率写日志，本机Python3.12/QPC为100 ns。原始raw_before_ns/raw_after_ns分别向外减/加一个分辨率单位后才作为下文a/b，50 ms与总跨度规则也作用于扩展区间。旧monotonic_ns/GetTickCount64样本遗漏15.625 ms量化，原程序退出0不再作为接受依据；纳秒单位不等于纳秒精度。依据[Python时间API](https://docs.python.org/3.12/library/time.html)，分辨率与PC准确度仍须区分。

检查启动成功、运行 epoch 活动、计数源、实际 RCC/TIM2/DWT、运行和 Sleep 门控、MPU 区数、timer/watchdog 调试冻结以及 halt 状态。epoch 字段是顺序读到的原始值，不冒充原子快照；不读取未冻结统计库。

## 区间判定

第一轮读取发生于 `[a0,b0]`，末轮发生于 `[a1,b1]`。计数差为 `d`，使用精确有理数：

```text
频率下界 = max(0, d - 1) * 10^9 / (b1 - a0)
频率上界 = (d + 1) * 10^9 / (a1 - b0)
```

保留量化和完整读回不确定区间，不采用 PC 中点或减去通信开销。整个区间必须落在固定的 980000..1020000 Hz 内，相邻轮次也必须与该范围相容；宽区间即使中点正确，也不得通过。

这里的 2% 是预先固定的**相对 PC 时基粗核查门槛**，不是芯片振荡器指标、计量认证或放宽性能要求。PC 单调时钟自身的准确性尚需说明；后续物理时间换算必须计入时基误差，不能只因为粗核查通过就直接把一个 CNT 单位当作精确 1 us。

## 不作出的声明

成功状态只为 `bounded-counter-rate-observed`。睡眠状态观察不等于证明一次计数跨越了 WFI，DWT 不按整段墙钟除以 84 推算微秒；正常模回绕算术不等于完成硬件回绕拒绝测试。读 DHCSR 可能改变其粘滞观察位，不依赖这些位证明无复位。

完整物理校准、WFI/停止/配置变化硬件用例、实际复位边界、SVC/关中断/调度性能、资源余量和最终 MPU 交付均保持未验收。实际采集前仍须完成当次 F411/唯一探针与串口/运动设备断开确认、正式烧录及区间外 Flash 比对、复位后新 epoch，以及 OpenOCD 非停核配置审查。

## 编排离线测试

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe scripts/test/run_timing_hil_tests.py --build-meta <测量构建目录>/build_meta.json --openocd <已审查openocd.exe> --openocd-scripts <其scripts目录> --probe-rs <probe-rs.exe> --powershell <powershell.exe>
```

该测试读取真实ELF、源码和工具文件，实际执行六个设备访问前拒绝的PowerShell分支；其余设备步骤、进程、socket及计数观察均模拟，不枚举或操作板卡。产物在runs/timing-hil-tests/，包含源码/ELF快照、工具/config哈希和日志。通过不代表真实连接或物理校准；当前核心/编排各66/38项，跨profile重复不计不同CPU用例。

## 独立端点协议

timing_endpoints.py提供显式endpoint-v2。正式入口使用TimingCalibration加TimingProtocol endpoint-v2，默认仍full-v1，不能与TimingReadDiagnostic混用。每个单CNT请求前后各执行一次原完整42词审查；CNT/审查/整轮上限分别10/100/250 ms，频率仅使用CNT完整请求的外扩QPC括号，两审查另验字段、顺序与计数夹取。17轮/7-15秒/2%及不重试保持。

这是新版本的测量合同，不将原50 ms判据改判通过。独立prepare入口仍输出通用布局及v1预算，v2正式执行计划由HIL保存单独的audit_command/counter_command和明确预算，不直接套用旧max_read_ns。推导、反例、一次实机及剩余WFI/硬件拒绝/误差边界见目标测量24/报告148；新结果也不是性能、资源或完整MPU验收。
