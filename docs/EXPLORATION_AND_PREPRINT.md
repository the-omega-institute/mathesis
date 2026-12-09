# 从一句话探索到公开 preprint

> 2026-12-08 交付状态：本文保留历史需求／设计基线；本分支后续已接入当前 `develop` 并完成代码实现。当前能力、验证范围和限制以[交付与整合说明](RESEARCH_WORKSPACE_DELIVERY_STATUS.md)为准。

需求基线见 [研究服务需求清单](RESEARCH_SERVICE_REQUIREMENTS.md)。本文是候选
方案；其中默认公开策略、具体对象模型和许可/收存建议不能视为用户已逐项确认
的要求。2026-12-04 的 [研究服务实施设计](RESEARCH_SERVICE_PLAN.md) 已依据实际
sshx 六席结论与批准方向补齐任务/预算/发布/协作接缝；后续实现以该设计为入口，
本文保留历史候选。此更新不表示新服务或整轮独立审阅已经完成。

状态：产品与架构提案，2026-12-03。依据用户补充的产品约束编写：
Mathesis 提供持续研究探索与 preprint 服务；平台管理每篇论文对应的公开
GitHub 仓库。本文不声称下述流程已经实现，不修改当前录用 policy、私有稿件
访问规则或现有稿件的公开授权。

原候选检查的源码基于 `e3c4d0a`，研究工作区实现为 `e199fb1`；正式设计已重核
`f582626` 基线。原候选观察的
`Submission` 要求稿件结构与数学陈述，公共 Lean target 仍依赖已录用公开 record；
NyxID 身份模型只投影 subject/name/email/picture，未投影经过验证的 GitHub
provider user id。未在该检出版本发现自动建库适配器。其他并行升级中的自动建库
按既定能力对接，不由本提案重复建一套或改为用户自备私有仓库。

## 1. 服务和研究对象

顶层对象应是 `ResearchProject`。它可以从一句话、图片、语音或链接开始，
没有论文、证明、TeX、PDF 或正式 conjecture 环境也能创建。输入只需作者身份、
想研究的问题以及服务所需的处理授权；其余由第一轮帮助补齐。

| 服务 | 输入 | 交付 | 不应成为前提 |
|---|---|---|---|
| Explore | 一句话/多媒体问题、现有研究资料 | 可追踪的文献、定义澄清、计算、反例、引理与后续问题 | 上传论文、审稿录用、完整正式命题 |
| Preprint | 作者选择的一份可独立阅读的公开版本 | 稳定标识、公开时间、精确内容快照、可引用版本、公开仓库同步 | 通过新颖性/正确性审稿或完成 Lean |
| Review / Verify | 某个明确版本或命题 | 有范围的审阅/验证结论及证据 | 必须先公开探索过程 |

同一项目可以多次调用这些服务。研究暂停、preprint 已发布、审稿尚未完成、
某条引理已被验证可以同时成立。不要用一个 `accepted/not_accepted` 状态统领它们。
现有 `Submission/RefereeFile/Record` 继续表示审稿申请、审阅记录、录用记录；
后续与项目、快照建立关系，不把新服务强塞进既有录用状态机。

## 2. 持续探索的实际闭环

例如作者输入：“我怀疑满足条件 A 的图都有性质 B。”

1. 原句保留为不可覆写的 seed。系统提出可区分的解释、所需定义和缺失条件；
   只对影响研究方向的问题要求澄清，并标明当前采用的假设。
2. 搜索相关文献并记录查询、实际打开的来源、获取时间、匹配/不匹配的假设。
   发现已知或错误仍然交付有用结果，不以未达到发表门槛结束研究。
3. 在固定目标、版本和预算内安排小步任务：查边界情形、运行可复现计算、找反例、
   补一个关键引理、检查现有 Mathlib 定义。保存代码、输入、环境、输出和失败过程。
4. 将结果写入研究图谱：原问题 → 当前解释 → 文献/证据 → 修改后的猜想或子问题。
   每项结论指向支持与反对证据；模型推测、实际计算、人工确认、Lean 验证分别标记。
