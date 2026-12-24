# rust-rattle-reins

[中文说明 (README.zh-CN.md)](README.zh-CN.md)

**Compile-time reins for AI-generated Rust — bringing the formal-engineering philosophy of Anthropic's [Rattle](https://github.com/anthropics/rattle) into standard, cross-platform Cargo/Rust.**

> **Positioning**: `rust-rattle-reins` is an AI-first Rust project template and governance harness. You freely use the existing Rust standard library and `crates.io` ecosystem without verifying third-party dependencies, while placing **strict, un-bypassable compile-time and verification-time guardrails** over the code AI generates inside your own workspace.

---

## Why `rust-rattle-reins`?

Anthropic's research preview [anthropics/rattle](https://github.com/anthropics/rattle) demonstrated a compelling paradigm for the AI coding era: humans review a tiny specification, AI writes aggressively optimized systems code, and machine-checked rules guarantee zero undefined behavior, zero panics, and full equivalence to the spec.

However, upstream Rattle is an unmaintained research preview restricted to **x86-64 Linux**, requires a 4–6 hour Bazel bootstrap, and cannot use Cargo or `crates.io`.

`rust-rattle-reins` distills Rattle's most impactful engineering mechanisms into **100% standard, portable Rust**:

| Concern | Upstream `anthropics/rattle` | `rust-rattle-reins` |
|---|---|---|
| **Platform & CPU support** | x86-64 Linux only | **Windows, macOS, Linux** (`x86-64`, `ARM64` / `aarch64`, etc.) |
| **Build & Ecosystem** | Custom Bazel monorepo (no Cargo / `crates.io`) | **Standard Cargo** (use `serde`, `tokio`, `rayon`, etc. freely) |
| **Third-party crates** | Requires FFI axioms or porting | **Zero burden** — lints govern only *your* workspace crates |
| **Compile-time safety gate** | AnTT proof obligations on `+`, `[i]`, `as`, `unsafe` | Hard **`forbid`** lints (cannot be silenced via `#[allow]`) + typestate + invariant newtypes |
| **AI anti-cheating** | AnTT kernel rejects proof holes / axioms | Pure-Rust `cargo reins` supervisor blocks `#[allow]`, `#[ignore]`, `todo!`, and spec tampering |
| **Performance + Correctness** | Plain reference + verified fast/SIMD impl | **Plain Oracle + Fast Impl** differential testing + heuristic/validator split + optional **Miri** & **Kani** |

---

## Cross-Platform Compatibility

All core tooling (`reins-contracts`, `reins-demo`, and the `xtask` supervisor `cargo reins`) is written in **pure Rust with zero external dependencies and zero OS-specific shell scripts**.

| Platform / Arch | `cargo reins verify` (Audit + Tamper + Fmt + Clippy `forbid` + Oracle Tests) | `--miri` (UB Checker) | `--kani` (Formal Model Checker) |
|---|---|---|---|
| **Windows (x86-64 / ARM64)** | Full native support | Native (`+nightly miri`) | Via WSL2 |
| **macOS (Apple Silicon / Intel)** | Full native support | Native (`+nightly miri`) | Native |
| **Linux (x86-64 / ARM64)** | Full native support | Native (`+nightly miri`) | Native |

---

## Repository Layout

```text
rust-rattle-reins/
├── Cargo.toml                         # Workspace + un-bypassable `forbid` lints
├── .cargo/config.toml                 # `cargo reins` cross-platform alias
├── AGENTS.md                          # Universal AI agent rules & constraints
├── CLAUDE.md                          # `@AGENTS.md` pointer (Claude Code convention)
├── NOTICE                             # Upstream attribution (anthropics/rattle, Apache-2.0)
├── skills/
│   └── rust-rattle-reins/
│       ├── SKILL.md                   # Drop-in Agent Skill for AI coding assistants
│       └── references/
│           ├── workflow.md            # Spec-first optimization guide
│           └── lint-cheatsheet.md     # Idiomatic fixes for every `forbid` lint
├── crates/
│   ├── reins-contracts/               # Zero-dep `#![no_std]` contracts (`requires!`, `ensures!`, `invariant!`, `NonEmptySlice`, `BoundedUsize`)
│   └── reins-demo/                    # Complete reference demo:
│       ├── src/spec_oracle.rs         #   Protected Plain Oracle (human-auditable wire format spec)
│       ├── src/fast_codec.rs          #   Zero-panic, zero-unchecked-index fast codec (heuristic/validator split)
│       ├── src/typestate.rs           #   Compile-time typestate & linear-like resource protocol
│       ├── tests/spec_equivalence.rs  #   Protected differential & round-trip fuzz tests
│       └── tests/kani_proofs.rs       #   Optional `#[cfg(kani)]` formal verification harnesses
└── xtask/                             # Zero-dependency cross-platform supervisor (`cargo reins`)
```

---

## Quick Start

Requires Rust **1.85+** (with `clippy` and `rustfmt`, included in the default `rustup` profile).

```sh
# Run the full AI governance verification pipeline (Windows / macOS / Linux)
cargo reins verify

