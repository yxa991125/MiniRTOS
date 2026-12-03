# SVC 起止标记 CPU 协议检查

## 本批结果

起止标记已接入现有四任务参考 QEMU 夹具。Debug、Release 各完成 normal/pending 两个选择器，共四次成功 CPU 运行。正常协议、实际 MPU 映射、SVC 结果交付、阻塞释放、恢复后继续调用和冻结后保持不变均通过检查。

这是计数协议检查。QEMU 使用既有可信逻辑计数源，所有回执标记 `source=test-io target_timing=false`，不将结果换算为 F411 微秒。本批没有连接、烧录或复位 F411。

本批目录：`runs/mpu-svc-envelope-cpu/20261116-v1/`。

## 实现

- `src/task/timing_envelope.rs`：沿用实际 START/END 入口、任务栈和域检查，仅在 `TEST_IO` 编译分支使用现有逻辑计数源。F411 仍读取 DWT/TIM2。
- `src/task/timing_runtime/engine.rs`：增加仅测试配置可用的只读状态观察函数。
- `tests/qemu_mpu/`：显式 `mpu-svc-envelope` 特性、汇编选择、真实服务调用前后的观察及冻结检查。
- `scripts/test/run_qemu_mpu.ps1`：新增显式 `SvcEnvelope` 开关，限 reference-app、TimingHooks、instruction 模式，不与其他专项混用；默认计时模式拒绝该专项回执。
- `scripts/lib/svc_envelope_output.ps1` 与对应测试：检查唯一回执、计数守恒、四角色覆盖、原 SVC 统计关联、冻结与顺序。

任务继续执行实际生产入口和服务。观察器读取真实硬件异常帧中的 R12：目标 SVC 收到任务侧的 3 哨兵，返回实际成功、拒绝或阻塞类别。阻塞调用必须在请求调度前释放本任务标记所有权；非阻塞调用保留所有权直到 END。后续调用继续成功及最终 pending=0 同时检查 END 的完成。

测试只替换计数来源，没有替换 MPU 权限、SVC 分派、任务栈检查、等待或 PendSV 实现。

## CPU 结果

正式命令，Release 另加 `-Release`：

```powershell
powershell.exe -NoProfile -NonInteractive -ExecutionPolicy RemoteSigned -File scripts/test/run_qemu_mpu.ps1 -Case reference-app -TimingHooks -SvcEnvelope -ClockMode instruction -TimeoutSeconds 300
```

| Profile | 目录 | 选择器 | 结果 |
|---|---|---|---|
| Debug | `runs/qemu-mpu/20261116-185620-9d6c31/` | normal、pending | 两次通过 |
| Release | `runs/qemu-mpu/20261116-185723-d09965/` | normal、pending | 两次通过 |

四次运行各自得到：

| 协议观察 | 每次运行 |
|---|---:|
| 目标服务调用 | 4984 |
| 捕获窗口内登记 | 284 |
| 成功 / 拒绝 / 阻塞 | 158 / 73 / 53 |
| 冻结后的服务调用 | 4700 |
| 捕获覆盖角色位图 | 15，即四角色 |
| 最终待完成标记 | 0 |

原 SVC 统计同样记录 284 次、其中阻塞 53 次。原参考协议的 17 个步骤和 pending 请求保留检查通过。Debug 最少栈余量 97 words，Release 108 words，均保持原 64 words 告警线。

逻辑包络最大值为 18060，属于测试计数，不是 F411 cycles 或物理时延。

## 失败及检查器复核

首次 Debug 运行保留在 `runs/qemu-mpu/20261116-185444-9339d7/`。原 17 步协议已执行，但新观察器的四角色断言失败，得到角色位图 1。原因是任务顺序为命令/RX/TX/健康，而计数槽按 arena 顺序为命令/健康/RX/TX。观察器现分别由实际域查找角色和物理计数槽；内核映射及原失败记录未改写。

输出检查最初 17 项通过；补上原 SVC 统计关联和回执顺序后，23 项通过。START 和目标 SVC 可以跨越捕获截止点，因此关联检查保留每任务最多一个、合计最多四个在途标记的边界，不强制两个端点的计数永远相等。

最新检查器重新解析了上述四份原始 CPU stdout，全部通过，结果为 `receipt-replay.json`。这是主机解析复核，没有再次运行 CPU，也没有改写正式运行记录。

## F411 代码与资源

按正式构建入口重新生成显式 SvcEnvelope 的双 profile 固件：

| Profile | 构建缩写 | ELF SHA-256 |
|---|---|---|
| Debug | `20261116_185837_a15123` | `2B9839B3D1A346C1B0F4B482B158FE62B9F4ADB0FB6C88FC57FD0C41C2051D92` |
| Release | `20261116_185854_cc0434` | `42158586B6B3367EF3F523F9636FBCD6A14EC509B226BEEED206F9D2A02CA8C6` |

与上一批已检查候选逐段比较，两个 profile 的全部 `.text`、向量、身份、可写初值、BSS 和未初始化区的地址、大小及内容一致。Release 的全部加载段一致；Debug 仅有三处只读 panic 行号变化，均对应 `timing_envelope.rs` 的原源码行，列号、文件名和其他字段不变。新固件中没有测试计数器或测试只读 getter 的实现符号。

据此复用上一批条件静态资源上界：MSP 为 Debug 7824 B、Release 4296 B；测量静态增量为 4092/4096 B；MSP 阶段最大增量为 16/60 B。完整 ELF 哈希已经改变，不复用旧身份或实机结果。

上述比较和消费输入记录在 `native-resource-transfer.json`。上一批封存的 1008 个输入全部核对；改动的两个生产源文件使用本批编辑前保留的副本核对旧哈希，其余使用原路径。具体对应关系列于 `preserved_source_views`，没有重写旧清单或把当前源码声称为旧源码。

## 下一步

起止协议的最小 CPU 检查已取得证据。接下来补齐 SPAN 记录的正式读取与候选准入，再获取完整调用最大计数和同批 LSE/负载数据，计算适用频率下界及两项时间上界。

本批没有新增物理频率结论或 100 us 通过结论，没有关闭整体 MPU Goal。冻结 Goal、原计时端点、阈值、首版范围及历史性能 FAIL 保持不变。
