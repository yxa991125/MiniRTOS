# CANDLE2_ANALYSIS_FOCUS

## 1. 文档目的
本文件用于约束后续 agent 对 `Candle2` 的分析范围和输出目标。

目标不是复述 Candle2 的全部 GUI 逻辑，而是为 `CortexOS` 阶段 2 提供足够准确的协议与实现依据，使 STM32 能够绕过 Candle2，直接完成雕刻机控制代码的解析、下发与状态处理。

本文件面向：
- 负责分析 `Candle2` 源码的 agent
- 后续负责在 `CortexOS` 中实现 CNC sender / bridge 的开发者

---

## 2. 当前项目约束
分析时必须始终遵守以下约束，不得把分析目标扩展成“完整替代 Candle2”。

### 2.1 硬件与系统约束
- 目标运行平台是低端 `Cortex-M` 开发板（当前主板为 `F411` / `F103`）
- 默认无 `MPU/MMU`
- 采用静态内存分配，不引入复杂运行时
- 当前 RTOS 更适合实现：
  - 串口 sender
  - 轻量命令解析
  - 最小状态机
  - 受限预处理
- 当前 RTOS **不适合**先实现：
  - 完整 G-code 语义翻译器
  - 图形预览
  - 文件系统级工作流
  - 大型解析器框架

### 2.2 阶段目标约束
阶段 2 的默认目标是：
- 先实现 **最小可运行闭环**
- STM32 承担角色优先定义为：
  - `G-code sender`
  - 或 `sender + 极少量语义预处理`
- 不以“一次性替代 Candle2 全部功能”为目标

### 2.3 输出边界
分析结论必须优先服务于以下问题：
1. 控制板协议是否是 `GRBL 1.1` 或近似兼容协议
2. Candle2 到控制板的关键交互流程是什么
3. STM32 第一版必须实现哪些 sender 行为
4. 哪些 Candle2 功能可以忽略，不应带入 STM32 第一版

---

## 3. 分析重点
后续 agent 必须重点回答以下内容，不能只做泛泛的代码浏览。

### 3.1 协议识别
必须优先确认：
- Candle2 在当前控制路径中使用的是哪种协议：
  - `GRBL 1.1`
  - `GRBL over IP`
  - 私有协议
  - 厂商修改的 `GRBL` 变种
- 串口参数是什么：
  - 波特率
  - 数据位
  - 校验位
  - 停止位
  - 流控
- 发送的数据是：
  - 原始 ASCII G-code 行
  - 特殊封包格式
  - 二进制帧
  - 混合协议

### 3.2 连接与初始化序列
必须明确 Candle2 在连接控制板后做了什么。

至少要确认：
- 是否发送 `Ctrl-X (0x18)` 复位
- 是否等待 reset/banner
- 是否在连接后立即查询状态
- 是否会同步 parser 状态（如 `$G`）
- 是否存在额外初始化命令

### 3.3 状态查询与响应模型
必须明确：
- Candle2 是否周期发送 `?`
- `?` 的发送周期大致是多少
- 控制板返回的状态帧长什么样
- Candle2 如何解析：
  - `<Idle|...>`
  - `ok`
  - `error:n`
  - `[GC:...]`
  - `[PRB:...]`
  - reset/banner
- 哪些响应是 sender 推进必须依赖的，哪些只是 UI 辅助

### 3.4 流控与队列模型
这是最关键的部分之一，必须重点分析。

需要明确：
- Candle2 是逐行阻塞发送，还是窗口式发送
- 是否维护“已发送未确认命令”队列
- 是否使用 GRBL 缓冲长度进行窗口推进
- 发送下一行的触发条件是什么
- 遇到 `ok` / `error` 时如何推进或停机
- 程序结束（如 `M2/M30`）如何判定

### 3.5 G-code 处理边界
必须明确 Candle2 做的是哪类处理。

需要区分：
- 哪些代码只是 UI / parser / 可视化使用
- 哪些代码真的影响串口下发行为
- Candle2 是否会在发送前改写 G-code
- Candle2 是否只做轻量预处理
- 哪些 G-code / M-code 在 sender 路径上需要特殊处理

重点要求：
- 不要把“可视化解析器”误当成“发送协议必须逻辑”
- 不要把“支持大量 G-code 语义”错误投射到 STM32 第一版范围里

