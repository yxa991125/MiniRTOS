我按 **2026-06-04 上传的最新版 `board_ir.yaml`** 检查。下面只列仍然不合理、需要澄清或会影响 validator 实现的地方。

## 1. 顶层仍然叫 `source`，建议改成 `sources`

当前顶层字段是：

```yaml
source:
  stm32f103rct6_datasheet:
  stm32f1_reference_manual:
  board_spec:
  board_profile:
  linker_script:
  bsp_uart:
  cargo_features:
```

这里实际是多个来源对象，继续叫 `source` 会让 schema 语义不稳。不是硬错误，但如果你要固化 v0.2 schema，建议现在改掉：

```yaml
sources:
  stm32f103rct6_datasheet:
  stm32f1_reference_manual:
  board_spec:
  board_profile:
  linker_script:
  bsp_uart:
  cargo_features:
```

否则后面写 validator / JSON Schema 时会有一个长期不顺手的命名债务。

---

## 2. `hash_required: true` 与 `hash: null` 会导致 provenance validator 天然失败

你现在多个 source 都写了：

```yaml
hash_required: true
hash: null
```

包括 datasheet、reference manual、board_spec、board_profile、linker_script、bsp_uart、Cargo.toml 等。这个设计表达上没问题，但如果 validator 真按 `hash_required` 执行，当前 IR 会必然失败。

建议二选一。

如果当前还不准备做 hash 检查：

```yaml
hash_required: false
hash: null
```

如果准备把 provenance check 纳入 v0.2：

```yaml
version:
  git_commit: "<commit>"
hash:
  algorithm: "sha256"
  value: "<sha256>"
```

或者折中：

```yaml
hash_policy: "required_before_publication"
hash: null
```

这样 validator 可以区分：

```text
当前原型允许缺 hash
论文/发布版本必须补 hash
```

---

## 3. canonical hardware source 仍是占位，memory facts 还不能声称来自独立硬件真源

你已经加入了 datasheet 和 reference manual source，但状态仍是：

```yaml
status: "not_yet_attached"
hash: null
```

同时 `flash0` / `sram0` 的 evidence 仍主要来自 `memory/f103rct6-generic.x`，并标注了：

```yaml
trust_level: "derived_from_existing_project"
canonical_source_missing: true
```

这说明当前 IR 可以验证：

```text
IR memory facts 与 linker / board spec 是否一致
```

但还不能强声称：

```text
IR memory facts 与真实 STM32F103RCT6 datasheet 一致
```

这点在后续论文或实验表述中要收紧。当前更准确的名字是：

```text
project-artifact memory consistency checker
```

还不是完整的：

```text
hardware-grounded memory boundary checker
```

除非你后续补 datasheet / PAC / CMSIS-Pack / probe-rs chip database 的独立事实源。 

---

## 4. `cnc_link.required: true` 与 `cnc_test` profile 的关系仍有歧义

现在 `rtos.services.cnc_link.required: true`，`features.cnc_link.enabled: true`，并且 `profiles.default.features.cnc_link: true`。同时 `cnc_bridge` 测试只适用于 `cnc_test`，并要求外部 fixture `external_grbl_or_pc_bridge`。  

这会产生一个语义问题：

```text
CNC link 是 default runtime 的必需服务？
还是只有 cnc_test profile 下才需要外部 CNC bridge 测试能力？
```

如果默认固件确实总是启用 USART3 CNC 通道，那么可以保留 `cnc_link.required: true`，但建议拆开 runtime requirement 和 test fixture requirement：

```yaml
rtos:
  services:
    cnc_link:
      type: "external_serial_link"
      required_for_runtime: true
      required_for_tests: false
      selected_device: "usart3"
      external_fixture_required_for_tests: true
```

然后在 `cnc_test` profile 里声明：

```yaml
profiles:
  cnc_test:
    extends: "default"
    fixtures:
      - "external_grbl_or_pc_bridge"
    test_enables:
      cnc_bridge: true
```

如果 CNC link 不是 default profile 的核心运行能力，而只是 CNC 场景能力，则建议：

```yaml
profiles:
  default:
    features:
      cnc_link: false

  cnc_test:
    extends: "default"
    features:
      cnc_link: true
```

现在这种写法不是语法错误，但语义边界还不够清楚。

---

## 5. `ci_visible: false` 与 default HIL tests 存在冲突

`app_uart_to_host_serial` 的 observability 写了：

```yaml
ci_visible: false
```

但 `uart_ping`、`default_app_soak`、`led_command`、`pwm_command` 都依赖串口交互能力，并且适用于 `default` profile。 

这需要明确：

### 如果 `ci_visible: false` 表示“不能被自动 CI 夹具访问”