5. 一轮结束交付“本轮新增了什么、哪些路线无效、剩余障碍、最值得做的下一步”。
   授权持续运行时可在既定总预算内继续，暂停后仍能从已存成果恢复。

每个 run 固定输入快照、问题版本、任务范围、付款身份、总额度、时限和停止条件。
耗尽预算、必要定义不明、外部资料不可得、重复失败或用户停止，都应生成部分成果
与明确停止原因。仅因没有证明成功不能宣称没有进展；模型说“证明了”也不能变成验证回执。

改变核心假设应创建命题的新版本或分支，不偷偷削弱目标。私有项目的外部检索和
第三方模型处理需要与其研究授权一致，记录哪些查询或资料离开平台。平台私有
不等于模型服务商未接收数据，也不构成未经落实的保密承诺。

早期 Lean 应能辅助探索，不能等待论文被录用。具体设计是新增项目内的私有
`TargetSnapshot`：固定命题、语义对应状态、Lean/Mathlib 与输入摘要，继续调用
现有无凭据 verifier；它的回执不进入公共解题积分或已录用论文成果榜。
现有公共 target 路径保持其语义，不通过放宽鉴权绕开 admission。

## 3. Preprint 的承诺与权利边界

服务应承诺“可引用的首发版本、内容存证和贡献溯源”，不能保证“数学想法的独占产权”。
著作权、学术优先权、专利是不同问题：

- 论文表达、图片和代码的权利及许可按具体作品记录；数学事实、方法和一句
  宽泛猜想不会因为平台时间戳而自动成为独占权利。
- 公开版本可以证明某时公开了什么具体内容，不能单凭时间戳认定原创、排除
  更早文献、替作者解决归属争议，或覆盖尚未写出的全部后续推论。
- 技术应用可能涉及专利；公开披露可能影响部分法域的申请条件。涉及专利的
  项目应先处理该事项再公开，不能宣传“发 preprint 即保护专利”。
- 私有收存回执只证明平台收到了某份具体材料，不等同于公开首发或独立第三方
  时间证明。需要更强存证时可引入可验证的独立时间戳/归档服务。

若提供未公开存证，保存规范化内容清单与随机 nonce 的承诺值；短猜想不能只把
裸文本 hash 发到公开 GitHub，否则可能被枚举猜出。不要在仓库名、标题、提交信息、
搜索索引、错误日志或自动 issue 中泄露私有研究。回执的持有人、内容与时间的
证明能力应说明清楚，不包装为新的法律权利。

Preprint 发布流程：

1. 作者选择实际将公开的快照、文件、作者/贡献者、原始来源与逐项许可。
2. 展示最终公开预览，确认作者有发布权、联合作者同意及第三方材料授权。
   模型处理同意、工作区邀请和申请审稿都不能代替这次公开授权。
3. 固化 `PublicationRelease`：稳定 id、版本、内容清单和摘要、公开时间、归属与
   许可、源项目版本、审核/验证状态。一次授权只覆盖这份精确版本。
4. 低限度收存检查处理明显冒名、侵权和不适合发布的内容；不以数学新颖性或
   完整证明作为 preprint 的门槛。单句问题可登记为研究笔记/问题，不能冒称完整论文。
5. 平台公开页和 GitHub 同步到同一个 release。展示可引用版本与变更历史；
   DOI 仅在真实注册成功后出现。平台受理时间、首次公开时间和镜像同步时间分别记录。

撤回保留公开版本的撤回说明、引用关系与更正链。权利/隐私投诉可需要隐藏具体
内容并按适用要求处理；不能承诺从外部 fork、缓存和已下载副本中完全删除。
旧版不能被 force-push 或上传新稿悄悄改写。

## 4. 平台的一篇一公开仓库

公开 repo 是公开研究的协作与归档空间，由 Mathesis 托管；研究内容的权利归属
由作品作者和许可决定，GitHub organization 的所有权不等于作品版权转让。
作者无需自己搭基础设施，应能从网页及已验证 GitHub 身份继续修改研究。

公开仓库的所有分支、commit、PR、issue、Actions 日志和可访问附件都要按公开
处理。`private/` 文件夹、`.gitignore`、关闭 contributions 或设置 CODEOWNERS
都不能在公共仓库内建立保密区域。

