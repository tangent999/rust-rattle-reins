# Add Reins to an existing Rust project

[简体中文](local.zh-CN.md) · [All guides](README.md) · [Try a new project first](../README.md#quick-start)

Start from the directory containing your project's root `Cargo.toml`. Commit or set aside unrelated edits so you can see exactly what initialization changes. If the project already has `.reins.toml` and `reins.lock`, start with `doctor` and skip to [verification](#verify-a-change).

## Install the CLI

```sh
rustup component add clippy rustfmt
cargo install cargo-reins --locked
cargo reins --version
```

Use Git and Rust 1.88 or later. Skip the first command if your distribution already provides both tools. Reins itself defines [a Cargo alias](../.cargo/config.toml) for building its local CLI. Run the installed CLI from your application checkout.

## Decide what to include

| Scope | Preview | Effect |
|---|---|---|
| Entire workspace | `cargo reins init --dry-run` | Show the files and lint settings Reins would add |
| Two packages | `cargo reins init -p exporter -p parser --dry-run` | Limit adoption to the named packages |
| One module | `cargo reins init --module src/export --dry-run` | List its owner and potential callers without changing policy |

For the first two options, review the preview and run the same command without `--dry-run`. For the module option, continue with [`inspect`](acceptance.md#inspect-a-module). Check `git status --short` for new files and `git diff` for tracked changes. Review any existing lint sections that need manual integration. Agent files are in English even when the CLI uses `--lang zh`.

## Choose the smallest useful level

A new project starts at L0. Add a `[levels]` table to `.reins.toml` only when you have the tests or proof code for the higher levels. This example assumes all three packages are in scope. Replace the names with those in their Cargo manifests.

```toml
[levels]
exporter = "L1"
parser = "L2"
geometry = "L3"
```

| Level | Preparation | Extra tools |
|---|---|---|
| L0 | Fix lint and test failures | None beyond the Rust tools above |
| L1 | Exercise success and error paths and check test quality | `llvm-tools-preview`, `cargo-llvm-cov` and `cargo-mutants` |
| L2 | Add contracts and matching proof harnesses for public functions | L1 tools and Kani |
| L3 | Put verified code and specifications inside `verus!` | Coverage tools and matching Verus, Rust, vstd and solver versions |

Mutation testing normally runs on L1 and L2 packages. Set `[l3].also_require_kani` only when you also intend to maintain Kani harnesses. The [repository policy](../.reins.toml) shows a working combination.

Run `cargo reins doctor` to see the actual plan. With Python 3.11+, `cargo reins setup` previews tools, disk space and installation commands. Review them before using `--apply`. The [tool guide](performance.md#toolchains-and-proof-reuse) covers Verus and offline use.

On Windows, install the same CLI in WSL for Kani. Windows GNU also runs coverage and mutations there. Windows MSVC can use WSL for those checks by setting `REINS_WSL=1`. Check the execution platform for each step in `doctor`.

## Approve the baseline once

1. Add [acceptance cases](acceptance.md) for the behavior you depend on. Review the policy, package selection, reference implementations and tests.
2. Have the owner or an authorized reviewer run `cargo reins lock`. Inspect `reins.lock` and commit it with the approved files. `Cargo.lock` pins dependencies. `reins.lock` records protected inputs and inventories.
3. For independent review, keep a copy of `reins.lock` outside the checkout and deny the agent write access. Copying a file to another directory under the same writable account does not provide isolation.

## Verify a change

```sh
cargo reins check
cargo reins verify --fresh --baseline ../approved/reins.lock
cargo reins report
```

Replace the example path with the approved copy. For a local trial, `cargo reins verify` uses the project lock. `check` is the short development loop. `verify` also runs the required tier checks, builds Release artifacts and executes configured acceptance cases. `report` reads the latest result and checks whether it still applies.

| Exit code | Meaning | Action |
|---|---|---|
| 0 | The selected scope passed | Check exclusions and use the listed executable, including its hash |
| 1 | A requirement failed | Inspect the failing case or log. Fix the implementation or review a deliberate change in requirements |
| 2 | Evidence is incomplete | Resolve the missing tool, timeout, unknown required observation or stale report, then rerun |

Use `--json` in scripts. Save the numbered report directory and the artifacts together. If the source, baseline or executable changes, verify again. A previous success cannot approve a later failed attempt.

**If the lock differs**, compare the protected files with the approved revision. An intentional change needs review before a new lock is accepted. See [trust boundaries](../THREAT_MODEL.md).
