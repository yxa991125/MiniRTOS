# 完整 QEMU 回归与启动夹具修复

## 本轮交付

对应冻结 TODO 的 N18/N20 和相关服务回归子项，使用既有正式入口 `scripts/test/run_qemu_mpu.ps1`，默认完整 42 类用例、host 虚拟时钟和原有截止。未操作 F411，未修改生产内核、产品链接布局、内存容量或优化级别。

## 发现与修复

首次 release 完整 163 次 CPU 执行通过；debug 在完成 78 次 CPU 执行后，构建 `protected-startup` 时 FLASH 超出最多 480 B。原始回执分别保存在 `runs/qemu-mpu/20261030-140309-8b9e31` 和 `20261030-141143-f97726`，失败未改判。

正常启动夹具错误继承默认 `mpu-probe`，虽然所有 APP 原型权限均为零，仍编译保留了原型 SVC 分派。修复仅限测试配置：

- 正式 runner 对整个 `protected-startup` 家族显式选择 `--no-default-features --features mpu`，联合负载也沿用该边界。
- QEMU build.rs 拒绝该家族混入 `mpu-probe`；测试主程序在正常配置只保留 CASE 标识，不编译原型任务模块。
- 原有可信 SERVICES 安装观察继续保留，不增加业务服务或调用者权限。
- 每个变体必须输出一次 `STARTUP_AUTH probe_compiled=false`。全部既有 26 个启动变体及解析、回滚、等待、健康、容量和输出断言保留。

修复后的 debug 正常启动在原 512 KiB FLASH 限制下成功链接并执行，没有采用扩容、删除用例、降低 debug 级别、延长期限或重试挑样。修复前的 187 项源码版本另存于本批 `pre-fix-inputs/`。

## 当前结果

| 配置 | 结果 | 回执 |
| --- | --- | --- |
| 完整 release | 42 类、163 次 CPU 执行通过 | `runs/qemu-mpu/20261030-142156-5e4c36` |
| 完整 debug | 42 类、163 次 CPU 执行通过 | `runs/qemu-mpu/20261030-143101-2f3354` |
| 正常/既有 PendSV 启动的计数钩子 release / debug | 各 2 次 CPU 执行通过 | `runs/qemu-mpu/20261030-143930-003cb6`、`20261030-144054-5a1422` |
| 定向 debug 正常启动 | 1 次 CPU 执行通过 | `runs/qemu-mpu/20261030-142054-6f5239` |
| 宿主全量 | 按 159 项未变来源复用：577 次执行、559 个不同名称 | `runs/host-tests/20261029-205723-89ab62` |
| 调度契约 debug / release | 按各 20 项未变来源复用：各 13 确定性交错及 1 真实 SVC/SysTick/PendSV 闭环 | `runs/qemu-scheduler/20261029-153504-contract-f8f44d`、`20261029-153530-contract-00e110` |

完整矩阵覆盖现有越域/guard/XN、等待和消息截止/回绕、正常 ABI、基本/扩展及对齐现场、浮点初始化/保持/禁用/撤权、异常/故障和四任务参考配置等用例。以上是各夹具精确定义下的 CPU 模型结果，不是“全部程序均安全”或 F411 实机证明。原有 Sender/CNC 用例仅作为既有回归保留，不重新纳入首版必选业务。

编译日志仍含既有 unused import 和 `mpu-rx-latency` 的 check-cfg 警告，未在本轮顺手重构。全部原始日志、配置、固件哈希及当前来源汇总于 `runs/mpu-full-qemu-regression/20261030-v1`。

## 证据衔接与边界

产品固件及其静态图分析输入未变，不重做原生栈/布局分析。旧计数预算的传递来源中有且只有四个 QEMU/runner 文件发生变化；旧版本保留，新 CPU 回归通过后，以 `runs/mpu-reference-counter-budget/20261030-v1/summary.json` 显式刷新这四项来源。原 native bounds、64 B 差额门槛和未接受的运行余量均不改变，父证据不覆盖或改写。release/debug 计时镜像须分别通过严格离线 preflight；旧预算不能绕过漂移检查继续使用。

本轮未关闭完整 N18/N20、资源、性能或整体 Goal，也未将历史 FAIL 追溯改判。TODO、架构和四份根入口文档保持原哈希。实机权限/FP、正常/错误/压力负载、物理计时、watchdog、长稳仍待对应证据，当前 F411 SWD 阻塞尚无恢复结果。根日志和发布基线不改写，本文件记录本轮变化与测试。
