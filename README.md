# KeyInk（键墨输入法）

KeyInk (键墨输入法) — A lightweight, extensible, open-source Wubi input method for Windows, written in Rust with an offline-first design.

键墨是面向 Windows 的开源五笔输入法项目。首期规划支持纯五笔 86 和独立扩展词库，后续考虑五笔拼音混输与 Linux 适配。

当前开展 [P06 日用兼容与性能验证](docs/13-p06-daily-input.md)，P00 桌面实机验收暂缓，尚无可安装版本。安装 rustup 和本机链接工具后（Windows x64 MSVC 还需 PowerShell 7），可通过 Git Bash 或 Bash 运行 `bash scripts/verify.sh`。

Windows 用户可双击试用目录中的 `keyink-preferences.exe` 打开图形设置。可按中文或点分键名搜索，输入 `@modified` 查看非默认项，也可导入或导出 JSON。外观菜单支持字体、字号、主题、三种颜色、圆角、内边距与实时示例预览。保存后后台刷新，已开始的编码继续沿用原设置。开发环境可单独执行 `cargo run --locked -p keyink-preferences`，无需注册输入法或下载词库。

在设置中点击“用户词库”，也可运行 `keyink-preferences.exe --personal`。输入 1 至 4 位五笔编码和词条，可添加、撤回自造词，设置或取消置顶、屏蔽。操作立即写入 `%LOCALAPPDATA%\KeyInk\personal.v1`，关闭窗口不会撤销。此文件为明文，请妥善保管。搜索仅列出个人规则，最多显示前 200 条。多个窗口同时编辑时，遇到冲突请刷新后核对再操作。

点击“备份…”另存为新的 `.backup` 明文文件。“恢复…”会整份替换个人规则，默认取消。确认后会先把当前版本保存在 `%LOCALAPPDATA%\KeyInk\backups`，请自行保管或清理。

点击“选择码表…”打开本地 Rime 五笔 86 的 `*.dict.yaml` 原表。输入词组后点击“自动取码”，有多个编码时请在列表中选择，核对后再点击“添加自造”。码表只在本次窗口内使用，未加载码表也可以手工输入编码。

- [产品规划](docs/01-product-plan.md)
- [技术架构设计](docs/02-architecture.md)
- [分阶段研发及验收计划](docs/03-development-and-acceptance.md)
- [五笔 86 码表调研与 DICT 专项](docs/04-dict-research.md)
- [P00 工具链与验证说明](docs/05-p00-engineering.md)
- [P01 输入状态机与验收](docs/06-p01-input-engine.md)
- [Windows 本地试用目录准备（不注册系统）](docs/08-p03-windows.md#p0307b-本地试用目录)
- [P02 外置词库与编译器](docs/07-p02-dictionaries.md)
- [P05 用户词库](docs/12-p05-user-dictionary.md)
- [研发协作规范](AGENTS.md)
- [Apache License 2.0](LICENSE)
- [用户设置与默认值](docs/09-p04-settings.md) · [完整 JSON 示例](examples/settings.json) · [编辑器补全 Schema](examples/settings.schema.json)
