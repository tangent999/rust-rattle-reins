# Verify my existing Rust project without editing it

Leave source, configuration, tests, dependencies and locks unchanged. Identify the revision, effective toolchain, worktree changes and scope. If Reins is unconfigured, show `cargo reins init --dry-run`, explain what I would need to approve and report that acceptance is pending. Do not initialize or repair the project.

Review declared requirements, negative cases and evidence gaps with `cargo reins spec` when configured. Run `cargo reins verify --fresh`, adding `--baseline` with my independently approved lock if supplied. Inspect `cargo reins report` for this attempt and confirm which Release artifacts and requirements it covers.

Give me a verdict, the first actionable failure, uncovered requirements, missing tools and the exact command to repeat. Distinguish failed behavior from missing evidence. Suggest fixes separately without applying them.
