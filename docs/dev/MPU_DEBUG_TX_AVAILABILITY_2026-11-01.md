# Debug TX 暂不可用夹具离线验证

## 结论

针对冻结 K11.4 的 UART 暂时不可用与恢复要求，新增可显式选择的 EXTI0 暂停采集事务，完成当前普通双镜像的原生绑定和离线回归。当前正式 HIL 及 soak 尚未接入该选项，本批没有设备访问，也没有新增 N 项关闭。旧 512 B 输入继续由正式准入拒绝；串口输入、容量、优先级、时间片和截止均不改。

## 路径与刺激

参考配置的 USART2 快速 IRQ 捕获 RX，并关闭 TXEIE、置 EXTI0 pending；EXTI0 负责从 TX 环写入 UART 及调用内核完成协议。RX worker 使用轮询读取和 sleep，不依赖 EXTI0 唤醒。四任务授权不包含 UartDrain；TX worker 的提交只向环复制，空间不足时调用有限 UartWaitTx。相关源码为 `f411_nucleo.rs`、`reference_app_config.rs`、`rx_worker_services.rs`、`tx_worker_services.rs` 及 `uart_runtime.rs`。

因此，临时禁用 NVIC IRQ6（EXTI0）是一个可验证的服务可用性注入方向，而不是增加 UART 输入量。USART2 IRQ38 和 SysTick 保持启用；不写 UART 数据/状态寄存器，不改变优先级，不清 pending，不预填业务或内核队列。当前判断来自源码审查，尚未证明原四 STAT 在实机上必然命中 TxReady，也不把离线构造的满环现场当成物理可达性证据。

## 已实现的采集事务

`reference_backpressure_capture.command/parse` 的 `pause_tx=True` 仅接受当前普通 Debug D9A7E8AF 和独立 `debug-tx-pause.armed` 门控；默认路径不操作 NVIC，也不启用旧 unknown-command 刺激。

1. 拒绝已有 halt、freeze 或 FPB 比较器；核对并安装本次唯一原生阻塞断点。
2. 读取 NVIC 两个 enable bank，要求 EXTI0、USART2 原本均启用；仅向 ICER0 写 `0x40`。回读要求除 EXTI0 外全部位不变，随后才独占发布带 token 的门控。
3. 沿用 10000 ms 断点等待和两遍固定 RAM/寄存器观察。停核后及采集结束分别确认 IRQ enable 状态仍与暂停回读一致；原票据、TxReady、保存帧和 PendSV 判据不变。
4. 正常或事务内失败均仅用 ISER0 的 `0x40` 恢复本次拥有的 enable 位，回读匹配原两 bank 后才允许 resume。恢复失败记清理未验证，若已停核则不恢复执行；不清 pending 或覆盖其他 IRQ 配置。

暂停窗口属于明确的故障注入，不是普通性能测量。Tcl 事务内的恢复不替代传输中断/观察进程终止后的正式外部清理。

## 原生绑定与测试

当前 Debug 阻塞调用/返回地址为 `0x08022DB8/0x08022DBC`；当前 Release 为 `0x0800C0F8/0x0800C0FC`，不能沿用前候选的 Release 地址。准入继续核对完整 ELF SHA、实际调用目标、pending 复制指令前缀、DWARF 布局与固定范围，不只是增加地址白名单。两构建各 156 项生产输入均与当前工作树一致。

| 执行 | 结果 | 边界 |
| --- | --- | --- |
| [首次原生测试](../../runs/reference-backpressure-tests/20261101-164607-242eee/result.json) | 32 项中 1 error | 测试预期地址表漏登当前候选，原始日志和源码快照保留 |
| [当前双镜像测试](../../runs/reference-backpressure-tests/20261101-164739-91af25/result.json) | 32 项通过 | 原 24 项及新增 8 项 TX 暂停方法；含实际 Tcl 解释执行、注入失败及记录破坏，不是目标 CPU 执行 |
| [既有路径定向回归](../../runs/mpu-tx-pause-offline/20261101-v1/result.json) | 13 项通过，0 skip | 既有默认采集、清理、错误拒绝及当前 Debug 正式离线 preflight；没有构造 Release 负载回执 |

新增覆盖包括：暂停前的启用所有权、其他 enable 位与 RX 保持、暂停写入前/后的失败、回读失败、等待/快照失败、恢复失败不 resume、已有调试状态拒绝、门控文件冲突、未知或重排记录拒绝。所有模拟记录均保留模拟身份，不输出硬件通过标记。

## 下一次实施边界

正式接入只补现有背压验收的刺激，不追加 Goal 条目：

- 给正式 HIL 与 soak 增加独立显式选项；在首个完成突发后等待本轮 token，仍只发送原第二个四 STAT/20 B 突发。门控不计为运行期屏蔽时延样本，发送后原 3 秒回复期限不延长。
- 在暂停写入前发布可持久化的原 enable/所有权记录；传输断开、子进程超时或外部清理必须先核对并恢复 IRQ，再处理 resume。当前旧 emergency cleanup 不认识该所有权，因此不得直接将新采集选项接入设备路径。
- 离线通过串口原始写入/回复守恒及上述外部清理后，才核对端点并进行一次正式实机采集；要求真实 TxReady 票据/完整帧、恢复后的完整回复和健康进度。未命中或超时按失败保留，不扩大输入或自动重试。

本批没有烧录、复位或串口输入；最后已验证板态仍以[前批资源与恢复记录](MPU_CURRENT_DEBUG_RESOURCE_2026-11-01.md)为准。本批[封存](../../runs/mpu-tx-pause-offline/20261101-v1/closeout.json)单列工具变更，冻结 TODO、架构文件及 100 us/100 us/20 ms 契约保持不变。
