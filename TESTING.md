# CortexOS 测试文档

## 1. 文档目的
- 固化测试范围、测试环境、通过标准与当前状态。
- `TESTING.md` 只记录规范化测试结果和最近结论摘要，不记录排障时间线。

## 2. 测试范围
- 构建可用性：板级 APP、bench、host tests。
- 板级可用性：构建、烧录、串口 smoke、默认 APP 命令正确性。
- 稳定性：默认 APP soak、watchdog、健康状态、UART 低频误码恢复。
- 性能：`board-f411-nucleo` 的 release bench 采集与基线对比。
- 多板回归：按脚本统一执行 compile-only 与可选 smoke。
- Phase 2 CNC 验证：F103RCT6 bridge transport、fake GRBL、真实 GRBL 只读探测与 check mode 文件验证。

## 3. 环境基线

| 项目 | 基线 |
|---|---|
| 最近更新 | `2026-05-28` |
| 主机 | Windows + PowerShell |
| Rust | stable toolchain |
| 下载工具 | `probe-rs` |
| F411 target | `thumbv7em-none-eabihf` |
| F407 target | `thumbv7em-none-eabihf` |
| F303 target | `thumbv7em-none-eabihf` |
| F103 target | `thumbv7m-none-eabi` |
| F411 板卡 | `board-f411-nucleo` / `STM32F411RETx` |
| F407 板卡 | `board-f407vet6-c63a` / `STM32F407VETx` |
| F303 bring-up profile | `board-f303vct6-generic` / `STM32F303VC` / `FLASH=256K` / `RAM=40K` |
| F103 C8 profile | `board-f103c8-bluepill` / `FLASH=64K` / `RAM=20K`；仅 compile-only，未测试 C8T6 硬件 |
| F103 RCT6 profile | `board-f103rct6-generic` / `FLASH=256K` / `RAM=48K` |
| F411 串口 | 常用 `COM6` |
| F407 串口 | 当前 bring-up 使用 `COM21` / `UART4 PC10/PC11` |
| F303 串口 | ST-LINK VCP `COM24` 已确认连接 `USART1 PC4/PC5`；默认 APP 命令层 smoke 与 `60s soak` 已通过，`5min soak` 全命令通过但有 2 次可恢复 retry，RX 仍依赖板级 `0xFF` 噪声过滤 |
| F103 串口 | 当前 CNC 调试常用 `COM20`；历史 smoke 常用 `COM14` / `COM19` |
| CNC/GRBL 串口 | 当前常用 `COM16` |
| SWD 建议速度 | `100` |

## 4. 测试矩阵与通过标准

