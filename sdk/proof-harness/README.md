# Mathesis fixed-target proof harness

Rust adapter for a small public proof-contribution repository. It uses the
existing stateless verifier. See [the contract](../../docs/contract/35-fixed-target-contributions.md).

For paper contributors, start with the three-step
[paper proof guide](../../docs/CONTRIBUTE.md#prove-a-target-in-its-paper-repository).
Use your own editor or AI and ordinary Git/PRs; GitHub's browser editor is optional.
You can use the paper's **Mathesis paper proof** check without building this Rust
package or Lean locally. `paper-init` installs the concrete
[proposition template](templates/paper/PROPOSITION.md) and
[proof-submission template](templates/paper/PROOF_SUBMISSION.md) under `lean/`;
`paper-prepare` also copies them into the local workspace while preserving local
notes on reruns. Paper-owned targets use the
[native paper protocol](../../docs/contract/36-paper-target-contributions.md);
the shared-request commands below retain their existing scope.

## Optional native CLI for paper workspaces

`paper-prepare <paper-repository> <target-id>` creates a local editor workspace;
it is optional for a proof PR. If you already have the binary at the paper's
pinned revision, invoke its full path. A bare `mathesis-proof-harness` command
works only when its containing directory is on `PATH`.

To build the CLI from source, you need Git and Rust. Follow the
[official Rust installation guide](https://www.rust-lang.org/tools/install)
if needed, and make Rust **1.95.0** available through rustup
(`rustup toolchain install 1.95.0 --profile minimal`). This is the toolchain
used by the paper workflow; the package's declared minimum is Rust 1.93.
Copy the full 40-character `harness_revision` from your paper's
`lean/targets.json`, not a moving branch. Clone Mathesis once into a dedicated
tools checkout **outside the paper repository**, and reuse it for later work.
Replace the absolute paths and revision below before running:

```sh
paper_repo=/absolute/path/to/your-paper
mathesis_checkout=/absolute/path/outside-your-paper/mathesis-checker
harness_revision=FULL_40_CHARACTER_HARNESS_REVISION

# First use only; reuse this dedicated checkout thereafter.
git clone https://github.com/the-omega-institute/mathesis.git "$mathesis_checkout"
git -C "$mathesis_checkout" checkout --detach "$harness_revision"
harness_build="$mathesis_checkout/.proof-harness-build/$harness_revision"
cargo +1.95.0 build --locked --release \
  --manifest-path "$mathesis_checkout/sdk/proof-harness/Cargo.toml" \
  --target-dir "$harness_build"
"$harness_build/release/mathesis-proof-harness" paper-prepare "$paper_repo" TARGET_ID
```

For a later pin not already in that dedicated checkout, fetch the required
revision before checking it out. The explicit output directory makes the binary
path unambiguous; building the package does not install it on `PATH`. These
commands build the Rust harness, not a local Lean/Mathlib environment. They use
the same locked package and release build as the
[paper workflow](templates/paper/proof.yml), with an explicit toolchain and output
directory. No prebuilt download or separate installer is assumed.

Preparation creates `lean/.proof-work/TARGET_ID/`, links the editable
`lean/proofs/TARGET_ID/Solution.lean` and helper roots, and prints optional local
Lean commands. Its README and two standards include a copyable AI task, ordinary
Git/PR steps, exact source-admission requirements and CI failure/credit behavior.
An authenticated review API can submit the original proposal and independent audit through its repository publication App. The App opens and merges a maintenance PR from the topic repository. The receipt publisher checks GitHub's original default-branch creation and each push through the frozen source revision. Each push must come from the same App by numeric account ID and lead to its verified single-parent commit. This also covers corrections applied before the independent audit. The human review remains in the source audit.

A new solution contains a pending `sorry`; replace it with a
complete proof. Reruns preserve authored solutions; rerun after adding helper
roots. Local Lean checking requires the pinned Lean tooling and dependencies
separately. Submit only that target's proof/helpers and read the actual PR check;
neither workspace preparation nor local compilation issues a proof receipt.

## Shared-request harness and maintainer commands

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo run --locked -- scaffold /new/repository FULL_MATHESIS_SHA MAINTAINER_LOGIN
```

The scaffold freezes a real checker revision and generates the Mathlib-only
environment from `sdk/catalog/verifier-pins.json`, which the catalog tests check
against verifier inputs. No token, moving checker branch or CMA connection is
required in the repository.

`plan <git-repository> <GitHub-event.json> <checker-sha> <plan.json>` reads exact
base/head Git trees. A proof plan contains one target and all helper sources;
a maintenance plan cannot aggregate as a proof. `verify` executes the existing
Comparator in a matching Linux environment, requires Lean and NanoDa kernel
acceptance, and retains the compiler receipt as corroboration. `aggregate`
requires every receipt and comparison with exact input/contributor identity.
The workflow runs submitted Lean in the Comparator sandbox inside an offline,
unprivileged disposable container. The kernel report is retained with the
accepted proof; a missing sandbox/checker fails closed.

`targets <git-repository> <revision> <directory>` extracts statements and their
environment identity. `elaborate <directory> <workspace>` compiles them without
issuing proof receipts or reviewing mathematical meaning.

To derive formulas for a reader from a fixed paper revision, run these
commands with the prepared Lean/Mathlib workspace for that revision.

```sh
mathesis-proof-harness paper-targets PAPER_REPOSITORY FULL_REVISION TARGETS_DIRECTORY
mathesis-proof-harness paper-formulas TARGETS_DIRECTORY PREPARED_WORKSPACE FORMULAS_JSON
```

`TARGETS_DIRECTORY` must be absent when you run the first command.
`FORMULAS_JSON` records `environment`, `environment_files`, and `targets` under
schema `mathesis.target-formulas.v1`. Each target ID maps to
`{ "target_sha256": "...", "latex": "..." }`. Compare the digest before displaying
the formula. For expressions outside the supported notation, `latex` is null.
The renderer currently handles natural-number quantifiers, basic propositional
connectives, equality, order, primality, divisibility, addition,
remainders with a positive numeral as divisor, and powers. It unfolds definitions from the target file and keeps Mathlib
definitions such as primality as named operators.
Long propositions can include literal newlines at logical boundaries. A
viewer can treat these as line breaks when rendering the formula. The
renderer uses a positive natural-number domain for quantified positivity
guards, combines chained premises, and uses a finite set for disjunctions of
equalities between the same natural-number expression and numerals.

### Named answers to open questions

Use the existing paper target registry, protected source review and
contribution workflow. Put the mode directive on line two of
`lean/targets/<id>/Target.lean`. Its comma-separated list freezes up to 32
fully qualified declaration names. An empty list is allowed. The answer type
is closed and monomorphic. The specification is a definition of type
`wishpool_answer_type → Prop`.

```lean
import Mathlib.Data.Nat.Basic
-- mathesis-named-answer-v1: originalProperty
def originalProperty (n : Nat) : Prop := n = 0
def wishpool_answer_type : Type := Nat → Prop
def wishpool_answer_spec : wishpool_answer_type → Prop :=
  fun criterion => ∀ n : Nat, criterion n ↔ originalProperty n
```

The contributor supplies `lean/proofs/<id>/Solution.lean`.

```lean
import Target

def wishpool_answer : wishpool_answer_type := fun n => n = 0

theorem wishpool_solution : wishpool_answer_spec wishpool_answer :=
  fun _ => Iff.rfl
```

The answer and theorem must be public root declarations in `Solution`.
The checker compares the elaborated theorem type with the specification
applied to that answer. It follows recorded constant dependencies in the
answer's type and body, recursively through referenced declaration types and
bodies, including submitted helpers. A forbidden name reached by that walk
or an incomplete walk rejects the answer. The proof may use the original
mathematical definitions. The dependency rule detects references to the
selected names and leaves mathematical equivalence of independently written
expressions to source review.

`paper-targets` and `paper-elaborate` check the frozen specification in the
existing maintenance lane. `paper-prepare` scaffolds the answer and theorem.
`paper-verify` and `paper-aggregate` use the existing receipt format and
retain the target and full solution project digests. Named answers use
`lean-compiler.named-answer.v1` by default and `lean-lake-comparator.named-answer.v1`
with replay. `paper-formulas` returns the target
digest with null LaTeX for this mode. Ordinary targets keep their existing
proposition and proof/disproof interface.

For Lin's odd-order question, freeze `Nat → Prop` and use
`LinOddOrderClassification` as the specification. A source review can forbid
`LinHasIntervalColoring` in the criterion itself while the theorem can use it.
For the nondivisible-span question, freeze `Nat → Nat → Nat` and use
`LinNondivisibleCliqueSpanFormula`. Its `IsGreatest` demands both attainment
and the upper bound at the submitted function value. The maintainer reviews
the assumptions and forbidden-name list in each exact target.

The registry requires the original statement and explicit definitions,
hypotheses, conclusion, correspondence and scope review. State absent
hypotheses/definitions explicitly. The manifest's `lean` and the corresponding
`targets/<id>/Target.lean` must be byte-identical and match their SHA-256. Only
the protected `ready` state enables submissions.

Real-Lean tests are opt-in and use a labeled fixture that awards no points:

```sh
WISHPOOL_TEST_LEAN_WORKSPACE=/prepared/workspace cargo test --locked real_lean -- --ignored
```

Normal tests cover Git symlinks/executable files, changed statements/workflows,
cross-target edits, removed solutions, source drift and stale receipt identity.
They do not download or build Lean.

Local real-Lean tests check the legacy compiler adapter's type boundary. The
generated shared-request repository's mandatory Linux self-check additionally
exercises native Comparator, Lean and NanoDa on a proof, disproof and mismatched theorem. macOS
does not silently fall back to unsandboxed public-proof acceptance.

Paper repositories compile the frozen target, helpers, solution and trusted
check module. The checker validates the exact theorem and permitted axioms.
Docker runs without credentials, with a read-only root and resource limits.
Default checks require neither network isolation nor bubblewrap. The original
check output is stored in `kernel.log` and bound by `report_digest`.

| Installer Cargo feature | Ordinary backend | `sandboxed` | `lean_kernel` | `nanoda` |
| --- | --- | --- | --- | --- |
| Default | `lean-compiler.v1` | false | false | false |
| `enable_lean_replay` | `lean-lake-comparator.v1` | true | true | false |
| `enable_nanoda` | `lean-lake-comparator.v1` | true | true | true |

`sandboxed` describes the inner Comparator sandbox. `lean_kernel` records
the additional kernel replay. To enable replay, build the installer with
`cargo build --locked --release --features enable_lean_replay` or select
`enable_nanoda` for both kernels. Run the usual `paper-init` command and
install both generated workflows together. Formal checks, forks and publication
use that choice. Use the same build for local verification and recovery.
Shared requests always require both kernels.

The extra paper fixture matrix is off by default. Set the repository's
Actions variable `ENABLE_PAPER_FIXTURES=true` to run it. This variable does
not select replay for submitted proofs. `paper-self-test` exercises the
selected checker on prepared inputs when explicitly invoked.

New ready targets use the source-aware proposal and separate clause-level audit
contract maintained in `mathesis-papers/catalog/docs/REQUEST_CURATION.md`. The
protected maintenance planner requires the exact proposal, full source bytes,
request binding, supported independent audit and complete-clause reasoning.
Mechanical evidence checks never replace the maintainer's mathematical review.
The fixed-target registry supports bounded 32 MiB Git-blob reads; full queue
preparation uses separate digest-checked pages. `elaborate` writes a target-only
`elaboration.json` after actual pinned elaboration and the closed-Prop guard.
It issues no proof receipt, semantic admission or credit.

The `preparation-check` stdin JSON command uses `mathesis.preparation-check.v1`
with actions `request` (versioned request Markdown), `reading` (bounded bilingual
reading) and `validate` (record/proposal/audit/exact UTF-8 source map). The same
Rust validator enforces protected `preparation/<id>` admission; the producer has
no independent Python semantic evidence policy. Inputs are capped at 40 MiB,
sources at 16 documents of 2 MiB each. These are evidence/identity checks, not
mathematical equivalence or proof decisions. Supported source reviews still need
actual pinned elaboration and protected maintainer acceptance.

Native contributor and publisher commands are:

```sh
mathesis-proof-harness prepare /path/to/contribute request-563
mathesis-proof-harness publish-receipt /path/to/GITHUB_EVENT.json
mathesis-proof-harness prepare-candidate PACKET_DIR AUDIT.json CURRENT_ISSUE.json ENVIRONMENT_DIR OUTPUT_DIR
```

`prepare` preserves authored solutions and helpers and links them into the local
workspace; reruns never replace a regular edited workspace module. `publish-receipt`
uses the installed `gh` interface only from the pinned trusted workflow. It binds
workflow ID/path/event/repository, run attempt and candidate SHA, artifact digest,
bounded ZIP inventory, original contributor, complete aggregate receipt and kernel
log before merge/publication. A confirmed missing release is distinct from an
uncertain GitHub failure. Publication recovery reuses the original tag and raw
assets; existing Python-era release bodies are compared as JSON without rewriting
their bytes. Required release assets are read back; partial uploads recover only
missing original assets under the same tag and never replace differing bytes. An
interrupted draft becomes public only after complete evidence readback. Maintenance
cannot enter proof admission or receive proof credit.

`prepare-candidate` validates complete source bytes and independent supported audit,
current canonical title/body digest and exact protected environment, then stages
inputs for the existing `elaborate` command. It requires an absent output directory.
The current issue file is raw canonical GitHub JSON (`number`, `title`, `body`,
`state`); the caller obtains a fresh snapshot. The packet is never normalized or
silently repaired: author drafts with extra fields in their eventual strict Target
record still need an explicitly reviewed schema adaptation before owner admission.
The original packets and all audit/proposal digests remain available to that review.
Staging, successful compilation and supported model review confer no readiness.

The protected priority sidecar and `preparation-check` action `priority` share
[§29](../../docs/contract/29-formalization-pool.md). Existing target/registry strict
schemas and whole-record source binding hashes are unchanged. Source audits with
`disposition: revise` return `requires_source_revision`; fully rehashed source
weakening/vacuity examples remain refused because of the recorded source review,
not because a syntactic checker establishes semantic equivalence.

### Run proof feedback on fork pushes

An owner generating a new paper can append `--fork-precheck` after the profile
in `paper-init`. The installed `Paper target contribution` workflow includes the `Fork proof
precheck` job on fork pushes and manual branch runs. Keep both workflow files
and the checker revision together when adopting a new overlay.

Enable Actions in your fork and push the solution branch. The check uses the
upstream default branch's target and the solution and helpers at your commit.
A correct proof or disproof runs through the same paper verifier used by
paper PRs. Read the Lean diagnostic on a failure. When the fork passes, open
the proof PR. If you already opened it, mark a draft ready or add the successful
fork run link to the PR description. If the base advances, run the precheck
again on the same branch. Only the paper's own formal workflow publishes a
proof receipt.
