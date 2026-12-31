# Status

Update this file at the end of every session. Last update: 31 December 2026.

**Branch:** start new work from `main`, on a new branch. The desktop app came in with [pull request 5](https://github.com/Veda-rathna/Automend-AI/pull/5). The old web app is in the history at commit `f0e070d`.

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
- CI for Windows, macOS and Linux with installers as downloads
- The README's download buttons point to the v0.1.1 release. For a new release, keep the same file names and change the version in those links

## Not tested yet

- AI connections with a live model. Only a stand-in was used.
- A successful ChatGPT sign-in with a real account. The owner's first try (31 December 2026, v0.1.0) reached the app, and then OpenAI refused the code. It was a Free account, which OpenAI doesn't allow. The app now says so before the sign-in. 0.1.1 tries once more with the issued client id, as OpenAI's guide says, and shows OpenAI's error name. OpenAI's preview has an [open report](https://github.com/openai/sign-in-with-chatgpt-devkit/issues/5) that renewal fails after about an hour. The app then asks the user to sign in again.
- Starting or restarting the printing and Bluetooth services on Linux, drive health on a real Linux PC, and the password prompt on a Mac without admin rights.
- The app on a real person's Windows PC. That includes battery wear, printers and the parts check on real laptops.
- The parts check across a real restart, a Windows reinstall or a real repair.
- The Windows administrator prompt, because CI already runs as administrator.
- Saving the parts file and printing the key: the system dialogs can't be driven in the test setup.

## Next

0. Easier AI connections, an AI switcher in the chat box, and a full UX pass. Planned for Google Antigravity on the branch `ui-experience`. Not started. The full task is in [UI_PROMPT.md](UI_PROMPT.md)
1. Let the owner try the Windows installer, starting with the practice PC, and fix what they find
2. ChatGPT sign-in still needs a try with a paid account
3. Rest of stage 5 in [PLAN.md](PLAN.md): signed installers and updates. Signing costs money, so ask the owner
4. Stage 6, the phone app, needs its own plan

Prices in `service.rs` and `upgrade.rs` are from 2026. Refresh them with their sources every few months.

## Findings worth keeping

- Claude Code 2.1.358 can be locked down: `--tools "" --strict-mcp-config --setting-sources ""` leaves it with no tools. This was checked without an account.
- Antigravity's lockdown was not tested.
- `cargo audit` reports `zbus`, `zbus_names` and `zvariant` (three advisories of medium severity on 31 December 2026). They are in `Cargo.lock` but not in the app: `cargo tree --target all -i zbus` prints nothing.
- Security review (31 December 2026), based on Trail of Bits' `rust-review` checklist and read by one reviewer, not its full multi-agent run. Fixed: the administrator helper trusted folders and variables that any program can change; the installer put the app where any program could replace it; a double click could answer the next question; an interrupted case looked busy forever.
- Trail of Bits' `supply-chain-risk-auditor` covers only the npm packages. It found no critical issue, but could not reach its advisory source. `npm audit` found 0 known problems.
- Installers are not signed, so Windows and macOS show a warning.
