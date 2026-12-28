# Build a Rust project from my requirements

Translate my request into a short list of observable outcomes. Identify inputs, outputs, errors, file effects, compatibility and resource limits. Clarify any missing behavior that would change the design. Show a normal example, an edge case and a wrong result each important requirement must reject.

Work in the agreed directory. Preserve existing files. Start with a minimal Cargo project under Git and preview `cargo reins init --dry-run`. Propose package levels and executable tests before implementing the main behavior. Use L0 by default, L1 for important tested behavior, L2 for bounded contracts and L3 for carefully specified kernels when warranted. Get my approval for initialization, protected specifications and the initial baseline.

Implement the feature in safe Rust against the approved examples. Add meaningful negative tests and run the real Release entry point when available. Use `cargo reins check` for feedback and `cargo reins verify --fresh` for delivery after baseline approval. Give me a quick start, sample input and output, test evidence and any unresolved limitations.
