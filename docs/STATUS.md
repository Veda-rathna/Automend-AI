# Status

Update this file at the end of every session. Last update: 31 December 2026.

**Branch:** `main` (v0.2.0). The desktop app came in with [pull request 5](https://github.com/Veda-rathna/Automend-AI/pull/5). The old web app is in the history at commit `f0e070d`.

**Stage:** stages 1 to 4 are built, plus stage 5 usability, check-up, service-prep, and multi-AI features. v0.2.0 (early version) is the latest release, built automatically by `.github/workflows/release.yml` across Windows, macOS, and Linux. Signing and automatic updates are open.

## Done

- Rust engine: cases, stages, approval gate, backup, undo, log, removal of personal details (including full email redaction even when the username matches the email's local part)
- Built-in steps without AI: internet, sound, slow PC, battery, heat, crashes, screen, storage, printers, Bluetooth, visible damage, **camera/webcam**, **failing updates**, and **repeated app crashes** (`playbooks.rs`, `Place::Camera` mapped on Windows, macOS, and Linux)
- **PC Check-up & "What changed?"** (`crates/core/src/checkup.rs`, `ui/Checkup.tsx`): read-only health scan (drive health, battery wear, free space, memory/speed, startup apps, 30-day stability, problem devices, internet) with real per-check progress, stop support, and one-click "Fix with AutoMend"; plus a "What changed?" timeline showing recent updates, system errors, problem devices, and AutoMend changes
- **Service prep & printable fault report** (`ui/ServicePrep.tsx`, `case_summary`): persistent 5-step repair-shop handover checklist (backups, BitLocker/FileVault recovery key, sign-out, live Parts check status, dated photos) and a printable/copyable redacted fault sheet for technicians
- **Zero-struggle UX & safety polish**: welcome screen with 6 common problem cards, Practice PC selectable fault scenarios, one-click inline **Undo** on applied changes in chat, redacted **Copy summary** and Print controls in chat, solved checkmarks in conversation history, and an accessible **Help** modal (`?` shortcut) with safety rules and keyboard shortcuts
- Multiple AI connections in Settings (`ui/Settings.tsx`, `src-tauri/src/app.rs`): `Your AI` list alongside permanent `No AI`, grouped `Add an AI` cards with one-step **Connect**, inline model dropdown editing, fixed `service::known_page` setup links, migration from legacy single-connection `settings.json`, damaged-file fallback to `No AI`, and key deletion from the password store and session memory on removal (and sign-out for ChatGPT)
- Chat box AI switcher (`ui/Chat.tsx`): upward-opening keyboard-accessible menu (`ArrowUp`/`ArrowDown`, `Home`/`End`, `Enter`, `Escape`, click outside), optimistic update with rollback, Practice PC guard, one-time online privacy notice, busy-session `brain_gen` handoff so running steps finish on their old AI while the next action picks up the switch, waiting-approval card preservation, and expanded redacted `opening(case)` history
- Responsive UX and motion polish: CSS motion tokens, still approval cards and buttons (`opacity`-only fade, no `scale`/`translate`), immediate first message with compose glide, live `checked` list folding to "Ran N checks", enter animations only for newly arriving items, smart auto-scroll with "New message" button, icon + "Changed" label on Before/After, draw-in check mark for Solved, empty states, loading skeletons, in-place Undo results in Changes, `< 760px` sidebar drawer closing with `Escape`, and `>= 32px` button targets
- Windows checks and changes. Real changes and undo pass on the Windows CI machine
- Hardware verdict with a service card: brand page, map search, price range with sources (`service.rs`). A workshop verdict needs evidence
- Parts check: record, restart, locked file, comparison (`parts.rs`, `ui/Parts.tsx`). Reads on all three systems
- Upgrade checker (`upgrade.rs`, `ui/Upgrades.tsx`): budget advice in rupees, and a "yes" only from the maker's own page
- ChatGPT sign-in (`chatgpt.rs`). Tokens are in a locked file, and its key is in the system's password store
- macOS and Linux fixes with undo. CI really changes and restores mute, volume, DNS and proxy on a Mac, and mute and volume on Linux. DNS and proxy on Linux passed the same test in a container with real NetworkManager
- Audited project skills mirrored in `.agents/skills/` and `.claude/skills/`, plus `docs/CODEBASE_MAP.md`
- Dev-only browser preview stand-in (`ui/devMock.ts`, excluded from production `dist/`)
- CI (`.github/workflows/ci.yml`) and automated Release workflow (`.github/workflows/release.yml`) for Windows, macOS, and Linux installers with `SHA256SUMS.txt`
- README download buttons point to the `v0.2.0` release

## Tested for v0.2.0

- `npm run build` (TypeScript + Vite) and confirmed `dist/` contains no `devMock`, `mockIPC`, or `setupDevMock`
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test --workspace` (77 passed, 0 failed: 9 `automend`, 39 `automend-core` unit, 26 acceptance, 2 unix, 1 doc-test)
- Browser preview via dev-only `mockIPC` at `1280x800` (dark) and `720x520` (light, drawer collapsed): Welcome screen 6 cards + Practice PC fault pills, PC Check-up live scan -> "Fix with AutoMend" + "What changed?" tab, Chat approval card (facts visible, Yes not auto-focused) + inline Undo + Copy summary, Service prep checklist persistence + redacted Fault Report preview, Help modal (`?` / `Esc`), Settings Connect + chat AI switcher, zero horizontal overflow, min button height `32px`, zero uncaught JS/page errors

## Not tested yet

- The v0.2.0 UI inside a real Tauri desktop window on a real person's Windows, macOS, or Linux laptop (browser QA used `ui/devMock.ts`; CI runs the real Rust + Tauri build and tests on throwaway Windows, macOS, and Ubuntu runners).
- 200% text size (`30px` root font) and `prefers-reduced-motion: reduce` emulation in a live browser/webview (CSS rules were written and reviewed, not emulated in the sandboxed browser tool).
- AI connections with a live model or real OS password store. Only a stand-in and in-memory `KeyStore` were used.
- A successful ChatGPT sign-in with a real paid account. The owner's first try (31 December 2026, v0.1.0) reached the app, and then OpenAI refused the code because it was a Free account. OpenAI's preview has an [open report](https://github.com/openai/sign-in-with-chatgpt-devkit/issues/5) that renewal fails after about an hour. The app then asks the user to sign in again.
- Starting or restarting the printing and Bluetooth services on Linux, drive health on a real Linux PC, and the password prompt on a Mac without admin rights.
- Camera, Updates, and App-Crash playbooks, PC Check-up, and "What changed?" against real Windows Event Logs / WMI / Device Manager on a personal Windows laptop.
- The parts check across a real restart, a Windows reinstall, or a real repair.
- The Windows administrator prompt, because CI already runs as administrator.
- Saving the parts file and printing the key/service sheet via native OS dialogs.

## Next

1. Try the `v0.2.0` Windows/macOS/Linux installers on a real laptop, starting with Practice PC, PC Check-up, and Service prep, and fix anything rough
2. Try ChatGPT sign-in with a paid account
3. Rest of stage 5 in [PLAN.md](PLAN.md): signed installers and automatic updates (signing costs money, so confirm with the owner first)
4. Stage 6, the phone app, needs its own plan

Prices in `service.rs` and `upgrade.rs` are from 2026. Refresh them with their sources every few months.

## Findings worth keeping

- Fixed in v0.2.0: `crates/core/src/redact.rs` now runs email/MAC detection (`private_kind`) before username/hostname replacement so `alice@example.com` becomes `[email]` instead of `[user]@example.com`.
- Fixed in v0.2.0: `vite.config.ts` sets `server.fs.allow: [".."]` so `npm run app` / `vite dev` serves `@fontsource-variable/inter` cleanly without HTTP 403.
- Claude Code 2.1.358 can be locked down: `--tools "" --strict-mcp-config --setting-sources ""` leaves it with no tools. This was checked without an account.
- Antigravity's lockdown was not tested.
- `cargo audit` reports `zbus`, `zbus_names` and `zvariant` (three advisories of medium severity on 31 December 2026). They are in `Cargo.lock` but not in the app: `cargo tree --target all -i zbus` prints nothing.
- Security review (31 December 2026), based on Trail of Bits' `rust-review` checklist and read by one reviewer, not its full multi-agent run. Fixed: the administrator helper trusted folders and variables that any program can change; the installer put the app where any program could replace it; a double click could answer the next question; an interrupted case looked busy forever.
- Trail of Bits' `supply-chain-risk-auditor` covers only the npm packages. It found no critical issue, but could not reach its advisory source. `npm audit` found 0 known problems.
- Installers are not signed, so Windows and macOS show a warning.