因此平台保存尚未公开的研究，GitHub 只接收被明确授权的公开内容。作者确认
preprint 公开后自动创建/绑定其公开 repo。若已有自动建库会在一收到输入时运行，
则必须在尚无公开授权时延迟建库或仅创建不暴露作者、标题、主题的占位；不能
把作者的原始输入直接推送，也不能无授权将后续私有探索结果同步过去。
作者也可明确选择从第一句开始公开探索，此后按其设定的公开规则继续工作。

推荐公开目录（每份文件均来自发布清单，目录不是权限边界）：

```text
README.md                   当前研究、版本与状态
CITATION.cff                 作者、具体版本与稳定引用
LICENSES/                    逐类/逐文件许可
manuscript/                 已发布的论文/研究笔记版本
research/literature/         获授权公开的文献笔记与来源
research/experiments/        已公开可复现计算
research/next-steps/         作者批准的后续问题和探索计划
formalization/              已公开目标、源码、环境和验证回执
provenance/                 发布摘要、贡献归属与修订关系
```

链接与书目信息可以归档；第三方全文、付费 PDF、抓取的页面和受限数据不能因
“系统找到它”就自动再发布。公开文献笔记应注明具体命题的关系、打开过的来源
和核对程度；遵守逐项许可。私密 referee 信件和 staff-only 资料继续留在平台，
若要形成公开研究笔记，必须使用经过授权的公开衍生成果路径。

## 5. 作者编辑与外部贡献

| 权限事项 | 建议默认行为 |
|---|---|
| 谁能读公开仓库 | 所有人；平台不能阻止读取或 fork |
| 谁能直接写 | 平台服务账号与经确认的作者维护者；不因 NyxID 登录就授权 |
| 作者如何在线编辑 | 平台编辑研究版本；公开修改生成 PR/新 release，作者可继续迭代 |
| 谁能合并主线 | 作者维护者及明确指定的协作者；平台保留必要运营/申诉权限 |
| 外部贡献 | 作者可选择接受或不接受提案；即使接受 PR，也没有直接写或自动合并权 |
| 谁能改作者/许可/正式发布版本 | 有相应权利的负责人明确批准，服务端校验；普通代码写权限不等于发布授权 |
| 不开放协作 | 关闭平台提案入口；GitHub 可禁用 Pull requests 或设 Collaborators only，issues/discussions 分设；公开读取/fork 不受该设置撤销 |

2026-12-04 更正：[GitHub 官方 PR 控制](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/enabling-features-for-your-repository/disabling-pull-requests)
支持完全禁 PR 或仅协作者；组织中后者指 Write/Maintain/Admin，不等于平台成员。
实际 API/方案/组织配置待接入验证，不能把产品设置支持写成现网已经生效。

主线与 release/tag 使用 rulesets/branch protection，配置必要检查；作者可自行
合并日常修改，不强制第二人审批。CODEOWNERS 只有配合强制审核规则才产生合并
约束。具体可用规则及 bypass 受 GitHub 方案与组织设置影响，应在自动配置后读取
并验证实际生效状态。禁止自动接受未知
贡献者的修改；运行外部代码的检查器不持有发布/部署密钥。

通过 NyxID 登录 GitHub 的用户可以简化绑定，但需要 NyxID 提供可信的 provider
user id 或另做一次 GitHub 身份绑定。用稳定 GitHub numeric id 与平台 person id
建立绑定；不能用同名用户名或邮箱猜测。平台 GitHub App 持有组织端权限，
核验项目作者后发出 repo 级邀请；不要求作者交出 GitHub 密码或个人全局 token。
无 GitHub 账号也应能通过平台修改，平台提交记录保留其真实贡献归属。

工作区角色、GitHub collaborator 角色、稿件作者名单和版权归属是四种关系。
撤销平台角色时须处理对应 GitHub grant，并记录同步是否成功；不得让陈旧绑定
继续生成新的写操作。已公开阅读权无法撤销，个人既有许可证权利也不能仅靠
移除 collaborator 而收回。

