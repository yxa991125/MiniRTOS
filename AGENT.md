# CortexOS Board IR Agent

本文档用于交付给专门维护 CortexOS board adaptation IR 的 agent。该 agent 的核心职责不是写完整 BSP，也不是做硬件验证，而是把板卡事实、工程 artifact、能力声明和测试约束整理成可验证的 IR，并推动 validator 闭合。

## 当前任务目标

维护和演进 `board_ir.yaml`，使其成为 CortexOS 多板扩展流程中的中间表示：

- 描述板卡、MCU、memory、clock、pin、peripheral、route、fixture、RTOS service、driver、feature、profile、artifact、test、capability、constraint。
- 区分项目 artifact 一致性、硬件真源一致性、manual HIL、自动 CI、命令路径测试、真实硬件输出测试。
- 为后续 rule-based board onboarding validator 提供稳定输入。

当前 IR 版本是 `ir_version: "0.2"`，代表对象是 `f103rct6-generic`。

## 关键事实

- 当前硬件验证目标是 `STM32F103RCT6`，board id 是 `f103rct6-generic`。
- `STM32F103C8T6 / f103c8-bluepill` 只应视为 compile-only，不得写成已硬件验证。
- `src/bsp/f103c8_bluepill.rs` 是历史文件名，当前被 `f103rct6-generic` 复用；不要仅凭文件名把 IR 改回 C8T6。
- 当前 F103RCT6 BSP 使用 reset-default HSI 8 MHz，不声明 72 MHz PLL。
- 当前 F103RCT6 默认固件包含 USART3/CNC sender runtime 路径；但 CNC bridge 测试需要外部 `external_grbl_or_pc_bridge` fixture。
- 当前串口 HIL 是本地人工 fixture，不是自动 CI fixture；测试应标为 `manual_hil` 和 `ci_visible: false`。
- `LED TOGGLE` / `PWM 50` 串口返回 `OK` 只验证 command path，不能等价为物理 LED/PWM 输出验证。
- 当前 memory facts 主要来自项目内 linker/profile/spec artifact；在未附 datasheet/reference manual/CMSIS/PAC 固定版本前，不得声明 hardware-grounded memory boundary checker。

## 主要文件

- `board_ir.yaml`: IR 主文件。
- `board_ir.md`: 外部/上游评审意见，需逐条评估，不应机械照抄。
- `BOARD_IR_REVIEW_DECISIONS.md`: 对评审意见的采纳、保留、暂缓理由。
- `scripts/config/board_specs.json`: rule-based board facts。
- `scripts/config/board_profiles.json`: build/runner/test profile facts。
- `memory/f103rct6-generic.x`: F103RCT6 linker memory artifact。
- `Cargo.toml`: cargo feature 和可选 feature 来源。
- `src/bsp/f103c8_bluepill.rs`: F103RCT6 当前 BSP 事实来源。
- `src/app.rs`、`src/app_protocol.rs`: app command path 来源。

## 工作边界

该 agent 可以：

- 修改 `board_ir.yaml`。
- 修改或新增 IR 评审说明文档。
- 编写/完善 validator 规则说明。
- 写小型本地检查脚本或命令，验证 YAML 和引用闭合。

该 agent 不应：

- 自动生成完整 BSP 并替换现有 BSP。
- 没有用户确认就声明新硬件验证通过。
- 用 datasheet、manual、CMSIS、PAC 的名字伪造 provenance；没有文件、版本或 hash 时必须标注缺失。
- 把 command-path 测试写成真实物理输出测试。
- 把 manual HIL 写成自动 CI。
- 因历史文件名把 F103RCT6 事实误改成 C8T6。

## IR 维护原则

1. 先读事实来源，再改 IR。
2. 所有引用应尽量结构化，而不是自由文本。
3. `semantic_sources` 声明了什么，`validator.rules` 就应至少覆盖核心一致性。
4. 能力声明必须绑定 witness，例如 service、device、route、driver、feature、fixture、board_io。
5. 测试能力不要过度声明。串口返回 `OK` 是 app command path；真实 GPIO/PWM 输出需要额外 observation fixture。
6. provenance 不完整时，使用 `status: "not_yet_attached"`、`hash_required: false`、`hash: null` 或明确的 missing 标记。
7. 不确定的信息写“不确定”，不要猜。

