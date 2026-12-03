# Paper content and formalization pipeline

This guide describes the Mathesis-owned downstream architecture at source
`2286d7e` (2026-12-01). Paper repositories own their exact mathematical targets
and proof contributions; Mathesis combines them with existing shared requests
in one task pool and contribution leaderboard. New paper targets need neither
shared-request registration nor shared-library admission. Existing request-backed
contributions retain [§35's contract](contract/35-fixed-target-contributions.md);
paper-owned contributions follow [§36](contract/36-paper-target-contributions.md).

The publisher collects and publishes eligible public papers without another
model review. Material discovery, readers and native content controls use the
existing catalog/template interfaces. Mathesis-owned orchestration, state,
provider integration, recovery, validation and publication controls are Rust;
entry points delegate to those controls. Lean, TeX, the published books renderer
and media tools remain external tools. The serial local Codex runner and native
CMA bootstrap share the catalog's
[execution contract](https://github.com/the-omega-institute/mathesis-catalog/blob/main/docs/SERIAL_CONTENT.md).
Implemented interfaces do not establish completion of every paper's content or
automatic reconciliation of upstream results with paper claims.

## What readers see

Use the full paper title in lists, README headings, citation metadata and GitHub
repository descriptions. Keep the DOI-based repository address stable; authors
and readers should not have to read its identifier to recognize a paper. Papers
without a DOI retain their durable mapping when a DOI is later assigned. Titles
can change without moving repositories or breaking links.

A paper page offers the original paper and citation, bilingual readable story,
slides, video and appropriate interactive illustrations. The story assumes school
algebra and no university mathematics: introduce the question with concrete
objects, explain specialist ideas before naming them, and preserve the result's
actual assumptions and limits. Show only built
materials of that exact public version. Academic slides are currently Beamer
PDF plus source; editable PowerPoint is not an implemented export. Short
plain-language sidecars and the story are the same explanatory product, not
separate short and long generation tasks. Reuse a faithful complete exact-version
sidecar; expand it in the paper's authored editions only where necessary for
readability or missing explanation, without requesting a duplicate story job.
When no sidecar exists, author the same explanation directly from the frozen
manuscript. Preserve authorship and credit in derived materials. Video is a
required planned content product; its absence stays pending and does not block
publication or display of an otherwise eligible public paper and its existing
materials.

## Ownership

| Component | Responsibility |
|---|---|
| Mathesis | Public paper/version identity and visibility; global pool, evidence consumption, deduplication and eligible credit projection |
| A paper repository and its owner | Frozen manuscript/citation, story/media sources, statement-to-theory mapping, exact target/source/environment admission, proof workspace and original CI evidence |
| Mathesis Rust proof harness | Trusted planning, independent checking, contributor preparation and durable original receipts for both contribution routes |
| Published books template | Renderer, visual/media contracts, build commands and caches |
| `the-omega-institute/mathesis-catalog` | Public inventory, stable repository mapping, deterministic publication, work plans and paper-target evidence discovery |
| `trureturing-requests` | Canonical shared-request identities, claims, discussions and library-completion history; optional for new paper targets |
| `mathesis-papers/trureturing` | Optional workspace for a named collaboration; no mandatory staging merge or permanent sync/CI service |
| Mathlib / trureturing | Pinned formal mathematics, declarations and published validation evidence |
| `the-omega-institute/mathesis-contribute` | Retained protected intake for request-backed fixed targets under §35 |
| `the-omega-institute/mathesis-formalization` | Read-only public projection of the combined pool, original evidence and credit |

## Content production

1. Freeze the public paper version, manuscript hashes, authors, citation and
   statement inventory. Private reviews, tokens and deployment configuration are
   excluded from content inputs.
2. Reuse an authored book if present. Otherwise create it using the installed
   Mathesis adapter. Read the original manuscript and public explanation; do not
   substitute an abstract for a self-contained story.
3. Establish the question, result, mechanism, examples, significance and precise
   limits in the two languages. Review mathematical correspondence and sources.
4. Derive seminar slides and narrated video from that story through the installed
   upstream skills and tools. Add interaction only when manipulating a parameter,
   example or mathematical object teaches something the story or a static figure
   cannot convey as clearly. Record the reason for including or omitting it;
   prose mathematics does not require an interactive illustration. Commit sources;
   keep rendered media and run records outside the committed paper tree.
5. Run the complete paper/template checks and relevant builds. Video acceptance
   requires an actual playable MP4, not a successful build that skipped films.
   Review captions/narration, readability and mathematical scope.
6. Publish checked artifacts, then discover their exact-version manifest and
   read back links/files. Main-site material discovery must also be enabled;
   successful GitHub Pages publication alone does not update the API deployment.

The mechanical publisher does not invoke models. Inspect existing content before
admitting any CMA task. Content units are per paper/version/source fingerprint;
media also depends on the story source. Retry only missing/failed units. A
provider failure is an operational retry, never a publication rejection or a
claim that the mathematics is open. One credential-free local inspection is:

```sh
scripts/catalog-control plan-content --repository /path/to/paper-repo \
  --site /path/to/built-site --output /outside/paper-repo/content-plan.json
```

Run this from `the-omega-institute/mathesis-catalog` with its admitted native
`mathesis-catalog-control` binary already built at `target/release/` or selected
by `MATHESIS_CATALOG_CONTROL_BINARY`. `--repository` and `--output` are required;
the output must be outside the paper repository. `--site` is optional and checks
the built site's `mathesis-materials.json` and advertised files when supplied.
The planner checks frozen file hashes,
version/repository identity and advertised built formats. Its deterministic
unit keys are handoff inputs for the serial runner; the planner does not call CMA, execute
uploaded manuscript code or make semantic mathematical judgments. `built` means
content output exists, never that a proof is independently verified. Template
changes and formalization-pin changes require their own revalidation even when
no content generation is needed.

## One global pool, two contribution routes

The `/formalizations` entry retains the dependency graph, open tasks,
leaderboard and learning views. Open a target, read its exact mathematics,
significance and prerequisites, then follow its repository proof action. The
API, `GET /api/v1/formalization-requests`, retains `requests` and includes
`paper_targets` when available. Use
`GET /api/v1/formalization-requests/leaderboard?period=all&include_paper_targets=true`
for combined standings; the default request-only response remains compatible
with older clients. Exact-version paper readers expose their targets too.
Source-bound priority guidance explains useful work and prerequisites; it grants
neither target admission nor proof credit.

### Paper-owned targets: ordinary participation

External authors use their own paper repository; Mathesis notes use their
existing paper repositories. One protected `lean/targets.json` registry
(`mathesis.paper-targets.v1`) supports an optional primary theorem and multiple
named targets. Each is either a written result awaiting formalization or an
unresolved question admitting a proof or disproof. The primary designation is
presentation metadata, not a different verification rule.

1. Open a ready target and follow its paper-repository contribution link. Fork
   that repository and edit `lean/proofs/<id>/Solution.lean` and, if needed,
   `lean/proofs/<id>/Modules/**/*.lean`. Submit one target per proof PR.
2. Import `Target` and prove `wishpool_solution : wishpool_target_prop`, or
   `wishpool_disproof : ¬ wishpool_target_prop`. Local Lean installation is
   optional; the protected **Mathesis paper proof** CI checks the exact target.
   A checked negation of a written result is a source conflict for investigation,
   rather than ordinary formalization credit.
3. Read the actual CI outcome and original receipt. After target/policy admission,
   conforming proofs obtain verification evidence and eligible global credit
   automatically when that evidence is validated and consumed. There is no
   repeated mathematical approval per proof or required shared-library merge.
   With `auto_merge` enabled, the publisher may squash-merge an eligible PR only
   after GitHub confirms the required check and all configured gates pass.

The owner installs the existing Rust harness with `paper-init` and can offer
`paper-prepare` for local editing. The default pinned Lean/Mathlib profile is
independent of Trureturing and the shared queue. An optional pinned Trureturing
profile supplies supported proof/helper imports; target statements retain the
fixed Mathlib proposition language. The profile does not export results by
itself. See §36 for commands, supported profiles and workflow installation, and
[the API contract](API.md#paper-owned-targets) for discovery.

### Target admission and original evidence

Before opening proof intake, the owner admits the exact manuscript source,
proposition, environment and trusted CI/template policy through protected
maintenance. Preserve the independent proposal/audit packets and their digests,
actual owner maintenance PR and pinned closed-`Prop` elaboration evidence.
The correspondence argument covers domains, definitions, quantifiers,
hypotheses, conclusion, dependencies, boundary cases and nonvacuity. Machine
binding checks and successful elaboration alone cannot establish that argument.
Missing or stale evidence leaves the target preparing with a repair action.

The Rust harness reads Git objects as data and plans only the affected target
with its required helpers and pinned foundation. A proof PR cannot edit the
target, source, environment, checker or trusted workflow to obtain verification,
reuse another target's green check, or replace an already preserved solution.
Maintenance plans carry zero proof shards and earn no proof credit. Independent
checking uses the trusted Comparator/sandbox, Lean kernel, NanoDa and compiler
checks. Proof holes or new axioms cannot substitute for the fixed proposition.

Successful paper CI preserves `plan.json`, `receipt.json`, `kernel.log` and
`mathesis.paper-accepted-proof.v1` at
`paper-proof-pr-<number>-<head>`, with the original PR author/head, target/source,
environment, checker, run/attempt and artifact digest. Publication can precede
merge. Recovery reuses the original evidence; historical validation uses the
original base and pins rather than rewriting receipts to current settings.
Mathesis consumes the catalog's `mathesis.paper-targets-index.v1`, checks live
public visibility and the exact published archive and manuscript-member hashes,
and projects the evidence. Materials links are not required for target aliases.
Public target states distinguish preparing, ready, verified, disproved and
source conflict; a checked result retains its original proof, receipt and CI links.

### Retained shared-request participation

Search pinned Mathlib/trureturing declarations and inspect their actual scope
before preparing a target or request. Reuse exact existing coverage where
appropriate. For shared-library work, follow the books-template registration
contract: one result per issue, search open and closed requests, register each
consuming paper on the same issue and avoid duplicate translation requests.
Paper-owned targets need no synthetic request number. Mathematical equivalence
requires review; titles, lexical matches and issue numbers are insufficient.

Readers can inspect shared-request discussion in Mathesis and signed-in readers
can add mathematical comments there. Claims remain on the canonical GitHub issue
(`/claim`, `/unclaim`); command-only comments are not mathematical discussion.
For a ready request, `contribution_target` identifies the protected target in
`the-omega-institute/mathesis-contribute:main`. Fork that repository, add
`proofs/<target-id>/Solution.lean` and optional helpers, and open one proof PR.
Follow its current
[contributor instructions](https://github.com/the-omega-institute/mathesis-contribute/blob/main/README.md).
§35 retains its original verification, receipt, completion and credit semantics:
successful intake preserves a proof but shared-request ranking credit waits for
validated shared-library admission. Historical author-confirmed Mathesis targets
retain their existing consent, independent-verifier and platform-credit rules.

### Aliases, exports and deduplication

An optional protected `request_alias` joins a paper target to a current canonical
request by number, canonical source digest, identical target digest and matching
validated Lean/Mathlib pins in the supported default profile. Each source still
needs its own correspondence and admission evidence; genuine source URLs need
not be equal for an explicit alias. Missing historic pins, stale bindings or
unsupported helper profiles do not grant compatibility. The pool folds a valid
alias into one task and preserves both origins and their original evidence.

A validated submitted canonical proof reserves that request before ranking or
period filters, even while the issue remains open awaiting library review.
A paper port or replay earns zero extra points and never reopens proof intake.
Optional library export preserves the original paper PR, proof revision and
receipt; the integrator does not become the proof author. Canonical completions,
paper proofs and exports are deduplicated in the combined board. Library
admission is linked only from validated canonical completion evidence; a paper
CI receipt cannot manufacture it. Unaliased exports retain their stricter source
matching requirement. See §36 for the exact compatibility boundary.

Keep these mathematical and operational states distinct:

- Exact existing Lean coverage, with declaration and pinned revision.
- Written proof awaiting formalization, with a paper target or shared request.
- Partial coverage, with the precise uncovered clauses.
- A genuine unsolved conjecture/question.
- Unknown or unreviewed statement correspondence, with mapping still pending.
- Attempt/environment failure, recorded separately from mathematical status.

Issue closure is workflow context, not verification. When a result is frozen
upstream, a paper integrator must inspect its statement, parameters and
hypotheses, bind it to each exact paper claim, update the pin and language
editions, then validate and rebuild. A proof receipt, library admission and
complete paper coverage are separate observations.

### Optional shared-library submission and reconciliation

Both proof routes preserve original evidence without requiring a Mathesis-fork
merge. Paper owners or contributors may submit a focused library PR through
upstream's existing route. A future durable adapter could package and track
that export, retaining original files, attribution, full request URL and saved
branch/PR/commit identities on retries. It would reuse existing checks and need
its own narrowly scoped write credential, never supplied to a model. It would
neither change upstream CI nor add a mandatory fork gate. Such automatic export
and semantic paper-coverage reconciliation remain prospective.

Reconciliation must inspect every requested clause against the admitted frozen
declaration. Partial completion records covered and uncovered scope and keeps
the request open. A version/target mismatch needs adaptation or confirmation;
a provider outage retains the operation identity and pending status. Use CMA
for substantive mathematical work, not packaging known files or polling CI.
Refresh existing coverage/graph/receipt projections only from exact mappings;
material links alone implement no upstream-to-paper binding worker.

## Community contributions directly upstream

For ready targets, use the paper-owned or retained shared-request route above.
For work submitted directly to the shared library, use a focused branch in
the contributor's own fork and a PR to `the-omega-institute/trureturing:dev`. An upstream
branch is an alternative only when upstream permits that contributor to use it;
direct upstream submission is not a maintainer-only exception. Follow upstream
[contribution rules](https://github.com/the-omega-institute/trureturing/blob/dev/docs/CONTRIBUTING.md)
and the rules at the actual checkout revision, including library reuse, proof
admission, required CI and independent review.

1. Open the shared request and inspect its exact statement and current work.
   Use `/claim` to record a claim and `/unclaim` to release it; discuss the scope
   and link the working branch/PR in that same issue. Claims coordinate work
   without an exclusive lock.
2. Develop a focused change in a contributor fork, retaining the original
   mathematical authors and each contributor's attribution. Run the applicable
   development checks and submit that branch directly to upstream `dev`.
   There is no prerequisite merge into a Mathesis organization fork.
3. Meet upstream's current admission, independent review and required checks.
   Contributor/fork CI is development evidence; upstream acceptance and frozen
   declaration membership establish the shared-library publication boundary.
   Neither CI success nor merge alone proves correspondence to a paper claim.
   Keep full request URLs in PRs; a bare `Closes #N` can close a different repo's
   issue. Close the request only when its full stated scope is complete.
4. Bind each published declaration to the exact paper statement, hypotheses and
   version; refresh pinned editions and evidence. A partial theorem leaves the
   uncovered clauses explicit, even when a PR has merged.

The existing [Mathesis fork](https://github.com/mathesis-papers/trureturing) is
optional reversible preparation, separate from the generated
`the-omega-institute/mathesis-formalization` projection. Use it only for a concrete
collaboration with a named owner, scope and end condition. It adds no second
queue, proof authority or compulsory integration gate. Inspect the actual
repository/network settings, workflow events, permissions, secrets, protections
and cache access before using it; fork behavior depends on those settings.
Creation or enabling workflows does not establish a successful proof-CI run or
upstream release authority. No ongoing mirror, scheduled synchronization or
extra fork CI service is required by this architecture. Preserve active branches
if a later collaboration needs an upstream refresh.

### Route decision and cost

| Option | Maintenance and participation | Decision |
|---|---|---|
| Mandatory Mathesis-fork integration before upstream | Two integration/review paths, extra CI and synchronization ownership; every public contributor waits on another gate without changing upstream authority | Reject for the present need |
| Direct upstream PRs, with an optional Mathesis collaboration fork | Contributors doing shared-library integration use upstream's existing route; a named collaboration pays for only its actual shared branch/checks | Retain as an on-demand option |
| Paper-owned fixed targets | One proof PR in the paper repository; admitted target/policy and actual protected CI evidence supply verification and eligible credit, with optional export | Current paper contribution route (§36) |
| Request-backed fixed targets | One proof PR to `the-omega-institute/mathesis-contribute:main`; original evidence precedes separate library admission and shared-request credit | Retained shared-request route (§35) |

Use the optional workspace when an owner can name its concrete benefit and retire
its temporary integration work when that collaboration ends.

### Evidence and owners

These are distinct observations, not one automatic completion state machine:

| Observation | Owner and evidence | Downstream meaning |
|---|---|---|
| Public request and claim of work | Contributor and shared-queue maintainers; canonical issue, `/claim`, scope discussion and full working PR URL | Intent/coordination; no exclusive lock |
| Development-only checks | Contributor; local/fork checks without the trusted fixed-target receipt | Development evidence; no verified contribution or points |
| Paper-owned proof verification | Protected paper CI and Rust harness; admitted target/source/policy, original author/head, environment and durable original receipt | Verified proof and automatic eligible credit on validated consumption; no library-admission claim |
| Request-backed proof intake | Protected `contribute` harness; original author/head, exact target/environment and permanent proof receipt | Checked proof and attribution; shared-request completion/ranking still awaits library admission |
| Admission and freeze | Upstream maintainers under current rules; accepted revision, frozen declaration, exact statement and axiom scope | Reusable formal evidence for that declaration |
| Exact paper coverage | Paper integrator; exact version/node, reviewed correspondence, pinned GID/revision and scope in existing book mapping/review | Exact, partial or pending/unknown correspondence; structural checks do not decide semantic equality |
| Independent platform verification | Existing Mathesis author-target and independent-verifier routes; eligible receipt bound to the exact confirmed target | Updates historical platform verified coverage and proof points; separate from the shared-request leaderboard |
| Shared-request leaderboard | Shared-library admission plus validated original contribution PR, immutable proof revision, permanent receipt and successful checking run | Eligible original proof author receives shared-request credit; intake and integration do not duplicate credit |
| Combined leaderboard | Core contribution policy; validated paper proof evidence and canonical completion/reservation identities | Eligible original contributions across both origins; aliases, replays and exports add no duplicate point |
| Public paper/material display | Catalog, paper publisher and Mathesis consumer; eligible public record and actual exact-version material manifest | Show available outputs and target/request links; missing content remains pending |
| Contribution attribution | Source authors/literature and upstream contributors; citation, request registration and PR history; platform receipts for platform credit | Preserve each role; GitHub attribution does not automatically become Mathesis points |

An uninspected correspondence stays unknown, not a demonstrated absence of a
proof. A paper-level Lean URL, a closed issue and a failed provider call cannot
resolve it. Existing book comparison verdicts describe the inspected comparison
at its recorded revision; `none` does not prove the entire library lacks a proof.

### Source and contribution credit

A shared-request registration identifies **submitted through Mathesis**, the full
paper title and original authors, exact-version DOI, source theorem/section,
Mathesis version URL, current paper repository and use of the result. Retain the
original problem/literature attribution, exact statement and pinned-library
comparison. Reuse the upstream `tbook` registration; append provenance without
replacing historical markers after a repository rename. Each issue can serve
several papers and must not be relabeled as solely Mathesis-origin mathematics.
The Mathesis layer's `REQUESTS.md` gives the registration format.

Paper registries separately preserve exact manuscript revision/member, source
authors, prior credit and theorem/section locator. Archive and member digests
have distinct meanings; a whole-archive hash cannot replace checking the member.
A generic GitHub CI/merge is not a proof receipt. Admitted paper targets use
actual trusted fixed CI and original durable evidence for automatic eligible
global credit. The independent Mathesis verifier remains authoritative for
historical platform proof credit. The §35 importer separately validates original
proof provenance on library admission and credits the proof author, not the
porting account. Neither external route creates a local verifier Attempt.

Competitive rankings exclude the venue agent/owner, configured internal
preparation accounts and their agents, and authors/their agents formalizing their
own papers. External contributors to venue-authored papers remain eligible.
Established submitting/linked-author and person/agent-owner identities decide
eligibility; display names or repository membership do not. Unknown identity or
author bindings retain attribution without a ranked point. Preserve first-proof
receipts even when the winner is excluded; never transfer that credit to a later
repeat or count intake, replay and export as separate achievements. Shared
requests also retain their requester/self-work exclusion. See
[the API contract](API.md#shared-formalization-requests) and
[operations rules](OPERATIONS.md#shared-request-synchronization).

### Historical exact-version and partial-scope examples

The following retained comparisons are revision-scoped historical observations,
reviewed as documentation on 2026-12-01. They are not fresh live issue, repository
or Lean checks, and do not assert that those requests still have the same status.

The source registration on
[request 2](https://github.com/the-omega-institute/trureturing-requests/issues/2)
identifies Haobo Ma and Wenlin Zhang's *Proof of Chen and Chen's parity-positivity
conjectures: OEIS A392664–A392666, COMMENTS, and Conjecture 2 (p. 1)*, version 2,
[DOI 10.5281/zenodo.23957560](https://doi.org/10.5281/zenodo.23957560),
Theorem 1 (`thm:main`), and its
[exact-version Mathesis record](https://mathesis-omega-research.apps.chrono-ai.fun/papers/chen-chen-step-m-eulerian-parity-positivity?version=2).
The durable repository address recorded here is
[mathesis-papers/10.5281-zenodo.23957559](https://github.com/mathesis-papers/10.5281-zenodo.23957559),
using the stable concept-DOI address; this does not replace the exact source's
version DOI. The historical `tbook` registration retains its original
`mathesis-papers/chen-chen-step-m-eulerian-parity-positivity` identity. Preserve
the original Chen–Chen/OEIS question and literature attribution as well as the
source paper's authors; “registered through Mathesis” adds a channel, not an
origination claim.

That registration's inspected comparison at
`2a8e85703420116c8f07e1eebebd34fa221c8d55` reports
`ChenChenParityPositivity.even_rows_positive` for integer parameters, while the
requested theorem covers real `r >= 3` and odd-row interior negativity as well.
The recorded book mapping accordingly kept `paper-thm-main` at `special case`
with empty `gids`; its complete conversion stage is a content/mapping status.
Neither that stage nor the paper-level Lean source link verifies the full
version-2 theorem or earns platform points. This is existing comparison evidence,
not new independent Lean validation in this documentation task.

[Request 11](https://github.com/the-omega-institute/trureturing-requests/issues/11)
provides a second countercheck: it was recorded open after
[PR 30294](https://github.com/the-omega-institute/trureturing/pull/30294) merged at
`dda48614240dae7abcdcf394c668a6a876858d2f`. That observation records the admitted
`DirectedForestCompletion.directed_forest_completion` core and leaves the
broader edge-count/event-ratio/path-order scope with written-proof evidence.
Those issue reports are source-attributed evidence, not a new verification run
here. A future exact mapping must distinguish the admitted core from those
remaining clauses before changing any claim's status or closing the request.

## Implementation and operational evidence boundaries

At the source revision named above, the native content controls, material
manifest/discovery interfaces, paper-target harness and catalog/API/Web
projections are implemented. The current ordinary paper route is §36, alongside
the retained §35 shared-request route. Material activation and native publication
are not generally unimplemented future phases. Each deployment, source edition
and built output still needs its own actual receipt/readback; an installed
interface is not evidence that every paper has every material.

Operational evidence supplied for this repair on 2026-12-01 reports successful
saved-source native QA, rendering, publication and public readbacks, including
full-factory run `46439687317` and c261 public readbacks. It also reports actual
paper-route wrong-proof and target-tampering rejection, an exact positive proof,
durable evidence recovery with original identities, zero extra replay credit,
and EN/ZH desktop/mobile participation checks. These are attributed prior
observations, not operations independently repeated by this documentation change.
Shared-library admission for that paper evidence remains pending.

The later ordinary c262 publication, run `46597152673`, was still applying at
handoff after source build/test/stage; this guide certifies no result for it.
Existing saved-source production does not independently establish fresh CMA
authoring variants. The reported five CMA creation 404s have unconfirmed exact
causality; the maintainer is checking existing requests. Preserve that uncertainty
rather than declaring provider recovery or universal content completion.

Automatic shared-library export and semantic reconciliation remain the bounded
prospective work described above. They are separate from the implemented paper
proof route, existing material discovery and demonstrated saved-source native
publication. No upstream reconciliation or whole-pipeline completion follows
from this document repair.

## Statistics and continued research

Count claim coverage per paper; deduplicate global mathematical results and
requests. Distinguish original authors, foundational literature, formalizers,
existing-library reuse and new proofs. A single shared theorem used by ten
papers is one formalization and ten uses. A bibliographic reference is not a
proof-dependency edge; the latter requires precise evidence.

The next research direction is a separate output: identify substantive open
questions, gaps or useful generalizations, propose concrete advances, and keep
attempt evidence. Failure to formalize the present proof is not such an advance.
Feed genuine new mathematics back as a versioned paper/result, and reuse prior
story and media when their mathematical content has not changed.
