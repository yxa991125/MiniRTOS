# N21 真实参考 APP 集成验收

## 结论

冻结 N21 的首版四任务参考配置条款通过，N21 关闭。必选关闭数为 **18/24，75%**。
本批新增测试夹具、正式入口及输出检查器，生产实现、普通双 profile 固件和两份冻结文档保持不变。

| 条款 | 依据 |
|---|---|
| 共享真实业务及服务源码 | QEMU 直接编译生产 command/RX/TX/health worker、ServiceIo、参考启动、内核、SVC/PendSV；仅替换 UART、控制及 watchdog 设备 I/O |
| 正常、错误、容量与恢复 | 四次新 CPU 运行均先完成原有 17 步协议、23 条可靠回复；192/193 B、分片、合并输入、错误及恢复结合已签收 N15 |
| 实际 APP 的 RPC 迟到回复 | 命令和健康客户端分别经历真实超时、RX 迟到回复被拒及新请求成功；Debug/Release、normal/pending 四格覆盖 |
| 日志、背压与任务并发 | 复核原四任务十窗口压力的双 profile 四份 CPU 回执；生产 worker、通道、等待、调度及压力夹具有效源码不变，沿用 N12 日志条款 |
| 真实 MPU 多任务执行 | 每次 SVC 核对实际 CONTROL、登记 PSP、MPU region 与未使用 bank；普通装配依据 N17，测试模式不启用 prototype dispatch |

## 定向刺激

既有四任务压力记录的客户端未知和服务端迟到计数均为零，因此新增显式、独占的 `ReferenceRpcLate` 模式。

四个生产任务完成原协议基线后，可信夹具在 RX 的一次真实 `RpcAccept` 完成之后、返回线程之前，调用生产调度器休眠 RX 130 个逻辑 ms。命令和健康客户端各执行一次该刺激。客户端仍使用生产 100 ms 回复等待，RX 恢复后由真实业务代码处理持有的请求并提交迟到回复。没有改写请求、回复、返回值或异常帧，也没有增加任务。

随后确认命令输出一次未知 STAT、一次完整新 STAT 和一个 ECHO；健康输出一次未知统计和后续有效统计。两次 STAT 均含五个唯一任务行。收尾确认四角色持续 SVC、心跳、休眠和切换，队列清空、复制缓冲清零、剩余两条正常接收等待，等待终态计数守恒。

## 执行结果

| Profile / 选择 | CPU 目录 | 客户端结果 |
|---|---|---|
| Debug / normal | `runs/qemu-mpu/20261111-055659-9aeaf9` | 命令与健康各一次 Unknown、Stale、新请求成功；原 runner FAIL 保留，修正检查器后原始输出重放通过 |
| Debug / pending | `runs/qemu-mpu/20261111-055933-15280b` | 同上，正式 runner 通过；ELF 与上一格完全相同 |
| Release / normal、pending | `runs/qemu-mpu/20261111-060031-3b963f` | 两格正式 runner 通过 |

四格均在延续阶段 10000 个逻辑 tick 完成；服务端迟到回复与实际接受相隔 130 tick。命令的请求 ID 为 3、4，健康为 5、6，旧请求未被当成新请求。每次 CPU 的主机执行上限为 300 秒，无自动重试。

首个 runner FAIL 来自输出检查器错误要求未知统计仍有 `cmd_drop=0`；实际生产格式同时输出 `line_drop=unknown cmd_drop=unknown`。对照任务侧格式化实现修正检查器，并增加未知伪装零及新结果伪装未知的拒绝用例。原 CPU 已完整退出，直接复用其原始输出；之后只运行尚未执行的三个 CPU 选择，不覆盖或重跑第一格。

- 完整宿主 **698 项通过**，来源 202 项，含新增 8 项回执状态机测试。
- 输出与独占入口 **110 项控制通过**。
- 新四格及原四格压力共 **8 份实际 CPU 输出重放通过**；**66 个损坏或错类回执拒绝**。
- 普通 Release `43E00BF4...`、Debug `B50F1EC8...` 各 156 项编译来源一致，没有新普通固件构建或设备操作。
- 原压力测试设备文件两处差异仅为未启用的 preflight 条件扩展，精确原件与有效文本已对照；旧日志和固件哈希未替换为当前值。

## 复验入口

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_host_tests.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_reference_rpc_late_output_tests.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case reference-app -ReferenceRpcLate -ClockMode instruction -TimeoutSeconds 300
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_qemu_mpu.ps1 -Case reference-app -ReferenceRpcLate -ClockMode instruction -TimeoutSeconds 300 -Release
```

默认每个 profile 运行 normal/pending；仅补未执行选择时可显式指定 `-ReferenceRpcLateIndex 0` 或 `1`。
所有统计采用功能性逻辑时钟，物理时延继续由 N22 验收。N03、N13、N16、N22、N24、N25 保持开放，CNC/Fake Bridge 仍为可选。

证据与来源清单：`runs/mpu-n21-reference-integration/20261111-v1/acceptance.json`、同目录 `closeout.json`。
