# P04.07 Windows 宿主资源生命周期

## P04.07A 问题与基线

[PR #63](https://github.com/valuetodays/keyink/pull/63) 合并至 b8f6187067a50e156d337652ba057293478736c1。[Main CI #191](https://github.com/valuetodays/keyink/actions/runs/52339757613) Windows 132、Ubuntu 112 次 Rust 测试通过。[P04.06](10-p04-reload-benchmark.md) 耗时 103256 ms，双端 1000 轮较慢端 p50/p95/p99 为 46.167/46.900/61.892 ms。每端卸载 20 次，句柄均 507 → 507 → 506，线程均 15 → 18 → 17，末列为静置 30 秒。需要检验该增量是否随次数持续累积。

## P04.07B 预先规定的实验

Windows x64 MSVC、PowerShell 7 STA，沿用 verify.sh 全部原检查及 Release DLL。在仓库根目录构建 cargo build --release --locked -p keyink-tsf 后运行 pwsh -STA -NoProfile -NonInteractive -File scripts/measure-lifecycle.ps1，预计 2 至 5 分钟。临时 LOCALAPPDATA，两行固定快照，关闭唯一自动提交和 Ctrl+句点。无系统注册、真实输入或额外常驻进程。

- 四个独立 pwsh 进程，同一份 C# 探针和分段握手。A/B 各自执行 RunAutomatic，加载、激活、合成 qvlf、手动确认预期词、释放，逐次检查 10 秒内模块消失。空载组只执行循环与握手。线程池组仅向 Windows 默认线程池提交空工作并等待返回。两对照全程不主动加载 KeyInk。对照不复制 TSF 窗口及 COM 分配，不能直接相减当作 DLL 独占量。
- 各组预热后静置 30 秒取零点。同一进程累积至 20、100、200、300、400、500、600、700、800、900、1000 次，每段结束同步阻塞后父进程采样。100、500、1000 次再静置至 5、30、60 秒复测。静置期间不触发 GC 或清空工作集。记录实际时间，区分本段工作耗时和含等待的墙钟。
- 记录起止 UTC、总耗时、系统及运行时、每进程线程数、句柄数、私有提交和工作集 KiB、进程 CPU 毫秒及分段差值。记录 [CLR 池线程数](https://learn.microsoft.com/dotnet/api/system.threading.threadpool.threadcount) 和 [Windows 线程池对照](https://learn.microsoft.com/windows/win32/api/threadpoolapiset/nf-threadpoolapiset-createthreadpoolwork)。CLR 计数是子进程检查点读数。进程总数包含 CLR、系统线程和测量开销，池计数可能重叠。观察趋势，不以相似净值认定线程归属。

## 判据与后续

1. 任何断言、卸载、握手、超时、进程退出、采样完整性或清理失败均失败。四组各 1000 次且各 21 个样本（零点、11 个工作段、9 个静置点）。原回放和两平台检查仍须通过。保留失败 run、阶段及最近成功点。
2. 分组比较 100 → 500 → 1000 的同静置时长净值及段内走势。两端相同指标在两个区间均上升且对照不能解释时标记复查，尤其关注静置后线程和句柄、持续增长的私有提交。工作集波动、一次阶跃、CPU 累计增加不能单独定性。复核 PR 与独立 Main 运行。未收敛或矛盾数据保留待查，功能绿灯不能替代趋势判断。
3. 可重复异常先隔离路径，核查所有权及释放证据，必要时增加针对性对照。确认缺陷后修复并按原矩阵回归。无累积证据仅限本次时长和负载。不得外推真实桌面或长期稳定。
4. [能力矩阵](03-development-and-acceptance.md) 分开记录 P04 自动化、资源结论、桌面待验及发布限制。无未解决的功能或资源阻断后可启动 P05 独立用户词库契约与合成回放。真实缩放、多屏和宿主体验仍待验。