那么这些测试不应被归类为普通 HIL CI 测试，应改成：

```yaml
execution:
  mode: "manual_hil"
```

或：

```yaml
requires:
  fixtures:
    - "manual_usb_ttl_adapter"
```

### 如果这些测试确实会在自动化硬件台架上跑

则应改成：

```yaml
observability:
  device_to_host: true
  host_to_device: true
  fixture: "usb_ttl_adapter"
  ci_visible: true
```

同理，`cnc_uart_external_link` 也写了 `ci_visible: false`，但 `cnc_bridge` 是 HIL bridge 测试。如果它不能进入自动 CI，也要在测试层显式标成 manual / local fixture。 

---

## 6. `rtos.services.*.requires` 仍然是自由文本，不利于真正推导

当前 console service 仍是：

```yaml
requires:
  - "uart1_tx"
  - "uart1_rx"
  - "board_route_to_host"
  - "driver_enabled"
  - "clock_enabled"
```

cnc_link 也是类似写法。

这对人可读，但 validator 很难做引用闭合。建议改成结构化引用：

```yaml
rtos:
  services:
    console:
      requires:
        device_supports:
          - "tx"
          - "rx"
          - "interrupt_rx"
        route: "app_uart_to_host_serial"
        driver: "stm32_usart"
        clock: "apb2"
        feature: "console"
```

`cnc_link` 可写成：

```yaml
rtos:
  services:
    cnc_link:
      requires:
        device_supports:
          - "tx"
          - "rx"
          - "interrupt_rx"
        route: "cnc_uart_external_link"
        driver: "stm32_usart"
        clock: "apb1"
        feature: "cnc_link"
```

这样 validator 才能检查：

```text
selected_device 是否存在
device 是否支持 tx/rx
route.device 是否等于 selected_device
driver 是否支持 compatible
clock 是否存在
feature 是否启用
```

否则只能做字符串规则。

---

## 7. `bsp_uart` 的 semantic_sources 很丰富，但 validator rules 太少

`artifacts.bsp_uart.semantic_sources` 已经包含：

```yaml
hardware.clocks
hardware.interrupts
hardware.pins
hardware.peripherals.usart1
hardware.peripherals.usart3
hardware.peripherals.tim1_ch1
board.routes
rtos.services.console
rtos.services.cnc_link
```

但它的 validator 规则目前只有：

```yaml
- "app_uart_baud_matches_profile"
- "hardware_required_not_compile_only"
```

这会导致一个问题：IR 声称 BSP binding 要受 UART、pin、clock、PWM、route、service 约束，但实际规则并没有覆盖这些语义。

建议至少补：

```yaml
validator:
  rules:
    - "console_device_matches_bsp"
    - "console_baudrate_matches_bsp"
    - "cnc_device_matches_bsp"
    - "cnc_baudrate_matches_bsp"
    - "uart_route_pins_match_peripheral_pins"
    - "usart1_clock_matches_brr_assumption"
    - "usart3_clock_matches_brr_assumption"
    - "systick_reload_matches_sysclk"
    - "pwm_device_matches_bsp"
    - "pwm_pin_matches_bsp"
```

否则 `bsp_binding consistency checker` 的实验说服力不够。

---

## 8. runner 规则还不足以闭合 `runner.flash`

`capability_expectations.runner.flash` 的 witness 是：

```yaml
debug_probe: "stlink"
runner: "probe-rs"
chip: "STM32F103RC"
```

但 constraints 里 runner 相关规则只有：

```yaml
probe_chip_matches_profile
```

这只能检查 chip，不足以证明 runner capability 闭合。

建议补：

```yaml
constraints:
  runner:
    - id: "runner_matches_board_debug_probe"
      severity: "error"

    - id: "runner_protocol_matches_debug_interface"
      severity: "error"

    - id: "runner_chip_matches_profile"
      severity: "error"

    - id: "runner_flash_region_matches_linker"
      severity: "error"

    - id: "runner_serial_baud_matches_console_route"
      severity: "error"
```

尤其是：

```text
board.debug.default_runner == profiles.default.runner_profile.default_runner
board.debug.default_probe == capability.runner.flash.witness.debug_probe
profiles.default.runner_profile.probe_protocol == board.debug.interfaces.swd
profiles.default.runner_profile.chip == hardware.mcu.probe_rs_chip
```

这些都应被显式检查。

---

## 9. `led.output` witness 里的 `device: "gpio"` 没有引用对象

`capability_expectations.led.output` 写的是：

```yaml
witness:
  device: "gpio"
  pin: "PC13"
  active_level: "low"
  feature: "console"
  command_path: "LED"
```

