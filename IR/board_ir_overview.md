IR_File_Description
## YAML 顶层结构

1. ir_version
2. metadata
3. target
4. workspace
5. sources
6. hardware
7. board
8. fixtures
9. rtos
10. features
11. profiles
12. artifacts
13. reports
14. tests
15. constraints
16. capability_expectations
17. waivers

---

## 1. ir_version

描述当前 IR 文件的格式版本。

包含内容：

- 当前 IR schema / 文件格式版本号，例如 `"0.2"`。

---

## 2. metadata

描述当前 IR 文件本身的基本信息。

包含内容：

- id：IR 文件唯一标识。
- name：IR 文件名称。
- owner：所属项目或维护者。
- updated：最后更新时间。
- status：当前验证或维护状态。
- description：该 IR 文件覆盖的开发板适配范围说明。

---

## 3. target

描述当前 IR 面向的目标平台。

包含内容：

- board_id：开发板 profile id。
- board_revision：开发板硬件版本。
- mcu_id：MCU 型号。
- rtos_id：RTOS 名称或 id。
- rtos_version：RTOS 版本。
- backend：适配后端类型。
- cargo_feature：启用该 board 的 Cargo feature。
- target_triple：编译目标 triple。

---

## 4. workspace

描述路径解析和工作区环境。

包含内容：

- root_env：repo 根目录对应的环境变量。
- path_style：路径书写风格，例如 repo-relative。

---

## 5. sources

描述 IR 信息来源。

包含内容：

- datasheet / reference manual：芯片手册、参考手册等 canonical source。
- board_spec / board_profile：项目内 board 配置来源。
- linker_script：linker memory 文件来源。
- bsp_uart：BSP/Rust 源码来源。
- cargo_features：Cargo feature 配置来源。

每个 source 通常包含：

- type：来源类型。
- title：来源名称或路径。
- version：来源版本。
- role：该来源在 IR 中的角色。
- trust_level：可信等级。
- hash_required / hash：是否需要 hash 以及当前 hash。
- used_for：该来源用于支撑哪些 IR 语义。

---

## 6. hardware

描述硬件层事实。

包含内容：

- mcu：MCU 基本信息，如 vendor、family、part、core、arch、probe_rs_chip。
- memories：存储区域，如 flash0、sram0，包含 origin、size、type、writable 等。
- clocks：时钟树和频率，如 hsi、sysclk、apb1、apb2。
- interrupts：中断资源，如 USART IRQ、SysTick IRQ。
- pins：引脚定义，如 PA9、PA10、PB10、PC13。
- peripherals：外设定义，如 GPIO、USART、TIM、SysTick。

---

## 7. board

描述开发板级别的适配语义。

包含内容：

- identity：开发板身份信息，如 vendor、name、revision、hardware_validation。
- routes：板级连线路由，如 App UART 到 USB-TTL、CNC UART 到外部 bridge。
- debug：调试接口和 runner，如 ST-Link、SWD、probe-rs。
- boot：启动方式、vector table 起始地址、bootloader 区域。
- user_io：用户可见 IO，如 LED、PWM 输出。

---

## 8. fixtures

描述测试或观测所需的外部 fixture。

包含内容：

- manual_usb_ttl_adapter：本地 USB-TTL 串口适配器。
- external_grbl_or_pc_bridge：CNC bridge 测试所需的外部设备或 PC bridge。

每个 fixture 通常包含：

- type：fixture 类型。
- role：fixture 角色。
- route：关联的 board route。
- ci_visible：是否能在 CI 中直接观测。
- notes：说明。

---

## 9. rtos

描述 RTOS 侧的适配语义。

包含内容：

- assumptions：RTOS 运行假设，如 privilege mode、MPU、tick、allocator。
- memory_policy：RTOS 内存布局策略，如 code/data region、sections、stack、heap。
- services：RTOS 服务，如 console、cnc_link、system_timer、panic_output、logging。
- drivers：驱动抽象，如 stm32_usart、cortex_m_systick、stm32_gpio、tim1_pwm。

---

## 10. features

描述构建 feature 和能力 feature。

包含内容：

- cargo：Cargo feature 绑定信息。
- uart / console / cnc_link / systick / gpio / led / pwm：板级能力 feature。
- shell：当前未启用的 shell 能力。
- uart_probe / bench：构建模式或测试模式 feature。

每个 feature 通常包含：

- enabled：默认是否启用。
- requires：依赖的 driver、service、feature 或 board.user_io。
- kind / cargo_feature / supported / reason：可选的扩展说明。

