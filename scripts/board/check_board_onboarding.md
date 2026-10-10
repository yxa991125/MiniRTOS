# 板卡接入本地门禁

`check_board_onboarding.ps1` 是轻量 rule-based 板卡接入流程的本地门禁入口。它会先做确定性的元数据校验，再按 `scripts/config/board_specs.json` 派生 compile-only 多板回归。

该脚本不会执行 smoke、不会烧录硬件、不会解析手册，也不会自动生成完整 BSP。

## 默认门禁

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/check_board_onboarding.ps1
```

默认执行：

1. `scripts/board/validate_board_specs.ps1`
2. 跳过 artifact draft 生成
3. `scripts/test/run_multiboard_regression.ps1 -BuildMatrixSource BoardSpec -SkipSmoke`

## 只检查指定板卡

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/check_board_onboarding.ps1 -Board c63a
```

`-Board` 可重复传入，也可用逗号或分号分隔。该参数同时作用于 spec 校验、artifact draft 生成和 BoardSpec 派生的 compile-only 回归。

## 输出校验报告

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/check_board_onboarding.ps1 -EmitValidationReport
```

## 生成接入产物草案

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/check_board_onboarding.ps1 -EmitArtifactDrafts
```

启用后会在本次 gate 输出目录下生成：

- `memory.<board>.x`
- `board_profile_entry.json`
- `cargo_feature_suggestion.txt`
- `bsp_router_suggestion.rs`
- `bsp_scaffold_note.md`

这些文件只作为草案和人工接入参考，不会写入正式配置。

## 可选构建项

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/check_board_onboarding.ps1 -IncludeOptionalBuilds
```

当 board spec 声明支持 `bench` 或 `uart-probe` 时，该参数会追加对应 compile-only 构建。

## 只跑 metadata

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/check_board_onboarding.ps1 -SkipRegression -EmitValidationReport
```

## 输出目录

结果写入：

```text
runs/board_onboarding/checks/<timestamp>_pid<PID>/
```

通过该门禁只代表元数据与 compile-only 构建链路一致，不代表硬件 smoke、真实 CNC、LED/PWM 物理行为或外部设备链路已经验证。
