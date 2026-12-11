# Useful proposition: owner preparation template

Use this worksheet before opening a target for proof contributions. Complete it
from the actual manuscript, then preserve the proposal and a separate source
audit in `lean/preparation/TARGET_ID/`. The worksheet guides the existing native
schema; it is not an extra registry or an admission receipt. Keep incomplete
targets `preparing` and name the precise missing work.

## Copy and complete for each target

| Item | Required content |
| --- | --- |
| Identity and status | Stable target ID; `written-result` (the source supplies a result) or `open-question` (the source leaves it unresolved). Optional primary theorem; other targets remain separate. |
| Source and credit | Actual repository commit, manuscript member path, SHA-256 of that member's exact bytes, section/theorem/equation locator, authors and prior attribution. Quote the complete statement and the definitions it uses. |
| Definitions and domains | Define every symbol, object, operation and convention. Give each variable's type, range and quantifier, in order. Explain any encoding or equivalent reformulation. |
| Full statement | All parameters, quantifiers, assumptions and the complete conclusion, including every conjunct, direction of an equivalence and equality condition promised by the source. State absent hypotheses explicitly. |
| Boundaries and nonvacuity | Check zero, empty, degenerate and equality cases, as applicable. Give a compatible instance of the hypotheses or a reason the domain is inhabited. Explain why no added premise assumes the desired conclusion. |
| Dependencies and use | Name exact definitions/lemmas and their pins. Identify the source step this target enables, a reusable mathematical operation it supplies, or the precise question it resolves. Explain what proving it adds and what remains outside its scope. |
| Reading and readiness | English and Simplified Chinese statement and value; prerequisites and a source-supported first step. Record actual preparation gaps. Do not invent importance, difficulty scores, novelty or a downstream consumer. |

Use this sentence structure for the statement:

> For every [object with domain and definitions], if [all assumptions], then
> [all conclusions]. At [boundary/equality cases], [exact behavior].

Use this structure for value:

> The source uses this at [exact location] to [specific mathematical step], or
> the result supplies [precise reusable fact / unresolved question]. A checked
> proof contributes [specific formal bridge]. It does not establish [scope limit].

For a general theorem, its mathematical role can supply the value without an
invented application. For a special instance, explain why that instance is
needed. A known theorem can be useful formalization work; do not label it new
mathematics. If an existing admitted proof already covers it, preserve that
evidence and explain the remaining gap instead of creating duplicate credit.

## Put the mathematics in the existing schema

The strict `mathesis.paper-targets.v1` registry rejects unknown fields. Keep the
worksheet's reasoning in the existing fields below; do not paste new fields such
as `importance` or `checklist` into a target. New paper targets need no `request`
number or `request_alias`. Trureturing is an optional pinned dependency/source.

| Native field | Content from the worksheet |
| --- | --- |
| `source` | Exactly `revision`, `path`, `sha256`, `locator`, `authors`, `prior_credit`. The revision is a real full commit in trusted base history. |
| `target_digest` | SHA-256 of the exact UTF-8 `lean/targets/TARGET_ID/Target.lean` bytes, including the final newline. |
| `reading.en`, `reading.zh` | Each has exactly `title`, `statement`, `value`. Include the full readable statement and concrete use. |
| `review` | `source_sha256`, `target_digest`, original `preparer` and separate `reviewer` operation IDs, `domains`, `boundary_cases`, `nonvacuity`, `dependencies`, `correspondence`, `evidence`. |
| `review.correspondence` | Exactly `reviewer`, `source_statement`, `definitions`, `hypotheses`, `conclusion`, `correspondence`, `scope`. Explain the complete source-to-Lean match. |
| `review.evidence` | SHA-256 of the original proposal and audit files (`proposal_sha256`, `audit_sha256`) and the actual admitting `owner_pull_request`. |

`Target.lean` contains permitted Mathlib imports, confirmed definitions and one
closed `def wishpool_target_prop : Prop := ...`. When the source asks the solver
to supply an answer, freeze these two definitions in its place.

```lean
def wishpool_answer_type : Type := ...
def wishpool_answer_spec : wishpool_answer_type → Prop := ...
```

Record the original input domain, the allowed data representation and all its
proof obligations in the proposal and independent review. For an extremum,
check attainability and the bound for every feasible object. For a
classification, check the returned criterion in both directions over the
source's domain. The reviewer must establish that evaluating the proposed
answer will give the reader the requested result. No proof hole or new axiom is
allowed there. Use the checker-pinned environment installed by `paper-init`;
do not copy pins from this document or from a moving dependency branch.

