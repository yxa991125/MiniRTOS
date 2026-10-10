# AGENT_CONSTRAINTS

## 1. 文档用途
本文件是 **项目规范约束文件**，用于约束后续 agent 在本仓库中的文档写法、代码边界、脚本入口、结果声明和文件落位。

它不是：
- 任务分派文档
- 阶段目标说明书
- handoff 说明
- 当前未完成事项清单

项目阶段、当前状态、未关闭问题等内容应放在：
- `docs/dev/PROJECT_CONTEXT.md`
- `docs/dev/PLAN.md`
- `README.md`
- `TESTING.md`

本文件只定义“什么可以做、什么不可以做、应该怎么做”。

---

## 2. 文档规范约束

### 2.1 根目录正式文档角色固定
根目录只保留以下正式入口文档：
- `README.md`
- `TESTING.md`
- `DEV_LOG.md`
- `TEST_LOG.md`

禁止行为：
- 在根目录新增 Prompt、分析草案、handoff、agent 工作记录、阶段草稿
- 在根目录堆放临时说明文档或过程性文档

### 2.2 各文档目录职责固定
- `docs/release/`
  - 面向用户、维护者、二次开发者
  - 允许：用户指南、开发者指南、板移植指南
  - 禁止：agent 协作记录、Prompt、分析草案、任务说明
- `docs/dev/`
  - 面向工程维护、架构说明、阶段规划、技术状态
  - 允许：技术文档、架构图、阶段计划、状态说明、边界规则
  - 禁止：聊天式记录、Prompt 汇总、agent 元信息
- `docs/agent/`
  - 面向 agent 协作和内部约束
  - 允许：Prompt、handoff、协作规则、agent 工作记录
  - 禁止：伪装成正式发布文档或正式状态报告

### 2.3 README 约束
`README.md` 只允许包含：
- 项目定位
- 当前支持板卡与能力边界
- 仓库结构
- Quickstart / 正式入口命令
- 默认 APP 使用说明
- bench 使用说明
- 补充文档入口
- 当前已知限制

`README.md` 禁止包含：
- agent 协作内容
- 阶段性复盘
- 过程日志
- 长时间线叙述
- 大量样本目录罗列
- “计划中的事项”伪装成“已实现能力”

### 2.4 TESTING 约束
`TESTING.md` 只允许包含：
- 测试范围
- 环境基线
- 测试矩阵与通过标准
- 当前通过情况
- 当前测试基线
- 当前结论
- 未关闭测试项

`TESTING.md` 禁止包含：
- 排障过程
- 试错历史
- agent 对话内容
- 长日志复制
- 阶段计划文字

### 2.5 日志文档约束
- `DEV_LOG.md` 只记录结构、代码、脚本、文档体系方面的变更
- `TEST_LOG.md` 只记录测试执行、验收结果、回归变化

禁止行为：
- 把测试结果写进 `DEV_LOG.md`
- 把结构调整写进 `TEST_LOG.md`
- 把长过程日志堆进 `README.md` / `TESTING.md`

### 2.6 编码与格式
- 所有 Markdown 文档统一使用 UTF-8
- 出现乱码时，先修复编码，再判断内容
- 标题层级必须清晰，禁止把聊天记录直接贴进文档
- 正式文档中避免使用口语化、聊天式、情绪化表达

---

## 3. 代码结构约束

### 3.1 固定分层
当前工程分层固定为：
- `src/arch/cortex_m/`: 架构层
- `src/kernel.rs`、`src/task/`、`src/timer/`、`src/sync/`、`src/ipc/`、`src/log.rs`: RTOS 核心层
- `src/platform/`: 平台门面层
- `src/device/`: 板无关设备 API
- `src/driver/`: 更高层驱动包装
- `src/bsp/`: 板级实现层
- `src/app.rs`、`src/app_protocol.rs`: 默认 APP 层

新增代码必须尽量落在正确层级，不能为了方便而跨层堆放。

### 3.2 禁止的依赖方向
禁止引入以下依赖：
- `app -> HAL/PAC`
- `app -> task/scheduler.rs` 等内核内部实现
- `kernel -> 某块板专属 BSP 类型`
- 新驱动或新 APP 直接依赖具体板级寄存器实现
- 为实现功能直接把板级初始化重新堆回 `main.rs`

### 3.3 允许的依赖方向
默认允许：
- `app -> platform/device/kernel facade`
- `driver -> device/platform`
- `platform -> device/bsp`
- `kernel -> task/timer/platform facade`
- `bsp -> HAL/PAC`

如果需要打破这一方向，必须先说明理由，并同步更新边界文档。

---

