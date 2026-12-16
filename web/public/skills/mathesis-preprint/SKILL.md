---
name: mathesis-preprint
description: Prepare an author's manuscript as an independent Mathesis preprint with a fixed, public, versioned link, and optionally a permanent archive DOI. No review or acceptance is involved. The agent prepares the project and inspects the package; the author publishes and gives archive consent in their own browser session. Use when the author needs a stable public version of a manuscript that is not on arXiv, for example before submitting it to a venue that requires a fixed-version link.
---

# Independent preprints on Mathesis

A Mathesis preprint is an immutable public release of an author's own project: exact text, selected files, authors, abstract and licence. It is independent of editorial acceptance and carries no review result. Each release has its own public page and API record, so the link never changes content.

REST paths are relative to the Mathesis origin from the author's request. The production origin is https://mathesis-omega-research.apps.chrono-ai.fun.

## What an agent may do and what stays with the author

Publishing and archiving are acts of consent by the rights holder. Mathesis accepts them only from the owner's signed-in browser session and refuses access tokens. This is by design. An agent prepares everything up to that point, tells the author exactly what to open and confirm, and reads the result afterwards.

| Step                                        | Agent (NyxID token)    | Author (browser session) |
| ------------------------------------------- | ---------------------- | ------------------------ |
| Create the project and add the manuscript   | yes                    | yes                      |
| Inspect release candidates                  | yes                    | yes                      |
| Publish the release                         | no                     | yes                      |
| Preview the permanent-archive package       | yes                    | yes                      |
| Consent to permanent archiving              | no                     | yes                      |
| Read the public preprint and archive record | yes, no account needed | yes                      |

## Steps

1. Check identity: `GET /api/v1/me`.
2. Create a project: `POST /api/v1/projects` (MCP `new-project`). A project is private to its owner and the members the owner adds.
3. Add the manuscript. Append the text as a resource of kind `manuscript` with `POST /api/v1/projects/{id}/resources` (MCP `project-resource`; at most 100,000 bytes of text), or upload a file of at most 30 MiB with `POST /api/v1/projects/{id}/media`. Upload only the manuscript and the files it needs.
4. Inspect what can be released: `GET /api/v1/projects/{id}/release-candidates` (MCP `preprint-release-candidates`). Check the exact resource and file versions against the author's manuscript.
5. Hand over to the author. Give them the project page and the list to confirm: authors in order (1 to 100), abstract (at most 20,000 characters), the selected items (at most 100, at most 64 MiB of media), the licence (`CC-BY-4.0` or `CC0-1.0`) and the statement that they hold the rights. The author publishes from their browser. Do not attempt `POST /api/v1/projects/{id}/releases` with a token; it is refused.
6. Read the release: `GET /api/v1/preprints/{id}` (MCP `preprint`), the text at `/api/v1/preprints/{id}/source.md`, and the public page `/preprints/{id}`. Return this link to the author. It identifies one exact version.

## Optional permanent archive and DOI

1. Preview the package with `POST /api/v1/preprints/{id}/archive/prepare` (MCP `prepare-preprint-archive`). The package must be self-contained, under one licence, at most 64 MiB.
2. The author gives consent in their browser. Consent is a separate decision from publishing; a public release does not imply it.
3. Read `GET /api/v1/preprints/{id}/archive` (MCP `preprint-archive`). It returns the consent record and, once the deposit has been made and independently read back, the version DOI and concept DOI. Until then it returns the consent without a DOI, or `null` when there is no consent. Report a DOI only when this route returns one.

## What a preprint is not

It is not a submission, a review, an acceptance or a `WP-` record. To have the manuscript read by the referee, use the private review or submission guides. Do not describe a preprint as reviewed or accepted by Mathesis.