## 6. 原创、贡献和 AI 的归属

原始 seed、命题的实质改进、证明、计算实现、形式化、文献贡献和编辑分别署名。
每项成果保留输入快照、完成者、人/agent 归属、模型使用与证据；公开 Git 提交
归属辅助溯源，但一个 squash merge 的服务账号不是全体研究作者。

“谁先提出问题”和“谁证明结果”可以是不同人，不将发起者自动视为所有未来
成果的唯一作者，也不把每条 PR 自动升级为论文共同作者。发布前由参与者确认
贡献表与论文作者名单。贡献许可应与仓库对应作品的许可一致；不能由 AI 给
第三方代码重新授权，也不能把代理账号自动写成法律意义上的权利人。

平台组织维护、有限托管/展示授权和作者权利保留写入服务条款。研究文本、代码、
数据可用不同许可；公开可读不代表自动采用 MIT/CC-BY，也不应默认做整库版权
转让。归属争议保留事件历史、申诉/处置记录，区分“举报”与“已确认侵权”。

## 7. 数据与执行边界

建议新增的对象：

- `ResearchProject`：原始 seed、多媒体、参与者、可见性与权限。
- `StatementSnapshot / ResearchArtifact`：版本、依赖、来源、归属、证据等级和可见性。
- `ExplorationRun`：输入摘要、目标、预算、付款身份、持久化任务/事件与停止原因。
- `PublicationRelease`：精确发布清单、公开许可与同意记录、首次公开时间、版本关系。
- `RepositoryBinding / SyncIntent`：平台管理的 repo、经过核验的 GitHub 身份与权限、
  预期 head、发布版本、请求幂等键与远端确认。

`ResearchProject` 是主对象；一次论文产生一个公开 repo，项目可产生多篇论文，
每篇论文有多个 release，避免每次模型 run 或稿件修订新建 repo。没有论文的
项目仍可私有探索；若选择公开研究笔记，可有其明确类型的公开发布空间。

数据库保存受授权的研究/发布状态；GitHub 的 PR 和提交是协作事件，认证
webhook 经过摘要与状态校验后才转成平台修订提案，不能直接覆写已发布快照。
两个编辑入口使用同一版本关系，出现并发 head 冲突时生成可审阅冲突而非覆盖。

公开同步只能使用 release 的显式文件清单；不得递归复制工作目录、完整审稿
aggregate 或私有父节点。混有私有资料的衍生成果默认不随公开页同步，必须经过
针对该成果的发布授权。每条同步操作有 durable intent、幂等键、预期 repo/head，
远端超时后先核对再重试，避免重复 repo/release 和意外重放旧授权。

## 8. 下一轮实现和验收

1. **先交付一句话 Explore。** 独立 project 和探索 run，不依赖 `NewPaper`、TeX
   reader 或 admission。首轮确有文献/可复现探索产物和后续计划，能继续、暂停、
   恢复；预算和并发有边界，模型臆造来源不能进入已确认文献。
2. **再交付 preprint release。** 有实际公开预览、版本/归属/许可/同意、可引用页面、
   更正/撤回规则。存在已录用/未录用标签之外的 preprint 状态，不伪造 DOI。
3. **接上已有平台自动建库。** 公开 repo 按精确 release 同步；作者绑定与权限
   可回查、外部贡献走提案、主线受保护。第一篇论文的多次修订共用 repo。
4. **推进研究型 Lean。** 私有项目目标与语义核对复用独立 verifier；回执标明覆盖
   的准确命题与版本，不借公共解题榜倒推正确性或贡献权利。

关键验收：一句话零文件能开工；既有/错误猜想仍有研究产物；模型修改假设有
新版本；不同成员/作者的私有资料不能串入公开 repo/分支/PR/log；发布包与作者
预览摘要相同；GitHub 写入失败恢复不重复公开；外部 PR 不能伪造正式 release；
退出协作不抹去既有贡献；preprint、审稿与验证状态互不冒用。

