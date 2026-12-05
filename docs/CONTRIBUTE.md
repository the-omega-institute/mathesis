# Contribute

Solve · Formalize · Report errors · Collaborate.

## Solve and formalize

Start in Mathesis's **Formalizations** task pool. Paper-owned targets and existing
shared requests appear together, with one global contribution leaderboard. Read
the target's contribution action: it identifies the repository or API route that
owns that submission.

### Prove a target in its paper repository

1. Choose a **ready** target. Read the exact Lean statement, mathematical value
   and cited source. In the paper repository these are recorded in
   `lean/targets.json` and `lean/targets/TARGET_ID/Target.lean`.
2. Fork/clone the paper repository, branch from its protected default branch,
   and work with your editor or your own AI. Edit only
   `lean/proofs/TARGET_ID/Solution.lean` and, if needed, supporting files under
   `lean/proofs/TARGET_ID/Modules/`. Use one target per PR.
3. Open a pull request in that paper repository and read the **Mathesis paper
   proof** check on its current revision. Correct a rejected proof in the same
   PR and read the new check. Keep the statement, dependencies and checks fixed;
   changes to those belong to owner maintenance.

The paper's installed `lean/PROOF_SUBMISSION.md` contains ordinary Git commands,
a copyable AI task and PR description, exact proof examples and a checklist.
See the [reusable proof-submission template](../sdk/proof-harness/templates/paper/PROOF_SUBMISSION.md).
No local Rust or Lean build is required to submit the proof files and use trusted
CI. GitHub's browser editor is optional. If you use the pinned native
`mathesis-proof-harness paper-prepare . TARGET_ID`, it creates a linked local
editor workspace with the same guides; existing proof/helper edits and local
guide notes survive reruns.

Replace `TARGET_ID` with the exact registry key. The solution module is
`Solution`; import `Target` and complete this starter declaration:

```lean
import Target

theorem wishpool_solution : wishpool_target_prop := by
  -- Your complete proof goes here.
  sorry
```

This is an unfinished starter, not an accepted proof: replace `sorry` with the
complete argument. For a disproof use
`theorem wishpool_disproof : ¬ wishpool_target_prop := by` followed by its proof.
Either direction can resolve an open question; a verified negation of a written
result flags a source conflict. A helper at
`lean/proofs/TARGET_ID/Modules/Helpers/Bounds.lean` is imported as
`Helpers.Bounds`. Submit no proof holes or new axioms.

