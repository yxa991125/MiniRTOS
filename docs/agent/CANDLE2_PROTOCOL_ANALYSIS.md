# Candle2 协议与 Sender 解析

本文只服务于 `CortexOS` 阶段 2 的最小可运行 sender 实现，不试图完整替代 Candle2。重点回答 4 个问题：

1. Candle2 到控制板到底发什么、收什么。
2. sender 何时推进，何时暂停，何时判定完成。
3. `F200Test.nc` 这类样本要跑通，STM32 第一版最少要实现什么。
4. 这些逻辑在 `CortexOS` 里应落在哪一层。

源码依据主要来自：

- `Candle2/src/interface/SerialInterface.cpp`
- `Candle2/src/frmmain.cpp`
- `Candle2/src/frmmain_processresponse.cpp`
- `Candle2/src/GrIP/GrIP.cpp`
- `Candle2/src/frmmain_util.cpp`
- `Candle2/src/tables/gcodetablemodel.cpp`
- `Candle2/src/protocol/grbl1_1.cpp`

## 1. 协议结论

### 1.1 控制链路类型

Candle2 当前实际存在 3 条链路：

| 链路 | 选择方式 | 实际传输 | 上层处理 |
| --- | --- | --- | --- |
| 串口 `GRBL 1.1` | 串口 + `PROT_GRBL1_1` | 原始 ASCII 文本 + GRBL 实时单字节命令 | `ProcessGRBL1_1()` |
| Ethernet `GRBL over TCP` | `ETHERNET` + 默认协议 | 原始 ASCII 文本经 `QTcpSocket` 直接收发 | 仍按 GRBL 文本处理 |
| Ethernet `GrIP` | `ETHERNET` + `PROT_GRIP` | TCP 上再包一层 `GrIP` header/CRC | `GrIP_Update()` 解包后把文本 payload 交给 `ProcessGRBL_ETH()` |

结论：

- 串口链路是标准 `GRBL 1.1` 风格 sender。
- Ethernet 有两种模式：
  - 纯文本 `GRBL over TCP`
  - `GrIP` 封装后的 `GRBL over IP`
- Candle2 的协议核心不是独立 `protocol` 模块，而是 `frmmain.cpp` 与 `frmmain_processresponse.cpp`。
- `Candle2/src/protocol/grbl1_1.cpp` 是空文件，不承载 sender 主逻辑。

### 1.2 串口参数

`SerialInterface` 初始化时固定为：

- 波特率：UI 默认 `115200`，可选 `9600..500000`
- 数据位：`8`
- 校验位：`NoParity`
- 停止位：`OneStop`
- 流控：`NoFlowControl`

这对应标准 `8N1 / 无流控`。串口层没有任何额外封包。

### 1.3 发送格式

普通命令的发送格式：

- Candle2 先在 `sendCommand()` 中把命令转成大写保存：`cq.command = command.toUpper()`
- 真正下发时统一追加 `\r`
- 串口 `GRBL 1.1`：直接写出 ASCII `COMMAND\r`
- `GRBL over TCP`：同样直接写出 ASCII `COMMAND\r`
- `GrIP`：把 `COMMAND\r` 作为 payload 封进 GrIP 包

实时命令不带 `\r`：

| 语义 | GRBL 文本/TCP | GrIP |
| --- | --- | --- |
| 状态查询 | `?` | `MSG_SYSTEM_CMD`，payload=`?` |
| Feed hold | `!` | `MSG_REALTIME_CMD`，payload=`!` |
| Resume | `~` | `MSG_REALTIME_CMD`，payload=`~` |
| 软复位 | `0x18` | `MSG_SYSTEM_CMD`，payload=`0x18` |

其它已出现的单字节实时命令：

- `0x95/0x96/0x97`：rapid override
- `0x9E`：暂停状态下 toggle spindle stop
- `0x17`：析构时发送，注释写的是 disable steppers
- `0x19`：菜单里的 hard reset

这些都不是 STM32 第一版必须项。

### 1.4 响应格式

Candle2 依赖的响应仍是 GRBL 文本语义：

