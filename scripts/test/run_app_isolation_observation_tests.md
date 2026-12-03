# run_app_isolation_observation_tests.py

离线检查五角色隔离HIL的镜像绑定与观察判据，不枚举探针、打开串口、启动调试器或烧录。

```powershell
& runs/tooling/stack-audit-py312/Scripts/python.exe scripts/test/run_app_isolation_observation_tests.py --build-matrix runs/mpu-app-isolation-offline/20261028-v1/build-20261028-191945-fa6352/build-matrix.json
```

需要已安装pyelftools的Python，以及正式build_board产生的完整30格release构建矩阵。先按实际ELF、当前完整消费源和回执形成30份只读计划，再运行合成首故障记录、原始串口和虚拟时钟反例。包括76 B发布状态、精确任务/域/地址/PC、PSP/MSP、MPU/调试/看门狗/复位、三点至少10秒观察、变化后停止和失败传输不重试。编译器优化后的静态位置按DWARF常量地址/偏移/片段及实际符号绑定，未知表达式拒绝。

修正单一夹具后的快速离线检查可改传--build-meta <current-role10>/build_meta.json，两参数互斥。该模式绑定1实际ELF、从该布局生成30种纯模型变体，明确elf_plans=1/matrix_complete=false，不能通过完整批次的30实际ELF门槛。当前协议为app-isolation-observation-v2：五APP创建事件不含初始化后已清零的Idle；旧MRS PSP夹具矩阵因消费源变化拒绝继续验收。

产物在runs/app-isolation-observation-tests/，保留开始时测试源码、每镜像计划、模型日志、失败原因及输入哈希。control-root是供回执/来源破坏测试使用的独立副本，不改生产文件或原构建回执；矩阵/回执本身是本地溯源信息，不是密码学认证。

三点数据和串口均为合成输入，不计实际CPU拒绝、稳定停机或任何实机验收。RAM采集器即使合成通过也保持serial_verified/stable_halt_verified/isolation_verified=false；正式HIL另由显式-AppIsolationProbe编排设备前检查、串口所属进程、烧录/全Flash/复位和清理，后端测试见run_app_isolation_hil_tests.py。默认HIL、正常smoke和计时模式继续拒绝role10，不通过直接调用调试器补样。具体合同见docs/dev/MPU_APP_ISOLATION_PROBE_v1.md第4节。
