# Status

Update this file at the end of every session. Last update: 31 December 2026.

**Branch:** `claude/project-thread-biorou`, [pull request 5](https://github.com/Veda-rathna/Automend-AI/pull/5) to `main`. The old web app is in the history at commit `f0e070d`.

**Stage:** stages 1 to 3 are built. Stage 4, the upgrade checker, is next.

## Done

- Rust engine: cases, stages, approval gate, backup, undo, log, removal of personal details
- Built-in steps without AI: internet, sound, slow PC, battery, heat, crashes, screen, storage, printers, Bluetooth, visible damage
- Windows checks and changes. Real changes and undo pass on the Windows CI machine
- Hardware verdict with a service card: brand page, map search, price range with sources (`service.rs`). A workshop verdict needs evidence
- Parts check: record, restart, locked file, comparison (`parts.rs`, `ui/Parts.tsx`). Reads on all three systems
- AI connections: Ollama, LM Studio, OpenAI, Claude, Gemini, compatible services
- Window redesigned to feel like the Claude desktop app, dark by default, light optional
- CI for Windows, macOS and Linux with installers as downloads

## Not tested yet

- AI connections with a live model. Only a stand-in was used.
- The app on a real person's Windows PC. That includes battery wear, printers and the parts check on real laptops.
- The parts check across a real restart, a Windows reinstall or a real repair.
- The Windows administrator prompt, because CI already runs as administrator.
- Saving the parts file and printing the key: the system dialogs can't be driven in the test setup.

## Next

1. Fix anything that CI finds
2. Stage 4 in [PLAN.md](PLAN.md): upgrade checker
3. "Sign in with ChatGPT". It needs a real account to test
4. macOS and Linux fixes
5. Let the owner try the Windows installer, starting with the practice PC

Repair prices in `service.rs` are from December 2026. Refresh them with their sources every few months.

## Findings worth keeping

- Claude Code 2.1.358 can be locked down: `--tools "" --strict-mcp-config --setting-sources ""` leaves it with no tools. This was checked without an account.
- Antigravity's lockdown was not tested.
- `cargo audit` reports `zbus` and `zvariant`. They are in `Cargo.lock` but not in the app: `cargo tree --target all -i zbus` prints nothing.
- Security review (31 December 2026), based on Trail of Bits' `rust-review` checklist and read by one reviewer, not its full multi-agent run. Fixed: the administrator helper trusted folders and variables that any program can change; the installer put the app where any program could replace it; a double click could answer the next question; an interrupted case looked busy forever.
- Trail of Bits' `supply-chain-risk-auditor` covers only the npm packages. It found no critical issue, but could not reach its advisory source. `npm audit` found 0 known problems.
- Installers are not signed, so Windows and macOS show a warning.
