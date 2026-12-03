# 完整调用包络算术检查

使用现有栈审计 Python 环境运行：

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe scripts/test/run_timing_envelope_tests.py
```

检查固定 100 us 门槛的精确有理数计算、计数与精度的关系、捕获误差和窗口转移误差、未知值拒绝，以及 SVC/屏蔽段的独立换算。合成计数不作为 CPU 结果。

包络所有权、阻塞释放、计数范围和回绕辅助界检查位于 `host_tests/tests/timing_envelope.rs`，由正式 `scripts/test/run_host_tests.ps1` 全套入口执行。

显式候选构建与本轮事实见 `docs/dev/F411_SVC_ENVELOPE_2026-11-16.md`。新的计时候选仍需完整资源及 CPU 检查，不能仅据编译或本算术检查烧录并宣布性能通过。
