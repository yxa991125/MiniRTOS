# Rule-based 板卡规格校验器

`validate_board_specs.ps1` 是修正后多板快速扩展方案的轻量实现。它读取人工维护的板卡事实，并与当前驱动 CortexOS 构建的文件交叉校验。

## 校验内容

- `scripts/config/board_specs.json` 中每个受支持板卡都有一条规格记录。
- 每条 board spec 包含 `chip`、`target`、`memory`、`runner`、`AppUart`、`controls` 和 `capabilities`。
- 外部设备链路是显式可选能力，不默认假设每块板都有 CNC/direct external UART。
- `scripts/config/board_profiles.json` 与 board spec 一致。
- `memory/<board>.x` 与 board spec 中的 FLASH/RAM 布局一致。
- `Cargo.toml`、`src/bsp/mod.rs` 和 `src/bsp/<module>.rs` 中存在对应挂接点。

## 不做什么

- 不读取手册或 PDF。
- 不生成完整 BSP。
- 不强行重写 Cargo feature、BSP router 或 memory script。
- 不声明硬件验证通过。

## 用法

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/validate_board_specs.ps1
```

输出 JSON 校验报告和派生测试清单：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/validate_board_specs.ps1 -EmitReport
```

只输出派生测试清单：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/validate_board_specs.ps1 -EmitManifest
```

只校验指定板卡：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/validate_board_specs.ps1 -Board c63a
```

`board_test_manifest.json` 是从板卡 capabilities 派生出的建议验证矩阵。标记为 `hardware_required` 的条目不会由本校验器执行，仍需要人工确认端口、probe 和安全条件。

## 新板起步

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/new_board_spec_template.ps1 `
  -Name my-board `
  -Chip STM32F103RC `
  -FlashLength 256K `
  -RamLength 48K
```

请先人工检查生成的草案，再复制到 `scripts/config/board_specs.json`。

完整本地门禁：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/check_board_onboarding.ps1
```
