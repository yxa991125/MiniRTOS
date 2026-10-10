# 板卡接入产物草案生成器

`generate_board_artifact_drafts.ps1` 从正式 board spec 或单个 board spec 草案生成接入产物草案。

它只写入 `runs/board_onboarding/artifact_drafts/` 或用户指定的 `-OutDir`，不会修改正式仓库配置。

## 生成内容

每块板会生成：

- `memory.<board>.x`
- `board_profile_entry.json`
- `cargo_feature_suggestion.txt`
- `bsp_router_suggestion.rs`
- `bsp_scaffold_note.md`

这些文件是草案或建议，不代表 BSP 已经完成，也不代表硬件验证通过。

## 从正式 board spec 生成

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/generate_board_artifact_drafts.ps1
```

## 只生成指定板卡

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/generate_board_artifact_drafts.ps1 -Board c63a
```

`-Board` 支持 `scripts/config/board_profiles.json` 中的别名。

## 从单个草案生成

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/generate_board_artifact_drafts.ps1 `
  -SpecPath runs/board_onboarding/templates/sample-f103-board.board_spec.template.json
```

## 指定输出目录

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/generate_board_artifact_drafts.ps1 `
  -Board f407vet6-c63a `
  -OutDir runs/board_onboarding/artifact_drafts/manual_check `
  -Force
```

## 边界

- 不生成完整 BSP。
- 不自动写入 `scripts/config/board_profiles.json`。
- 不自动写入 `Cargo.toml`。
- 不自动修改 `src/bsp/mod.rs`。
- 不执行 build、flash、smoke 或真实硬件验证。
