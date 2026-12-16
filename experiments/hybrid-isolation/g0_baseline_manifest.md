# G0 基线冻结与自检清单（`b38de93`）

- **日期**：2026-12-16
- **冻结 `main` / `origin/main` 提交**：`b38de9377c12b47edf994e20bcb2913f8c9f604d`（`feat/phase3-pre-eng-purification` 已 fast-forward 合入 `main` 并推送至 `github.com:yxa991125/MiniRTOS.git`）
- **实验分支**：`exp/hybrid-isolation`（初始提交 `7b1d648` 保留未改动启动包，随后提交对齐 `b38de93` 的离线检查与 G0 清单）
- **工具链**：`rustc 1.92.0 (ded5c06cf 2025-12-08)` / `LLVM 21.1.3` / `host: x86_64-pc-windows-msvc`；`QEMU 8.2.2 (Debian 1:8.2.2+ds-0ubuntu1.17)`；`Python 3.12` & `3.9`

## 1. G0-1 宿主、QEMU 与双板 Release 构建基线

| 检查项 | 命令 / 目标 | 结果 | 证据 / 哈希 |
| :--- | :--- | :---: | :--- |
| 类型与协议单测 | `cargo test -p cortexos-types --locked` | PASS | 16 passed, 0 failed |
| 宿主回归（默认） | `cargo test --manifest-path host_tests/Cargo.toml --locked` | PASS | 全部测试通过（exit 0） |
| 宿主回归（参考配置） | `cargo test --manifest-path host_tests/Cargo.toml --locked --features mpu-reference` | PASS | 全部测试通过（exit 0） |
| QEMU MPU 回归（4 项） | `run_qemu_mpu.ps1 -Case rpc / rpc-deadline / rpc-wrap / reference-app -Release` | PASS | 4/4 `PASS MPU ... result=0` |
| F411 `protected-bench` | `build_board.ps1 -Board f411-nucleo -Profile release -Mode protected-bench` | PASS | `2,319,188 B`, SHA-256 `cd9b5e8a55c73a3bcd23f2664458f7aeb72683afc540ff5212fe32e8a1a39c2f` |
| F411 `protected-reference` | `build_board.ps1 -Board f411-nucleo -Profile release -Mode protected-reference` | PASS | `2,541,328 B`, SHA-256 `93154386f1ec4bc2406dc72bf34f43192666a859a79aa6f52db96d2fec97114b` |
| F303 `protected-bench` | `build_board.ps1 -Board f303-discovery -Profile release -Mode protected-bench` | PASS | `1,761,712 B`, SHA-256 `cc6a8e8eb788254a12579fbf5cfdaf00956aaacc5665429e83485c4c931ad480` |
| F303 `protected-reference` | `build_board.ps1 -Board f303-discovery -Profile release -Mode protected-reference` | PASS | `1,972,412 B`, SHA-256 `7d295c1fd5e134a98606a66ae1ce67f7bffb06e6c381aa333cbd2bbc828c5bd3` |

## 2. G0-2 启动包对齐、容量核验与采集器自检

- **45 条解析向量**：`python experiments/hybrid-isolation/check.py` → `VECTOR FORMAT OK 45`，`vector_sha256 = f861a48722c7ff81e1cede783060edd720eb2e01b8ccd7c499bfb79552382777`（`.gitattributes` 锁定 `parser_vectors.json` 为 LF）。
- **19 文件基线核对**：`python experiments/hybrid-isolation/check.py --source .` → `REFERENCE FILES MATCH 19`（含 `crates/cortexos-types/src/config.rs`）。
- **容量与槽位关键发现（必须在 P3 / P4 显式遵守）**：
  - 生产池上限：`28 槽 / 9,824 B`；`fixture/exp` 池上限：`37 槽 / 11,552 B`。
  - `bench` (`11 / 2,592`)、`bench_with_parser` (`14 / 2,992`) 与 `reference` (`28 / 9,824`) 均在生产池内；**但 `reference_with_parser` (`31 / 10,224`) 超出生产池 `+3 槽 / +400 B`**，仅适用于实验池配置。
  - `app-protected-bench` 启用 `trace-counters` 时会占用槽位 `8`（`HEALTH`），因此拟用槽位 `8/9` 跑 M6 须在关闭 `trace-counters` 下进行，或改用未冲突槽位。
- **采集器与真实归档日志自检**：
  - 离线实测证实旧 `scripts/bench/collect_release_bench.ps1` 的 `$metricRegex`（要求 `cy/\d+us`）在 F411 与 F303 真实 `app-protected-bench` 日志上均只匹配 **`0` 行**。
  - 新 `--check-bench-logs` 校验器在真实归档日志上全部通过：
    - F411 (`runs/phase3-pre/f411-protected-bench/20261215_053022`)：`BENCH LOGS OK f411: runs=3, metrics per run=21`，`legacy matches: 0`。
    - F303 (`runs/phase3-pre/f303-protected-bench/20261215_160727`)：`BENCH LOGS OK f303: runs=3, metrics per run=21`，`legacy matches: 0`。
  - 负例核验：将 F303 真实日志以 `--board f411` 检查立即拒绝（`exit 1`）；`test_check.py` 全部 9 组 `unittest`（覆盖空文件、缺 `bench complete`、错板、错固件角色、缺指标、重复指标、`bad_seq!=0`、重放错误等）在 Python 3.9 与 3.12 均通过。
