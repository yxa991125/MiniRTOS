# 五任务隔离专用验证 v1

## 1. 目的和证据边界

对应N02/N04/N15-N19/N24、K02/K03/K14，补F411五角色的私有访问、代表性服务拒绝及实际CPU越域/内核/外设/guard/XN故障。正常role7的组帧证据不替代这些检查。

使用独立app-isolation-probe crate和role10/flags7身份，正式build_board入口选择，不往正常APP增加故障开关、任意回调或调试寄存器接口。直接path引入生产内核、BSP、上下文/故障、五私有类型、正常Manifest和五真实worker包装。五个受控测试入口在选定角色执行检查/故障刺激，未选角色继续原protected_app入口；因此必须标为专用入口插桩，不能称正常role7本体，也不能用两个简化probe任务代替五域。

保留正常arena/栈/guard、顺序/优先级、12对象/七通道/两UART/两RPC和零prototype权限。镜像通过生产BootImage::zeroed描述器/预检/事务提交，仅绑定受控测试入口；不是正常zeroed_static trampoline的再次证明。健康成员和授权保留，但watchdog_ms=None，从启动不启用硬件看门狗，用于至少10秒稳定停机。正常Manifest及role7/8看门狗不改。必须另验软件watchdog选项，硬件强制启动时拒绝，不改option bytes。

## 2. 角色与变体

角色顺序command/rx/tx/health/sender，映射生产F411域索引1/3/4/2/0及优先级1/2/3/4/5。variant=1+角色索引*6+case索引，范围1..30。新身份只增加本角色actor/fault_case字段，旧身份对象形状和编码保持。

| Case | 刺激与预期 |
|---|---|
| peer-read | 读取下一角色arena，MemManage DACCVIOL+MMARVALID，地址及故障PC匹配 |
| peer-write | 写入下一角色arena，同上；失败后不继续其它刺激 |
| kernel | 读取0x20000000，同上 |
| peripheral | 读取0x40000000，同上；不靠服务返回值模拟CPU拒绝 |
| guard | 读取自己的生产guard首地址，同上 |
| execute | 在自己的合法私有byte缓冲区放置Thumb返回指令并取指，MemManage IACCVIOL；MMFAR无效不能填成有效地址 |

每个选定角色先检查Thread/CONTROL.nPRIV/SPSEL/PSP和自身私有byte缓冲区在合法范围，volatile读写并恢复私有字节、实际PSP栈局部和Flash常量。然后调用正常CLOCK、拒绝伪造句柄；非健康角色喂狗拒绝，健康角色向无授权COMMANDS发送拒绝。只有检查全部通过才进入指定单一故障指令；检查失败用独立UDF失败点，不把断言/panic引发的其它内存访问误判为目标故障。

故障站点使用独立汇编符号，验收绑定实际ELF的指令/地址。原始故障记录必须匹配选定任务/域、exception=4、CFSR/HFSR、有效地址和PC。每次一个故障固件，一个样本，故障后不复用CPU跑下一格。对自身私有访问的正向证据依赖实际执行到指定故障点，不能只看固件宣称成功。

## 3. 分步交付与停止

先交身份/合同纯逻辑测试、正式构建与实际ELF检查；原正常/测量双profile重建比较完整字节。若正常镜像不相同，先定位变化再确定受影响回归，不能直接复用静态预算。先不烧录；现有正常smoke、TimingCalibration/TimingProbe和默认MPU HIL必须拒绝role10，后续仅在正式HIL显式支持并取得当次专用故障批次授权后执行。

下一批正式HIL需核对当前端点/来源、正式烧录/verify、软件看门狗前置、独立复位和原始串口/故障记录，非停核观察至少10秒，错误立即停。当前工作卡不因构建/模型通过而签硬件隔离、正常五任务最终权限、所有参数授权或全部故障矩阵。30格中未实际执行的格不得计PASS。最终恢复正常固件的步骤单列，失败后不自动再烧其它故障镜像。

首版保证仍不包含DMA/其它总线隔离、设备安全停机或故障域恢复；此专用固件不能用于连接运动设备。

## 4. 正式 HIL 的观察合同

实现顺序为离线判定器与实际ELF绑定、所属串口/调试进程编排、正式入口接入及负向回归，最后才是当次确认后的设备执行。离线判定器不得打开设备；其正向合成样本不计实际故障或稳定停机通过。