| 类型 | 例子 | 作用 |
| --- | --- | --- |
| reset/banner | `Grbl 1.1h ['$' for help]` / `GrblHAL 1.1f ...` | 复位完成判定 |
| 状态帧 | `<Idle|MPos:...|WCO:...>` | 机器状态、坐标、运行阶段 |
| 终止帧 | `ok` / `error:n` | 让 `mCommandsSent` 出队并推进 sender |
| 多行响应 | `[GC:...]` + `ok`，`[PRB:...]` + `ok` | 命令附带信息，终止仍靠 `ok/error` |
| 浮动文本 | `Reset to continue`、`'$H'|'$X' to unlock`、`ALARM: ...` | 不消费队头，只显示/更新状态 |

`DataIsEnd()` 只认：

- `ok`
- `error`

所以 `[GC:...]`、`[PRB:...]` 这类行会先缓存，直到遇到 `ok/error` 才作为同一条命令的完整响应结束。

### 1.5 reset / status / ack 机制

默认连接流程依赖以下机制：

- `ResetAfterConnect` 默认是 `true`
- 连接后立即发 `Ctrl-X (0x18)`
- `mCommandsSent` 人工压入一个伪命令 `[CTRL+X]`
- 只有收到匹配 `^GRBL[^ ]*\\s\\d\\.\\d` 的 banner，才认为 reset 完成
- reset 完成后 `m_resetCompleted = true`，普通 `sendCommand()` 才允许继续入队
- 状态查询通过 `?` 周期进行
- 终止推进严格靠 `ok/error`

`$G` 解析器状态同步存在，但它不是 sender 推进必须依赖项。它主要用于：

- UI 显示 parser status
- abort 之后恢复 parser mode
- 从中间行发送前后的模式恢复

对 STM32 第一版最小 sender 来说，`$G` 不是闭环必需。

## 2. Sender 状态机

### 2.1 当前实际 sender 模型

当前真正生效的是两级队列：

- `mCommandsWait`：待发送
- `mCommandsSent`：已发送未收到终止响应

历史残留：

- `m_CommandQueueList`
- `m_CommandAttributesList`

这两者在当前路径里仍偶尔被访问，但已不是实际 sender 核心，不应照搬到 `CortexOS`。

### 2.2 连接与初始化序列

默认串口/网络连接序列如下：

1. 打开串口或 TCP socket。
2. 串口模式下：
   - 非 Windows：`SerialIf_Clear()`
   - Windows：`SerialIf_SetDTR(true)`
3. 启动读定时器 `m_timerRead`，周期 `10 ms`。
4. 调用 `GrblReset()`。
5. `GrblReset()` 发送 `0x18`，清空发送队列，设置：
   - `m_reseting = true`
   - `m_resetCompleted = false`
6. 人工把 `[CTRL+X]` 放入 `mCommandsSent`。
7. 读响应时先走 reset filter，只接受 banner。
8. 收到 banner 后：
   - `m_reseting = false`
   - `m_resetCompleted = true`
   - `m_updateParserStatus = true`
   - 状态查询周期切到 `queryStateTime()`，默认 `100 ms`

如果设置里关闭 `ResetAfterConnect`，上述复位序列不会自动执行。

### 2.3 状态查询模型

状态查询由 `onTimerStatusQuery()` 驱动：

- 构造时先 `start(200 ms)`
- reset 完成后切成用户配置，默认 `100 ms`
- 条件：串口已开且 `m_resetCompleted == true`
- 发送内容：单字节 `?`

它还有一个简单的重试门限：

- 每发一次 `?` 后把 `m_statusReceived = false`
- 如果连续 4 次 tick 没收到状态帧，则继续倒计时
- 第 5 次 tick 再强制补发一次 `?`

默认 `100 ms` 时，失联重发大约是 `500 ms` 级别。

### 2.4 文件发送与窗口推进

这是 Candle2 sender 的核心。

#### 整文件发送

点击发送后：

- `m_processingFile = true`
- `m_transferCompleted = false`
- `m_fileEndSent = false`
- 保存 parser 状态
- 调用 `sendNextFileCommands()`

`sendNextFileCommands()` 的当前行为不是“只放少量命令”，而是：

- 从当前行开始
- 把整份文件逐行 `sendCommand(...)`
- 全部压入 `mCommandsWait`