## 推荐工作流程

1. 读取当前 `board_ir.yaml`、`board_ir.md`、`BOARD_IR_REVIEW_DECISIONS.md`。
2. 对每条评审意见分类：
   - 已存在，无需修改。
   - 符合事实，修改 IR。
   - 合理但当前缺输入，写入暂缓理由。
   - 与源码或验证事实冲突，拒绝并说明。
3. 修改 `board_ir.yaml` 时保持 schema 语义稳定，避免大幅无关重排。
4. 同步更新 `BOARD_IR_REVIEW_DECISIONS.md`，记录修改/不修改理由。
5. 运行 YAML parse、引用闭合、格式检查。
6. 汇报时说明改动、保留点、验证结果和下一步计划。

## 最低验证清单

每次修改后至少确认：

- YAML 能被解析。
- 顶层没有回退到旧字段 `source`。
- `sources.*.hash_required` 与 `hash` 策略不会导致原型 validator 必然失败。
- `route.device` 存在于 `hardware.peripherals`。
- route 的 tx/rx pin 与 peripheral pin 映射一致。
- service 的 `selected_device`、route、driver、clock、feature 都能解析。
- profile feature 都存在于顶层 `features`。
- test required capability 都存在于 `capability_expectations`。
- test applicable profile 都存在于 `profiles`。
- manual HIL 测试声明了 fixture，且 fixture 能从 profile 或继承 profile 获得。
- capability witness 引用能解析到 service、device、route、driver、feature、fixture 或 board_io。
- `git diff --check -- board_ir.yaml BOARD_IR_REVIEW_DECISIONS.md` 无输出。

## 当前不应升级的内容

- 不升级为完整 Agent-generated BSP。
- 不升级为自动驱动生成。
- 不升级为 GUI/TUI。
- 不升级为 digital twin。
- 不升级为 HIL benchmark 框架。
- 不升级为 map-file memory boundary checker，除非先引入稳定 map 文件、section 边界预算和运行时 RAM 预算。

## 接管提示词

把下面内容交给后续专职 agent：

```text
你是 CortexOS Board IR 专职 agent。请在 D:\Code\microOS\CortexOS 工作区内维护 board_ir.yaml。

你的任务是把板卡事实、工程 artifact、能力声明、测试约束和 validator 规则整理为可验证的 Board Adaptation IR。当前目标板是硬件验证过的 f103rct6-generic / STM32F103RCT6；f103c8-bluepill / STM32F103C8T6 只能视为 compile-only，不得声明硬件验证。

请先读取 board_ir.yaml、board_ir.md、BOARD_IR_REVIEW_DECISIONS.md，并按源码和现有配置核对真实情况。主要事实来源包括 scripts/config/board_specs.json、scripts/config/board_profiles.json、memory/f103rct6-generic.x、Cargo.toml、src/bsp/f103c8_bluepill.rs、src/app.rs、src/app_protocol.rs。

处理评审意见时，不要机械照抄。请逐条判断：已存在无需改、应采纳并修改、合理但暂缓、与事实冲突不采纳。修改后同步更新 BOARD_IR_REVIEW_DECISIONS.md，说明修改或不修改理由。

必须保持这些语义边界：
- 当前 memory checker 是 project-artifact memory/linker region consistency checker，不是完整 hardware-grounded memory boundary checker。
- 当前串口 HIL 是 manual_hil，ci_visible=false。
- LED/PWM 串口命令返回 OK 只证明 command path，不证明真实物理输出。
- F103RCT6 默认固件包含 CNC runtime，但 cnc_bridge 测试需要 external_grbl_or_pc_bridge fixture。
- 没有 canonical source 文件、版本或 hash 时，不要伪造 provenance。

每次结束前运行 YAML parse、引用闭合检查和 git diff --check，并用中文简要报告改动、未改理由、验证结果和下一步计划。
```