上一轮 `e199fb1` 的多媒体编辑、资源版本与成员权限可复用。其资源工作区仍然
依赖 submission，导出 ZIP 与用户填写 repo URL 不是上述一体化服务的完成态。
迁移时保留原有稿件/报告/记录的历史与权限，通过 project 关联，不自动公开旧资料。

## Permanent preprint archive contract (D5)

Public author releases and permanent archive authorization are separate. Existing
`mathesis.preprint.v1` manifests, `content_digest`, timestamps, source revisions,
source.md generation and original contributor facts are unchanged. No private
workspace, project membership, repository access or processing permission grants
archive consent. Author manuscript classification is not editorial or mathematical
validation. Accepted papers retain their existing consent and archive gates.

An owner first includes nonempty `kind: manuscript` text resources in a public
release. `POST /api/v1/preprints/{id}/archive/prepare`, with
`{"manuscript_resources":["<resource-uuid>@<version>"]}`, inspects that release
under the existing project read ACL. It returns the exact package, author order,
selection and package digest. Bearer clients may prepare/read; the author must
use a cookie session to `POST /api/v1/preprints/{id}/archive` with a stable
`request_key`, returned `selection`, `release_sha256`, `package_sha256`, exact
`marker: preprint-permanent-archive-2026-12-09`, `self_contained: true`,
`rights_confirmed: true`, and the release `license`. The browser presents all
selected resource versions/credit, rights, file downloads and digests before this
one-way authorization. It does not confirm automatically.

A revision-fenced, separate Mongo `preprint_archives` aggregate saves exact
request, author, server consent time and descriptor. Unique paper identity and CAS
serialize concurrent consent/citation updates and concept lineage. Exact retries
return the saved consent without changing its timestamp/digests; changed requests
or reused keys conflict. The bounded sidecar has an 8 MiB metadata budget; source
and media remain in their existing immutable release/GridFS storage. No release
is rewritten. Only owned/permitted resources with a uniform CC-BY-4.0 or CC0-1.0
license qualify; notes without an explicit manuscript selection, references,
missing/changed media and source plus media above 64 MiB are ineligible.

Anonymous `GET /api/v1/preprints/{id}/archive` returns `null` until authorized,
or if current bytes are ineligible, and 404 for an unknown release. Its exact
wire is Catalog e715f8d3's `mathesis.preprint-archive-input.v1`: `kind: manuscript`,
`release: {id,paper,version,sha256}`, `manuscript: {url,sha256,bytes,license}`,
`media: [{resource,version,file:{url,sha256,bytes,license}}]`,
`consent: {marker,time,release_sha256,package_sha256}`, and nullable `doi` and
`concept_doi`. The package hash uses sorted compact JSON of
`{schema,kind,release,manuscript,media}` only. Original source.md/resource routes
stay stable. Catalog owns packaging/publication through its existing producer;
Core has no GitHub/Zenodo write credentials or mutation path.

The optional HTTPS `WISHPOOL_PREPRINT_ARCHIVE_INDEX_URL` independently consumes
`mathesis.preprint-archive-index.v1`, never the accepted/collected
`WISHPOOL_ARCHIVE_INDEX_URL`. The existing reconciler, bounded HTTP reader and
`ArchiveRegistry` port handle readback. Core rejoins release/paper/version/hash,
package and consent, reconstructs producer metadata and every file identity,
then checks the exact public Zenodo record, DOI/concept identity, published state,
ordered creators, title, description, dates, license, producer keys and every
file name/length/hash, including `release.json` and `mathesis-archive.json`.
Only verified citations enter the set-once sidecar; a second concept or changed
version citation conflicts. Unconfigured, absent or failed readback stays pending.
The CLI/MCP expose `preprint-archive` and `prepare-preprint-archive`; author consent
remains the browser action. The catalog SDK exposes typed `preprints::archive_input`.

This slice does not complete CMA runtime recovery, proposition/result consumption,
Lean4Human delivery or deployment. Live acceptance requires deployment of this
API/worker, Catalog's admitted Core/SDK pin and independent feature switch/index,
existing publisher credentials, a real author-confirmed public manuscript, and
actual registry/index/Core readback. Fixtures/local checks register no DOI and
establish no proof or credit authority.