但 `hardware.peripherals` 里没有 `gpio` 这个对象。`PC13` 是 pin，但 `gpio` 不是已定义 peripheral。 

如果 v0 不建 GPIO controller，可以改成：

```yaml
led.output:
  expected: true
  witness:
    kind: "gpio_pin_output"
    pin: "PC13"
    board_io: "led0"
    active_level: "low"
```

如果要建 GPIO controller，则补：

```yaml
hardware:
  peripherals:
    gpioC:
      class: "gpio"
      compatible: "stm32-gpio"
      pins:
        - "PC13"
```

然后：

```yaml
led.output:
  witness:
    device: "gpioC"
    pin: "PC13"
    board_io: "led0"
```

现在写 `device: "gpio"` 会让 reference closure validator 失败，或者迫使 validator 特判字符串 `"gpio"`。

---

## 10. `led.output.feature: "console"` 语义不合理

LED 输出能力不应该由 `console` feature 提供。`led_command` 这个测试需要通过 console 发送命令，这是 test path；但 `led.output` 作为硬件/驱动能力，应依赖 GPIO/LED feature，而不是 console。 

建议拆开：

```yaml
features:
  gpio:
    enabled: true
    requires:
      - "driver.gpio"

  led:
    enabled: true
    requires:
      - "feature.gpio"
      - "board.user_io.led0"
```

然后 capability 改成：

```yaml
capability_expectations:
  led.output:
    expected: true
    witness:
      board_io: "led0"
      pin: "PC13"
      active_level: "low"
      feature: "led"
```

测试层保留：

```yaml
tests:
  led_command:
    requires:
      capabilities:
        - "console.serial_text_io"
        - "runner.flash"
        - "observation.serial_rx_tx"
        - "led.output"
      features:
        - "console"
        - "uart"
        - "led"
```

这样语义才干净。

---

## 11. `led_command` / `pwm_command` 目前更像“命令路径测试”，不是硬件输出测试

`led_command` 只发送：

```yaml
send: "LED TOGGLE"
expect: "OK"
```

`pwm_command` 只发送：

```yaml
send: "PWM 50"
expect: "OK"
```

但它们分别要求了：

```yaml
led.output
pwm.output
```

如果测试只检查串口返回 `OK`，它验证的是：

```text
应用命令解析路径存在
```

而不是：

```text
LED 真的翻转
PWM 真的输出 50% 占空比
```

这会让 test capability 过度声明。

建议二选一。

### 方案 A：保持当前测试方式，降低 capability 声明

```yaml
capability_expectations:
  app_command.led_control:
    expected: true
    witness:
      command_path: "LED"

  app_command.pwm_control:
    expected: true
    witness:
      command_path: "PWM"
```

测试改为：

```yaml
requires:
  capabilities:
    - "console.serial_text_io"
    - "runner.flash"
    - "observation.serial_rx_tx"
    - "app_command.led_control"
```

### 方案 B：保留 `led.output` / `pwm.output`，增加真实观测能力

```yaml
capability_expectations:
  observation.gpio_probe:
    expected: true
    witness:
      pin: "PC13"
      fixture: "logic_analyzer_or_gpio_probe"

  observation.pwm_probe:
    expected: true
    witness:
      pin: "PA8"
      fixture: "logic_analyzer"
```

测试改为：

```yaml
requires:
  capabilities:
    - "led.output"
    - "observation.gpio_probe"
```

和：

```yaml
requires:
  capabilities:
    - "pwm.output"
    - "observation.pwm_probe"
```

否则当前 `led.output` / `pwm.output` 会让测试覆盖看起来比实际更强。

---

## 12. `pwm.output` witness 还缺少 board-level 绑定

`pwm.output` 当前 witness 是：

```yaml
device: "tim1_ch1"
pin: "PA8"
driver: "tim1_pwm"
feature: "pwm"
```

但 board 层对应的是：

```yaml
board.user_io.pwm0:
  peripheral: "tim1_ch1"
  channel: 1
  pin: "PA8"
```

建议在 capability 里显式引用 board user_io 对象和 channel：

```yaml
pwm.output:
  expected: true
  witness:
    board_io: "pwm0"
    device: "tim1_ch1"
    channel: 1
    pin: "PA8"
    driver: "tim1_pwm"
    feature: "pwm"
```

否则 validator 只能检查 `tim1_ch1` 和 `PA8`，无法确认这个能力对应的是 board-level `pwm0`。 

---

## 13. `uart_probe` 和 `bench` profile feature 没有顶层 feature 定义

你现在有：

```yaml
profiles:
  uart_probe:
    features:
      uart_probe: true

  bench:
    features:
      bench: false
```

但顶层 `features` 里没有 `uart_probe` 和 `bench`。

