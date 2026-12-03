# F411 SVC 完整包络读取与失效定位

## 本批结论

SPAN 已接入正式计时读取入口，新增的 4 B 状态与原有四个计数区分别校验。F411 Release 普通负载采集两次出现窗口失效；第二次取得稳定的失效快照，将问题缩小到新增包络路径。完整 SVC 的 100 us 判定仍未完成。

两次采集均使用同一计时 ELF，SHA-256 为 `42158586B6B3367EF3F523F9636FBCD6A14EC509B226BEEED206F9D2A02CA8C6`。本批没有修改 Rust、汇编、MPU 映射、系统时钟、原统计端点或性能阈值。

板上已恢复普通保护参考 APP，SHA-256 为 `46F7384A791B7918CE18BD02B185C074CBAEA2FEB646C347EB397A3A7D8336CA`。最后一次恢复包含全部 Flash 加载字节比较、独立复位后的合法启动横幅和五条串口命令，全部通过。

## 正式读取

- `timing_metrics_image.py` 与 `timing_svc_envelope.py` 从实际 ELF/DWARF 核对唯一符号、4 B 对象、字段层级、类型和内核 RAM 范围，拒绝区域重叠及构建开关不一致。
- `timing_metrics.py` 保留原四区的 4008 B 布局，显式包络候选总计 4012 B。冻结后在原时钟观察及快照期限内读取两次 SPAN，要求字节一致。
- 包络最大值与原 SVC 发布统计分别输出。原 `nominal_budgets_within` 的含义不变，新增包络结果不替代旧统计，也不扣除标记开销。
- `timing_hil.py` 将新读取模块纳入正式输入快照与哈希检查。旧计时配置仍只读取原四区。

原四区读取回归曾因四行资源清单的测试选择方式失败：测试按 profile 修改首行，而实际镜像按 profile 和 SHA 匹配。保留该失败，按相同数据导出包络和普通计时的两个二行视图，未修改旧测试或资源限制。

## 实机记录

| 内容 | 首次采集 | 定向诊断采集 |
|---|---|---|
| 目录 | `runs/mpu-timing-metrics-hil/20261116-194423-a55109/` | `runs/mpu-timing-metrics-hil/20261116-195802-72aec9/` |
| 固件、负载 | 同一 Release 包络固件、normal | 相同 |
| 烧录及 Flash 比较 | 通过 | 通过 |
| 终止原因 | `timing window marked invalid` | 相同 |
| 提前冻结结束计数 | 10,088,545 TIM2 ticks | 23,001,502 TIM2 ticks |
| 原 SVC cost 最大记录 | 7197 cycles | 7197 cycles |
| 原 publication 向上取整记录 | 7232 cycles | 7232 cycles |
| 完整负载及性能验收 | 未完成 | 未完成 |

上述 cost/publication 是失效窗口留下的局部记录，不作为完整负载最大值。首次采集原定结束计数为 120,000,049 ticks，故其结束不是正常到期；两个存储字段均未饱和。

首次采集器发现失效标志后立即退出，未取得其他计数区。第二次只增加主机侧失效快照：先停止本次串口负载并核对进程清理，再读取实际 ELF 已限定的 window/SPAN/SVC/mask/ready。快照沿用原 15 秒上限，首尾 header 与 SPAN 必须一致；传输或一致性错误立即停止。原采集失败继续原样上报，不调用成功指标判定。

该快照用时约 354 ms，结果为：

| 观察 | 结果 |
|---|---|
| window | FROZEN、invalid=1、七个 owner 全零 |
| SPAN | `0x8004CB18`，失效位为 1、四个 pending 位为 0 |
| SPAN 已存局部最大值 | 314136 cycles |
| 原 SVC faults/rejected_samples | 0 / 0 |
| 六个 mask 区 faults/rejected_samples | 全部 0 / 0 |
| READY faults/rejected_samples | 0 / 0 |
| READY published/selected | 4659 / 4659 |
| READY responses_started/completed | 4654 / 4654 |
| READY coalesced/overdue | 5 / 0 |

原始字节、分块传输与解码值见第二次采集的 `observations.jsonl` 和 `invalid-window-diagnostic.json`。

## 已知与待查

已确认第二次失效涉及新增包络状态；旧三个业务计数区没有记录相应错误。旧 SVC 发布记录未饱和，故不能将该次失败解释为 publication 存储容量不足。

SPAN 当前只保存一个失效位，不能区分以下来源：标记帧检查、起止配对、缺少 owner、零 cycles、24 位周期容量、tick 跨度或 DWT/TIM2 比例检查。现有记录也没有保存首个失败调用的输入，尚不能确定具体分支。首次失败没有 SPAN 快照，不能将第二次的分类直接当作首次的根因。

314136 cycles 属于失效前已存的包络局部最大值。包络包含标记边界、任务指令及可能的中断和调度延长；该值既不是完整有效窗口的最大值，也不直接等同于 SVC handler 本体的执行成本。

下一小批应先区分包络首次拒绝分支，再针对该分支建立定向检查并决定修复。可以利用现有状态字的空闲位保留拒绝类别，不增加计数区容量；新固件仍需对应的资源和 CPU 检查。本批没有实施该固件改动，不再追加实机重试。

同批 LSE/正式负载关联与完整频率误差预算尚未实现。本批不新增物理频率下界，不将独立校准所得 85.382912 MHz 直接用于这两个失效窗口的最终性能判定。

## 检查与恢复

新增 SPAN 读取最初 44 项检查通过。补充失效快照后，共 60 项检查通过，覆盖冻结前拒绝、owner、原始数据保留、变化快照、传输失败、期限、先停止负载和清理不明时拒绝诊断。第一次 60 项运行中的两个错误来自测试替身缺少 `plan` 字段，原记录保留。

原四区 178 项回归在失效快照改动前通过；改动后的当前主机代码也完成双 profile 178 项回归，零失败、零错误。结果为 `runs/timing-metrics-tests/20261116-200201-5f2fda/`。60 项包络检查结果为 `runs/timing-svc-envelope-tests/20261116-195546-e30bcb/`。

普通恢复分别记录在本批 `ordinary-restoration/` 与 `invalid-window-once/`。对应严格串口记录为：

- `runs/smoke/20261116_195010_80d70b_f411-nucleo/`。
- `runs/smoke/20261116_195914_229032_f411-nucleo/`。

两次均 boot_seen=true、commands_sent=5、commands_passed=5，无失败命令。两次完整 Flash 比较分别保存在恢复目录的 `normal-flash-comparison.json`；普通固件和旧候选字节比较保存在 `restore-preparation.json`。

## 证据与文件

本批索引：`runs/mpu-svc-envelope-readout/20261116-v1/`。包含原主机代码快照、候选资源准入、四份读取计划、正式离线预检、失败 header 解码、两次普通恢复和定向诊断编排。

本批代码变更限于主机读取模块及其测试，独立技术记录放在本文。未修改 README、TESTING、根开发/测试日志或两份冻结 Goal。封存清单另存 `closeout.json`，列出当前消费文件、原始批次及大小/SHA-256。整体 MPU Goal 继续推进，未新增 N 条目关闭。
