# §11. Referee rounds and feedback

Part of the repository contract in [CLAUDE.md](../../CLAUDE.md); equally binding.

- S1 confirmation queues a referee round on the exact paper version and
  statement revision. Layer 2 owns ordering, input fencing, immutable settled
  steps, report filing, decision application, letter validation and view rules.
- The publication pipeline is GPT Pro referee → Codex audit → automatic escape-analysis
  decision → advice → automatically delivered letter → accepted-only Lean probe.
  Publication is immediate when the selected visibility is public. Paper/note
  probes and conjecture statement elaboration follow the delivered letter.
  No step requires a human editor. Editors/admins may intervene, restart settled
  reviews while the paper is in review, or send additional letters. Staff can also
  restart a settled, failed current private review after review completion. This
  records a new operational re-review round without changing the source, prior
  readings/letters, visibility or publication state; successful private reviews
  and live rounds cannot use this recovery path.
- Staff can list interrupted current reviews awaiting recovery. Each read checks
  up to 500 candidate histories in submission ID order and lists the oldest
  failures first. Rows contain submission ID, kind, purpose, status, round,
  first failed stage, failure time, step retryability and whether the caller can
  restart the review. Two optional flags describe recovery. `automatic: true`
  means the settled round qualifies for automatic recovery, including during
  backoff. `oracle_blocked: true` means the worker blocked this round's retry
  because Oracle was unconfigured. False flags are omitted. The recorded
  step's retryability alone does not determine recovery. This read starts no work.
- New manuscript rounds pin `retry_policy: 1`. Under this policy the first
  failed step's `retryable: true` drives automatic whole-round recovery for
  both publication and private reviews. Legacy rounds without the marker need
  an editor restart even when the old flag is true. Earlier workers set it
  for every failed preflight, including missing workspaces. Never infer
  eligibility from a legacy diagnostic or an absent `automatic_retry_of`.
