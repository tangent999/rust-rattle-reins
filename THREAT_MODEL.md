# What a passing Reins report means

[简体中文](THREAT_MODEL.zh-CN.md) · [Setup](docs/local.md) · [Acceptance cases](docs/acceptance.md) · [Policy fixtures](docs/data/wsl/metrics-050.txt)

Reins is designed for a coding agent that can edit the application and has an incentive to get a passing result. It checks whether the agent weakened the rules, skipped work or changed the behavior you specified. A pass applies to the **selected packages, recorded inputs, configured checks and listed artifacts**.

## Who controls the decision?

| Setup | What you can rely on | Remaining risk |
|---|---|---|
| Agent runs `cargo reins verify` in your checkout | Fast feedback against the project lock | An agent with the same permissions can replace the lock, tool or report |
| You run a trusted CLI with `--baseline` | The local lock is compared with your approved copy | A writable copy can be replaced. The build still executes project code |
| Separate runner, protected baseline and reports | The agent cannot directly rewrite files outside its permissions | The runner, credentials, dependencies and policy still need review |

Keep authorization separate from implementation. Review the baseline before asking the agent to optimize. For an independent decision, run an approved executable by absolute path, from a controlled environment, with a baseline the agent cannot modify. Restrict write access to the reports and artifacts. Git history helps with review but does not create that separation.

Build scripts, procedural macros, tests and benchmarks can run arbitrary project code. Use an isolated environment for untrusted projects. Timeouts and mutation-test memory limits do not sandbox a build.

## What Reins checks

| Area | Enforcement | Limits |
|---|---|---|
| L0 · Source and manifests | Check configured `forbid` lints, Cargo inheritance, syntax and attempts to override compiler settings | A source audit cannot determine arbitrary program behavior or fully expand procedural macros |
| Protected inputs | Compare normalized hashes of protected files and inventories of tests, Kani harnesses and Verus items with `reins.lock` | An inventory identifies items. Review test bodies and assertion quality separately |
| L1 · Tests | Measure source coverage and whether tests catch injected changes | Executing a line says little about the assertion. Passing a threshold can leave missed mutations |
| L2 · Kani | Require contracts and harnesses on covered public functions, then verify within each harness's domain | Input generation, assumptions and loop bounds determine which executions are covered |
| L3 · Verus | Check public specifications, enforce proof coverage and run Verus with `--no-cheating` | The result depends on the stated theorem, the model and trusted implementations |
| Release behavior | Run configured examples against copied artifacts and record their hashes | A finite example covers that invocation. Rebuilding, changing inputs or replacing a binary requires a new decision |

See the [project policy](.reins.toml) for thresholds. The demo uses [Bolero property tests](crates/reins-demo/tests/bolero_properties.rs) and a [reference implementation](crates/reins-demo/src/spec_oracle.rs). Adopting L1 does not automatically write tests for your application.

### Protected changes and proof coverage

- **L0 (E1–E6).** Checks cover lint suppression, disabled or removed tests, platform-specific hiding of tests, detached member policies, compiler flag overrides and discarded results. Keeping a reviewed external lock or comparing with a trusted Git base helps detect a rewritten local baseline.
- **Kani (P2-A–E).** Reins checks for verification-only implementations, vacuous assumptions, missing function contracts or proof harnesses, out-of-tree source paths and mistaken exemptions for negated configuration conditions.
- **Verus (P3-A–F).** Checks cover divergent verification paths, unproved assumptions and trusted declarations in governed code, missing verification metadata, partial verification, unverified public functions or trait implementations and deleted proof items. The API guard rejects unchecked public preconditions under the repository policy.
- **Trusted primitives (P3-G).** Packages using `reins-proved-ops` must be L3 and keep all executable functions, including private helpers, inside `verus!`. The [kernel](crates/reins-verus-kernel/) forbids `unsafe`. Review the [primitive implementations](crates/reins-proved-ops/src/lib.rs) separately because Verus relies on their specifications. Public memory and arithmetic guards remain active in Release. A `zero_check` name makes no machine-code guarantee.

The [36 regression cases](tests/metrics/src/bin/red_team_bypass.rs) exercise known patterns. A clean control and 36 observed rejections are evidence for those cases only. The [benchmark report](docs/benchmarks.md) separates these measurements from performance claims.

## Check the strength of the specification

A contract saying “the returned index is at most the length” accepts a function that always returns zero. The [lower-bound specification](crates/reins-verus-kernel/src/spec_kernels.rs) also constrains the values before and after the returned position. That distinction matters when the array contains duplicates.

Read the input range and failure behavior with the proof. [`LZ-01` and `LZ-02`](reins-acceptance.toml) make different claims about encoded length and decoding. A proof link records which proof ran. Humans decide whether its statement matches the requirement. Review the `[contract_inputs]` section of the approved lock for tracked signatures, clauses and harness changes.

## What you still trust

- The operating system, access controls, Git, Cargo, Rust, LLVM, and the chosen build and verification environment.
- The supervisor, contract macros, protected files, tests, proof harnesses, reference outputs and specifications. The compiler and verification tools include Clippy, coverage tooling, cargo-mutants, Kani/CBMC and Verus/vstd/Z3 as applicable.
- Third-party dependencies, external build inputs and callers beyond the verified packages. Reins does not prove dependency internals, allocation success, freedom from stack exhaustion, or the absence of undefined behavior introduced by unverified callers.

`verify` fingerprints Git-tracked and non-ignored untracked inputs in the project, excluding `target/`, and includes the lock and configuration files. Ignored inputs and external state can escape this snapshot. Keep the original report, logs and listed artifacts. [Proof reuse](docs/performance.md#toolchains-and-proof-reuse) needs a separately approved digest. A hash can confirm that the bytes match. It cannot identify the author.

## Optional GitHub enforcement

For a shared repository, review [CODEOWNERS](.github/CODEOWNERS) and [the workflow](.github/workflows/ci.yml). Require pull requests and code owner approval in branch protection if changes to policy or proofs require independent sign-off. Choose required checks that run on the relevant paths. Some jobs in this repository are conditional.

This workflow reports protected changes for review. If your policy blocks such differences outright, use `cargo reins check --ci --base origin/main` with a trusted base and sufficient Git history. Plan a reviewed path for deliberate policy changes. Local users can verify projects without GitHub.
