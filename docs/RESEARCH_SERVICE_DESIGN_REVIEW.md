# 研究服务设计审阅记录

## 当前聚合：2026-12-09，三席设计审阅已完成

caller 在文档实施工作席终态之后派发了三位新的隔离 reviewer，三席均返回
`approve`，没有 blocking findings。按实际 review truth table，结果为
`done with advisory surfaced`；它只批准本轮有源码依据的设计交付，不批准持久
workspace runtime、生产隔离、DOI 或 L4H 端到端链路。下节中的 pending 表是实施
工作席交付时的阶段记录，保留当时事实，以本节实际聚合为准。

| 审阅席 | 实际完成载体 / flight | 结论与范围 | opaque 原结果/诊断引用 |
|---|---|---|---|
| architecture | isolated-token-subagent `/root/workspace_sshx_review_architecture` | approve；单一权威、版本/权限、capture-before-cleanup、普通 review 兼容 | `agent:///root/workspace_sshx_review_architecture/final` |
| quality | codex-cli fallback `6b195a26e7e2b7b832c95358` | approve；老师/own-AI 行为、重试/并发/撤权、公开/DOI/credit 边界 | `/Users/lexa/.sshx/6b195a26e7e2b7b832c95358/attempt-1/result.json`；`worker.stdout.log` 仅诊断 |
| tests | codex-cli `6b1959984d8a2d8cccaa718a` | approve；实际文档检查、源码 pin、D1–D7 可证伪性与未执行 runtime 的标注 | `/Users/lexa/.sshx/6b1959984d8a2d8cccaa718a/attempt-1/result.json`；`worker.stdout.log` 仅诊断 |

三席审查的是文档实施终态的 SHA-256：plan
`29998c20fa6f41d59540fbeb41f6be412db1f29e9a40cc499ac3c407dc7195b5`，status
`beee33133c6ce7508ee186f0a38b4e957f025d97b7954d4af7a6692b7503ba1b`，review
`854d9db8594af1d5802490029c0a1daac5ca1ba24992e4716bc0f49d6ff6d37d`。
审查后 caller 只追加本次真实结论，并将三份文档的 review 状态从 pending 更新为
已完成；上述摘要不冒充包含这次记录更新的最终文件摘要。

独立 tests 席实际重跑 `git diff --check`、候选摘要与文件集合、本地链接/anchor、
历史需求保全检查：42 个 local link occurrences、4 个 anchored links、24 条原始
plan R/C 行与 5 条 grouped status 行不变，需求清单文件逐字节不变；历史正文保留。
其初次 whole-file-suffix 检查假设过严，改为比较保留标题后的原正文后通过；这是
checker 假设修正，不是候选内容失败。它另外实际打开了 bounded pinned 官方源码。
这些检查都没有执行未来 runtime 场景。

非阻塞建议保留为后续 D2/D4 的实施输入：历史抽查用固定边界用例或记录随机种子；
租户隔离除不同 provider principals，还要覆盖**不同 Mathesis owner/project 共用
同一个平台执行 principal**，在分别绑定的 live/restored 环境中验证项目成员及
agent/path 绑定，防止 provider 自身的 ACL 掩盖 Mathesis 漏检。这些建议细化已定
不变量，没有建立当前存在泄漏或需要新增权限系统的事实。

本轮使用实际本地 `sshx/SKILL.md`，SHA-256 为
`95cd70530808f96bb2e9ba248db068e465824cc0f7f98d458820dba3079675b9`。
派发前已完成非变更的 Codex CLI/Oracle capability check，并机械随机分配席位。
quality 原分配为 oracle `6b19599866ae6629df71a5ff`，runner 终态为
`NOT_COMPLETE / BROKER_ERROR`，固定 retry allowance 为 0；保留原分配记录，按
同角色规则回退至未试过且可用的 codex-cli，没有伪造 Oracle 审阅结论。thinking
的真实 Oracle 结果仍是上文表中的独立调用。未声称跨模型多样性、sterile priors
或统计独立；caller 只消费 compact conclusions，没有打开诊断日志正文。

