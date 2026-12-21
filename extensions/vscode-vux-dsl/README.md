# VectorUX DSL — VS Code Extension (`v0.3.0`)

Zero-dependency VS Code extension for `.vux` / `.vuxdsl` files wired directly to `vux dsl lsp` over JSON-RPC 2.0 stdio.

## Features
- TextMate syntax highlighting (`syntaxes/vuxdsl.tmLanguage.json`) including `oklch(...)`, `$tokens`, `{$var}` interpolation, `#id`, and `.class`
- Real-time diagnostics, hover docs, snippet autocomplete, Go-to-Definition, Find References, Document Symbols, Semantic Tokens, and 2-space Formatting via `vux dsl lsp`
- Command `VectorUX: Compile & Audit Current .vux Screen` (`vux dsl compile`)
- Command `VectorUX: Sync Current .vux Screen to VUX-Studio Platform` (`vuxdsl.syncToStudio`) pushing the active `.vux`/`.vuxdsl` buffer directly to a running local `vux platform` daemon over loopback HTTP (`PUT /api/files/...`, configurable via `vuxdsl.platformUrl`, default `http://127.0.0.1:8787`)

## Local Install
1. Build and place `vux` on `PATH`: `cargo install --path crates/vux-cli`
2. Symlink or copy `extensions/vscode-vux-dsl` into `~/.vscode/extensions/vscode-vux-dsl-0.3.0` (or launch via `code --extensionDevelopmentPath=extensions/vscode-vux-dsl`).
