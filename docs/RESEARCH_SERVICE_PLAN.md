# Mathesis 研究服务实施设计

> 2026-12-08 交付状态：本文保留历史需求／设计基线；本分支后续已接入当前 `develop` 并完成代码实现。当前能力、验证范围和限制以[交付与整合说明](RESEARCH_WORKSPACE_DELIVERY_STATUS.md)为准。

2026-12-04；基线 `f58262619743956aa202201e5e7740dd74c70949`。本文交付设计，未实现 Explore、preprint 或 GitHub 集成。
需求以 [R01–R12 / C01–C12](RESEARCH_SERVICE_REQUIREMENTS.md) 为准；[前案](EXPLORATION_AND_PREPRINT.md) 保留候选与历史语义，本文作为后续实现入口。
**事实**指本席核对的源码或已提供的结论；**建议**是待产品采纳的默认；**待核验**（ASSUMED-UNVERIFIED）是接入验收项，不冒充现网能力证明。

## 1. 用户现在得到什么，还缺什么

已有：投稿内的私有研究工作区、成员权限、追加资料版本、多媒体附件与猜想改稿；Oracle/CMA 持久任务、Mongo/GridFS、NyxID、review-only 和独立 Lean verifier 都可复用。
未有：零文件研究项目入口、实际持续探索的运行闭环、独立可引用 preprint，以及本分支可核查的自动建库/作者授权/双入口同步接头。
平台“一篇论文自动一个公开 repo”是用户确认的产品能力；本地未定位适配器只是集成证据缺口，不能改成要求作者自建私有仓库。

问题源头是生命周期混用：资料挂在 `Submission`，任务主键依赖 `SubmissionId`，公共形式化目标依赖录用记录。加一个输入框或导出 ZIP 无法让研究独立运行。
实际难点在于让研究任务可靠续跑且不重复消费、让可变协作与不可变发布对应同一版本、让作者身份与 GitHub 权限可信关联，以及把私有材料与公开包分开。
最小方案是 **Project 管研究，Run 管有界推进，Release 管精确公开**；投稿、审阅、验证按选定版本关联。沿用三层与现有设施，不拆新部署、不另造队列或验证器。
下一步按第 9 节纵切实施：先让一句话产生可核查成果，再把独立发布与既有公开 repo 接成闭环，最后完成双入口协作及存量接入。

`sshx` 已定位为思考 skill，非 shell/远程终端服务；不再等待用户提供连接地址。当前设计依据六个已完成的独立工作席结论与 meta-judge 的 implement 决定；本席未进行后续独立审阅，不把文档落盘当作整轮审阅完成。

## 2. 源码接缝与设计依据

下表路径均相对本仓库；行号对应上述基线。只列改变实现方案的事实。

| 证据 | 已核对的现状 | 实现增量 |
|---|---|---|
| F1 | [model/paper.rs](../api/crates/layer2-core/src/model/paper.rs):276 的 `Submission.research`；[app/papers.rs](../api/crates/layer2-core/src/app/papers.rs):184 的 typed 输入转 TeX 后读取 source/claims | 独立 Project 入口不调用 `NewPaper`/TeX reader；需要投稿时才选择稿件快照 |
| F2 | [model/research.rs](../api/crates/layer2-core/src/model/research.rs):41、68 与 [app/research.rs](../api/crates/layer2-core/src/app/research.rs):145、259 已有成员、归属、修订栅栏；保存末尾只持久化，历史限 500 修订/2 MB | 复用规则与预览；新成果按版本分页存储，保存与启动 Run 分开 |
| F3 | [ports.rs](../api/crates/layer2-core/src/ports.rs):183、214、220；[store/jobs.rs](../api/crates/mathesis/src/store/jobs.rs):21、52；[review/worker.rs](../api/crates/mathesis/src/review/worker.rs):195、347 已有 lease、重试、reconciler，但队列/键绑定 `SubmissionId` | 扩任务主体、入队键、worker 分流和恢复扫描；不能只加一个 JobKind 或伪造投稿 ID |
| F4 | [app/cma.rs](../api/crates/layer2-core/src/app/cma.rs):133 的 admission 读取投稿/RefereeFile；[model/cma.rs](../api/crates/layer2-core/src/model/cma.rs):114、194 已有 payer、binding generation、attempt | 抽取共用远端进度/付款绑定机制，增加研究 admission 与预算记录，保留旧路径 |
| F5 | [app/solving.rs](../api/crates/layer2-core/src/app/solving.rs):76、319 的公开录用 gate；[app/deposits.rs](../api/crates/layer2-core/src/app/deposits.rs):167 复用同一 target；[model/solving.rs](../api/crates/layer2-core/src/model/solving.rs):46 与 [verifier](../api/crates/verifier/src/lib.rs):49 协议只需模块、target/digest、toolchain、solution | 新增项目内 TargetSnapshot/权限入口，复用 preflight 与独立 verifier，不放宽公共 target |
| F6 | [model/person.rs](../api/crates/layer2-core/src/model/person.rs):49 与 [auth/nyxid.rs](../api/crates/mathesis/src/auth/nyxid.rs):278 仅投影 subject/name/email/picture；[Research.tsx](../web/src/pages/Research.tsx):261 说明 repo URL 不授予权限 | 补可信 GitHub 数字 ID 绑定及适配契约；在 api/crates、web/src、sdk、.github 的限定搜索未定位建库实现 |
| F7 | [app/referee.rs](../api/crates/layer2-core/src/app/referee.rs):752 的 review-only 不 apply_decision；[CLAUDE.md](../CLAUDE.md) §3–6、§13 规定分层、Mongo 权威、录用与积分、私密报告 | 精确版本关联服务，旧公开积分仍只由原 attempt→verifier 路径产生 |

