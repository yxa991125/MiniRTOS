# SVC 返回尾段事务离线检查

此入口只执行固定 ELF 的布局检查、合成现场及主机 Tcl/Jim 控制，不配置调试接口或连接板卡。原生 OpenOCD 使用 `noinit`，所有目标命令由测试替身提供。

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -X utf8 -B scripts/test/run_svc_tail_transaction_tests.py `
  --build-meta runs/build/20261111_152316_b28d61_f411-nucleo_release_protected-reference-timing/build_meta.json `
  --openocd D:/Code/microOS/zephyr-sdk/hosttools/openocd/bin/openocd.exe
```

检查范围：

- 固定完整 6DA/C28/6F8B ELF 的各自站点、原始复位向量及 _stack_end/_stack_start 的实际 MSP 边界；来源过期、混配站点和旧的错误地址排列均拒绝。
- Handler现场CONTROL明确为1；Thread保存值3及特权/FPCA错误组合须拒绝，不能混用两个模式的读值。
- 两个原指令站点、首次冷 SVC 记录、原始 R6/R12 时间戳和完整返回现场。
- 13 个 MMIO 写点副作用前后的失败、两处单次 1000 ms 等待及外部清理。
- FPB、DWT、freeze、初始停核和故障的所有权拒绝；首次写前保存 token journal。
- 只允许本事务的调试 MMIO 写入，不写 RAM、Flash、计数器、IRQ 或 MPU。
- 未证明原进程终止时不可运行外部清理；模型清理检查不证明真实进程或硬件行为。

正式 HIL 编排的离线检查另见 `run_svc_tail_hil_tests.py`，使用显式 OpenOCD、其配置目录、probe-rs 和 PowerShell 路径；最新候选传入 `--build-meta` 6F8B 回执和 `--restore-build-meta` D459 回执。旧 6DA 仅配旧 43E，C28 仅配 B8F，6F8B 仅配 D459，默认旧映射不放宽来源要求。6F8B 站点为 08018BBA/08018C1E，原11处指令签名、44 B撤栈及MSP范围不变。结果落在 `runs/svc-tail-transaction-tests/` 和 `runs/svc-tail-hil-tests/`，合成周期不作实测。