# Run only anti-cheating source & protected-spec tamper checks
cargo reins audit

# Run with optional deep verifiers (if installed)
cargo reins verify --miri
cargo reins verify --kani

# When a HUMAN intentionally edits Cargo.toml lints or protected spec_*.rs files:
cargo reins verify --allow-spec-edit
```

---

## How the 4 Layers of Reins Supervise AI Code

1. **Compiler-Level Hard Lock (`forbid`, never `deny`)**:
   In `Cargo.toml`, `[workspace.lints]` sets `unsafe_code`, `unused_must_use`, `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented`, `dbg_macro`, `indexing_slicing`, `arithmetic_side_effects`, `cast_possible_truncation`, `cast_sign_loss`, `cast_possible_wrap`, and `float_cmp` to **`forbid`**. Even if an AI tries to add `#[allow(...)]`, `rustc` rejects the `#[allow]` attribute itself.
2. **Anti-Cheating & Spec-Tamper Supervisor (`cargo reins`)**:
   - Scans `crates/**/*.rs` for bypass attempts (`#[allow]`, `#[ignore]`, `todo!`, `unimplemented!`, `dbg!`).
   - Inspects `git status` and fails if AI silently modifies `Cargo.toml`, `crates/reins-contracts/`, `xtask/`, or any protected specification file (`**/spec_*.rs`) without explicit human opt-in (`--allow-spec-edit`).
3. **Plain Oracle + Heuristic/Validator Split (`crates/reins-demo`)**:
   - `spec_oracle.rs` defines a compact, obvious reference decoder.
   - `fast_codec.rs` splits untrusted match-finding heuristics (`HashWindowHeuristic`) from a tiny, strictly validated emitter (`ValidatedEmitter`) — directly modeled on `anthropics/rattle/examples/zlib`.
   - `tests/spec_equivalence.rs` runs 6,000+ deterministic round-trip and hostile-stream differential tests proving `decode_fast` matches `decode_oracle` bit-for-bit (including exact error variants).
4. **Executable Contracts & Optional Formal Verification (`reins-contracts`)**:
   - `requires!`, `ensures!`, and `invariant!` check contracts during tests, compile to zero overhead in release builds, and automatically lower to `kani::assume` / `kani::assert` when verified with AWS Kani.

---

## Using with AI Coding Agents

Point your AI coding assistant (Antigravity, Claude Code, Cursor, Codex, etc.) at this repository:
- It automatically picks up [AGENTS.md](AGENTS.md) / [CLAUDE.md](CLAUDE.md).
- Copy or load [skills/rust-rattle-reins/SKILL.md](skills/rust-rattle-reins/SKILL.md) as an Agent Skill.
- Require the agent to finish every task with a passing `cargo reins verify`.

---

## Attribution & Inspiration

This project is an independent, standard-Rust engineering framework inspired by:

- **[anthropics/rattle](https://github.com/anthropics/rattle)** (Copyright 2026 Anthropic PBC, licensed under Apache-2.0):
  - Threat-model philosophy of supervising untrusted/shortcut-seeking code generators (`rattle/docs/THREAT_MODEL.md`)
  - Plain Oracle vs. Fast Implementation and Heuristics vs. Narrow Validator architecture (`rattle/examples/zlib`, `rattle/examples/ray_tracer`, `skills/rattle/references/large.md`)
  - Compile-time discipline against unchecked indexing, silent overflow, and invalid states (`rattle/docs/GUIDE.md`)
  - Agent documentation structure (`AGENTS.md`, `CLAUDE.md`, `skills/`)

See [NOTICE](NOTICE) for full attribution details. `rust-rattle-reins` contains no copied code from `anthropics/rattle` and is not affiliated with or endorsed by Anthropic PBC.

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