所以 Candle2 的文件级队列是“整文件待发送”，真正的流控不在这里。

#### 真正的流控

真正的窗口推进在 `onSendSerial()`：

- 定时器周期：`30 ms`
- 每次 tick 最多尝试发送 `4` 条
- 条件：
  - `mCommandsWait` 非空
  - `(BufferLength() + command.length() + 1) < 127`
  - `!m_toolChangeActive`

`BufferLength()` 统计的是 `mCommandsSent` 中所有未确认命令的长度和，窗口上限固定为：

- `GRBL_BUFFERLENGTH = 127`

结论：

- Candle2 不是“逐行阻塞 sender”
- 它是“基于 GRBL 127-byte RX buffer 的窗口式 sender”
- 队头出队条件是收到该命令的终止响应 `ok/error`

### 2.5 响应驱动推进

响应处理核心逻辑：

1. 若收到状态帧 `<...>`：
   - 更新状态与坐标
   - 不消耗 `mCommandsSent`
2. 若收到普通文本：
   - 若 `mCommandsSent` 非空，且该文本不是浮动响应，则并入当前队头命令的响应缓存
   - 遇到 `ok/error` 时，才把队头命令真正 `pop_front()`
3. 如果该命令来自程序表格：
   - 标记该行 `Processed`
   - 保存响应文本
   - 更新 `m_fileProcessedCommandIndex`
   - 然后继续 `sendNextFileCommands()`

注意：

- 当前代码里 `sendNextFileCommands()` 已把整份文件塞进 `mCommandsWait`
- 所以后续继续调用它，更多是沿用旧结构；对当前 sender 闭环真正关键的是 `mCommandsSent` 的出队和 `onSendSerial()` 的下一个窗口补充

### 2.6 完成、暂停、恢复、中止

#### 完成判定

完成不是只靠 `M2/M30`。

程序发送完成的代码条件是两段：

1. 响应侧先把 `m_transferCompleted = true`：
   - 处理到最后一条命令行
   - 或命令里包含 `M2/M30`
2. 状态侧再等：
   - `status == IDLE && m_lastGrblStatus == RUN`
   - 或 `status == CHECK`

所以 Candle2 的“作业完成”判定是：

- 文件发送完
- 再等控制器状态回到 `Idle` 或处于 `Check`

#### 暂停/恢复

- Pause：发送 `!`
- Resume：发送 `~`

这是标准 GRBL 实时控制，不依赖额外 GUI 逻辑。

#### Abort

abort 不是立刻 `Ctrl-X`，而是更保守：

1. 设置 `m_aborting = true`
2. 先发 `!`
3. 等状态进入 `Hold:0/Hold:1/Queue`
4. 连续两次状态查询坐标不再变化时，才发 `Ctrl-X`
5. reset 完成后，回到 `Idle`
6. 调用 `restoreParserState()`

这说明 Candle2 把“暂停住运动再 reset”当成 abort 的核心行为。

### 2.7 与最小 sender 无关但会影响行为的分支

以下逻辑存在，但不属于 STM32 第一版最小闭环必需：

- `M6/M06`：如果启用 `UseM6()`，收到 `ok` 后弹窗确认，再发 `$T`
- `G38.2`：只在 heightmap/probe 路径下解析 `[PRB:...]`
- `$G`：同步 parser status
- “Send from line”：额外补发 `M3/G21/G90/G0/G1/G17-19` 等恢复命令
- rapid/spindle override：`0x95..0x9E`

## 3. 样本与最小子集

### 3.1 `F200Test.nc` 样本

按 `D:\\Code\\smartfab\\smartfab\\windows_file\\SmartFab\\Candle2-master\\F200Test.nc` 当前内容，样本命令为：

```gcode
G90
G1 Z-10 F200
M03 S1000  ; 启动主轴
G0 X-70.0 Y-60.0 Z-25.0
G0 Z-2.0
G0 X-1.0 Y-1.0 Z-2.0
M05  ; 关闭主轴
G4 P1  ; 暂停1秒，确保M05执行
M02  ; 程序结束
```

### 3.2 这些命令在 sender 路径中的真实处理

