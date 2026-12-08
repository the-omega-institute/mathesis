# Research workspace prototype delivery status

Checked on 2026-12-08. This branch contains a historical prototype and design;
it is not a completed delivery of the full research services or a change ready to merge.

The prototype is commit `e199fb1`. Requirements and design were completed through
`ef1d312`, with the implementation design pinned to `f582626`. Statements about
existing or missing capabilities in those documents describe those local baselines.
They must not be read as a current assessment of `develop` or production.

## What this branch delivers

- A submission-bound private resource workspace with viewer/contributor/editor
  grants, attributed resource revisions and separate shared/private exports.
- Typed conjecture supplements, authenticated passive media previews and online
  revisions, including retaining supplements when only text changes.
- REST/OpenAPI, web and CLI/MCP support for the prototype.
- Confirmed requirements and an sshx-reviewed design for independent exploration,
  bounded durable execution, preprint releases and the platform-managed public
  paper repositories. Design review does not establish runtime delivery.

The branch has not implemented the proposed independent one-sentence research
lifecycle, standalone preprint lifecycle or full GitHub identity/permission/sync
integration. This statement describes this branch's work, not what other upgrades
have delivered.

## Latest develop and integration work

The inspected remote `develop` is
`f0c88c658fb3cb16df4702fd03a051cd5d419c7e`. Before this status note, it had
435 commits absent from this branch, while this branch had four unique commits.
The original checkout remains untouched; no merge or rebase has been performed.

Current `develop` already contains private research obligations, target preparation
and independent verification paths, public research views and catalog/paper-repository
publishing code. Relevant references include `docs/RESEARCH_OBLIGATIONS.md`,
`docs/contract/31-public-catalog.md`, `docs/contract/32-paper-archive.md` and
`docs/contract/37-prepared-paper-targets.md` on that remote revision. Inspecting
source establishes those code paths, not live acceptance of every capability.

There is a concrete contract collision: both branches define `ResearchView` in
`api/crates/layer2-core/src/model/research.rs` and use
`/api/v1/submissions/{id}/research`, for different purposes. Integration must preserve
the current research-obligation contract and choose a compatible workspace contract.
Re-audit the original requirements against current `develop`, then port useful
prototype changes, reconcile overlapping API/data/consent flows, and validate on
the resulting current baseline. Do not merge the old prototype over those upgrades.

## Validation scope

Implementation-stage API, web, SDK and static/build checks were reported passing
in the earlier session at the historical baseline. They have not been rerun against
the latest `develop`; real Lean/Mongo integration was not established for this
prototype. The sshx review covers the design documents only. This publication adds
status annotations, checked with `git diff --check` and local link checks; it does
not add new service execution evidence. Publishing a draft PR neither merges nor
deploys these changes.
