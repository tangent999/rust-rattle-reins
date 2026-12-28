# rust-rattle-reins

[简体中文](README.zh-CN.md) · [Install the CLI](https://crates.io/crates/cargo-reins) · [Guides](docs/README.md) · [Measurements](docs/benchmarks.md)

**Give a coding agent a Rust task and keep control of acceptance.** Decide what must stay true, let the agent change the implementation, then run `cargo reins verify` locally. The report identifies the packages checked, the steps that ran and the Release files you can use. No CI service is required.

For example, an OBJ exporter should preserve every coordinate and face, reject oversized inputs without partial output and fit your memory budget. Test these requirements separately. A proof about integer formatting cannot decide whether a mesh looks right or whether buffering a file is affordable.

## Try it in your project

From a Git checkout with Rust 1.88+, Clippy and rustfmt, preview the changes first.

```sh
cargo install cargo-reins --locked
cargo reins init --dry-run
cargo reins init
cargo reins doctor
```

For an existing workspace, preview `cargo reins init -p exporter --dry-run` instead. Already configured? Start with `doctor`. To investigate a single module without changing policy, use `cargo reins init --module src/export --dry-run`. [Choose the scope and tools](docs/local.md).

1. **Owner** — Define [acceptance cases](docs/acceptance.md) using real inputs, expected outputs and failure behavior. Review the tests, specifications, dependencies and policy. Run `cargo reins lock`, commit the approved baseline and save a copy of `reins.lock` outside the agent's write access.
2. **Agent** — Change the implementation. Run `cargo reins check` for quick feedback. Compare Release programs on the same inputs, keeping a separate validation set. Leave the approved lock unchanged.
3. **Owner or trusted runner** — Use the approved supervisor and replace the example path below. Keep the exact files named in the successful report. A rebuild needs its own verification.

```sh
cargo reins verify --fresh --baseline ../approved/reins.lock
cargo reins report
```

**0** means the selected checks passed. **1** means a requirement failed. **2** means the evidence is incomplete. Only accept a current success. For a local trial without a separate baseline, `cargo reins verify` uses the project lock. An agent that can replace the supervisor, baseline and report can also change the decision. [Trust boundaries](THREAT_MODEL.md).

## Spend verification effort where it matters

| Scope | What you gain | What you still decide |
|---|---|---|
| L0 · ordinary Rust | Compiler and Clippy restrictions, syntax audits, protected files and tests | Are important behaviors represented in the tests? |
| L1 · application | Coverage and mutation scores | Which missed mutations matter to real users? |
| L2 · parser | Kani checks function contracts over harness inputs | Do the input domain and contracts include invalid data? |
| L3 · kernel | Verus proves the specified properties under its model | Does the specification express the actual result? |
| L3+ · hot loop | A verified L3 kernel may use narrowly scoped [trusted operations](crates/reins-proved-ops/README.md) | Do machine code and timings justify the extra trust? |

Start small. `inspect` can exercise callers of a module. Formal verification applies to the selected packages. To optimize, use `bench` and `compare` for explicit candidates or `explore` for a bounded search. Use `codegen` to inspect a named hot function. An unknown observation leaves the machine-code question open. [Performance workflow](docs/performance.md).

## What changed in a real exporter?

On one Core Ultra 7 270K Plus, the [Sculta case study](docs/benchmarks.md) compared original source built two ways with a separate optimized implementation. Output matched within each platform. Smaller times are better.

| Workload | Upstream `-O` | Upstream fat LTO | Sculta Reins |
|---|---:|---:|---:|
| Windows · 22 CLI cases, sum of medians | 474.33 ms | 261.51 ms | **166.41 ms** |
| WSL2 · same cases | 32.38 ms | 27.90 ms | **18.70 ms** |
| WSL2 · 10.15 GiB to null, median of 3 | 24.48 s | 19.99 s | **9.46 s** |
| WSL2 · one disk run including sync | **32.26 s** | 85.33 s | 73.14 s |

The narrower comparison isolates two edits to Sculta Reins. Grouping decimal digits and reserving output capacity reduced the median time for ten large models by **7.84%** over 13 Windows pairs. The gap to upstream also includes other implementation and build choices. Buffering can be expensive. A separate Windows trial with a 10% memory limit rejected the fastest candidate and selected upstream LTO for verification.

Reins also rejected **36 of 36** predefined policy violations on both systems and accepted the clean fixture. This measures regression coverage for those examples. See [kernel results, slowdowns and raw data](docs/benchmarks.md) and [test commands](tests/README.md).

## Find your next step

[Local setup](docs/local.md) · [Module review](docs/acceptance.md) · [Verified components](crates/reins-verus-kernel/README.md) · [Agent instructions](AGENTS.md) · [All guides](docs/README.md)

Inspired by [anthropics/rattle](https://github.com/anthropics/rattle) (Copyright 2026 Anthropic PBC, Apache-2.0). See [NOTICE](NOTICE). This project contains no copied code from that project and has no affiliation with or endorsement by Anthropic PBC.

[Apache License 2.0](LICENSE)
