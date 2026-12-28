# P04 候选窗与设置

[PR #54](https://github.com/valuetodays/keyink/pull/54) 合并至 `a4daa288bf88f4ec297ca7da6204be3910a02999`。[Main CI #163](https://github.com/valuetodays/keyink/actions/runs/52288324542) Windows 114/114、Ubuntu 104/104。四码输入和定位回放通过，物理多屏待验。

## DEC-10 确认的默认值

| 编号 | JSON 字段 | 默认值和含义 |
| --- | --- | --- |
| 01、02 | ascii_dot_after_digit | true，数字后保留 ASCII 点号，包括 3.14、1.2.3 和 192.168.1.1。第一处点号无法预知后续用途，所以共用一个开关 |
| 03 | auto_commit_unique | true，四码唯一候选自动提交。关闭则手动确认 |
| 04 | fifth_key | visible，重码等候选择，第五码提交当前页首项。first 提交全表该编码首项，wait 等待手动选择。空码继续按 DEC-08 重开 |
| 05 | shift_toggle | true，单按 Shift 取消当前组合并切换中英文。关闭后透传 |
| 06 | ctrl_period | true，Ctrl + 主键盘句点切换中英文标点。关闭后交给应用 |
| 06 | chinese_punctuation | true，中文模式初始使用中文标点。false 使用英文标点 |
| 07 | page_size | 5，每页 1 到 9 项 |
| 08 | orientation | horizontal 横排，可选 vertical 竖排 |
| 09 | remember_language_per_app | true，按应用分别记忆中英文。首批按宿主进程生存期隔离，不保存程序路径、窗口名或输入历史 |

## P04.01 文件与工具

当前用户的 `%LOCALAPPDATA%\KeyInk\settings.json` 是唯一配置文件。[完整示例](../examples/settings.json) 可复制后手改。采用 JSON 一种格式，避免两个文件互相覆盖。UTF-8，上限 64 KiB，version 必须为整数 1。缺失的可选项使用默认值。未知字段、重复字段、非法值、错误类型或不支持的版本整体拒绝，禁止部分写入。文件缺失使用默认值。运行时解析失败保留原文件并按默认值工作。

仓库根目录可运行 `cargo build --locked --release -p keyink-windows --bin keyink-settings`。在 PowerShell 进入 target/release 后，每条命令独立执行。

| 命令 | 用途 |
| --- | --- |
| `.\keyink-settings.exe show` | 查看当前完整配置 |
| `.\keyink-settings.exe export my.json` | 导出完整 JSON 到新文件，已存在则拒绝覆盖 |
| `.\keyink-settings.exe check my.json` | 只读校验 |
| `.\keyink-settings.exe import my.json` | 校验并保存全部配置，缺省项补齐 |
| `.\keyink-settings.exe reset` | 将已知默认值写入用户文件，建议先导出 |

同目录独占创建临时文件，写完同步后重命名替换。失败时清理本次临时文件。测试在临时目录中验证示例、缺失项、拒绝坏文件、往返、重启读取和恢复默认。设置工具与输入法分别验收。P04.02 接入运行时，图形设置与桌面体验单独验收。
