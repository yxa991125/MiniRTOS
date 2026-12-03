# 现场证据复用误判修复

日期：2026-11-01。修复测试编排的tuple/list假阴性，不修改生产Rust、固件、MPU策略、栈、协议或冻结目标。本轮修复没有设备操作，也没有执行新的硬件批次。

## 问题与影响

[当前八类现场复核](MPU_CURRENT_CONTEXT_2026-11-01.md)中，16份实际镜像重建后，八种Release的全部文件支持Flash字节均与前批相同；观察绑定在JSON表示下也相同。但旧编排将`image.prepare`返回的Python元组直接与归档JSON数组比较，均返回不相等，触发了八次不必要的重验。

这是工具缺陷造成的重复工作，不是八种功能退化或新能力开发。八次新F411执行及普通Release恢复已单独封存，保持真实执行计数，不追溯改成“复用”。新函数也不追溯改变旧失败或旧版本准入。

## 修复边界

在既有`context_probe_image.py`增加`same_observation_binding`，用标准JSON编码统一元组/数组表示，仍比较全部`inspection`字段和`fixture_protocol`。布尔、整数、浮点、字符串不互相转换；缺失、空对象、不可编码或非有限值返回拒绝。

该函数只比较观察绑定，不是完整的复用授权。调用者仍须验证双方计划、旧原始样本和完整Flash地址/字节，并检查源码/配置；不能仅比较ELF哈希或忽略真实地址/尺寸变化。

原执行脚本保持封存不改。`runs/mpu-current-context-refresh/20261101-v3/run.py`是离线修正的后继脚本，与v2逐字对照只有一行调用替换，原完整Flash比较、旧RAM/串口重放、输入固定与失败停止均保留；本轮未执行v3，不增加硬件循环。AST对照还确认原镜像审计函数未变，仅新增比较函数。

## 验证

- 新比较回归9项通过，使用八份实际Release绑定和对应归档，复现旧判定八次假阴性，修复后双向匹配；283项实际标量变更及108项结构/字段变更均拒绝。
- 使用同一16份既有ELF重新执行FP9、策略5、IRQ6观察器检查，20项通过，未重建固件或访问板卡。
- 当前context构建166项消费输入仍匹配；完整宿主192项、双profile MPU QEMU各205项消费输入均未变化，因此复用其原646次及各171 CPU结果，不执行无关全量回归、不新增计数。
- 前一批八次F411封存2504项输入复核通过；工具改动没有污染其归档来源。新修复的来源、日志、反例和兼容性复核另行封存。

本修复解决的是重复验证的一个具体原因，不代表整个四天/34小时耗时都由它造成，也不证明所有其他复用路径都存在相同缺陷。N18的可信/受保护混合现场条款对应、恶意现场适用性及扩展资源边界仍须推进；不增加N关闭或改动性能FAIL。

测试入口与边界见[比较回归说明](../../scripts/test/run_context_reuse_tests.md)。原始结果：[比较9项](../../runs/context-reuse-tests/20261101-194725-6c46e4/result.json)、[FP9](../../runs/context-probe-tests/20261101-194859-a17bb1/result.json)、[策略5](../../runs/context-policy-tests/20261101-195027-d8ea96/result.json)、[IRQ6](../../runs/context-irq-tests/20261101-195037-ebc410/result.json)。

新封存位于`runs/mpu-context-reuse-fix/20261101-v1/`：

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -B runs/mpu-context-reuse-fix/20261101-v1/finish.py --verify
```
