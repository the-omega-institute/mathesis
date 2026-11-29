# §29. Shared formalization participation

Part of the repository contract in [CLAUDE.md](../../CLAUDE.md); equally binding.

The formalization list and Lean contribution entry read the shared request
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
