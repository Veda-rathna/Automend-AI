# Status

Update this file at the end of every session. Last update: 31 December 2026.

**Branch:** `ui-experience` (branched from PR 7's `claude/project-thread-biorou`). Pull request open to `main` (not merged yet). The desktop app came in with [pull request 5](https://github.com/Veda-rathna/Automend-AI/pull/5). The old web app is in the history at commit `f0e070d`.

**Stage:** stages 1 to 4 are built, and the fixes of stage 5. v0.1.1 (early version) is the current public release. Signing and updates are open.

## Done

- Rust engine: cases, stages, approval gate, backup, undo, log, removal of personal details
- Built-in steps without AI: internet, sound, slow PC, battery, heat, crashes, screen, storage, printers, Bluetooth, visible damage
- Windows checks and changes. Real changes and undo pass on the Windows CI machine
- Hardware verdict with a service card: brand page, map search, price range with sources (`service.rs`). A workshop verdict needs evidence
- Parts check: record, restart, locked file, comparison (`parts.rs`, `ui/Parts.tsx`). Reads on all three systems
- Upgrade checker (`upgrade.rs`, `ui/Upgrades.tsx`): budget advice in rupees, and a "yes" only from the maker's own page
- ChatGPT sign-in (`chatgpt.rs`). Tokens are in a locked file, and its key is in the system's password store
- macOS and Linux fixes with undo. CI really changes and restores mute, volume, DNS and proxy on a Mac, and mute and volume on Linux. DNS and proxy on Linux passed the same test in a container with real NetworkManager
- AI connections: Ollama, LM Studio, OpenAI, Claude, Gemini, compatible services
- Window redesigned to feel like the Claude desktop app, dark by default, light optional
- Multiple AI connections in Settings (`ui-experience`): `Your AI` list alongside permanent `No AI`, grouped `Add an AI` cards with one-step **Connect**, inline model dropdown editing, fixed `service::known_page` setup links, migration from legacy single-connection `settings.json`, damaged-file fallback to `No AI`, and key deletion from the password store and session memory on removal (and sign-out for ChatGPT)
- Chat box AI switcher (`ui-experience`): upward-opening keyboard-accessible menu (`ArrowUp`/`ArrowDown`, `Home`/`End`, `Enter`, `Escape`, click outside), optimistic update with rollback, Practice PC guard, one-time online privacy notice, busy-session `brain_gen` handoff so running steps finish on their old AI while the next action picks up the switch, waiting-approval card preservation, and expanded redacted `opening(case)` history
- Responsive UX and motion polish (`ui-experience`): CSS motion tokens, still approval cards and buttons (`opacity`-only fade, no `scale`/`translate`), immediate first message with compose glide, live `checked` list folding to "Ran N checks", enter animations only for newly arriving items, smart auto-scroll with "New message" button, icon + "Changed" label on Before/After, draw-in check mark for Solved, welcome problem cards with icons, empty states, loading skeletons, in-place Undo results in Changes, `< 760px` sidebar drawer closing with `Escape`, and `>= 32px` button targets
- Dev-only browser preview stand-in (`ui/devMock.ts`, excluded from production `dist/`)
- CI for Windows, macOS and Linux with installers as downloads
- The README's download buttons point to the v0.1.1 release. For a new release, keep the same file names and change the version in those links

## Tested on `ui-experience`

- `npm run build` (TypeScript + Vite) and confirmed `dist/` contains no `devMock`, `mockIPC`, or `setupDevMock`
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test` (65 passed, 0 failed: 6 `automend`, 30 `automend-core` lib, 26 acceptance, 2 unix, 1 doc-test)
- Browser preview via dev-only `mockIPC` at `1160x820` (dark & light) and `720x520` (drawer open & `Escape` close, zero horizontal overflow, zero console errors, all visible buttons `>= 32px` tall): Settings Connect flow, chat AI switcher mouse + keyboard navigation + one-time online privacy notice, and Practice PC flows (checks, Yes, No, Stop, Before/After "Changed" tag, Solved card, Undo inline feedback)

## Not tested yet

- The updated `ui-experience` UI inside a real Tauri desktop window on Windows, macOS, or Linux (browser preview used `ui/devMock.ts`).
- 200% text size (`30px` root font) and `prefers-reduced-motion: reduce` emulation in a live browser/webview (CSS rules were written and reviewed, not emulated in the sandboxed browser tool).
- AI connections with a live model or real OS password store. Only a stand-in and in-memory `KeyStore` were used.
- A successful ChatGPT sign-in with a real account. The owner's first try (31 December 2026, v0.1.0) reached the app, and then OpenAI refused the code. It was a Free account, which OpenAI doesn't allow. The app now says so before the sign-in. 0.1.1 tries once more with the issued client id, as OpenAI's guide says, and shows OpenAI's error name. OpenAI's preview has an [open report](https://github.com/openai/sign-in-with-chatgpt-devkit/issues/5) that renewal fails after about an hour. The app then asks the user to sign in again.
- Starting or restarting the printing and Bluetooth services on Linux, drive health on a real Linux PC, and the password prompt on a Mac without admin rights.
- The app on a real person's Windows PC. That includes battery wear, printers and the parts check on real laptops.
- The parts check across a real restart, a Windows reinstall or a real repair.
- The Windows administrator prompt, because CI already runs as administrator.
- Saving the parts file and printing the key: the system dialogs can't be driven in the test setup.

## Next

0. Owner review of the `ui-experience` PR on a real desktop window (try Settings add/remove, chat AI switcher, Practice PC flows, 200% text size, and reduced motion)
1. Let the owner try the Windows installer, starting with the practice PC, and fix what they find
2. ChatGPT sign-in still needs a try with a paid account
3. Rest of stage 5 in [PLAN.md](PLAN.md): signed installers and updates. Signing costs money, so ask the owner
4. Stage 6, the phone app, needs its own plan

Prices in `service.rs` and `upgrade.rs` are from 2026. Refresh them with their sources every few months.

## Findings worth keeping

- In `crates/core/src/redact.rs`, word replacement runs before email/MAC detection. If a username matches the local part of an email address (for example `Alice` in `alice@example.com`), it turns into `[user]@example.com` and leaves the domain unredacted. Running `private_kind` before word replacement would fix this in a small follow-up.
- Claude Code 2.1.358 can be locked down: `--tools "" --strict-mcp-config --setting-sources ""` leaves it with no tools. This was checked without an account.
- Antigravity's lockdown was not tested.
- `cargo audit` reports `zbus`, `zbus_names` and `zvariant` (three advisories of medium severity on 31 December 2026). They are in `Cargo.lock` but not in the app: `cargo tree --target all -i zbus` prints nothing.
- Security review (31 December 2026), based on Trail of Bits' `rust-review` checklist and read by one reviewer, not its full multi-agent run. Fixed: the administrator helper trusted folders and variables that any program can change; the installer put the app where any program could replace it; a double click could answer the next question; an interrupted case looked busy forever.
- Trail of Bits' `supply-chain-risk-auditor` covers only the npm packages. It found no critical issue, but could not reach its advisory source. `npm audit` found 0 known problems.
- Installers are not signed, so Windows and macOS show a warning.
