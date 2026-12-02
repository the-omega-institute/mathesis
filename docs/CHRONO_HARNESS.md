# Chrono Harness in Mathesis

From the repository root, use `mise` to set up Chrono Harness.
The default installer verifies the selected release binaries against the tracked
version and SHA-256 for Linux x86-64 or macOS arm64. Setup also refreshes the
selected instruction block in `CLAUDE.md`. [Tool pins](../.config/mise/conf.d/chrono-harness.toml)

```sh
mise trust
mise run harness-setup
```

The local SDK format unit runs the `cargo fmt --check` command from the
existing SDK CI format step for the `sdk/contribute` package. Use the Rust
toolchain declared by that package with its `rustfmt` component.
[SDK CI](../.github/workflows/ci.yml)

```sh
(
  cd sdk/contribute &&
    mise exec -- chrono-harness run-command-v1 < ../../.chrono-harness/sdk-contribute-format.json
)
```

The first output line is a JSON header. Read its `exit_code` for the result
of the Cargo command. The streams following that line contain Cargo's
stdout and stderr in that order. A runner error returns exit status 2.
Keep the input declaration on one line, as required by the runner protocol.
Mathesis CI continues to run the SDK format step across all SDK packages,
and the Lean verifier and paper repositories own their proof checks.
[Runner protocol](https://github.com/chrono-harness/chrono-harness-runner/blob/c2cd4cabecebd3b1dfa7e81d37843e4dfafbc283/README.md)

## Updating the engineering scaffold

The existing-project adapter is `chrono-harness-copier` v0.1.62 at commit
`91dc2df48326cc32d4d121a7d1af914ef590a535`. The corresponding template
project was inspected at v0.1.8, commit
`5557c0020143e777c2895c86594de3f28052664b`. The answers file records the
actual Copier source and turns off generated business checks, roadmap,
GitHub templates, Dependabot and release automation.
[Copier release](https://github.com/chrono-harness/chrono-harness-copier/tree/91dc2df48326cc32d4d121a7d1af914ef590a535) ·
[Template release](https://github.com/chrono-harness/chrono-harness-template/tree/5557c0020143e777c2895c86594de3f28052664b) ·
[Mathesis answers](../.chrono-harness/template-answers.yml)

Use the published update command from a clean, committed checkout. To
upgrade Copier, replace `:current:` with the selected release tag. Review
the diff, preserve the Mathesis guide outside the generated rule block,
and update the tracked tool versions, release URLs and checksums together.
Then run setup and the SDK format unit.

```sh
uvx --from copier==9.19.1 copier update --defaults --vcs-ref :current: \
  --answers-file .chrono-harness/template-answers.yml
```

The adapter owns the installer and the Mise selection projection. Mathesis
owns the tool pins, the local format declaration and the choice of inherited
instruction IDs. The pinned Instructions tool reads the published rules feed
at setup and edits the generated block. The tracked rule selection, checked-in
guide and license describe what Mathesis adopted. Core pipeline behavior
belongs to the Mathesis Rust code.
[Adapter usage](../.chrono-harness/USAGE.md) ·
[Rule selection](../.chrono-harness/rules.json) ·
[Source and license](licenses/methodology-attribution.md)
