# Review AI-generated Rust changes without modifying them

Determine the intended base revision and compare it with the proposed changes, including staged, unstaged and relevant new files. State the exact comparison. Ask if the base is ambiguous. Leave the worktree and baseline unchanged.

Read the original requirements and tests independently. Check for weakened expectations, removed cases, ignored errors, changed build flags, narrower input domains and verification-only behavior. Check whether contracts rule out plausible wrong results. Distinguish bounded Kani results from general Verus claims. Trace changes through callers and flag untested error paths and resource regressions.

When trusted execution is available, reproduce findings with focused tests and run `cargo reins verify --fresh` against the approved policy, adding `--baseline` with my protected copy when supplied. If the project lacks a baseline, report the gap. Review any performance claim against matched builds and raw results.

Lead with findings ordered by impact. Give file and line references, observable consequences and a minimal reproduction for each. State explicitly if you found no issues. List residual risks and untested behavior separately. Do not apply fixes.
