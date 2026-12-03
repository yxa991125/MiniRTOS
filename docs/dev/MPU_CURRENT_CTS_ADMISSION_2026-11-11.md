# 当前 Release 日志背压采集准入

## 本批结果

普通 B8F Release 的日志背压工具完成精确镜像绑定及 49 组离线回归。
一次正式实机尝试在串口负载的旧镜像限制处停止，尚未产生 CTS 队满样本。
遗漏已作局部修正并完成离线回归；本批不再次操作板卡。

冻结 Goal、100 us / 100 us / 20 ms 门槛、生产代码和原失败均保留。
当前普通候选的 156 个生产输入与回执逐项一致；未重新构建、烧录或复位。

## 已确认事实

| 项目 | 结果 |
| --- | --- |
| 上批资源封存复核 | 修改本批工具前，2085 文件及 7 工具 SHA-256 一致 |
| 当前 Release | B8F1AF5877A9A28554DBFCB6973834365ADE260EED28AD10E5696B803EE6AE69 |
| UART pending-copy / block 返回 | 实际 ELF 前缀核对，返回点 0800C0FC |
| Idle 专属调用点 | 08013FE6，目标共享 WFI 为 08018D04 |
| 诊断/可靠通道布局 | owner 20000404 / 13268 B，槽位 20000614 / 20000640，stride 44 B |
| 旧候选映射 | 43E 的 080140EE 保留，解析器拒绝把旧站点用于 B8F |
| 最终离线回归 | 49 组通过，包含实际 PowerShell 准入条件的 12 个组合 |
| 本次设备核对 | 唯一 ST-Link / COM6 相符，123360 B 全部 Flash 字节匹配 |

新工具继续使用原 60 秒观察、50 秒 CTS、55 秒提交门控、恢复后 3 秒回复、
零重试及双读/所有权恢复规则。当前资源预算与同镜像小时/独立资源 epoch 仍由
原 `reference_resources.py` 验证，未修改验证器、旧小时或预算。

## 正式尝试的停止位置

原始目录：`runs/mpu-reference-cts-hil/20261111-225838-63b7d7/`。
串口工作进程退出码 1，原错误为
`APP_PRESSURE_CONFIG: CtsLogSaturation requires the exact ordinary 43E Release receipt`。

该限制位于 `soak_default_app.ps1` 的端口打开之前。采集器没有进入 query/arm，
未生成 `cts.owned`，未设置 CTS/PA0 或采集队列；observer 与负载进程均已终止。
Flash 读取事务报告恢复原 debug freeze 并 resume，但没有新的暖运行 smoke，
不把这个工具拒绝写成运行状态验收，也不把 `restored=false` 解释成 CTS 清理失败。

局部修正只为该显式模式增加精确 B8F 白名单，仍拒绝 Debug、未知哈希与其他配置。
离线测试直接解析完整生产 PowerShell AST，并执行其唯一镜像条件；不打开端口。
首次离线批次中旧比较器测试替身和冷/暖 smoke 夹具的 4 个错误同样保留。

## 证据与下一步

- 最终 49 组：`runs/reference-current-cts-tests/20261111-230111-0f872f/`。
- 修正前 42 组通过：`runs/reference-current-cts-tests/20261111-225648-169e3f/`。
- 最初离线错误：`runs/reference-current-cts-tests/20261111-225500-ded5de/`。
- 本批源码前件、复核与封存：`runs/mpu-current-cts-binding/20261111-v1/`。

下一小批核对端点和完整 Flash 后执行一次相同协议，不重复资源小时长稳或八格实验。
只有实际观测诊断队满/丢弃、可靠输出守恒、成员/feed 进度及原状态恢复，才交付该实机子项。
时基总误差与 SVC 指标仍独立处理，旧性能 FAIL 不变。本批没有新增 N 项关闭，
必选条目关闭率维持 18/24，即 75%；整体目标保持进行中。

工具说明已同步 `scripts/test/run_mpu_hil.md` 与专用测试说明；本批不改变用户 APP 接口，
不改根目录正式入口或冻结文档，开发与测试详情由本独立记录及原始目录承载。
