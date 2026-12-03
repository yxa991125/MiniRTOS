# TIM5 IRQ 读取离线检查

`run_timing_lse_irq_tests.py` 检查显式 LSE 测量配置的四槽任务统计、60 B 参考记录及冻结读取流程。只执行 ELF/DWARF 解析、内存中的变更样本和主机测试模型，不连接目标板。

```powershell
runs/tooling/stack-audit-py312/Scripts/python.exe -B scripts/test/run_timing_lse_irq_tests.py --build-meta runs/build/20261117_030707_341779_f411-nucleo_debug_protected-reference-timing/build_meta.json --build-meta runs/build/20261117_030716_0042c1_f411-nucleo_release_protected-reference-timing/build_meta.json --budget-evidence runs/mpu-lse-psp/20261117-v1/timing-budget.json --legacy-plan runs/timing-metrics-tests/20261116-200201-5f2fda/debug-plan.json --legacy-plan runs/timing-metrics-tests/20261116-200201-5f2fda/release-plan.json
```

当前候选通过 `timing_metrics_image.prepare(..., lse_reference=True)` 显式绑定，默认入口继续要求五槽布局。两种布局的大小、类型、协议和记录范围分别核对，不自动推断或降级。

旧布局使用历史 ELF 和原读取计划作解析、采集模型回归，不执行其已过期的当前设备来源预检。新配置另行检查默认入口拒绝、真实 ELF 类型及当前编译输入。

结果进入 `runs/timing-lse-irq-tests/`，包含测试日志、两个当前读取计划、损坏预算样本和来源哈希。通过仅说明布局及读取完整性；计数回绕排除、捕获新鲜度、负载覆盖和物理频率仍由正式采集流程建立。
