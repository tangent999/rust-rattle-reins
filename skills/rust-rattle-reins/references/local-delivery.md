# Local delivery with Reins

Install with `cargo install cargo-reins --version 0.4.1 --locked`.
Confirm `cargo reins --version` outside the Reins repository. Install the same
version in WSL when using WSL gates. For an existing 0.2.x baseline, review
the migration and preserve user files. Never rerun init to bypass a failure.

Read the project's AGENTS.md first. Run commands at the Cargo root. Use a local Git
checkout. A remote and GitHub Actions are optional. Human approval owns the scope,
test oracle, rules, trusted primitives and baseline.

## Where verification runs

Run `cargo reins doctor` to see the platform and tools for each planned check.
On Windows, `verify` uses WSL for Kani. The Windows GNU build also uses WSL
for coverage and mutation testing. The MSVC build uses WSL for those two
steps when `REINS_WSL` is set. Install the same CLI version in both environments
and rerun `verify` after upgrading.

Linux and WSL need `/usr/bin/prlimit` from util-linux. Reins chooses 1–3
workers and limits virtual address space to 512–2048 MiB per Cargo test
executable, including the unmutated baseline. Compilers, the whole VM and
native Windows tests have no such cap. Use the native Linux target without
a custom runner. Rust allocation failures earn no detection credit. Timeouts
retain their existing score.

An interrupted run or an allocation failure that leaves the verdict uncertain
returns `incomplete` (exit 2). A confirmed score below policy returns `failed`
(exit 1). Neither authorizes delivery. Use `cargo reins report` for the last
result and open the listed `mutants.log` for details. Earlier proofs remain
visible. Release cases waiting for verification are marked pending in JSON.

## Before modifying behavior

Read [the review workflow](acceptance.md) ([中文](acceptance.zh-CN.md)). Use
`cargo reins spec --proposal candidate.toml` to show the owner changes before
touching an approved baseline. Inspect caller tests with `inspect --module PATH
--caller PACKAGE`. Keep measurements and proof claims separate. Report any gaps.
English summaries are the default. Add `--lang zh` on request.

## 1. New project
Preview `cargo reins init --dry-run`. Show exactly what will be written before
initializing. Keep existing user instructions. Start with L0. Add L1 for observable
output, L2 for finite input domains and L3 for small general-purpose kernels.
Ask the owner to confirm the expected behavior, then create or refresh the lock
only with explicit permission. Commit approved protected files before check.

## 2. Existing workspace
Preview `cargo reins init -p exporter -p geometry --dry-run`. Multiple -p flags
select exactly these packages. If already initialized, propose a reviewable
[scope] change. Preserve root policy and caller tests. Use
`cargo reins inspect --module src/export` for a local AST review plus owner
tests. This exploratory result cannot certify a package. Keep integration
tests that call through the original application entry point.

## 3. Specify behavior before optimizing
Use one stable ID per requirement. Record examples and counterexamples, invalid
inputs, output tolerance and memory/latency limits. Document Kani input sizes,
unwind limits and every trusted assumption. A length bound is insufficient for
decimal conversion. Check signs, zero, extremes and malformed input. Link every
claim to a test, proof or measurement. A static clause check never proves intent.

Optional locked file `reins-acceptance.toml` for a CLI that accepts arguments:

```toml
[[case]]
id = "negative"
requirement = "Preserve the minus sign and print exactly one newline"
bin = "exporter"
args = ["-7"]
stdout = "-7\n"
exit = 0
```

Use a separate case for each error. Set stderr only when byte-exact stderr
is required. Each case runs in a new directory using the copied Release binary.
For a file-writing CLI, pass a relative output argument of output.txt. Specify
file_after for exact UTF-8 bytes and optionally file_before to seed the file.
Use equal before and after values for invalid input that must preserve it.
The per-case timeout_seconds defaults to 30 for the direct process.

## 4. Optimize within a fixed budget
For existing LZ or batch search workloads consider the optional
`cargo add reins-verus-kernel@0.4.0` library. Preserve the wire format and
duplicate-key semantics. Benchmark the sorted-vector constructor separately
from repeated lookups. CLI installation alone does not optimize application code.

Measure first. Try algorithms, layout, buffering, branching, then approved
proof-backed kernels. Avoid a new dependency unless it pays for itself. Use
`cargo reins bench PLAN.toml --out RUN.json` (Python 3.11+). Supply programs
you trust. They run with your permissions. Paths are relative to the plan.

```toml
build = "cargo +1.100.1 build --release --locked"
input = "input.txt"
expected = "expected.txt"
rounds = 11
warmup = 2
seconds = 60
max_candidates = 5
min_gain_pct = 5
strategies = ["buffer"]
# max_rss_growth_pct = 10  # requires GNU /usr/bin/time on Linux
[[candidate]]
name = "original"
program = "./before"
[[candidate]]
name = "reuse"
program = "./after"
strategy = "buffer"
```

The first program is the baseline. Feed the same input on stdin. Compare stdout
exactly and record every timing. This includes startup and I/O. Enforce thread
and architecture restrictions in the build and review, since a strategy label
does not constrain the program. Use separate plans for held-out examples.
Use `cargo reins compare RUN.json` to read the decision. Never auto-merge a winner.

Inspect a uniquely identifiable function via `cargo reins codegen BINARY SYMBOL`.
A stripped or ambiguous function, or an unresolved call, may return unknown.
Use `[[hotspot]]` with bin and symbol in the acceptance file to require absence
of direct bounds-failure references for that symbol. Never claim "zero checks"
based on symbol search. Measure the final binary.

## 5. Diagnose
Start with `cargo reins doctor --json`. For installation plans use
`cargo reins setup --level L2` in Linux/WSL. Only add --apply with permission.
Kani needs cargo kani setup. Verus needs a compatible release and vstd.
Use separate target directories for incompatible platforms. Keep the version
report on upgrades. Fix the cause of a failed gate, never lower the required tier.

## 6. Verify and deliver
Iterate with `cargo reins check`. Finish with `cargo reins verify --json`.
Re-read `cargo reins report` on unchanged inputs. Return status, scope,
evidence directory, actual proof counts and domains, exclusions, performance
losses, known gaps and artifact paths. A missing mandatory tool is incomplete.
Do not use an old successful delivery as evidence for the latest attempt.
For an independent check use a trusted installed cargo-reins executable by
absolute path and pass --baseline with a reviewed copy of reins.lock outside
the project. A separate path on the same account is not a permission boundary.
