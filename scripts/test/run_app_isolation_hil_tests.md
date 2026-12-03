# run_app_isolation_hil_tests.py

离线验证正式-AppIsolationProbe编排边界，不枚举设备、打开串口或烧录。提供当前role10的--build-meta、role7的--normal-meta，以及显式--openocd、--openocd-scripts、--probe-rs、--powershell路径；Python环境需要pyelftools。

使用实际镜像和工具文件完成离线preflight、哈希与读取计划，注入进程替身验证串口PID/token绑定、原子控制文件、失败/超时/未知存活及句柄清理、失败停止和固定只读传输。PowerShell子进程仅解析采集脚本AST、执行设备前模式拒绝或错误role7拒绝；后者使用非法端点，仍必须先在角色判定处停止。串口采集器不含启动子进程的命令。

产物保存到runs/app-isolation-hil-tests/。进程替身、AST检查和离线preflight不计实机验证；共享端点/全Flash/调试恢复/observer生命周期由run_timing_hil_tests.py回归。真正硬件入口只使用run_mpu_hil.ps1 -AppIsolationProbe，不能直接运行调试器补样。