| 命令 | Candle2 sender 行为 | 是否特殊分支 |
| --- | --- | --- |
| `G90` | 原样入队发送 | 否 |
| `G1` | 原样入队发送 | 否 |
| `G0` | 原样入队发送 | 否 |
| `M03/M3 S...` | 原样入队发送；命令含 `S` 时会触发一次后续 `$G` 同步请求 | 轻微 |
| `M05/M5` | 原样入队发送 | 否 |
| `G4` | 原样入队发送 | 否 |
| `M02/M2` | 原样入队发送；同时设置 `m_fileEndSent`，并参与完成判定 | 是 |

所以针对该样本，真正必须支持的 sender 特殊逻辑只有：

- `M2/M30` 结束标记
- `ok/error` 出队推进
- `<Run...>` 到 `<Idle...>` 的完成判定
- `?` 状态轮询
- 连接后的 reset/banner 同步

`M3/M5/G4/G0/G1/G90` 在 sender 路径上没有专门语义分支。

### 3.3 重要细节：正常发送路径不会去掉注释

这是本次分析最重要的边界之一。

文件加载时：

- parser/预览使用的是去注释后的 `args`
- 表格 `Command` 列保存的是原始 `trimmed` 行

正常发送时：

- `sendNextFileCommands()` 取的是表格第 1 列原始命令文本
- `sendCommand()` 只做 `toUpper()`
- 不做通用 comment stripping

结论：

- Candle2 正常整文件发送会把行尾 `; ...` 注释一起发给控制器
- 样本里的 `M03/M05/G4/M02` 行尾注释会被一并下发，只是会被转成大写

这不是 parser 逻辑，而是 sender 路径的真实行为。

对 `CortexOS` 的意义：

- 如果要 100% 模仿 Candle2，必须允许原始注释透传
- 如果目标是“更稳的 STM32 v1 sender”，则可以把“发送前去掉 `;...` 和 `( ... )` 注释”作为一个极小的、明确声明的偏离项

后一种做法是工程建议，不是 Candle2 的现状。

### 3.4 STM32 第一版最小可实现子集

为了跑通该样本，STM32 v1 至少应支持：

#### 必须支持的发送内容

- ASCII G-code 行，行尾 `\r` 或 `\n`
- `Ctrl-X (0x18)`
- `?`
- `!`
- `~`

#### 必须支持的响应内容

- reset/banner：`Grbl ...`
- 状态帧：至少能识别 `Idle`、`Run`、`Hold:0`、`Hold:1`、`Queue`、`Alarm`、`Check`
- `ok`
- `error:n`

#### 必须实现的 sender 行为

- 连接后 reset 并等待 banner
- 周期状态查询
- 基于 127-byte 窗口的发送推进
- `ok/error` 驱动未确认队列出队
- `M2/M30` + `Run -> Idle` 完成判定
- `!/~` 暂停恢复
- abort 时先 hold，再 reset

#### 可以延后实现的内容

- `$G` parser status 同步
- `$#` offset 查询
- `M6/$T`
- `G38.2/[PRB:...]`
- 从中间行发送
- override 类实时命令
- GrIP 之外的 GUI/预览/heightmap 逻辑

## 4. 不确定项

### 4.1 已从代码直接确认的结论

- 串口参数是标准 `8N1 / 无流控`
- 默认波特率是 `115200`
- 普通命令按 ASCII 文本发送，行尾追加 `\r`
- 状态查询使用 `?`
- sender 是 `127-byte` 窗口模型，不是逐行阻塞
- `frmmain*` 承载主要协议与状态机
- `grbl1_1.cpp` 为空文件
- 整文件发送路径不会去掉注释

### 4.2 仍建议实机抓包/串口观测确认的点

- 目标控制板是否真的是标准 `GRBL 1.1`，还是兼容外观但存在厂商扩展
- 目标固件是否稳定容忍 `;` 行尾注释透传
- 当前设备在 `M2/M30` 后是否总会返回标准 `Run -> Idle`
- 目标设备是否会发 `[Pgm End]`，以及它与 `ok` 的组合是否一致
- `GrIP` 设备侧每个 `MsgType` 的真实语义约束，尤其是 `MSG_SYSTEM_CMD` / `MSG_REALTIME_CMD` / `MSG_DATA_NO_RESPONSE`

