# DICT · 五笔 86 码表调研及专项计划

2026-12-28 · DEC-07 已确认。首期采用 Rime Wubi86 作为候选基础码表，外置、独立、保持原始字节。DICT-00 已完成初查，正式分发未验收。对应 [P02](03-development-and-acceptance.md)，不阻塞 P00 的合成探针。

## 1. 选择与数据边界

[固定版本原文件](https://github.com/rime/rime-wubi/blob/3c3ae84262477f41dadb20aff6bc2b39fa3b38de/wubi86.dict.yaml) 同时提供单字、简码、词组、权重和取码信息，适合纯五笔 86。上游内部版本 0.7，Git blob 为 `58d8f794577ebedacb4b7ce71a8b885aca75a8eb`。版本号不能单独标识内容。

- 引擎与基础词库独立安装、选择版本和卸载。仓库只记录来源、契约与合成测试样本。原表不嵌入 DLL，不默认联网获取，不改编码、换行、排序、权重或文件头。用户可离线指定本地原文件。
- 管理工具只读解析外置源，按内容摘要和索引格式版本生成可删除的本地缓存。原表字段 text、code、weight、stem 分别用于词条、编码、权重和取码。允许可选列缺失，缺少权重不能直接丢弃。权重 2310000000 超过 i32，建议 u64 并检查溢出。简码不能代替全码或 stem。
- 专业词库、兼容码、个人造词、置顶和屏蔽分层保存。停用覆盖层可恢复基础顺序。映射修正需记录来源和理由，先做可选别名，避免改变首选。原表不套用自有 TSV 列顺序，适配器在读取时转换。
- 新版本并排安装，预检、构建、验证成功后切换快照，旧会话继续读旧版本。失败保留可用快照。无可用词库时安全透传，在管理端提示导入。禁止静默覆盖用户配置。验收对比导入、更新、回退前后的源文件摘要及用户数据。

## 2. 数据和复算口径

- [rime/rime-wubi / wubi86.dict.yaml](https://github.com/rime/rime-wubi/blob/3c3ae84262477f41dadb20aff6bc2b39fa3b38de/wubi86.dict.yaml)，提交 `3c3ae84262477f41dadb20aff6bc2b39fa3b38de`。
- [lxgw/wubi86-super / wubi86_super.dict.yaml](https://github.com/lxgw/wubi86-super/blob/f294471463fd10841fa0d58666bb05333e23ff8a/wubi86_super.dict.yaml)，提交 `f294471463fd10841fa0d58666bb05333e23ff8a`。
- [limaofu/cof86 / cof86_base.dict.yaml](https://github.com/limaofu/cof86/blob/b6377f5a0a437fbe8ffaad4443ece17ef9e8f29e/cof86_base.dict.yaml)，提交 `b6377f5a0a437fbe8ffaad4443ece17ef9e8f29e`。

依据[教育部公布的字表规模](https://www.moe.gov.cn/jyb_xwfb/s5147/201308/t20130828_156423.html)，用 [iDvel 无字频字表](https://github.com/iDvel/The-Table-of-General-Standard-Chinese-Characters) 首列按首次出现去重分级，对照 [mozillazg 码点表](https://github.com/mozillazg/pinyin-data/blob/master/kMandarin_8105.txt) 行首 U+ 码点。两集合均为 8,105 字，差集为空。对应 Git blob 依次为 `c4da1a707306582e530a1448a4129b01e47de42f`、`23f862eb08eb25b3e7a34ef4592f743fb016641d`。

本轮通过 GitHub 读取文件并用 JavaScript 复算。按行去首尾空白、按 Tab 取前两列，编码须匹配 `^[a-y]{1,4}$`。文字必须全部满足 Unicode Unified_Ideograph 属性，按码点计长。单字、单字与编码对、至少两字的词语分别去重。统计不含符号、混合文本和特殊编码，不代表所有源行。分级按 3500、3000、1605 切分。

| 文件 | 单字 | 字码对 | 词组 | 一级 | 二级 | 三级 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Rime | 70,377 | 75,019 | 61,194 | 3,500 | 3,000 | 1,605 |
| Super | 92,852 | 97,016 | 0 | 3,500 | 3,000 | 1,605 |
| Cof86 base | 26,186 | 30,814 | 0 | 3,500 | 2,997 | 1,409 |

Rime 合计 131,571 个不同单字和词语。规范字覆盖 8,105/8,105，均至少有一个三或四位编码。Cof86 仅测基础文件，未计其他扩展包。覆盖不保证正确，也未验证微软五笔候选顺序。

## 3. 差异清单

按每字的去重编码集合比较 Rime 和 Super。8,092 字完全相同，6 字部分重合，7 字没有共同编码。两者存在共同上游，一致率 99.84% 不能当作正确率。

| 字 | Rime | Super |
| --- | --- | --- |
| 臼 | vth、vthg | vth |
| 囱 | tlqi | tlti |
| 窗 | pwt、pwtq | pwt、pwtt |
| 彧 | akge、gkgy | akge |
| 蔻 | apfl | apfc |
| 靥 | dddl | dddd |
| 墼 | gjff | lbmf |
| 盥 | qgi、qgil | qgi、wfil |
| 𡎚 | fyna | frna |
| 𬴃 | cdhk | cdhd |
| 𬶏 | qgdb | qgqb |
| 鹲 | apfg、apgg | apgg |
| 亹 | yvmg、ywfg | ywfg |

[上游讨论 #13](https://github.com/rime/rime-wubi/issues/13) 提到“蔻”改用 apfl 以避开“劳动”apfc。须同时验证单字可达性与词组首选。其余差异逐项查证，不批量改码。

## 4. 许可与来源

[Rime 许可证](https://github.com/rime/rime-wubi/blob/3c3ae84262477f41dadb20aff6bc2b39fa3b38de/LICENSE) 为 LGPL v3。[Debian 发行记录](https://packages.debian.org/trixie/rime-data-wubi) 和[版权文件](https://metadata.ftp-master.debian.org/changelogs/main/r/rime-wubi/rime-wubi_0.0~git20231025.152a0d3-1_copyright) 明列码表。对应上游 152a0d3 与本次候选文件的 Git blob 相同。文件头提及极点、Google 词频等来源，仍需核查历史授权。发行先例不构成对本项目的授权保证。

KeyInk 自有代码沿用 Apache-2.0。第三方文件独立管理。发布原表、转换数据或预编译索引前，分别复核来源、许可适用范围、版权声明、许可证文本、修改记录与对应源数据获取方式。未通过则不随包分发。外置也须遵守适用条款。

[Super](https://github.com/lxgw/wubi86-super) 提示扩展区可能混有 98 码，和 [CNMan](https://github.com/CNMan/UnicodeCJK-WuBi) 均未确认独立数据许可。[Cof86](https://github.com/limaofu/cof86) 与 [gopherlib/wubi](https://github.com/gopherlib/wubi) 的仓库 MIT 标识不能代替上游数据核查。其他来源仅作研究参考。

## 5. 专项验收

| 编号 | 产出与通过条件 | 状态 |
| --- | --- | --- |
| DICT-00 | 来源、许可初查和候选决策留档 | 初查完成 |
| DICT-01 | 来源清单固定提交、blob、字节数与 SHA-256，篡改、缺失检测通过 | 校验工具已实现，验收记录见下文 |
| DICT-02 | Rust 只读解析器，覆盖 BOM、注释、可选列、溢出、坏行号和无损读取 | 见第 7 节 |
| DICT-03 | 固定 Unicode 版本，自动复算三级覆盖及缺字表，对比本文基线 | 见第 8 节 |
| DICT-04 | 分类全码、简码、取码与多码字，验证一级简码及反向索引 | 见第 8 节 |
| DICT-05 | 13 字逐项记录证据、兼容别名与首选回归 | 第 9 节，研究模拟，未启用 |
| DICT-06 | 对 61,194 词按长度及 stem 复算，列出多解、例外、不可推导项 | 见第 10 节 |
| DICT-07 | 统计重码分布和候选顺序，验证同权稳定、覆盖可撤销 | 见第 11 节 |
| DICT-08 | Windows 微软五笔同序列对照，记录版本、设置及差异 | 待实机 |
| DICT-09 | 对比索引体积、冷加载、查询分位、内存，实测损坏恢复和原表不变 | 见第 12 节 |
| DICT-10 | 归档许可清单、独立包版本、离线安装与升级回退证据，决定分发范围 | 待实施 |

DICT-01 至 04 建立解析基线后可并行研究差异与词组。常规 CI 使用合成数据。完整数据验证单列受测摘要和结果，未提供原表时标未测。每次候选升级重新比对计数、缺字、差异及许可，保留旧基线。

## 6. DICT-01 外置原表完整性

[上游固定版本](https://github.com/rime/rime-wubi/blob/3c3ae84262477f41dadb20aff6bc2b39fa3b38de/wubi86.dict.yaml) 在 [PR CI #34](https://github.com/valuetodays/keyink/actions/runs/52223954531) Ubuntu 临时步骤读取。Git blob 与既有基线相同。源文件大小为 2,289,545 字节，原始字节 SHA-256 为 `f833d86b72341fe82e069a425b6625f29ef85f1bc0f34f6fb7975fe514888b5a`。只记录[来源清单](../dictionaries/rime-wubi86.tsv)，单行 Tab 分隔列依次为仓库、完整提交、文件名、Git blob、字节数及 SHA-256。该记录只用于识别文件版本，未确认分发许可和词条正确性。

使用 Git Bash 或 Ubuntu Bash，依赖 git、wc、tr、sha256sum。维护者可在仓库根目录执行：

```bash
bash scripts/verify-dictionary.sh "/path/to/wubi86.dict.yaml"
```

脚本只读本地文件，不下载或转换内容。返回 0 表示三项校验通过，2 表示参数错误或文件不可用，3 表示长度变化，4 表示 SHA-256 不一致，5 表示 Git blob 不一致，6 表示清单或校验工具异常。使用 Git 默认 SHA-1 对象格式。校验期间保持原文件不变。后续编译器应对同一份已校验数据生成索引，不能用独立预检替代运行时校验。

日常 verify.sh 只运行 --self-test，使用独立临时目录的合成样本。覆盖缺失、正确文件、错误 blob、等长替换、换行变化和截断。文件名允许空格。完整原表不纳入日常构建，不缓存或上传。

[专项 PR CI #35](https://github.com/valuetodays/keyink/actions/runs/52224164974) head 9a8d4ef6f87997ba0eae6b6205e8587bdfa47043。2026-12-28 Windows x64 和 Ubuntu x64 均通过原文件核验，报告相同字节数、Git blob 和 SHA-256。两端分别向独立副本追加一个字节，均返回 3。另各通过 6/6 合成用例。测量后恢复原工作流，后续常规 CI 只验证离线合成数据。DICT-01 核验的是字节一致性。DICT-02 仍需独立实现字段解析。

[PR #16](https://github.com/valuetodays/keyink/pull/16) 还原工作流后，[PR CI #36](https://github.com/valuetodays/keyink/actions/runs/52224297717) 和 [Main CI #37](https://github.com/valuetodays/keyink/actions/runs/52224414735) 均通过。main e3e9d3f264b640fe3c6e80d70943b5129c99eb1b，两端各 43/43，离线合成各 6/6。

## 7. DICT-02 只读解析

keyink_core::rime::parse 接收原始字节，返回按物理行排列的借用切片，保留重复、空缺、原始行（不含行尾）与权重拼写。仅识别本版本的文档边界与固定四列声明，其他头部元数据不执行。仅在管理端使用，禁止按键回调读盘。支持 UTF-8 可选 BOM、LF、CRLF、空行和整行注释。数据使用 Tab 分隔，text 和 code 必填，可省略 weight、stem。编码和取码为 1–4 位 ASCII 小写字母，保留 z 类特殊编码供后续分类。缺失权重与零分开。遇错整批失败，错误仅含从 1 开始的物理行号和类别。

原表有一个小数权重 450.5。整数部分按 u64 检查溢出，可选小数部分要求至少一位十进制数字。保留十进制原文，不舍入、不参与排序。独立按原表有效行的 Tab 列数统计，二列 163、三列 136728、四列 25。以下命令在 DICT-01 校验同一未变更文件后执行，仅用于固定版本统计对照。

```bash
cargo run --locked -p keyink-core --example audit_wubi -- "/path/to/wubi86.dict.yaml"
```

完整行数包含特殊符号、词组及多码记录，不能用作去重单字数。后续 DICT-03 按第 2 节另算覆盖。

2026-12-28 · [CI #40](https://github.com/valuetodays/keyink/actions/runs/52227391783) 因测试数组格式未通过，修正后 [PR CI #41](https://github.com/valuetodays/keyink/actions/runs/52227466754) head 444399e7693bd7944e9c4956e8dac1194c246203 实测 Windows 和 Ubuntu 各 53/53，合成校验各 6/6。两端均通过 DICT-01 固定版本校验，Rust 均读出 136,916 行，其中缺权重 163、含 stem 25、小数权重 1，符合独立统计。专项结束恢复常规离线工作流，未收录原表。

[PR #18](https://github.com/valuetodays/keyink/pull/18) 还原离线工作流后 [CI #42](https://github.com/valuetodays/keyink/actions/runs/52227600484) 与 [Main CI #43](https://github.com/valuetodays/keyink/actions/runs/52227720694) 各端 53/53，合成校验 6/6。main 956317d7ccc6a243333dbcb3ff68f683ec197ce9。

## 8. DICT-03、04 覆盖与反查审计

只读研究工具使用第 2 节口径。固定 [Unicode 16.0.0 PropList](https://github.com/unicode-org/unicodetools/blob/main/unicodetools/data/ucd/16.0.0/PropList.txt) 的 Unified_Ideograph 范围，文件 blob fae2831e7a5f1af4e72880f54f9f857a505cebd3。取 [8105 无字频表](https://github.com/iDvel/The-Table-of-General-Standard-Chinese-Characters/blob/76c8512624d566ce0c6180948c9a02a4d9b1e0cf/8105无字频.dict.yaml) 首列，按首次出现去重，依次取 3500、3000、1605 字。不把多音字重复计入，不把词组和 z 特殊码算作单字覆盖。

在仓库根目录用 Git Bash 或 Bash 校验第 6 节原表和第 2 节字表 blob 后运行，仅限固定公开基线。缺字按级输出 Unicode 码点。任一规范字没有三或四位编码，或汇总偏离固定基线，进程失败。

```bash
cargo run --locked -p keyink-core --example audit_coverage -- "/path/to/wubi86.dict.yaml" "/path/to/8105无字频.dict.yaml"
```

按字建立有序去重编码集合。一码、二码为简码，四码为四位全码，三码单列，不能仅凭长度判定是简码还是完整拆分。验证 25 个一级简码与键位的对应，逐字验证两位 stem 是至少一个三或四位编码的前缀。研究索引不规定候选排序。常规 verify.sh 仅运行合成回放。

2026-12-28 · [CI #44](https://github.com/valuetodays/keyink/actions/runs/52228929511) 修正 rustfmt。[CI #45](https://github.com/valuetodays/keyink/actions/runs/52229016316) 的合成正例误含 z，保留 xyz 作反例，新增 xya 验证有效前缀。[专项 CI #46](https://github.com/valuetodays/keyink/actions/runs/52229112452) head d805756e8fec4d24ebc609cd7c225a54a0af975e，两端均通过 57/57 与合成校验 6/6。完整原表通过 DICT-01，参照表通过 blob 核验。Windows 和 Ubuntu 独立复算一致。

| 指标 | 结果 |
| --- | --- |
| 一级 / 二级 / 三级 | 3500/3500、3000/3000、1605/1605，缺字集合为空 |
| 规范字最长三码 | 869，均有三位编码 |
| 单字 / 词组 | 70,377 / 61,194 |
| 去重字码对，按一到四位 | 25、616、7,012、67,366，合计 75,019 |
| 多码单字 / 无四码单字 | 4,346 / 3,424 |
| 一级简码键位与 stem | 25/25 |

第 3 节 13 字是两份码表的编码集合差异，全部可输入。未修改任何候选。专项后恢复原工作流。

[PR #19](https://github.com/valuetodays/keyink/pull/19) 离线 [CI #47](https://github.com/valuetodays/keyink/actions/runs/52229268574) 和 [Main CI #48](https://github.com/valuetodays/keyink/actions/runs/52229384757) 各端 57/57，合成校验 6/6。main 8e6dc0db4f75203d2e2ce9cfc550d8c8235ff22d。

## 9. DICT-05 编码差异与兼容码实验

以第 2 节固定源文件为准，Super 的 Git blob 为 342df1004ba2d1b09bb824924f98c7b5de68d2e6。在第 8 节命令末追加第三个参数，即校验后的 Super 本地路径，仅供离线研究。仅按前两列抽取有效单字与编码集合，重复行去重。第 3 节保留完整编码对照。下表行号从文件首行按 1 起算，便于查原始依据。只对 Super 独有编码试加别名。已有条目数含词组，按 Rime 原权重取最大值作冲突提示，不推断宿主首选。

| 字 | Rime 行 | Super 行 | 试加编码 | 该码原条目数 | 权重最高项 |
| --- | --- | --- | --- | ---: | --- |
| 臼 | 6763,118165 | 4454,18373 | - | - | - |
| 囱 | 105334 | 7354 | tlti | 2 | 衆 |
| 窗 | 4776,80182 | 3184,16480 | pwtt | 5 | 窃笑 |
| 彧 | 11049,39070 | 9520 | - | - | - |
| 蔻 | 12155 | 19204 | apfc | 1 | 劳动 |
| 靥 | 20397 | 23854 | dddd | 5 | 大 |
| 墼 | 38741 | 7813 | lbmf | 0 | - |
| 盥 | 4902,82563 | 3266,15534 | wfil | 2 | 畲 |
| 𡎚 | 36096 | 37667 | frna | 0 | - |
| 𬴃 | 136971 | 85092 | cdhd | 1 | 騞 |
| 𬶏 | 136898 | 85232 | qgqb | 1 | 䲟 |
| 鹲 | 12151,12174 | 25659 | - | - | - |
| 亹 | 135199,135370 | 5250 | - | - | - |

- 臼、彧、鹲、亹在 Rime 已包含 Super 的全部有效编码。臼的两行 vth 只算一对。
- 囱、窗、蔻、靥、盥、𬴃、𬶏的试加码均有原条目。[上游讨论](https://github.com/rime/rime-wubi/issues/13#issuecomment-1426695338) 给出蔻和靥避让常用词字的解释，与实际碰撞一致。其余成因未证实，不作纠错结论。
- 墼、𡎚的试加码在本版原表无候选，不能据此断定兼容码正确。

实验保留原列表并向副本末尾追加，断言原列表是新列表的完整前缀，并验证重复追加和停用。这样不改变既有首位。原表顺序与按权重排列可能不同，模拟验证的是对给定顺序的保护。空码新增首项可能影响四码自动上屏。未写入词库，未启用兼容层。真实排序和宿主验证分别归 DICT-07、08。

2026-12-28 · [专项 CI #49](https://github.com/valuetodays/keyink/actions/runs/52229573379) head fab65c7a17be608d710027eae47340e61d7ca0b7。Windows 和 Ubuntu 各 59/59，合成校验各 6/6。三份外置文件均通过固定版本检查，两端均复现 8092 字相同、6 字部分相同、7 字无交集。9 个拟追加编码的原条目数按上表顺序（跳过无试加编码项）为 2、5、1、5、0、2、0、1、1。9 次追加均保留完整原序列。工作流已还原，不保留第三方文件。下一项 DICT-06 研究词组取码。

[PR #20](https://github.com/valuetodays/keyink/pull/20) 离线 [CI #50](https://github.com/valuetodays/keyink/actions/runs/52229698311) 与 [Main CI #51](https://github.com/valuetodays/keyink/actions/runs/52229832795) 各端 59/59，合成校验 6/6。main c4a7232461db3875b2e19693703bdc7fad29e58b。

## 10. DICT-06 词组取码

复用第 8 节命令和过滤条件。研究工具按上游文件头固定公式，以 Unicode 标量计长。二字各取前两码，三字取首二字首码与第三字前两码，4–10 字取前三字与末字首码。优先使用显式 stem，否则取该字三或四位编码的所需前缀。前缀先去重再组合，所有可能结果都保留。此处严格限定上游公式长度，自有词库更长词条另行处理。

无可用前缀、多种推导结果、推导结果与原记录不同分别统计。按词只需至少命中一个原码，按行逐个核对，保留例外物理行号。不会改写原码、选择多解或把例外自动加入用户词库。

[CI #52](https://github.com/valuetodays/keyink/actions/runs/52230430436) 修正两处 rustfmt 换行后，[全表 CI #53](https://github.com/valuetodays/keyink/actions/runs/52230531859) head bac6e90930f2538b6da871bca74e3eb1cd86b1e1 两端各 62/62，合成校验 6/6。Windows 与 Ubuntu 均得到下表。

| 字数 | 不同词组 | 命中至少一个原码 | 未命中 |
| --- | ---: | ---: | ---: |
| 2 | 48435 | 48414 | 21 |
| 3 | 4518 | 4518 | 0 |
| 4 | 7933 | 7932 | 1 |
| 5 | 173 | 173 | 0 |
| 6 | 73 | 73 | 0 |
| 7 | 58 | 58 | 0 |
| 8 | 3 | 3 | 0 |
| 9 | 1 | 1 | 0 |
| 10 | 0 | 0 | 0 |
| 合计 | 61,194 | 61,172 | 22 |

缺少前缀 0，多种推导结果 0。六个词组各有两个原码，其中一个可复现。故逐行实测 61,200 条中 28 条不匹配。额外编码的物理行号为 56565、58757、60833、83339、87282、88077。其余 22 条例外为 16475、56337、56555、56689、56833、57231、60713、60715、61279、61962、81766、82356、82366、82710、83341、83342、85269、85558、85830、87279、87837、88073。这些结果只适用于固定版词组。新词仍可能遇到多解或缺码，须保留手工指定能力。工作流已还原。

[PR #21](https://github.com/valuetodays/keyink/pull/21) 离线 [CI #54](https://github.com/valuetodays/keyink/actions/runs/52230693231) 与 [Main CI #55](https://github.com/valuetodays/keyink/actions/runs/52230841248) 各端 62/62，合成校验 6/6。main 8a920aa7ec907f16c7fd7f57daef5111a3008bbf。

## 11. DICT-07 候选顺序与覆盖

第 8 节命令同时验证 Dictionary。管理端对解析结果构建只读快照，Session 按编码查询。范围为 1–4 个 a–y 的全部条目，保留普通编码对应的符号。按第 2 节过滤的纯汉字统计另列。暂不处理 z 特殊码。

依据架构建议在单一基础词库中按权重降序，同权按原文 UTF-8 字节升序，缺失排在显式零之后。十进制按有效整数位数、整数和去尾零小数部分精确比较。同码同文只保留最高权重的一份。顺序独立于读入顺序，不能据此推断微软五笔或 Rime 宿主的排序。

覆盖实验从原快照构建新快照。Add 按传入顺序追加并去重，Pin 稳定提前已有项，Hide 优先于两者。禁用时重新使用原快照。空白、控制字符和非法码不作为新增候选。合成回放验证小数、缺权、同权、重复、屏蔽、跨码隔离及恢复。全表实验逐组将末项置顶，验证禁用后全部列表逐项一致。多词库来源追踪、持久化与设置界面留给后续。

2026-12-28 · [专项 CI #56](https://github.com/valuetodays/keyink/actions/runs/52231028018) head 62bf634b1e6af5a452f3999a74f55676ce3caad2。Windows 与 Ubuntu 各 66/66，合成校验 6/6。原表验证通过，两端均有 136,239 个去重条目，99,054 个编码，其中 22,875 组重码均通过置顶与恢复。最长列表 45 项。按此策略有 6,466 组首项不同于文件首行。此数是相对物理行序的差异。临时下载已移除。

| 每码候选数 | 1 | 2 | 3–5 | 6–9 | ≥10 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 编码数 | 76,179 | 15,310 | 6,855 | 542 | 168 |

[PR #22](https://github.com/valuetodays/keyink/pull/22) 离线 [CI #57](https://github.com/valuetodays/keyink/actions/runs/52231178262) 与 [Main CI #58](https://github.com/valuetodays/keyink/actions/runs/52231297611) 各端 66/66，合成校验 6/6。main 36768fcf4dd02df1cb854918efcbd96dca1f0b2c。

## 12. DICT-09 索引实验

固定第 6 节外置原表，Git Bash 或 Ubuntu Bash 运行，需 PowerShell 7。常规 CI 只运行合成测试。脚本校验原表 SHA-256，在独立临时目录生成研究缓存，结束删除，不上传原表和索引。

```bash
pwsh -NoProfile -File scripts/measure-dictionary.ps1 "/path/to/wubi86.dict.yaml"
```

Release 下每种路径各启动三个新进程。tree 读取原表、解析、构建 DICT-07 快照。flat 读取预生成的 UTF-8 TSV 缓存，保存有序键和借用的候选切片，二分查找。先验证全部编码和每一项的顺序。加载计时从读文件到查询键准备完毕，含内存分配，不含进程创建、缓存生成和外部校验。启动时进程内没有索引，系统页缓存未清空。加载完成后同步读取 WorkingSet64，含运行库、键列表和分配器保留空间，不等于索引净内存或峰值。

每轮以相同固定种子打乱 99,054 个键，各命中一次，black_box 消费列表长度。按最近秩记录单次耗时 p50、p95、p99，含计时开销。未测未命中、TSF、候选绘制和真实用户输入。控制脚本对临时缓存等长翻转一位，用已记录的摘要拒绝，再由原表生成另一份文件，核对候选、缓存摘要和原表摘要。该恢复路径仅在实验中运行，未接入安装、并发发布或产品自动恢复。

2026-12-28 · [CI #59](https://github.com/valuetodays/keyink/actions/runs/52231510532) 报 E0282，显式声明查询键向量类型后，[专项 CI #60](https://github.com/valuetodays/keyink/actions/runs/52231591439) head 7a29237f030d7202f16765fedc20a5ee2be2ff3c 两端各 69/69，合成校验 6/6。Windows 耗时 3036 ms，Ubuntu 3815 ms（均含 Release 构建）。原表 2,289,545 字节，有序缓存 1,324,531 字节，两端均验证 136,239 个候选一致，损坏检测、重建与原表复验通过。临时下载步骤已删除。

| 环境 | 路径 | 加载 μs 三轮 | 工作集字节三轮 | p50 ns | p95 ns | p99 ns |
| --- | --- | --- | --- | --- | --- | --- |
| Windows | tree | 117286 / 119149 / 117116 | 23760896 / 23535616 / 23769088 | 300 / 400 / 300 | 600 / 700 / 600 | 900 / 900 / 800 |
| Windows | flat | 14717 / 20774 / 14973 | 18075648 / 18128896 / 18112512 | 300 / 300 / 300 | 600 / 700 / 700 | 900 / 1100 / 1000 |
| Ubuntu | tree | 70277 / 67524 / 69949 | 35737600 / 35778560 / 35782656 | 261 / 220 / 211 | 671 / 501 / 610 | 851 / 641 / 771 |
| Ubuntu | flat | 10859 / 11530 / 10576 | 17096704 / 17203200 / 17092608 | 260 / 270 / 260 | 301 / 371 / 300 | 391 / 511 / 320 |

缓存降低了本次加载耗时和工作集。Windows 下 p99 中位数从 900 ns 变为 1000 ns，故不能笼统推断缓存使每次查找更快。保留有序缓存为后续候选，需继续验证实际宿主、损坏回退、格式版本及并发读写后再定型。DICT-08 实机暂缓，DICT-10 尚未批准分发。
