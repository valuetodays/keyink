# P04 候选窗与设置

[PR #54](https://github.com/valuetodays/keyink/pull/54) 合并至 `a4daa288bf88f4ec297ca7da6204be3910a02999`。[Main CI #163](https://github.com/valuetodays/keyink/actions/runs/52288324542) Windows 114/114、Ubuntu 104/104。四码输入和定位回放通过，物理多屏待验。

## DEC-10 确认的默认值

| 设置菜单 | JSON 键名 | 默认值和含义 |
| --- | --- | --- |
| 配置 | `settings.version` | 2，文件格式版本，不作为菜单选项 |
| 输入 | `input.autoCommitUnique` | true，四码唯一候选自动提交。关闭则手动确认 |
| 输入 | `input.fifthKey` | visible，重码等候选择，第五码提交当前页首项。first 提交全表该编码首项，wait 等待手动选择。空码继续按 DEC-08 重开 |
| 输入 | `input.rememberLanguagePerApp` | true，按应用分别记忆中英文。首批按宿主进程生存期隔离，不保存程序路径、窗口名或输入历史 |
| 标点 | `punctuation.chinese` | true，中文模式初始使用中文标点。false 使用英文标点 |
| 标点 | `punctuation.asciiDotAfterDigit` | true，数字后保留 ASCII 点号，包括 3.14、1.2.3 和 192.168.1.1。第一处点号无法预知后续用途，所以共用一个开关 |
| 快捷键 | `shortcuts.shiftToggle` | true，单按 Shift 取消当前组合并切换中英文。关闭后透传 |
| 快捷键 | `shortcuts.ctrlPeriod` | true，Ctrl + 主键盘句点切换中英文标点。关闭后交给应用 |
| 候选窗 | `candidate.pageSize` | 5，每页 1 到 9 项 |
| 候选窗 | `candidate.orientation` | horizontal 横排，可选 vertical 竖排 |

## P04.01 文件与工具

当前用户的 `%LOCALAPPDATA%\KeyInk\settings.json` 是唯一配置文件。[完整示例](../examples/settings.json) 可复制后手改。采用 JSON 一种格式，避免两个文件互相覆盖。UTF-8，上限 64 KiB，新版要求 `settings.version` 为整数 2。缺失的可选项使用默认值。未知字段、重复字段、非法值、错误类型或不支持的版本整体拒绝，禁止部分写入。文件缺失使用默认值。首次读取解析失败保留原文件并按默认值工作。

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

- 通过 prepare-trial.ps1 新建的试用目录包含 keyink-settings.exe。配置独立于词库、DLL 和试用目录。P04.05 起支持后台更新。
- 自动加载在后台读取本机固定盘上的配置。首次读取失败用默认值，热更新失败保留上次有效配置，不改坏文件。显式绑定快照的 P03 诊断回放固定手动上屏、竖排，隔离用户偏好。
- 点号规则只跟踪当前上下文中上一个透传的数字键，不回读文档，不能推断点击移位、粘贴或光标前的任意文字。选词数字不触发规则。标点切换只影响当前处理器；英文标点在空闲时透传，组合时随候选提交。
- 语言开关控制同一进程内的记忆，DLL 卸载后清空。不同进程分别维护，即使属于同一软件。关闭时失焦后恢复中文。运行中切换语言和标点不会反写配置文件。
- 页大小与排版独立。横排按当前页等分，长词省略显示，提交完整文本。竖排至多十行（含编码栏），位置不足沿用隐藏策略。

### 可重放验收

`bash scripts/verify.sh` 在 Windows 隔离当前用户目录，使用合成快照、真实 DLL 与隐藏编辑框。每轮分别测试缺文件、自定义配置、非法页大小。默认 QVLF 单候选直接提交，AAAA 七候选翻页后 Q 提交第六项，横排高度不变。自定义手动提交、每页四项、竖排及 first 时，末页高度缩小，第五码提交第一项。对照数字后点号、Ctrl + 句点、Shift 与焦点恢复。坏文件须保留原样并使用默认行为。第四组开启 wait、每页九项、英文标点，关闭语言记忆，验证第五码保留候选、第七项可选、组合加半角逗号、失焦后恢复中文。桌面应用、真实多屏缩放、完整词库复测另记。

## P04.03A 菜单与点分键名

[PR #56](https://github.com/valuetodays/keyink/pull/56) 合并至 `753b99d36bef40b6bb8133a18993d9393cb4b5fe`。[Main CI #169](https://github.com/valuetodays/keyink/actions/runs/52291666978) Windows 119/119、Ubuntu 109/109，debug 和 release 四组配置回放通过。

键名与菜单共用一套分类。点号属于键名本身，所有值都在同一层。只改候选窗时可以直接这样写。

```json
{
  "settings.version": 2,
  "candidate.pageSize": 7,
  "candidate.orientation": "vertical"
}
```

使用标准 JSON，不支持注释和尾逗号。v1 文件继续用 `"version": 1` 和原有下划线键名。读取、校验不会重写文件。新版工具显示、导出、导入保存和恢复默认统一使用 v2。新旧格式混用、重复键、嵌套对象和未知键均拒绝。旧版程序不能读取 v2，回退前请保留原始 v1 文件副本。升级可先用新版 export 导出新文件，核对后再 import。两个版本使用相同默认值。

### 在 VS Code 中编辑

将 [settings.schema.json](../examples/settings.schema.json) 下载到本机。可以在 VS Code 用户设置中为键墨文件单独关联本地 Schema。将以下数组项加入已有的 `json.schemas`，按实际位置修改路径。此片段只用于编辑器设置，勿放入键墨文件。

```json
{
  "json.schemas": [
    {
      "fileMatch": ["**/KeyInk/settings.json"],
      "url": "file:///C:/KeyInk/settings.schema.json"
    }
  ]
}
```

Schema 包含中文说明、枚举、页大小范围和默认值。运行时不依赖编辑器或网络。图形设置页沿用同一菜单和选项名，后续单独验收。

### 回归范围

双平台测试覆盖全字段迁移、示例与默认值一致、Schema 键名和默认值、混写与重复拒绝、跨进程导出再导入。Windows 合成快照保留旧版手动确认回放，另用新版执行竖排、非法页大小回退、等待选词等场景。VS Code 交互提示与实机输入另验。

## P04.03B Windows 图形设置

[PR #57](https://github.com/valuetodays/keyink/pull/57) 合并到 `23d53ae4cfe2b0ea0e87a165b89ec71206bea9fd`。[独立 Main CI #171](https://github.com/valuetodays/keyink/actions/runs/52293494444) Windows 120/120、Ubuntu 110/110。旧版迁移、点分键名和两种构建的配置回放通过。

在 Windows x64 运行 `cargo run --locked -p keyink-preferences`，或双击新建试用目录下的 `keyink-preferences.exe`。无需管理员权限、词库或注册。左侧按输入、标点、快捷键、候选窗分类，右侧对应九项偏好。用方向键切换分类，Tab 移动焦点。

- 切换分类保留编辑内容。恢复默认值作用于所有分类的草稿。取消、Esc 或关闭窗口放弃修改。
- 保存后关闭，写入完整 v2 JSON。自动加载的输入法会在空闲时更新。CLI 仍提供校验、导入、导出。
- 文件损坏时拒绝编辑。先备份原件再修复。保存前重新读取并比较生效配置，发现变化时拒绝写入，请取消后重开。不检测纯排版变化，也不保证比较与替换之间的并发互斥。

### 选型与验证

使用系统标准控件、对话框单位与系统 DPI 感知，避免为九个选项引入常驻服务或额外 GUI 依赖。参见 [对话框模板](https://learn.microsoft.com/windows/win32/api/winuser/ns-winuser-dlgtemplate) 和 [键盘消息处理](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-isdialogmessagew)。跨屏移动缩放与布局待实机验证。

Windows CI 在 debug 和 release 创建隐藏窗口，使用临时目录。缺文件打开应显示默认、不写盘。逐页更改九项后保存并重新打开，逐项检查。恢复默认后取消应保持原值，再恢复并保存应得到默认值。外部修改与损坏文件均不得被覆盖。实机另验 100%/150% 缩放、焦点、Esc、保存后重启目标应用和实际输入。可移除独立窗口，保留原 CLI 和配置文件。

## P04.03C 设置搜索与文件操作

[PR #58](https://github.com/valuetodays/keyink/pull/58) 合并至 `80b4f1b3a9703a08190218b77ba4051aa9a62eae`。[Main CI #175](https://github.com/valuetodays/keyink/actions/runs/52310136365) Windows 122 次、Ubuntu 110 次测试通过。包含隐藏设置窗口在两种构建下的回放。

- 按中文、菜单名或点分键名筛选。英文忽略大小写，空格分隔的条件同时生效。试用 `candidate.pageSize` 或 `@modified 候选窗`。清空搜索返回分类。
- “已修改”筛选当前草稿中偏离默认值的选项。行内“未保存”表示相对打开时有改动，优先于“已修改”。重置只作用于当前行，全部重置跨分类。保存之前均可取消。
- “打开 JSON”使用系统记事本打开已保存的文件。首次使用需先保存。若在外部改变了生效值，请取消后重开窗口。
- “导入”校验整份 v1 或 v2 文件，替换全部草稿，缺省项补默认值。若有未保存内容，可先导出。文件不合法则保留原草稿。只有点击保存才应用。
- “导出”将当前草稿写成完整 v2 JSON，要求选择新文件。重复导出不覆盖已有文件。请选择独立备份路径。

### 工程验收

Windows 下运行 `cargo test --locked -p keyink-preferences`，release 另加 `--release`。临时目录回放旧版导入、中文和英文键搜索、多条件筛选、无匹配、单项恢复、错误文件、重复导出、再次导入保存。文件选择使用 [Windows 通用对话框](https://learn.microsoft.com/windows/win32/api/commdlg/ns-commdlg-openfilenamew)，设置 OFN_NOCHANGEDIR，避免改变进程工作目录。真实选择窗口、记事本联动、键盘焦点与多屏缩放待实机验收。

## P04.04 候选窗外观与实时预览

[PR #59](https://github.com/valuetodays/keyink/pull/59) 合并至 `ff83c9ae97f3ec9b2cff5b797738d6d96b6775d0`。[独立 Main CI #178](https://github.com/valuetodays/keyink/actions/runs/52320618483) Windows 124 次、Ubuntu 110 次测试通过。包含两轮设置窗口回放，桌面验收暂缓。

打开 keyink-preferences.exe，搜索 `appearance` 或选择左侧外观分类。下方使用固定示例展示草稿，最多显示三个候选，空间不足时缩小。示例不读取真实输入、剪贴板或用户词库。重置与取消沿用原语义。保存后，后台刷新完成的输入法会从下一次空闲输入开始使用新设置。

| 键名 | 默认值 | 可选值 |
| --- | --- | --- |
| `appearance.fontFamily` | Microsoft YaHei UI | Microsoft YaHei UI、SimSun、KaiTi、SimHei。字体缺失由系统替代 |
| `appearance.fontSize` | 16 | 12 到 28，按 96 DPI 像素计算 |
| `appearance.theme` | system | system 使用系统窗口与选中色，light 浅色，dark 深色 |
| `appearance.backgroundColor` | auto | 主题背景或 #RRGGBB |
| `appearance.textColor` | auto | 主题文字或 #RRGGBB，背景自定义时 auto 选黑白文字 |
| `appearance.highlightColor` | auto | 主题选中色或 #RRGGBB，自定义时高亮文字选黑白 |
| `appearance.borderRadius` | 0 | 0 到 16，0 为直角 |
| `appearance.padding` | 6 | 0 到 16，垂直留白，左右额外保留 4 像素 |

外观键是 v2 的可选扩展。旧 v1、v2 缺项采用默认值，旧程序会拒绝新增字段，降级前请保留原配置。系统配色取自 [GetSysColor](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-getsyscolor)，不读取应用深色模式注册表。圆角区域按 [SetWindowRgn](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-setwindowrgn) 的所有权规则处理。自定义前景和背景时请保证颜色易于辨认。

### 验收

`bash scripts/verify.sh` 覆盖默认值与 Schema、错误范围和颜色拒绝、配置往返、96/144/192 DPI 的大字号边界。Windows 增加配色通道、真实弹窗圆角与焦点、隐藏设置页预览、取消写入与保存重读。实机另验浅深配色、字体缺失、多屏缩放、圆角、预览与真实输入观感。

## P04.05 配置热更新

[PR #60](https://github.com/valuetodays/keyink/pull/60) 合并到 `ba426a9dde297e5bff23b30b7beb12bc68f597a1`。[Main CI #181](https://github.com/valuetodays/keyink/actions/runs/52324078904) Windows 129 次、Ubuntu 112 次测试通过，包含调试版和发布版设置预览。

- 图形设置保存、CLI 导入或重置、直接编辑用户 JSON 均走同一通知路径。只更新偏好，不重新加载词库。已明确绑定诊断快照的回放继续使用固定策略。
- Windows 本地固定盘使用 [目录变更通知](https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-findfirstchangenotificationw) 观察文件名、大小与写入时间，收到通知后重新布防并等待 35 毫秒合并连续写入。每 30 秒重建监听并复查。目录尚未建立或通知不可用时每秒重试。该间隔不代表端到端延迟保证。
- 加载回调借助 [CallbackMayRunLong](https://learn.microsoft.com/windows/win32/api/threadpoolapiset/nf-threadpoolapiset-callbackmayrunlong) 声明长等待。相同 DLL 下的处理器共享后台等待，不启动常驻服务。最后一个处理器释放后停止，沿用模块延迟释放保护。若无法创建停止事件，仅提供启动时的配置。
- 在下一次空闲按键预测应用已发布的配置。组合、等待提交、未完成的 Shift 和标点预测保持原策略。保留当前语言，只有初始标点偏好发生变化时才重设标点模式。当前组合持续顶字时可能推迟到组合清空。
- 删除、损坏、访问失败时保留上一次有效设置。请使用重置命令恢复默认。修正文件后自动恢复。冷启动缺文件使用默认值。编辑器自身的草稿与外部冲突检查不变。

### 可重放验收

在 Windows x64 运行 `bash scripts/verify.sh`。仅测试构建导出配置变更与拒绝计数，正式 DLL 必须不存在。临时目录中按 QV，原子替换为手动确认，等待发布后继续 LF，旧组合仍自动提交。再次输入则需手动提交。写入非法页大小应继续手动确认。等待宿主写入期间恢复自动提交，验证没有重复或遗漏，切至英文后再改配置并验证语言保持。释放后检查模块卸载。Release 另用 measure-hosts.ps1 的 -CheckReload 选项隔离两个子进程，每个进程四个处理器。全部确认手动提交后，父进程原子替换配置，逐个处理器验证自动提交。各释放三个后再切回手动，验证剩余实例仍可更新。通过重复合成输入观察生效，超时视为失败，不将等待间隔当作传播延迟。真实桌面软件与时延待实机验证。

## P04.06 热更新性能与稳定性

[PR #61](https://github.com/valuetodays/keyink/pull/61) 合并至 `4f8349a05883520450656a4a5c73797c75819259`。[Main CI #185](https://github.com/valuetodays/keyink/actions/runs/52328814638) Windows 129 次、Ubuntu 112 次 Rust 测试通过。两进程各四处理器更新及释放后存活者回放通过。[专项基线与复现](10-p04-reload-benchmark.md) 单独记录传播、资源和调用耗时。