六席输入是本任务提供的 prior-stage compact conclusions；未打开下列 opaque log_ref，也未读同轮 peer 材料。它们支持对象边界，不证明模型多样性、先验无污染、服务性能或上线状态。

| 已完成席位 | 本文采用的实质结论 | opaque log_ref（仅保留指针） |
|---|---|---|
| teleology | 研究是主体；首轮必须实际检索、查形式化资源并保存产物 | `/private/tmp/mathesis-sshx-design-20261204/runs/6b124eedf07c07bd75efeba6/attempt-1/worker.stdout.log` |
| parsimony | 最小 Project/Run/Release；扩任务主体，未知远端结果不盲重提 | `/private/tmp/mathesis-sshx-design-20261204/runs/6b124eed3c25b8b575edb0f9/attempt-1/worker.stdout.log` |
| fidelity | 已确认能力、源码事实、建议、未知分别呈现；估算不冒充实收 | `/private/tmp/mathesis-sshx-design-20261204/runs/6b124eeda87ed8ada1fb3685/attempt-1/worker.stdout.log` |
| proportional-containment | 日常修改不设第二审批人；权限仅限项目/动作，PR 可关闭或限协作者 | `/private/tmp/mathesis-sshx-design-20261204/runs/6b124eed802283082e1c98ce/attempt-1/worker.stdout.log` |
| natural-ownership | 平台持研究/发布权威，GitHub 持真实 commit/grant；迁移后只写一个 owner | `/private/tmp/mathesis-sshx-design-20261204/runs/6b124f0c1a01cf42899fe56b/attempt-1/worker.stdout.log` |
| worth | 生命周期增量值得；无需重写执行设施或以前置 DOI/全治理换取研究入口 | `agent://sshx-mathesis-design/worth` |

