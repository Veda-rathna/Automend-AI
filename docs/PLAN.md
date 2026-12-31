# The plan

Approved by the owner on 31 December 2026. Free and open source. Windows and India come first for fixes, service centers and prices. The app itself opens on all three systems.

Facts about other companies below were researched in December 2026. Check them again before you build on them.

## Stages

Each stage ends with something usable and a test it must pass before the next one begins.

| Stage | Result | Must pass |
|---|---|---|
| 0. Prove the risky parts | Small trials of ChatGPT sign-in, Claude Code, Antigravity, a local model and hardware reading | Each AI route can use only AutoMend's tools |
| 1. Safe repair core | Chat, approval cards, backup, undo, log. Internet, sound and slow-PC fixes on Windows. API key, ChatGPT and local AI | No change without approval, undo restores the original, no case closed without the user's yes |
| 2. Hardware verdict and service | Health tests, guidance for simple hardware, service locator, cost ranges | Known software faults are not sent to a shop |
| 3. Parts check | Encrypted record, comparison, photo checklist | No "changed" result on unchanged PCs across restarts, updates and reinstalls |
| 4. Upgrade checker | My PC page, fact sources, rules, budget advice | Every answer shows its source, and missing data never becomes a yes |
| 5. macOS and Linux fixes, public release | Fixes for both, installers, updates, remaining AI routes | The same safety tests pass on all three systems |
| 6. Phone | See the diagnosis and approve fixes from the phone | Needs its own plan first |

## How a problem is handled

Understand, investigate, test, explain, propose, get approval, apply, verify, go back if it did not help, finish. The app controls the stages, so an AI cannot skip one. A wrong theory leads to new measurements, not to a second guess on top of the first.

| Verdict | Example | What the app does |
|---|---|---|
| Software | Wrong sound output, full disk | Fixes it with approval |
| Simple hardware | Loose cable, monitor input | Guides the user, then tests again |
| Workshop | Failing drive, dead battery | Recommends a service center |
| Danger | Swollen battery, burning smell, liquid | Says stop and power off, and skips tests |

"Not sure yet" is allowed. If a drive is failing, saving files comes before any repair.

Later playbooks: full storage, printers, Bluetooth, camera, updates, app crashes.

## Stage 2: service centers and costs

- Check the warranty route first. Then open the brand's official service locator and a map search for the city and failed part. This needs no server.
- Show costs as a range in rupees with source and date, never as a quote. Use several sources per repair.
- Do not reuse the old app's list of Chennai centers without checking each one.

## Stage 3: parts check

Before a repair visit the app saves an encrypted record of the parts. Afterwards it answers **same**, **changed** or **can't tell** for each part.

- Read the record several times, including after a restart. A number that is not stable is not proof.
- Ignore blank, zero and filler serial numbers.
- "Changed" needs a reliable number on both sides, read in the same way.
- Ignore normal changes: drivers, BIOS version, battery wear, a memory stick moved to another slot.
- A missing part is "not found", with a retest, never "swapped".
- Say "this part is different from before". Never accuse the shop.
- Drives are usually strong evidence. Memory, motherboard and Wi-Fi are good when the maker filled in the number. Batteries are mixed. Screen, processor and graphics usually show only the model. Fans, keyboard, hinges and charger are invisible to software, so offer dated photos.
- The app makes a random recovery key. The file cannot be read or secretly edited without it. The user keeps the file and key away from the PC: USB stick, cloud drive, printed QR code or an email to themselves. The first version opens the user's own mail app, so no server is needed.

## Stage 4: upgrade checker

It needs facts about one PC, facts about one new part, and fixed rules in code that compare them. The AI only turns the question into a search and explains the result.

Sources, in this order:

1. The PC itself, for installed parts. Its report on empty slots is often wrong, so confirm slots elsewhere.
2. The manufacturer's page for that exact model.
3. A parts database. [BuildCores OpenDB](https://github.com/buildcores/buildcores-open-db) covers desktop parts. It bans commercial use without a license, so keep it separate from this repository's MIT code.
4. The user, for things software cannot see, such as the power supply label.
5. If nobody knows, say "I can't confirm this" and what to check.

Rules:

- When the AI reads a page it must return the value and the exact sentence. Code checks that the sentence is on the page, contains the value and belongs to that exact model. Otherwise the fact is thrown away.
- Store every fact with source and date. If sources disagree, show the conflict and do not say yes.
- Check socket, memory type and limit, soldered parts, slot size, PCIe lanes, power, space and BIOS version.
- Prices are live or dated. If nothing is worth the money, say so.
- Example questions: "I have ₹10,000, what should I upgrade?", "Can I put an RTX 4090 in my laptop?", "Will 32 GB of RAM work?"

## AI routes

| Route | Allowed | Notes |
|---|---|---|
| Ollama, LM Studio | Yes | Local and private. Small models lose track after a few steps, so rely more on playbooks |
| API key | Yes | OpenAI, Anthropic, Google or a compatible service. Gemini's free tier may use what is sent, so warn the user |
| ChatGPT plan | Yes, for open-source apps | [Official sign-in](https://learn.chatgpt.com/docs/sign-in-with-chatgpt) |
| Claude plan | Only through unmodified Claude Code | [Anthropic's rules](https://code.claude.com/docs/en/legal-and-compliance). Its own tools must be switched off |
| Google plan | Only through unmodified Antigravity | [Google's FAQ](https://antigravity.google/docs/faq). Does not ship unless its own tools can be switched off. Get written confirmation first |

## Later extras

- "What changed?": a timeline of recent updates, drivers and apps
- "Ready for service": back up files, sign out, record parts, print a fault report
- Monthly check-up for a failing drive, worn battery or low storage
- Tamil, Hindi and English
