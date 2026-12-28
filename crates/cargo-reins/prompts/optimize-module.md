# Optimize only `{{module}}` in my Rust workspace

Limit source edits to `{{module}}`. Keep the original public interface and behavior, including failure paths. From the workspace root, preview `cargo reins init --module "{{module}}" --dry-run`. Identify the owning package and real callers. If the selection is ambiguous, resolve it with me before editing. If package enrollment is needed, propose it separately.

Run `cargo reins inspect --module "{{module}}"` and repeat with `--caller` for affected caller packages. Check the number of tests actually run. Exercise the original entry point. Keep policy and other modules unchanged. Report the changed paths and any callers you could not test.

Compare the module, its callers and the complete application. A local inspection cannot certify the package. Run formal acceptance over the configured packages before recommending the change.
