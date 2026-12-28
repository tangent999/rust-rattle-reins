# Tune a measured hot path in my Rust project

Use my workload, resource limits and timing target. If no workload is specified, identify a representative operation from the application and confirm that it dominates a profile. Establish the correct output independently. If there is no approved Reins baseline, present a setup proposal before modifying code.

Compare the current implementation against focused alternatives. Isolate construction from reuse, computation from I/O and algorithm changes from compiler settings. Check whether a faster inner loop improves real end-to-end latency. For each candidate, show the measured trade-offs, including peak memory. Keep only a verified improvement within budget. Provide the plan, samples and commands I can rerun.
