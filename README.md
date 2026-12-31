<div align="center">

<img src="docs/images/icon.png" width="96" alt="">

# AutoMend

**Finds out what's wrong with your computer, and fixes it only with your permission.**

[![CI](https://github.com/Veda-rathna/Automend-AI/actions/workflows/ci.yml/badge.svg)](https://github.com/Veda-rathna/Automend-AI/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-2f8f63.svg)](LICENSE)
![Windows, macOS and Linux](https://img.shields.io/badge/Windows%20%7C%20macOS%20%7C%20Linux-3a3a38)

[What it does](#what-it-does) · [Safety](#how-it-keeps-you-safe) · [Get started](#get-started) · [AI is optional](#ai-is-optional) · [Contribute](#contribute)

<img src="docs/images/approval.png" width="820" alt="AutoMend found a dead proxy and asks before turning it off. The card shows the current state, the new state, side effects, undo and the exact change.">

</div>

AutoMend is a free desktop app for people who don't want to learn about computers. You say "my internet is not working" in your own words. AutoMend measures, explains the cause in plain language, and asks before it changes anything. If the fix doesn't help, it puts the setting back and looks for another cause.

> [!NOTE]
> This is an early version. The installers are not signed yet, so Windows and macOS show a warning. Try the **Practice PC** first: it is a pretend computer, and yours is not touched.

## What it does

- **Repairs step by step.** It checks, explains, asks, fixes, and checks again until you say it works.
- **Tells software from hardware.** You learn whether you can fix it at home or need a service center.
- **Helps you get a fair repair.** You see the brand's official service page, shops near you, and a price range in rupees with its sources and dates.
- **Notices swapped parts.** Make a locked record before a repair. Afterwards you see which parts are the same, different, or can't be told. It never guesses.
- **Checks an upgrade before you buy.** Say "I have ₹3,000" and see what helps this PC most. It says yes only when the maker's own page confirms that a part fits.
- **Works offline.** Built-in steps cover common problems without any AI.

<div align="center">
<img src="docs/images/service.png" width="820" alt="A worn battery: the card shows a price range in rupees, a warranty reminder, the official service page and a map search.">
<br><br>
<img src="docs/images/parts.png" width="820" alt="An example parts check: the storage drive is different, memory and motherboard are the same, and for the battery it can't tell.">
</div>

### What works on which system

| | Windows | macOS, Linux |
|---|:---:|:---:|
| Internet: find the cause | ✅ | ✅ basic |
| Slow computer: find the cause | ✅ | ✅ basic |
| Sound, battery, storage, printers, Bluetooth | ✅ | ✅ |
| Heat, crashes, screen | ✅ | Guidance |
| Automatic fixes with undo | ✅ | ✅ sound, DNS, proxy¹ |
| Service centers and repair prices (India) | ✅ | ✅ |
| Parts check | ✅ | ✅ fewer parts |
| Upgrade checker | ✅ | ✅ fewer details |
| Practice PC | ✅ | ✅ |

¹ On Linux also printing and Bluetooth. DNS there needs NetworkManager, and the proxy needs a GNOME-like desktop.

Next: signed installers, automatic updates and a phone app. See [the plan](docs/PLAN.md) and [the current status](docs/STATUS.md).

## How it keeps you safe

| | |
|---|---|
| **Your yes comes first** | Every change waits for your click on a card that shows exactly what will happen. One yes covers one change. |
| **Backup, then change** | The old setting is saved and checked first. If that fails, nothing is changed. |
| **One-click undo** | If you changed a setting again later, undo leaves your newer choice alone. |
| **No free hand for the AI** | It can only pick from a short built-in list of actions. It can't run commands. |
| **Security stays on** | There is no action that turns off your antivirus or firewall. |
| **You close the case** | Only you can mark a problem as solved. |
| **Private by default** | Names and similar details are removed before anything goes to an online AI, and you can see what was sent. |

## Get started

There is no public release yet. You can build AutoMend yourself with [Rust](https://rustup.rs), [Node 22](https://nodejs.org) and the [Tauri requirements](https://v2.tauri.app/start/prerequisites/):

```sh
git clone https://github.com/Veda-rathna/Automend-AI.git
cd Automend-AI
npm install
npm run app            # run the app
npm run tauri build    # make an installer
```

## AI is optional

An AI helps with problems that the built-in steps don't cover. Pick one under **Settings**:

| Choice | Cost | Where your text goes |
|---|---|---|
| No AI | Free | Nowhere |
| Ollama or LM Studio | Free | Stays on your computer |
| Your ChatGPT plan (Go, Plus, Pro or Business) | Part of your plan's limits | To OpenAI |
| Your own key for OpenAI, Claude, Gemini or a similar service | Set by the service | To that service |

Keys are kept in your system's password store. You sign in to ChatGPT on OpenAI's own page, so AutoMend never sees your password. This sign-in is new and has not been tried with many accounts yet.

## Contribute

Bug reports and new built-in steps are welcome. All tests are safe to run on your own computer:

```sh
npm run build          # once, before the Rust commands
cargo test
cargo clippy --all-targets -- -D warnings
```

<details>
<summary><b>How the code is organized</b></summary>

| Path | What it does |
|---|---|
| `crates/core` | Checks, safety gate, backups, undo, built-in steps, AI connections |
| `crates/core/src/gate.rs` | The only place that can allow a change |
| `crates/core/tests/acceptance.rs` | The safety rules as tests, on a simulated PC |
| `src-tauri` | The desktop shell |
| `ui` | The window, in React |

Never set `AUTOMEND_TEST_WRITES` on a real computer. It makes the tests change real settings and restore them, and is meant for the throwaway CI machine.

</details>

Working with an AI coding tool? It should read [AGENTS.md](AGENTS.md) first.

## License

[MIT](LICENSE)
