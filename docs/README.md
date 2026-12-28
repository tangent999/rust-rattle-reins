# Using Reins

[简体中文](README.zh-CN.md) · [Project overview](../README.md) · [Quick start](../README.md#quick-start)

## What do you want to do?

| Goal | Guide | What you'll have at the end |
|---|---|---|
| Give a coding agent a concrete task | [Agent prompts](../README.md#agent-prompts) | A ready-to-paste prompt for optimization, verification, development or review |
| Try Reins without changing an existing project | [Run the greeting example](../README.md#quick-start) | A passing build and a reproducible output mismatch |
| Adopt it in an existing workspace | [Local setup](local.md) | A reviewed package list, toolchain and baseline |
| Check one module and its callers | [Module inspection](acceptance.md#inspect-a-module) | A list of affected files and targeted test results |
| Tell an agent what must stay true | [Executable acceptance cases](acceptance.md) | A case that catches partial output or a damaged file |
| Decide between implementations | [Performance guide](performance.md) | A paired comparison with a memory limit and validation inputs |
| Check the performance claims | [Sculta and kernel benchmarks](benchmarks.md) | Raw trials, controls and reproduction steps |
| Decide what a pass means | [Threat model](../THREAT_MODEL.md) | The assumptions behind the result and the checks you still own |

## Which package do I need?

Install [`cargo-reins`](../crates/cargo-reins/README.md) to verify a project. The libraries below are optional. You can also use the kernel library without the CLI.

| Package | Use it for |
|---|---|
| [`reins-contracts`](../crates/reins-contracts/README.md) | Writing preconditions, postconditions and loop invariants for Kani |
| [`reins-verus-kernel`](../crates/reins-verus-kernel/README.md) | Calling a verified codec, search, gather, sparse matrix or decimal routine from ordinary Rust |
| [`reins-proved-ops`](../crates/reins-proved-ops/README.md) | Implementing an L3 kernel with Verus specifications for low-level operations |

## Follow a working example

- **Bounded proof.** Read the [reference codec](../crates/reins-demo/src/spec_oracle.rs), [optimized implementation](../crates/reins-demo/src/fast_codec.rs) and [Kani harnesses](../crates/reins-demo/tests/kani_proofs.rs) together. Check the input sizes before interpreting the result.
- **Deductive proof.** Compare the [codec specification](../crates/reins-verus-kernel/src/spec_codec.rs) with the [encoder](../crates/reins-verus-kernel/src/encode_kernel.rs). The [acceptance file](../reins-acceptance.toml) links specific requirements to their proof targets.
- **Application behavior.** Run the [test suites](../tests/README.md). Their decimal exporter and independent consumer exercise both valid and invalid input.

[Agent contract](../AGENTS.md) · [Agent skill](../skills/rust-rattle-reins/SKILL.md) · [Release notes](../CHANGELOG.md) · [Archived measurements](performance-0.3.1.md)
