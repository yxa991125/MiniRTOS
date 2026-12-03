# 当前候选配置与调度契约验收

## 范围

本记录对应冻结手册 N20 与 N23 的构建、身份子范围，不改动两份 Goal、
性能端点、阈值或首版功能范围。所有结果分别标注新执行与复核复用。
本批没有构建、QEMU CPU 执行、探针或串口访问。

## 配置与身份

[构建矩阵](../../runs/mpu-config-acceptance/20261110-v1/build-matrix.json)
列出 51 份现有正式构建：五板可信 Release APP、F411 可信 Release Bench、
普通保护参考 Debug/Release，以及修正保存路径后实机批次的 43 份故障镜像。
每份复核成功元数据、实际 ELF/map、登记的全部来源；合并 168 项来源无漂移。
普通保护 Release 为 `43E00BF47343C68BD7D28A03CD3D5F05D4FCEF720B29F7790AE436EFF36E4159`。

正式入口新执行：

```powershell
powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File scripts/test/run_firmware_identity_tests.ps1 -BuildMatrix runs/mpu-config-acceptance/20261110-v1/build-matrix.json
```

- [正式结果](../../runs/firmware-identity/20261110-031451-750943/result.json)：
  76 项模式/格式/拒绝检查及 51 项实际镜像检查，共 127 项通过，completed=true、退出 0。
- 161 个合成身份组合属于其中一项 schema 检查，不是 161 次 CPU 验证。
- 43 份故障镜像逐项交叉核对 actor/fault/watchdog；普通参考不是专用固件，Bench 不声明保护。
- [六项正式构建拒绝](../../runs/mpu-config-acceptance/20261110-v1/build-rejections.json)：
  四个非 F411 平台拒绝 protected-reference；两个 F103 平台拒绝 mpu-probe。
  均为预期配置错误，未启动 Cargo 或设备进程，不把工具缺失当作正确拒绝。
- 保护与 Bench 的互斥由生产 `firmware_identity::role` 的既有 512 组合宿主测试覆盖，
  正式 build.rs 使用同一选择函数；本批复核当前宿主来源及原始通过回执，未新增原始 Cargo 编译实验。
- 兼容矩阵的 F103 Debug 和硬件 smoke 两项原 SKIP 保留；六个构建成功不代替硬件 smoke。

工具说明已修正过时的 108 组合、48 个 role14 变体和八个 role15 变体描述，
未修改测试脚本、生产代码或旧运行结果。

## N20 逐项判定

N20 的以下契约证据满足；此结论仅关闭调度兼容条目，不替代 N07/N08 的全部服务验收，
也不以尚未完成的 N22 性能签收作为新增 N20 前置条件。依据冻结手册的依赖解释，
相关等待/完成接口及离线门槛可用，不要求所有关联 N 先取得最终关闭记录。

| 冻结条款 | 已核对证据 | 判定 |
|---|---|---|
| 同级到期保留当前剩余时间片 | 原 equal-sleep/equal-blocked-timeout 及轮转续测；主动同级唤醒保留 5 tick | 满足 |
| 高优先级请求切换；低优先级不单独切换 | 原高/低到期；新增高/低主动唤醒与同级候选组合 | 满足 |
| 已有 PendSV 不被清除 | 原 existing-pendsv；主动同级/低级已有 pending 两场景 | 满足 |
| 唤醒不重复入队 | 六主动唤醒均二次 unblock=false，pending/请求数不变；核对双向就绪及超时链 | 满足 |
| 阻塞结果先交付再运行 | 生产 deliver 校验登记栈后写 R0/R1，再 unblock_deferred；normal-ABI 在 TaskUnblock 观察成功 `(0,5)` 与短缓冲 `(14,200)`，随后才观察 ContextSwitch | 满足 |
| 可信旧接口与严格截止分开 | 十二个真实可信 Semaphore/Mutex/Event 场景保留迟到授予等旧行为；受保护完成的截止及恢复由完整保护 Q 与十二格真实 UART 回归单列 | 满足 |
| 原回归、实际多任务压力与阻塞恢复 | 双 profile 原 13 确定性 + 1 实际闭环、完整保护 Q、宿主与兼容构建；同一普通 Release 的 1 小时 30552 条命令及实机 UART 阻塞后恢复 | 满足 |

[机械复核回执](../../runs/mpu-config-acceptance/20261110-v1/scheduler-review.json)
重新核对下列既有证据，**没有重新执行**：

- 调度 Debug `20261102-205824-contract-b20609`、Release `20261102-205834-contract-d7abed`：
  各 25 项消费来源、原始输出和实际 ELF；13+1、六主动唤醒、十二可信同步分别记账。
  十二可信同步使用真实线程/PendSV、受控推进生产 tick，不冒充硬件 SysTick 压力。
- 完整 MPU Q Debug `20261110-004340-d3a7dc`、Release `20261110-005513-e06156`：
  各 208 来源、42 组/173 次既有执行及其实际 ELF。normal-ABI 是专用五 actor 配置，
  用于服务交付顺序，不冒充普通四任务 APP。
- 宿主 `20261109-235805-160326` 的 193 来源和原始通过输出。
- [当前普通 Release 长稳](MPU_CURRENT_RELEASE_ENDURANCE_2026-11-03.md) 与
  [原生 UART 实机回归](MPU_NATIVE_UART_F411_2026-11-03.md)：复核封存的 runs 内产物，
  结合当前生产来源和精确镜像身份复用，不把旧脚本其他无关版本自动认作当前。

## 保留与后续

初次离线审查因 PowerShell JSON 数组捕获方式错误提前停止；实际清单为 156 项，
未运行正式测试或设备操作。原脚本与失败记录保留，修正审查脚本后才执行正式身份检查。
旧调度失败、120 秒 QEMU 不完整样本及历史性能 FAIL 均未改写。

本记录签收 N20 的明确契约范围；N23 构建与身份子范围通过，整项还需核对正常运行入口
的模式/元数据/哈希拒绝证据及 N17 相关装配签收，不能仅凭本批构建检查关闭。
其他 N、完整资源、物理时基与性能，以及最终发布候选的逐项关闭仍分别处理。
本批未重新观察板卡，最近已记录板上状态仍为上一批恢复的普通 Release。

全部新记录及封存入口：`runs/mpu-config-acceptance/20261110-v1/`。
