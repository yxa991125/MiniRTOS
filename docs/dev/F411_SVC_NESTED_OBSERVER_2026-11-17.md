# F411 SVC 嵌套计时检查优化

## 依据与实现

上一候选 CTS 负载的配对最大值为 8593 cycles，原始数据保留在
`runs/mpu-mask-fastpath-hil/20261117-v1/`。本批沿实际机器码检查计时成本，
确认合法嵌套进入仍调用完整的 `__cortexos_timing_mask_begin`，
而其成功分支只检查 epoch，不更新统计。

本批只调整参考计时配置，增加一个只读、无栈帧的检查：

1. 当前硬件异常号必须为 SVC（11）。
2. 窗口必须为 CAPTURE，保留原 acquire 屏障。
3. SVC 自己的统计 epoch 必须 active=true、publishing=false。

全部成立时，原 `begin(1)` 只返回 `Ok(false)`，包装器可以省去这次调用。
其余情况全部保留原检查，包括未知上下文、未跟踪的屏蔽和发布未完成等错误。
新路径仍执行真实 PRIMASK/BASEPRI 写入及 DSB/ISB，不省略屏蔽操作。
检查期间 SVC 排除 tick 和其他内核元数据写者；高优先级捕获 IRQ 使用独立原子状态。

外层首次进入与最终退出的时钟读点、统计发布、权限和门槛未变。
没有将计时开销从结果中扣除，也没有改动业务服务。

## 已完成检查

| 项目 | 结果 |
|---|---|
| 完整宿主 | 756 项通过，82 个测试套件 |
| 输出检查器 | 156 项通过，拒绝缺失、重复、伪造进度及物理计时声明 |
| 真实 MPU QEMU | Debug、Release 各 normal / pending 两个选择器通过 |
| 原生指令检查 | 两个 profile 的四包装器、只读谓词及实际 DWARF 布局通过 |
| 原生反向检查 | 132 项全部拒绝 |
| 包装器驻留栈 | 保持 32 B；新增两个叶函数均不分配栈、不使用 FP |
| 计时固件 RAM 区域 | 两个 profile 的地址及大小均与前候选相同 |
| 计时固件 `.text` | 两个 profile 均增加 116 B |
| 普通 Release 重建 | 整个 ELF 仍为 `9F488E17A04E5B4B085E354CDAEFDEABF91C6AD5A7E8705B1292B076DB56AA68` |

宿主新增检查穷举 active/publishing 的四种组合，确认快速谓词只对应原函数
无状态变化的成功分支。QEMU 在真实 SVC 中执行五个窗口阶段与三种合法
epoch 状态，共 15 组；另外执行四个实际包装器，检查掩码、统计状态和所有权不变。
Thread 上下文用空指针验证拒绝发生在字段读取前。
既有快 IRQ、嵌套临界区、PendSV 请求保留及冻结不可变检查继续通过。

原生检查使用实际 ARM 指令和字段偏移：窗口 phase=20、MaskBank=112 B、
active=12、publishing=13。四包装器去掉新增检查分支后，原 fallback 控制流与
前候选一致；反向检查覆盖条件、标志打包、真实屏蔽、原检查调用和栈分配。
首次分析脚本错误地要求旧 ELF 也存在新符号，已保留拒绝记录并修正读取器绑定。

## 候选与下一步

- Debug：`2796880D359FBF35601260E33272EBD6C660E73AD471087B695E47A6F65EBC0A`，
  `runs/build/20261117_173410_4c3ef6_f411-nucleo_debug_protected-reference-timing/`。
- Release：`0D0FE4E3E29BD412FE2922C3960365B1E6AB90F6004BEFBA976C7E4C48815886`，
  `runs/build/20261117_173454_f482e9_f411-nucleo_release_protected-reference-timing/`。
- 宿主：`runs/host-tests/20261117-173320-811d7f/`。
- QEMU：`runs/qemu-mpu/20261117-173359-7071a8/`、`20261117-173510-35bffa/`。
- 本批证明、快照及封存：`runs/mpu-svc-nested-check/20261117-v1/`。

本批未烧录、复位或访问板卡；板上保持上一批恢复的普通 APP。
尚需绑定新候选的整链 MSP/PSP 与生命周期预算，再接入正式采集器并实测。
本地 32 B / 0 B 帧检查不替代完整资源预算；QEMU 不用于推算 F411 周期收益。
完整 SVC 区间外成本、可信频率下界和 100 us 验收仍未关闭，整体比例保持 75%。

两份冻结 Goal、历史候选与根目录正式日志均未修改。本批记录独立保存。
