# Review a change before accepting it

[简体中文](acceptance.zh-CN.md)

Use Reins 0.4.0 from the project root. The commands below are local. A remote repository is optional.

## Start with one slow module

```sh
cargo reins init --module src/export --dry-run
cargo reins inspect --module src/export --test-filter exports --caller ui
```

Replace the directory with a single Rust file if desired. The preview lists the owner, files, exported names used elsewhere and unreadable caller files. These are candidate references based on syntax. Macros, dynamic dispatch and aliases can hide calls. A common name may produce extra matches. No scope or lock is written.

Inspection audits the selected sources and runs the owning package's tests. A filter must execute at least one test. Repeat `--caller PACKAGE` to run the full test targets of consumers through their existing interfaces. With no filter, a package with no tests is shown as zero. Inspect the counts. Neither command grants package assurance.

For an L3 kernel, agree on the extraction boundary before moving code. Retain the original public API and dispatcher. Compare outputs and errors on the same corpus through the old and new paths. Measure construction and repeated calls. Keep the previous implementation available until acceptance so the dispatcher can be switched back. If extraction is declined, continue using inspection.

## Write a one-page behavior agreement

Agree on inputs, results, invalid inputs, equality criteria, memory and timing before changing implementation. Save the following as `reins-acceptance.toml` for a binary named `exporter` that prints one number. Replace the values with reviewed expectations.

```toml
[[requirement]]
id = "DEC"
title = "Signed decimal"
inputs = "The argument -7"
errors = "No invalid input claim"
tolerance = "Exact bytes with LF"
resources = "No allocation claim"
performance = "One invocation under 5 seconds"
cases = ["negative"]
oracle = "Reviewed output bytes"

[[case]]
id = "negative"
requirement = "Print minus seven"
bin = "exporter"
args = ["-7"]
stdout = "-7\n"
max_ms = 5000

[[counterexample]]
id = "lost-sign"
case = "negative"
stdout = "7\n"
```

Optional `[requirement.zh]` immediately after the requirement supplies translated title, inputs, errors, tolerance, resources, performance and optional proof_scope. Text describes the intent. Only linked observations and configured gates execute. The oracle label is a reference, never a command. A tolerance description does not enable approximate comparison. Case assertions remain exact. For file preservation use a relative output argument `output.txt`, `file_before`, `file_after` and the expected `exit`. The default exit is 0. Explicit `stderr` checks exact error output. `max_ms` measures one wall-clock invocation including process startup and polling. Use repeated benchmarks for speed claims.

A counterexample substitutes independent wrong observations for one case. Unspecified channels retain the expected values. A difference only on an unchecked channel is a miss. A miss fails review and acceptance and names the linked requirement. This tests the example oracle, without claiming to test arbitrary faulty implementations.

## Compare, verify and deliver

```sh
cargo reins spec
cargo reins spec --proposal candidate.toml
cargo reins spec --json
cargo reins verify
cargo reins report
```

A proposal is a complete candidate file. Review the old and new values before replacing anything. The active file stays unchanged. Look for dropped cases, narrower inputs, changed tolerance or weaker error handling. Static hints flag suspicious clauses. A preview does not run proofs. Inspect the contract IDs in JSON. To link a proof, add `proof` with one exact ID and `proof_scope` with the reviewed input range, assumptions and unwind bounds on a requirement. A proof link combines an inventory target with a successful verification of its package. It cannot establish that prose matches the theorem.

A requirement with no evidence blocks formal acceptance. Version 0.3 case-only files remain supported. Have a human review and authorize any new baseline. The optional `[contract_inputs]` lock section tracks L2 signatures, clauses and harnesses and L3 public signatures with their parsed clauses. Existing locks without this section do not detect that drift. Establish a reviewed new baseline before using proof links. Do not regenerate it to silence a discrepancy.

Review `requirements[].evidence` and `gaps`. JSON schema 2 uses `passed`, `failed`, `incomplete` and `diagnostic`. Scripts reading older status strings must migrate. Use `--lang zh` for Chinese summaries. Machine keys, user data, raw compiler output and verifier logs keep their original language. Reverify after upgrading. Do not reuse old receipts as current evidence.
