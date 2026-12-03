# run_app_image_tests.ps1

## 范围

离线检查 smoke/soak 的镜像来源预检，不打开设备、不烧录、不复位，不执行串口协议或验证硬件隔离。

复用 `board_profiles.ps1`、现有 ELF 身份解析器与共享 `app_test_image.ps1`。原生固件和生产服务不由本脚本修改或构建。

## 执行

在仓库根目录执行，三个输入均须是实际存在的归档构建证据：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_app_image_tests.ps1 -BuildMatrix runs/mpu-experimental-app/20261027-v1/build-matrix.json -ProbeBuildMeta runs/build/20261026_112406_4a7822_f411-nucleo_release_mpu-probe/build_meta.json -AuditBuildMeta runs/build/20261027_145701_e9ce71_f411-nucleo_release_mpu-entry-layout/build_meta.json
```

- `BuildMatrix`：正常保护双 profile、五板可信 APP、Bench 的成功构建目录及 ELF 哈希；也可加入独立测量双profile，构成11镜像矩阵。测量镜像作为错误用途控制，不能被正常APP预检接收。
- 矩阵加入protected-reference双profile时，额外执行role11实际ELF正向、旧role7/其他用途互拒、原失败回执/哈希/来源清单变体，以及两个正式CLI的串口/正式烧录stub边界、零重试和FullHealth前置。未提供的模式/板型不算已执行覆盖。
- `ProbeBuildMeta/AuditBuildMeta`：实际专用 probe 和只链接审计镜像，用于改名/伪造回执的拒绝控制，不用于运行。
- 缺少输入或断言失败时退出非零；`completed=false` 不能作为全套通过。
- 检查标识保持唯一：reference 的不支持平台检查使用 `unsupported-platform`，回执板型篡改检查保留 `wrong-board`；两类条件均保留，不能以相同名称掩盖缺失或重复回执。

## 断言与边界

- 正向纯预检：成功回执、实际 ELF 身份、可信显式镜像和无本地 ELF 的默认串口-only 路径；字节一致副本、归档复制、lease 阻止写入及释放。
- 反向：缺/失败/不完整回执、错误板/target/profile/feature/Chip、类型错误、错误哈希/路径/源清单、镜像与回执不符；真实 APP/Bench/probe/审计/测量镜像即使改名并重填哈希也由 ELF 身份拒绝；测量控制同时进入两个实际CLI的设备前拒绝检查。
- CLI 子进程执行实际 smoke/soak。`New-Object SerialPort`、`powershell`、`probe-rs` 和进程启动由明确 stub 阻止，PATH 不暴露探针工具。语法检查拒绝不受 stub 覆盖的直接 SerialPort 构造。
- 正向 CLI 故意在首次设备动作处失败，检查该边界和镜像参数，而不是伪造串口 PASS。保护烧录边界必须指向正式 `flash_board.ps1` 和本次复制的 ELF；负向不得触及任何设备 stub。
- 身份/回执不是密码学认证；源清单保留历史来源哈希，不声称已经重建或验证全部源文件内容。无本地烧录也不证明板上镜像。

## 产物

`runs/app-image-tests/<timestamp>-<suffix>/` 保存结果、各 CLI 的命令/stdout/stderr/设备阻止点、坏输入、正向复制、实际镜像/回执引用与哈希、测试源码快照。CLI 的未完成 smoke/soak 目录保留原样，没有协议通过结果。

本测试不替代 QEMU/H、真实 APP/Fake Bridge、完整 PSP/MSP 资源、每类竞争至少 10000 次或 F411 时延、watchdog、故障和一小时负载验收。
