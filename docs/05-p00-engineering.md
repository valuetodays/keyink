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

P00.01 待核对 PR 最新提交和合并后的独立 main push。后续以运行链接、实际 SHA、job 和日志归档。P00.02 才引入 Windows 隔离探针。
