# 原始基线命令

冻结的 main 基线为 `b38de9377c12b47edf994e20bcb2913f8c9f604d`（`b38de93`）。宿主测试和嵌入式构建需要仓库原有的 Rust 工具链与目标环境。模拟器脚本需要其说明中的 PowerShell、WSL 和 QEMU 条件。以下命令不执行刷写。

## 在仓库根目录执行

```powershell
git rev-parse HEAD
git status --short
rustc -Vv
cargo test -p cortexos-types --locked
cargo test --manifest-path host_tests/Cargo.toml --locked
cargo test --manifest-path host_tests/Cargo.toml --locked --features mpu-reference
./scripts/test/run_qemu_mpu.ps1 -Case rpc -Release
./scripts/test/run_qemu_mpu.ps1 -Case rpc-deadline -Release
./scripts/test/run_qemu_mpu.ps1 -Case rpc-wrap -Release
./scripts/test/run_qemu_mpu.ps1 -Case reference-app -Release
./scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode protected-bench
./scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode protected-reference
./scripts/build/build_board.ps1 -Board f303-discovery -Profile release -Mode protected-bench
./scripts/build/build_board.ps1 -Board f303-discovery -Profile release -Mode protected-reference
```

逐项保留执行结果，失败时先确定是否影响后续步骤。此处没有 M6 的构建命令，它需要工程移植后才会出现。

## 在仓库根目录运行离线检查

使用 Python 3.9+ 标准库。替换回放和日志示例路径，按板卡分目录存放原始记录。

```powershell
python experiments/hybrid-isolation/check.py
python experiments/hybrid-isolation/check.py --source .
python -B -m unittest -v experiments/hybrid-isolation/test_check.py
python experiments/hybrid-isolation/check.py --replay "C:\work\runs\L.json"
python experiments/hybrid-isolation/check.py --check-bench-logs "C:\work\runs\f411" --board f411 --legacy-collector scripts/bench/collect_release_bench.ps1
python experiments/hybrid-isolation/check.py --check-bench-logs "C:\work\runs\f303\run_01.log" --board f303
```

`--source` 只核对 19 个文件。`crates/cortexos-types/src/config.rs` 的生产池为 28 槽 / 9824 B，参考应用已经用满；加入解析器需 31 槽 / 10224 B（超出 +3 槽 / +400 B），仅在 fixture/exp 池 37 槽 / 11552 B 内。不能据此批准生产部署。

`--check-bench-logs` 要求显式指定板卡，只接受单个或目录内全部 `run_*.log` 的 21 项受保护基准记录。`--legacy-collector` 只读取旧正则，不运行采集脚本，预期匹配 0 行。`test_check.py` 使用合成数据回归测试，不需要串口或探针。
