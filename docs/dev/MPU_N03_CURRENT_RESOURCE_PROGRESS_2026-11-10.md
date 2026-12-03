# N03 当前候选资源账与背压工具进展

## 1. 范围与结论

仅补齐冻结 N03/2.10 的现有资源检查，不修改两份 Goal、生产代码、MPU 分区、栈、容量、调度或等待语义。CNC 仍为可选。

本批完成当前普通双候选的完整静态所有者/链接账和精确背压工具绑定；**N03、完整资源余量、性能和整体 Goal 均未签收**。没有新增构建、QEMU CPU 或 F411 执行，不重复八格实机与一小时长稳。

证据目录：`runs/mpu-n03-resource-acceptance/20261110-v1/`。

## 2. 当前静态资源

| 项目 | Debug | Release |
|---|---:|---:|
| 普通 ELF SHA-256 前缀 | B50F1EC8 | 43E00BF4 |
| Flash 实际文件字节 | 354840 | 123624 |
| 内核静态 RAM 字节 | 28572 | 28400 |
| 异常栈保留字节 | 8192 | 8192 |

完整 ELF 哈希、map、每份 156 项编译输入及 173 项审查输入见 `static-ledger.json`。复用原检查器，只显式更换候选与预期身份，不放宽类型、所有者、链接段及计数断言；原 34 项拒绝控制全部成立。

- 四任务私有状态/8 B 头：命令 908/8 B、健康 624/8 B、RX 276/8 B、TX 516/8 B；逐字段检查零初始化有效性。
- arena 仍为 8/8/4/4 KiB；32 B guard 后的可用 PSP 为 4064/4064/2016/2016 B。Sender 的 32 KiB 继续保留，不借给四任务。
- 消息后备 37 槽/11552 B，当前配置用 28 槽/9824 B；剩余后备不假装消失。pending-copy 4100 B、严格等待 252 B、UART 等待 244 B 等按实际符号/DWARF 分账。
- 静态容量通过不等于接受最坏运行余量。完整 PSP/MSP 调用链、既有物理水位和异常嵌套条件仍分列，不能以水位替代上界。

检查编排曾两次错误设置原检查器的输出/自身路径；错误脚本、空输出和 stderr 均保留。修正仅涉及编排路径；最终原始日志为 `static-v3.stdout.log`/`static-v3.stderr.log`。

## 3. 背压工具改动与离线测试

原工具只认识旧普通镜像。本次在 `reference_backpressure.py` 的固定表中追加两个完整哈希，不开放任意镜像：

- B50 Debug：实际 `block_current` 调用 `0x08022DEC`，返回断点 `0x08022DF0`。
- 43E Release：实际调用 `0x0800C0F8`，返回断点 `0x0800C0FC`。

两份实际 ELF 都通过原 pending-copy 指令前缀、原生类型/固定采集跨度检查。guard 继续要求事前双读与停核双读一致，不假定为零。Debug TX 暂不可用方式只增加 B50 的精确绑定，保留 D9；Release、未知镜像和 profile 替换仍拒绝。Python 采集/解析/异常清理与 PowerShell 负载入口同步，期限、刺激和 IRQ 恢复顺序不变。

正式离线入口：

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe scripts/test/run_reference_backpressure_tests.py --build-meta runs/build/20261103_183647_e05f11_f411-nucleo_debug_protected-reference/build_meta.json --build-meta runs/build/20261103_183708_d6db81_f411-nucleo_release_protected-reference/build_meta.json
```

最终记录 `runs/reference-backpressure-tests/20261110-062526-dc8d73/`：40 项通过、0 跳过，含 8 个实际指令变异和 132 个现场拒绝控制。执行真实 Tcl 逻辑的目标由内存夹具提供，不连接设备。新增当前镜像外部清理、错误 token/profile/镜像拒绝、两端 allowlist 一致性及结束时输入复核。PowerShell AST 解析通过，未执行 soak。

前次 `062336-dfd974` 的 40 项结果保留，但它消费测试脚本的前一版本；不作为当前脚本的最终签收。既有独立 HIL 编排/负载账测试未宣称重新运行，完整正式 HIL 准入仍未就绪。

## 4. 精确的剩余缺口

`resource-gap.json` 是工具修改**前**的盘点；`offline-admission.json` 是修改后的准入核对，不能混读。

1. 当前双候选有组帧记录，但未找到独立 `MaxLineValidation` 请求通过记录；八份普通背压采集计划均绑定旧 ELF，不能直接转签当前候选。既有长稳 TX 占用量也不替代精确阻塞站点采集。
2. 历史普通预算有 23 个输入版本已变化，另有旧构建回执路径绑定。当前资源准入实际仍报 `historical input changed`；本次明确测试并保留该拒绝，没有更新旧哈希或跳过输入校验。
3. Release 工具把后继采集与旧一小时样本的 tick/reset 关联。新复位不能冒充旧 epoch，也不能等待 uptime 恰好超过旧数值来通过检查。同镜像一小时结果仍有效，但不凭此推断当前运行连续性。
4. 原完整资源余量/物理时基与性能未关闭项仍在；既有性能 FAIL 原样保留。

下一有限批先核对历史输入的精确保留版本及当前回执绑定，并明确新采集与已完成同镜像长稳各自的证据关系；保持原时长、阈值和来源拒绝测试，未解决正式准入前不烧录。之后只补当前候选缺少的最大输入/背压样本，不无故重做一小时或故障矩阵。

## 5. 保全

修改前六个工具/测试文件、约束与三份根文档的原版本保存在 `before/`；本批最终版本另有快照。冻结文件仍为原 SHA-256。旧失败、源快照、ELF 和既有封存不改写；新清单只引用旧封存，不复制扩张历史证据链。

最后实际恢复记录仍是 `runs/smoke/20261110_034938_8a2ee9_f411-nucleo/` 的普通 43E Release。由于本批没有设备动作，不将该历史记录称为实时板卡身份。README 发布能力不变；开发结构变更、测试执行及当前索引分别归 DEV_LOG、TEST_LOG 与 TESTING。
