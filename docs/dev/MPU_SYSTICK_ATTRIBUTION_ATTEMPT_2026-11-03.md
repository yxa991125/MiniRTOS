# SysTick 归属诊断的启动失败与恢复

## 本批结论

本批未取得 SysTick 超限调用现场，不能归因原 125 us 样本，也没有修复或取消原性能 FAIL。生产源码、正式 HIL 入口、计时端点、100 us 门槛及两份冻结 Goal 均未修改；没有新增 N 条目关闭。

一次归属采集在调试器启动阶段失败。随后确认是本批留下的 Reset 向量停核，恢复普通 Release `43E00BF47343C68BD7D28A03CD3D5F05D4FCEF720B29F7790AE436EFF36E4159`；全 Flash 对照、新启动横幅和五条协议命令均通过。本批没有重复归属采集、八格故障矩阵或一小时长稳。

## 新增离线证据

- 当前计时 Release `8D5B0256` 的实际 ELF 再次验证四个 SysTick 来源调用站点；完整解码 140 B 包装器，确认内部返回地址为 `0x0801b7b9`，不依赖不完整的调用图。
- 固定帧只允许从登记 MSP 内读取 40 B；先核对 PC、异常号、Thumb 状态、屏蔽寄存器、bank 寄存器及帧关系，再读取该窗口。禁止扫描未知栈地址寻找返回值。
- 8 个采集模型测试、5 个 Tcl 事务模拟测试、3 个回执测试通过，覆盖合法来源、范围边界、坏现场、非首超限、缺失/重复回执与清理所有权。
- 实机失败后补 3 个复位检查生命周期模型测试，复现旧顺序在复位后丢失 examined 状态，并测试单次复位后显式检查及严格向量校验的候选顺序。

上述 19 个测试方法是离线模型/解析器测试，不是新增 CPU 或实机通过。生命周期候选顺序尚未用于新的完整板上采集；原事务模拟未覆盖调试器复位后的 examined 状态，是本批暴露的测试缺口。

## 唯一采集尝试

证据：`runs/mpu-systick-attribution/20261103-v2/attempt/`。

按当前端点核对、源/预算预检、正式烧录与全 Flash 对照后，调试器在 CPU 检查前核对空闲断点/观察点和 AP 路由。手动检查 CPU 成功，但随后的 `reset halt` 路径再次报告延迟检查，继而出现 `Target not examined yet`。没有主入口断点移除、观察点激活、事件转储或清理成功回执；压力 worker 的进程从未启动。不能把这些缺失回执解释为正常性能样本。

OpenOCD 上游复位脚本使用 `arp_examine allow-defer`，而该路径在目标配置为延迟检查时可以跳过检查。这与本次实际错误相符，但上游源码不能替代已安装二进制的运行证据：[复位脚本](https://raw.githubusercontent.com/openocd-org/openocd/v0.12.0/src/target/startup.tcl)、[目标检查实现](https://raw.githubusercontent.com/openocd-org/openocd/v0.12.0/src/target/target.c)。

## 失败后的恢复

首次恢复检查因发现停核而拒绝，保持原失败：`attempt-recovery/`。没有把“发现停核”直接当作取得所有权或盲目重置板卡。

后续独立恢复 `owned-reset-recovery/` 重新核对端点及此前事务来源；在 CPU 检查前确认比较器空闲、无调试冻结，再验证实际 PC `0x08000198`、MSP `0x20020000`、线程态 xPSR 与本批 ELF 的 Reset 向量一致。DEMCR 为 `0x01000000`，无需清除额外捕获位。确认本批 Reset 停核后才恢复 CPU，随后复用正式烧录、全 Flash 对照及 smoke 入口恢复普通固件。

恢复 smoke：`runs/smoke/20261103_142840_5c6758_f411-nucleo/`。所有本批拥有的设备进程均已退出；恢复成功不改变归属尝试失败的结论。

## 保留与下一步

本批原始日志、命令、Tcl、ELF、输入及测试结果均在 `runs/mpu-systick-attribution/20261103-v2/`。`offline-prepare/` 是较早的未封存准备记录，其 runner 后续增加了门禁与进程回执，不能把该旧输入清单当作当前 runner 的通过证明；实际尝试以 `attempt/diagnostic-inputs.json` 及执行的 `capture.tcl` 为准。

下一批先修正并验证临时诊断的复位检查生命周期及失败清理，再决定是否值得进行新的单次采集。不修改生产内核来补偿工具错误，不绕过调试所有权检查，不建立新的正式验收体系。原 Release SysTick 125 us FAIL、完整覆盖与其余 MPU 首版验收继续保持未关闭。
