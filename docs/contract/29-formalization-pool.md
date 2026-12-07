# §29. Shared formalization participation

Part of the repository contract in [CLAUDE.md](../../CLAUDE.md); equally binding.

Formalizations defaults to a compact, paginated list of prepared paper targets.
Each row shows the source version, statement kind, priority, listed preparation
prerequisites and exact-target Lean statement check. Full templates, credit,
coverage limits and unresolved prerequisite identities remain in the detail.
Compilation is separate from proof completion; listed preparation prerequisites
are not verified Lean proof dependencies. Search, kind and priority filters use
the existing prepared-target API before pagination. The existing library graph
is available through the explicit graph view, preserving focused graph links.

The separate shared-request list and Lean contribution entry read the shared request
snapshot. Users can filter open, claimed and merged requests and read each
request's Markdown, mathematical notation, discussion and contribution evidence
inside Mathesis. Task titles and leaderboard request numbers use stable in-site
links. The original GitHub issue is a secondary source link; GitHub remains the
authority for task actions and claims and Mathesis does not create a competing queue.
Repository-wide paginated comment reads keep synchronization within the public
API budget instead of making one request per discussion. Refreshes backfill old
snapshots' missing descriptions and comments, and failed
refreshes retain the last complete snapshot. GitHub assignees and exact self-authored `/claim`
comments are claims; `/unclaim` or `/release` releases a comment claim, without
overriding assignment. Mentions, closure and claims alone earn no points. The
formalization leaderboard uses eligible linked merged contributions, deduplicated
per contributor/request, with completion-month filtering. It does not derive
new Mathesis kernel receipts or add to the historical local proof leaderboard.

The one read-only adapter defaults to direct GitHub. Operators may select a
trusted HTTPS origin and service prefix with `WISHPOOL_REQUESTS_GITHUB_API_BASE`,
using the existing `WISHPOOL_REQUESTS_GITHUB_TOKEN_FILE` for its Bearer credential.
All canonical repository paths and query parameters stay intact beneath that
prefix; source-provided URLs never choose the credential destination. Reject
unsafe bases and path traversal. Follow no redirects, retry no request against
another origin, and never fall back to anonymous access after credential or
transport failure. A configured unreadable, empty or invalid credential fails
the refresh, retaining the prior snapshot. Canonical GitHub URLs, immutable
source/receipt checks, pagination and all queue/target/credit authorities remain
independent of transport. NyxID's existing GitHub connection can supply this
transport without exporting its underlying GitHub token or creating a broker.

The subject DAG retains the published formalized library. Open/claimed shared
requests add hollow nodes, located by their exact linked source module where
available; otherwise their subject stays unclassified. Context links are not
proof dependencies. Neither a closed request nor a merged PR alone creates a
solid verified library node. A missing request snapshot must not hide the
available mathematical library. Historical confirmed-target/receipt APIs remain
readable. The four public views are the existing DAG, awaiting formalization,
the contribution leaderboard and the Lean learning guide.

Each canonical request detail also offers first-party mathematical discussion in
Mathesis, including with no existing comments. Signed-in people post through
`POST /formalization-requests/{number}/discussion`; the server derives their
Mathesis identity and public display name, exposing no email or invented GitHub
login. Imported substantive GitHub comments retain their original identity.
Standalone `/claim`, `/unclaim` and `/release` lines are omitted from discussion
and its count; comments mixing a command and mathematics remain visible. Raw
canonical snapshots, claim history, state and credit remain unchanged.

First-party discussion is append-only in a separate Mongo collection, indexed by
request and comment id. Imported snapshot replacement cannot delete it. A nonce
scoped by request and authenticated person makes network retries idempotent;
reusing it with another body conflicts. Text is bounded to 20,000 UTF-8 bytes;
empty/control/operation-only posts and client-supplied authors are refused.
Cookie-origin protection is unchanged. Public reads page 50 local comments at a
time for one request; neither typing nor posting refetches the full queue. The
existing safe Markdown/LaTeX reader renders both sources. Discussion uses no CMA,
model quotas, proof attempts or credit.

Protected editorial priority is stored only in `target-priorities.json` in the
contribution repository. Its wire contract is `mathesis.target-priorities.v1`:

```json
{
  "schema": "mathesis.target-priorities.v1",
  "targets": {
    "request-563": {
      "request": 563,
      "target_digest": "64 lowercase hex characters",
      "canonical_source_digest": "64 lowercase hex characters",
      "priority": "start_here",
      "why": {"en": "Source-specific mathematical use and contribution.", "zh": "具体的数学用途与证明贡献。"},
      "dependencies": [],
      "prerequisites": {"en": ["Required mathematical and Lean background"], "zh": ["所需数学与 Lean 基础"]},
      "effort": {"en": "An honest scope estimate with its uncertainty", "zh": "注明不确定性的工作范围估计"}
    }
  }
}
```

Priority values have the named order `start_here`, `next`, `deep`; within a tier,
use ascending canonical request number then target ID. They express a reviewed
participation sequence, not a numerical measure of mathematical importance.
An absent sidecar/entry leaves legacy targets readable without priority. Consumers
only project an entry when its ID, request, exact target digest and resolved
canonical source digest match the protected registry/source binding and current
canonical request. Invalid or stale entries confer no priority. Readiness and
canonical request state still independently control participation. Dependencies
reference other registry target IDs; they are editorial prerequisites, not
inferred Lean dependencies or claims of completed proof. English and Chinese
`why`, `prerequisites`, and `effort` are required; explanations identify source
use, prerequisites and uncertainty rather than asserting unverified novelty.

`mathesis-proof-harness preparation-check` action `priority` accepts `registry`,
optional `evidence` (the existing source-bindings document), and `priority` (this
sidecar), and validates with `mathesis-verifier::priority`, the same pure
implementation used by protected maintenance and the API. The SDK preserves
`mathesis-proof-harness::priority` as a compatibility re-export of that module.
It returns `{"validated":true}` or fails. Unknown sidecar fields, orphan/stale
entries, unsupported tiers, unsafe or cyclic dependencies and incomplete reading
fail protected validation. The sidecar never changes `targets.json`, Target.lean,
Solutions, environment, original source reviews, receipts or credit identities.
The existing protected `/targets/` and `/targets.json` ownership is supplemented
by `/target-priorities.json`; editorial maintenance never produces a proof receipt.

Request #563 has an admitted fixed target and is open for its first checked proof;
it is not a proved or integrated library result. Requests #735/#737 retain their
actual published proof receipts and await upstream integration authority.
