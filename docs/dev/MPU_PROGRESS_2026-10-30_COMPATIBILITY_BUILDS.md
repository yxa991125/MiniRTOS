# 多板兼容构建回归

## 本轮范围

对应冻结 TODO 的 N23 编译与镜像身份子项。近期共享源码已有变化，旧 F407/F303/F103RC、F411 可信 APP 和 Bench 构建不能直接冒充当前来源。本轮仅补过期构建，不修改生产代码、测试脚本或冻结文档，不操作板卡。

## 结果

正式入口 `scripts/test/run_multiboard_regression.ps1`，显式矩阵、`-IncludeBench -SkipSmoke -FlashOnSmoke false`。回执：`runs/regression/20261030_000557`。

| 配置 | 结果 |
| --- | --- |
| F411 可信 APP debug / release | 本轮两次构建通过 |
| F407VET6、F303VCT6、F103RCT6 可信 APP release | 本轮三次构建通过 |
| F411 可信 Bench release | 本轮构建通过，不声明隔离 |
| F103C8 可信 APP release | 复用 `20261029_210556_7dcf9b`，156 项记录来源及实际 ELF 哈希匹配 |
| F411 正常受保护参考配置 release / debug | 复用 `20261029_205825_b72ab1` / `20261029_210236_9b2e8c`，来源及实际 ELF 哈希匹配 |

共新增六次构建，失败零次。回归入口的两项 SKIP 分别为原有可选 F103 debug 和本轮明确禁用的硬件 smoke，均不记作通过。

对以上九份实际 ELF 执行既有 `run_firmware_identity_tests.ps1 -BuildMatrix`：67 项通过，包含九份实际镜像、身份混淆/非法 ELF 和六个受阻断的烧录拒绝控制。回执：`runs/firmware-identity/20261030-000747-2cd69a`。该套件没有设备访问，不能证明任务权限或板级运行。

精确构建目录、ELF 哈希、来源、原始日志和汇总位于 `runs/mpu-compatibility-builds/20261030-v1`。旧构建和失败样本未改写。

## 未关闭边界

这补齐了当前五板可信 release、F411 可信 debug/Bench 的编译证据，并核对了原受保护参考候选身份；不关闭整个 N23 或整体 Goal。无新硬件连接、烧录、QEMU 执行、静态栈重审或性能结论。

目标 SWD 最近仍为 `JtagNoDeviceConnected`，等待上一轮已提出的外部连接诊断结果，不再次尝试连接。实际权限/FP、性能、压力、watchdog 和长稳等必需验收仍待完成。TODO、架构与四份根入口文档哈希保持不变，本轮记录仅写入新文件。