| 类别 | 测试项 | 入口 | 通过标准 |
|---|---|---|---|
| Build | F411 APP 构建 | `scripts/build/build_board.ps1 -Board f411-nucleo -Mode app` | 构建成功 |
| Build | F407 APP 构建 | `scripts/build/build_board.ps1 -Board f407vet6-c63a -Mode app` | release 构建成功 |
| Build | F303 APP 构建 | `scripts/build/build_board.ps1 -Board f303 -Mode app` | release 构建成功 |
| Build | F103 C8 APP 构建 | `scripts/build/build_board.ps1 -Board f103c8-bluepill -Mode app` | release 构建成功 |
| Build | F103 RCT6 APP 构建 | `scripts/build/build_board.ps1 -Board f103rct6-generic -Mode app` | release 构建成功 |
| Build | F411 bench 构建 | `scripts/build/build_board.ps1 -Board f411-nucleo -Mode bench` | bench 镜像构建成功 |
| Host | 宿主逻辑测试 | `scripts/test/run_host_tests.ps1` | 协议解析、超长行恢复、ring buffer、CNC 命令解析用例通过 |
| Smoke | 默认 APP smoke | `scripts/test/run_app_smoke.ps1` | `PING/ECHO/LED/PWM/STAT` 正常 |
| Hardware | 板级 `LED/PWM` 物理复核 | 人工板级观察 / 逻辑分析仪 | `LED` 状态与命令一致，`PWM` 占空比随命令变化 |
| Soak | 默认 APP 长稳 | `scripts/test/soak_default_app.ps1` | `fault=0`、异常复位=0、`stale=0`、overflow / `cmd_drop` 不恶化 |
| Bench | release bench 采集 | `scripts/bench/collect_release_bench.ps1` | 采集完成并输出完整 CSV |
| Regression | 多板回归 | `scripts/test/run_multiboard_regression.ps1` | compile-only 或 smoke 步骤按配置通过 |
| BoardSpec | 板卡规格校验 | `scripts/board/validate_board_specs.ps1` | board spec 与 profile、memory、Cargo feature、BSP router、BSP 模块一致 |
| BoardSpec | 板卡接入本地门禁 | `scripts/board/check_board_onboarding.ps1` | board spec 校验通过，并完成 BoardSpec 派生的 compile-only 多板回归 |
| CNC | F103 fake bridge | `scripts/test/cnc_bridge.ps1 -FakeGrbl` | F103 输出 `CNCOUT`，fake `ok` 回灌后最终 `CNC STAT` 为 `completed` 且 `errors=0` |
| CNC | GRBL 只读探测 | `scripts/test/cnc_bridge.ps1 -ReadOnlyProbe` | `?` / `$I` / `$G` 有合法 GRBL 响应，不触发运动 |
| CNC | GRBL check mode 文件验证 | `scripts/test/cnc_bridge.ps1 -EnableCheckMode -NoResetOnStart` | 真实 GRBL 处于 `<Check|...>` 后，`F200Test.nc` 可完成 `sent=9`、`acked=9`、`errors=0` |
| CNC | 最小运动文件 check mode 验证 | `MINIMAL_MOTION_TEST.nc` | `lines=12`、`sent=12`、`acked=12`、`errors=0`，退出后 GRBL 为 `Idle` |
| CNC | 最小真实运动验证 | `MINIMAL_MOTION_TEST.nc` | X 轴 `+1mm/-1mm` 低速往返完成，最终 `sent=12`、`acked=12`、`errors=0`，GRBL 为 `Idle` |
| CNC | Hold / Resume 候选文件 check mode | `HOLD_RESUME_TEST.nc` | `lines=12`、`sent=12`、`acked=12`、`errors=0`，退出后 GRBL 为 `Idle` |
| CNC | Hold / Resume 真实验证 | `HOLD_RESUME_TEST.nc` + `CNC PAUSE/RESUME` | GRBL 进入 `Hold` 后恢复 `Run`，最终 `sent=12`、`acked=12`、`errors=0`，GRBL 为 `Idle` |
| CNC | C63A check mode 压力验证 | `CHECKMODE_STRESS_80.nc` / `CHECKMODE_STRESS_120.nc` | 79 行与 120 行均完成，最终 `completed/idle`、`errors=0` |
| CNC | C63A 安全真实运动压力验证 | `SAFE_REAL_STRESS_40.nc` | 40 行 XY 小范围相对运动完成，最终 `completed/idle`、`errors=0`，GRBL 为 `Idle` |

说明：
- 多板模式下，`cargo build` / `cargo build --release` 不作为正式测试入口；正式入口统一为 `scripts/build/build_board.ps1`。
- bench 当前只承诺 `board-f411-nucleo`。
- `board-f103c8-bluepill` 是低资源 compile-only profile，当前没有 C8T6 硬件测试记录，不承诺承载完整 CNC sender runtime。
- 真实 CNC 运动测试必须先完成独立安全确认；只读探测不包含 `$X`、`$H`、`G0/G1`、`M3/M4/M5`。
- `scripts/board/check_board_onboarding.ps1` 不执行 smoke、flash 或真实硬件动作，只作为 board spec / metadata / compile-only 本地门禁。

### 4.1 新板扩展的回归自束条件

为避免每次新增开发板都强制执行完整多板回归，新增板采用“影响范围自束”：

允许定向验证、不强制完整多板回归的条件：
- 变更只新增独立板级内容，例如 `memory/<board>.x`、`src/bsp/<board>.rs`、`src/bsp/mod.rs` 的 feature 路由、`scripts/config/board_profiles.json` 的新 profile、板级文档。
- 未修改 RTOS 核心层、共享设备层、默认 APP 公共逻辑、构建脚本公共逻辑。

此时最低验证要求：
- 新板 `release app` 构建通过。
- 新板烧录通过。
- 新板 `PING/ECHO/LED/PWM/STAT` smoke 通过。
- 新板 `LED/PWM` 物理复核通过。
- 至少保留一个既有参考板 compile-only 构建，默认使用 `f411-nucleo release app`。

