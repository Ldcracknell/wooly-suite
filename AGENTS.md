# Wooly Suite — Agent & Contributor Instructions

`wooly-suite` is the central design system and shared Rust library workspace for every `wooly-*` desktop application (`wooly-paint`, `wooly-docs`, and future Wooly apps).

## Core Principles
1. **Keep it simple and robust.** Only put genuinely cross-app primitives here (`wooly-ui`, `wooly-settings`, `wooly-updater`). Do not add app-specific domain logic (image compositing, rich-text layout, etc.).
2. **Code and spec move together.** Any change to colors, spacing, radii, typography, widgets, chrome, or standard modal dialogs MUST update [DESIGN.md](./DESIGN.md) in the same commit.
3. **Preserve backward compatibility for consumer apps.** Consumer apps pin a git tag (`vX.Y.Z`) in `Cargo.toml`. Avoid breaking public signatures casually; prefer additive helpers or bump the version cleanly.
4. **Test every standard dialog & widget.** Add or update tests in `crates/wooly-ui/tests/dialogs_kittest.rs` and unit tests in `wooly-settings` / `wooly-updater` whenever adding or changing shared behavior, and keep `crates/wooly-ui/examples/gallery.rs` up to date.

## Verification Checklist
Before committing or tagging a release in `wooly-suite`:
```bash
cargo test --workspace --all-targets
cargo clippy --workspace --all-targets
```
Zero warnings and 100% passing tests are required.
