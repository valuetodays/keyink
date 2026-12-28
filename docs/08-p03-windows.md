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

## P03.01–03 约定

正式模块独立于 experiments/tsf-probe。Bridge 每个输入线程一份，Rc 焦点令牌限制跨线程移动。每次获得焦点或访问属性变化创建新令牌。只读、敏感、未知状态禁用输入处理。失焦与停用清除组合和票据，过期失焦通知不能取消新组合。中英文状态在同一 Bridge 内保持。接入层须在实际写入前重新检查上下文与访问状态。

按 [ITfKeyEventSink](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nn-msctf-itfkeyeventsink) 区分预判和实际按键。test 只判断归属，press 才更新状态。接入方传入无修饰虚拟键、已按布局翻译的标点、独立 Shift 单击或快捷键。A–Y 编码，数字 1–9 选当前页，空格首选，PageUp/Down 翻页，Enter 原码，Esc 取消，Backspace 退格。暂用 Shift 单击取消并切换，中文标点走 DEC-09。未处理键和快捷键透传并撤销旧组合。若预判透传后没有实际回调，接入层须在文档或选择变化时另行撤销。Busy、Full、Unresolved 必须交给宿主明确处理，禁止静默丢弃或无限重放。

Submit 只代表申请编辑。接入层按 [RequestEditSession](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itfcontext-requesteditsession) 区分请求失败、排队和实际完成。排队不调用 finish，拒绝时传拒写回调，合法编辑会话中用原焦点及一次性票据执行写入。view 为借用的编码和当前页数据，不持久化、不记录内容。当前只实现可测试的适配逻辑，不创建 COM 对象、不注册系统组件、不显示窗口。

在固定原表通过 DICT-01 后，用以下命令复跑独立实验。

```bash
cargo run --locked --release -p keyink-windows --example bridge_replay -- "/path/to/wubi86.dict.yaml"
```

2026-12-28 · [CI #73](https://github.com/valuetodays/keyink/actions/runs/52234883119) 因测试排版失败，修正后 [专项 CI #74](https://github.com/valuetodays/keyink/actions/runs/52234969600) head 9b7a37a6c343020a069dc238ed8dd735e7a36b21。Windows 2022、Ubuntu 24.04 各 85/85 和离线合成校验 6/6。两端均在回放前后通过 DICT-01。Release 回放 32 次 qvlf 和中文逗号。第一次在已有组合时停用专业词库，仍提交“键墨，”，其后 31 次均提交“急转，”。32 次重复票据均未调用写入。另有合成测试覆盖延迟失焦、错误票据、限制区域、快捷键、英文、原码、拒绝后重选、标点和空码。专项后移除临时下载步骤，原表不入库。Windows 注册检查属于 P00 探针。
