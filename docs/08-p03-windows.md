# P03 Windows 输入适配

[PR #26](https://github.com/valuetodays/keyink/pull/26) 恢复离线工作流后 [PR CI #71](https://github.com/valuetodays/keyink/actions/runs/52233785738) 和 [Main CI #72](https://github.com/valuetodays/keyink/actions/runs/52233952708) Windows、Ubuntu 各 79/79，合成校验各 6/6。基线 366a4eb36c5d0168e54665860077adc2dcfd30b2。

| 编号 | 范围 | 验收边界 |
| --- | --- | --- |
| P03.01 | keyink-windows 线程与焦点 | 同一线程串行处理，失焦、停用、访问改变撤销请求 |
| P03.02 | 输入引擎与词库快照 | 合成及固定原表回放，组合期间快照保持 |
| P03.03 | 按键路由与编辑请求 | 预判无副作用、拒绝可重选、重复和过期不能写入 |
| P03.04 | 正式 COM 与 TSF 接线 | 类工厂、按键订阅、焦点与访问判定、编辑回调、卸载及异常边界 |
| P03.05 | 组合与候选呈现 | 文档组合串、选词翻页、光标位置、多屏 DPI、焦点及无障碍 |
| P03.06 | 注册恢复和宿主矩阵 | 独立标识、回滚、宿主重启、实机输入和清理 |
| P03.07A | 外置快照 | 正式 DLL 自动发现、完整性检查、基础回退与按键透传 |
| P03.07B | 本地试用目录 | 只读编译、可选扩展、拒绝覆盖、正式 DLL 回放 |
| P03.07C | 只读预检 | 注册冲突、DLL 类型和快照完整性 |
| P03.07D | 注册后自动加载 | 独立进程激活时间、就绪时间及进程内存增量 |

## P03.01–03 约定

正式模块独立于 experiments/tsf-probe。Bridge 每个输入线程一份，Rc 焦点令牌限制跨线程移动。每次获得焦点或访问属性变化创建新令牌。只读、敏感、未知状态禁用输入处理。失焦与停用清除组合和票据，过期失焦通知不能取消新组合。中英文状态在同一 Bridge 内保持。接入层须在实际写入前重新检查上下文与访问状态。

按 [ITfKeyEventSink](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nn-msctf-itfkeyeventsink) 区分预判和实际按键。test 只判断归属，press 才更新状态。接入方传入无修饰虚拟键、已按布局翻译的标点、独立 Shift 单击或快捷键。A–Y 编码，数字 1–9 选当前页，空格首选，PageUp/Down 翻页，Enter 原码，Esc 取消，Backspace 退格。暂用 Shift 单击取消并切换，中文标点走 DEC-09。未处理键和快捷键透传并撤销旧组合。若预判透传后没有实际回调，接入层须在文档或选择变化时另行撤销。Busy、Full、Unresolved 必须交给宿主明确处理，禁止静默丢弃或无限重放。

Submit 只代表申请编辑。接入层按 [RequestEditSession](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfcontext-requesteditsession) 区分请求失败、排队和实际完成。排队不调用 finish，拒绝时传拒写回调，合法编辑会话中用原焦点及一次性票据执行写入。view 为借用的编码和当前页数据，不持久化、不记录内容。当前只实现可测试的适配逻辑，不创建 COM 对象、不注册系统组件、不显示窗口。

在固定原表通过 DICT-01 后，用以下命令复跑独立实验。

```bash
cargo run --locked --release -p keyink-windows --example bridge_replay -- "/path/to/wubi86.dict.yaml"
```

2026-12-28 · [CI #73](https://github.com/valuetodays/keyink/actions/runs/52234883119) 因测试排版失败，修正后 [专项 CI #74](https://github.com/valuetodays/keyink/actions/runs/52234969600) head 9b7a37a6c343020a069dc238ed8dd735e7a36b21。Windows 2022、Ubuntu 24.04 各 85/85 和离线合成校验 6/6。两端均在回放前后通过 DICT-01。Release 回放 32 次 qvlf 和中文逗号。第一次在已有组合时停用专业词库，仍提交“键墨，”，其后 31 次均提交“急转，”。32 次重复票据均未调用写入。另有合成测试覆盖延迟失焦、错误票据、限制区域、快捷键、英文、原码、拒绝后重选、标点和空码。专项后移除临时下载步骤，原表不入库。Windows 注册检查属于 P00 探针。

[PR #27](https://github.com/valuetodays/keyink/pull/27) 离线 [CI #75](https://github.com/valuetodays/keyink/actions/runs/52235173910) 与 [Main CI #76](https://github.com/valuetodays/keyink/actions/runs/52235326003) 各端 85/85 和合成校验 6/6。main bfa09ab7601eeb8ae26507daeaf7d5ea82975720。

## P03.04A 编辑请求状态与重入

适配层 Driver 持有线程内的 Bridge。每次提交只生成一个 Edit，回调只弱引用所属实例。未来 COM 接线必须区分外层 HRESULT 和内部会话结果。请求拒绝调用 deny，TF_S_ASYNC 仅记录 queued 并保留 Edit。同步执行可能早于请求返回，后到的拒绝或排队状态不能重复推进。主动拒绝必须处理 Commit::Unconsumed 返回的第五键。回调被直接释放时只撤销待提交状态，无法替宿主补键。

真正进入原上下文的合法编辑会话后重新判定权限，由 run 准备 [InsertTextAtSelection](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfinsertatselection-inserttextatselection) 所需 UTF-16 及 LONG 长度。计数单位为 UTF-16 码元，不附加终止符。输入仅在调用期间有效。不得持有 Bridge 借用跨越宿主调用。写入前消费回调，返回后再核对焦点与票据。宿主重入导致焦点变化但已成功插入时返回 WrittenAfterReset，不重发，不清空新组合。写入闭包 panic 时状态不确定，撤销仍匹配的旧上下文并返回 WriterFault。该保护不代替未来每个 FFI 边界的异常隔离。

验收使用模拟回调，覆盖排队、同步早到、拒绝、第五键、代理对、重入、权限变化、释放和异常。仍需 P03.04B 接入真实 COM 类工厂与 TSF 生命周期。

[PR #28](https://github.com/valuetodays/keyink/pull/28) [PR CI #77](https://github.com/valuetodays/keyink/actions/runs/52235640772) 与 [Main CI #78](https://github.com/valuetodays/keyink/actions/runs/52235809404) 两端各 92/92，合成校验 6/6。main fb16f72258b0357600b8f40796427b7878765a22。

## P03.04B1 独立 DLL 与订阅生命周期

crates/keyink-tsf 生成 keyink_tsf.dll，CLSID 为 `3b9a748e-539a-48be-81aa-2d5ee707f520`。沿用 P00 已验证的 COM ABI，独立编译，不链接探针，不导出探针入口。尚无注册入口或安装脚本。宿主在所属 STA 调用，IUnknown 统一标识。对象及服务器锁共同阻止卸载。Activate 查询按键管理器并订阅，失败释放临时引用。Deactivate 退订失败时保留管理器和对象供重试，成功后释放。不持有模块锁调用外部接口。

Windows x64 运行 bash scripts/verify.sh，原探针测试后分别加载 Debug 和 Release 各三次，检查工厂、接口标识、锁、激活失败、重复激活、四种按键透传、退订失败及重试、重新激活和卸载。使用真实 DLL 与合成管理器，未注册正式组件。现阶段所有按键透传，不读文档。后续 B2 验证真实上下文、焦点和访问权限，再接入 Driver 与原生编辑会话。

[PR #29](https://github.com/valuetodays/keyink/pull/29) [PR CI #79](https://github.com/valuetodays/keyink/actions/runs/52239712227) 和 [Main CI #80](https://github.com/valuetodays/keyink/actions/runs/52239938138) 两端各 92/92，合成校验 6/6。Windows 正式 DLL 每轮 Debug、Release 各三次。main 6ee8e4f8b56d28dd68456dc1ae4feff495083cc4。

## P03.04B2a 文档身份与拒绝条件

仅在前台且订阅稳定时沿 ITfKeystrokeMgr 的 COM 身份查询 ITfThreadMgr，取 GetFocus、GetTop，以 IUnknown 身份核对回调上下文。未能查询、上下文不匹配或重入时透传。通过 [GetStatus](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfcontext-getstatus) 检查只读与加载状态，再核对当前视图 HWND 与线程焦点。标准 Edit 控件的密码与只读样式作为额外拒绝条件。没有密码样式不能证明允许输入。所有分支暂时透传，不存文档、窗口句柄和输入内容。COM 临时引用在本次 STA 调用内释放。

Windows 两种构建逐轮注入模拟线程、文档和上下文，检查无顶层文档、身份不一致、失焦、只读、加载、状态失败和视图失败。密码样式是分类函数测试。未在真实宿主识别密码框。后续 B2b 需验证输入范围和可编辑条件、处理权限切换及编辑时重新核对，再启用输入。

[PR #30](https://github.com/valuetodays/keyink/pull/30) [PR CI #81](https://github.com/valuetodays/keyink/actions/runs/52241909534) 与 [Main CI #82](https://github.com/valuetodays/keyink/actions/runs/52242113983) Windows 93/93，Ubuntu 92/92，合成校验各 6/6。main 6148ba8ac80339b7bf879eb10e320c5787e2b8d0。

## P03.04B2b 输入范围预检

通过 [RequestEditSession](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfcontext-requesteditsession) 申请同步只读会话，取默认选区，在有效 cookie 内使用 GUID_PROP_INPUTSCOPE 与 [GetValue](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfreadonlyproperty-getvalue) 读取范围元数据。只接受单个非临时选区的 VT_UNKNOWN，经 ITfInputScope 取得范围数组。释放选区、属性、VARIANT 和数组，不读取文字。回调仅在所属 STA 同步使用一次，返回后清除借用指针，多余引用在释放前阻止 DLL 卸载。

任一密码、隐私或 PIN 范围优先拒绝。仅接受非空且全部属于默认、普通文本、聊天的范围（最多 64 项）。其后仍要求标准 Edit 控件、窗口焦点和样式检查通过。外层请求或会话状态不确定、未知范围和未提供属性一律透传。通过预检不等于取得写权限，暂不消费按键。正式写入必须在编辑回调内重新核对文档与权限。

验证用合成 COM 选区、属性与范围数组，覆盖混合范围和拒绝请求。未验证桌面宿主、实际密码框或文档写入。

[CI #83](https://github.com/valuetodays/keyink/actions/runs/52246959408) 在 Windows 固定工具链上无法为裸指针生成默认值，[CI #84](https://github.com/valuetodays/keyink/actions/runs/52247086929) 指出 FFI 字段类型不透明。改为显式空值与 c_void 指针后 [CI #85](https://github.com/valuetodays/keyink/actions/runs/52247206729) Windows 94/94、Ubuntu 92/92。随后增加焦点往返重入和宿主保留回调的回归。焦点通知与停用递增代次，过期检查不得继续进入视图判断。

[PR #31](https://github.com/valuetodays/keyink/pull/31) [PR CI #86](https://github.com/valuetodays/keyink/actions/runs/52247451888) 和 [Main CI #87](https://github.com/valuetodays/keyink/actions/runs/52247674020) Windows 94/94，Ubuntu 92/92，合成校验各 6/6。main ab50f08cf6ad91f6cf73469bb1d58eaf124a6f23。

## P03.04B2c 显式快照与同步上屏

管理端在激活前通过 KeyInkBindSnapshot 提供已验证的有序 UTF-8 数据，首行 keyink-v1，随后每行一个编码和一个或多个按顺序排列的候选，Tab 分隔，限制 8 MiB。拒绝重复键、同码重复词及坏行，失败保留原快照。接口仅用于同一 STA 持有的本 DLL 主处理器，尚无自动安装或启动加载。无快照时继续透传。

标准 Edit 通过焦点、样式和范围预检后，使用五笔 Driver，五项一页，手动确认，顶字取当前页首项。暂只路由无修饰键，修饰组合和 Caps Lock 透传。焦点或上下文变化撤销旧组合。同步写会话在新 cookie 内重新检查原上下文与权限，通过 [InsertTextAtSelection](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfinsertatselection-inserttextatselection) 提交 UTF-16。写入拒绝允许手动重选，权限丢失撤销组合。没有异步降级。此阶段用隐藏 Edit 窗口和模拟 TSF 文档测试，未接入候选窗口、系统注册和普通应用验收。

[首轮 CI #88](https://github.com/valuetodays/keyink/actions/runs/52248375156) 合成提交通过，随后增加隐藏控件最终内容断言与管理端 Compiled::snapshot_v1 有序导出。导出仅供可信加载器在内存中传递，超限整份拒绝。测试宿主只对自身创建的隐藏控件应用插入并读回三个 UTF-16 码元，不记录内容。正式 DLL 不使用窗口消息模拟输入。

[PR #32](https://github.com/valuetodays/keyink/pull/32) [CI #89](https://github.com/valuetodays/keyink/actions/runs/52248674128) 和 [Main CI #90](https://github.com/valuetodays/keyink/actions/runs/52248932755) Windows 95/95，Ubuntu 93/93，各有合成校验 6/6。main 25caf105f8884539fd456d65cefaae863d4dbf71。正式 DLL 在隐藏 Edit 完成六轮合成回放。

## P03.04B2d 全量外置词库与正式 DLL

在 Windows x64 仓库根目录针对固定原表执行。脚本离线运行，需 PowerShell 7、Rust 和 MSVC。

```bash
pwsh -STA -NoProfile -File scripts/test-full-dictionary.ps1 "/path/to/wubi86.dict.yaml"
```

管理端从同一原表生成基础、启用合成扩展、停用扩展三份有序快照，要求恢复版与基础版逐字节相等。每次重新创建处理器，激活前绑定完整快照。每轮检查 25 个一级简码、键与墨的四码、qvlf 首选和扩展汉字，以及 fpgc 九页 45 项。前 29 次比对固定预期，后 45 次按快照顺序逐项比对，最终读回隐藏 Edit。只记录汇总数据。使用模拟 TSF 文档和真实 Windows 控件，不验证运行中热切换或真实桌面宿主。结束时清理临时快照，原表不入库。

[CI #91](https://github.com/valuetodays/keyink/actions/runs/52250627932) 快照恢复通过，debug 基础版回放在测试宿主 SendMessageW 发生 0xC0000005。改为隐藏父窗口下的可水平滚动 Edit 子控件，并在同步消息期间持有独立 UTF-16 缓冲区。两项调整同时生效，未单独定位根因。未修改正式 DLL。

2026-12-28 [专项 CI #92](https://github.com/valuetodays/keyink/actions/runs/52250934044) 提交 `a24a682b058d51513c5b7b7c134113c379667951`。Windows 2022 x64 的 debug、release 各执行三轮，每轮 99,054 个编码，候选数依次为 136,239、136,240、136,239。共 444 次提交，六次整段读回均一致。原表摘要保持不变，停用扩展后与基础快照逐字节一致。脚本用时 11,568 ms，含构建，不代表按键耗时。已移除专项取表步骤，常规 CI 保留合成回归。

[PR #33](https://github.com/valuetodays/keyink/pull/33) 已合并，main `860b08f1d84fdc6031667f6ad31defc7717c57f1`。[Main CI #94](https://github.com/valuetodays/keyink/actions/runs/52251384836) Windows 95/95，Ubuntu 93/93，合成各 6/6。

## P03.04B3 选词异步编辑会话

依照 [RequestEditSession](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfcontext-requesteditsession)，空格和数字选词允许宿主同步执行或延期。第五码可能需要归还按键，继续同步。仅外层成功且会话返回 TF_S_ASYNC 才保留未执行的请求。STA 上持有处理器和原上下文引用，回调时检查焦点代次、票据、当前文档、输入范围和窗口。只在写入期间生成 UTF-16。失焦、换文档、敏感区和重复回调不得写入。新按键到来时撤销尚未交付的旧组合，避免吞掉新键。宿主直接释放未执行请求后允许手动重选，不自动重试。

在 Windows 运行 scripts/test-probe.ps1 对应的合成回放。输入 A、空格，模拟拒绝后迟到、失焦再聚焦、权限变化、上下文替换、放弃回调和手动重选。每次排队检查写入数不变，成功回调后再调用一次并核对隐藏 Edit。真实应用调度、同一上下文内光标移动及连续快速输入体验留待实机验收。

[首轮 CI #95](https://github.com/valuetodays/keyink/actions/runs/52252196065) Windows 六轮基础异步回放通过。追加 A、空格排队后再输入 A，先交付旧回调并要求零新增写入，再按数字 2，交付新回调后只增加第二候选。这里以新组合优先，旧请求被取消，尚未实现快速输入时保留所有待提交词的队列。

[PR #34](https://github.com/valuetodays/keyink/pull/34) 合并至 `9ab690c7ec515f8c040e3a330eff720f75b6e5b9`。[Main CI #97](https://github.com/valuetodays/keyink/actions/runs/52252649034) Windows 95/95、Ubuntu 93/93，合成各 6/6，六轮异步回放通过。快速打字时旧提交可能被取消，仍待处理。

## P03.05A 候选窗口基础

面板只复制当前可编辑焦点的编码和可见页，最多五项。页码由当前组合绑定的快照计算。前缀尚无候选时显示编码，四码无匹配时提示空码。待提交时隐藏，明确拒绝后恢复原页。使用六项合成词库回放 A、PageDown、空格、拒绝、PageUp、失焦，检验页内编号与补充平面字符。

原生窗口在创建线程使用系统 STATIC 位图，首项使用系统选中色，长文本仅显示省略，不修改提交内容。参考 [STM_SETIMAGE](https://learn.microsoft.com/en-us/windows/win32/controls/stm-setimage) 释放控件返回的副本，参考 [SetWindowPos](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowpos) 显示时不激活。窗口无标题文本。当前采用键盘选词，未提供读屏接口。

插入点与显示器工作区使用同一屏幕坐标系。优先下方，超出则翻至上方，左右限位，空间不足时隐藏。验证负坐标、零宽光标、无效工作区以及传入 96/144 DPI 时的尺寸。Windows 测试创建真实 Edit 和弹窗，检查可见性、标题、焦点与销毁。执行 cargo test -p keyink-windows 和 Windows 上的 cargo test -p keyink-tsf。

本步独立调用窗口。P03.05B 再接入 TSF 选区矩形、实际 DPI、失焦销毁与布局重试。模拟 DPI 参数不代替真实多屏验收，P04 设置仍未开始。

[CI #98](https://github.com/valuetodays/keyink/actions/runs/52253253417) 两平台在 rustfmt 检查停止，未执行单测。按输出修订声明和字体参数排版。查找显示器时使用一像素宽的锚点，以支持零宽插入点，原生回放也使用零宽矩形。

[PR #35](https://github.com/valuetodays/keyink/pull/35) 已合并至 `9a1806e1a36429d1bf21c5603b39704737c5b1dc`。[Main CI #100](https://github.com/valuetodays/keyink/actions/runs/52253618313) Windows 98/98、Ubuntu 95/95，合成各 6/6。

## P03.05B 按键与原生候选窗口联动

按键实际处理后由当前组合生成面板，待提交、取消、失焦和权限失效时销毁。预测不创建窗口。只在有面板时追加同步只读会话，在 cookie 有效期内用 [GetTextExt](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfcontextview-gettextext) 读取选区屏幕矩形，使用 [GetDpiForWindow](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getdpiforwindow) 获取宿主窗口的有效 DPI。布局失败、裁剪或空矩形时隐藏，同一键的 OnKeyUp 若送达则重试一次并透传。重试重新检查焦点代次、上下文、范围和窗口。无定时器，不缓存选区或 cookie。

Windows 合成回放通过正式 DLL 按键入口输入 A，模拟缺布局后松键恢复，移动插入点并翻至尾页，检查窗口位置和高度变化。再检查裁剪、取消、失焦、读取位置期间的焦点变化、同步拒绝恢复、异步排队和上屏隐藏。使用真实 Edit 与弹窗、模拟 TSF 文档及矩形。未覆盖用户桌面、真实混合 DPI、无按键时的布局通知和无障碍。尚未处理快速输入取消旧异步选词的问题。

[CI #101](https://github.com/valuetodays/keyink/actions/runs/52255288258) 双平台在 rustfmt 停止，按输出调整只读检查调用的换行，未计作回放通过。

[CI #102](https://github.com/valuetodays/keyink/actions/runs/52255414273) 双平台通过，Windows 六轮联动回放通过。追加持续裁剪时重复送达松键只查询一次、恢复可见后直接 Esc 关闭的断言。

[PR #36](https://github.com/valuetodays/keyink/pull/36) 合并至 `a2798522ff88460544ac2a6d5998cee635d29547`。[Main CI #104](https://github.com/valuetodays/keyink/actions/runs/52255886052) Windows 98/98、Ubuntu 95/95，各合成 6/6，六轮候选联动通过。

## P03.05C 同一上下文连续选词

[回归 CI #105](https://github.com/valuetodays/keyink/actions/runs/52257018982) 在旧实现运行新增用例。Windows 98 项通过后，A、空格、A、交付首次回调未保留首词。旧行为从预测新字母时撤销上一请求，改为实际输入首字母时切换组合，保留旧票据和驱动，共享不可变词库。覆盖 P03.04B3 的新字母取消策略。

同一 STA 和编辑上下文只申请一次延迟写入。按序处理选词，每个票据用同一会话的 cookie 重新核验焦点、文档及权限。失败立即停止，已写入部分不回滚、不重试。模拟 A2、A 空格、A3 三项排队，逐项检查顺序、失焦、权限中途改变和明确拒绝。上限 32 项，满载时透传新增字母，已排队选词仍保留，透传字符可能先到达应用。上下文失效时撤销组合，未实现持久队列。单次第五码顶字继续同步。用户应用内调度、光标移动及性能暂未实测。

[CI #106](https://github.com/valuetodays/keyink/actions/runs/52257233825) 六轮连续提交与异常回放通过。追加 32 笔选词后第 33 个起始字母预测及实际透传，检查已接纳的 32 笔均写入隐藏 Edit。

[PR #37](https://github.com/valuetodays/keyink/pull/37) 已合并至 `7be0862ed02aa9e359c90a9bcecb2ea397eed8c4`。[Main CI #108](https://github.com/valuetodays/keyink/actions/runs/52257716759) Windows 98/98、Ubuntu 95/95，各合成 6/6。六轮连续选词、权限复核、拒绝、失焦与容量检查通过。

## P03.05D 候选窗口复用

连续可见的候选页沿用同一 HWND。先完成新位图渲染，再用 [STM_SETIMAGE](https://learn.microsoft.com/en-us/windows/win32/controls/stm-setimage) 替换旧图，分别释放原始位图与控件可能创建的独立副本。继续用非激活方式调整尺寸和位置。失焦、不可见、布局失败和上屏仍销毁窗口，不跨组合缓存输入内容。

Windows 合成回放在正式 DLL 中打开五项首页，移动光标切到一项尾页，再往返 20 组。检查 41 次翻页保持首次 HWND、窗口高度匹配各页和编辑焦点不变。仍逐页绘制新位图，未测量耗时、资源峰值与肉眼闪烁。

[PR #38](https://github.com/valuetodays/keyink/pull/38) 合并至 `916738264f77c05aa1464f5d1f8ec4daf1797067`。[Main CI #110](https://github.com/valuetodays/keyink/actions/runs/52258217850) Windows 98/98、Ubuntu 95/95，各合成 6/6。六轮各 41 次翻页复用 HWND。

## P03.06A 同一文档中的编辑框隔离和处理器重新激活

[回归 CI #111](https://github.com/valuetodays/keyink/actions/runs/52259413757) 在旧实现完成 98 项 Windows 测试后，新增隐藏控件回放触发跨控件延迟写入断言。模拟同一 TSF 上下文切换实际 Edit，省略失焦通知。原检查只确认当前视图匹配当前焦点，无法识别已经换框。

使用 [GetFocus](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getfocus) 取得线程焦点，保存仅供比较的句柄值。按键入口发现变化就使旧代次失效并清理组合、候选和待写入请求。读写复核要求视图、当前焦点和记录的控件一致。不会通过保存的句柄发送消息。句柄复用及无事件的离开后返回仍需宿主通知配合。

在 scripts/test-probe.ps1 中用合成词库回放 A、2 排队后，分别切至密码、只读和另一普通 Edit，交付原回调，要求写入次数不变、新框为空。组合中切换再按空格也不得继承候选。另在同时存在旧票据和可见新组合时停用再激活处理器，检查旧回调无效、窗口销毁、下一次选词只写入一次。正式 DLL 和真实控件，TSF 文档由测试宿主模拟。未验证进程重启、系统注册恢复或桌面应用。

[PR #39](https://github.com/valuetodays/keyink/pull/39) 合并至 `496a37c3a0828bf64f32bca1b5bbfa6f15cfcb46`。[Main CI #113](https://github.com/valuetodays/keyink/actions/runs/52259898080) Windows 98/98、Ubuntu 95/95，各合成 6/6。六轮控件隔离和同进程重新激活检查通过。

## P03.06B 独立测试宿主退出与重新启动

在 Windows x64 的 scripts/test-probe.ps1 中保留原有同进程测试。debug 和 release 各启动两个独立 PowerShell STA 子进程，均直接加载相应正式 DLL。第一个在有延迟请求且新组合窗口可见时输出标记并退出，不调用显式停用与释放流程。确认退出码与标记后再启动第二个进程。新进程检查 DLL 初始空闲、候选窗不可见、空格透传、无待写请求，再完成合成输入、精确读回、停用、重新激活与卸载检查。每个子进程超时 60 秒，超时只清理该脚本创建的测试子进程。仅公开阶段标记。

此项验证独立进程生命周期，使用模拟 TSF 文档和真实 Windows 控件。未模拟系统崩溃、系统注册恢复或真实应用重启。实机验收仍暂缓。

[PR #40](https://github.com/valuetodays/keyink/pull/40) 合并至 `74dd859f0acc7506f3183261345227917a8e2bff`。[Main CI #115](https://github.com/valuetodays/keyink/actions/runs/52260424183) Windows 98/98、Ubuntu 95/95，各合成 6/6。Debug 和 Release 独立进程退出及重新加载通过。

## P03.06C 正式 DLL 在隔离 Windows CI 中注册与卸载

仅在 GitHub 托管的一次性 Windows x64 runner 中，由 scripts/verify-registration.ps1 编译独立测试程序。保留 P00 探针。正式 DLL 沿用 CLSID `3b9a748e-539a-48be-81aa-2d5ee707f520`，中文简体 0x0804 使用独立 profile `eb50cbdb-d9ec-4b6c-a4a7-b3078f5d5e00`，标签 KeyInk Wubi 86。两种构建分别在新进程执行，避免进程内 COM 缓存干扰。

先要求目标类和 TIP 项不存在，再依次建立机器范围 COM 类、InprocServer32、Apartment、[注册文本服务](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfinputprocessorprofiles-register)、键盘类别及[语言配置](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfinputprocessorprofiles-addlanguageprofile)。要求重复安装可读回，拒绝第二个事务覆盖。核对 CoCreateInstance、实际 DLL 文件、正式导出、类别和配置说明。测试线程激活后检查前台服务 CLSID，当前语言不匹配时沿用探针的临时语言配置，结束移除。不请求设置默认输入法。

每种构建在类键创建、子键创建、COM 值写完、TIP 注册、类别注册、语言配置添加和线程激活后分别注入异常，再正常运行两轮。每轮按逆序清理，重复卸载并检查目标 HKCR、HKLM、HKCU 项。测试只覆盖同一进程可展开的异常，未验证安装中断电、强制结束后的恢复、真实应用输入或用户桌面安装。激活时未绑定用户词库。

[首轮 CI #116](https://github.com/valuetodays/keyink/actions/runs/52261281443) 两种正式 DLL 各七次异常回滚、两次正常注册卸载，所有目标项清理检查通过。追加两项门禁。异常展开时配置或线程停用失败须使 CI 失败。每个构建完成后另起干净进程，先核对注册项不存在，再调用 CoCreateInstance，要求返回 REGDB_E_CLASSNOTREG 且接口为空，避免先前进程的类工厂缓存影响结果。

[PR #41](https://github.com/valuetodays/keyink/pull/41) 合并至 `8b4c44dcaa5f1a5440dced2ccd78a6073177831b`。[Main CI #118](https://github.com/valuetodays/keyink/actions/runs/52261805529) Windows 98/98、Ubuntu 95/95，各合成 6/6。正式 DLL 两种构建共 14 次异常回滚、4 次正常往返和 2 次独立进程反注册验证通过。

## P03.06D 隔离注册进程中断恢复

在 scripts/verify-registration.ps1 中，Debug、Release 各覆盖六个已记录的检查点。依次为建立类键、建立 InprocServer32、写入 DLL 和线程模型、注册 TIP、添加键盘类别、添加语言配置。每次用独立随机标识。在测试类键记录版本、标识、构建路径和阶段后调用 [ExitProcess](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-exitprocess)，不执行局部注册对象析构。

另起进程持错误标识恢复必须拒绝。正确标识进程从固定构建路径计算预期值，用 [RegGetValueW](https://learn.microsoft.com/en-us/windows/win32/api/winreg/nf-winreg-reggetvaluew) 读回比对，检查 COM 子键和值数量、路径、线程模型和对应阶段的 TSF 状态。全部通过才允许按已完成步骤逆序清理。再次运行恢复应无操作，最后独立进程确认目标键不存在且类无法创建。恢复不加载残留 DLL，不主动删除用户 TIP 树。

仅验证一次性 Windows x64 CI、同一账户和无并发写入的场景。标识由监督脚本保管。未覆盖监督脚本也退出、写入与记账间隙、清理过程中再次中断、断电或恶意篡改。标识不是授权凭据。不得直接作为用户安装器。

[CI #119](https://github.com/valuetodays/keyink/actions/runs/52262673471) 在 Debug 第一个中断点读取标记时失败，未进入错误标识拒绝分支。移除对两次读取长度完全相同的依赖，改为 64 KiB 上限的一次读取，按实际字节数校验长度及终止符，保持完整内容比较。

[CI #120](https://github.com/valuetodays/keyink/actions/runs/52262907345) 两种构建共 12 轮中断恢复通过。追加正确标识搭配错误构建路径的拒绝验证。首次恢复必须看见完整阶段记录，重复恢复必须从无残留状态开始，防止先前误删被幂等逻辑掩盖。

[PR #42](https://github.com/valuetodays/keyink/pull/42) 合并至 `438a07a68e469d50dc9711b771ee0cd4df02e2ad`。[Main CI #122](https://github.com/valuetodays/keyink/actions/runs/52263440713) Windows 98/98、Ubuntu 95/95，各合成 6/6，12 轮中断恢复与 24 次不匹配拒绝通过。

## P03.07A 正式 DLL 自动加载

快照文件前 32 字节为其余字节的 SHA-256 原始摘要，正文沿用 keyink-v1 有序 UTF-8，末尾换行，正文上限 8 MiB。摘要用于检测损坏，不证明来源。仅在受信任的本地固定磁盘 DLL 目录部署，文件本身不接受重解析点。管理端 replay 示例的第二个参数指定输出目录，独立生成 keyink-base.snapshot 和包含合成扩展的 keyink.snapshot，不改原表。扩展版为已编译的完整视图，DLL 不在按键路径上合并词库。

显式绑定优先。未绑定时首次成功激活使用 [Windows 线程池](https://learn.microsoft.com/en-us/windows/win32/api/threadpoolapiset/nf-threadpoolapiset-trysubmitthreadpoolcallback) 后台读入，先尝试 keyink.snapshot，失败后尝试 keyink-base.snapshot。后台只发布不可变索引，不访问 STA 处理器。独立持有 DLL 引用，通过 [FreeLibraryWhenCallbackReturns](https://learn.microsoft.com/en-us/windows/win32/api/threadpoolapiset/nf-threadpoolapiset-freelibrarywhencallbackreturns) 在回调结束后释放。KeyInkSnapshotStatus 由同 STA 持有主接口的诊断宿主调用，1 就绪、0 尚未完成、-1 不可用。按键预判接入就绪快照，未就绪或校验失败时透传。每个处理器只尝试一次，替换文件后须新建处理器。

scripts/test-probe.ps1 在临时目录使用 Debug 和 Release 原生 DLL，省略手工绑定，回放 qvlf 的基础、扩展与摘要损坏回退。文件缺失、损坏且基础表重复编码时检查透传。scripts/test-full-dictionary.ps1 提供固定原表专项入口。真实桌面、跨进程热更新、安装器及首键延迟仍待验证。

[CI #123](https://github.com/valuetodays/keyink/actions/runs/52264596707) 两平台在 replay 摘要写入的格式检查处停止，已按 rustfmt 输出调整，未计作功能通过。

[CI #124](https://github.com/valuetodays/keyink/actions/runs/52264746683) Rust 测试通过，Windows 回放宿主局部变量重名导致 CS0136，重命名后重跑，并补充超限文件场景。

[专项 CI #125](https://github.com/valuetodays/keyink/actions/runs/52264992740) 完整扩展快照自动上屏通过。[专项 CI #126](https://github.com/valuetodays/keyink/actions/runs/52265370929) 提交 fd08b8185971f56f6dbd345105079c3841502fde，Debug 和 Release 均跳过 KeyInkBindSnapshot，等待就绪后通过正式 DLL 按键入口输入 qvlf，扩展版得到键墨，截断或移除扩展快照后分别重建处理器，两次均得到急转。合成回放另测摘要损坏、缺失、重复编码及超限。沿用原手工绑定回归的 99,054 编码，六轮共 444 次提交读回一致。原表摘要不变，专项下载步骤已移除。测试宿主等待就绪，不代表用户首键零延迟。

[PR #43](https://github.com/valuetodays/keyink/pull/43) 合并至 `b5498fe0654b12918615a37746b599e5d7bba140`。[Main CI #128](https://github.com/valuetodays/keyink/actions/runs/52265937587) Windows 98/98、Ubuntu 95/95，各合成 6/6，自动发现与回退通过。

## P03.07B 本地试用目录

从仓库根目录使用 PowerShell 7，要求 Windows x64、Rust MSVC 和已缓存的锁定依赖。原表由使用者按 [DICT](04-dict-research.md) 自行准备。工具不会联网取表或注册系统服务。仅用于本地测试，勿将原表或派生词库打进公开发行包。

```powershell
pwsh -NoProfile -File scripts/prepare-trial.ps1 -Source D:\dict\wubi86.dict.yaml -Destination D:\trial\v1
```

父目录需已存在且受信任，目标必须是本地固定盘上的新目录。构建后在同一父目录下使用随机暂存目录，快照读回、DLL 摘要核对通过后整体更名。默认只生成 keyink_tsf.dll 和 keyink-base.snapshot。需要扩展时可在 PowerShell 7 直接调用脚本，按优先级从高到低给出 [P02 源包目录](07-p02-dictionaries.md)。

```powershell
& ./scripts/prepare-trial.ps1 -Source D:\dict\wubi86.dict.yaml -Destination D:\trial\v2 -Packages @('D:\dict\tech','D:\dict\personal')
```

最多 32 个源包，额外生成 keyink.snapshot。管理端独立命令为 `keyink-pack SOURCE NEW_DIRECTORY [PACKAGE_DIRECTORY ...]`。仅接受固定 SHA-256 的原表，整批编译失败时退出非零，不修改原表和旧目录。CLI 只写快照，避免让运行中的 DLL 读取正在写入的目录。脚本不切换已注册的版本，异常断电可能留下暂存目录。首次加载异步完成，试用目录不等同于可安装版本。

[专项 CI #129](https://github.com/valuetodays/keyink/actions/runs/52266655738) 提交 `156987ed116ba369d3d156f65eb991623b3e5fb5`，Windows 2022 x64 在含空格的独立目录生成两套 Release 文件。无包时 qvlf 读回急转，显式选择一个合成包后读回键墨。两份基础快照 SHA-256 相同，覆盖已有目录返回失败，原目录重新读回急转，原表摘要未变。脚本首次运行 11,326 ms，第二次 395 ms，包含不同的构建缓存状态，不作为词库编译或首键耗时比较。移除临时原表下载步骤。常规 CI 使用合成数据覆盖纯基础、优先级、重复包和原表摘要拒绝、写入及旧目录保护。

[PR #44](https://github.com/valuetodays/keyink/pull/44) 合并至 `e058d3ac546df89acb1aaa3e64d939270c128df8`。[Main CI #131](https://github.com/valuetodays/keyink/actions/runs/52267259194) Windows 102/102、Ubuntu 99/99，各合成 6/6。

## P03.07C 安装前只读预检

在 Windows x64 PowerShell 7 运行，无需管理员写入权限。

```powershell
pwsh -NoProfile -File scripts/check-trial.ps1 -Directory D:\trial\v1
```

只检查当前机器与用户的 64 位 COM 和 TIP 冲突，可改用 `-RegistrationOnly`。使用 [OpenSubKey](https://learn.microsoft.com/en-us/dotnet/api/microsoft.win32.registrykey.opensubkey) 只读访问。出现 REGISTRATION_EXISTS 时保留已有配置，REGISTRY_UNREADABLE 表示无法确认。不会自动清理。

目录模式额外要求固定本地盘、非重解析点目录与文件。通过 PEReader 读取 DLL 头，要求 x64 PE32+ DLL。可用 -ExpectedDllSha256 与独立可信摘要比对。基础快照必需，扩展快照可选，存在时必须通过大小、SHA-256、UTF-8、文件头和末尾换行检查。失败只返回类别，含 DIRECTORY_INVALID、DLL_INVALID、BASE_INVALID、ACTIVE_INVALID。此检查不加载 DLL，不解析所有编码语义，也不验证数字签名或替代真实宿主输入回放。目标目录和父目录应可信且静止。

[PR #45](https://github.com/valuetodays/keyink/pull/45) 合并至 `64c177c924ab7a608b98b0ef5d3ae1bfdf004511`。[Main CI #133](https://github.com/valuetodays/keyink/actions/runs/52268073192) Windows 102/102、Ubuntu 99/99，12 轮注册冲突检测与恢复复查通过。

## P03.07D 注册服务的首次加载

在一次性 GitHub 托管 Windows x64 runner 中，scripts/measure-trial.ps1 将基础快照独占复制到 Release DLL 目录。拒绝覆盖和额外活动快照。每个样本启动新进程，注册产品，先创建 COM 对象保持模块存活，再通过 ActiveProfile.start 让 Windows 激活服务。检查前台服务 CLSID 和模块只读计数 KeyInkReadyCount 从零变为正数。仅在后台自动加载成功并发布结果后递增，不能用于判断指定实例当前是否仍就绪。不手动绑定词库。就绪后停用并反注册，再用另一进程验证类不存在。常规 CI 仅做一轮合成样本，固定原表专项使用 test-full-dictionary.ps1 的 -MeasureRegistered 开关。

计时从 ActiveProfile.start 调用前到其返回，以及从同一起点到首次观察就绪。轮询间隔请求 1 ms，调度延迟包含在观测值中。配置准备及必要的临时语言匹配计入。注册、初始 COM 创建、首次按键和显示不计入。用 [PROCESS_MEMORY_COUNTERS_EX](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex) 分别记录激活前与观察就绪时进程私有提交量及工作集的差值，单位 KiB，包含线程池等开销，不代表峰值或稳定驻留量。无显示测点，不涉及缩放。每个新进程不预热，操作系统缓存不清空。按最近秩统计，失败直接中止，无性能门槛。


[PR CI #134](https://github.com/valuetodays/keyink/actions/runs/52269345826) 合成样本中，宿主自行调用处理器 Activate 返回 0x80070057。改为沿用注册回归的系统激活流程。

### 完整基础快照实测

[PR CI #135](https://github.com/valuetodays/keyink/actions/runs/52269768922) 提交 `ec4d1c1fb82b3260dcf55642e75cbbde8705daa4`，Windows Server 2022 x64，AMD EPYC 7763，4 逻辑处理器，16379 MiB RAM。固定 rime/rime-wubi 版本 `3c3ae84262477f41dadb20aff6bc2b39fa3b38de`，原表前后校验通过，生成 1,324,573 字节基础快照。Release 独立进程 20/20 轮通过，逐轮复查注销。专项脚本用时 3959 ms。

| 指标 | P50 | P95 | P99（本次等于最大值） |
| --- | ---: | ---: | ---: |
| 配置激活返回（ms） | 0.937 | 1.189 | 1.239 |
| 首次观察到自动加载成功（ms） | 76.707 | 103.636 | 105.074 |
| 私有提交量增量（KiB） | 25580 | 25588 | 25588 |
| 工作集增量（KiB） | 25000 | 25000 | 25008 |

两个耗时共用起点，不能相加。配置已返回时词库可能仍在加载。后续应单独验证这段时间内的首键行为。20 轮不足以估计稳定的尾延迟。常规工作流已恢复合成样本，不下载或分发原表。

[PR #46](https://github.com/valuetodays/keyink/pull/46) 合并至 `1d2548ce6e1f1579a02c932924e81975c8b7a6e3`。[Main CI #137](https://github.com/valuetodays/keyink/actions/runs/52270491616) Windows 102/102、Ubuntu 99/99，常规合成注册加载及清理通过。

## P03.07E 加载期间的首键

运行 bash scripts/verify.sh（Windows x64 MSVC）。在独立构建目录为 Debug 和 Release 各生成一个仅测试用的 DLL，keyink_test_gate 在后台发布前等待测试宿主放行，超时按失败处理。正式 DLL 必须没有放行导出。测试使用真实 Edit、模拟 TSF 上下文和合成词库，按 [ITfKeyEventSink](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nn-msctf-itfkeyeventsink) 入口回放。每次预判返回透传后仍额外调用按下入口，验证防御行为。

| 步骤 | 预期 |
| --- | --- |
| 加载中按 QVLF | 预判、按下和抬起透传，模拟宿主逐字写入 qvlf，输入法无提交、无候选 |
| 再预判 Q，词库就绪后才调用按下 | 本键仍透传，控件为 qvlfq |
| 继续 VLF 和空格 | 只提交合成的三键词“尾”，不能追溯消费上一键 |
| 再输入完整 QVLF 和空格 | 提交“键墨”，控件最终为 qvlfq尾键墨，输入法总共写两次 |

按键在词库就绪前可能由应用直接输出英文，同一串编码跨越就绪时点可能拆开。此项检查已有透传策略，不引入阻塞、缓存或补发。真实应用如何处理透传键、实体键盘时序及首屏延迟仍待实机验证。


[PR #47](https://github.com/valuetodays/keyink/pull/47) 合并至 `4acf621befb0db02e7416736dd8560b948a8545d`。[Main CI #140](https://github.com/valuetodays/keyink/actions/runs/52272978159) Windows 102/102、Ubuntu 99/99，Debug 和 Release 的加载中、就绪边界、后缀及完整编码回放通过。

## P03.07F 预编译索引实验

假设启动时为每个候选创建 String 并建立 BTreeMap 的成本较高。仅在 keyink-dict 示例比较当前快照解码算法与排序索引。增加一个保持 v1 格式、加载时建立偏移表并按需创建候选的对照。三组均读文件、验证 SHA-256、编码和候选合法性，索引按需生成候选并用 [OnceLock](https://doc.rust-lang.org/std/sync/struct.OnceLock.html) 保留顺序。查不到编码返回空。未接入正式 DLL，保留 v1、外置原表和独立扩展包。

- 合成回放覆盖简码、四码、重码顺序、非 BMP、未命中、非法编码、截断、摘要错误、越界、重复及非法文本。固定原表逐编码比对候选数量、内容及顺序，差异直接失败。
- 实验格式 KI01 使用 32 字节正文摘要、4 字节标记、行数、每行四字节右补零编码和候选区相对结束偏移（数值小端），候选区按行连续存放以 Tab 分隔的 UTF-8。严格递增的编码和偏移必须覆盖整个候选区。仅限临时测试文件。
- 复现方法为 Windows x64 仓库根目录运行 pwsh -File scripts/measure-index.ps1 本地固定原表路径。每组 20 个全新 Release 进程，按六种排列轮换先后，无进程内预热，未清理系统缓存。加载包含文件读取和校验，随后首次逐前缀查询 Q、QV、QVL、QVLF。宿主在加载前与加载完成后暂停子进程采集进程私有提交量和工作集。最近秩 P99 等于本轮最大值。未测长时间缓存增长、峰值、TSF 激活或显示，无缩放测点或性能门槛。

### 数据与结论

[CI #141](https://github.com/valuetodays/keyink/actions/runs/52274672549) 测试数组未通过 rustfmt，修正后[双组实验 #142](https://github.com/valuetodays/keyink/actions/runs/52274789103) 通过。以下只使用[三组实验 #143](https://github.com/valuetodays/keyink/actions/runs/52275183317) 的数据，提交 `c46f64760b2cc3bc55c1b74042ab5350b97387f0`。Windows 2022 x64，AMD EPYC 7763，4 逻辑处理器，16379 MiB RAM。2026-12-28 10:25:12 至 10:25:31 UTC，脚本 19317 ms。固定 rime/rime-wubi 3c3ae84262477f41dadb20aff6bc2b39fa3b38de，原表前后校验通过，三组 99,054 个编码、136,239 个候选及顺序一致。仅临时生成派生文件。

| 方案 | 指标 | P50 | P95 | P99 / 最大 |
| --- | --- | ---: | ---: | ---: |
| v1 原算法 | 加载 μs | 60557 | 76191 | 83810 |
| v1 原算法 | 首次四次查询合计 ns | 3900 | 4900 | 5800 |
| v1 原算法 | 私有提交增量 KiB | 25436 | 25440 | 25464 |
| v1 原算法 | 工作集增量 KiB | 24644 | 24644 | 24644 |
| v1 按需 | 加载 μs | 12849 | 18740 | 22524 |
| v1 按需 | 首次四次查询合计 ns | 5700 | 6500 | 8000 |
| v1 按需 | 私有提交增量 KiB | 5568 | 5568 | 5572 |
| v1 按需 | 工作集增量 KiB | 5624 | 5624 | 5624 |
| KI01 按需 | 加载 μs | 9341 | 9898 | 13509 |
| KI01 按需 | 首次四次查询合计 ns | 4300 | 5400 | 6000 |
| KI01 按需 | 私有提交增量 KiB | 4600 | 4604 | 4604 |
| KI01 按需 | 工作集增量 KiB | 4660 | 4660 | 4660 |

v1 按需组的加载中位数降低 78.8%，私有提交增量中位数降低 78.1%，首次四次查询合计中位数增加 1.8 μs。此组还改了索引布局和去重算法，不能将收益全部归因于延迟分配。KI01 比 v1 按需再节省 3.508 ms，但文件从 1,324,573 增至 1,529,388 字节，还需维护新格式。优先验证 v1 按需方案在正式 DLL 的表现。这里的时间不能直接同 P03.07D 比较。

[PR #48](https://github.com/valuetodays/keyink/pull/48) 合并至 `d852d7ede0243ff61ced81b62c05bc355847ed11`。[Main CI #145](https://github.com/valuetodays/keyink/actions/runs/52275897659) Windows 105/105、Ubuntu 102/102，常规工作流不下载码表。

## P03.07G 正式 DLL 沿用 v1 并按需创建候选

- 预期无序编码、CRLF、无末尾换行的显式绑定仍能读回原顺序，绑定返回后不借用调用方内存。文件加载继续要求末尾换行及摘要校验。非法行、重复编码和同码重复候选在发布前整表拒绝。无匹配不填充缓存，已有命中复用同一组字符串。
- 对正文一次性校验，用四字节补零键排序，保留候选在自有 UTF-8 正文中的起止位置。只对临时引用排序查重，查询按原文顺序生成候选。单行超过 32 个候选或 1024 字节时加载阶段提前创建，其余首次命中时通过 OnceLock 初始化。这两个内部界限限制按键时的分配量，不限制用户可配置的词条数。后续查询无文件访问。每个处理器独立持有缓存至快照释放，长期占用随命中范围增长。
- 运行 bash scripts/verify.sh，复查 P03.07E 和注册清理。固定原表专项沿用 P03.07D，验证基础与扩展回放并测注册后的加载，未改透传策略。回退此 PR 即可恢复原解码，无文件迁移。

### 正式 DLL 全表回放与同机比较

[专项 CI #146](https://github.com/valuetodays/keyink/actions/runs/52276244928) 提交 `9517bbe5389308ed3f4c83aa84e4baa4c8f3e5c5`，Debug、Release 均通过完整基础、扩展、截断及移除回退和首键回放，原表摘要未变。独立注册 20/20 轮通过，就绪 P50 27.622 ms、P95 42.331 ms、最大 43.095 ms。与历史 #135 的 CPU 不同，另做以下对照。

[专项 CI #147](https://github.com/valuetodays/keyink/actions/runs/52276730384) 提交 `b5046867cc3fa3e43590f338011246ae9dba3378`，旧版为 `d852d7ede0243ff61ced81b62c05bc355847ed11`。同一 Windows 2022 x64 运行器，Xeon Platinum 8573C、4 逻辑处理器、16379 MiB RAM，同一测试宿主和固定原表生成的 1,324,573 字节 v1 基础快照。保留同一路径，依次替换为旧、新、新、旧 Release DLL，每组 10 个全新进程，耗时分别 2671、1989、2004、2654 ms。逐次激活、检查自动发布和注销，40/40 通过。按版本合并原始样本各 20 条后计算最近秩，不平均各组分位数。

| 指标 | 旧 P50 | 新 P50 | 旧 P95 | 新 P95 | 旧 P99 / 最大 | 新 P99 / 最大 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 配置激活 μs | 988 | 967 | 1116 | 1102 | 1237 | 1131 |
| 观察就绪 μs | 71635 | 26299 | 88511 | 38879 | 119009 | 39104 |
| 私有提交增量 KiB | 25580 | 6024 | 25596 | 6040 | 25596 | 6040 |
| 工作集增量 KiB | 25000 | 6328 | 25008 | 6340 | 25008 | 6340 |

观察就绪耗时中位数降低 63.3%，就绪时私有提交增量中位数降低 76.5%。采样边界和限制见 P03.07D，含配置准备、轮询及线程池开销。未证明冷磁盘、真实桌面首字或长期驻留表现。加载期间仍可能拆码。下一项验证持续输入不同编码后的缓存增长与释放。

[PR #49](https://github.com/valuetodays/keyink/pull/49) 合并至 `a67f6277a3b45c88d39f741853b2d12d179de619`。[Main CI #149](https://github.com/valuetodays/keyink/actions/runs/52277445741) Windows 108/108、Ubuntu 102/102，首键和注册清理通过。

## P03.07H 连续输入与缓存释放

目标是区分首次命中、重复查询、处理器持有期和最后一次 Release 之后的内存表现。保持 v1、候选顺序和缓存策略不变。常规 Windows 测试使用合成表。专项在仓库根目录运行 pwsh -STA -File scripts/test-full-dictionary.ps1 本地固定原表路径 -MeasureCache，沿用 P03.07D 固定版本及原表校验。

| 输入与阶段 | 必须满足 |
| --- | --- |
| 同一进程三轮显式绑定全新处理器 | 初始已准备行数一致，前轮按需缓存不遗留 |
| 重复 QVLF 并选第一项 | 首次之后再提交 100000 次，已缓存行数不增长 |
| 按快照顺序输入所有编码，每键查当前页，再选第一项 | 每次提交逐字核对，覆盖 1000、10000 和全部编码，全部行均已缓存 |
| 重复全表 | 不增加缓存行，每次提交仍与快照首项一致 |
| 释放外部会话和最后一个处理器引用 | 处理器释放前弱引用有效，释放后不可升级 |
| 正式 Release DLL 回放 | 连续重复和不同编码交错，宿主写入次数、完整 Edit 文本与预期一致 |

内存实验使用单独的 Release Rust 测试进程，直接使用正式处理器对象、显式绑定、Data 和核心 Session，提交由测试闭包确认，未经过 TSF 键盘分发。逐阶段用 [GetProcessMemoryInfo](https://learn.microsoft.com/en-us/windows/win32/api/psapi/nf-psapi-getprocessmemoryinfo) 采集进程私有提交量与工作集，单位 KiB。基准点已持有源快照，进程内存还包含测试运行时与分配器保留空间。另一项正式 DLL 回放使用模拟 TSF 管理器和真实隐藏 Edit，独立于内存实验。均不采集用户内容，不测显示延迟。可回退本次测试和文档。

### 固定全表实测

[CI #150](https://github.com/valuetodays/keyink/actions/runs/52278590781) 提交 `e5cb7307333f62cd7d2b8d0c887accec22815187`。Windows Server 2022 x64，AMD EPYC 9V45，4 逻辑处理器，16379 MiB RAM。2026-12-28 10:46:26 至 10:46:55 UTC，完整专项脚本耗时 28892 ms，含构建和独立 DLL 回放。未预热，不清空系统缓存。原表前后摘要通过，基础快照 1,324,573 字节。下表为全部 27 个阶段观测点，各轮数值为私有提交量 / 工作集（KiB），均为进程总量。每阶段各三次观察，不估算尾延迟或峰值。

| 阶段 | 缓存行数 | 第一轮 | 第二轮 | 第三轮 |
| --- | ---: | ---: | ---: | ---: |
| 绑定前 | 0 | 2412 / 6800 | 2848 / 7240 | 3340 / 7216 |
| 绑定完成 | 4 | 8372 / 12792 | 8804 / 13180 | 9356 / 13188 |
| 首次选词后 | 8 | 8372 / 12800 | 8804 / 13180 | 9356 / 13188 |
| 再重复 100000 次 | 8 | 8372 / 12800 | 8804 / 13180 | 9356 / 13188 |
| 首遍 1000 个编码 | 1008 | 8524 / 12952 | 8988 / 13304 | 9548 / 13308 |
| 首遍 10000 个编码 | 10008 | 9852 / 14268 | 10204 / 14392 | 10984 / 14508 |
| 首遍全表 | 99054 | 22552 / 26432 | 22656 / 26508 | 22652 / 26500 |
| 第二遍全表 | 99054 | 22552 / 26432 | 22656 / 26508 | 22652 / 26500 |
| 最终释放后 | 0 | 2848 / 7240 | 3340 / 7216 | 3060 / 7324 |

- 每轮 1 + 100000 + 99054 × 2 次首选提交，三轮合计 894327 次，均经核心会话确认并核对提交内容、次数及状态清空。绑定时 4 行提前准备，首次四键输入后为 8 行，包含逐级前缀。重复同一编码及第二遍全表的起止点均未增加缓存行数、私有提交量或工作集。
- 三次最终 Release 均返回零，最后一个处理器引用释放前后分别检查 [Weak::upgrade](https://doc.rust-lang.org/std/sync/struct.Weak.html#method.upgrade) 成功与失败。绑定前和释放后表中 0 表示无本轮快照。最后一次释放后比首轮绑定前多 648 KiB 私有提交和 524 KiB 工作集。没有追踪这些残余分配的来源，不能据此断言进程内存完全回收或排除长期泄漏。
- 另用 Release DLL 的按键入口在原有 74 次选择后交替提交 256 对重复及不同编码，586 次写入及最终全文一致。该回放与上面的核心提交数分别统计。
- 当前不增加淘汰策略。后续应独立验证多处理器同时持有相同快照时的进程开销。未测自动加载线程尚未完成时销毁、持续数小时的真实应用输入和多进程并发。

[PR #50](https://github.com/valuetodays/keyink/pull/50) 合并至 `e003307bb9825294de758256e276685a8ccd94af`。[Main CI #152](https://github.com/valuetodays/keyink/actions/runs/52279287865) Windows 109/109、Ubuntu 102/102，合成生命周期和注册清理通过。

## P03.07I 同进程多实例和独立宿主

目标是测出每个进程的第一次自动加载和继续增加三个处理器的成本。预期各处理器都能独立完成激活和首次输入，部分释放不影响存活的处理器，最终全部释放后 DLL 允许卸载。脚本只启动和清理自己的测试进程。正式 Release DLL 使用模拟 TSF 管理器、真实隐藏 Edit，不注册系统服务。

- Windows x64 下 bash scripts/verify.sh 使用合成表。完整专项在仓库根目录执行 pwsh -STA -File scripts/test-full-dictionary.ps1 本地固定原表路径 -MeasureHosts，使用 P03.07D 的固定原表生成基础快照，不启用额外词库。
- 4 个独立 PowerShell STA 进程加载相同路径的 DLL，各自预建 4 个处理器。父进程在全部到达同一个检查点后采样，再统一放行。按顺序记录激活前、首个实例自动就绪、另外三个实例同时发起且全部就绪时的 [PrivateMemorySize64](https://learn.microsoft.com/en-us/dotnet/api/system.diagnostics.process.privatememorysize64) 和工作集。每个阶段先 Refresh，单位 KiB，按进程减去前一阶段。进程间工作集可能重复计算共享页，不用工作集之和估算物理内存。
- 测量后逐实例输入 QVLF 和空格，检查每次提交及全文。逆序释放三个实例，首实例再输入一次。最终检查全部反订阅、引用归零和可卸载。超时、异常退出、缺少任何检查点或读回不一致均失败。每轮重建宿主，系统缓存不清空，进程开销含运行时、线程池及分配器。未测真实桌面、峰值或显示耗时。

[基线 CI #153](https://github.com/valuetodays/keyink/actions/runs/52281825810) 旧版三个批次共 12 个进程，首个处理器私有提交增量中位数 6024 KiB，再增加三个处理器为 17964 KiB。决定只优化同进程自动加载。

同一 DLL 只保留最近一次成功解析的弱引用。各加载任务仍然独立读取文件、校验摘要，按完整正文逐字节判断可否复用。后台工作线程在锁内比较和解析，锁不跨文件 I/O、COM 或窗口调用。最后释放时尝试非阻塞清除弱引用，过期槽位在下次加载时清理。旧实例持有原视图，坏表不顶替有效视图。不同进程、显式绑定、输入缓冲、选词和提交票据不共享。缓存的候选行可由同一进程内相同快照的任一实例首次触发，存续到最后一个持有者释放。没有跨进程服务或持久化输入记录。回退此 PR 可恢复独立解析，无文件迁移。

### 同机自动加载对照

[CI #154](https://github.com/valuetodays/keyink/actions/runs/52282281669) 提交 `ce24718cf7aa43560e2b169ec397c7d86536a20c`，旧 DLL 源码 `e003307bb9825294de758256e276685a8ccd94af`。Windows 2022 x64，Xeon Platinum 8573C，4 逻辑处理器、16379 MiB RAM。固定 Rime 原表 3c3ae84262477f41dadb20aff6bc2b39fa3b38de 前后校验通过，使用相同 v1 基础表。2026-12-28 UTC 11:10:40 至 11:10:49 旧版 8728 ms，11:11:07 至 11:11:16 新版 8538 ms，包含子进程启动和回放。各 3 轮 × 4 个进程，每进程 4 个实例，全部通过读回、部分释放后继续输入及最终可卸载检查。

每进程阶段增量，单位 KiB。按每组 12 个进程的原始差值取最近秩，P95、P99 均等于最大值。首次和追加分别计算分位数，不能直接相加。

| 指标 | 旧版最小 / P50 / 最大 | 新版最小 / P50 / 最大 |
| --- | ---: | ---: |
| 首个实例私有提交 | 5956 / 6020 / 6056 | 5952 / 6020 / 6028 |
| 再增加三个实例私有提交 | 17888 / 17952 / 18024 | 28 / 96 / 104 |
| 四实例合计私有提交 | 23848 / 23976 / 24048 | 5984 / 6116 / 6128 |
| 首个实例工作集 | 6124 / 6136 / 6200 | 6112 / 6132 / 6196 |
| 再增加三个实例工作集 | 17844 / 17904 / 17972 | 16 / 76 / 92 |

三轮各 4 个进程共 16 个实例的私有提交增量合计分别从 95988、95660、95584 KiB 降到 24084、24220、24488 KiB。单进程四实例增量中位数下降 74.5%。首实例成本仍在。测试使用模拟多实例，未统计真实应用创建处理器的数量。暂不引入进程间共享。未验证长期并发首次查询或高频文件更新。

常规合成测试在原有实例存活时依次启用同长度新表、破坏活动表摘要、移除基础表。预期四个实例分别使用原基础、有效新表、回退基础和不可用透传，最后仅保留首实例再回放。并用 8 线程屏障校验同一视图、最后引用释放、等长替换和坏表隔离。

[PR #51](https://github.com/valuetodays/keyink/pull/51) 合并至 `8b671c6022bac0bca44248660f3bf617c47d0c7e`。[Main CI #156](https://github.com/valuetodays/keyink/actions/runs/52283154038) Windows 112/112、Ubuntu 102/102，多宿主和注册清理通过。

## P03.07J 后台加载期间停用、释放与异常退出

Windows x64 MSVC、PowerShell 7，运行 bash scripts/verify.sh。Debug、Release 各使用独立构建的 keyink_test_gate DLL 和合成快照。只在后台回调已安排 [FreeLibraryWhenCallbackReturns](https://learn.microsoft.com/en-us/windows/win32/api/threadpoolapiset/nf-threadpoolapiset-freelibrarywhencallbackreturns) 并进入等待、处理器状态仍为未完成时开始测试。每个场景使用全新的 STA 子进程、模拟 TSF 管理器和真实隐藏 Edit。正式 DLL 必须没有测试入口。

| 场景 | 验收条件 |
| --- | --- |
| 加载中停用，完成后激活 | 停用期间不恢复旧订阅，换管理器后一次选词只写一次 |
| 快速切换 | 交替两个管理器停用和激活 100 次，订阅平衡，只有一次后台加载和一次发布 |
| 停用后显式绑定 | 显式词库优先，旧后台结果完成后不覆盖 |
| 先释放处理器及宿主 DLL 引用 | COM 对象归零，后台引用仍保活模块。用 [GetModuleHandleExW](https://learn.microsoft.com/en-us/windows/win32/api/libloaderapi/nf-libloaderapi-getmodulehandleexw) 重新取得计数引用才调用放行入口，释放后等模块实际消失，同一进程重新加载并验证输入 |
| 加载中宿主被终止 | 父进程只在收到等待检查点后强制终止自己创建的子进程，验证非零退出。随后新进程从同一路径重新加载和选词 |

回放使用 QVLF 加空格。合成自动表首选“键墨”，显式表首选“急转”。强制退出不要求进程内清理回调执行，恢复验证单独记录。未模拟任意磁盘读中断或应用崩溃转储，不涉及实机安装。可整体回退测试和文档。

[PR #52](https://github.com/valuetodays/keyink/pull/52) 合并至 `5fa9a73d24315878888a6a091c4a087e6ec79c71`。[Main CI #158](https://github.com/valuetodays/keyink/actions/runs/52285185405) Windows 112/112、Ubuntu 102/102，加载期间六种情形 Debug 与 Release 均通过。

## P03.08 日常输入兼容性

先做 A 单按 Shift 和快捷键、B 布局标点。接着用正式 DLL 复查 C 四码重码、空码和连续输入，D 候选定位与多屏边界。合成回放在 Windows x64 运行 bash scripts/verify.sh，实机对照独立验收。沿用 P01.07、DEC-08 和 DEC-09 试用策略，不冻结发行偏好。

### P03.08A–B

| 操作 | 预期 |
| --- | --- |
| 有组合时单按 Shift | 按下透传，抬起预判只判断归属，实际抬起才撤销组合并切换。抬起仍交给应用，重复抬起无效 |
| 英文模式按字母、标点和快捷键 | 透传，另一侧 Shift 单击后可正常编码 |
| Shift 加字母、双 Shift、Ctrl、Alt、Win、Caps Lock、失焦中断 | 不误切换，不写内容，快捷键透传 |
| 中文模式按八种标点 | 按线程键盘布局识别逗号、句号、问号、叹号、分号、冒号、左右圆括号。已有候选时将当前页第一项和标点一次提交 |
| 未支持的标点或无候选时按标点 | 宿主取得按键，撤销过期组合，不合成候选，不重放 |

依据 [OnTestKeyDown](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfkeyeventsink-ontestkeydown) 和 [OnTestKeyUp](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfkeyeventsink-ontestkeyup) 记录修饰键序列，语言变化只在匹配的实际释放入口执行。[ToUnicodeEx](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-tounicodeex) 使用标志 4，限主键盘数字及 OEM 标点键。测试通过 [SetKeyboardState](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setkeyboardstate) 设置当前测试线程的合成状态，结束时还原。无需全局钩子。未确定独立半角标点切换键、小数点特例和按应用记忆偏好，不增加新快捷键。

[CI #159](https://github.com/valuetodays/keyink/actions/runs/52286916443) Windows 首次回放在透传键的按下断言失败。预判拒绝无候选标点会清除旧组合，若宿主仍发来按下回调，不能重新按空闲标点接管。对标点只接受同一上下文已预判接管且布局结果一致的按下事件。异步候选后紧跟标点沿用有界顺序队列，避免覆盖尚未完成的写入。

[PR #53](https://github.com/valuetodays/keyink/pull/53) 合并至 `d1409345743807102acf5de928e5461a7fe06ff9`。[Main CI #161](https://github.com/valuetodays/keyink/actions/runs/52287565989) Windows 112/112、Ubuntu 102/102。Debug 和 Release 正式 DLL 各三轮回放通过，含第二页标点和异步选词后连续两个标点。实机尚未验证 Shift 抬起在不同应用中的交付、其他键盘布局及鼠标组合。

### P03.08C 四码与连续输入

在 A–B 回放后沿用同一处理器与 Edit，合成表 AAAA 共六项，第二页首项为“庚”，C 为“丙”，A 首项为“𡎚墨”，BBBB 无候选。

| 顺序 | 预期 |
| --- | --- |
| AAAA、PageDown、C、空格 | 第五码触发当前页首项“庚”，C 保留为下一码，空格提交“丙” |
| AAAA、2 | 数字选第二项“乙” |
| BBBB、A、空格 | DEC-08 空码按新字母重开，只写入“𡎚墨” |
| BBBB、退格、Enter | 原码提交 bbb |
| AAAA、Esc、空格 | 候选隐藏、空格透传，累计新增五次写入，核对整个控件文本 |

### P03.08D 候选位置

- 纯几何矩阵覆盖左侧负坐标、副屏在上方和顶部任务栏三个工作区，每区四角 × 96、120、144、168、192 DPI × 一至六行。验证 360 种组合均位于工作区内且不遮挡光标，右边界外的锚点拒绝。下方坐标加高度溢出时继续检查上方空间。
- Windows 单屏测试把五档 DPI 数值传给正式弹窗，用 [GetWindowRect](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getwindowrect) 对照右下角预期矩形，同时检查窗口不抢焦点且销毁后句柄无效。注入参数不改变系统缩放。真实多屏拖动、不同 DPI 感知模式和宿主字体仍待实机验收。