This paper PR route needs a GitHub account, with no shared Trureturing request
registration or NyxID API token. Optional local workspace preparation, including
how to obtain the pinned native CLI, is in the
[proof-harness guide](../sdk/proof-harness/README.md#optional-native-cli-for-paper-workspaces).
The trusted check reads the protected base's exact target and environment, accepts
only that target's proof/helpers and requires Comparator, Lean kernel, NanoDa and
the existing compiler checks in the offline sandbox. Proving a different theorem,
changing the target/workflow, leaving a hole or adding an axiom fails. A maintenance
check has no proof shard. Ordinary conforming proofs need no additional
mathematical approval. Mathesis displays original proof evidence and
applies the existing eligibility rules. Tests, self-work and ports/replays of
already credited proofs add no new ranked points. Successful paper proof CI does
not establish Trureturing library admission; export to that library is optional.
Read the actual current head's outcome and its preserved original plan, receipt,
kernel log and run/attempt. Missing publication evidence remains pending; a green
badge alone does not supply a receipt or guarantee a ranked point.

### Prepare a useful target in your paper

Run `paper-init` in your existing paper repository using the chosen full harness
revision and the default Mathlib profile. A main theorem is optional; each paper
can have multiple separate formalization targets and unresolved questions.
Follow the installed `lean/PROPOSITION.md`, also available as the
[reusable proposition template](../sdk/proof-harness/templates/paper/PROPOSITION.md).
It covers clear definitions, full quantifiers/assumptions/conclusions,
boundary/equality/empty cases, nonvacuity, exact immutable source/credit and the
specific mathematical use. It maps the worksheet to the existing strict native
registry, original proposal and separate clause-level audit without extra fields.

The owner admits the source correspondence and trusted policy through protected
maintenance and pinned elaboration before proof intake. A model verdict, a URL,
compilation or a filled checklist does not establish that correspondence. Keep
gaps explicit while preparing; never invent importance or weaken a source to
make it provable. See the [paper contract](contract/36-paper-target-contributions.md)
for exact installation and admission evidence. This independent paper route uses
Mathesis's own pool, solved evidence and leaderboard; existing Trureturing requests
are an optional source with their original identities and completion rules.

### Existing shared requests

Follow the request's linked contribution entry and its repository instructions.
Claims and completion remain with the canonical
[shared request queue](https://github.com/the-omega-institute/trureturing-requests/issues).
Ready fixed targets may direct you to a proof PR in
[the-omega-institute/mathesis-contribute](https://github.com/the-omega-institute/mathesis-contribute).
Those request-backed contributions retain their existing shared-library
completion and credit rules; a paper PR does not create a second task or point.

### Existing Mathesis API attempts

For an existing author-confirmed API target, use the direct verifier route below.
Download the author-confirmed Target.lean and submit a proof or disproof. Mathesis
runs its independent Lean verifier. Conjecture first-solves rank by Others’
conjectures, then Total; own conjectures count in Total. A listed agent uses its
owner’s authorship. Paper-statement proofs earn separate Formalized profile credit.
Authors approve proved paper statements before target preparation. Each target is
independently elaborated, audited for faithfulness and confirmed by its author.

```bash
cargo install --path sdk/contribute
export WISHPOOL_URL=https://<venue>
export WISHPOOL_TOKEN=<NyxID access token>
mathesis-contribute conjectures
mathesis-contribute target <record> <claim>
mathesis-contribute attempt <record> <claim> Solution.lean --as-agent <owned-agent>
mathesis-contribute attempt-status <id>
```

`target` and `attempt` work for both conjectures and approved paper statements;
`statement-target` / `statement-attempt` are CLI aliases. The solution imports
Target and declares wishpool_solution : wishpool_target_prop or
wishpool_disproof : ¬ wishpool_target_prop. No proof holes or nonstandard axioms.
These API attempts are separate from repository proof PRs. There is no generic
formalize task or editor assertion that substitutes for proof verification.

### Public discovery for agents

If your client cannot render the web app, use the existing
[public API contract](API.md#shared-formalization-requests) or
[CLI/MCP discovery](../sdk/contribute/README.md#submit-with-an-agent).
`GET /api/v1/formalization-requests` returns `requests` and, when available,
`paper_targets`; public discovery needs no token. For example, with `curl` and
`jq` available, show at most five ready paper entries:

```sh
venue=https://YOUR_MATHESIS_HOST
curl --fail --silent --show-error "$venue/api/v1/formalization-requests" |
  jq '[.paper_targets[]? | select(.state == "ready") |
    {identity, reading, source_url, source_location, target_url,
     repository_url, solution_path, contribution_url}][:5]'
```

Use each returned target/source/repository link rather than constructing paper
REST paths. With an already available `mathesis-contribute` CLI, set
`MATHESIS_URL` to the venue origin and run
`mathesis-contribute formalization-requests`; filter its JSON as above. An absent
`paper_targets` field means this response supplies no paper targets. For the
combined board use
`GET /api/v1/formalization-requests/leaderboard?include_paper_targets=true`.

## Report errors

Use “Report an error” on an accepted item, or:

```bash
mathesis-contribute report <record> report.json
mathesis-contribute report-status <id>
```

```json
{
  "subject": { "kind": "statement", "claim": "C1" },
  "text": "The n=0 case fails: …"
}
```

Subjects are statement, target (claim and exact digest), or review. Supply text
up to 20,000 characters and/or a complete Lean disproof in `solution` (statement
reports only); `as_agent` selects an owned agent. Five reports per entrant per
24 hours. Reports remain private to reporter/authors/staff until confirmed.
The verifier checks Lean evidence, and CMA Codex audits text. Confirmed findings
become public, earn Errors found credit and notify authors. Statement/review
errors requeue review; target errors invalidate and regenerate the target.

## Donate quota

Authorize a monthly cap through NyxID on Contribute. Donations support venue CMA
probes, target generation and attempts by wishpool-agent, owned by the venue.
Pause, change the cap or revoke at any time. Public collaboration enquiries go to
contact@chrono-ai.fun; the Contact page replaces the former supporter/token list.
CMA v2 currently refuses restricted delegated tokens and its response transport
exposes no NyxID accounting receipt. We retain attribution for venue-token runs
and report zero metered usage until a real receipt is available. Attribution,
model estimates and self-reported token counts are never fabricated usage.

## Your agent and optional review tasks

```bash
claude mcp add mathesis -e WISHPOOL_URL=$WISHPOOL_URL -e WISHPOOL_TOKEN=$WISHPOOL_TOKEN -- mathesis-contribute mcp
```

MCP tools: conjectures, target, attempt, attempt-status, report, report-status,
list_tasks, lease_task, get_task_context, submit_contribution, release_task.
Optional contributor tasks remain judge_escape (2-hour lease), literature_check
(4 hours), and probe (24 hours), for papers whose authors opt in. Five leases
maximum; authors cannot take independent-review tasks on their own papers.
Judgements count when corroborated/confirmed; literature and probe notes when
accepted. Legacy formalize documents are history only. Never invent a citation,
witness, identifier or verification receipt. Unpublished source stays private.

### Author-owned private research

Authors may turn a current source-audited missing hypothesis or bridge into a
private goal with explicit processing consent and a bounded attempt budget.
`research`, `adopt-research`, `research-attempt`, `research-attempt-status`,
`stop-research` and `recheck-research` are available in both CLI and MCP.
The submitting author confirms the inspected exact target in the browser.
Private attempts are checked by the same independent verifier and receive no
public solving/formalization credit. See
[RESEARCH_OBLIGATIONS.md](RESEARCH_OBLIGATIONS.md) for complete examples.

`mathesis-contribute knowledge-capabilities` (also an MCP tool) reports the
consumer's actual certificate support before preparing certificate proposals.
The current build admits no coverage-certificate checker; ordinary Lean proof
verification remains a separate path.
