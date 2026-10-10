# 阶段 1 正式收尾确认

## 1. 文档目的
本文档用于给出阶段 1 的正式收尾结论，明确：

- 阶段 1 的退出条件是否满足
- 当前可作为阶段 2 输入的稳定边界有哪些
- 已关闭与未关闭的事项分别是什么

本文档不是历史过程日志。历史实现过程请看：

- `docs/dev/PHASE1_IMPLEMENTATION_LOG.md`
- `docs/dev/PHASE1_NEW_CONTENTS.md`
- `TEST_LOG.md`
- `DEV_LOG.md`

## 2. 结论
截至 `2026-04-22`，**阶段 1：工程底座收口已完成正式收尾**。

更准确地说：

- 阶段 1 的阻塞项已经关闭
- 阶段 2 所依赖的基础接口、脚本入口、双板基线与发布文档已经形成稳定输入
- 后续保留项已降级为非阻塞优化项，不再构成阶段门条件

## 3. 阶段 1 退出条件核对

### 3.1 工程结构稳定
已满足。

当前结构已经固定为：

- `arch`
- `kernel/task/timer/sync/ipc/log`
- `platform`
- `device`
- `bsp`
- `app`

阶段 1 期间已完成目录整理、脚本分层、文档分层，当前不再需要继续为进入阶段 2 重做仓库骨架。

### 3.2 基础接口稳定
已满足。

当前已冻结并可作为阶段 2 依赖输入的基础接口包括：

- `app::register_default_app(DefaultAppStacks)`
- `platform::{uart, controls, diagnostics, watchdog}`
- `board profile + build/test scripts`

这些接口已在当前双板复验中持续使用，未出现因接口漂移导致的回归。

### 3.3 脚本与文档可信
已满足。

当前正式入口已经收口为：

- 构建：`scripts/build/build_board.ps1`
- 烧录：`scripts/build/flash_board.ps1`
- smoke：`scripts/test/run_app_smoke.ps1`
- soak：`scripts/test/soak_default_app.ps1`
- host tests：`scripts/test/run_host_tests.ps1`
- bench：`scripts/bench/collect_release_bench.ps1`
- 多板回归：`scripts/test/run_multiboard_regression.ps1`

对应发布与测试口径已经同步到：

- `README.md`
- `TESTING.md`
- `docs/release/USER_GUIDE.md`

### 3.4 双板基线可信
已满足。

#### F411
已确认：

- APP 构建通过
- smoke 通过
- `1h soak` 通过
- bench 复验通过
- `LED/PWM` 物理复核通过

#### F103
已确认：

- APP 构建通过
- smoke 通过
- `900s soak` 通过
- `1h soak` 通过
- `LED/PWM` 物理复核通过

说明：

- `F103` 的 `1h soak` 最终不是通过“彻底消除物理链路受损行”关闭，而是通过：
  - 显式 `ERR line_drop`
  - 上位机侧受控重试
 形成了**工程上可接受的恢复闭环**

这符合当前项目“先工程完整性，再继续优化”的阶段原则。

## 4. 已关闭的阶段 1 原阻塞项

### 4.1 F411 bench 阻塞
已关闭。

结论：

- 根因是 bench 固件错误启用了 `AppUart`
- 修复后当前 HEAD 已恢复完整 bench 采集

### 4.2 F103 `1h soak` 命令失配
已关闭。

结论：

- 旧问题中的任务失活、`stale`、overflow 退化已消失
- 当前通过显式 `ERR line_drop` + 受控重试，使 `1h soak` 达到 `commands_failed=0`

关键样本：

- `runs/soak/20260422_f103_retry_1h/`

### 4.3 双板 `LED/PWM` 物理复核
已关闭。

结论：

- 双板均已完成 `LED ON/OFF/TOGGLE`
- 双板均已完成 `PWM 0/50/100`
- 当前板级控制引脚映射与默认 APP 控制链路可视为已闭环

## 5. 当前保留项
当前仍保留的事项有，但它们**不再属于阶段 1 阻塞项**：

### 5.1 `24h soak`
定位：

- 非阻塞长稳样本积累

意义：

- 用于后续工程可信度补强
- 不作为当前进入阶段 2 的前置条件

### 5.2 F103 链路误码进一步优化
定位：

- 非阻塞工程优化项

意义：

- 继续降低 `ERR line_drop`
- 继续降低 `command_retries`

说明：

- 当前已经有恢复闭环
- 所以后续目标是“优化质量”，不是“修复阶段阻塞”

## 6. 阶段 2 可直接依赖的输入
阶段 2 现在可以直接建立在以下输入之上：

### 6.1 板级输入

- `f411-nucleo`
- `f103rct6-generic`

### 6.2 应用启动入口

- `app::register_default_app(DefaultAppStacks)`

### 6.3 平台能力入口

- `platform::uart`
- `platform::controls`
- `platform::diagnostics`
- `platform::watchdog`

### 6.4 正式脚本入口

- `scripts/build/build_board.ps1`
- `scripts/build/flash_board.ps1`
- `scripts/test/run_app_smoke.ps1`
- `scripts/test/soak_default_app.ps1`
- `scripts/test/run_multiboard_regression.ps1`
- `scripts/bench/collect_release_bench.ps1`

### 6.5 当前可信测试基线

- F411 APP smoke / `1h soak`
- F411 release bench
- F103 APP smoke / `900s soak` / `1h soak`
- 双板 `LED/PWM` 物理复核

## 7. 一句话判断
**阶段 1 已完成正式收尾，项目可以进入阶段 2 的控制样板开发。**
