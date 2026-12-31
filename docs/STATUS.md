# Status

Update this file at the end of every session. Last update: 31 December 2026.

**Branch:** `claude/project-thread-biorou`, [pull request 5](https://github.com/Veda-rathna/Automend-AI/pull/5) to `main`. The old web app is in the history at commit `f0e070d`.

**Stage:** finishing stage 1, the safe repair core.

## Done

- Rust engine: cases, stages, approval gate, backup, undo, log, removal of personal details
- Built-in steps for internet, sound and slow PC, without AI
- Windows checks and changes
- AI connections: Ollama, LM Studio, OpenAI, Claude, Gemini, compatible services
- Desktop window: chat, approval cards, before and after, undo list, AI settings, practice PC
- CI for Windows, macOS and Linux with installers as downloads

## Not tested yet

- AI connections with a live model. Only a stand-in was used.
- The app on a real person's Windows PC.
- The Windows administrator prompt, because CI already runs as administrator.

## Next

1. Fix anything that CI finds
2. "Sign in with ChatGPT". It needs a real account to test.
3. Let the owner try the Windows installer from the CI run, starting with the practice PC
4. Stage 2 in [PLAN.md](PLAN.md)

## Findings worth keeping

- Claude Code 2.1.358 can be locked down: `--tools "" --strict-mcp-config --setting-sources ""` leaves it with no tools. This was checked without an account.
- Antigravity's lockdown was not tested.
- `cargo audit` reports `zbus` and `zvariant`. They are in `Cargo.lock` but not in the app: `cargo tree --target all -i zbus` prints nothing.
- Security review (31 December 2026), based on Trail of Bits' `rust-review` checklist and read by one reviewer, not its full multi-agent run. Fixed: the administrator helper trusted folders and variables that any program can change; the installer put the app where any program could replace it; a double click could answer the next question; an interrupted case looked busy forever.
- Trail of Bits' `supply-chain-risk-auditor` covers only the npm packages. It found no critical issue, but could not reach its advisory source. `npm audit` found 0 known problems.
- Installers are not signed, so Windows and macOS show a warning.
