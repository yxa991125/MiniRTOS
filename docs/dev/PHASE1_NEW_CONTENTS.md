# 阶段 1 新增内容介绍

## 1. 文档目的
本文档面向不熟悉本项目近期变更的人，说明阶段 1 这轮到底新增了哪些内容、它们解决了什么问题、后续应如何使用。

## 2. 新增内容总览
本轮新增或显式收口的内容主要有五类：
- 默认 APP 的稳定启动接口
- `unsafe` 禁止区
- bench 脚本的多探针支持
- 阶段 1 边界文档
- 阶段 1 实施日志与阶段基线样本

## 3. 默认 APP 的稳定启动接口

### 新增内容
文件：
- `src/app.rs`
- `src/main.rs`

接口：
- `DefaultAppStacks`
- `DefaultAppTaskSet`
- `register_default_app(DefaultAppStacks)`

### 解决的问题
在这轮之前，`main.rs` 直接承接默认 APP 四个任务的创建细节。这样会带来两个问题：
- 启动编排和应用逻辑耦合
- 后续要替换默认 APP 时，需要回到 `main.rs` 大改

### 现在如何使用
- `main.rs` 只负责准备四块静态栈并调用 `register_default_app(...)`
- 默认 APP 的任务创建、心跳注册等细节由 `app.rs` 自己管理

### 工程意义
- 这是阶段 1 中最重要的“接口收口”结果之一
- 后续阶段替换为雕刻机桥接样板时，可以沿用同样的 boot-facing 模式

## 4. `unsafe` 禁止区

### 新增内容
纳入 `#![forbid(unsafe_code)]` 的区域：
- `src/app.rs`
- `src/app_protocol.rs`
- `src/platform/*`
- `src/device/*`（当前纳入的模块）
- `src/driver/*`

### 解决的问题
之前这些层虽然理论上应作为“高层安全区域”，但并没有编译期约束。结果是：
- 后续维护者可能把 `unsafe` 重新带回这些区域
- 阶段 1 所说的“边界收口”缺乏硬约束

### 现在如何使用
- 这些区域默认继续允许重构和扩展
- 但任何新代码都不能直接引入 `unsafe`
- 真正需要 `unsafe` 的工作，应下沉到更靠近框架或板级的地方，并明确说明原因

### 工程意义
- 这是后续做 Rust 安全性研究的第一步准备
- 它把“理论上的安全边界”变成了“编译器可检查的安全边界”

## 5. bench 脚本的多探针支持

### 新增内容
文件：
- `scripts/bench/collect_release_bench.ps1`
- `scripts/bench/collect_release_bench.md`

新增参数：
- `-Probe`

### 解决的问题
当 F411 和 F103 两把 ST-Link 同时在线时，旧版 bench 脚本会触发 `probe-rs` 的交互式 probe 选择，从而导致脚本失败。

### 现在如何使用
```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/bench/collect_release_bench.ps1 -Port COM6 -Probe 0483:374b:02290191523200213638414B -Runs 10
```

### 工程意义
- 这让 bench 脚本和现有 `flash/smoke/regression` 脚本的使用模型保持一致
- 多探针环境下，bench 入口终于具备非交互可复验能力

## 6. 阶段 1 边界文档

### 新增内容
文件：
- `docs/dev/PHASE1_BOUNDARY_RULES.md`

### 解决的问题
阶段 1 的目标是“收口底座”，但如果没有一份明确写出来的边界文档，后续执行者很容易只记住口头结论，无法判断：
- 哪些层已经定版
- 哪些接口算稳定入口
- 哪些地方仍允许继续变动

### 现在如何使用
后续阶段涉及到底座、平台门面、默认 APP、脚本入口的改动时，先看这份文档，再决定是否属于阶段 1 已冻结区域。

## 7. 阶段 1 实施日志

### 新增内容
文件：
- `docs/dev/PHASE1_IMPLEMENTATION_LOG.md`

