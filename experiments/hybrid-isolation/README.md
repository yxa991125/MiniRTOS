# CortexOS 混合隔离实验启动包

适用于 2026-12-16 推进方案。所有表格初始为空或标注为未执行。材料用于准备实验，尚未生成任何 CortexOS 固件或板测结果。离线检查使用 Python 3.9+ 标准库，不联网、不操作串口或探针，也不改写被检查的文件。

## 1. 确认依据

在本目录执行 `python check.py` 可核对 45 条向量的格式并打印文件 SHA-256。向量按原始字节计算摘要，LF 和 CRLF 的摘要不同；回放时必须使用同一份文件。

在本目录执行 `python check.py --source ../..`，对照冻结的 main 基线 `b38de9377c12b47edf994e20bcb2913f8c9f604d`（`b38de93`）核对 `source_watch.json` 中的 19 个文件。源码摘要按 UTF-8、去除文件开头 BOM、换行转为 LF 计算。文件缺失或变更时列出路径并返回 1，不沿用基线预算。另用 `git rev-parse HEAD` 和 `git status --short` 确认整库。

匹配后从 `crates/cortexos-types/src/config.rs` 读取消息池、通道、RPC 和服务对象上限，从 `rpc.rs` 和 `message.rs` 读取头大小（接收请求需 204 B，回复需 24 B）。按两个应用的字面量 `ChannelSpec` 计算逻辑容量：

| 方案 | 槽数 / 载荷字节 | 生产池 28 / 9824 |
| --- | --- | --- |
| `bench` | 11 / 2592 | 通过 |
| `bench_with_parser` | 14 / 2992 | 通过 |
| `reference` | 28 / 9824 | 刚好用满 |
| `reference_with_parser` | 31 / 10224 | **超出 +3 slots / +400 B**，仅适合 fixture/exp 池 37 / 11552 |

退出码 0 表示完成基线核对，**不表示参考应用可直接增加解析器**。`message-fixture` 是测试配置，不是生产固件预算。演算保留 M5，基准新增 8/9（不启用占用槽 8 的 `trace-counters`），参考应用新增 12/13，均假设一个客户端、请求深度 2、回复深度 1、请求 192 B、回复 16 B。仍需在目标工程核查启动事务、授权、静态 RAM、时限、链接结果和 MPU。

## 2. 让同一组输入经过四条路径

`parser_vectors.json` 的输入是直接交给 parse_command 的 UTF-8 内容，用十六进制表示。沿用原有向量和期望值，先经 `b38de93` 的原函数 D0 重新核准，差异由人复核，并将修订作为新版本存档。每条结果都要请被测路径独立计算。输入中的非 ASCII、制表符、空行可用于纯函数测试。真实 RX 会过滤部分字节、忽略空行，command_worker 也会先截获 CNC，不能把这些用例的纯函数返回值当作串口输出。LED 和 PWM 只回放分类，无设备调用。

D0 为未加适配器的原始函数。L 为独立安全 Rust 组件的同任务调用。W 在同任务内经过与 H 相同的消息编解码和校验。H 通过现有受保护任务 RPC 调用。原版 M5 只用于历史回归，不产生这些解析结果。Echo 在调用方按字节偏移和长度恢复，核对字节边界、UTF-8 和原行存活后输出 arg_hex。返回值规范见每项 expected，其余错误、超时另记，严禁将缺失结果补成成功。

每个二进制文件在功能回放阶段输出一个 UTF-8 JSON，再运行 `python check.py --replay results.json`。以下片段只展示必需字段，省略其他结果。binary_sha256 记录实际执行的 host 二进制或固件 ELF 的小写 SHA-256。vector_sha256 请使用脚本输出。检查器只检查摘要格式及回放内容，实际二进制身份另与构建日志比对。

```json
{
  "deployment": "H",
  "binary_sha256": "<64 位小写十六进制>",
  "vector_sha256": "<输入文件 SHA-256>",
  "results": [
    {"case_id":"P001","actual":{"tag":"Empty"}},
    {"case_id":"P003","actual":{"tag":"Ping"}}
  ]
}
```

检查器要求 45 个唯一 ID 一次各出现一遍，缺失、额外、重复或结果不符会失败。功能记录按 case_id 比对，时序和重复提交必须另查。只看见 MATCH 不能推导时延、权限、故障恢复或硬件隔离结论。性能跑使用独立压力输入，逐请求写原始记录。

### G1：P1 / P2 宿主回放与语言边界

在仓库根目录运行（D0 原文核验需要本地 Git 历史含 `b38de93`）：

