# host 侧测试脚本

在仓库根目录运行：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_host_tests.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_host_tests.ps1 -ReferenceStartup
```

默认运行 `host_tests` 的完整主机测试，使用 `--locked`。可通过 `-Target` 覆盖主机目标，默认值为 `x86_64-pc-windows-msvc`。独立的 `-ReferenceStartup` 只运行带 `mpu-reference` 特征的启动测试。

完整测试可以通过 `-StackAuditPython` 指定已安装 `scripts/lib/stack_audit_requirements.txt` 依赖的 Python，追加执行 `tests/stack_audit/test_stack_audit.py`。

原始 stdout/stderr、命令、源码哈希和退出码保存在独立的 `runs/host-tests/<timestamp-id>/`，构建目录为 `runs/host-tests-build/`。主机结果不能替代 ARM 交叉编译、QEMU 运行或实机验证。
