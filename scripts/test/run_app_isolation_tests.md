# run_app_isolation_tests.py

离线检查专用role10五角色故障镜像，不连接探针、不开串口、不执行固件。

```powershell
runs/tooling/stack-audit-py312/Scripts/python.exe scripts/test/run_app_isolation_tests.py --build-matrix runs/<batch>/build-matrix.json
```

矩阵须包含五角色各六故障的30个正式release构建，允许同时包含正常/测量镜像。检查ARM ELF/role10身份、180 B只读描述、原arena/stack/guard容量、自有buffer与实际五私有类型DWARF尺寸/成员偏移/长度、真实LDR/STR/BX/UDF站点与预期故障PC/地址。模型损坏字段控制不能当作CPU故障。

额外通过既有计时预检和真实PowerShell CLI检查用途混淆、错误板/参数在设备前拒绝；设备构造和探针入口有明确stub保护。实际ELF检查、模拟描述反例、CLI拒绝分别记录，不将测试数量解释成硬件覆盖。

结果、源快照和CLI原始输出保存在runs/app-isolation-tests/。构建/ELF通过不签10秒停机、正常五任务隔离、性能或完整APP交付；正式硬件入口仍须独立适配与当次授权。