skill 源为 [consensus-rnd/skills/sshx](https://github.com/ChronoAIProject/consensus-rnd/blob/451eee00c3212a0f419dc4dc33d642735ec1b10c/skills/sshx/SKILL.md)，本席核对本地检出 SHA 为 `451eee00c3212a0f419dc4dc33d642735ec1b10c`。
formal-thinking 是相邻推理技能；本设计采用事实/假设/建议分离的源码观察，不生成装饰性 Lean 证明。载体调度与审阅记录归主编排者；本席是 `codex-cli` 文档工作席、repo-prior-exposed，提供者先验未知，不重新派席。
meta-judge 已批准文档实施、统一阶段次序，并提供官方 PR 控制页面的 HTTP200 核验；worth 席的官方网页 DNS 失败仍是该席限制，不追溯改成其已核验。

## 3. 对象、版本与权威

关系为 `Project → Snapshot/ArtifactVersion → Run → 新 ArtifactVersion`；项目可关联多篇 `Paper`，一篇多个 `Release`，一个平台管理的公开 repo。Paper 是稳定论文身份，不等于 accepted `Record`，也不随 run 或版本重建。

| 最小持久对象 | 必要字段/不变量 | 权威与存储 |
|---|---|---|
| ResearchProject | id、seed 引用、current_snapshot、revision、owner/成员、处理授权、持续运行授权、关联论文/投稿 | Layer2 决定权限；Mongo header 做 CAS，资料不无限内嵌 |
| ArtifactVersion / Snapshot | 稳定 artifact_id+revision；kind、parents、blob/hash、来源/查询/访问时间、actor/agent owner、run/step、可见/处理范围、证据/语义状态、rights；Snapshot 固定选定版本清单和摘要 | Mongo 保存不可变版本与关系，GridFS 存媒体/大产物；来源边不自动授予读取权限 |
| ExplorationRun | id、input_snapshot/digest、goal、payer/binding_generation、budget_authorization、deadline、并发、checkpoint、step/attempt/remote id、状态/原因 | Run header CAS；有限 step 进度与待办持久化，长历史分页；只有当前 lease 可结算步骤 |
| Paper / PublicationRelease | paper_id、project_id；release_id、version、manifest/digest、源快照、作者/贡献/许可/授权、状态、received/public_at、supersedes | Layer2 发布命令固化内容；发布后不可覆写，状态/处置追加记录 |
| RepositoryBinding / SyncIntent | paper_id 唯一→repo numeric id/installation；期望配置及最近观测；release 或公开修订摘要、expected_head、授权代际、幂等键、remote receipt | 平台存意图与回执，GitHub 持实际 head/权限；观测缓存不供另一入口任意编辑 |

`revision` 是乐观并发序号，digest 标识确切字节/规范化清单，Git SHA 标识远端提交；三者不互相替代。Snapshot 记录依赖，但公开页只展开公开 manifest，不能沿父节点读出私有输入。
Project ACL 延用 viewer/contributor/editor：读共享资料、改自己资料、改全部资料分开；owner 管成员。稿件作者、项目角色、GitHub Write、发布负责人、权利人分别记录，editor 不自动获发布权或私密 referee 访问权。
Run 仅获所选 Snapshot 的处理范围；成员/staff 可见性、向模型/检索商发送内容、公众可见性分别授权。旧同意记录不得被解释成新处理/付款/公开授权。
Layer1/SDK/MCP/网页仅投影同一 Layer2 命令；Layer3 接检索/模型/工具，binary 组合 Mongo、worker、NyxID 与 sealed 凭据。复用共用能力，不让 Layer2 做 I/O。

只扩 Submission 会继续强迫研究先投稿；把 GitHub 当全部研究主库会混淆私有阶段与公开可变头。选择独立生命周期的最小增量；不用图数据库、全事件溯源或第二套账单/身份系统。

## 4. 一句话与实际研究闭环

统一研究页只需一句话和必要的处理授权，支持公式及可选附件；复用账号设置，建议运营提供有界首轮，不做日常启动问卷。未授权外部处理仍可保存/编辑，只停相应外部步骤。
建议新探索默认平台私有，另提供明确的“从现在公开研究”；公开默认归产品决定。输入页说明处理方与范围，检索仅发送获准且必要的查询，不自动把所有附件交给外部提供者。
媒体复用 GridFS、鉴权下载与被动预览；每个附件记录其与问题的关系，分别标记已存储/可预览/OCR/转写/视频理解的实际状态。首期保证保存与可支持的预览，理解功能只在真实接入时启用。

第一轮按可执行的最小研究动作交付，而非仅输出“正在探索”：

1. 原句存 seed q1，给出采用的定义、假设和可区分解释；仅对会改变路线的歧义请求作者澄清。
2. 实际检索并打开相关文献，保存查询、定位、访问时间、取得的范围及适用/不符假设；只命中摘要或打不开就如此标明。提供者可观察到的 fetch/tool 回执与模型自报 opened 分开。
3. 检索固定 Lean/Mathlib revision 的定义、引理及已有 formalization，保存路径/声明、匹配范围和确切缺口；查不到也是结果，不能编造可调用定理名。
4. 选预算内一项动作：边界例、反例计算、子引理、重述或可复现形式化尝试；保存输入/代码、环境、输出/失败和依赖。未执行的建议不能标成计算结果。
5. 产物写回项目：本轮新增证据、无效路线、当前障碍、下一步；下一轮选择旧成果版本继续。已知结果或反例都可构成有效推进，无须达到录用门槛。

示例验收输入：“有限连通简单图都可二染色吗？”零文件直接启动；应找到并核查相关定义/来源，检查三角形或奇环路线，报告问题不成立的依据及形式化线索/缺口。
该例只是后续验收场景，本次没有执行检索或证明。若作者改成“有限树”，生成 q2，旧计算仍归 q1；q2 可引用旧文献，不能把旧回执移成新命题的证明。
每项成果分别展示模型推测、来源核查、实际计算、人工语义确认、独立 verifier 回执；它们是不同证据维度，不折成一个“可信分数”。

私有形式化在研究期接入：TargetSnapshot 固定自然语言问题版本、形式命题、语义对应状态、modules、目标 digest、Lean/Mathlib/toolchain。生成/编译 target 不等于证明。
沿用 deposit 来源/许可、preflight 与 verifier 请求及回执校验；补项目 ACL、目标解析和研究 attempt 归属。目标提出者或其指定的研究负责人确认语义；未确认时仅说明“此形式命题通过”，确认后才声称对应作者目标；回执固定 solution/target 摘要、工具链、axioms 与结果。
手动验证请求也创建有界验证 Run，绑定该 TargetSnapshot 与付款/额度；已有探索中的验证用原 Run 的 step，不另造执行主体。
研究 attempt 不进入公共积分；需要公共认可时按原公开目标/attempt 规则另行提交。公共 Accepted/Public admission 与原数学正确性/积分 authority 均不变。

## 5. 持久运行、恢复与成本

| Run 状态 | 进入/离开条件 | 用户可见结果 |
|---|---|---|
| queued → running | 输入、处理授权、payer 与额度通过；worker 获 lease | 固定目标与本轮额度，步骤进度 |
| running → paused | 请求暂停、额度/时限到界、需澄清、无进展、远端结果未知 | stop_reason、部分成果、在途/待核费用、可续条件 |
| paused → queued | 在原授权剩余额度内 resume；目标不变 | 继续 checkpoint/原 remote id；不重获预算 |
| queued/running/paused → stopped | 作者停止或对应授权被撤销 | 停止派新任务，保存部分成果；在途取消/收尾状态 |
| running → completed / failed | 达本轮目标或已无待办 / 有限重试耗尽且未恢复 | 成果/失败与下一步；completed 不表示定理成立 |

暂停/停止响应即禁止派生新调用；不能取消的在途任务仍需观测、保存回执和结算，界面不谎报已中断。停止为终态，续做建新 Run 并引用成果；resume 不修改 input_snapshot，核心假设变更必须新版本/新 Run。
研究授权可允许多轮自动续跑，但绑定总额度、截止时间、任务上限、无进展条件；每轮耗尽或重复失败交部分成果并暂停，不自行续费。建议每项目并发 1，跨 Run 共享授权余额，单次 retry 不重置额度。

任务主体增量为 `WorkSubject = Submission | ResearchRun | PublicationSync`，分别沿用旧任务或引用固定研究输入/SyncIntent；PublicationSync 覆盖 Release、公开草稿和 grant 同步。扩 `ReviewJob/LeasedJob/ReviewQueue`、Mongo 键、kind/lane 映射和 reconciler；旧无 subject 文档按 Submission 解码并保留旧键及旧 ID 含义。
worker 在原 cleanup、投稿加载和 CMA admission 前按 subject 分流；原 public VerifyAttempt 及其他旧分支保持语义。研究处理器复用 Oracle/CMA 持久远端进度、lease/heartbeat/重试和 sealed 凭据，不能直接调用仍依赖 RefereeFile 的投稿 admission。
先在 Run header 的一次 CAS 中保存 step 操作键、预留请求与 pending intent；按同键在预算记录完成原子预留并将回执写回 Run 后才允许外部调用，不假定 Mongo 多文档事务。reconciler 扫描未完成意图补预留/入队，入队成功不清除唯一恢复依据，完成时才结清。
现有 `enqueue` 会重置非 leased job 的 attempts；研究/同步补队只补缺失任务，不反复重置排队任务。有限重试余额持久化在所属 step/SyncIntent，reconciler 不重派终态失败，避免沿用旧 enqueue 造成无界重试。
每次远端调用绑定 `(run,step,attempt)` 幂等键，取得 remote id 后持久化；重启先查询原任务。调用成功但落库前崩溃时，按提供者查询/幂等能力恢复；两者皆无则暂停为 outcome_unknown，不盲重提收费任务。
步骤产物按操作键去重，以 input_digest、Run revision、lease token 防陈旧写入；旧结果可作为旧目标历史保存，不能推动当前目标或再次结算。失 lease 不再派任务，按现有恢复机制接管，不能宣称端到端 exactly-once。

沿用 payer/owner/binding_generation 与现有 sealed custody，研究 admission 新增明确预算授权，不能沿用旧审稿自动 fallback 去消费另一付款方或捐赠者额度。
授权余额在同一预算记录原子预留；每 step 用稳定键记预留/结算/释放，Run checkpoint 与账务以同键幂等对账，崩溃扫描补齐。余额同时扣除已确认消耗与未决预留，未知实耗不能当零释放。
只有既有可信 NyxID usage receipt 按原机制计入 metered usage；模型/客户端估计、自报用量和待核费用单列，不能相加充作实收，不新增收费权。
若提供者缺可靠价格上界，产品只能承诺任务数/调用数/并发/时限及可执行的 token 上限，不能声称严格货币封顶；保守预留不足就不派发。在途取消、计量和价格上界是 P0/P1 接入验收项。

## 6. 独立 preprint、归属与公开边界

发布不依赖录用、新颖性审稿或 Lean。建议 preprint 至少是可独立阅读的稿件；问题登记/研究笔记用明确类型收存，一句话可登记问题而不包装成完整论文。
发布负责人与 owner 可是同一人；日常编辑无需管理员或第二人批准。负责人确认发布权、作者名单及共同作者同意；实质署名/许可变更或已发生争议再向相关人确认，不增常设审批委员会。

发布状态为 `draft → public → withdrawn`，必要处置可追加 `hidden`；更正创建新版本并指向 supersedes。撤回/隐藏不覆写原 manifest，公开服务依最新处置决定可见内容。
流程：选择文件/版本与作品类型 → 生成最终可读预览、贡献表、逐项许可与 manifest 摘要 → 发布负责人授权该精确摘要 → 原子固化 Release 及同步意图、激活公开页 → 既有适配器 ensure/sync repo。
所选 blob 与渲染稿先备妥，授权后内容有变须重新预览；发布命令使用 revision/幂等键，未知写结果先查询。发布只做权利/基本可读性等最低收存检查，不把模型审阅伪装成发布许可。
平台给稳定 paper URL 与 `/preprints/{paper_id}/v{n}` 版本 URL；received_at 是收存时间，first_public_at 是公开读取状态激活的服务器记录，GitHub mirror_at 由成功回执确认，三个时间分别显示。
公开页先成功而 GitHub 失败时显示“已公开，仓库同步待恢复”，不得重写首次公开时间或假报 repo 成功；P2 整体验收仍必须接通自动公开 repo。DOI/独立时间戳/外部归档只在真实接入成功后显示，非首期前提。

贡献记录区分提出问题、改进猜想、证明、计算、形式化、文献和编辑，保留 person、agent/owner、来源和版本。论文作者表由负责人确认，PR/commit 数、服务账号或模型输出不自动决定共同作者或作品权利。
文本/代码/数据逐类或逐文件记许可与授权依据；建议文本可选 CC BY 4.0、代码 MIT/Apache-2.0，数据按来源，均为候选而非已批准默认，不自动整库授权/转让。
书目、链接与自写笔记优先归档；第三方全文、代码、数据只在允许再发布时入公开包，未知授权只留允许的引用。平台托管权不等于 organization 拥有作品版权；私密审稿信/staff-only 数据不随 Release 导出。

平台承诺记录收到/公开了什么、何时、哪个版本与贡献来源；私有回执不是公开首发，也不是独立第三方时间证明。hash/commit 不裁定世界首发、原创、独占数学想法、版权归属或专利效力。
有专利诉求时在公开动作前说明公开可能影响申请条件，由权利人按适用情况决定时机，私有研究可继续。若后接私有承诺服务，不把短猜想裸 hash 放公开 repo；该服务不是本期依赖。
更正发 v2，v1 保留引用与变更关系；撤回留说明，权利/隐私投诉可按适用流程隐藏正文并保留允许的最低元数据。投诉与确认结论分开记录；退出停止任务/后续同步、撤 grant，保留历史贡献。
公开 fork、缓存、下载及已授许可不能承诺追回；已公开内容也不能靠后来改私有或删除分支恢复保密。

## 7. 平台公开 repo、作者维护与双入口

开工先对接并行适配器，而非新建建库服务。需核对其 paper key/installation、公开触发、repo 唯一性、身份/grant、读取 head、幂等及失败回执；本分支未定位，不推断能力不存在。
建议首次授权公开时 ensure/bind repo，无私有题目的公开占位；若既有能力更早触发，应对齐触发与授权边界。作者可选从第一句公开或持续公开指定成果类别/期限，超范围才新增决定；产品采纳前不能作为批准事实。
一个 paper 的各版本/更正共用一个 repo。公开目录建议为 README、CITATION.cff、manuscript/、research/（文献笔记/实验/下一步）、formalization/、provenance/ 与 LICENSES/；每个文件来自授权清单。
所有公开标题、repo 名、branch、commit、PR、issue、Actions 日志和附件均按公开处理；无公共仓库内的私密目录。不得递归同步 workspace、审稿 aggregate 或私有父快照。

身份通过 NyxID 的可信 issuer/provider 数字 ID 投影，或在已登录 person 的会话中另做一次 GitHub 绑定核验。存 person↔GitHub numeric id/验证来源，不按 name/email/login 猜测；login 改名不换授权主体，重新绑定需处理旧 grant。
平台经既有适配器保留管理能力；建议使用 repo 范围 GitHub App token，复用已有凭据托管，不另造认证服务。作者无需提供密码/个人全局 token；建议作者获 repo 级 Write，网页也可代提交，未绑定 GitHub 不阻止维护，并保存真实贡献 person 归属。

| 动作 | 建议控制与真实边界 |
|---|---|
| 读取/clone/fork | 公开可读；关贡献不撤销读取或外部副本 |
| 作者日常改稿 | 网页或 Git 分支修改；作者可自行合并自己的修改，必要检查与版本比较即可，不强制第二人/CODEOWNERS 审批 |
| 外部贡献 | 默认作为提案供维护者选择，无直接写/自动合并/自动署名或积分；可关闭平台提案入口 |
| GitHub PR 入口 | 可禁用 Pull requests，或设 Collaborators only，也可开放；组织中该协作者范围为 Write/Maintain/Admin，不等于 Mathesis 项目成员；issues/discussions 分设 |
| 主线/tag | rulesets/branch protection 约束覆盖/force-push 与必要检查；CODEOWNERS 单独不是强制审核，管理员/bypass 与实际方案限制须回读 |
| 正式 Release | 独立发布权限授权精确 manifest；Git merge/tag/Write 不自动产生平台发布或改写旧 Release |
| 成员撤权 | 平台立即阻止对应新写操作；持久化远端 revoke，记录 pending/confirmed/failed，未确认时显示 GitHub 仍可能可写 |

PR 控制依据任务提供的 [GitHub 官方页面](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/enabling-features-for-your-repository/disabling-pull-requests) HTTP200：支持完全禁 PR 或仅限协作者。实际组织/API/方案的配置与生效待集成回读，失败不显示“已关闭”。

双入口使用同一 Layer2 修订命令：平台私有编辑只改项目；获持续公开授权的网页编辑产生公开草稿修订及 SyncIntent。GitHub 验签 webhook 按 delivery id 去重，核对 repo id，回读固定 commit 后导入带 base_snapshot/base_head 的修订提案。
不信任 PR 文本中的署名、目标或“已验证”标签；核对事件 actor 身份，保留外部贡献来源。只将选定文件映射成资源，私有源材料不因公开提案反向开放；外部代码执行沿用无凭据的受限工具路径。
Binding 保存平台公开草稿 revision↔Git SHA 的对应；任一入口提交须比较平台 revision 与远端 expected_head。陈旧提案返回冲突，保留两侧内容供作者合并；merge 后更新草稿映射，Release 仍固定旧清单。
并行模型产物仍归各自输入版本，经选择加入草稿；不会与网页/Git 修改争夺 current_snapshot，也不自动发布。GitHub 已经公开的手工修改不能再被平台称为“私有草稿”。

适配器最小契约：`ensure_repository(paper_id, key)`、`read(repo_id, head/settings/grants)`、`apply_manifest(expected_head, digest, key)`、`grant/revoke(github_id, role, generation, key)`；已有等价能力直接复用。
Release、公开草稿或 Binding 各在自己的 header CAS 中保存对应待同步意图，按稳定操作键投影为 SyncIntent；Binding 对 paper_id 唯一，reconciler 补派。SyncIntent 带操作类型、源版本、expected_head、manifest/目标权限、授权代际和幂等键；不是所有同步都依赖 Release。
执行前重查对应源状态和授权代际，撤回/隐藏先使旧发布意图失效；公开草稿检查其持续公开授权，grant 检查最新期望权限，防止旧队列重新公开隐藏正文或恢复已撤权限。
跨平台没有瞬时原子提交：已在途同步可能先完成，随后按最新处置补偿同步并显示远端残留/待处理状态，不承诺即时撤回或消除历史。
超时先读 repo/head 或按操作键查回执，再决定是否重试；已经完成只补回执，head 不符转冲突，无查询/幂等保障则 pending/unknown。不能覆盖更新的 head 或重复建库；GitHub 的真实状态以远端查询为准。
Grant 存 desired 与 observed/confirmed_at，邀请尚未接受也不是授权完成。撤权失败持续显示待处理并有界重试/运营入口，不把本地删成员当远端已撤权；退出/撤回不能抹除 Git 历史与外部副本。

## 8. 最小接口与旧数据兼容

以下是拟新增契约，均未实现；统一 `/api/v1` 前缀，鉴权及 404 隐藏规则在 Layer2，不让前端自行拼授权。

| 命令/查询 | 关键输入与返回 |
|---|---|
| `POST /research-projects`；`GET/PATCH /research-projects/{id}` | seed、可选附件/处理范围；修订需 expected_revision，返回 Snapshot 与可操作权限 |
| `POST/GET /research-projects/{id}/artifacts` | kind、parents、来源/rights、blob；编辑需 expected artifact revision；历史分页 |
| `POST /research-projects/{id}/runs`；`GET /research-runs/{id}` | input_snapshot、goal、已有 budget_authorization；返回进度、成果、费用与原因 |
| `POST /research-runs/{id}/{pause,resume,stop}` | expected_revision、命令键；不重置额度，返回在途状态 |
| `POST /research-projects/{id}/targets`；`POST /research-targets/{id}/{confirm,attempts}` | 精确目标、确认者/语义状态、expected_revision、digest/toolchain、模块/solution；返回私有回执归属 |
| `POST /research-projects/{id}/papers`；`POST /papers/{id}/releases` | 稳定论文身份；选定快照/清单，返回 draft 预览及摘要 |
| `POST /publication-releases/{id}/{publish,withdraw}`；公开版本 GET | expected_revision、manifest_digest、发布授权/原因、命令键；返回版本 URL 和同步状态 |
| GitHub 绑定/配置/提案导入、`GET /papers/{id}/repository` | 复用现有适配器命令，Layer2 验权；返回真实 grant、head、PR 设置和同步/冲突状态 |

所有可重试创建/外部动作使用 actor+命令键幂等，同键异内容返回冲突；普通编辑用 expected_revision。HTTP 409 携带当前版本供合并，异步受理返回可查询 ID，失败不丢已有成果。
无需迁移即能用旧 Submission；原稿件、ReviewOnly、RefereeFile、Record、public attempt/积分继续原路径。新增对象不重编号录用记录，也不自动改变旧数据公开状态、处理同意或 payer。
项目发起 Review/投稿时，选定 source 快照后显式调用原流程，保留原格式/陈述确认及同意要求；仅浏览项目或发布 preprint 不触发审稿与录用。
存量先用 `(submission_id, source_version, claims_revision, digest)` 只读关联项目；Project 成员不能沿链接读取原私密稿件/报告。资源若显式迁入，保留 creator/editor/版本与映射，复制到共享区本身需原权限及分享决定。
迁移命令按旧 revision CAS 标记新 owner 后单写 Project，旧入口转向新命令/保留只读历史；不得双端分别改同份资源。失败保留原 owner，幂等重试；新项目不照搬旧内嵌 500/2 MB 历史上限。
已有公开 repo 按真实 paper/repo id 显式关联，不按标题猜测、不重复创建；repo URL 只是线索，须核验归属与授权清单。旧公开不能推导后续全部资料自动公开。

## 9. 分阶段纵切及可证伪验收

下表是后续实施/检查计划，本次未运行服务、模型、Mongo 或 Lean；旧测试数量不作为这些新能力的验证。

| 阶段 | 代码范围、依赖与交付 | 验收（A 编号供追踪） |
|---|---|---|
| P0 接缝核对，与 P1 并行 | 核对现有 GitHub adapter 的触发/幂等/grant 契约、NyxID provider id、检索/Mathlib 工具与计量/取消能力；定稿最小 contract/OpenAPI 变更 | A0：逐项拿到真实接头或明确 unavailable/限制；不因 repo 适配未就绪阻止私有探索；发布闭环验收前必须接通 |
| P1 一句话真实推进 | Layer2 Project/版本/Run/研究 Target 与 admission；Layer1/SDK/网页；Layer3 检索/工具；binary Mongo/worker 扩主体，复用旧 queue/Oracle/CMA/verifier | A1：零文件示例产生实际打开来源、固定 Mathlib 线索/缺口、至少一项执行/可复用研究产物和下一步；媒体实际能力准确；不是空容器/状态演示 |
| P1 恢复与私有验证 | 与上述同批交付，不等录用；目标/语义确认和回执分列，预算跨 run 约束 | A2：补假设成 q2、续轮引用 q1 成果；杀 worker/丢 lease/丢回执/入队失败可恢复，无盲重提或重获预算；暂停耗尽保留部分成果与未知费用。A3：私有精确 target→同一 verifier 回执，错误 digest/工具链不计通过，公共积分无变化 |
| P2 preprint + 自动 repo 闭环 | Layer2 Release/公开投影、binary 持久 SyncIntent，接并行建库 adapter；前端预览/贡献/许可/版本页；依赖 P0 的真实 repo 契约 | A4：未录用稿可发 v1，预览摘要等于发布包，v2 更正不改 v1，撤回/隐藏保留引用。A5：同篇两版同一平台公开 repo；超时查回/重放不重复建库，镜像失败与首次公开时间区分 |
| P3 作者维护、贡献与兼容 | NyxID/GitHub 绑定、grant/webhook、双入口修订/冲突 UI，旧资源显式单写迁移；补齐 contract/OpenAPI/SDK | A6：无 GitHub 也能网页改；可信作者获 repo 权限，可自合并，外部 PR 不自动合并/发布/署名；三种 PR 设置回读。A7：双入口并发保留双方、旧同步不覆盖新 head，撤权失败可见。A8：旧 ACL/review-only/录用/积分和费用授权不变 |

各纵切都检查 A9：未授权 seed/附件/报告不进公开包、名称、分支、PR 或日志，外部查询只用授权范围；A10：来源、实际执行、语义确认、独立证明与发布/录用状态可区分。
验证以真实适配器契约检查、领域/存储故障恢复测试和代表性端到端用户路径为准；实施时才写有行为意义的测试。本次不编写镜像文案的测试，也不声称硬货币上限或绝对防旁路配置已验证。
每阶段可停用新入口/派发而保留快照与回执，旧服务继续；已公开版本无法靠回滚部署撤销公开，须走更正/撤回/隐藏。若最小闭环仍要求伪造投稿、改录用阈值、复制 verifier，或 run 只产泛泛摘要，即否证本方案的复用/充分性假设，应重新裁定接缝。

## 10. 待产品决定与核验范围

下列均为建议，用户未批准：默认私有并可显式持续公开；首次公开建/绑 repo；有限首轮额度、总预算内续跑；作者 Write+自行合并，外部贡献提案制；分作品许可与负责人确认作者表。
备选默认公开会增加提前披露成本；更早建库需避免泄露并衔接公开授权；全由平台代提交减少 GitHub 权限配置却降低作者直接维护便利；开放 PR、仅协作者、禁 PR 在协作与打扰之间取舍；运营补贴或作者付款各需明确额度来源。
产品一次形成默认、可修改选项与服务条款，不把上述政策变成每日问卷；付款、公开范围、许可/署名不能由工程代批。独立时间戳、DOI、OCR/转写/视频理解可后接并如实标能力，不是阻止研究的前置。
待核验项是 adapter 代码/生产契约、provider 数字 ID 投影、组织/API/方案配置、计量/取消及检索工具可用性；分别由相应集成实现者验收。现有来源足够作设计，不需新一轮泛化研究；法律个案、数学结论、生产吞吐与效益尚无验证。

## 11. 需求与验收追踪

R/C 的具体默认仍是建议。下表每项均在设计中给出机制和验收，阶段暂缓不删除需求。

| 条目 | 设计段落/能力 | 阶段与验收 |
|---|---|---|
| R01 | §3–4 独立 seed/Project，零文件入口 | P1 / A1 |
| R02 | §4–5 版本成果复用、总预算内多轮、恢复 | P1 / A2 |
| R03 | §4 实际检索/打开来源、比较适用假设 | P1 / A1、A10 |
| R04 | §4 固定形式化资源检索、私有 Target/verifier | P1 / A1、A3 |
| R05 | §4 同入口媒体存储/预览/处理状态 | P1 / A1、A9 |
| R06 | §3、7–8 作者编辑、修订栅栏、双入口 | P1、P3 / A2、A6–A8 |
| R07 | §3–4、8 输入/产物/稿件/服务的精确版本关联 | P1–P3 / A2、A8、A10 |
| R08 | §6 独立可引用发布、归属与首发能力边界 | P2 / A4、A10 |
| R09 | §7 平台既有一篇一公开 repo、版本共库 | P2 / A0、A5 |
| R10 | §7 稳定身份、作者 Write、网页代提交 | P3 / A6、A7 |
| R11 | §7 写/提案/合并/PR 开关/发布分权 | P3 / A6、A7 |
| R12 | §3–4、6–7 成果持久归档、授权公开清单 | P1–P2 / A1、A4、A9 |
| C01 | §4、6–7 私有/持续公开授权及全部公开载体 | 各阶段 / A4、A9 |
| C02 | §6 收存/首次公开/镜像时间，权利与专利边界 | P2 / A4、A10 |
| C03 | §3、6–7 贡献表、作者确认、角色与权利分离 | P2–P3 / A4、A6 |
| C04 | §3–4、6 逐项来源/许可与第三方再发布限制 | P1–P2 / A1、A4、A9 |
| C05 | §7 读/fork、Write/merge、PR 控制及撤权 | P3 / A6、A7 |
| C06 | §3–4、6、8 研究/审稿/发布/验证独立 | P1–P3 / A3、A4、A8、A10 |
| C07 | §5 固定 payer、预留/实收、停止/恢复/部分成果 | P1 / A2 |
| C08 | §4–5、6 证据维度、目标变更与精确回执 | P1–P2 / A2、A3、A10 |
| C09 | §3、5、7–8 revision/digest/head、意图/恢复/冲突 | P1–P3 / A2、A5、A7 |
| C10 | §6–8 更正/撤回/隐藏、退出/撤权和外部副本 | P2–P3 / A4、A7 |
| C11 | §3–4、6–7 ACL、处理范围、最小查询/公开清单 | 各阶段 / A9 |
| C12 | §2、5、8 单写迁移、旧语义/授权兼容 | P1–P3 / A8 |
| S1 | §1–2 当前实现/缺口/源头/难点/下一步及 sshx 更正 | 本文事实核对；非新服务完成 |
| S2 | §3–5 一句话到实际研究、有界持续运行与关联 | P1 / A1–A3 |
| S3 | §6 独立 preprint、版本/权利/归属/更正 | P2 / A4 |
| S4 | §7 稳定身份、作者维护、外部提案与双入口 | P2–P3 / A5–A7 |
| S5 | §2–3、5、8–11 最小状态/接口/迁移与逐项验收 | 本文设计；实现验证按 A0–A10 |
| S6 | §2、12 保留真实先前结论/opaque refs 与限制 | 本席交付；后续独立审阅由主编排者记录 |

## 12. 有界参考与交付核查

以下官方参考由先前席位或任务提供查阅结论，本席未新做网络核验；只借鉴对应实践，不推导生产设置、数学或法律保证。

- [arXiv replace](https://info.arxiv.org/help/replace.html) / [withdraw](https://info.arxiv.org/help/withdraw.html)：可引用版本链与撤回说明。
- [W3C PROV overview](https://www.w3.org/TR/prov-overview/) / [CRediT](https://credit.niso.org/)：成果—活动—参与者关联与贡献角色；不引入整套 RDF/强制角色表。
- [GitHub repository roles](https://docs.github.com/en/organizations/managing-user-access-to-your-organizations-repositories/managing-repository-roles/repository-roles-for-an-organization)、[branch protection](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-protected-branches/about-protected-branches)、[webhooks](https://docs.github.com/en/webhooks/using-webhooks/best-practices-for-using-webhooks)：角色、可选保护、验签与去重；PR 开关见 §7。
- [WIPO patent FAQ](https://www.wipo.int/en/web/patents/faq_patents)：公开披露与申请条件的关系需按适用情况判断。

本次仅文档：核对基线及 F1–F7，修正入口/PR 过期说明，检查修改文档的本地链接、R/C/S 逐项映射、行数与 whitespace；不跑服务测试、不读 log_ref 正文、不访问凭据/私稿、不提交/推送/发 PR 或部署。
检查结果及改动文件由本席 completion conclusion 如实报告；后续 review triplet 的结论与主编排者完整 carrier/fallback 记录仍须单独保留，不能用本文的六席摘要替代。
