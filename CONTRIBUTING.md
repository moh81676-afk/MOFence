# Contributing

Thanks for your interest in MO Fence. The project is under active development; please keep changes focused and preserve the Windows desktop experience.

## Before submitting changes

1. Explain the problem or improvement in the pull request.
2. Keep platform-specific Windows code behind the appropriate crate boundary.
3. Avoid adding dependencies for small utilities or decorative effects.
4. Preserve accessibility, keyboard interaction, and reduced-motion behavior.
5. Keep third-party notices and licenses intact when adapting external material.

## Local validation

Run the following from the repository root on a supported Windows development environment:

\`\`\`powershell
cargo fmt --all -- --check
cargo test --workspace --locked
cargo build --workspace --release --locked
\`\`\`

When a change affects the desktop shell, also manually test fence creation, movement, resizing, file drops, Peek, persistence after restart, and multiple display scaling settings.
