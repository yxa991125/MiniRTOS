# 普通参考配置的资源支持条件

日期：2026-11-01。本轮仅做离线源码/实际ELF复核，没有设备访问、生产修改、新构建或栈根重算。

两种普通镜像的实际构造字段/Flash输入均确认四域权限为零，完整普通调用集合无FP/CONTROL写入；实际初始化选择eager。实际使用的typed IRQ策略为USART2优先级0、EXTI0优先级0x20，与原22阶段MSP模型一致；七类普通Handler链未发现SVC或FP/CONTROL活动。原空软定时器合同及panic成本保留。

因此普通四任务的合法FP业务与lazy配置不属于这两个固定镜像的启用路径；这不是取消通用内核授权FP、IRQ扩展帧或其他必选验收。6个实际配置正向检查、23个内存ELF反例拒绝及28个合成Handler指令拒绝通过；初版STR/STRD识别错误与修正保留。

完整资源仍需池/等待与背压证据归并、支持异常的动态资源覆盖和整体余量裁决；冻结Idle性能FAIL及最终N/K签收保持。本批不新增N关闭、不改冻结文档。详细依据、边界与复核入口见[本批报告](../../runs/mpu-reference-resource-scope/20261101-v1/REPORT.md)。

封存核对4687个文件通过，closeout SHA256为 `B922A21642A567A698B68F6B702E729428CCE959CBBB865F264A3C07733E47CC`。复核命令：

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe -B runs/mpu-reference-resource-scope/20261101-v1/seal.py --verify
```