如果 validator 做：

```text
所有 profile.features.* 必须在 features 顶层定义
```

那么这两个会失败。

建议补：

```yaml
features:
  uart_probe:
    enabled: false
    kind: "build_mode"
    requires:
      - "feature.uart"

  bench:
    enabled: false
    kind: "build_mode"
    supported: false
    reason: "unsupported on F103 in this stage"
```

或者把它们移出 `features`，放到：

```yaml
build_modes:
  uart_probe:
  bench:
```

不要让 profile 引用未定义 feature。

---

## 14. `reports.onboarding_test_manifest.semantic_sources` 只引用了 `profiles.default`

当前 report 的 semantic_sources 是：

```yaml
semantic_sources:
  - "tests"
  - "capability_expectations"
  - "features"
  - "profiles.default"
```

但 `cnc_bridge` 的 `applicable_profiles` 是：

```yaml
- "cnc_test"
```

这意味着 onboarding report 如果要覆盖所有 tests，就不能只依赖 `profiles.default`。 

建议改成：

```yaml
semantic_sources:
  - "tests"
  - "capability_expectations"
  - "features"
  - "profiles"
```

或者显式列：

```yaml
semantic_sources:
  - "tests"
  - "capability_expectations"
  - "features"
  - "profiles.default"
  - "profiles.cnc_test"
```

否则 `cnc_bridge` 的 profile 适用性检查会缺输入。

---

## 15. memory checker 的当前能力范围仍应降级表述

你已经在 `rtos.memory_policy.validation_scope` 中明确写了当前只做：

```yaml
flash_region_matches_linker
ram_region_matches_linker
heap_disabled
vector_table_origin_matches_boot
```

并注明暂不做：

```yaml
task_stack_budget
map_file_section_boundary
runtime_free_ram_budget
```

这很清楚，但也意味着当前原型还不能叫完整的：

```text
Memory/linker boundary checker
```

更准确应叫：

```text
Memory/linker region consistency checker
```

如果论文或阶段报告中写 boundary checker，需要补至少一个输入：

```yaml
build_outputs:
  map_file:
    path: "target/.../firmware.map"
    semantic_sources:
      - "rtos.memory_policy.sections"
      - "hardware.memories"
```

然后才能检查：

```text
.text/.rodata 是否越过 FLASH
.data/.bss/.uninit 是否越过 SRAM
MSP/task stacks 是否和 bss/heap 冲突
```

当前还只能做 linker region 层面的检查。

---

## 16. constraints 还缺少一组“引用闭合规则”

当前 constraints 主要是 memory、binding、test、runner 的少量规则。对于 v0 validator，建议补一组非常基础但关键的规则。

建议加入：

```yaml
constraints:
  reference:
    - id: "selected_device_exists"
      severity: "error"

    - id: "route_device_exists"
      severity: "error"

    - id: "route_pins_match_peripheral_pins"
      severity: "error"

    - id: "service_binding_matches_selected_device"
      severity: "error"

    - id: "capability_witness_refs_exist"
      severity: "error"

    - id: "test_required_capability_exists"
      severity: "error"

    - id: "test_applicable_profile_exists"
      severity: "error"

    - id: "profile_feature_refs_exist"
      severity: "error"

    - id: "user_io_used_by_tests_exist"
      severity: "error"

    - id: "fixture_required_by_test_exists_in_profile"
      severity: "error"
```

这组规则比更复杂的 generator 更应该先做。它能立刻把 IR 从“人工可读”推进到“机器可验证”。

---

## 17. 建议当前优先修改顺序

按影响 validator 的优先级，建议先处理这 6 个：

```text
1. 把 source 改成 sources，固化命名。
2. 处理 hash_required=true/hash=null 的策略。
3. 澄清 cnc_link 是 default runtime 必需，还是 cnc_test 专属能力。
4. 解决 ci_visible=false 与 HIL tests 的冲突。
5. 把 services.requires 从自由文本改成结构化引用。
6. 补 BSP / runner / reference closure 规则。
```

下一步再处理：

```text
7. 修正 led.output 的 witness 和 feature。
8. 区分 led/pwm command-path test 与真实硬件输出 test。
9. 给 pwm.output 增加 board_io/channel witness。
10. 补 profile feature 闭合：uart_probe / bench。
11. 让 report semantic_sources 覆盖 cnc_test。
12. 决定是否升级 memory checker 到 map-file boundary checker。
```

当前版本的主要问题已经不是“字段缺失”，而是 **若干语义边界尚未收紧**：runtime vs test fixture、CI-visible vs manual HIL、command-path test vs hardware-output test、artifact consistency vs hardware-truth consistency。这些如果不处理，后续 validator 会出现大量特判。