必须执行完整多板回归的条件：
- 修改 `src/kernel.rs`、`src/task/`、`src/timer/`、`src/sync/`、`src/ipc/`。
- 修改 `src/platform/`、`src/device/`、`src/app.rs`、`src/main.rs`。
- 修改 `Cargo.toml` / `build.rs` / 通用脚本逻辑，并可能影响已有板。
- 修改启动、链接、异常、中断、任务注册等共享路径。

### 4.2 Rule-based 板卡接入门禁

当修改 `scripts/config/board_specs.json`、`scripts/config/board_profiles.json`、`memory/*.x`、BSP feature 路由或板卡接入文档时，应至少运行：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/check_board_onboarding.ps1
```

新板 bring-up 初期可以先做单板过滤：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/check_board_onboarding.ps1 -Board <board-name-or-alias>
```

该门禁包含：
- `scripts/board/validate_board_specs.ps1`
- 默认跳过 `scripts/board/generate_board_artifact_drafts.ps1`
- `scripts/test/run_multiboard_regression.ps1 -BuildMatrixSource BoardSpec -SkipSmoke`

如果需要同时生成 memory/profile/Cargo/BSP router 接入草案，可运行：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/check_board_onboarding.ps1 -EmitArtifactDrafts
```

若只需要检查 metadata，不需要构建，可运行：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/board/check_board_onboarding.ps1 -SkipRegression -EmitValidationReport
```

通过该门禁只代表板卡元数据与 compile-only 构建链路一致，不代表烧录、串口 smoke、LED/PWM 物理复核或外部设备链路已经验证。

## 5. 当前通过情况

### 5.1 构建与回归

| 项目 | 状态 | 说明 |
|---|---|---|
| `host_tests` | PASS | `2026-05-28`，`8/8` 用例通过 |
| `board-f411-nucleo` APP release 构建 | PASS | `runs/build/20260512_191628_f411-nucleo_release_app/` |
| `board-f411-nucleo` bench release 构建 | PASS | `runs/build/20260512_191756_f411-nucleo_release_bench/` |
| `board-f407vet6-c63a` APP release 构建 | PASS | `runs/build/20260512_234659_f407vet6-c63a_release_app/` |
| `board-f303vct6-generic` APP release 构建 | PASS | `runs/build/20260528_221554_f303vct6-generic_release_app/` |
| `board-f303vct6-generic` uart-probe release 构建 | PASS | `runs/build/20260528_215338_f303vct6-generic_release_uart-probe/` |
| `board-f103c8-bluepill` APP release 构建 | PASS_COMPILE_ONLY | `runs/build/20260512_191705_f103c8-bluepill_release_app/`；仅代表 C8T6 profile 可构建，未做 C8T6 实板 smoke/soak |
| `board-f103rct6-generic` APP release 构建 | PASS | `runs/build/20260512_191628_f103rct6-generic_release_app/` |
| 多板回归脚本 | PASS | `runs/regression/20260512_195002/`，`pass=4 fail=0 skip=2` |
| F303 BoardSpec 单板门禁 | PASS | `runs/board_onboarding/checks/20260528_221534_255_pid29120/`，`pass=2 fail=0 skip=1` |
| F303 optional build 门禁 | PASS | `runs/board_onboarding/checks/20260528_221534_255_pid29120/`，包含 app 与 uart-probe compile-only |
| BoardSpec 本地门禁 | PASS | `runs/board_onboarding/checks/20260528_215621_577_pid31256/`，`pass=2 fail=0 skip=1` |
| BoardSpec artifact drafts | PASS | `runs/board_onboarding/artifact_drafts/f303_final/`，生成 F303 接入草案 |

### 5.2 板级 APP 与硬件