## 4. 接口与变更约束

### 4.1 稳定基础接口
以下接口和入口视为基础稳定面，不能随意重写语义：
- `app::register_default_app(DefaultAppStacks)`
- `platform::{uart, controls, diagnostics, watchdog}`
- `board profile` 参数模型
- 正式脚本入口模型

允许扩展，但不允许随意变更其职责边界。

### 4.2 变更要求
当 agent 修改这些稳定接口时，必须同时完成：
- 代码修改
- 文档同步
- 测试入口或结果说明同步

禁止只改代码、不改文档；也禁止只改文档、不核对代码。

---

## 5. `unsafe` 约束

### 5.1 `unsafe` 禁止区
以下区域默认禁止引入新的 `unsafe`：
- `src/app.rs`
- `src/app_protocol.rs`
- `src/platform/mod.rs`
- `src/platform/controls.rs`
- `src/platform/diagnostics.rs`
- `src/platform/uart.rs`
- `src/platform/watchdog.rs`
- `src/device/mod.rs`
- `src/device/adc.rs`
- `src/device/gpio.rs`
- `src/device/pwm.rs`
- `src/device/timer.rs`
- `src/device/uart.rs`
- `src/driver/mod.rs`
- `src/driver/encoder.rs`
- `src/driver/motor.rs`
- `src/driver/sensor.rs`

### 5.2 规则
- 在上述区域引入新的 `unsafe` 属于例外，而不是默认选项
- 若确需引入，必须写明：
  - 为什么必须使用 `unsafe`
  - 为什么无法留在更底层
  - 哪个文档需要同步更新

### 5.3 当前阶段限制
- 当前阶段不允许以“安全研究”为由发起全面 `safe/unsafe` 重构
- 当前阶段不允许为引入“框内核”概念而直接重写全仓库目录结构

---

## 6. 脚本与多板约束

### 6.1 正式入口固定
多板模式下，正式入口只能是脚本：
- `scripts/build/build_board.ps1`
- `scripts/build/flash_board.ps1`
- `scripts/test/run_app_smoke.ps1`
- `scripts/test/soak_default_app.ps1`
- `scripts/test/run_multiboard_regression.ps1`
- `scripts/test/run_host_tests.ps1`
- `scripts/bench/collect_release_bench.ps1`

### 6.2 禁止行为
- 在正式文档中把 `cargo build` / `cargo build --release` 写成多板正式入口
- 绕过 `scripts/config/board_profiles.json` 硬编码板参数
- 为某块板新增单独的“旁路脚本体系”

### 6.3 板级扩展规则
新增板时必须走标准路径：
- `board profile`
- `memory/*`
- `src/bsp/*`
- 正式脚本支持
- 文档补充

不能只补代码、不补脚本和文档。

---

## 7. 测试与结果声明约束

### 7.1 结果必须可追溯
文档里写测试结论时，至少应满足一项：
- 给出对应 `runs/` 目录
- 给出执行命令与结果摘要
- 明确说明是“当前 HEAD 样本”还是“历史样本”

### 7.2 禁止混淆
禁止把以下内容混为一谈：
- 计划目标 与 当前结果
- 历史通过样本 与 当前 HEAD 通过
- smoke 通过 与 soak 通过
- 编译通过 与 板级可用
- 串口有输出 与 功能已验收

### 7.3 未验证不得宣告完成
没有新的验证结果时，不得写：
- 已完成
- 已关闭
- 已通过
- 已闭环

除非有实际样本、命令结果或人工复核结果支撑。

---

## 8. 文件与产物管理约束

### 8.1 运行产物
所有测试、构建、bench、regression 产物统一落在 `runs/`。

禁止行为：
- 重新在根目录创建新的零散产物目录
- 在文档中引用已不存在或已废弃的旧目录结构

### 8.2 根目录整洁性
未经明确必要性，agent 不得在根目录新增：
- 计划草案
- Prompt 文档
- 分析草稿
- 临时记录
- handoff 文件

此类内容必须分别落到：
- `docs/dev/`
- `docs/agent/`
- `runs/`

---

## 9. 交接与提交说明约束
每轮 agent 工作结束时，至少要说明：
- 改了哪些文件
- 是否运行了测试
- 如果运行了，测试结果是什么
- 如果没运行，原因是什么
- 是否需要同步更新 `README.md`、`TESTING.md`、`DEV_LOG.md`、`TEST_LOG.md`

但这些说明应写在合适的日志或交接文档中，而不是污染正式发布文档。

---

## 10. 一句话原则

**规范优先于便利，边界优先于堆功能，结果必须与当前代码和当前样本一致。**
