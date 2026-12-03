# 严格启动横幅的字节诊断

## 本批结论

同一普通 D459 在既有19份今日串口记录中，六次严格复位启动有三次通过、三次带NUL前缀失败。
部分旧记录在复位前已有NUL，不能仅凭启动行把它归因于MPU、任务越界或横幅格式化。
本批只做一次原始字节诊断，未复现NUL；没有把旧失败改判，也没有宣布问题已解决。

## 有限诊断

在既有 `run_app_smoke.ps1` 增加显式 `-StartupByteDiagnostic`：
仅接纳精确D459、F411/COM6/同一ST-Link，要求原严格横幅与复位，禁止烧录和其他负载模式。
复用原有 `SerialPort.Read` 字节采集器，旧epoch排空后、复位前启用；保留base64原块及LF解析行，
不剥除NUL、不改横幅匹配，不以该模式签普通协议通过。默认仍使用原ReadLine路径。
调用示例：

```powershell
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File scripts/test/run_app_smoke.ps1 `
  -Board f411-nucleo -Port COM6 -Mode protected-reference `
  -BuildMeta runs/build/20261112_164123_ae2219_f411-nucleo_release_protected-reference/build_meta.json `
  -Probe 0483:374b:02290191523200213638414B `
  -StartupByteDiagnostic -ResetBeforeCapture -RequireBootBanner
```

主机字节不等于UART线电平或位时序；这个入口不测物理时延。
候选ELF及156项编译来源匹配，生产代码未改；横幅源码按 `bytes[..used]` 发送，
没有找到主动添加前导NUL的逻辑。PA2切换AF7早于USART初始化是待考察窗口，不是已证实原因。

## 结果

- 新入口10项、精确准入3项、既有字节器8项共21检查通过，包括默认ReadLine、NUL原样保存/严格拒绝及提前拒绝混配。初版测试的PowerShell原生命令stderr处理错误保留，修正仅发生在测试脚本。
- 实机 `runs/smoke/20261113_185931_0d9b48_f411-nucleo/`：一次软件复位、零烧录、零重试，首块132 B以干净横幅开头，累计51块394 B、11行，NUL为0。
- 余下9 B是原始已记录的 `TASK pid=` 未完成行，不丢弃或补造换行。每个完成行与此前块逐字节一致；七个损坏/缺失/重复/误报副本均拒绝。
- 严格横幅及诊断五命令成功，`diagnostic_only=true`、`protocol_passed=false` 保持；未因此转签旧HIL恢复失败。
- 共享入口改变后单独执行一次默认回归 `runs/smoke/20261113_190225_e7914f_f411-nucleo/`：无复位、无烧录，五命令通过，不启用字节器。当前板上普通D459运行。

## 证据与接续

索引 `runs/mpu-startup-byte-diagnostic/20261113-v1/`。`before.json`保存既有19份记录索引和工具前像，
`admission.json`保存编译来源与21检查，`review.json`保存原始块/行/尾部对应。
旧封存文件不变；其输入清单中的共享smoke脚本已变化，应使用当时工具快照复现，
不能说旧工具输入仍全部匹配当前工作树。

NUL原因仍未证明；本次按单次停止，不循环复位补现。后续若原验收自然复现，再保留完整现场。
主线回到完整服务处理成本和物理时基。冻结Goal、端点和100 us/100 us/20 ms门槛不变，
没有新固件构建、QEMU或长稳。必选关闭率仍为18/24（75%）。
