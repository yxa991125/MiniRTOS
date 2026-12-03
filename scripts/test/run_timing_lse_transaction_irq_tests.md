# TIM5 中断事务离线检查

`run_timing_lse_transaction_irq_tests.py` 检查 TIM5 中断采集的寄存器所有权、启动顺序和失败恢复。OpenOCD 仅作 Tcl 解释器：禁用 GDB/Tcl/Telnet 端口，用内存模型替换读写命令，不加载探针或目标配置。

```powershell
runs/tooling/stack-audit-py312/Scripts/python.exe -B scripts/test/run_timing_lse_transaction_irq_tests.py --plan runs/timing-lse-irq-tests/20261117-043757-2d57ed/debug-plan.json --plan runs/timing-lse-irq-tests/20261117-043757-2d57ed/release-plan.json --retained-source runs/mpu-lse-transaction/20261117-v1/before/scripts/lib/timing_lse_transaction.py --output runs/mpu-lse-transaction/20261117-v1/irq --openocd D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe
```

输出目录须不存在且位于 `runs/`。结果保存测试日志、每个模型的 Tcl 脚本、原始输出和来源哈希。

事务 API 通过 `irq_capture=True` 显式选择中断模式，查询与解析必须使用相同模式。`arm_script` 另需实际四槽读取计划。命令生成不取得设备所有权；正式调用者仍须核对镜像、端点及启动 epoch，并在首次写入前保存操作意图。

有效配置、已启动捕获及已停止捕获分别检查。主机不读取 CCR4，不写 NVIC、CPU 状态、TIM2 或 DWT。默认轮询协议的命令逐字节保持；模型检查不作为真实 IRQ、计时频率或实机恢复证据。