方向 gate 为 `continue`：目标/授权未改变，兼容提议已落实，剩余是 caller 的真实
审阅记录与已授权 PR 保存。完整 harness 没有肯定声明需要本 skill 终止审计的
宿主持续目标机制，termination gate 因而不适用；不据此推断宿主机制不存在。
后续运行实现仍按 D1–D7 交付，不因三席 approve 而自动公开、注册 DOI、授予权限
或部署。Git 提交/远端分支与 PR 是此次文档保存的实际证据，不预填未来运行回执。

## 本轮实施阶段快照：2026-12-09，当时 review 尚待执行

本轮对象为 Mathesis #261 / Catalog #213 的私有持续 workspace **设计增量**，见
[实施设计 §13–§19](RESEARCH_SERVICE_PLAN.md#workspace-delta) 与
[当前交付状态](RESEARCH_WORKSPACE_DELIVERY_STATUS.md)。该增量明确覆盖旧文中的
adapter 未知、公开默认待定和新增项目 proof-engine 建议；下方 2026-12-04 的
三席 approve 与 2026-12-08 的代码状态均不构成本轮新 review 或 runtime 验收。
原 R01–R12/C01–C12 与历史 review 事实保持原样。

本轮 GoalArtifact 的 S1–S4 分别要求 tool-pinned 平台事实、统一权威/版本/恢复模型、
Rust 候选判断和最小实施/可证伪验收；不同于历史 S1–S6。Goal 与 caller 汇总的
tool evidence 位于 `/private/tmp/mathesis-workspace-logic-20261209/goal.json` 和
`/private/tmp/mathesis-workspace-logic-20261209/evidence.md`，本工作席已读取。
不将这些临时文件承诺为永久记录；可实施结论、pin、限制与验收保存在上述三份文档中。

### 已收到的实际 thinking 结果

以下为 caller 在派发时提供的 terminal compact outcomes，作为本轮获准设计输入；
本工作席没有打开 worker diagnostic log、同轮 peer 输出或完整 transcript。

| 席位 | caller 提供的 flight / task | 实际结论 |
|---|---|---|
| teleology | `6b1950b236bdb03bcae13a4c` | revise |
| parsimony | `6b1950b20275a928fd37b448` | revise |
| natural-ownership | `6b1950b2745b92bd0d5f787b` | revise |
| worth | `6b1950b2f1e871bdbfa2991a` | propose |
| fidelity | 真实 oracle `6b1950ac58d3b159b892f17d`；`broker-task:d38c2cc5-e8f7-4f6f-8c86-433d1a9f986b`；观测模型 `chatgpt-6-pro` | revise |
| proportional-containment | isolated `/root/workspace_sshx_containment` | revise |

caller 已按兼容提议收敛为这次文档增量并批准一个委派 implementation assignment，
不是让工作席重新召集 thinking。当前实施 flight 为 `6b195548086edd3e9c4299e1`，
仅更新既有 plan/status/review，有限 allowance 为一次文档 assignment、最多两次
因缺少授权工作/检查产生的 terminal handoff；不扩张目标或 host 权限。

这些记录证明有实际分席和上述 caller 报告的结果，**不声称跨模型多样性或 sterile
priors**；单个 oracle model 字段也不能证明席位间模型不同。Codex 是
repo-prior-exposed，oracle 是 external-prior-exposed（账户先验未知/不可控），
isolated agent 的调用者/仓库先验并非无先验。原 opaque diagnostic pointers
继续只作指针，不读取、摘要或用于新一轮独立判决。

### 本轮实施证据与尚待审阅的差额

新设计采用私有上下文贡献、Mongo/GridFS 文件/分页历史、run/snapshot/context 分离、
原命令键与 CAS/lease/授权代际、CMA capture-before-cleanup、同 repo 版本/DOI lineage
及 Mathesis preparation→L4H proof/credit 的边界。源码事实与官方资料 pin 在 plan §14，
最小序列 D1–D7 在 §19；它们要求的 runtime 检查全部标为未执行。
Casbin/Mongo 适配未证实、summerst 身份/Chrono 采用未确认、公开 preprint archive
eligibility/consent 与结果回流缺口均显式保留；不因库/adapter 存在声称运行正确。

文档实施的本地检查范围是：相对链接/明确 anchors、历史 R/C 行字节不变、
仅三份既有文档发生变更及 `git diff --check`。实际命令结果由该 implementation
envelope 返回给 caller；本记录不预填未来 review verdict，不将文档检查替代 CI、
Mongo、CMA 文件恢复/租户隔离、普通 review cleanup 回归、Zenodo 或 L4H 验收。

| 新 review 席 | 当前状态 | 有界检查重点 / GoalArtifact |
|---|---|---|
| architecture | **pending，尚未派发/完成本轮 review** | S2/S3：单一权威、Layer2/provider/lease 边界、capture-before-cleanup 与旧 review 兼容，是否重复现有 Catalog/CMA/L4H 能力 |
| quality | **pending，尚未派发/完成本轮 review** | S1/S2/S4：一句话/own-AI 权限、重复/并发/撤权、真实恢复范围、私有选择公开、archive eligibility 与 credit 归属是否一致 |
| tests | **pending，尚未派发/完成本轮 review** | S1–S4：源码 pin/工具失败/候选判断、D1–D7 可证伪性、文档链接/历史行检查与未执行 runtime 验收是否准确 |

caller 才能记录三位新 reviewer 的真实 flights、原 verdict/envelope 与聚合；当前没有
本轮 approve、review truth-table exit 或 GoalArtifact 已满足声明。完整 prompt-level
transcript 的外部指针为 `/private/tmp/mathesis-workspace-logic-20261209/transcript.json`，
本工作席未打开。新 review、授权 PR 保存/冲突整合及必要的后续 gate 都仍归 caller；
本次没有 Git commit/push、外部服务执行/发布/DOI/grant 或部署。

## 历史轮：2026-12-04 及 2026-12-08 状态提示

以下原始记录只适用于其注明的设计与源码基线。

> 2026-12-08 交付状态：本文保留历史需求／设计基线；本分支后续已接入当前 `develop` 并完成代码实现。当前能力、验证范围和限制以[交付与整合说明](RESEARCH_WORKSPACE_DELIVERY_STATUS.md)为准。

2026-12-04。交付对象是 [研究服务实施设计](RESEARCH_SERVICE_PLAN.md) 及五份关联
Markdown 更新，运行源码基线为 `f58262619743956aa202201e5e7740dd74c70949`。
本记录由主编排者聚合实际工作席的 compact conclusions；没有读取诊断日志正文，
不以设计审阅通过表示 Explore、preprint、GitHub 联动已实现或上线。

## 方法与实际执行

- 用户明确要求先列需求，再用 sshx 设计，并指出 formal thinking / consensus-rnd。
- `sshx` 正式来源为 [ChronoAIProject/consensus-rnd](https://github.com/ChronoAIProject/consensus-rnd/blob/451eee00c3212a0f419dc4dc33d642735ec1b10c/skills/sshx/SKILL.md)，
  本次固定检出 `451eee00c3212a0f419dc4dc33d642735ec1b10c`。没有把它当作 shell 命令或远程终端。
- formal-thinking-and-answer 的源码观察路径用于区分用户要求、源码事实、建议及未知，
  未为产品设计生成装饰性数学证明，也没有把相邻仓库的数学发布规则移植到 Mathesis。
- GoalArtifact 在派席前写入；worker mode、隔离输入、随机角色分配、flight、真实终态和
  envelope/sentinel 按 skill 记录。Codex 使用官方 runner，独立 agent 使用新上下文。
- 六个设计席分别覆盖目的、精简、事实、自然归属、权限范围和成本价值，实际终态均为
  `propose`。主编排者按兼容结论收敛到 Project/Run/Release 的最小领域增量，并批准一个
  文档实施工作席；未委派新服务运行实现。

| 已完成设计席 | 实际载体 | flight / 终态来源 |
|---|---|---|
| teleology | codex-cli | `6b124eedf07c07bd75efeba6` / runner COMPLETE + worker envelope/sentinel |
| parsimony | codex-cli | `6b124eed3c25b8b575edb0f9` / 同上 |
| fidelity | codex-cli | `6b124eeda87ed8ada1fb3685` / 同上 |
| proportional-containment | codex-cli | `6b124eed802283082e1c98ce` / 同上 |
| natural-ownership | codex-cli 回退 | `6b124f0c1a01cf42899fe56b` / 同上 |
| worth | isolated-token-subagent | `/root/sshx_worth` / agent terminal final envelope |
| 文档实施 | codex-cli | `6b12524ea8a1d2875e42f437` / runner COMPLETE + worker envelope/sentinel |

原 natural-ownership 分配为 nyxid-oracle。官方 broker runner 对
`6b124ee972a6f83bf2007c79` 返回 NOT_COMPLETE / BROKER_UNAVAILABLE，直接诊断为
NyxID session expired；固定 retry allowance 为 0，按同角色规则回退至可用 Codex。
审阅 quality 的原 oracle 分配也依据本轮已知不可用状态回退，没有重新抽签或伪造
Oracle 结论。Heca 没有本轮 opt-in 或暴露工具，因此未调用。

这里存在真实隔离工作席，但**没有达到原定的跨模型多样性**。Codex 的仓库先验、
agent 的调用者/仓库先验及 provider 的未知先验均披露，不声称上下文无先验或统计独立。
长任务仅使用宿主会话与官方 runner，没有以 shell 脱离后台；自然归属席在 719 秒
正常返回，后续宿主检查发现已无该 Codex 进程，未终止任何进程。

## 独立审阅结果

实施工作席终态后，三个新审阅席获得相同需求与实际文档，不获得同轮其他审阅结果。

| 审阅席 | 载体 / flight | 结论 | 检查范围 |
|---|---|---|---|
| architecture | codex-cli / `6b125563bb0e20bc4a95fa75` | approve | 生命周期/权威、既有设施接缝、版本/同步/恢复、旧资源单写迁移；S2–S5、R01–R12、C06/C09/C12 |
| quality | codex-cli 回退 / `6b1255633e330a61053395b4` | approve | 一句话到续研、单作者可用性、独立发布、贡献/权利/公开/费用边界；S1–S6 及对应 R/C |
| tests | isolated-token-subagent / `/root/sshx_review_tests` | approve | 实际文档检查、全部追踪、局部源码事实、状态/API/例子与阶段验收一致性；S5/S6 |

三席均无 blocking findings 或 advisories。依 skill review truth table，聚合结果为
`done with advisory surfaced`，本轮没有需要修复后重审的批次。该结论只适用于此次
设计交付，不认证后续实现或整个产品目标完成。harness 未声明需要本 skill 终止审计的
宿主持续目标机制，因此未另外运行 termination gate，也未推断该机制存在或不存在。

各席实际核对的结果包括：

- 恰好六份 Markdown：新增主设计和五份关联修改；无运行源码/测试修改。
- 主设计 262 行；44 个本地 Markdown 链接目标存在。
- R01–R12、C01–C12、S1–S6 共 30 项各有独立追踪与验收映射；与基线比较，
  原 24 项 R/C 需求表逐行不变。检查同时阅读语义，不以编号齐全代替覆盖证明。
- `git diff --check`、换行/行尾、章节/API/状态/示例一致性检查通过。
- 实读代表性源码，确认 SubmissionId 队列、enqueue attempts 行为、CMA admission、
  资源修订/容量、公共 target gate、独立 verifier 请求、NyxID 身份投影和 review-only；
  不将本地未定位 repo adapter 当成平台缺少用户确认的能力。
- 旧“等待 sshx 地址”状态已更正。GitHub PR 可禁用或仅协作者的更正依据
  [官方页面](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/enabling-features-for-your-repository/disabling-pull-requests)：
  主编排者直接 GET 为 HTTP200，并核对正文；组织/API/方案实际配置仍需接入验证。

没有运行新服务、模型业务链、Mongo、Lean 或生产验收；文档检查不替代上述验证。
真实 adapter/provider 投影、计量/取消、检索能力，以及建议政策是否采纳，仍按主设计
P0–P3 对应的接入验收和产品决策处理，不构成“需求不够，无法继续设计”。

## 追溯与后续

本地完整 prompt-level GoalArtifact、随机分配、flight、返回结论及聚合记录位于
`/private/tmp/mathesis-sshx-design-20261204/transcript.json`，worker envelope、sentinel
与 opaque 诊断指针在其 `runs/` 下；agent 原始 final envelope 保留在相应 agent 会话。
这些临时文件不承诺永久保存。本记录和主设计保留评审来源、实质结论与限制，
不把原始过程日志复制进项目或用于新一轮独立判决。

下一阶段交付范围为主设计 P0/P1 的真实研究纵切；P2 接通独立 preprint 与现有公开
repo，P3 完成作者/外部协作及存量接入。日常工程方法由实施者解决；公开默认、
预算付款和许可/署名政策以有依据的推荐供用户选择，不再提出例行启动问卷。
