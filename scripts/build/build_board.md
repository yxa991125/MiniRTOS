# build_board.ps1

## 用途
- 仅做按板 compile-only 构建。
- 不负责烧录，不负责串口验证。

## 当前支持
- `f411-nucleo`
- `f103c8-bluepill`
- `f103rct6-generic`

## 参数
- `-Board`：板型名称，当前支持 `f411-nucleo` / `f103c8-bluepill` / `f103rct6-generic`
- `-Profile`：`debug` 或 `release`
- `-Mode`：`app` / `bench` / `uart-probe`

## 典型命令
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile debug -Mode app
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode bench
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f103c8-bluepill -Profile release -Mode app
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f103rct6-generic -Profile release -Mode app
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f103rct6-generic -Profile release -Mode uart-probe
```

## 输出
- `runs/build/<timestamp>_<board>_<profile>_<mode>/build.log`
- `runs/build/<timestamp>_<board>_<profile>_<mode>/build_meta.json`

## 说明
- 脚本会显式使用 `--no-default-features --features board-*`。
- `f103rct6-generic` 使用独立 `board-f103rct6-generic` feature 和 `48K RAM` 链接脚本。
- `f103c8-bluepill` 继续使用保守 `64K Flash / 20K RAM` profile，不承诺承载完整 CNC sender runtime。
- 板配置来自 `scripts/config/board_profiles.json`，新增板型时优先更新该文件。

