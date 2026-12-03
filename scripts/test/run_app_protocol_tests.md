# run_app_protocol_tests.ps1

离线验证严格串口行、PC Fake Bridge FIFO 完成协议及实际 bridge CLI 的设备前边界，不打开串口、复位、烧录或执行固件。

共享串口层另覆盖protected-reference的原样空格/控制字节拒绝、192字节合法发送及193字节/注入换行零写入。CNC专属部分仍是可选兼容回归，不将其通过作为参考配置已执行的业务证明。

启动准入控制保留原始NUL前缀而不伪造横幅，验证一次性随机ECHO/旧回复不匹配、关闭后不能再隔离坏行，以及正式命令接收函数中不存在启动隔离调用。此边界只处理请求前的未同步流，不放宽业务、组帧或健康记录。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_app_protocol_tests.ps1 -BuildMeta runs/build/<protected-app-build>/build_meta.json -TrustedBuildMeta runs/build/<trusted-app-build>/build_meta.json
```

必须提供真实归档成功构建；测试复用 ELF 身份预检。保留原61项的损坏行/原样记录、写入失败、CNC RX/命令ACK、三行快照/截止/有界/未知完成和可信兼容；当前扩展102项、19绑定源，另含持久writer内容/刷新/清理、有界夹具、明确业务拒绝、容量及控制CLI前置。以当次结果为准，不计102次固件执行。

容量扩展另调用已安装rustc，为宿主目标编译 `bridge_capacity_fixture.rs`：直接复用现有QEMU容量生成器，并调用生产G-code预处理检查每条，导出 `capacity-lines.json`/`capacity-bytes.json`。这是纯夹具生成，不执行固件或模拟MPU。扩展检查有界夹具/lease、顺序/字节守恒、明确业务拒绝令牌和容量CLI的保护/Fake-only/固定负载门槛；旧61项仍保留，实际项数以当次结果及消费源为准。

CLI 子进程通过明确设备/命令 stub 和受限 PATH 拒绝硬件动作，正向只验证到首次设备构造边界。脚本化 Fake 记录不是固件或串口执行。`completed=false`、失败或无结果均不能签收全套通过。

控制扩展从既有 `bridge_program.rs` 导出 `capacity-control.json`，固定32行/2048字节，每行64字节。纯检查覆盖单在途peer、载荷/RT顺序、1000 ms截止拒绝、准确快照及累计错误计数；CLI检查保护/Fake-only、配对参数、夹具类型和固定负载。它们只验证主机工具，不替代正常固件的控制场景。

`runs/app-protocol-tests/<timestamp>-<suffix>/` 保存逐项结果、输入哈希/快照及各 CLI 命令/stdout/stderr/设备拒绝记录。正常 APP、完整协议/容量/健康、目标权限/资源/性能、分类竞争和长稳仍独立验收。未知完成只停止本次会话，尚无自动只读协调。