### 4.3 可能属于厂商定制或不适合作为 v1 基线的逻辑

- `M6` 后再发 `$T`
- `0x17`、`0x19` 的具体设备行为
- 样本对 `;` 注释透传的依赖
- `ProcessGRBL1_1()` 与 `ProcessGRBL_ETH()` 中对 GrIP 的若干消息类型使用细节

这些都不该直接扩大成 STM32 第一版的实现范围。

## 5. CortexOS 映射建议

### 5.1 分层建议

按当前 `CortexOS` 结构，建议明确拆成 3 层：

#### `src/device/uart.rs`

只保留：

- UART 初始化
- 中断接收
- RX/TX ring buffer
- 事件通知
- 收发统计

不要把任何 `GRBL` 文本语义、状态机、窗口推进放进这一层。

#### 新增独立 sender 模块

建议新增一个独立模块，例如：

- `src/grbl_sender.rs`

职责只做 sender 逻辑：

- 行缓冲和注释处理策略
- 待发送队列
- 已发送未确认队列
- 127-byte window 记账
- `ok/error/banner/status` 分类
- sender 状态机
- `pause/resume/abort/reset`
- `M2/M30` 完成判定

这层应是 Candle2 `mCommandsWait + mCommandsSent + ProcessGRBL*` 的 STM32 化替代物。

#### `src/app.rs`

`app` 层只做编排：

- 创建任务
- 驱动 sender tick
- 把 host/bridge 命令转成 sender API
- 把 sender 状态/事件向上汇报

不要在 `app.rs` 里堆 G-code 逐行协议判断。

### 5.2 任务模型建议

结合当前 `CortexOS` 已有的 `uart_rx_task / app_cmd_task / uart_tx_task`，更适合落成：

1. `uart_rx_task`
   - 从 UART ring buffer 取原始字节
   - 组装控制板返回的文本行
   - 把完整响应喂给 `grbl_sender`

2. `sender_task`
   - 维护 sender 状态机
   - 周期触发状态查询 `?`
   - 检查 127-byte 窗口
   - 在可发送时把下一行放入 UART TX

3. `uart_tx_task`
   - 只负责真正 drain TX ring

4. `bridge/app_cmd_task`
   - 接收上位命令
   - 调用 sender 的 `start/pause/resume/abort/reset/enqueue_line`

### 5.3 `app_protocol.rs` 的建议边界

当前 `app_protocol.rs` 是一个简化的文本命令协议解析器。对阶段 2，不建议把它膨胀成完整 G-code 解释器。

更合适的做法是：

- `app_protocol.rs` 只暴露 sender 控制面命令
- 例如：
  - `RESET`
  - `PAUSE`
  - `RESUME`
  - `ABORT`
  - `SEND <line>`
  - `STATUS`
- G-code 语义本体仍按“原样透传 + 极少量 sender 必要处理”实现

### 5.4 不要照搬到 STM32 的 Candle2 行为

以下是 Candle2 有、但不建议原样搬到 STM32 v1 的部分：

- 一次把整份文件全部压入待发送队列
- UI 驱动的 `$G` 周期同步
- 从中间行发送前自动拼恢复命令
- heightmap/probe/visualizer 相关路径
- 依赖 PC 交互弹窗的 `M6` 流程

STM32 v1 更适合的实现边界是：

- 有界待发送队列
- 有界 in-flight 队列
- 最小状态分类器
- 最小实时控制集
- 可选的一步 comment stripping

### 5.5 对阶段 2 的直接实现结论

如果目标是尽快绕过 Candle2，直接让 STM32 控 GRBL 类控制板，第一版应优先实现：

- 标准串口 `GRBL 1.1` sender
- `Ctrl-X / ? / ! / ~`
- `ok/error/banner/status` 响应分类
- 127-byte 窗口推进
- `M2/M30` 完成判定
- abort 的 hold-then-reset 策略

Ethernet 侧建议分两步：

- 先支持“纯文本 `GRBL over TCP`”
- 后续再把 `GrIP` 作为单独 transport 适配到同一 sender 核心

原因是从 Candle2 代码看，`GrIP` 改的是传输封装，不是上层 sender 状态机本体。
