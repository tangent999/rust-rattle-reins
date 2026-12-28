# Reins guides

[简体中文](README.zh-CN.md) · [Project overview](../README.md)

| Task | Start here | What to look for |
|---|---|---|
| Set up a checkout | [Local verification](local.md) | Exact packages, required tools and who approves the baseline |
| Describe behavior | [Acceptance cases](acceptance.md) | Normal inputs, boundary values, rejection and unchanged outputs |
| Work on one slow function | [Module inspection](acceptance.md) | The owner package and its callers |
| Compare implementations | [Performance experiments](performance.md) | Exact output, paired trials, peak memory and workload limits |
| Read the numbers | [Benchmarks](benchmarks.md) | Controls, raw measurements, regressions and uncertainty |
| Review assurance | [Threat model](../THREAT_MODEL.md) | What a clean result covers and what you still have to review |

## Components and maintenance

- [CLI](../crates/cargo-reins/README.md) · [Contracts](../crates/reins-contracts/README.md) · [Trusted operations](../crates/reins-proved-ops/README.md) · [Verified kernels](../crates/reins-verus-kernel/README.md)
- [Test commands](../tests/README.md) · [Release notes](../CHANGELOG.md) · [Archived kernel measurements](performance-0.3.1.md)

## Working with an agent

The [agent contract](../AGENTS.md) and [skill](../skills/rust-rattle-reins/SKILL.md) are maintained in English. Keep the acceptance criteria under your control. Try this request in a project that already has a baseline.

> Optimize only the export module. Preserve the public interface, error behavior and output bytes. Check the calling application. Compare Release builds on my inputs and a separate validation set. Reject changes that increase peak memory by more than 10%. Run fresh verification against my external baseline. Return the exact executable path, report and measurements, including failures. Keep the original implementation if the speedup is uncertain.