```powershell
cargo test --manifest-path host_tests/Cargo.toml --release --bin parser_replay
python experiments/hybrid-isolation/boundary_check.py
python experiments/hybrid-isolation/replay.py
```

`replay.py` 从 Cargo 构建记录定位 Release 可执行文件，运行前后核对 SHA-256。三个部署使用同一二进制，故三个摘要相同。Rust 进程仅接收逐条长度和原始输入，不读取期望值；长度字节仅供宿主标准输入分帧，不进入 W 载荷。脚本生成并检查 `replays/{d0,l,w}_host_replay.json`。此阶段不运行 H，不更改 G0 的 `source_watch.json`；提取解析器后，旧基线的源文件核对预期不再匹配。

V1 的 tag 1 至 9 依次为 Ping、Echo、Led、Pwm、Stat、Empty、Unknown、InvalidLed、InvalidPwm；LED 值 1 至 3 依次为 On、Off、Toggle。请求 ID 在同一调用会话内单调分配，不回绕复用；更换会话前须清空迟到回复。解码只验证结构、关联和字节边界，不重新判定命令语义。

`boundary_check.py` 审计两个库的完整声明依赖，按 Cargo 实际生成的解析器 rlib 编译宿主样例并核对诊断码。拒绝 unsafe 来自样例自身的 forbid（依赖库的 lint 不传递），设备访问正对照仅改变字段可见性。这些检查不证明 MPU 隔离。

## 3. 离线核对 protected-bench 日志

在本目录执行，日志路径换成对应板卡的实际记录：

```powershell
python check.py --check-bench-logs "C:\runs\f411\run_01.log" --board f411
python check.py --check-bench-logs "C:\runs\f303" --board f303 --legacy-collector ../../scripts/bench/collect_release_bench.ps1
python -B -m unittest -v test_check.py
```

`--board` 必填。每个文件只含一次启动，目录只检查本层全部 `run_*.log`。核对启动标识和 CPU（F411 84 MHz；F303 72 MHz 且有 `board=f303-discovery`）、`bench:clock_ratio`、`bench:clocks`、21 个不重复的周期指标和末尾的 `bench complete`。要求计数为正、均值和成对的分位数有序且在范围内、`m4_tim2_irq_entry` 的 `bad_seq=0`。没有文件、任一记录不合格或出现额外的 `bench:` 行均返回 1。只接受基线 `app-protected-bench` 格式，不接受 trace 扩展、`app-protected-ref` 或 `app-bench`。日志格式不能证明镜像身份，另核对构建记录和 ELF 摘要。

`--legacy-collector` 只读取脚本中的 `$metricRegex`，不执行 PowerShell。旧格式要求 `cy/\d+us`，而受保护基准只输出 `cy`，预期匹配 0 行，非零需复核。`test_check.py` 使用临时合成日志和回放结果测试命令行，不产生板测证据。

## 4. 记录实验

- `gates.csv` 为里程碑检查表。状态使用未执行、通过、失败、条件不适用或阻塞。后两种写出原因。
- `runs.csv` 每个启动批次一行。block_id 关联同一试验条件的 L、W、H。部署模式、调优开关、板卡、工具链、时钟、镜像、输入和原始日志均需绑定。无业务门槛用 NA，零仅表示实际测得的零。
- `observations.csv` 每个请求一行。单次事件字段以 0/1 标记，没有信息时留空。tick_start 与 tick_end 记同一计时器的原始计数，另存计数器频率、位宽与换算约定。elapsed_cycles 以 CPU 周期计，超时样本单独记账。跨域 request_id 必须能追踪提交与迟到。trace_lost 非零时保留数据并禁止阶段归因。
- `memory.csv` 每个链接产物一行。ram_reserved_total_bytes 取物理区间并集。栈、guard 已含在 arena 时不得再次相加。extra_access_set 逐项列出相对权限清单额外可访问的对象或字节范围。
- `findings.csv` 每个现象一行。证据等级用 E0 假设、E1 可复现、E2 已归因、E3 独立验证、E4 形成候选课题。每行记录可以推翻当前解释的条件。

若只准备做方案 A，可以直接使用 source_watch、memory 和 findings，并保留原固件基线。

## 5. 预登记与基线命令

在采数前复制 `preregister.md` 填写业务约束、最小有意义差异、不可改变的性质和推翻原解释的条件。见 [baseline_commands.md](baseline_commands.md) 中 `f411-nucleo` 和 `f303-discovery` 的 `protected-bench`、`protected-reference` 构建及回归命令。