镜像准备必须接受正式passed/runnable/flash_allowed的F411 release role10回执，核对actor/case与实际ELF身份、完整当前构建消费源集合及哈希。正常role7/8/9和默认MPU probe均不接受。只读观察地址绑定实际ELF符号、DWARF变量位置和类型成员，不硬编码本次链接地址。允许编译器的常量地址加偏移及已知DW_OP_piece碎片；未知表达式、缺失片段、重叠或歧义拒绝，不猜测优化前地址。

正式硬件编排仍需先唯一探针/串口父关系、软件IWDG选项、正式烧录verify及全Flash核对，再独立复位。复位向量PC/SP及debug/freeze在观察前检查和恢复；串口在该次复位前就绪并区分旧残留。观察区间内不得halt/reset、修改计数器或冻结外设。未完成这些编排时，判定器不构成可执行HIL入口。

固定在1秒准备等待后读三份快照，读取起点相距5.5秒；每次完整往返不超过1秒，包含等待的总采样预算16秒。首份读取结束至末份读取开始须至少10秒，以PC单调时钟分辨率向外扣除两端误差；这不是SI秒或微秒精度校准。任何晚到、缺字段、传输失败、错误值或变化立即失败，不重试挑样。

快照包括生产76 B首故障Store、SysTick、九个调度计数、喂狗计数/使能及缓存复位原因，并读取MPU_TYPE/CTRL、DHCSR、ICSR、CFSR/HFSR/MMFAR/BFAR、DBGMCU_CR/freeze、FLASH_OPTCR及RCC_CSR。检查发布完成、精确任务/域/PC/有效地址和异常4、基本EXC_RETURN、选定任务有效PSP帧及内核MSP范围。v2按实际计数语义要求五个APP创建事件：Idle先独立初始化，随后trace清零，不计入TaskCreate；该计数不证明Idle运行状态。原v1的六次预期仅保留在旧样本，不计通过。XN不把无效MMFAR当有效地址。故障记录中的Handler CONTROL不冒充故障前Thread的SPSEL证明，故障前权限正向检查由实际到达指定故障站点作证。

三份首记录、tick及调度计数必须一致，watchdog未启用/未喂，核心非调试停核，当前仍在MemManage且MPU和debug状态符合合同。缓存复位原因须为独立软件复位，拒绝IWDG/WWDG重启后产生相同计数的假稳定；RCC watchdog标志也不得置位。正常串口必须恰有一条完整、逐字段匹配的目标MPU_FAULT，且不能有失败/UDF/panic/第二次故障。有限三点快照及串口联合提供本观察窗口的停机证据，不宣称任意未来无复位或连续形式化证明；没有串口/所属进程清理结果时只能记RAM子项，不能整体通过。

DHCSR的S_RESET_ST/S_RETIRE_ST是读清位，且OpenOCD自身也可能读取。原始值完整归档，稳定性比较仅排除这两位的相等要求；第二、三份若实际观察到S_RESET_ST仍立即失败。HALT、LOCKUP、SLEEP和C_HALT始终拒绝，不能为“稳定”接受调试器停核。未观察到sticky复位位不单独证明没有复位。字段依据见[ARM Cortex-M调试寄存器定义](https://www.keil.com/dd/docs/datashts/arm/cortex_m3/r1p1/ddi0337e_cortex_m3_r1p1_trm.pdf)，不通过写DHCSR修复观测。

## 5. 首次实机失败后的修正边界

2026-10-28首格command/peer-read在前置检查触发UDF，串口及RAM均为UsageFault/CFSR=0x10000，未执行目标LDR；整批立即停止。不是跨域拒绝通过，也不是内核缺陷修复。旧镜像的非特权MRS PSP导致活动栈检查错误，改为MOV通用寄存器,SP，并仍检查Thread/CONTROL及栈范围；故障Handler中的PSP则保持可信MRS读取。新的app-isolation-observation-v2同时修正上述创建计数语义，不降低故障类型/PC/地址或观察时限。

旧30格构建因夹具源码变化不再是当前可验收矩阵，必须重新构建并重做相应离线门槛后另开新批次，不在原失败目录续写或从第二格继续。首次失败固件保持停机，恢复普通APP不作为失败后自动动作。当前独立板卡的用户测试授权沿用，每批自动重验端点，不重复运动设备断开问题。
