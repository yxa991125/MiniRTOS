# `serial_io_test.ps1` 使用说明

## 1. 脚本目的
- 打开指定串口，直接和板子做手工交互。
- 可选在打开串口后执行一次 `probe-rs reset`，方便抓启动 banner。
- 支持单条命令模式和交互模式。

## 2. 常用命令

### F103 一键打开交互串口
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/serial_io_test.ps1 -Board f103rct6-generic -Port COM19 -Probe 0483:3748: -ResetTarget
```

说明：
- 默认波特率取 `board profile`，当前 `f103rct6-generic` 为 `19200`
- 打开串口后会先执行一次 `probe-rs reset`
- 之后可直接输入 `PING`、`STAT`、`LED TOGGLE`、`PWM 50`

### 单条命令模式
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/serial_io_test.ps1 -Board f103rct6-generic -Port COM19 -Probe 0483:3748: -ResetTarget -Command PING
```

### F411 交互串口
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/serial_io_test.ps1 -Board f411-nucleo -Port COM6 -Probe 0483:374b:02290191523200213638414B -ResetTarget
```

## 3. 参数说明
| 参数 | 说明 |
|---|---|
| `-Port` | 串口号，例如 `COM19` |
| `-Board` | 板 profile，默认 `f103rct6-generic` |
| `-Baud` | 串口波特率；不传则使用 `board profile` 默认值 |
| `-Chip` | `probe-rs reset` 使用的芯片型号；不传则取 `board profile` |
| `-Probe` | 多探针环境下显式指定 `probe-rs --probe` |
| `-Speed` | `probe-rs reset` 速度，默认 `100` |
| `-ReadTimeoutMs` | 串口单次读超时 |
| `-StartupWindowMs` | 打开串口后的启动日志观察窗口 |
| `-DrainWindowMs` | 每次发命令后的回显读取窗口 |
| `-Command` | 单条命令模式 |
| `-ResetTarget` | 打开串口后执行一次 `probe-rs reset` |

## 4. 说明
- `probe-rs` 只负责 `reset/download`，不负责 UART 终端本身。
- 这个脚本里的串口读写仍然基于 `System.IO.Ports.SerialPort`。
