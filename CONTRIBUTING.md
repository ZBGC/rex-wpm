# Contributing to rex-wpm

Thank you for helping improve **rex-wpm**!

## The Critical Rule

**You must understand your code.** Please read our [AI Usage Policy](AI_POLICY.md) before opening an issue or pull request.

## Local Checks Before Submitting a PR

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
```

## Guidelines

- Open an issue first before larger UX or architecture changes.
- Keep `src/engine.rs` pure and IO-free so typing metrics remain 100% unit-testable.
- Avoid `.unwrap()` and `.expect()` outside `#[cfg(test)]`.
- If you change UI flows, consider updating `demo/demo.tape` so the VHS showcase stays accurate.
