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

The existing-project adapter is the published `chrono-harness-copier` v0.1.71
at commit `9ddce56f99b8fad7182ea9de779f69a10433c957`. The original template
project was inspected at v0.1.8, commit
`5557c0020143e777c2895c86594de3f28052664b`. The answers file records the
actual Copier source and turns off generated business checks, roadmap,
GitHub templates, Dependabot and release automation.
[Copier release](https://github.com/chrono-harness/chrono-harness-copier/tree/9ddce56f99b8fad7182ea9de779f69a10433c957) ·
[Template release](https://github.com/chrono-harness/chrono-harness-template/tree/5557c0020143e777c2895c86594de3f28052664b) ·
[Mathesis answers](../.chrono-harness/template-answers.yml)

Use the published update command from a clean, committed checkout. To
upgrade Copier, replace `:current:` with the selected release tag. Review
the diff, preserve the Mathesis guide outside the generated rule block,
and update the tracked tool versions, release URLs and checksums together.
Then run setup and the SDK format unit.

The v0.1.71 update preserves all 21 selected features, `generate_check: false`,
the existing GitHub/release choices, and the Mathesis guide and business checks.
The native registration entry below installs only its three required published
tools. Before using each absolute executable it checks the platform SHA-256 and
the actual `--version` output against the adopted pin, then logs the observed
version, executable path and digest. A release prerelease tag may package its
base semantic version; its exact bytes still have to match the pinned SHA-256.
CI runs the same Rust entry and retains these observations in its original log.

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

## File and project registration

Mathesis adopts the engineering registration model of `chrono-app-template`
from commit `4adb2b19252349e5b50c304ffe8e84ee05b989f7`. The Mathesis-owned
registry records every tracked path, its owner and its declared runtime/test
inputs. The API workspace, independent verifier package, web app and each of
the five SDK packages retain their real manifest and test command.
[Reference architecture](https://github.com/ChronoAIProject/chrono-app-template/blob/4adb2b19252349e5b50c304ffe8e84ee05b989f7/docs/architecture.md)

The file graph includes cross-area consumers already visible in CI and the
Cargo manifests. Web citation fixtures reach API tests, verifier files reach
all SDK checks, layer 2 source reaches the catalog and operations SDKs, and
infrastructure inputs reach API and web checks. Verifier infrastructure also
reaches verifier and proof-harness checks. SDK changes cover the five package
checks that CI already runs together.

From a committed checkout after the ordinary tool setup, verify the native
registration and exact candidate inventory.

```sh
mise exec -- sh .chrono-harness/verify-registration.sh
```

The Mathesis operations command uses the native Git reader and registration
judge to verify the candidate tree, registry, project bindings and execution
declarations. All registered Rust commands use Rust 1.95.0 and a shared target
directory under `.chrono-harness/state/`. The profile inherits the caller's
Cargo job, incremental and debug settings. The SDK CI job additionally runs
this verification after its existing tests, using `--install-tools` to obtain
the three exact native releases and verify their tracked checksums. This runs
on pull requests selected by the existing SDK gate and on full branch pushes.

The existing CI workflow remains the required validation path, including full
tests on pushes, Cargo lint and deny checks,
MongoDB and TeX services, web lint/type/build/audit gates, image builds, and
prepared Lean verification. The registry's input closure is explicitly incomplete
until those environment and deployment gates have equivalent registered inputs
and operations. File-impact selection must be compared with those gates before
it can control required checks.
