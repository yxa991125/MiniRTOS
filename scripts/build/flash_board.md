# flash_board.ps1

## 用途
- 仅做按板烧录与复位。
- 不做构建，不做串口烟雾验证。

## 当前支持
- `f411-nucleo`
- `f407vet6-c63a`
- `f303vct6-generic`
- `f103c8-bluepill`
- `f103rct6-generic`（独立 `board-f103rct6-generic` profile，芯片按 `STM32F103RC` 处理）

## 参数
- `-Speed 0`：不预先指定 SWD 频率，采用探针默认连接流程；用于某些旧 ST-Link 固件在调试模式建立前拒绝调频的情况。原默认 `100` kHz 保留。此选项不是零频率，也不会绕过芯片校验或擦除保护。
- `-Board`：板型名称
- `-Image`：待烧录镜像路径
- `-Speed`：SWD 速度，默认 `100`
- `-Probe`：可选，指定 `probe-rs --probe`（多探针场景建议显式指定）
- `-ResetAfter`：烧录后执行一次 `probe-rs reset`
- `-SkipVerify`：跳过 `--verify`
- `-AllowLegacyImage`：仅对没有身份节的历史合法ELF显式启用未验证身份兼容；不能绕过新身份错误、板型不匹配或旧/新链接审计拒绝。

## 典型命令
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/flash_board.ps1 -Board f411-nucleo -Image target/thumbv7em-none-eabihf/release/CortexOS -ResetAfter
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/flash_board.ps1 -Board f103c8-bluepill -Image target/thumbv7m-none-eabi/release/CortexOS -ResetAfter
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/flash_board.ps1 -Board f103rct6-generic -Image target/thumbv7m-none-eabi/release/CortexOS -ResetAfter
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/flash_board.ps1 -Board f103rct6-generic -Image target/thumbv7m-none-eabi/release/CortexOS -Probe 0483:3748 -ResetAfter
```

## 输出
- `runs/flash/<timestamp>_<board>/flash.log`
- `runs/flash/<timestamp>_<board>/flash_meta.json`

## 说明
- 板配置来自 `scripts/config/board_profiles.json`。
- `mpu-layout` 与 `mpu-entry-layout` 只链接审计产物均禁止烧录。入口在创建烧录目录或调用探针之前，检查镜像中的 `CORTEXOS_LINK_AUDIT_ONLY_V1` 标记并报错；复制、改名或丢失旁挂元数据不解除此限制。它是防止误烧的工具约束，不是签名/反篡改保证。
- 缺少该标记不代表镜像已验收、板型匹配或取得烧录授权；仍须核对候选身份、哈希、实际连接及当次安全确认。验证拒绝逻辑时只使用路径已确认的无硬件 stub，不用真实探针做正向对照。
- 新ELF同时检查独立32 B身份：ELF结构/只读加载、板型/用途/变体和可运行标志；检查在创建烧录目录或调用探针前完成，复制或改名不能绕过。缺失身份默认拒绝，只有显式历史兼容才警告继续；`-SkipVerify`不跳过身份检查。
- 检查至下载/可选复位期间持有只读共享文件句柄，避免源镜像被并发覆盖；flash_meta记录实际SHA-256、解码身份及legacy标志。该记录未认证，不抵抗主动改镜像或工具，不证明实际板型、烧录成功或保护APP验收，见[固件身份契约](../../docs/dev/FIRMWARE_IDENTITY_v1.md)。
