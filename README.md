<div align="center">

<img src="docs/images/hero.webp" width="100%" alt="AutoMend. Tell it what's wrong. It finds out why. Computer repair in plain words, and nothing changes without your yes.">

<br>

<a href="https://github.com/Veda-rathna/Automend-AI/releases/download/v0.2.0/AutoMend-Windows-setup.exe"><img src="docs/images/download-windows.png" width="225" alt="Download for Windows 10 and 11"></a>&nbsp;
<a href="https://github.com/Veda-rathna/Automend-AI/releases/download/v0.2.0/AutoMend-Mac-Apple-silicon.dmg"><img src="docs/images/download-mac.png" width="225" alt="Download for Mac with an M1 chip or newer"></a>&nbsp;
<a href="https://github.com/Veda-rathna/Automend-AI/releases/download/v0.2.0/AutoMend-Linux.deb"><img src="docs/images/download-linux.png" width="225" alt="Download for Ubuntu, Debian and Mint"></a>

[Other Linux and checksums](https://github.com/Veda-rathna/Automend-AI/releases/tag/v0.2.0) · [How it works](#how-it-works) · [Safety](#how-it-keeps-you-safe) · [AI is optional](#ai-is-optional) · [Contribute](#contribute)

[![CI](https://github.com/Veda-rathna/Automend-AI/actions/workflows/ci.yml/badge.svg)](https://github.com/Veda-rathna/Automend-AI/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-2f8f63.svg)](LICENSE)

</div>

AutoMend is a free desktop app for people who don't want to learn about computers. You say "my internet is not working" in your own words. It measures, explains the cause in plain language, and asks before it changes anything. If the fix doesn't help, it puts the setting back and looks for another cause.

> [!NOTE]
> This is an early version. It passes its automatic tests on all three systems, but it has not been tried on real laptops yet. The installers are not signed, so Windows and macOS show a warning about an unknown developer. Try the **Practice PC** first: it is a pretend computer, and yours is not touched.

## How it works

<div align="center">
<img src="docs/images/demo.gif" width="860" alt="Four steps on the practice PC. You say your internet is not working. AutoMend finds a dead proxy and asks before turning it off. It tests again, and websites open. You confirm that it is solved.">
</div>

## More than quick fixes

<table>
<tr>
<td width="55%"><img src="docs/images/service.png" alt="A worn battery: a price range in rupees, a warranty reminder, the official service page and a map search."></td>
<td>

### Know when it needs a repair shop

It tells you if the fault is in the software or the hardware. For hardware you get the brand's official service page, shops near you, and a price range in rupees with its sources and dates. **Service prep** adds a five-step handover checklist and a printable redacted fault sheet for the technician.

</td>
</tr>
<tr>
<td><img src="docs/images/parts.png" alt="An example parts check: the storage drive is different, the memory and motherboard are the same, and for the battery it can't tell."></td>
<td>

### See if a part was swapped

Make a locked record before you hand over your laptop. Compare it afterwards. Each part is the same, different, or "can't tell". It never guesses.

</td>
</tr>
<tr>
<td><img src="docs/images/upgrade.png" alt="With a budget of 10,000 rupees, an SSD fits. It shows prices and what to check before buying."></td>
<td>

### Buy an upgrade that fits

Say "I have ₹10,000" and see what helps your PC most. It confirms a part only from what the PC reports or the maker's own page.

</td>
</tr>
</table>

### Preventive health check-up and "What changed?"

Run a read-only **PC Check-up** at any time to review drive health, battery wear, free space, startup apps, recent crashes, problem devices, and internet access — with one-click handoff to AutoMend for anything that needs attention. Use **What changed?** to see recent system updates, errors, and AutoMend changes side by side.

## What works on which system

| | Windows | macOS, Linux |
|---|:---:|:---:|
| Internet: find the cause | ✅ | ✅ basic |
| Slow computer: find the cause | ✅ | ✅ basic |
| Sound, battery, storage, printers, Bluetooth | ✅ | ✅ |
| Camera, failing updates, app crashes | ✅ | Guidance |
| Heat, crashes, screen | ✅ | Guidance |
| PC Check-up and "What changed?" | ✅ | ✅ available signals |
| Automatic fixes with undo | ✅ | ✅ sound, DNS, proxy¹ |
| Service centers, Service prep and repair prices (India) | ✅ | ✅ |
| Parts check | ✅ | ✅ fewer parts |
| Upgrade checker | ✅ | ✅ fewer details |
| Practice PC (with selectable pretend faults) | ✅ | ✅ |

¹ On Linux also printing and Bluetooth. DNS there needs NetworkManager, and the proxy needs a GNOME-like desktop.

Next: signed installers, automatic updates and a phone app. See [the plan](docs/PLAN.md) and [the current status](docs/STATUS.md).

## How it keeps you safe

| | |
|---|---|
| **Your yes comes first** | Every change waits for your click on a card that shows exactly what will happen. One yes covers one change. |
| **Backup, then change** | The old setting is saved and checked first. If that fails, nothing is changed. |
| **One-click undo** | Undo right inside the conversation or under Changes and undo. If you changed a setting again later, undo leaves your newer choice alone. |
| **No free hand for the AI** | It can only pick from a short built-in list of actions. It can't run commands. |
| **Security stays on** | There is no action that turns off your antivirus or firewall. |
| **You close the case** | Only you can mark a problem as solved. |
| **Private by default** | Names, emails, and similar details are removed before anything goes to an online AI or is copied as a summary, and you can see what was sent. |

## Build it yourself

You need [Rust](https://rustup.rs), [Node 22](https://nodejs.org) and the [Tauri requirements](https://v2.tauri.app/start/prerequisites/):

```sh
git clone https://github.com/Veda-rathna/Automend-AI.git
cd Automend-AI
npm install
npm run app            # run the app
npm run tauri build    # make an installer
```

## AI is optional

An AI helps with problems that the built-in steps don't cover. Connect one or more under **Settings**, and switch between them (or **No AI**) right from the chat box:

| Choice | Cost | Where your text goes |
|---|---|---|
| No AI | Free | Nowhere |
| Ollama or LM Studio | Free | Stays on your computer |
| Your paid ChatGPT plan (Go, Plus, Pro or Business, not Free) | Part of your plan's limits | To OpenAI |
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