### 3.6 最小样本相关性
必须结合本地样本：
- `D:\Code\smartfab\smartfab\windows_file\SmartFab\Candle2-master\F200Test.nc`

需要明确：
- 该样本用到了哪些命令类型
- 这些命令在 Candle2 sender 路径中是否有特殊处理
- STM32 第一版要支持这个样本，最小命令子集是什么

当前已知样本包含：
- `G90`
- `G1`
- `G0`
- `M03`
- `M05`
- `G4`
- `M02`

后续 agent 需要确认：
- 这些命令是否原样下发
- 是否存在额外的前后置命令或模式恢复逻辑

---

## 4. 明确不需要重点投入的内容
以下内容后续 agent 可以浏览，但不应作为主分析产出：
- GUI 布局
- 图形渲染
- G-code 可视化绘图
- heightmap / auto-level 细节
- 手轮 UI
- 通用设置窗口
- 图片资源
- 与阶段 2 第一版无关的网络/UDP 辅助功能

除非这些内容直接改变“串口下发协议或 sender 状态机”，否则不应花主要时间分析。

---

## 5. 建议优先阅读的源码位置
后续 agent 分析时，优先查看以下文件：

### 5.1 串口与接口层
- `Candle2-master/src/interface/SerialInterface.cpp`
- `Candle2-master/src/interface/SerialInterface.h`

关注点：
- 串口参数
- 打开/关闭逻辑
- 读写接口
- 是否存在特殊封包

### 5.2 主发送路径
- `Candle2-master/src/frmmain.cpp`

必须重点关注函数：
- `sendCommand(...)`
- `GrblReset()`
- `onSendSerial()`
- `onTimerStatusQuery()`
- `on_btnConnect_clicked()`
- `sendNextFileCommands()`

### 5.3 响应处理路径
- `Candle2-master/src/frmmain_processresponse.cpp`

必须重点关注：
- `ProcessGRBL1_1()`
- `ok/error` 推进逻辑
- 状态帧解析
- reset 完成判定
- 文件发送完成判定

### 5.4 协议相关文件
- `Candle2-master/src/protocol/grbl1_1.cpp`
- `Candle2-master/src/protocol/grbl1_1.h`

如果这些文件内容很薄或未承载主要逻辑，要明确指出：
- 主要协议逻辑实际落在 `frmmain*` 路径，而不是独立 protocol 模块

### 5.5 样本文件
- `Candle2-master/F200Test.nc`

---

## 6. 分析输出要求
后续 agent 最终产出必须是“可直接用于实现”的结论，而不是泛泛的读码笔记。

建议最低输出结构如下：

### 6.1 协议结论
明确写出：
- 控制链路协议类型
- 串口参数
- 发送帧格式
- 响应帧格式
- reset / status / ack 机制

### 6.2 Sender 状态机
至少给出：
- 连接前
- 打开串口
- 复位
- 等待 ready
- 查询状态
- 下发命令
- 等待响应
- 结束/错误/abort

### 6.3 最小可实现子集
明确给出 STM32 第一版真正需要支持的内容：
- 必须支持的命令集合
- 必须支持的响应集合
- 必须实现的 sender 行为
- 可以延后实现的 Candle2 功能

### 6.4 不确定项
必须显式列出：
- 哪些结论是从代码直接确认的
- 哪些仍需实机抓包或串口观测确认
- 哪些功能可能是厂商定制逻辑

### 6.5 对 CortexOS 的映射建议
建议明确给出：
- 哪些部分应落在 `app`
- 哪些部分应落在 `platform/device`
- 哪些需要新增独立 sender 模块
- 哪些不应带入阶段 2 第一版

---

## 7. 判断标准
后续 agent 的分析结果，只有满足以下标准，才视为可用：
- 能回答“STM32 第一版到底要发什么、收什么、何时推进”
- 能把 Candle2 的 sender 核心逻辑与 GUI/可视化逻辑区分开
- 能明确指出哪些部分是 GRBL 通用 sender 逻辑，哪些部分可能是厂商扩展
- 能把 `F200Test.nc` 这类样本映射到最小实现子集
- 能为下一步 `CortexOS` 开发提供直接实现边界

如果分析结果只是“Candle2 支持 G-code，可通过串口控制 CNC”，则不满足要求。
