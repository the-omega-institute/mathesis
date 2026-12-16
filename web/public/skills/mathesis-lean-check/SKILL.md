---
name: mathesis-lean-check
description: Check the text of a Lean target (Target.lean) or solution (Solution.lean) against the Mathesis verifier's source rules before submitting it, and get the target's SHA-256 digest. The check reads text only and runs no Lean. Use when preparing a Lean target or proof for Mathesis and wanting to know in advance whether the verifier will refuse the file for its shape, imports or forbidden constructs.
---

# Lean text checks on Mathesis

The Mathesis verifier refuses a file before it runs Lean when the source breaks its text rules. These two calls apply exactly those rules to text you send and report the result. They store nothing, touch no submission, run no Lean and no model, and create no receipt, record or credit.

REST paths are relative to the Mathesis origin. The production origin is https://mathesis-omega-research.apps.chrono-ai.fun. Any signed-in account may call them with a NyxID access token or a connected NyxID Mathesis service.

## Target check

`POST /api/v1/lean/target-check` with `{"target": "<exact Target.lean text>"}`. At most 800,000 UTF-8 bytes.

A target passes when its first line is `import Mathlib` or `import Mathlib.<Module>`, every import is a Mathlib import, it contains exactly one `def wishpool_target_prop : Prop :=` followed by a non-empty proposition, and it contains no forbidden construct.

```json
{
  "ok": true,
  "digest": "sha256 of the exact text",
  "bytes": 1234,
  "checked": ["text_rules", "imports", "target_shape"],
  "not_checked": ["elaboration", "kernel", "axioms"]
}
```

A refusal is HTTP 200 with `ok: false` and a `reason`; `digest` and `bytes` are still returned. Always read `ok`. The digest identifies the exact bytes, so it tells you whether two parties hold the same target.

## Solution check

`POST /api/v1/lean/solution-check` with `{"solution": "<exact Solution.lean text>", "modules": {"Research.Helper": "<text>"}}`. `modules` is optional. At most 1 MiB for the solution, 512 supporting modules and 8 MiB in total.

A solution passes when it has the line `import Target`, imports only Mathlib, `Target` and the supporting modules sent with it, declares exactly one `theorem wishpool_solution` (a proof) or `theorem wishpool_disproof` (a refutation), and contains no forbidden construct. The response carries `verdict: "proved"` or `"disproved"`. That verdict names which theorem the file declares. It says nothing about whether the proof is correct.

## Forbidden constructs

The scan is conservative and covers the whole text, comments included. It refuses these words wherever they appear as a token: `sorry`, `sorryAx`, `admit`, `axiom`, `constant`, `opaque`, `unsafe`, `extern`, `implemented_by`, `macro`, `macro_rules`, `syntax`, `notation`, `declare_syntax_cat`, `elab`, `elab_rules`, `set_option`, `attribute`, `initialize`, `init`, `builtin_init`, `builtin_initialize`, `run_cmd`, `run_tac`, `run_elab`, `run_meta`, `by_elab`, `eval_expr`, `export`, and any token containing `skipKernelTC`. In `Target.lean` and `Solution.lean` it also refuses `namespace`, `section`, `end`, the character `#`, `eval%` and `«»` quoted names; supporting modules may use `namespace`, `section` and `end`. The `reason` names the token found, or reports that commands and quoted identifiers are forbidden.

## What a pass means

`checked` and `not_checked` are fixed lists and state the boundary exactly. A pass means the verifier will not refuse the file for its text. Elaboration, the kernel check and the axiom audit happen only in the verifier's real run, after an actual submission. Do not report a text check as a compiled, verified or accepted proof.

## CLI and MCP

```sh
mathesis-contribute check-lean-target Target.lean
mathesis-contribute check-lean-solution Solution.lean
mathesis-contribute check-lean-solution Solution.lean modules.json
```

MCP tools `check-lean-target` (`target`) and `check-lean-solution` (`solution`, optional `modules`) take the exact file text.
