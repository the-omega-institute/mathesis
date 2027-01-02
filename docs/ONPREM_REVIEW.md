# Running submission reviews on the operator cluster

Set `WISHPOOL_AGENT_BACKEND=onprem` and the same explicit
`WISHPOOL_CODEX_MODEL` on API and worker. Keep the Oracle broker for
ordinary first readings and the existing knowledge source. Leave the public
collection runner independent. No cluster connectivity is needed for CI.
Do not switch providers beneath a live admitted request.

The worker saves the prompt digest, stage, model and deadline under the
current job lease in private review history. Polling selects submissions with
live leases from the existing queue, then checks the deadline in the Mongo
header by submission ID for both inline and GridFS histories. A worker
restart can temporarily hide an outstanding handoff until the lease is
reacquired. Its ticket and any claimed Job UID are preserved. Only a signed-in
administrator can list or claim them at `/api/v1/staff/onprem-reviews`.
GET returns opaque work identities, without prompts. POST takes a ticket
and the cluster Job UID. A claim returns the prompt once, after a revision
fence. A result requires the updated ticket, the same UID and the answer.
The adapter rechecks its lease, source and input digest before accepting a
receipt. Only the ordinary worker may parse output and file reports. A
withdrawal, replacement or stale receipt cannot authorize delivery.

Build from the API workspace with the Linux musl target installed.

```sh
cargo build --locked -p mathesis-review --bin mathesis-review-bridge
rustc --edition=2024 --target x86_64-unknown-linux-musl -C opt-level=s \
  -C panic=abort -C strip=symbols \
  crates/layer3-review/src/bin/mathesis-review-guest.rs -o /path/to/guest
```

Use the musl linker for the target. The bridge takes `--smoke` or
`--serve`, the operator's configured HTTPS Responses endpoint, the exact
model and the guest path, in that order. Supply the corresponding model
credential on standard input via the trusted local credential provider.
Never put it in a command argument, Job, repository or log. Keep the
member CLI at `~/.local/bin/agent-runtime-k8s` and authenticated NyxID
CLI at `~/.cargo/bin/nyxid`. Smoke mode checks a synthetic arithmetic
response and has no submission access. Serve mode requires a running
operator host and live member authentication. The host connects to the
provider for inference. The Job runs Codex on the full supplied text in
one turn without shell access or external search. Unavailable external
evidence must remain explicitly unverified. Very large inputs can exceed
the model context window. No partial reading substitutes for a full one.

Each step has one deterministic Job name. The bridge checks its UID,
performs a server dry run before creation and disables pod retries. The
pod verifies a pinned CLI release and guest digest before execution.
An atomic reservation in that pod precedes the single model call. On
reconnect the bridge looks for a result under the original identity.
An ambiguous inference is never dispatched again. A missing result at
deadline requires staff investigation. The pod keeps only a bounded
in-memory working directory, removes the request after completion and
exits after acknowledgment. The active deadline and TTL cover abandoned
jobs. Company cluster members with exec access can inspect active data.
Pods have no service-account mount or model credentials. Normal review
history and original manuscripts remain in private Mathesis storage.
