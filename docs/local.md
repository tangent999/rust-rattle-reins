# Local verification

[简体中文](local.zh-CN.md) · [Guide index](README.md)

## 1. Install the supervisor

Use a Git checkout and Rust 1.88 or newer. The default L0 checks need Cargo, Clippy and rustfmt. Install the CLI once per environment. Run these commands in your application directory. This repository defines a development alias for `cargo reins`.

```sh
cargo install cargo-reins --locked
cargo reins --version
cargo reins doctor
```

`doctor` lists the scope, selected checks and actual versions. `setup` previews an optional tool profile and space estimate. It needs Python 3.11 or newer. Inspect the plan before using `--apply`. On Windows install the same CLI in WSL for Kani. Windows GNU also uses WSL for coverage and mutation testing. Windows MSVC uses WSL for those two checks when `REINS_WSL` is set. See [tool selection](performance.md) for Verus, offline use and switching without changing the default compiler.

## 2. Choose one scope

| Starting point | Command | Next action |
|---|---|---|
| New project | `cargo reins init --dry-run` | Review the diff, then use `cargo reins init` |
| Existing workspace | `cargo reins init -p exporter -p geometry --dry-run` | Remove `--dry-run` only after checking the selected package names |
| One expensive function | `cargo reins init --module src/export --dry-run` | Inspect its package and callers before changing code |
| Configured project | `cargo reins doctor` | Preserve its policy and existing baseline |

`init` installs English agent instructions. It does not approve the baseline. Use `cargo reins inspect --module src/export --test-filter exports --caller ui` for a targeted test. Formal acceptance applies to selected packages. The UI package outside the selection cannot inherit a proof for a kernel it calls.

## 3. Define success and approve the baseline

Start with [a behavior agreement](acceptance.md). Include the input range, expected bytes, error behavior and allowed differences. In `reins-acceptance.toml`, use `file_before` and `file_after` to check that a failed export leaves an existing file unchanged. A case uses a new directory. Its default direct-process timeout is 30 seconds.

Review `Cargo.toml`, `.reins.toml`, tests, specifications and trusted dependencies. Only the owner or an explicitly authorized operator should run `cargo reins lock` and commit the reviewed baseline. Keep a separate copy of `reins.lock` outside the checkout under independent write permissions. When changing a requirement, inspect `cargo reins spec --proposal candidate.toml` before approving any change.

## 4. Accept the executable

```sh
cargo reins check
cargo reins verify --fresh --baseline ../approved/reins.lock
cargo reins report
```

Substitute your actual external path. Omitting `--baseline` uses the project lock. Use `--json` for automation or `--lang zh` for Chinese summaries. Save the numbered report, logs and exact Release artifacts. A rebuild has a different identity until verified. Use `report` to detect stale inputs.

| Exit | Decision |
|---|---|
| 0 | Accept the listed artifacts within the reported scope |
| 1 | Correct the failed requirement or implementation, then verify again |
| 2 | Resolve a missing tool, timeout, unknown required observation or other incomplete evidence |

A successful `check`, `doctor` or `inspect` cannot authorize delivery. A failed attempt never authorizes reuse of an older success. For an independent decision, run the approved supervisor by absolute path outside the agent's write permissions.

## 5. Diagnose incomplete runs

Linux mutation testing uses util-linux `prlimit` and one to three workers. Its 512–2048 MiB address-space limit applies to each test process, including the baseline. It does not limit the compiler or the whole machine. Allocation failures earn no credit. Inspect `mutants.log` and resolve incomplete evidence. A confirmed low score remains a failure. See [trust boundaries](../THREAT_MODEL.md) and [proof reuse](performance.md).
