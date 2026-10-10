# Rule-based 板卡接入

## 定位

多板快速扩展当前是 CortexOS RTOS 工程主线的支撑任务，不是独立 Agent 生成研究主线。

当前只保留轻量 rule-based 层：

- `scripts/config/board_specs.json`：人工维护的板卡事实。
- `scripts/board/new_board_spec_template.ps1`：生成新板 board spec 草案。
- `scripts/board/generate_board_artifact_drafts.ps1`：从 board spec 生成 memory/profile/Cargo/BSP router 草案。
- `scripts/board/validate_board_specs.ps1`：确定性校验。
- `scripts/board/check_board_onboarding.ps1`：本地门禁编排。

当前阶段不做：

- 手册/PDF intake agent。
- GUI/TUI。
- 完整 BSP 自动生成。
- 自动驱动生成。
- HIL benchmark 框架声明。

## 当前边界

校验器会检查 board spec、现有 board profile、memory script、Cargo feature、BSP router 和 BSP 模块文件之间的一致性。它也会显式区分外部设备链路能力，避免把所有板卡都默认视为 CNC-capable。

`CncUart` 在当前 spec 中表示可选 external-link UART。某些板卡可以只支持通过 `AppUart` 走 PC bridge transport，而不支持 MCU 直连外部设备。

`generate_board_artifact_drafts.ps1` 只生成草案和建议，不会强行改写正式文件。它适合作为新板接入时的人工 checklist 和差异检查材料。

`check_board_onboarding.ps1` 将上述步骤包成单一本地门禁：先校验 spec，再可选生成 artifact drafts，最后执行 BoardSpec 派生的 compile-only 回归，并默认禁用 smoke。

## 当前样本

- `f411-nucleo`
- `f407vet6-c63a`
- `f303vct6-generic`
- `f103c8-bluepill`：compile-only 低资源 profile，当前没有 C8T6 实板验证记录。
- `f103rct6-generic`

这些样本基于当前仓库状态。校验通过不等同于新硬件验证通过。

F303 的完整接入过程记录在 [多板扩展教程](./多板扩展教程.md)。
当前 F303 结论是：board spec / build / smoke 已通过，`60s soak` 干净通过，`5min soak` 全命令通过但仍有少量可恢复 retry；PWM 已由用户确认通过，LED 物理行为仍需人工或仪器复核。

## 常用命令

校验 board spec：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/validate_board_specs.ps1
```

输出校验报告和测试清单：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/validate_board_specs.ps1 -EmitReport
```

从 board spec 派生 compile-only 回归：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_multiboard_regression.ps1 -BuildMatrixSource BoardSpec -SkipSmoke
```

单一本地门禁：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/check_board_onboarding.ps1
```

只检查指定板卡：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/check_board_onboarding.ps1 -Board c63a
```

在门禁中生成接入产物草案：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/check_board_onboarding.ps1 -EmitArtifactDrafts
```

生成新板 spec 草案：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/new_board_spec_template.ps1 `
  -Name my-f103-board `
  -Chip STM32F103RC `
  -FlashLength 256K `
  -RamLength 48K
```

从相似板卡克隆草案：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/new_board_spec_template.ps1 `
  -Name my-f103-variant `
  -FromExistingBoard f103rct6-generic `
  -FlashLength 256K `
  -RamLength 48K
```

`-FromExistingBoard` 支持 board profile alias，例如 `c63a`。

从草案生成接入产物草案：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/generate_board_artifact_drafts.ps1 `
  -SpecPath runs/board_onboarding/templates/my-f103-variant.board_spec.template.json
```

## 后续方向

Agent-generated bottom-layer artifacts 仍可作为远期研究方向，但前提是项目积累足够多真实板卡数据、失败样本、HIL 运行结果和多板回归历史。

当前阶段，rule-based 工具只用于提升 CortexOS 板级支持的工程可维护性。
