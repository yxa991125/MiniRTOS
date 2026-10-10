# 新板 board spec 草案生成器

`new_board_spec_template.ps1` 用于生成单个新板的 board spec 草案，供人工检查后再并入 `scripts/config/board_specs.json`。

它不会自动追加到 `board_specs.json`，也不会生成 BSP、memory、Cargo feature 或 BSP router 文件。

## 最小用法

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/new_board_spec_template.ps1 `
  -Name my-f103-board `
  -Chip STM32F103RC `
  -FlashLength 256K `
  -RamLength 48K
```

默认输出位置：

```text
runs/board_onboarding/templates/
```

## 已知板级资源时

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/new_board_spec_template.ps1 `
  -Name my-f103-board `
  -Chip STM32F103RC `
  -FlashLength 256K `
  -RamLength 48K `
  -AppUartInstance USART1 `
  -AppUartTx PA9 `
  -AppUartRx PA10 `
  -AppUartBaud 115200 `
  -LedPin PC13 `
  -LedActive low `
  -PwmTimer TIM1 `
  -PwmChannel 1 `
  -PwmPin PA8
```

只有在该板确实分配了直连外部设备的 UART 时，才使用 `-ExternalLinkSupported`。PC bridge transport 只需要 `AppUart`。

## 从相似板卡克隆

如果新板与现有板卡资源接近，可以用 `-FromExistingBoard` 先克隆草案，再覆盖少数字段：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/new_board_spec_template.ps1 `
  -Name my-f103-variant `
  -FromExistingBoard f103rct6-generic `
  -Chip STM32F103RC `
  -FlashLength 256K `
  -RamLength 48K
```

未显式传入的字段会沿用源板；显式传入的字段会覆盖源板。输出仍然只是草案，必须人工核对后才能复制进 `board_specs.json`。

`-FromExistingBoard` 支持 `scripts/config/board_profiles.json` 中的别名，例如：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/new_board_spec_template.ps1 `
  -Name my-c63a-variant `
  -FromExistingBoard c63a `
  -FlashLength 512K `
  -RamLength 128K
```

如果源板有直连外部设备 UART，而新板没有，可以加：

```powershell
-DisableExternalLink
```

如果需要调整 capability：

```powershell
-SupportsBench
-DisableBench
-SupportsUartProbe
-DisableUartProbe
```

## 推荐流程

1. 生成草案。
2. 替换占位符，并根据板卡手册/原理图核对字段。
3. 将确认后的对象复制进 `scripts/config/board_specs.json`。
4. 手工补齐当前项目仍需要的 profile、memory、Cargo feature、BSP router 和 BSP 文件。
5. 运行 `scripts/board/check_board_onboarding.ps1 -EmitArtifactDrafts`。
