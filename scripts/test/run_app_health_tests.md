# run_app_health_tests.ps1

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test/run_app_health_tests.ps1
```

离线验证正常保护APP的完整STAT/周期健康解析和有界事务，不打开设备、执行固件或模拟MPU权限。使用手写、与生产格式绑定的记录，不声称其来自真实CPU。

覆盖完整/缺失/非法字段和单位、布尔值/u32边界、六任务角色/优先级/栈/心跳、部分快照不完成、周期行交错、D-1/D/D+1、双向回绕计数、旧/重复PID或角色、缓存水位增大、复位/异常/损坏记录、足够观察覆盖和喂狗进度。非Idle PID顺序故意打乱，避免把槽位误当角色。

同时验证protected-reference的五在场角色/四心跳、无CNC的完整STAT、五样本、拒绝Sender/CNC/多余尾行，缺最后TASK不完成、严格截止和喂狗停止拒绝。旧protected-app默认契约保持六角色及三行CNC报告，不借减少角色放宽任一模式的完整性。

两个F411保护模式均核对既有物理容量：RX待处理最多256 B、TX最多1024 B、命令队列最多8项。恰满允许，再增加一个必须拒绝；周期健康行也检查命令队列容量。不把TX容量用于RX判断，压力解析仍保留原四STAT与共享截止。

`runs/app-health-tests/` 保存逐项结果及消费源码哈希/快照；不完整或失败不计全套PASS。实际soak CLI的保护/时长/STAT前置和设备构造边界由 `run_app_image_tests.ps1` 单独检查，禁止硬件。真实串口、正常权限、完整资源/压力/性能和watchdog/故障/一小时仍须各自实测。