| Board | 状态 | 说明 |
|---|---|---|
| `f411-nucleo` smoke | PASS | `PING/ECHO/LED/PWM/STAT` 已通过历史与当前阶段复核 |
| `f411-nucleo` `1h soak` | PASS | 历史基线 `runs/soak/20260420_113744/`，`fault=0`、`stale=0`、overflow=0 |
| `f411-nucleo` `LED/PWM` 物理复核 | PASS | `PA5` / `PA8` 行为与命令一致 |
| `f407vet6-c63a` 烧录 | PASS | `runs/flash/20260512_234726_f407vet6-c63a/` |
| `f407vet6-c63a` smoke | PASS | `runs/smoke/20260512_234847_f407vet6-c63a/`，`PING/ECHO/LED/PWM/STAT` 命令层通过 |
| `f407vet6-c63a` `LED/PWM` 物理复核 | PASS | `PD5` LED 与命令一致；`TIM4 CH1..CH4 / PD12..PD15` PWM 逻辑分析仪复核通过 |
| `f407vet6-c63a` `1h soak` | PASS | `runs/soak/20260514_155039/`，`7748/7748` 命令通过，`fault=0`、`stale=0`、overflow=0 |
| `f303vct6-generic` probe 枚举 | PASS | ST-LINK/V2-1 `0483:374b:066DFF575285514867225020` 与 ST-LINK VCP `COM24` 已识别；外接 USB2TTL `COM14` 已拔掉 |
| `f303vct6-generic` uart-probe 烧录 | PASS | `runs/flash/20260526_214719_f303vct6-generic/` |
| `f303vct6-generic` 固件运行迹象 | PASS | 读 `GPIOE_ODR` 可见 `PE8` 位变化，说明 `uart-probe` 固件在运行 |
| `f303vct6-generic` AppUart TX 输出 | PASS | 板载 ST-LINK VCP `COM24` 收到 `uart-probe` 输出；路由确认为 `USART1 PC4/PC5` |
| `f303vct6-generic` AppUart RX / smoke | PASS | `runs/smoke/20260528_222218_f303vct6-generic/`，`COM24` + profile DTR/RTS + `0xFF` 过滤后 `PING/ECHO/LED/PWM/STAT` 命令层通过 |
| `f303vct6-generic` `60s soak` | PASS | `runs/soak/20260528_222230/`，`184/184` 命令通过，`fault=0`、`stale=0`、`rxov=0`、`txov=0`、`rxerr=0`、`retry=0` |
| `f303vct6-generic` `5min soak` | PASS_WITH_RETRY | `runs/soak/20260528_221603/`，`916/916` 命令通过，`fault=0`、`stale=0`、`rxov=0`、`txov=0`、`cmd_drop=0`；仍有 `command_retries=2` / `ERR unknown=2` / `rxerr=3`，说明 RX 噪声风险未完全消除 |
| `f303vct6-generic` `PWM` 物理复核 | PASS | 用户确认 PA8/TIM1_CH1 PWM 通过；smoke 命令返回与物理输出已完成最小闭环 |
| `f303vct6-generic` `LED` 物理复核 | PENDING | 尚未确认 PE8 LED 与命令一致 |
| `f103rct6-generic` smoke | PASS | `PING` 已在 `COM20` 复验返回 `PONG` |
| `f103rct6-generic` `1h soak` | PASS | 历史闭环样本 `runs/soak/20260422_f103_retry_1h/`，`8392/8392` 命令通过 |
| `f103rct6-generic` `LED/PWM` 物理复核 | PASS | `PC13` / `PA8` 行为与命令一致 |
| `f103rct6-generic` 烧录 | PASS | `runs/flash/20260509_155736_f103rct6-generic/` |

### 5.3 bench

| 项目 | 状态 | 说明 |
|---|---|---|
| F411 bench 历史稳定基线 | PASS | `runs/bench/20260331_143830/` |
| 当前 HEAD F411 bench 复验 | PASS | `runs/bench/20260421_171257/`，bench 完整采集并恢复输出 CSV |

### 5.4 Phase 2 CNC 前置验证

| 项目 | 状态 | 说明 |
|---|---|---|
| F103RCT6 初始 `CNC STAT` | PASS | `state=disconnected`、`machine=unknown`、`sent=0`、`acked=0`、`errors=0` |
| Fake GRBL bridge | PASS | `$I` job 与 `F200Test.nc` 均已完成闭环，`F200Test.nc` 结果为 `lines=9`、`sent=9`、`acked=9`、`errors=0` |
| 真实 GRBL 只读探测 | PASS | `?`、`$I`、`$G` 返回合法 GRBL 状态和版本信息 |
| 真实 GRBL 无运动控制 | PASS | `$X` + `G4 P0.1` 通过 F103 bridge 完成，`sent=2`、`acked=2`、`errors=0` |
| 真实 GRBL check mode 文件验证 | PASS | `$C` 后确认 `<Check|...>`，`F200Test.nc` 9 行全部发送并 ACK，退出后 GRBL 为 `Idle` |
| 最小真实运动候选文件 check mode | PASS | `MINIMAL_MOTION_TEST.nc` 12 行全部发送并 ACK，F103 `errors=0`，退出后 GRBL 为 `Idle` |
| 最小真实运动控制 | PASS | `MINIMAL_MOTION_TEST.nc` 完成 X 轴 `+1mm/-1mm` 往返；最终 `state=completed`、`sent=12`、`acked=12`、`errors=0` |
| Hold / Resume 候选文件 check mode | PASS | `HOLD_RESUME_TEST.nc` 12 行全部发送并 ACK，F103 `errors=0`，退出后 GRBL 为 `Idle` |
| Hold / Resume 真实控制 | PASS | C63A bridge 下 GRBL 进入 `Hold` 并恢复 `Run`，最终 `state=completed`、`sent=12`、`acked=12`、`errors=0` |
| C63A check mode 压力验证 | PASS | `CHECKMODE_STRESS_80.nc` 与 `CHECKMODE_STRESS_120.nc` 已通过；120 行最终 `completed/idle`、`errors=0` |
| C63A 安全真实运动压力验证 | PASS | `SAFE_REAL_STRESS_40.nc` 完成 40 行 XY 小范围真实运动；最终 `completed/idle`、`errors=0`，GRBL 为 `Idle` |
| 完整真实运动控制 | PARTIAL | 最小运动、hold/resume、40 行安全运动已通过；回零、主轴、abort 和真实加工文件未验证 |

