# 原生混合上下文夹具的 Idle PSP 边界

## 当前结论

本批承接[新候选的条件 MSP 复核](MPU_NATIVE_IDLE_MSP_2026-11-04.md)，对同两份实际 ELF 补齐此前保持未知的 Idle 普通链。没有改生产代码、重新构建或访问设备。

| 项目 | Debug | Release |
|---|---:|---:|
| ELF SHA-256 | `006F784C705501707CB0A72C216DC4690DBDAA29697837013E383F2444EB2B27` | `02A80E77BF22A2692F1C5CC4DDBF5F226C89F7E4C404411BFF92DA1369E9116D` |
| Idle 普通软件调用链 | 164 B | 8 B |
| 基本帧算术界，普通链 + 76 B | 240 B | 84 B |
| 本批采用的保守扩展帧界，普通链 + 212 B | 376 B | 220 B |
| 原 Idle 栈 | 512 B | 512 B |
| 与采用界的静态差额 | 136 B | 292 B |

使用扩展帧界，不依赖“Idle 一定始终处于基本帧状态”的未经运行验证断言。212 B 保留 104 B 软件现场、104 B 硬件现场及最大 4 B 对齐填充；嵌套 Handler 使用 MSP，不重复加到线程 PSP。静态差额不是实测余量或 WCET。

## 不可达回调的依据

本批没有把任意软定时器回调成本填零。复用既有 `direct.py::close_idle` 的完整空提示检查，只对当前 crate 身份和已经闭合的原子加载模型作适配：

- 当前 `kernel::init` 在调度启动前初始化定时器，所有槽为 None，待处理队列为空，私有 AtomicBool 提示为 false。
- 完整本地 Rust 调用来源盘点中，注册相关名字仅出现在 `soft_timer.rs`、内核转发包装及 Bench。实际 native 构建不是 Bench；两份 ELF 均未链接这些注册 API。
- 在该封闭配置中，tick 只能从已有 Some(timer) 推送回调；没有注册就保持全 None。取消/清理不会创建回调，因此空提示保持 false。
- 对实际 ELF 核对提示的私有 BSS 对象、单字节 AtomicBool DWARF 类型与位置、Acquire 加载、准确分支条件、完整 dispatch/Idle 指令及 WFI 叶函数。
- 只从模型中移除由上述不变量证明不可达的 `dispatch_ready` 调用边，其机器代码和未解析回调仍保留；不是给通用 `dispatch_ready` 函数签零成本合同。
- Debug 保留此前在同 ELF 完整证明的 Ordering 原子加载全部调用、panic 路径和栈成本，不将其重置为原始未解析图，也不只保留实际 Acquire 分支。

在修改同一封闭源码、增加定时器注册、启用 Bench、引入未知可信回调或任意特权内存写入后，此合同不再适用。可信 Rust/编译器/ABI、被调方私有内存和既定 IRQ 拓扑仍是前提；不覆盖 DMA 或恶意可信代码。

## 检查与证据边界

Debug 13、Release 11 次定向拒绝检查通过，涵盖保存序言、提示地址/条件、不可达调用、WFI、Acquire 顺序/屏障、注册 API 出现、初始提示改变、漏计帧/普通成本、扩大栈和冒充动态余量。指令变异只作用于内存中的 ELF 副本；来源变异为显式宿主模型输入，不修改生产文件，不冒充真实 CPU 实验。

现有十四根普通链和二十二阶段 MSP 结果保持原范围；新增 Idle 合同补的是线程 PSP，不能以此宣称微秒、运行水位、原 Debug Idle 进度失败或 N18 已完成。普通 APP、旧候选、原失败、冻结 Goal 与已有封存文件均不改写。

为后续正式观察器接入保留了当前 `context_resource_observation.py` 的逐字节版本；本批证据仍绑定保留时的旧版本。后续若改工具，必须明确解析历史绑定，不得忽略旧哈希或将旧实机结果转签新 ELF。

证据：[本批目录](../../runs/mpu-native-idle-psp/20261104-v1/)、[Idle 结果](../../runs/mpu-native-idle-psp/20261104-v1/idle-result.json)、[封存](../../runs/mpu-native-idle-psp/20261104-v1/closeout.json)。
