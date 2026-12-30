# Project structure

| Path | Responsibility |
|---|---|
| \`crates/app\` | Windows desktop application, windows, menus, shell interactions, themes |
| \`crates/core\` | Shared models for fences, items, workspaces, and app configuration |
| \`crates/platform\` | Operating-system integration boundary and Explorer launching |
| \`crates/render\` | Rendering and glass-theme design tokens; native composition renderer is planned |
| \`crates/ipc\` | Versioned request/response types shared by app and CLI |
| \`crates/cli\` | Command-line client scaffold |
| \`assets\` | Application icons and brand assets |
| \`locales/en\` | English message catalog |
| \`locales/ar\` | Arabic message catalog |
| \`licenses\` | Preserved third-party license and notice files |
| \`docs/ROADMAP.md\` | Development milestones and planned work |

The workspace is managed by the root \`Cargo.toml\`; shared dependency versions are declared in \`[workspace.dependencies]\`.
