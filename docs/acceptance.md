# Turn a requirement into a test

[简体中文](acceptance.zh-CN.md) · [All guides](README.md) · [Local setup](local.md)

“Handle bad input correctly” leaves an important question unanswered. If the program encounters an invalid value halfway through an export, what happens to the existing file?

The [decimal exporter](../tests/metrics/src/bin/decimal_export.rs) must exit with code 1, print nothing to stdout and leave the old file intact. You can review that behavior without reading Rust or a proof.

## Write the case

This case comes from [`reins-acceptance.toml`](../reins-acceptance.toml) in the repository root. In your own project, use the name of your binary and its real arguments.

```toml
[[case]]
id = "decimal-preserve"
requirement = "An invalid value must leave the existing output unchanged"
bin = "decimal_export"
args = ["--output", "output.txt", "42", "invalid"]
stdout = ""
exit = 1
file_before = "保留旧文件\r\n"
file_after = "保留旧文件\r\n"
```

Reins creates `output.txt` in a fresh directory and runs the Release program there. The first valid number makes it possible to catch an implementation that writes a partial result. Reins compares the file bytes after the program exits, including the original CRLF. An implementation that clears the file and returns the right error code still fails.

- `stdout` and `stderr` are checked only when specified. An empty string requires zero bytes. Omitting `exit` expects success.
- `file_before` sets the initial contents. `file_after` asserts the final contents. The example passes a relative path in `args`.
- `max_ms` covers one wall-clock invocation, including startup and polling. Use [paired trials](performance.md) to make performance claims.

## Check that the case rejects a bad result

Add this block to a **copy** of the complete file called `candidate.toml`.

```toml
[[counterexample]]
id = "file-truncated"
case = "decimal-preserve"
file_after = ""
```

```sh
cargo reins spec
cargo reins spec --proposal candidate.toml
cargo reins spec --proposal candidate.toml --json
```

The proposal command leaves the active file alone. Look for `"rejected": true` on `file-truncated` in the JSON output. It means the case catches an empty file. This substitutes a wrong observation into the comparison. It does not run a broken exporter. A difference only on an unchecked channel will be missed and fails review.

## Read the evidence behind a requirement

A `[[requirement]]` links a human description to case IDs through `cases` or to a specific proof through `proof` and `proof_scope`. The repository illustrates the difference.

| ID | Evidence | What you can conclude |
|---|---|---|
| `DEC-02` | `decimal-preserve` | The tested invocation left the file unchanged |
| `LZ-01` | [Kani harness](../crates/reins-demo/tests/kani_proofs.rs) | The encoded length bound holds for empty inputs and inputs of exactly two bytes, with unwind bound 4 |
| `LZ-02` | [Verus encoder](../crates/reins-verus-kernel/src/encode_kernel.rs) | Decoding the encoded bytes with the specified decoder recovers the input in the model |

A requirement without evidence blocks acceptance. Use the exact proof ID shown by `spec --json` and document assumptions and bounds. Review `requirements[].evidence` and `gaps` in the verification report. The tool cannot decide whether the theorem captures your intention.

`inputs`, `errors`, `tolerance`, `resources` and `performance` explain the requirement. Put enforceable conditions in cases, proof clauses or benchmark plans. A tolerance description alone does not enable approximate comparisons. `oracle` names the reference and never executes a command. An optional `[requirement.zh]` supplies translated descriptions.

## Inspect a module

You can start before adopting Reins across a workspace. Replace the paths and package names with your own.

```sh
cargo reins init --module src/export --dry-run
cargo reins inspect --module src/export --test-filter exports --caller ui
```

The preview reports the owner, files and possible uses of exported names. It also flags unreadable files. Macros, aliases and dynamic dispatch can hide callers. Common names can produce false matches.

`inspect` audits the selected source and runs the owner's tests. A filter must match at least one test. Without a filter, check that the reported count is useful. Repeat `--caller PACKAGE` for each consumer whose full test targets should run. These commands leave the policy and lock unchanged.

When extracting an L3 kernel, keep the public API stable. Exercise both paths through the caller and compare their output and errors on the same inputs. Measure construction and reuse separately.

## Give the agent a concrete task

> Optimize only the export module. Keep the public API, output bytes and failure behavior. Verify that invalid input leaves the existing file intact. Run the caller's tests. Compare Release binaries on my examples and a separate validation set. Reject a peak memory increase above 10%. Leave my baseline unchanged. Return the verification report, executable path and raw timings, including rejected candidates.

Review any proposal that removes a case, narrows the input domain or relaxes error handling. After approval, follow [the baseline and verification steps](local.md#approve-the-baseline-once).
