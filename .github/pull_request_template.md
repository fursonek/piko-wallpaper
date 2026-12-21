## What and why

<!-- What does this change, and what problem does it solve? Link the issue: "Closes #123". -->

## How it was tested

<!-- Commands you ran, and for platform or rendering changes: Windows build, GPU, monitor setup. -->

## Checklist

- [ ] `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass
- [ ] New logic has tests
- [ ] No extra work while the wallpaper is idle or hidden (or the impact is explained above)
- [ ] Format or IPC changes have an accepted RFC and update `spec/` / `PROTOCOL_VERSION`
- [ ] Changes a user would notice are listed under "Unreleased" in `CHANGELOG.md`
