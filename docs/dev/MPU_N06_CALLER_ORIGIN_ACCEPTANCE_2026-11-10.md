# N06 可信入口与调用来源验收

## 单项结论

**N06 通过，限定为冻结的四任务参考配置及已声明的可信兼容路径。** 原条款、逐项依据和原始证据索引保存在 [acceptance.json](../../runs/mpu-n06-acceptance/20261110-v1/acceptance.json)。两份 Goal 原文和复选框不改动。

本项不开放受保护任务动态退出/删除/域恢复，不承诺任意程序 CFI，也不替代 N05 的全部缓冲区验收、N13 或 N22。依赖按原手册的“接口与离线门槛就绪”解释，不将单项签收冒充整体完成。

## 三类来源

| 接口 | 可信 Thread | 受保护 Thread | Handler |
|---|---|---|---|
| 版本化任务门面 `call_versioned` / 类型化服务 | WrongContext；使用可信内部接口 | SVC1，按当前 TCB 和句柄授权 | WrongContext，不读取请求、不执行 SVC |
| `is_unprivileged_thread` | false | true | false，与被中断线程的 nPRIV 无关 |
| 启动准备/策略安装/保护域装配 | 仅启动阶段、正确模式及完整预检后允许 | WrongContext / PermissionDenied | WrongContext / PermissionDenied |
| 旧无句柄调度/时间接口 | 保留可信兼容语义 | 不属于正常保护接口；原型调用被拒绝 | 不能当通用 ISR 任务门面；底层原型入口先检查 IPSR，不再触发 SVC |
| 运行期删除 | 仅原可信任务；Protected 目标明确 false | false，拒绝路径在变更前 | 不提供受保护清理能力 |
| 平台驱动、日志锁、特权配置及 callback 注册 | 可信接口，按原上下文限制使用 | 无特权代办入口；访问内核对象/寄存器由 MPU 拒绝 | 仅可信 IRQ 内部路径，不接受用户业务闭包 |

旧 `sleep_ms` / `yield_now` 等 void 兼容接口仍可能在错误使用原型路径时断言；没有将这种行为称为类型化错误返回。正常四个 ServiceIo 不调用这些接口、旧 logger、IrqMutex 或直接平台驱动。受保护代码使用带句柄的 `clock_sleep` 等门面；IRQ 使用明确的内部完成/请求切换路径。

`IrqMutex` 的本地闭包不会因为调用锁函数而提升权限；它不是受保护任务的内核同步服务，不能用来代替授权等待。ABI 只承载标量、句柄和有界复制数据，不接收业务函数指针或在 SVC 内运行用户闭包。

## 启动与退出边界

- 普通双 ELF 的实际 SVCall 指令均先检查 EXC_RETURN 的 PSP 位。PSP 路径直接读取 PSP 并进入普通分派，不经过 MSP 重置；MSP 启动路径先调用一次性校验，再执行 `MSR MSP`。见 [实际指令](../../runs/mpu-n06-acceptance/20261110-v1/bootstrap-native.json)。
- Rust 校验消费 BOOT_PENDING，启动状态只允许 2→3；普通分派再检查完整登记栈、静态 FP 策略及来源指令 DF01。运行期 SVC0 不作为启动入口执行。
- 新 ABI 没有退出、删除、重配或注册特权回调操作。`delete_task` 对非特权调用者和 Protected 目标均在就绪/超时/TCB 修改前拒绝；误用其他可信专用入口不能取得特权内存。这里的删除拒绝包含源码依据，不宣称新增了实机受保护删除压力实验。
- 不支持的受保护退出/重配保持拒绝或既有故障停机边界，不释放仍被等待记录引用的对象；通用协作退出与域恢复仍在首版范围外。

## 本批复核

| 当前源码重建并复用原 F411 | 实际证据 |
|---|---|
| irq-policy Release | 18 次启动准备拒绝、2 次晚期复核拒绝；不把它当作运行期嵌套 IRQ |
| irq-fp-aligned Debug | 真实 IRQ6 嵌套、104 B 扩展 Handler 帧；259 次 IRQ、518 次拒绝，任务 ABI 与启动准备每次各一次 |
| fp-context Debug / Release | 各 64 轮可信混合任务完整寄存器银行，裸保存/恢复各64；CONTROL 2→6、FD→ED，另有受保护任务及 Idle 进度 |

四份新回执各 169 项来源匹配。后三份完整 ELF 与原实机一致；irq-policy 与既有 N18 当前别名完整一致，但与最初物理 ELF 不同：**全部 PT_LOAD 字节/内存几何、完整 CFI 和观察绑定均相同**。原哈希不改写，未用局部函数相同代替整个运行镜像检查。

原串口、三次一致的非停核 RAM 和完整 Flash 文本均重放一致。运行期 IRQ 的两种请求都返回 WrongContext；可信任务门面的启动前拒绝、运行期可信 PSP 上下文及其模式判断源码分别作为依据，不伪造新增的可信 PSP 调用逐站点采样。受保护 actor 的重复 SVC0 拒绝和正常服务恢复由原上下文检查保留。

H 复用当前 686 项及栈审计80项；Q 复用双 profile 中相关27次/各profile的实际源、ELF和输出，包括 IRQ、混合 FP、启动/pending/回滚和故障现场。原 N18 完整矩阵保持独立签收；本批没有新增 H/Q 或硬件执行。

## 保全

本批仅四次正式构建、离线重放及接口复核，不改生产代码、权限、调度、计时端点或阈值。保留首次过严的完整 ELF 比较拒绝及错误 IrqMutex 文件路径的审查拒绝；补选真实嵌套 IRQ 的依据另存，不把 irq-policy 的 false 改成 true。

原性能 FAIL、N05 实机缓冲区缺项和物理计时问题继续独立处理。最后已验证板态仍是原普通 43E 恢复记录，本批没有实时查询或重新烧录。

证据：[逐条签收](../../runs/mpu-n06-acceptance/20261110-v1/acceptance.json)、[选择纠正](../../runs/mpu-n06-acceptance/20261110-v1/IRQ_SELECTION.md)、[封存](../../runs/mpu-n06-acceptance/20261110-v1/closeout.json)。
