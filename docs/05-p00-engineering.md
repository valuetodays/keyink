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

目标是先验证宿主能按 Windows ABI 加载独立 Rust DLL 并调用两个入口。仅使用自有构建产物，无注册、无安装、无按键监听。P00.02A 当时未实现类工厂，绝不能安装为输入法。参考微软 [DllGetClassObject](https://learn.microsoft.com/en-us/windows/win32/api/combaseapi/nf-combaseapi-dllgetclassobject) 和 [DllCanUnloadNow](https://learn.microsoft.com/en-us/windows/win32/api/combaseapi/nf-combaseapi-dllcanunloadnow)。

Windows x64 MSVC 使用 Git Bash、PowerShell 7 和本机链接工具，执行 `bash scripts/verify.sh`。该脚本在 Windows 运行整个 workspace，然后用独立 pwsh 进程对生成的 debug DLL 进行三轮加载。每轮解析两个导出、检查空闲可卸载、未知 CLSID 返回 CLASS_E_CLASSNOTAVAILABLE 且清空输出、空输出地址返回 E_POINTER、再次检查空闲并释放模块引用。任一断言失败均使 CI 失败。释放调用不能证明其他宿主的对象生命周期正确。

Ubuntu 继续 fmt 全仓，Clippy、构建、测试将 --workspace 替换为 --package keyink-core。Windows 探针不计入 Ubuntu 结果。回退只需撤销本批变更，无系统配置待清理。

[PR #3](https://github.com/valuetodays/keyink/pull/3) head e7d16af07862242acd386e1e8a1997a38decb4bb。2026-12-28 核查 [PR CI #3](https://github.com/valuetodays/keyink/actions/runs/52211934759) 受测 3bb3e2baa6c69e5cd0dbf1374cb30093856262db 及 [Main CI #4](https://github.com/valuetodays/keyink/actions/runs/52212024107) 受测 20778b11183a2b21dd78f1d1c926f216b5afc21d。每轮两端均 2/2，零失败和忽略。Windows DLL 每轮 3/3，验证脚本 Windows/Ubuntu 耗时依次为 17/9 秒、20/8 秒。

## P00.02B · COM 类工厂和生命周期

实验 CLSID 为 `{A8C9F20E-680B-4AB8-8AA5-F8BE0FA8D641}`，尚未注册。仅在独立测试进程直接调用 DLL。参考 [CreateInstance](https://learn.microsoft.com/en-us/windows/win32/api/unknwn/nf-unknwn-iclassfactory-createinstance)、[LockServer](https://learn.microsoft.com/en-us/windows/win32/api/unknwn/nf-unknwn-iclassfactory-lockserver) 和 [QueryInterface](https://learn.microsoft.com/en-us/windows/win32/api/unknwn/nf-unknwn-iunknown-queryinterface%28refiid_void%29)。

工厂提供 IClassFactory 与 IUnknown，该阶段实例仅提供 IUnknown。使用 C 布局、system 调用约定、静态虚表。每次成功创建或查询授予一个引用，调用者配对 Release。调用期间必须持有有效引用。每个对象独立原子计数，归零释放一次，溢出时永久保留以避免回绕。全局互斥量同步活动对象和服务器锁，只有两者均为零才返回 S_OK。持锁区无外部调用。未验证并发压力、跨 apartment 封送或系统宿主。

执行同一验证脚本，Windows 通过 scripts/ProbeCheck.cs 从真实 DLL 虚表调用接口。每轮覆盖：

- A 阶段导出及失败回归、未知接口清空输出、拒绝聚合。
- 工厂接口身份和引用配对、两个独立实例、工厂先释放、最后一个实例释放前后卸载判定。
- 两次加锁、跨工厂释放、最后一个锁与最后一个工厂分别阻止卸载。多余解锁返回 E_UNEXPECTED 且不改变状态。

通过条件为三个循环全部成功，退出码 0 且核心回归通过。PR 与 main 分别验收。撤销本 PR 可退回 P00.02A。P00.02C 才实现文本服务激活与停用，注册、桌面输入和实机均未验收。

2026-12-28 · [PR #4](https://github.com/valuetodays/keyink/pull/4) head 195b8cf328218f41e0babd7b8574c68ab199b3a4。已核查两端 job 日志，每端各 2/2 核心测试，零失败、忽略及过滤。Windows 另运行三轮 DLL 检查。

| 运行 | 受测 SHA | Windows 脚本 | Ubuntu 脚本 | DLL |
| --- | --- | ---: | ---: | --- |
| [PR CI #5](https://github.com/valuetodays/keyink/actions/runs/52212895890) | bf9984aa8d68729a8025c35f20c15c9377d824f5 | 18 秒 | 9 秒 | 3/3 |
| [Main CI #6](https://github.com/valuetodays/keyink/actions/runs/52212993963) | 7efeb42cb07806607c6281a8b23a9c18a8d85bd5 | 21 秒 | 8 秒 | 3/3 |

## P00.02C · 无注册的文本服务生命周期

[Activate](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itftextinputprocessor-activate) 与 [Deactivate](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itftextinputprocessor-deactivate) 的接口标识和虚表顺序参照 [Windows SDK msctf.h](https://github.com/microsoft/win32metadata/blob/main/generation/WinSDK/RecompiledIdlHeaders/um/msctf.h)。

运行 bash scripts/verify.sh。Windows x64 使用 PowerShell 7 STA 宿主，通过 CoCreateInstance 获取系统 ITfThreadMgr，最终由测试宿主 Release。直接调用探针工厂创建 ITfTextInputProcessor，确认 IUnknown 身份一致。测试使用合成客户端 ID 1、2，未向系统申请实际文本服务 ID。探针只检查管理器是否为空，不保存其指针，也不订阅事件，状态只记录非零客户端 ID。调用方负责遵守所属线程约束。

预期空管理器返回 E_POINTER、零 ID 返回 E_INVALIDARG，失败后仍为空闲。首次激活成功，重复激活返回 E_UNEXPECTED，停用后重复停用返回 S_FALSE，允许重新激活。引用归零后恢复可卸载。上述重复调用策略为探针约定。沿用三轮检查和 B 阶段回归，失败不得跳过。回退可撤销本次提交。

本项仅核验接口和状态切换。系统自动激活、注册、语言配置切换、真实按键、编辑会话和桌面验收均未覆盖。

2026-12-28 · [PR #5](https://github.com/valuetodays/keyink/pull/5) head 26b8a28efae8023fea1091e55859d58e1eed1343。[PR CI #7](https://github.com/valuetodays/keyink/actions/runs/52213202367) 受测 a9230efb1e19f28deef0a124359e695c7ea35e62，[Main CI #8](https://github.com/valuetodays/keyink/actions/runs/52213302733) 受测 378636d8fe4c9bd328f54caea590f0049acafec9。两轮均为 Windows 20 秒、Ubuntu 8 秒，各端核心 2/2，零失败忽略，Windows 生命周期各 3/3。

## P00.02D · 临时 Windows 注册和回滚

Windows 托管 runner 单独执行 scripts/verify-registration.ps1。日常 verify.sh 不写注册表。使用 Windows SDK 和 MSVC 构建测试宿主，直接调用 SDK 的类型化接口，产品 DLL 仍为 Rust。只适用于隔离的 x64 临时管理员环境，涉及 HKLM，不是用户安装程序。环境标记只用于防误运行。

1. 核对探针 CLSID 在合并视图和机器视图不存在，同时检查机器及当前用户的 TIP 项。冲突或读取错误即停止，不接管其他注册。
2. 在机器 COM 视图创建 Apartment 服务，依次调用 [Register](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfinputprocessorprofiles-register)、[RegisterCategory](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfcategorymgr-registercategory)、[AddLanguageProfile](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfinputprocessorprofiles-addlanguageprofile)。简体中文 0x0804，测试配置 FD70DC31-FB3A-454E-AB9E-57A3076E4BBE。不启用或设为默认。
3. 逐个完成点注入异常，逆序移除已完成的配置、类别、服务和本次创建的 COM 键。正常流程用 CoCreateInstance 请求 ITfTextInputProcessor，核对类别和描述。重复安装只做同事务读回。另建事务验证冲突预检拒绝，并再次核对原注册可读。每轮执行两次清理并查残留，正常流程重新安装复测。
4. 预期四个异常检查点及两轮正常均成功。失败保留日志并销毁临时 runner。回退撤销本批变更。进程强杀、跨进程接管、安装包、语言切换、真实桌面激活和 Win + Space 暂未验证。

2026-12-28 · [PR #6](https://github.com/valuetodays/keyink/pull/6) head a8752a92a7915d243ad3a69f55cdf9491646e884。先通过 [CI #9](https://github.com/valuetodays/keyink/actions/runs/52218395568)，补充第二事务冲突检查后重新验收。

| 运行 | 受测 SHA | Windows 常规验证 | 注册步骤（含宿主编译） | Ubuntu |
| --- | --- | ---: | ---: | ---: |
| [PR CI #10](https://github.com/valuetodays/keyink/actions/runs/52218523056) | fad9b5428d8bb59fca4d5b5c9195ad9a7cbfc8a2 | 19 秒 | 11,422 ms | 8 秒 |
| [Main CI #11](https://github.com/valuetodays/keyink/actions/runs/52218653333) | 6a28d1841c9810cba4736d7cac1df0f5333c3008 | 17 秒 | 11,080 ms | 9 秒 |

两轮每端各 2/2 基础测试，Windows 每轮另有 3/3 DLL 循环、4/4 注入异常清理及 2/2 正常注册与冲突保护，均读回并核对清理结果。未实测桌面切换。

## P00.03A · 固定序列的合成事件回放

experiments/input-probe 仅处理合成键，隔离于正式核心和 TSF DLL。执行 bash scripts/verify.sh。Windows 验证 workspace，Ubuntu 同时选择 keyink-core 和 keyink-input-probe。两端均运行八个回放测试。

1. 反复询问是否处理不改变状态，实际投递四个 a 和空格只产生一个请求。通过回调写入“工”，重复回调无效。
2. 失焦重置组合和待办。新老窗口及两个并存会话的请求互不通用。进程内编号不回绕，消费发生在写入之前，拒绝后不重放。
3. Esc 取消，退格缩短，非目标键和快捷键透传。实验中无效序列和待提交期间的其他输入取消未完成工作。此为合成探针限制，不作为正式五笔空码或连续输入策略。

宿主必须投递实际事件或显式通知取消。此处没有接入 Windows 按键接收和编辑会话，无法证明真实文本框已上屏。后续需验证平台事件映射、上下文身份、失焦和异步回调。回退可撤销本次实验模块和工作区变更。

2026-12-28 · [PR #7](https://github.com/valuetodays/keyink/pull/7) head 0b4601c4e4ed7590fdb9b9c136d4137b7fd5ea86。[PR CI #12](https://github.com/valuetodays/keyink/actions/runs/52218854800) 受测 e962d39728557c4ec17b994c5e23047b49c63496，[Main CI #13](https://github.com/valuetodays/keyink/actions/runs/52218962505) 受测 47da2341ec719260ac52c249a37ab0848db95002。两轮 Windows/Ubuntu 常规脚本分别为 19/8 秒，均 10/10。Windows 另有 DLL 3/3、回滚 4/4、正常注册 2/2。注册步骤含编译分别为 11886、14533 ms。

## P00.03B · TSF 按键事件

[CI #14](https://github.com/valuetodays/keyink/actions/runs/52219592564) Windows 在首次激活失败，未进入注册测试。分开宿主应用 ID 和服务 ID，补充 HRESULT 诊断。Windows STA 通过 ITfThreadMgr::Activate 初始化应用，再用 [ITfClientId::GetClientId](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfclientid-getclientid) 取得实验 CLSID 的客户端 ID。处理器激活时通过 [AdviseKeyEventSink](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfkeystrokemgr-advisekeyeventsink) 订阅，停用时先关闭处理和释放上下文，再[退订](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfkeystrokemgr-unadvisekeyeventsink)。处理器和 ITfKeyEventSink 共用一个 IUnknown 身份和引用计数。只在同一 STA 调用，不持锁调用外部 COM。

本阶段只允许 SDK 测试宿主显式标记的合成文档参与，普通桌面上下文透传。标记用于实验隔离，不是权限认证。用配置注册步骤中的两轮宿主测试调用 DLL 的实际虚表，核对重复探测不推进、失焦、取消、退格、切换文档、快捷键、保留键、抬键和引用归还。B 只检测提交意图，尚无文本写入。模拟调用不证明系统派发或桌面切换可用。回退可撤销本批改动，实机继续暂缓。

[CI #15](https://github.com/valuetodays/keyink/actions/runs/52219712077) 未注册的宿主使用服务 ID 仍收到 E_INVALIDARG。将未注册阶段的生命周期和错误注入改由可控的按键管理器替身检查，真实系统订阅放到托管环境注册后的 SDK 测试单独验证，不将模拟结果计为系统成功。

[CI #16](https://github.com/valuetodays/keyink/actions/runs/52219849730) 模拟订阅已通过，已注册探针直接调用 Activate 仍返回 E_INVALIDARG。改用 [ActivateProfile](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfinputprocessorprofilemgr-activateprofile) 在线程范围请求系统激活。临时匹配 runner 当前语言，验证前台 CLSID，测试后停用并移除。仅调试构建提供当前 STA 上的测试入口。

[CI #17](https://github.com/valuetodays/keyink/actions/runs/52220037191) 已通过首轮系统前台身份和回调，但停用及反注册后残留检查失败。保留原残留断言，在临时 runner 内仅对预检不存在且本事务成功注册的固定 CLSID 处理 HKCU TIP 状态，冲突事务没有清理权。异常路径也配对停用线程管理器。

[PR #8](https://github.com/valuetodays/keyink/pull/8) head 33fc0549df89bcd18adc716e34049200acd39d5c。[PR CI #18](https://github.com/valuetodays/keyink/actions/runs/52220216737) 受测 1a286f3f04a301f359ef22e7b38a9f479151c4a8，Windows/Ubuntu 19/8 秒，注册专项 12966 ms。[Main CI #19](https://github.com/valuetodays/keyink/actions/runs/52220336845) 受测 aac9768e28b5f89592e7bf311b3a74b45e8eec97，18/8 秒，注册专项 11091 ms。两轮各端 10/10，Windows 每轮三次隔离生命周期、四处故障回滚、两次系统激活和合成按键回调均通过。两次正常循环均确认移除了本次新增的 HKCU TIP 项。未使用物理键盘。

## P00.03C · 同步编辑会话

在标记的 SDK 合成文档中，aaaa 后空格通过 [RequestEditSession](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfcontext-requesteditsession) 请求同步读写。仅在 DoEditSession 回调内使用本次 cookie，通过 [InsertTextAtSelection](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfinsertatselection-inserttextatselection) 写入一个 UTF-16 单元。固定探针只接受“工”的单单元路径，不承担多字上屏。

每个编辑对象独立引用计数。一次性任务持有处理器及插入接口，回调取出后校验会话令牌，释放锁再调用宿主。请求结束即撤销未消费任务。请求、编辑结果和实际写入三者成功才消费空格。没有异步降级或自动重试。

注册专项每次正常循环验证正常写入、请求拒绝、写入拒绝、编辑前失焦、延迟回调、重复回调。预期 6 次请求仅 2 次写入且不跨文档。系统负责激活和按键订阅，按键由宿主直接投递，ITfContext 和 ITfInsertAtSelection 为 SDK 测试实现。未测真实应用、异步排队和显示。撤销本批可回退至 B。

[PR #9](https://github.com/valuetodays/keyink/pull/9) head e33b2c9e351c025dca614d140f944aacd33f0f48。[PR CI #20](https://github.com/valuetodays/keyink/actions/runs/52220548233) 受测 b3c4d14189dc02ae3c5ca742ceb92d62f85ea37b，Windows/Ubuntu 脚本 21/10 秒，注册及编辑 12676 ms。[Main CI #21](https://github.com/valuetodays/keyink/actions/runs/52220670314) 受测 6e8accd2633fce3d227284ecbaf062699ebed49e，19/8 秒，注册及编辑 11558 ms。两轮均为每端 10/10，Windows 每轮生命周期 3/3、注册异常 4/4、两次正常循环各通过六项编辑场景。

## P00.03D · 输入链路集成回归

[ITfKeystrokeMgr::TestKeyDown](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfkeystrokemgr-testkeydown) 返回未接管后，应用不会再调用 KeyDown。因此不能依赖后续实际按键去取消旧编码。保留核心纯查询，Windows 适配器将拒绝接管视作取消边界。重复肯定探测不推进，抬键不清空正在输入的前缀。

在 Windows 托管环境的每轮正常注册期间分别验证：

- 合成宿主遵循先预检、仅肯定时投递的规则。无关键、组合键、另一文档、空文档及保留键均应阻断旧前缀。
- 系统创建未标记的 ITfDocumentMgr 和 ITfContext，设置线程焦点，直接回调和系统按键管理器的预检均须透传，随后清除焦点并弹出上下文。
- 对两个已标记合成文档交替输入 32 组，每组四个 a 后按两次空格，只有首次空格触发提交。每个文档新增 16 次写入，逐组检查 U+5DE5。结束后停用服务并检查引用与注册残留。

普通 TSF 文档不开放写入。通过仅代表隔离集成回归，实际桌面按键、记事本可见文字、默认输入法切换和可安装版本仍待后续。撤销本 PR 可回退到 C。

2026-12-28 · [PR #10](https://github.com/valuetodays/keyink/pull/10) head 154e4d9181944b2f6bf375234038d84beb3457e0。[PR CI #22](https://github.com/valuetodays/keyink/actions/runs/52220858458) 受测 fb0ff26af83be1cf50474142fc01ae270dfcc254，Windows/Ubuntu 常规验证 17/9 秒，注册专项 10083 ms。[Main CI #23](https://github.com/valuetodays/keyink/actions/runs/52220989828) 受测 69088a141695d117c288eed1cf666665b5156219，21/8 秒，注册专项 13405 ms。两轮各端 10/10。Windows 每轮 DLL 3/3，故障回滚 4/4，两轮正常注册各验证五项取消、普通上下文透传和交替输入 32/32。实机暂缓，普通文档未开放写入。
