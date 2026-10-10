# 阶段 1 边界与冻结规则

## 1. 文档目的
本文档把阶段 1 已经收口的工程边界写成明确规则，供后续阶段直接复用。它回答三个问题：
- 哪些层的职责已经定版
- 哪些接口已经视为稳定入口
- 哪些区域在阶段 1 之后仍允许继续演进

## 2. 当前固定分层

### 2.1 框架层
- `src/arch/cortex_m/`
- `src/kernel.rs`
- `src/task/`
- `src/timer/`
- `src/sync/`
- `src/ipc/`
- `src/log.rs`

特点：
- 持有 RTOS 核心状态
- 允许保留必要的 `unsafe`
- 由框架负责调度、上下文切换、异常、定时、同步和健康信息聚合

### 2.2 平台门面层
- `src/platform/controls.rs`
- `src/platform/diagnostics.rs`
- `src/platform/uart.rs`
- `src/platform/watchdog.rs`

特点：
- 向上提供统一平台能力
- 向下调用 `device` / `bsp`
- 阶段 1 起纳入 `unsafe` 禁止区

### 2.3 设备与驱动层
- `src/device/`
- `src/driver/`

特点：
- 承接板无关能力包装和简单业务驱动
- 不直接持有调度器内部状态
- 阶段 1 起纳入 `unsafe` 禁止区

### 2.4 应用层
- `src/app.rs`
- `src/app_protocol.rs`

特点：
- 只做默认 APP 的协议解析、任务逻辑和状态回传
- 不直接依赖 HAL / PAC
- 阶段 1 起纳入 `unsafe` 禁止区

### 2.5 板级层
- `src/bsp/`

特点：
- 负责具体板卡的 HAL / PAC 绑定和资源映射
- 板差异必须主要收敛在这一层

## 3. 依赖方向
阶段 1 之后，默认允许的依赖方向固定为：

- `app -> platform/device/kernel`
- `driver -> device/platform`
- `platform -> device/bsp`
- `kernel -> task/timer/platform facade`
- `bsp -> HAL/PAC`

明确禁止：
- `app -> HAL/PAC`
- `app -> src/task/scheduler.rs` 等内核内部实现
- `kernel -> 某块板专属的 BSP 类型`
- 新脚本绕开 `board profile` 自行硬编码板参数

## 4. 已冻结的基础接口

### 4.1 启动与应用注册
- 默认 APP 的稳定 boot-facing 入口：
  - `app::register_default_app(DefaultAppStacks) -> Option<DefaultAppTaskSet>`

这个接口的含义是：
- `main.rs` 只负责准备静态栈和启动编排
- 默认 APP 内部如何创建四个任务、如何注册心跳，由 `app.rs` 自己负责

### 4.2 平台基础能力
以下能力在阶段 1 后视为稳定基础接口：
- `platform::uart`
- `platform::controls`
- `platform::diagnostics`
- `platform::watchdog`

这些接口可继续扩展，但不应再频繁改语义。

### 4.3 脚本入口
以下脚本已经收口为正式入口：
- `scripts/build/build_board.ps1`
- `scripts/build/flash_board.ps1`
- `scripts/build/new_board_scaffold.ps1`
- `scripts/test/run_app_smoke.ps1`
- `scripts/test/soak_default_app.ps1`
- `scripts/test/run_multiboard_regression.ps1`
- `scripts/test/run_host_tests.ps1`
- `scripts/bench/collect_release_bench.ps1`

阶段 1 之后：
- 发布文档、测试文档只引用这些正式入口
- 多板模式下，`cargo build` / `cargo build --release` 不再作为正式入口

## 5. `unsafe` 禁止区
阶段 1 已经把以下模块纳入编译期 `unsafe` 禁止区：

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

含义：
- 这些区域继续允许重构和扩展
- 但默认不允许引入新的 `unsafe`
- 若后续确需打破这一约束，应先说明为什么必须越过该边界

## 6. 未冻结区域
以下内容在阶段 1 结束后仍允许继续演进：
- 雕刻机桥接协议
- 高层命令调度模型
- AGV / 机械臂专用控制抽象
- 更高层的控制状态机
- `kernel/task` 内部的 `unsafe` 收口方案
- `F103 UART` 抗干扰后续优化
- `F411 bench` 当前硬件复验问题的定位和修复

## 7. 对阶段 2 的约束
阶段 2 进入时，应遵守以下约束：
- 业务样板优先建立在 `app::register_default_app`、`platform::*`、`device::*` 这些稳定接口上
- 不以实现雕刻机桥接为理由重新改写多板脚本体系
- 不以实现桥接协议为理由直接下探到 HAL / PAC

## 8. 一句话结论
阶段 1 的核心结果不是“功能更多”，而是：

**默认 APP、平台门面、设备包装和正式脚本入口已经有了明确边界，可以作为下一阶段控制样板的稳定底座。**