### 作用
这份文档不是“计划”，而是“已完成工作记录”。它包含：
- 本轮实际做了什么
- 修改了哪些文件
- 跑了哪些验证
- 当前还剩什么残余问题

### 适用对象
- 项目负责人
- 需要复验阶段 1 成果的开发者
- 后续接手阶段 2 的执行者

## 8. 更新后的正式入口

### 变化
`README.md`、`TESTING.md`、`USER_GUIDE.md`、`DEVELOPER_GUIDE.md` 已统一调整为：
- 正式构建入口：`scripts/build/build_board.ps1`
- 正式烧录入口：`scripts/build/flash_board.ps1`
- 正式 smoke / soak / regression / bench 入口：各自对应的脚本

### 解决的问题
之前文档中仍存在把 `cargo build` / `cargo build --release` 当作正式多板入口的旧说法。对当前 `single crate + board feature + explicit target` 的工程形态来说，这会误导新接手者。

### 现在应怎么理解
- `cargo build` 仍可作为手工高级路径存在
- 但它不是阶段 1 之后的正式入口
- 只要是发布文档、测试文档、阶段复验，都应该优先走脚本入口

## 9. 新的阶段 1 验证样本

### 新增样本
- F411 smoke：`runs/smoke/20260418_225446_f411-nucleo/`
- F103 smoke：`runs/smoke/20260418_225519_f103rct6-generic/`
- F411 `120s soak`：`runs/soak/20260418_phase1_f411_120s/`
- F103 `120s soak`：`runs/soak/20260418_phase1_f103_120s/`
- compile-only regression：`runs/regression/20260418_225401/`
- compile-only regression 复验：`runs/regression/20260418_232329/`

### 它们的意义
这些样本共同证明：
- 双板 APP 主线仍可运行
- 阶段 1 的收口工作没有破坏默认 APP
- 当前底座已经适合进入下一阶段的控制样板设计

## 10. 当前仍需注意的残余问题
- `F103 UART` 长时抗干扰仍需继续积累样本
- `F411 bench` 当前硬件复验存在一次运行停在 `context-switch` 阶段后的现象

这两个问题都需要记录，但都不改变本轮最核心的结论：

**阶段 1 已经把工程底座收口到一个更稳定、更清楚、更适合继续开发的状态。**

## 11. 2026-04-20 收尾补充
新增样本：
- `runs/build/20260420_112714_f411-nucleo_release_app/`
- `runs/build/20260420_113211_f411-nucleo_release_bench/`
- `runs/build/20260420_112714_f103rct6-generic_release_app/`
- `runs/smoke/20260420_113043_f411-nucleo/`
- `runs/soak/20260420_113744/`
- `runs/bench/20260420_113220/`
- `runs/regression/20260420_113629/`

本轮新增确认：
- `F411` 当前 HEAD smoke 与 `1h soak` 已补齐，说明阶段 1 已冻结接口没有破坏默认 APP 主线
- compile-only regression 再次通过，说明板级脚本入口和 `board profile` 模型保持可用
- `24h soak` 已明确降为非阻塞长稳样本

本轮仍未关闭：
- `F411 bench` 当前 HEAD 复验仍停在 `bench: task_b entered` 后
- `F103` current-head smoke 已通过，但 `1h soak` 已失败，当前表现为长时命令失败与 UART/RX 退化
- 双板 `LED/PWM` 物理复核仍待人工补齐

因此，更准确的阶段判断是：

**阶段 1 的底座与阶段 2 输入边界已经基本准备好，但当时正式阶段门还没有完全关闭。**

## 12. 后续状态补记
在本文件形成后的继续收尾中：

- `F411 bench` 已恢复完整采集
- 双板 `LED/PWM` 人工物理复核已通过
- `F103 1h soak` 已通过显式 `ERR line_drop` + 受控重试闭环

因此，阶段 1 当前更准确的状态应为：
- 底座收口已完成
- 自动化阻塞项已关闭
- 剩余工作转为非阻塞优化项，而不是阶段门条件
