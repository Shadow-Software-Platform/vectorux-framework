# Workspace Agent Instructions

<!-- NUMBERONE:BEGIN -->
## Number One — System of Record (VectorUXFramework)

This workspace maintains an event-sourced System of Record in `.numberone/`.

### Precedence & Workflow Rules
1. **SoR Invariants (`L1`) and Active Directives (`L2`) supersede local session context (`L4`)** whenever they conflict.
2. **Consult institutional memory before changing files**: run `n1 brief` / `n1 consult` (or MCP `get_authoritative_brief` / `consult_number_one`) to avoid repeating documented dead ends.
3. **Arbitrate high-impact changes**: run `n1 arbitrate` (or MCP `arbitrate_action`) and `n1 party` before architectural, security, infrastructure, or release changes.
4. **Record intermediate context**: log rejected approaches (`n1 dead-end`), reasoning (`n1 think`), lessons (`n1 lesson`), and decisions (`n1 decision`).
5. **Run verification commands via `n1 exec -- <cmd>`** so crashes and subsequent fixes are correlated into verified lessons.
6. **Stay synced via the real-time Bridge**: subscribe to `numberone://lessons`, `numberone://updates`, `numberone://agents`, and `numberone://task-streams` over MCP (or inspect `.numberone/bridge/feed.md` / `n1 bridge subscribe`) to receive newly produced lessons, agents, task streams, and Number One release updates immediately.
7. **Enrich every starting chat, subagent & spawned subprocess**: check `$N1_CONTEXT_FILE` / `$N1_BRIEF_FILE` (or MCP `get_enrichment_context`) at startup, spawn subprocesses via `n1 spawn -- <cmd>` (or enable transparent interception via `eval "$(n1 hook env --intercept)"`), and report subagent & task stream lifecycle via MCP `register_agent` / `emit_task_stream_event` so every child process is enriched with Number One data and produced seamlessly to Bridge.
<!-- NUMBERONE:END -->

## Mandatory Pre-Push Documentation & GitHub Pages Sync Protocol

Before EVERY `git push` to `origin` in `VectorUXFramework`, the agent MUST execute ALL of the following steps:
1. **Update all README files & specs**: Synchronize root `README.md`, extension READMEs (`extensions/vscode-vux-dsl/README.md` when applicable), and `docs/specs/` so crate tables, CLI subcommands, quickstart commands, and empirical verification receipts reflect the exact committed codebase.
2. **Update GitHub Pages portal sources**: Synchronize `scripts/build_docs_site.py` (`CRATE_SPECS`, `CLI_COMMANDS`, `SCREENSHOT_MANIFEST`, page payloads, search index), `docs/portal/vux/` (`vux-home3d.js`, `vux-api-reader.js`, `vux-portal.js`), `docs/portal/diagrams/src/` (Archify JSON blueprints), and `scripts/fit_portal_splat_plates.py` / `docs/portal/assets/splat_plates/` whenever new crates, CLI commands, visual domains, or captures are added.
3. **Verify portal build & E2E locally**: Run `python scripts/build_docs_site.py --doc-dir target/doc --out _site` and `python scripts/verify_docs_site.py --site _site` (Playwright Chromium E2E, `0` HTML DOM UI, `0 B` Z-buffer, `0` banned terms, `0` HTTP/console errors), then delete `_site/` before committing.
4. **Re-seal living whitepaper & proof ledger**: Run `cargo run --release -p vux-cli -- whitepaper sync`, `n1 whitepaper sync`, `cargo run --release -p vux-cli -- whitepaper verify`, and `n1 whitepaper verify --json` (`0` drift, all sealed files matching).
5. **Verify remote push & live deployment**: Push to `origin`, reconcile & push Number One Bridge (`n1 reconcile && n1 bridge push`), and verify remote GitHub Actions CI + GitHub Pages (`pages.yml`) deployment succeeds.

