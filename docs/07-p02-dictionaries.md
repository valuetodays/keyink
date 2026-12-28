# P02 多词库与编译器

2026-12-28 从 [PR #23](https://github.com/valuetodays/keyink/pull/23) 的 b7334be41943c78234c716bc15cfe881ad6044f0 开始。[离线 CI #61](https://github.com/valuetodays/keyink/actions/runs/52231767276) 和 [Main CI #62](https://github.com/valuetodays/keyink/actions/runs/52231904143) 各端 69/69，合成校验 6/6。[DICT 研究](04-dict-research.md) 给出基础数据及测量边界。

| 编号 | 目标 | 验收 |
| --- | --- | --- |
| P02.01 | 源包版本及目录 | 验证身份、版本、固定文件、大小、字节摘要和不兼容格式 |
| P02.02 | 自有 TSV 只读导入 | 错行定位、重复、重码、待取码，失败不返回残缺包 |
| P02.03 | 词组自动取码 | 显式码优先，缺码、多解提示和重复预览 |
| P02.04 | 多词库编译 | 来源集合、优先级、稳定排序和停用恢复 |
| P02.05 | 版本切换 | 拒绝坏包、并发读、会话快照、回滚和持久发布 |
| P02.06 | 整合回放 | 真实外置基础表与合成专业词库联合逐键验证 |

## P02.01–02 源包 v1

管理端 keyink-dict 使用 [TOML](https://toml.io/en/v1.0.0) 解析器和 RustCrypto SHA-256。keyink-core 不依赖管理端。只在用户明确选择的静止目录中读取两个固定文件。拒绝目录本身和文件为符号链接。上级路径由调用方信任，不支持并发替换目录。目录约定为 packages/<id>/<version>/，relative_dir 返回后两段。这里仅提供读取和预览，不创建安装目录或切换活动版本。

manifest.toml 只允许以下七项。摘要替换为 entries.tsv 原始字节 SHA-256 的小写十六进制，包含 BOM 和换行。来源与许可是作者声明，摘要不能证明来源。

```toml
format_version = 1
id = "test-tech"
version = "1.2.3"
schema = "wubi86"
source = "synthetic"
license = "Apache-2.0"
entries_sha256 = "<替换为实际摘要>"
```

id 以小写 ASCII 字母开头，后续只允许小写字母、数字和连字符，最多 64 字节，排除 Windows 设备名。版本由三段不带前导零的 u32 十进制数组成。清单最多 16 KiB，词条文件最多 8 MiB、十万条。以下为 v1 工程限制，后续可按实测调整。

entries.tsv 首行为固定列名，列间使用一个 Tab。两个文件均为 UTF-8，可带 BOM。支持 LF 和 CRLF。空编码表示等待取码，显式编码为 1–4 个 a–y。词条保留空格，不允许纯空白、控制字符或超过 256 个 Unicode 标量。权重为 1–20 位十进制 u64。此格式只用于自有词库，Rime 原表独立读取。

```text
code	text	weight
abc	键墨	42
	键墨输入法	10
```

Package::read 限量读取，Package::parse 对同一份内存字节验摘要和解析。错误只返回类别与从 1 开始的物理行号，0 表示包级错误。summary 按显式编码和原文统计重复行，按含多种词条的编码统计重码组，空编码单列。未执行候选排序或修改词库。

[PR #24](https://github.com/valuetodays/keyink/pull/24) 在 [CI #63](https://github.com/valuetodays/keyink/actions/runs/52232444638) 两端生成一致的 Cargo.lock，首次格式检查失败，修正后恢复原工作流。[锁定构建 #64](https://github.com/valuetodays/keyink/actions/runs/52232546879) 与 [Main CI #65](https://github.com/valuetodays/keyink/actions/runs/52232749838) 各端 74/74，合成校验 6/6。main e69d7d52b2be7d576b24e67ce05c4039c55fa848。

## P02.03–04 取码预览与多源编译

使用已验证基础表构建 Base。preview 与 entries 一一对应，用 Entry.line 定位原行。手工编码优先。空码时优先 stem，否则取三四位编码前缀并去重。二字各两位，三字按 1+1+2，四字及以上取前三字和末字首位。自有格式支持超过十字的词组。任意字缺少前缀、单字未指定编码、推导结果不唯一均需人工补码。最多列出 64 种组合，超过时返回 TooMany，不截断后自动选取。任何未解决行都会阻止整批编译。

本批验证一个可逆的策略。传入的专业词库排在基础层之前，按优先级和权重降序，同分按稳定 id 与原文 UTF-8 字节升序。同码同文只显示一次，origins 保留来源 id 集合，@base 代表基础表。重复激活同一 id 的多个版本会失败。只为涉及的编码生成新的候选表，其他编码回查共享基础快照。停用所有扩展后恢复基础顺序。尚未合并个人置顶和屏蔽设置，未冻结发行默认优先级。

[PR #25](https://github.com/valuetodays/keyink/pull/25) 修正 [CI #66](https://github.com/valuetodays/keyink/actions/runs/52233010503) 测试排版后，[CI #67](https://github.com/valuetodays/keyink/actions/runs/52233092297) 和 [Main CI #68](https://github.com/valuetodays/keyink/actions/runs/52233256686) 各端 78/78，合成校验 6/6。main 316e5827dcb09155ab0fc47fd5cb0f58acf2a4ae。

## P02.05–06 版本切换与整合回放

管理端 Store 在受信任的私有本地目录下操作，由调用方保证单写者、固定基础表和静止的导入源。每代最多 32 个包。版本号只标识源包，发布代号表示一组启用的词库与优先级。发布空组即停用所有扩展。源文件不写回。

1. 在独立 stage-N/packages/<id>/<version> 下保存清单和词条副本。新文件逐一同步，catalog 固定代号、包版本、优先级和清单摘要，并校验目录清单自身的摘要。
2. 重读暂存目录并验证、编译。全部成功后同目录更名为 gen-N，读取者忽略暂存目录。失败清理仅限本次创建的暂存目录。读取时从最新代向前查找，skipped 记录拒绝数量，全部无效则返回错误。open 可指定旧代，未自动删除历史数据。
3. 管理端将新快照交给 Session::replace_snapshot。组合中仍读旧快照，下次起码使用新版。没有按键回调文件操作或自动监听。

模拟中断、坏词条、歧义、跨线程旧读者和会话中途更新。未模拟真实断电、磁盘满、多进程同时写入或恶意修改。基础表更换的跨版本迁移仍待验证。摘要只能检测内容不一致。

完成 [DICT 文档](04-dict-research.md) 第 6 节 DICT-01 校验后可在仓库根目录运行以下独立回放，使用固定公开原表和临时合成词库。校验输入到一半启用词库、下次起码选词、一次性提交和停用恢复。常规 CI 只使用合成数据。

```bash
cargo run --locked --release -p keyink-dict --example replay -- "/path/to/wubi86.dict.yaml"
```

2026-12-28 · [CI #69](https://github.com/valuetodays/keyink/actions/runs/52233501414) 指出目录过滤格式问题。修正并明确原页非空断言后，[专项 CI #70](https://github.com/valuetodays/keyink/actions/runs/52233587575) head d8d5ea9536f40acfcbc0867f68107132a42705c7 Windows、Ubuntu 各 79/79，合成完整性校验各 6/6。Release 回放两端均通过。固定原表在执行前后均通过 DICT-01。

原表 qvlf 有两项。临时词库提供“键墨”且编码留空，取键 qv、墨 lf 自动得到 qvlf。输入 q 后切换，当前组合保留旧首项，Esc 后重新输入四码可一次提交“键墨”，旧票据复用被拒绝。停用恢复原两项及顺序。此证据只覆盖引擎回放，不代表任意宿主实机通过。临时下载步骤已移除，未收录原表或缓存。
