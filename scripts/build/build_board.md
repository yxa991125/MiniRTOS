# build_board.ps1

## 用途
- 仅做按板 compile-only 构建。
- 不负责烧录，不负责串口验证。

## 当前支持
- `f411-nucleo`
- `f407vet6-c63a`

## 参数
- `-Board`：上述 board profile 名称或配置中的别名
- `-Profile`：`debug` 或 `release`
- `-Mode`：两块板都支持 `app`、`bench`、`protected-reference` 和 `protected-bench`，分别构建 `app-default`、`app-bench`、`app-protected-ref` 和 `app-protected-bench`。每次只构建一个应用，避免 Cargo 合并不兼容的内核特性。
- `-F407168MHz`：仅限 F407，使用 168 MHz HSI PLL；默认 84 MHz。两种配置的 TIM2 时钟均为 84 MHz。
- F411 专用验证镜像：`reference-fault-probe`、`context-probe`、`startup-probe` 和 `uart-deadline-probe`。它们使用独立的测试清单，不能代替正常配置。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode protected-reference
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f407vet6-c63a -Profile release -Mode app
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f407vet6-c63a -Profile release -Mode protected-bench -F407168MHz
```

## 输出
- `runs/build/<timestamp>_<board>_<profile>_<mode>/build.log`
- `runs/build/<timestamp>_<board>_<profile>_<mode>/build_meta.json`
- 同目录 `CortexOS.elf` 为不可变固件快照，元数据记录 SHA-256；`source_hashes.json` 记录源码、链接脚本和配置哈希。`target/` 的镜像会被后续构建覆盖，不作为唯一验收产物。
- 同目录 `CortexOS.map` 为该次链接的区域/段/符号大小记录，元数据保存其 SHA-256；它不是任务栈/MSP 高水位或最坏执行现场测量。入口临时设置并恢复 `CORTEXOS_MAP_PATH`，缺少 map 即报错。
- 输入哈希在编译前保存，覆盖 board profile 及其加载器、构建/报告脚本、Cargo 配置和全部 `crates/`、`apps/`、`memory/` 文件；编译后再次比较，变化则拒绝归档为成功。编译失败保留日志、输入清单和失败状态。

### F411 FP Context Fixture

`-Board f411-nucleo -Mode context-probe -ContextCase fp-context|fp-denied|fp-revoked`
builds an isolated role15/flags7 fixture. ContextCase is mandatory and rejected
in every other mode; unsupported boards fail before cargo. Debug/release builds
are supported for ELF inspection; physical HIL currently accepts release only.
The fixture reuses `tests/qemu_mpu/src/fp_fixture.S`, the real F411 BSP and
production protection/startup/context code. It does not compile mpu-probe grants,
mock UART I/O or health watchdog startup. A linker-checked SysTick wrapper calls
the real handler and a fixed trusted observer; negative cases reach the real
fault publisher after a fixed evidence snapshot. No user callback is installed.

The 128-byte CONTEXT_SPEC and 1028-byte CONTEXT_RESULT have distinct ELF/DWARF
bindings. This is not a normal reference image, a performance fixture or complete
FP/IRQ/resource acceptance. Explicit `run_mpu_hil.ps1 -ContextProbe` is the only
HIL selection for this role; ordinary smoke and all other HIL modes reject it.

Variant4 adds explicit `-ContextCase irq-policy`: before the positive FP control,
it tests18 real four-bit interrupt-policy mutations and two post-prepare checks.
The actual 516-byte CONTEXT_POLICY_RESULT records each hardware readback, error
and restore. DebugMonitor enable must read back1; unsupported stimulation fails.
This is not an NVIC nesting/alignment test or late-arm fail-stop proof. Existing
variants1..3 and old identity bytes retain their meanings.

Variants5..8 are `irq-basic-aligned`, `irq-basic-padded`, `irq-fp-aligned`, and
`irq-fp-padded`. They cross basic/extended nested MSP frames with0/4byte padding,
using the existing QEMU raw actors/assembly and actual F411 reference IRQ6 at
priority0x20. Only this fixture sets `context_native_irq`: it substitutes the
trusted EXTI0 stimulus for the BSP drain handler, without changing the static
reference IRQ policy. Normal configurations never set this cfg. A128byte typed
descriptor binds two private360byte actor states, a2052byte result and120byte
packet. Both actors must block/resume at least64rounds with private registers,
SVC0 rejection, initial pending tail-chain, actual IRQ IPSR/IABR, and safe frame
geometry. This is not normal UART, performance or complete MSP budget acceptance.

Variants9..10 append `pendsv-legal` and `pendsv-outside-stack`. A single protected
basic-frame actor owns a test-only arena, integer bank and ten-word observation
prefix. Real SysTick/PendSV either saves/resumes the legal registered stack or
rejects an arena-writable but unregistered stack before any software save. The
outside-stack case must publish the real exception14/CFSR0 record with unknown
diagnostic PC; no fault-collector argument substitution is used. The distinct
protocol is `f411-pendsv-boundary-v2`. Offline observer controls use
`scripts/test/run_context_boundary_tests.py` and four explicit build receipts.

ContextProbe assembly must define `CORTEXOS_MPU`. Its actual ELF auditor now
requires the production pre-save validator/MSP scratch path for every variant.
Historical images built without that define do not prove the corrected save
path, even if their earlier observations passed. They are retained unchanged.

The same define and actual compiled-path check are required for
`reference-fault-probe`, `startup-probe` and
`uart-deadline-probe`. Their auditors bind the direct production fault entry;
ContextProbe keeps its explicit reviewed wrapper binding. The reviewed Python
environment requires the existing Capstone/pyelftools stack-audit dependencies.
See `scripts/test/run_fixture_save_gate_tests.md` for the offline construction
controls. A correct build does not transfer an older ELF's resource budget or
physical acceptance to the rebuilt fixture.

主工程使用 32 B 只读 `.cortexos.identity`，构建后校验实际 ELF 的板型和用途。

### 四任务故障夹具

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build/build_board.ps1 -Board f411-nucleo -Profile release -Mode reference-fault-probe -AppActor command -FaultCase kernel -WatchdogPolicy disabled
```