## 6. 当前测试基线

| 类型 | 基线目录 | 用途 |
|---|---|---|
| F411 APP smoke | `runs/smoke/20260420_113043_f411-nucleo/` | F411 默认 APP 烟雾基线 |
| F411 `1h soak` | `runs/soak/20260420_113744/` | F411 长稳基线 |
| F103 `1h soak` 闭环样本 | `runs/soak/20260422_f103_retry_1h/` | F103 默认 APP 显式 `ERR line_drop` + 受控重试后的长稳基线 |
| F407 `1h soak` | `runs/soak/20260514_155039/` | F407 默认 APP UART4 长稳基线 |
| F411 release bench 历史稳定基线 | `runs/bench/20260331_143830/` | 当前已知完整 bench 基线 |
| 当前 HEAD bench 复验 | `runs/bench/20260421_171257/` | 当前 HEAD bench 完整采集样本 |
| F103RCT6 Phase 2 构建 | `runs/build/20260509_164102_f103rct6-generic_release_app/` | CNC bridge 当前构建基线 |
| F103RCT6 Phase 2 烧录 | `runs/flash/20260509_164110_f103rct6-generic/` | CNC bridge 当前烧录基线 |
| F407 C63A 默认 APP smoke | `runs/smoke/20260512_234847_f407vet6-c63a/` | F407 UART4 bring-up 基线 |
| 多板回归 | `runs/regression/20260512_195002/` | 当前 HEAD compile-only 回归基线，覆盖 F411/F407/F103C8 等构建 profile；其中 F103C8 未做硬件验证 |

## 7. 当前结论
- F411 默认 APP、bench、`1h soak` 均有可用基线，当前阶段可作为稳定参考板。
- F407VET6 C63A 已完成新增板级 profile、release build、flash、UART4 默认 APP smoke、`LED/PWM` 物理复核和 `1h soak`；当前只作为多板扩展验证板，不承诺 bench/CNC 直连。
- F103RCT6 已从 C8 `20K RAM` 保守 profile 中拆出，当前使用 `256K/48K` 独立 profile，CNC sender 状态异常已关闭。
- `board-f103c8-bluepill` 继续作为低资源 compile-only profile 保留；当前没有 C8T6 实板验证记录，不作为完整 CNC sender runtime 目标。
- Phase 2 CNC 当前已完成“CortexOS Controller + PC bridge + GRBL”的工程原型闭环：只读探测、check mode 文件验证、最小真实运动、hold/resume 和 40 行安全真实运动均已通过。
- 当前结论不等同于可直接真实加工；回零、主轴、abort、真实加工文件和更高吞吐仍属于后续工程验证范围。

## 8. 后续非阻塞测试项
- F103 默认 APP 可继续积累更长时间 soak 样本，观察 `ERR line_drop` 和重试次数是否继续下降。
- F411 bench 可在结构性改动后重新采样，避免长期只依赖历史基线。
- CNC bridge 已达到阶段 2 原型收尾线；后续应优先优化实时控制延迟、AppUart 低频 `rxerr`、传输确认机制，再进入 `abort`、回零、主轴和真实加工文件验证。
- `24h soak` 当前不作为阶段阻塞项，仅作为后续长稳样本积累。
