## Summary
<!-- Briefly describe what this PR changes and why. -->

## Related Issue
<!-- Closes #123 -->

## Checklist
- [ ] Fault isolation: `/proc`, `/sys`, and network errors degrade gracefully (no `unwrap()` on fallible I/O in runtime paths).
- [ ] Privacy & OSS hygiene: no hardcoded user paths, hostnames, internal IPs, or secrets.
- [ ] `cargo fmt --check` passes.
- [ ] `cargo clippy --all-targets -- -D warnings` passes.
- [ ] `cargo test` passes (new parsers/collectors include unit tests).
- [ ] `README*.md` updated if CLI flags, keybindings, or supported metrics changed.
