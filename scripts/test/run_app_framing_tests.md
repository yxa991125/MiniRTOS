# run_app_framing_tests.ps1

可选参数-ReferenceBuildMeta指定实际protected-reference构建回执，用于正式smoke的role11设备前预检/串口构造stub边界及role7混用拒绝。纯解析/编排覆盖两种模式：相同八场景和192/193边界，旧模式CNC错误为ERR cnc，参考模式为ERR unsupported；计划/结果保留模式，不冒充固件执行或硬件隔离。

离线验证正常保护 APP 组帧验收器，不打开串口、不调用探针、不执行固件。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_app_framing_tests.ps1 -BuildMeta runs/build/<passed-protected-app>/build_meta.json
```

输入为实际 role7 成功构建回执，供真实 smoke CLI 的镜像预检使用；设备构造点由明确 stub 拦截。覆盖固定八场景的字节/边界、精确有序回复、诊断独立顺序、重复/错误/无终止LF、严格输出字符、背景不冒充结果，以及完整编排的成功/写失败/重复/缺回复、超时恢复与失败停止。串口 double 仅验证测试工具，不代表生产 RX 或真实硬件通过。

结果与当前源码快照保存到 runs/app-framing-tests/。测试失败的旧目录保留。硬件入口仍为 run_app_smoke.ps1 的显式 FramingValidation；范围和固定合同见 docs/dev/MPU_APP_FRAMING_VALIDATION_v1.md。

套件还检查独立 `MaxLineValidation`：两保护模式的一条合法192 B输入、零预期丢行、不同结果协议/文件、成功与写失败/重复/缺回复/安静窗口超时、拒绝覆盖及不重试。实际CLI检查可信/计时模式、缺回执及与全组帧模式混用在设备前拒绝；正确普通参考配置只到串口构造stub，不打开端口。最大合法行通过不冒充八场景组帧、完整资源或实机通过。
