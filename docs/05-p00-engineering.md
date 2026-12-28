# P00 工程记录

[阶段验收计划](03-development-and-acceptance.md) · [外置词库决策](04-dict-research.md)

## P00.01 工具链基线

基于 [PR #1](https://github.com/valuetodays/keyink/pull/1) 合并提交 eb96fbc66c63bbf8986c25e45a393ad594a2123c。该次 main push 尚无 CI。当前仅建立可移植核心骨架，版本 0.1.0-dev，禁止发布 crate。无第三方 Rust 依赖，未接入 TSF 或词库。

采用 Rust 1.85.1、Edition 2024、resolver 3 和提交的锁文件。固定补丁版本让两端获得一致的格式化和 Clippy 结果。升级需提交工具链及锁文件差异并复跑两端。核心禁用 unsafe，后续平台边界另行审查。

安装 rustup 后，在 Windows Git Bash（需 MSVC 链接器与 Windows SDK）或 Ubuntu Bash（需系统链接器）运行：

```bash
bash scripts/verify.sh
```

首次运行需要获取工具链组件。脚本输出 UTC 时间、耗时、退出码、编译器和 Cargo 信息，依次检查格式、严格 Clippy、锁定构建、单元及集成测试，失败立即退出。可设置 EXPECTED_HOST 为 invalid 做反向检查，预期非零退出。

| 检查名 | 预期主机 | 当前验证范围 |
| --- | --- | --- |
| Toolchain (windows-2022) | x86_64-pc-windows-msvc | Windows 原生编译、链接、运行 |
| Toolchain (ubuntu-24.04) | x86_64-unknown-linux-gnu | 可移植核心编译、链接、运行 |

工作流在 PR、main push 和手工调度触发，两个 job 独立完成。当前仅验证版本格式和公共版本接口。两个平台运行同一组用例，统计时区分执行次数与独立用例数。未设置分支保护。Windows 桌面输入、安装及 Linux 输入法支持均待另验。

## 验收记录

2026-12-28 · P00.01 工程通过。[PR #2](https://github.com/valuetodays/keyink/pull/2) head 8221fb02560d55b9190f7959c06b901c04469c7b。两次运行均核对各 job 日志，rustc 1.85.1，两项测试在每端均为 2/2，零失败、忽略及过滤。下表为验证脚本耗时，含工具链准备，非输入法性能。

| 运行 | 受测 SHA | Windows | Ubuntu |
| --- | --- | --- | --- |
| [PR CI #1](https://github.com/valuetodays/keyink/actions/runs/52211615404) | bf357e98fc9d78dcf550eaab2fdae0dc95b624e2 | 16 s | 8 s |
| [Main CI #2](https://github.com/valuetodays/keyink/actions/runs/52211712607) | f296a35d23b78be67cc7ae42fa535cad9a6c8942 | 15 s | 8 s |

## P00.02A · Windows DLL 加载实验

目标是先验证宿主能按 Windows ABI 加载独立 Rust DLL 并调用两个入口。仅使用自有构建产物，无注册、无安装、无按键监听。实验不实现类工厂，绝不能安装为输入法。参考微软 [DllGetClassObject](https://learn.microsoft.com/en-us/windows/win32/api/combaseapi/nf-combaseapi-dllgetclassobject) 和 [DllCanUnloadNow](https://learn.microsoft.com/en-us/windows/win32/api/combaseapi/nf-combaseapi-dllcanunloadnow)。

Windows x64 MSVC 使用 Git Bash、PowerShell 7 和本机链接工具，执行 `bash scripts/verify.sh`。该脚本在 Windows 运行整个 workspace，然后用独立 pwsh 进程对生成的 debug DLL 进行三轮加载。每轮解析两个导出、检查空闲可卸载、未知 CLSID 返回 CLASS_E_CLASSNOTAVAILABLE 且清空输出、空输出地址返回 E_POINTER、再次检查空闲并释放模块引用。任一断言失败均使 CI 失败。释放调用不能证明其他宿主的对象生命周期正确。

Ubuntu 继续 fmt 全仓，Clippy、构建、测试将 --workspace 替换为 --package keyink-core。Windows 探针不计入 Ubuntu 结果。回退只需撤销本批变更，无系统配置待清理。

后续分步验证真实类工厂、文本服务激活与停用，再提供隔离账户注册及清理脚本。P00.02 的注册切换、失败恢复和实机验收仍待完成。
