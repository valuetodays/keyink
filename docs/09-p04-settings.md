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

## P04.02 Windows 接入

[PR #55](https://github.com/valuetodays/keyink/pull/55) 合并至 `8e4553a4f35624132e85080ab852e3695f43cadc`。PR CI #164 格式检查失败，修复后 [#165](https://github.com/valuetodays/keyink/actions/runs/52290091371) Windows 118/118、Ubuntu 108/108。[独立 Main CI #166](https://github.com/valuetodays/keyink/actions/runs/52290610096) Windows 118/118、Ubuntu 108/108。

- 通过 prepare-trial.ps1 新建的试用目录包含 keyink-settings.exe。配置独立于词库、DLL 和试用目录。修改只影响之后创建的处理器，请完全退出并重开目标应用。没有热重载或图形设置页。
- 自动加载在后台一次性读取本机固定盘上的配置。读取失败或内容错误则整份回退到默认值，不改坏文件。显式绑定快照的 P03 诊断回放固定手动上屏、竖排，隔离用户偏好。
- 点号规则只跟踪当前上下文中上一个透传的数字键，不回读文档，不能推断点击移位、粘贴或光标前的任意文字。选词数字不触发规则。标点切换只影响当前处理器；英文标点在空闲时透传，组合时随候选提交。
- 语言开关控制同一进程内的记忆，DLL 卸载后清空。不同进程分别维护，即使属于同一软件。关闭时失焦后恢复中文。运行中切换语言和标点不会反写配置文件。
- 页大小与排版独立。横排按当前页等分，长词省略显示，提交完整文本。竖排至多十行（含编码栏），位置不足沿用隐藏策略。

### 可重放验收

`bash scripts/verify.sh` 在 Windows 隔离当前用户目录，使用合成快照、真实 DLL 与隐藏编辑框。每轮分别测试缺文件、自定义配置、非法页大小。默认 QVLF 单候选直接提交，AAAA 七候选翻页后 Q 提交第六项，横排高度不变。自定义手动提交、每页四项、竖排及 first 时，末页高度缩小，第五码提交第一项。对照数字后点号、Ctrl + 句点、Shift 与焦点恢复。坏文件须保留原样并使用默认行为。第四组开启 wait、每页九项、英文标点，关闭语言记忆，验证第五码保留候选、第七项可选、组合加半角逗号、失焦后恢复中文。桌面应用、真实多屏缩放、完整词库复测另记。
