# Optimize my Rust project with Reins

Find the bottleneck that costs users the most time. Implement and test an improvement, keeping public APIs, compatibility, error handling and outputs intact. Start by reading the package graph and running the original tests. Preserve a reference implementation for differential tests.

If Reins is missing, preview `cargo reins init --dry-run`. Propose the smallest useful package scope and executable acceptance cases. Show me the changes and get approval before initialization and the first baseline. Preserve an existing setup.

Use L0 for general code, L1 for tested business behavior, L2 for bounded contracts and L3 for small kernels with precise specifications. Keep formal work focused. Explain each theorem, its assumptions and which wrong answers it rules out. Deliver a before/after table and a reproducible recommendation.
