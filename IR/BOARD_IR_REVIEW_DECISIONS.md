# Board IR 评审处理说明

日期：2026-06-04

本文记录根据新版 `board_ir.md` 对 `board_ir.yaml` 的处理结论。原则是：只按当前 CortexOS 源码、现有配置和已知验证事实修正 IR；信息不足时不补硬件真源声明。

## 已采纳并修改

- 明确 manual HIL 语义：`app_uart_to_host_serial` 仍为本地 USB2TTL 人工夹具，所有依赖该串口的测试都标记为 `execution.mode: manual_hil` 和 `ci_visible: false`。
- 拆分 CNC runtime 与测试 fixture：F103RCT6 默认固件实际包含 USART3/CNC sender 路径，因此 `cnc_link` 保留为 runtime 能力；`cnc_bridge` 仍只在 `cnc_test` profile 下启用，并要求 `external_grbl_or_pc_bridge`。
- 将 `rtos.services.*.requires` 从自由文本改为结构化引用，便于后续 validator 检查 device、route、driver、clock、feature 是否闭合。
- 补充 GPIO 外设对象 `gpioa/gpiob/gpioc` 和 `stm32_gpio` driver，使 `led.output` 不再引用不存在的 `"gpio"` 字符串。
- 补充 `gpio`、`led`、`uart_probe`、`bench` 顶层 feature，避免 profile feature 引用未定义对象。
- 将 `led_command`、`pwm_command` 降级为 command-path 测试，改为依赖 `app_command.led_control` / `app_command.pwm_control`，不再把串口返回 `OK` 等同于物理输出观测。
- 为 `pwm.output` 增加 `board_io: pwm0` 和 `channel: 1`，让能力绑定回 board-level user_io。
- 扩充 BSP、runner、reference closure 约束规则，使 validator 可以优先做引用闭合和配置一致性检查。
- 将 onboarding report 的 `semantic_sources` 从 `profiles.default` 扩展为 `profiles`，覆盖 `cnc_test`。

## 已存在，无需重复修改

- 顶层字段已经是 `sources`，不是旧的 `source`。
- provenance hash 已经采用原型阶段策略：`hash_required: false` 且 `hash: null`。因此当前 validator 不应因缺 hash 失败。
- memory facts 已经标注为来自现有项目 artifact，并保留 `canonical_source_missing: true`，没有声称已由 datasheet/reference manual 独立校验。
- repo 路径已经是仓库相对路径，并通过 `workspace.root_env: CORTEXOS_ROOT` 描述工作区根。
- `test_manifest` 已经放在 `reports.onboarding_test_manifest`，不是稳定输入 artifact。

## 暂不采纳

- 暂不把 memory checker 升级为 map-file boundary checker。当前仓库没有稳定的 map 文件输入、section 边界预算或运行时 free RAM 预算，因此仍只声明 `Memory/linker region consistency checker` 能力。
- 暂不把 datasheet、reference manual、CMSIS-Pack 或 PAC hash 补成 canonical source。当前文件没有这些附件或固定版本，强行填写会制造伪 provenance。
- 暂不声明 `led_command` / `pwm_command` 是物理输出测试。除非后续加入逻辑分析仪、GPIO probe、人工观测记录或其他 fixture，否则它们只验证命令路径和 BSP API 可达性。

## 后续建议

下一步应优先把 `constraints.reference` 中的引用闭合规则实现到 board onboarding validator。等 validator 能稳定检查 IR 内部一致性后，再补 canonical hardware source 和 map-file 级 memory boundary 检查。