`reference-fault-probe` 复用现有隔离夹具 crate，但使用当前四任务参考配置的生产 worker、私有类型、授权及资源清单。只允许 command/rx/tx/health；不含 Sender。`WatchdogPolicy` 必须显式指定 `disabled` 或 `enabled`，分别表示从启动禁用或保留生产 1500 ms 配置。故障注入发生在所选任务进入 worker 前。enabled 夹具仅在缓存复位原因确认为 IWDG 后改用生产 worker，使正式观察能分别验证首次故障、硬件复位及复位后健康推进；这只是专用夹具的启动选择，不是正常 APP 的故障恢复策略。

专用 role14 与普通 role11、计时 role13、旧五任务 role10 均不同；其 variant 1..24 为禁用看门狗，25..48 为相同角色/故障组合且启用看门狗。schema2 描述器有四行，并记录预期看门狗超时。已退役的身份编号不再接受。

role14 前置检查遵守参考配置的最小授权：健康任务的 ClockNow 必须成功，其他三任务必须收到 Denied；四者均通过已授权的零时长 ClockSleep 做正向检查。不能沿用旧五任务的全员 ClockNow 假设，也不能为通过夹具而扩大生产授权。

构建和离线 ELF 审计不代表实际故障、复位或稳定停机已通过。正式 HIL 仅通过显式 `run_mpu_hil.ps1 -ReferenceFaultProbe` 接受 role14；旧模式仍拒绝，不得借其他模式烧录验收。新入口支持也不是实机通过声明。不能将该夹具或其资源结果冒充普通参考 APP。

# Dedicated Startup Commit Probe

`-Board f411-nucleo -Mode startup-probe -StartupCase <case>` requires an explicit
case: normal or late-primask/faultmask/basepri/svc/counter/interrupt/reload/source/irq.
Identity role16/flags7 is separate from normal reference and context-probe.
The dedicated crate reuses production reference initialization, four typed
workers, manifest publication and scheduler/arm. Its trusted facade disables
the requested1500ms watchdog before publication and injects one fixed mutation
before the real start call; no task-side callback/API is added. A successful
build is not actual rejection, stable-stop, resource or performance acceptance.

# Dedicated Native UART Deadline Probe

`-Board f411-nucleo -Mode uart-deadline-probe -UartDeadlineCase <case>` builds
role17/flags7, never normal APP or the old MPU probe. Cases are read/write/
rx-ready/tx-ready with before/at/after suffixes. Both profiles are explicit.
The dedicated crate uses the production BSP, USART2 fast IRQ, deferred EXTI0,
SVC, waiting and scheduling paths. A protected actor and trusted blocker exercise
the shared twenty-tick D-1/D/D+1 contract with late resume. UART IRQ enables are
held by trusted test code only; there is no software-filled RX ring or TX sink.

RX requires one physical 0xD3 input qualified as hardware RXNE before wait
registration. TX uses two legal512-byte writes to fill the actual1024-byte ring.
The dedicated watchdog stays disabled. This is not normal four-role workload,
physical performance acceptance or evidence from a successful build alone.
Dedicated HIL/collector/descriptor validation is still required before using
these images for acceptance; default normal/MPU-probe HIL rejects them.
