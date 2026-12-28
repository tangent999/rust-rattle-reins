## Keep the acceptance criteria independent

- Follow the project's `AGENTS.md` and `skills/rust-rattle-reins/SKILL.md` when present. Check `cargo reins --version`. In a configured project, use `cargo reins doctor` to identify the packages, levels, missing tools and exclusions. Report any gap between that scope and my request.
- Preserve my changes, approved policy, tests, oracle, proof obligations and `reins.lock`. Never run `cargo reins lock`, use `--allow-spec-edit`, approve your own digest, lower a level, skip a failure or special-case the verifier or benchmark. Propose any necessary change to protected inputs separately for my approval. Do not introduce unsafe code.
- Use a trusted environment for builds and tests. Keep the evidence outside the source tree. Do not publish, push or merge without my permission.
- Report in my language. Explain the observed behavior, evidence and limits in plain terms. Include commands, scope and failures. When verification runs, include its exit code, report path and any delivered artifact paths and SHA-256 hashes. Exit 0 covers only the recorded scope. Exit 1 means failure and 2 means incomplete. Never substitute a previous success.
