# 研究服务设计审阅记录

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
