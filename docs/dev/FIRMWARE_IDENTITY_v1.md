# 固件身份 v1

日期：2026-10-26；更新：2026-10-28。归属W02/N17/N23；用于区分固件用途和防止误用，不是签名、安全启动、硬件检测或验收通过凭证。F411普通保护APP及独立测量模式均须显式选择，默认APP仍可信。

## 1. 生成与边界

主工程build.rs从唯一board feature、互斥模式和专用MPU case生成32字节小端记录。main仅将静态字节放入`.cortexos.identity`；链接脚本KEEP该节，在Flash的`.rodata`之后、`.data`加载镜像之前保留，4字节对齐。无RAM状态、启动执行、SVC、任务授权或业务回调。记录可以被有意篡改，`authenticated=false`必须保留。

| u32索引 | 内容 |
|---|---|
| 0-2 | magic=0x43584944、版本1、长度32 |
| 3 | 板型：1 F411 Nucleo、2 F407 C63A、3 F303 VC、4 F103 C8、5 F103 RC |
| 4 | 用途编号，见下表 |
| 5 | MPU probe变体1-9；timing-probe的wfi/stopped/prescaler/sleep-gate依次1-4；其他用途为0 |
| 6 | 位0可运行、位1要求硬件保护、位2专用验证/审计、位3仅链接；必须与用途精确一致 |
| 7 | 保留0，未知版本/位不自动兼容 |

| 编号/用途 | flags | 限制 |
|---|---|---|
| 1 app | 1 | 可信兼容，不宣称内存隔离 |
| 2 bench | 1 | F411可信诊断 |
| 3 uart-probe | 1 | 当前F407/F303/F103专用可信串口入口，不宣称任务隔离 |
| 4 mpu-probe | 7 | F411专用保护验证，不是正常五任务APP |
| 5 mpu-layout | 14 | F411仅链接，不可烧录 |
| 6 mpu-entry-layout | 14 | F411仅链接且Reset隔离，不可烧录 |
| 7 protected-app | 3 | F411显式正常实验构建已开放，非probe/测试I/O；flags是用途，不是运行验收、性能认证或烧录批准 |
| 8 protected-app-timing | 7 | F411显式测量配置；相同五任务和正常授权，无测试I/O；当前有界运行时基/未接统计，不是正常role7或性能认证 |
| 9 timing-probe | 5 | F411独立可信硬件刺激夹具，可运行且专用，但未请求任务隔离；不是五任务APP或MPU probe，构建/模型不代表实机校准 |
| 10 app-isolation-probe | 7 | F411五角色×六故障，variant1-30；专用入口及启动禁用watchdog，不是普通APP |
| 11 protected-reference | 3 | F411显式四任务参考配置，variant0；不依赖CNC业务，单应用UART及正常健康/watchdog；当前仅构建/离线验证，不是CPU/实机签收 |

role9由独立fixture的build.rs复用同一纯编码器生成，不扩展正常主工程的feature组合或可信任务创建接口。通用解析器仅在role9对象上增加timing_case字段；旧role1-8对象形状保持，以兼容已有回执逐字段核对。用途/TimingCase都须精确匹配，缺失/越界case或伪造MPU请求flags拒绝。

主工程与独立QEMU工程身份不混用。QEMU测试固件未增加本记录，不能拿它作为F411产品镜像；本记录的存在也不证明MPU安装成功、实际CPU/板型正确或硬件曾运行。

## 2. 构建与烧录检查

正式build_board构建成功后从ELF读取记录，核对板型、用途及probe case，再给出passed元数据；缺失/错误身份使本次构建后处理失败，即使编译链接已经成功。原失败ELF和build_meta不改写。

读取器检查ELF32小端ARM executable头、节表/字符串范围、唯一命名节、32字节版本、Flash地址/板型容量、只读ALLOC属性及唯一只读PT_LOAD映射。允许GNU_RETAIN，不允许WRITE/EXEC/未知节属性；截断、重复、溢出、未知角色/配置和未加载的伪记录拒绝。它是本项目身份描述读取器，不是通用ELF安全验证器。

flash_board在创建烧录工作目录、执行git/probe-rs或复位之前读取ELF，核对所选板型并拒绝不可运行身份。复制/重命名不改变判断，不依赖旁挂build_meta。旧`CORTEXOS_LINK_AUDIT_ONLY_V1`标记继续优先拒绝，兼容开关不能绕过它。

旧合法ELF若没有身份，默认拒绝；只有显式`-AllowLegacyImage`才进入带警告的历史兼容流程，元数据记录`legacy_image=true`和未验证身份。该选项不忽略损坏的新记录或板型不匹配，不提供隔离/板型保证，也不代替当次硬件、安全和烧录授权确认。

flash_meta增加实际文件SHA-256、解码身份和legacy标记。检查到下载/可选复位期间持有只允许其他读取者的文件句柄，避免同时构建或覆盖同一路径导致检查和上传字节不同；异常退出也释放句柄。专用run_mpu_hil同样要求passed构建回执和实际F411/mpu-probe/case身份，在构造/打开串口前拒绝错误输入，复制后再核对哈希；不提供历史无身份镜像的验收旁路。本批不执行HIL。身份仍不是认证：它防止常见误选，不对抗主动修改镜像/工具，不证明板上最终固件或本次下载成功。

## 3. 验证与依赖

正常APP的smoke/soak现有显式Mode与BuildMeta来源预检，复用同一ELF解析器；protected-app要求成功回执、F411/target/profile及role7/variant0/flags3、实际hash，且不回落可变target镜像。原输入及复制镜像保持只读lease，先于串口/探针/复位拒绝错误输入；保护下载复用正式flash_board。预检、脚本来源及未执行范围分别留存，未烧录仍无板上镜像证明；身份不是签名。离线验证入口见scripts/test/run_app_image_tests.md，实际结果归报告123，不以此关闭运行/资源/F验收。

宿主直接测试build.rs共享纯模型，穷举256个feature组合及板型/角色/变体的支持边界。正式PowerShell测试生成有界ELF夹具，检查合法组合、损坏结构/权限/版本/加载范围与模式不匹配；调用实际flash_board的拒绝分支时，子进程屏蔽上传进程启动且移除探针工具PATH，不访问硬件。真实ELF另验证各正式构建的描述和只读加载位置。

新增Flash记录会改变ELF及.data加载地址，旧固定ELF哈希/绝对地址审查不能直接继承。完整资源报告、实验构建门槛和最终F411验收仍分别成立；不因身份通过取消板型/模式/只链接拒绝或豁免运行验收。报告122开放的只是F411实验正常构建，旧host负载失败保留；运行事实归验证报告和TEST_LOG，命令归正式脚本说明。