---

## 11. profiles

描述不同构建或测试 profile。

包含内容：

- default：默认硬件验证 profile。
- uart_probe：UART probe 固件 profile。
- bench：bench profile，当前阶段可能不支持。
- cnc_test：CNC bridge 测试 profile。

每个 profile 通常包含：

- extends：继承的父 profile。
- description：profile 说明。
- features：该 profile 启用或关闭的 feature。
- fixtures：该 profile 可用的 fixture。
- service_binding：服务到外设的绑定。
- memory_profile：flash/ram/linker 配置。
- runner_profile：runner、chip、baudrate 等配置。
- test_enables：该 profile 专属启用的测试。

---

## 12. artifacts

描述由 IR 约束或验证的工程文件。

包含内容：

- linker_script：linker memory 文件。
- board_profile：board_profiles.json 中的 profile。
- board_spec：board_specs.json 中的 board spec。
- bsp_uart：BSP/Rust UART 绑定文件。
- feature_config：Cargo.toml feature 配置。

每个 artifact 通常包含：

- path：文件路径。
- kind：artifact 类型。
- generated：是否生成文件。
- entry / feature：文件中的具体入口或 feature。
- semantic_sources：该 artifact 由哪些 IR 语义对象约束。
- validator.rules：后续应检查的规则列表。
- notes：说明。

---

## 13. reports

描述生成型报告。

包含内容：

- onboarding_test_manifest：board onboarding 测试报告 manifest。

每个 report 通常包含：

- kind：报告类型。
- generated：是否生成。
- generated_by：生成命令。
- path_pattern：输出路径模式。
- generated_in_repo_root：是否生成在 repo root 中。
- semantic_sources：报告依赖的 IR 对象。
- validator.rules：报告相关验证规则。

---

## 14. tests

描述 IR 声称支持的测试。

包含内容：

- uart_ping：通过 App UART 发送 PING 并期待 PONG。
- boot_smoke：启动 smoke test。
- default_app_soak：默认应用 soak test。
- cnc_bridge：CNC bridge HIL 测试。
- led_command：LED 命令路径测试。
- pwm_command：PWM 命令路径测试。

每个 test 通常包含：

- type：测试类型。
- description：测试说明。
- execution：执行模式，如 manual_hil、ci_visible。
- requires.capabilities：测试依赖的 capability。
- requires.features：测试依赖的 feature。
- requires.fixtures：测试依赖的 fixture。
- command：发送命令、期望输出、脚本或超时。
- applicable_profiles：适用 profile。

---

## 15. constraints

描述 IR 中声明的验证约束。

包含内容：

- memory：内存和 linker 相关约束。
- binding：board profile、BSP、UART、PWM 等绑定约束。
- test：HIL 测试和 fixture 约束。
- runner：debug runner、probe、chip、flash region 约束。
- reference：IR 内部引用闭合约束。

每条 constraint 通常包含：

- id：规则 id。
- severity：严重级别，如 error、warning。
- description：规则说明。
- enabled_if：可选启用条件。

---

## 16. capability_expectations

描述当前 board profile 预期具备的能力，以及证明这些能力的 witness。

包含内容：

- console.serial_text_io：console 串口文本 IO。
- cnc.external_serial_link：CNC 外部串口链路。
- runner.flash：烧录运行能力。
- observation.serial_rx_tx：串口收发可观测性。
- observation.console_output：console 输出可观测性。
- observation.cnc_serial_rx_tx：CNC 串口收发可观测性。
- app_command.led_control：LED 命令路径。
- app_command.pwm_control：PWM 命令路径。
- led.output：LED 物理输出能力。
- pwm.output：PWM 物理输出能力。

每个 capability 通常包含：

- expected：是否期望该能力成立。
- witness：证明该能力的 IR 对象引用和参数。

witness 常见字段：

- service、device、route、driver、feature。
- fixture、host_side、ci_visible。
- debug_probe、runner、probe_protocol、chip、flash_region。
- board_io、pin、channel、active_level。
- command_path、source、output_capability。

---

## 17. waivers

描述已知例外或暂时接受的不一致。

包含内容：

- bsp_module_historical_name：BSP 文件名历史遗留说明。
- no_c8t6_hardware_claim：C8T6 仅 compile-only、不作为硬件验证目标的说明。

每个 waiver 通常包含：

- id：waiver id。
- applies_to：作用到的 IR 路径。
- reason：保留该例外的原因。