- Only the fully settled current round of an `in_review` submission can retry.
  The version, source digest (when recorded), claims revision and recheck
  requests must still match. A current literature report or a delivered
  same-round letter precludes a retry. At least 10 minutes must pass after
  `failed_at` (the first failed step's recorded time). Reconciliation queues
  the referee job and the leased worker checks again before appending a round.
  At most two automatic rounds per version and claims revision may be appended.
  Each records `automatic_retry_of`. Queuing and editor restarts neither spend
  nor reset this allowance. If the worker finds Oracle unconfigured for
  an eligible retry, even during backoff, it records the failed round number
  in `oracle_blocked_retry_of`. Reconciliation stops queuing that retry.
  An editor must restart it after configuration is restored. Live requests
  retain their identities. A fresh retry assigned to CMA needs no Oracle.
- Transient failures include transport errors, timeouts (including the CMA
  step deadline), HTTP 429 and HTTP 5xx. HTTP 404 and every other 4xx except
  429 never authorize automatic whole-round retry. Oracle terminal reasons
  eligible for retry are `infrastructure_retry_exhausted`,
  `prompt_delivery_uncertain`, `usage_limit_reached` and `model_unavailable`.
  Uncertain submissions and polls, including advice and letter calls, first
  resume under their saved identities and deadlines. A lost persistence
  fence leaves the admitted step for its next lease holder. It never authorizes
  a fresh round. Invalid output and configuration refusals also stay manual.
- Layer 2 projects interruption and recovery text for the current round
  and the pending publication decision on authorized reads (§19). This text
  is never saved as a decision or supplied by a model. Private reviews receive
  the same recovery information without a publication decision.
- For conjectures, the referee supplies well-posedness reasons, open/known/unclear
  status, reported work names, content/bind-only escape reasons and sharpening
  suggestions. CMA Codex checks missing symbols/quantifiers and small cases, and
  may search literature and open sources. Known-result matches require a
  matching argument and the reported opened source, or reproducible local
  mathematical evidence. Unopened external knowledge becomes unclear.
- The audit checks source, report JSON and full text, computing where useful.
  It covers every confirmed statement with correctness, a one-sentence comment,
  proof shape/witnesses where applicable, and agreement with the referee.
  External facts the agent could not open are `not_checkable`. Every named
  prior work includes its reported opened source; never invent citations.
- Layer 2 appends audit-derived S2 (known prior works) and S3 (main-result escape
  assessments) under the statement revision fence. Gap/error/not-checked main
  results have no escape witnesses and cannot ground acceptance. Publication is
  decided only by `Policy::decide`, never either model's recommendation.
  Report and decision replay is idempotent, including recovery after record
  insertion. Accepted records and their publication inputs remain immutable.
- Advice runs after the applied decision (or private review completion) for every audited paper and feeds
  improvement suggestions to the letter. Its optional staff-only value reading
  states what a specialist learns, consistently with the supplied audit, and the
  single weakest point (with a valid affected claim or null). Advice gives no
  second novelty verdict on main results and never restates or changes the decision.
  Theorem proposals carry an exact target, feasibility, risk and a separate
  opened-source prior-work check before listing. Known targets/specializations are
  literature items; `not_located` records actual search scope, never novelty.
  Positive ranks order additions by value; one grounded direction leads at rank 1.
  The binary normalizes ranked survivors to 1..n, breaking ties by original order,
  and leaves unranked items unranked. Practically weak constants are described
  conservatively, with appropriate presentation and proof placement.
  Unknown prior-work verdicts, unopened citations, invalid claim references and
  oversized new text are dropped and named in the advice summary; sources remain
  model-reported. Formalization candidates are used only after acceptance. A
  sketch does not verify a theorem.
- A completed letter step atomically delivers the letter in-app, with its round,
  applied accept/reject outcome (no assessment for private or pending reviews),
  the auditor as sender, and `edited=false`. It states the
  applied decision and record/reasons first, then audited feedback, confirmed
  changes, "please check" for unavailable facts, and improvement suggestions.
  Author-facing reports do not use minor/major-revision outcome labels; accepted
  reports describe contributions and extensions, refusals explain their reasons.
  Internal mathematical recommendations and historical letters stay unchanged.
  New rounds pin `letter_contract: 4`, retaining the three mathematical sections
  and leading Further directions with the rank-1 item. The note states a target's
  prior-work finding and reported opened source, never venue-verified novelty or
  internal field names. Contracts 0–3 retain their original instruction bytes.
  The My work list uses the private, version-bound `review-summary` projection;
  delivery requires a saved current letter. Internal stages remain in staff details.
  It contains no Lean results. Private review letters state completion and feedback,
  never acceptance/rejection. Manual additional letters remain available.
- Lean runs only after a delivered letter and acceptance, using advice's proved
  candidates. The binary compiles each file and checks axioms. Authors see
  statement, outcome and theorem name afterwards; no second letter is needed.
  A compiled probe is not a recorded formalization; publishing files needs the
  author's agreement.
- Author-safe rounds include payload-free stage progress: state, recorded times and
  retryability, including hidden advice and letter stages. Results, free-form errors
  and provider metadata never enter this progress projection. Only an actual delivered
  letter establishes delivery; queued author replies remain visibly awaiting re-review.
  A persisted temporary service failure adds `waiting_since` to the current round
  and review summary. Successful provider communication clears it. It preserves
  the original request identity and deadline; it is never inferred from elapsed time.
- Staff receive full review history. Submitter and linked co-authors receive
  reports, audits, sent letters and projected Lean outcomes through the existing
  referee GET; advice, drafts, provider metadata and Lean files remain private.
  After same-round letter delivery and completed audit/advice, the existing
  `research_suggestions` projection also carries rank, exact target, feasibility,
  risk and target prior-work findings for its already selected improvements.
  The value reading remains staff-only. No policy, credit or publication rule changes.
  Anyone else receives `not_found`, including readers of an accepted paper.
- Referee readings remain machine judgements under `wishpool:referee` by default
  (engine `nyxid-oracle`). Audit reports and automatic letters use the separate
  `wishpool:auditor` account by default (engine `onprem-codex` or `nyxid-cma`, with `codex-cli` only for explicit development fallback). All model output is
  untrusted and sanitised in the binary; never invent witnesses or citations.
- A referee request goes to every configured Oracle pool; the first completed
  answer is the report. The default pool is `chrono-chatgpt-pro-pool` on the
  standalone Oracle broker, reached through NyxID's proxy service `oracle`
  (`nyxid proxy request oracle api/v1/oracle/...` for the local CLI).
- The NyxID Oracle task and submission identity are durable; the worker releases
  its lease between polls without spending retries and renews a running job's
  30-minute lease about every five minutes. A lost lease fences the pending
  result. Transport completion is not mathematical verification. Model output
  is sanitised in the binary.
- In on-prem mode the venue runs a separate Linux Codex Job for each
  submission agent step. Ordinary initial readings still use the Oracle
  broker. New internal direct readings pin `onprem`. Each subsequent audit,
  advice request and letter has its own execution key, full inline input
  and independent Codex process. Only the operator may use the private
  exchange. A receipt is untrusted input for the leased worker and never
  changes a report, letter or decision by itself. See
  [operator deployment](../ONPREM_REVIEW.md).
- In CMA deployments the following steps use CMA through NyxID: audit, advice, letter,
  accepted-paper Lean probe, conjecture target generation and paper-problem
  audits. CMA network access is on. Paper TeX and needed inputs travel inline,
  split into turns above 200 KiB. A final JSON object split across assistant
  messages in one response is assembled from exact ordered bytes, within the
  existing answer bound; earlier commentary is excluded and saved terminal
  answers are not rewritten. Final messages are JSON; Lean entries carry
  every file's complete text. Answers are capped at 2,000,000 bytes.
- CMA agent/response ids, chunk progress, deadlines and terminal answers are
  durable private steps in the referee aggregate. Stable keys bind submission,
  version, statement revision, round, step and attempt. Worker restarts resume
  polling with those ids; uncertain mutations reuse the original key and body.
  Advice instruction content is not version-pinned today: it is rebuilt from the
  current advice template. Saved CMA runs pin the input digest, exact mutation
  intents and framing, not the complete advice instructions; a changed prompt
  fails the existing input-digest fence rather than replaying under new bytes.
  Settled advice stays unchanged; not-yet-admitted advice uses the current prompt,
  including in an older round. This change preserves that behavior and adds no
  advice or delivery contract number.
  Agent steps have at most 3,600 seconds. The lease heartbeat stays active.
  New CMA runs pin delivery contract 1: the final input chunk repeats bounded
  audit/advice/letter instructions and the exact response-format requirement without removing
  input bytes. Legacy saved runs retain their original framing and keys. Only a
  terminal `agent_command_queue_timeout` with explicitly empty output may retry
  its chunk once on the same agent, after saving the original response receipt,
  with a distinct durable key and within the original deadline. Live work,
  ambiguous failures and executed output are never restarted by this path.
- A worker has one compile lane, one verification lane and 1–8 remote review
  lanes (`WISHPOOL_REVIEW_CONCURRENCY`, default 2). Compile jobs never wait on
  CMA cleanup. Each job retains its own lease and cancellation fence.
- Every CMA configuration pins an inline profile or a legacy published revision.
  Before a new manuscript referee request is admitted on either the Oracle or
  direct CMA path, read-only CMA resource preflight checks the eligible
  author/operator resources without creating an agent or recording a payer.
  A step that already has a request identity or is running skips this check
  and resumes under its saved identity, even if the current workspace changed.
  A timeout, transport error, HTTP 429 or 5xx during this preflight defers
  the same job for the Oracle polling interval. The round records the first
  such deferral as `preflight_waiting_since` and exposes it as `waiting_since`
  in the round and review summary. While pending, repeated failures keep
  that time across worker restarts and spend no job attempt or automatic
  round. Success clears the wait even if PDF compilation is still pending.
  On the first further transient failure at least 30 minutes after the first
  deferral, the worker clears the wait and fails the referee step with
  `retryable: true`. The interruption enters the staff queue. The usual
  policy, settlement and retry limits apply, with the 10-minute backoff
  measured from this failure. Other preflight errors, including HTTP 404,
  clear the wait and settle the step with `retryable: false`.
  Execution admission still chooses and persists the payer in Layer 2; existing
  attempts never change identity during preflight. Resource readiness is not
  proof of working model credentials or quota.
- CMA output is untrusted: the binary writes returned Lean text into fresh
  scratch and checks it locally; the credential-free solution verifier is
  unchanged. Always stop and delete the CMA Agent after the final answer or on
  cancellation/failure, best effort with logged failures. Credentials stay in
  the transport, never in a model prompt.
- `WISHPOOL_AGENT_BACKEND=onprem|cma|codex-local` selects the carrier; configuring a
  CMA workspace defaults to CMA. `codex-local` is an explicit development
  fallback, refused on non-loopback binds. Oracle CLI and CMA CLI are also
  loopback-only. CLI children inherit only operator `PATH` and `HOME`.
  The local fallback uses fresh source/scratch copies and disables its sandbox
  network. Production CMA HTTP through NyxID accepts an operator API key scoped
  to CMA, or a user access token from the existing sealed refresh path or a mounted
  token file. NyxID/CMA enforce current authority; credential prefixes are not
  authorization. Mounted user access tokens do not refresh automatically.
  Every new configuration key must be declared in infra (§8).

- Author CMA connections use ordinary NyxID `offline_access` consent, without
  resource or service restrictions, in separate sealed `cma_review` generation
  slots. `WISHPOOL_CMA_BYOK_ENABLED` defaults false; enabling it requires NyxID,
  HTTP CMA transport, `WISHPOOL_TOKEN_KEY` and `WISHPOOL_CMA_PUBLIC_URL`.
  Authors choose an existing ready workspace owned by their NyxID subject in
  a Sandbox whose pinned profile uses `own_credentials`. Automatic provisioning
  is a follow-up. Connecting does not require hosted donations.
- Before any CMA I/O, Layer 2 durably admits the submitting author's ready
  binding for eligible submission steps or the operator default. Co-authors
  are never selected as payers; supporter attribution is separate from account custody. Replays retain the attempt's payer, generation and workspace.
  A terminal author account/auth/setup/credential/quota refusal, or an agent
  failure labelled `cause_unknown`, admits at most one recorded operator
  successor with fresh request keys. Transport errors, 429/5xx, uncertain writes,
  mathematical/JSON errors and local verifier failures never switch payer.
  Cleanup uses each attempt's original account. Private referee views expose
  only the step, ordinal, payer, sanitized reason, status and times, before letters.

Author CMA execution requires `WISHPOOL_CMA_AGENT_PROFILE` with an exact
`{"id":"agp_…","revision":1}` pin to a published agent profile readable by
both the operator and author accounts. The exact pin is retained in each
creation intent for retries. Workspace facts are fetched and decoded in Layer 3;
Layer 2 checks ownership, readiness and `own_credentials` before saving the
binding under its source revision. Refresh throttling, outages, ambiguous
refusals and concurrent token rotation remain transient, with the same payer.
Disconnect/reconnect revokes the old generation; outstanding agent cleanup is
best effort and may fail after revocation. Cleanup never substitutes operator
credentials for author resources.

CMA payer mapping (Layer 2 decides before provider I/O):

| Step | Payer and attribution |
|---|---|
| Referee audit, advice, letter, accepted-paper Lean probe | Ready submitter binding; otherwise operator |
| Standalone conjecture target, admitted paper-problem target, author-approved proved paper-statement target | Ready submitter binding; otherwise operator |
| Target faithfulness audit, including regeneration | Ready submitter binding; otherwise operator |
| Independent paper open-problem audit | Ready submitter binding; otherwise operator |
| Error-report text audit | Operator, never the author or reporter |
| Venue-agent attempt on a confirmed target | Operator account with phase-D donation attribution, never the author |
| Existing legacy CMA run | Original operator account; never retroactively charged to an author |

Operator-funded target generation, faithfulness audits, Lean probes and venue
attempts retain phase-D supporter attribution, including an operator successor.
Author-funded steps create no donation attribution. Attribution alone charges no
tokens: only a verified NyxID usage receipt can meter usage. Replays retain the
saved payer, workspace, generation and request identity. Oracle remains operator
funded; local elaboration and proof verification carry no CMA payer.

- Prose `contribution` scopes require the complete manuscript reading, including
  each material central claim, model assumptions, derivations and evidence.
  Formalization advice identifies an exact bounded `target_statement` and
  `source_location`; probes use that substatement, not the whole source excerpt.
  Whole-manuscript scopes cannot become public proposition targets.


Private project workspace runs opt into fresh inline lifecycle provisioning;
they never materialize files in the configured shared report workspace. Layer 2
binds the exact snapshot, authorization generation and owner/sandbox claim;
the leased worker restores selected size/hash-checked bytes before research
input and captures selected output before agent cleanup. Complete checkpoints
and partial/gap outcomes remain distinct. Transfers are at most 100 files,
1 MiB per file and 16 MiB total, independently of larger private storage quotas.
Unknown writes retain their original body, key and credential namespace; revoked
authority cannot promote a new checkpoint. Cleanup retires only the environment
this run freshly created, with readback under the original authority. Default
report/referee/advice/letter hooks perform no file or sandbox-retirement calls.
