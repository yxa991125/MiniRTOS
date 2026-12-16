# 原始基线命令

以下为 04e36b5 的参考入口，先阅读拟采用提交的构建说明。宿主测试和嵌入式构建需要仓库原有的 Rust 工具链与目标环境。模拟器脚本需要其说明中的 PowerShell、WSL 和 QEMU 条件。命令不执行刷写。不同应用使用不同构建命令。

## 在 MiniRTOS 仓库根目录执行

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
```

逐项保留执行结果，失败时先确定是否影响后续步骤。此处没有 M6 的构建命令，它需要工程移植后才会出现。

## 在启动包目录中运行离线检查

```powershell
python check.py
python check.py --source "C:\work\MiniRTOS"
python check.py --replay "C:\work\runs\L.json"
```

上面两个路径是示例，替换为对应基线的本地目录和真实结果。重构后源文件发生变化会触发版本复核。
