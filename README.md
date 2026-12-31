# AutoMend

AutoMend is a desktop app that finds out what is wrong with your computer and fixes it with your permission. You describe the problem in your own words. It is made for people who don't want to learn about computers.

It is free and open source under the [MIT license](LICENSE).

> **Early version.** Installers are not signed yet, so Windows and macOS will show a warning. Please try the practice PC first.

## What works now

| | Windows | macOS and Linux |
|---|---|---|
| Internet, sound and slow-PC problems: find the cause | Yes | Internet, processor, memory and storage only |
| Automatic fixes and undo | Yes | Not yet |
| Software or hardware verdict | Basic | Basic |
| Practice PC (a pretend computer) | Yes | Yes |

It works without AI. You can also connect Ollama or LM Studio on your own PC, or your own key for Gemini, OpenAI, Claude or a similar service. Signing in with an existing ChatGPT, Claude or Google plan is planned.

## How it keeps you safe

- **Nothing changes without your yes.** Each card shows the exact change. One yes covers only that one change.
- **The AI can't run commands.** It can only suggest actions from a short built-in list, and the app checks each suggestion.
- **Backup first.** The old setting is saved and checked before a change. If that fails, nothing is changed.
- **One-click undo.** If a setting was changed again later, undo leaves the newer one alone.
- **No quiet admin rights.** Windows asks you separately for each change that needs them.
- **Your security software is off limits.** There is no action that can turn it off.
- **You decide when it's solved.** The app never closes a problem as solved by itself.
- **You see what is sent.** Your user name, computer name and similar details are removed before anything goes to an online AI.

## For developers

Working with an AI coding tool? [AGENTS.md](AGENTS.md) has the rules, [docs/PLAN.md](docs/PLAN.md) the plan and [docs/STATUS.md](docs/STATUS.md) the current state.

You need Rust, Node 22 and the [Tauri requirements](https://v2.tauri.app/start/prerequisites/).

```sh
npm install
npm run app          # run the app
npm run tauri build  # make an installer
cargo test           # all tests; none of them change your PC
```

| Folder | Contents |
|---|---|
| `crates/core` | The repair engine: checks, safety gate, backups, undo, AI connections |
| `src-tauri` | The desktop shell |
| `ui` | The window (React) |

`gate.rs` is the only place that can create the permit needed to change something. `crates/core/tests/acceptance.rs` holds the safety rules as tests on a simulated PC.

`AUTOMEND_TEST_WRITES=1` makes the Windows tests change and restore real settings. It is meant only for a throwaway machine such as the CI runner.
