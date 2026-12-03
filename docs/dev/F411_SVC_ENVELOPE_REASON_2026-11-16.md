# F411 SVC 包络首故障定位

## 结果

本批在 F411 上取得首个失效原因：`duplicate-start`。同一任务的包络 pending 位尚未清除，就再次登记 START。实机记录为 `runs/mpu-timing-metrics-hil/20261116-203006-72994b/`，冻结 SPAN 为 `0xA004C83A`，原因编号 2。

普通保护参考 APP 已恢复，完整 Flash 比较、独立复位后的启动横幅和五条串口命令全部通过。恢复结果为本批 `invalid-window-once/result.json`；普通固件 SHA-256 仍为 `46F7384A791B7918CE18BD02B185C074CBAEA2FEB646C347EB397A3A7D8336CA`。

首故障记录把排查范围从“包络失效”进一步缩小为起止配对未完成。完整 SVC 的 100 us 验收继续推进，LSE 与正式负载的同批关联仍待完成。

## 实现

仅修改 `src/task/timing_envelope_state.rs`。原状态字继续占 4 B：低 24 位保存最大计数，24–27 位保存四个 pending，31 位为失效标志；使用原空闲的 28–30 位保存第一次原因。

| 原因编号 | 含义 |
|---:|---|
| 1 | 标记检查或槽位错误 |
| 2 | 重复 START |
| 3 | END 缺少对应 START |
| 4 | 零 cycles |
| 5 | cycles 超出原 24 位容量 |
| 6 | tick 跨度超出原上限 |
| 7 | DWT/TIM2 比例检查失败 |

之后的拒绝不覆盖首个原因。成功样本仍要求所有高位为零，原正式读取器继续拒绝失效、pending 和保留位；没有修改读取协议、计时端点、周期容量或 100 us 阈值。

## 离线结果

完整宿主 718 项通过，其中包络状态 5 项，新增两项检查原因编码、最大值保留、pending 独立性及首故障保持。记录为 `runs/host-tests/20261116-201021-c86a0c/`。

实际 MPU QEMU 的四任务参考用例完成双 profile、normal/pending 共四次运行：

- Debug：`runs/qemu-mpu/20261116-201519-853c05/`。
- Release：`runs/qemu-mpu/20261116-201637-624ef9/`。

每次原协议 17 步、4984 次目标调用、284 次窗口登记、53 次阻塞、四角色覆盖和冻结保持均通过。这里使用原测试计数源，包络逻辑最大值 18060 保持不变。

新 F411 候选及完整资源检查如下：

| 指标 | Debug | Release |
|---|---:|---:|
| 构建缩写 | `20261116_201041_973e32` | `20261116_201107_3c3649` |
| 完整 MSP 上界 | 7824 B | 4296 B |
| 测量静态增量 | 4092 B | 4096 B |
| MSP 阶段最大增量 | 16 B | 60 B |
| 标记入口链 | 612 B | 180 B |

12 个入口、22 个生命周期阶段、五任务 PSP、151 项拒绝检查和标记链浮点指令扫描通过，资源上界与前一候选相同。原 8192 B、4096 B 和 64 B 限制保持。两个普通配置也经正式入口重建，整个 ELF 哈希分别与先前普通 Debug/Release 相同，原因记录只进入显式包络固件。

首次通用 Release 根分析因旧分派器来源哈希假设拒绝，保留在 `release-roots.result.json`。之后使用前一批已经审查的当前分派表、返回结果及初始化器检查器完成 12 个入口的具体分析；最终所有入口均无未解路径。初步图未被当作资源通过结果。候选预算和全部消费来源见本批 `timing-budget.json`、`reason-resource-details.json`。

## 实机事实与入口线索

本批只执行一次新候选采集。首故障原始状态、两次一致读取及解码保存在实机目录的 `invalid-window-diagnostic.json`。原因记录确认第一次拒绝发生在 START，而不是周期容量、tick 上限或比例检查。

进一步核对两份失效快照，普通 SVC 的未识别类别分别有 2 次、1 次拒绝。其余 SVC、mask 和 READY 区均未记录记账错误。这与标记漏入普通分派路径、对应 END 未清除 pending 的解释一致；快照本身没有保留每次原始 selector，仍需定向 CPU 检查确定来源。

对本批实际 ELF 的 `SVCall` 解码确认：运行入口先直接比较实时 `R0` 与 250/251，再读取 PSP。它没有从受检硬件帧读取 selector。指令及地址已保存到 `first-reason-analysis.json`。

[ST PM0214](https://www.st.com/resource/en/programming_manual/pm0214-stm32-cortexm4-mcus-and-mpus-programming-manual-stmicroelectronics.pdf) 的异常模型说明 tail-chaining 跳过栈弹出。由此推导，异常入口实时 R0 不能始终视为任务压栈 R0。若 END 的压栈 selector 为 251、实时 R0 却为其他值，现有入口会走普通分派，形成上述漏记风险。手册原文已保存为本批 `references/PM0214.pdf`；这条架构解释尚未作为本次实机 tail-chaining 的直接证明。

## 接续工作

下一小批先在本地 QEMU 执行真实 SVC，保留合法任务帧中的 selector，只改变 Handler 入口的易失 R0，检查 END 是否漏记并触发下一次重复 START。此用例验证入口对易失寄存器的依赖，和真实 IRQ tail-chaining 的覆盖分别记录。

取得反例后，修复方向是从已经证明可读的保存帧识别 selector，再分流至标记或原服务路径；不在汇编中直接解引用未经检查的 PSP。保留首次启动路径、任务权限、原服务统计端点及待处理 PendSV 请求，重新检查完整包络与资源开销。

## 证据

本批索引为 `runs/mpu-svc-envelope-reason/20261116-v1/`。包含编辑前源码、候选 ELF/map、718 项宿主结果、四次 QEMU 记录、完整资源图、实机失败、普通恢复、原始参考资料和首故障分析。

最后一次恢复串口记录为 `runs/smoke/20261116_203115_b2567c_f411-nucleo/`，烧录记录为 `runs/flash/20261116_203100_f411-nucleo/`。两份冻结 Goal 保持原哈希，旧候选、失败和封存记录原样保留。本批只新增本文及运行证据，没有改写根日志或正式入口文档。