The preserved proposal uses `mathesis.paper-target-proposal.v1` with
`repository`, `target_id`, `source_digest`, the exact `source` and `kind`, original
`producer_operation`, `target` (`state: preparing`, `lean`, `target_digest`), the
registry's complete `environment`, `sources`, `clauses`, `reading`, and
`review_scope`. The scope is the native `review` object with `evidence` omitted.
The proposal reading uses `en` and `zh`, each with `title`, `statement`, `motivation`,
`credit`, `contribution`; these are intentionally different from registry readings.

For each source clause, copy this object and substitute exact excerpts and Lean
fragments. The source key is a simple `.tex`, `.txt` or `.md` transport name;
`source.path` remains the actual manuscript member path. The sole source entry's
`sha256` binds the complete original member, not just this excerpt.

```json
{
  "id": "full-statement",
  "source": "manuscript.tex",
  "excerpt": "COPY THE EXACT COMPLETE SOURCE CLAUSE",
  "lean_fragment": "COPY THE CORRESPONDING EXACT LEAN FRAGMENT"
}
```

The separate auditor preserves `mathesis.paper-target-audit.v1` with
`repository`, `target_id`, `source_digest`, `proposal_digest`, original
`reviewer_operation`, `disposition`, `omitted_source_clauses`,
`source_completeness_argument`, and one `clauses` row for every proposal clause:

```json
{
  "clause": "full-statement",
  "verdict": "gap",
  "quantifiers": "EXPLAIN all domains and quantifiers and their exact order.",
  "definitions": "EXPLAIN each source definition and its Lean interpretation.",
  "hypotheses": "EXPLAIN every source premise and any absent assumptions.",
  "conclusion": "EXPLAIN every conclusion and both directions when required.",
  "boundary_cases": "EXPLAIN zero, empty, degenerate and equality cases.",
  "nonvacuity": "GIVE a compatible instance or argument excluding vacuity.",
  "dependencies": "IDENTIFY the exact admitted premises and their scope.",
  "scope_and_credit": "EXPLAIN source attribution, equivalence and limitations."
}
```

These are fill-in objects, not valid evidence. A `supported` audit requires every
row to say `matches`, no omitted clauses, and substantive complete-source
reasoning. Otherwise use `revise`, list omissions and retain the target as
preparing. The proposal digest covers the native pretty-serialized proposal
with its trailing newline; evidence hashes cover the actual saved file bytes.
Never normalize or rewrite an original packet to manufacture a matching digest.

## Worked source correspondence and refusal examples

The harness's existing synthetic `tests/fixtures/paper/source.md` says:

> The written-result case states that adding zero on the right leaves every natural number unchanged.

Its `add-zero.lean` encodes `∀ n : Nat, n + 0 = n`. The domain is every natural
number; zero and addition have their usual meanings; there are no extra
hypotheses. The full conclusion is equality for arbitrary `n`, including `0`.
The domain is inhabited by `0`, so there is no empty-domain shortcut. Its limited
use is eliminating a zero summand in later expressions; formalizing this sample
teaches the contribution route and supplies no new research result or credit.
中文：对每个自然数 n，n + 0 = n，包括 n = 0；该等式可用于消去零加数。
这只是流程示例，不是待解决研究问题，也不产生贡献积分。

Replacing this target by `True`, `False → True`, `∃ n : Nat, n + 0 = n`, or
`∀ n : Nat, 0 < n → n + 0 = n` fails source correspondence: respectively the
mathematics, compatible premises, universal quantifier, or zero case is lost.
Rehashing all files or compiling such a replacement cannot repair that loss.

## Independent admission checklist

- [ ] Open the real immutable manuscript member. Compare the whole requested
  statement and definitions, not just a matching quotation or a model summary.
- [ ] A separate audit operation explains every clause, boundary and dependency;
  the owner checks that reasoning, the source's concrete use and the claimed scope.
- [ ] Preserve the exact original proposal/audit and operation identities. Different
  operation strings alone do not authenticate an independent reviewer or an owner.
- [ ] The protected owner maintenance PR admits the exact source, target, profile
  and packets. The provider's actual merge/account/permissions establish owner
  admission; `owner_pull_request` is never a fabricated receipt.
- [ ] Run the existing pinned closed-Prop elaboration and preserve its original
  default-branch run/attempt, `elaboration.json` and `admission.json`. Mathesis
  discovery also verifies the published manuscript edition and named member.
- [ ] Open proof intake only after those checks. A `ready` label, URL, model
  approval, elaboration or this checklist alone cannot establish source fidelity.

Owner admission happens for the target and trusted policy. Ordinary conforming
proof PRs then follow [the proof-submission standard](PROOF_SUBMISSION.md)
automatically, without another mathematical-importance or source-approval gate.
