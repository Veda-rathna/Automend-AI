# Task: make AutoMend feel alive, and make its AI easy to connect and switch

You are working on AutoMend, a free desktop app (Tauri 2, Rust, React 19, TypeScript) that finds and fixes computer problems for people without technical knowledge. The owner tried it and said: "Let us easily add or remove the AI integration in settings, then make it changeable in the chat, and make everything feel responsive and add animation and work on the UX. This is so bland and doesn't have a user experience."

Deliver three things, in this order:

- **A.** Adding and removing AI connections in Settings is easy.
- **B.** The AI can be changed from the chat box.
- **C.** The whole app feels responsive, polished and friendly.

## 1. Start here

1. Run `git status`. Never discard changes you did not make. Then `git fetch origin`.
2. Choose the start point. Run `git cat-file -e origin/main:docs/UI_PROMPT.md`.
   - If it succeeds, pull request 7 is merged: `git switch -c ui-experience origin/main`
   - If it fails: `git switch -c ui-experience origin/claude/project-thread-biorou`. That branch holds pull request 7. Never push to it.
   - If `ui-experience` already exists, switch to it and continue.
3. Read `AGENTS.md` (the rules, including safety) and `docs/STATUS.md`. AGENTS.md wins if it differs from this file.
4. Read all of `ui/` (about 1,400 lines), then in `src-tauri/src/app.rs`: `Settings`, `slot`, `key`, `brain`, `choose`, `refresh_brains`, `info`, `list_models`, `save_settings` and `forget_key`. Read `src-tauri/src/chatgpt.rs`, and `AiBrain` in `crates/core/src/ai.rs`.
5. Run `npm install`, `npm run build`, `cargo test`. If something fails before your first change, say so and stop.
6. Show the owner a short plan before you write code: the connection list, the chat switcher, and the motion rules. Continue after their yes.

## 2. What must not change

- `gate.rs`, `action.rs`, `engine.rs`, the approval card's facts, backup, checks and undo. This task needs no change there.
- One yes covers one change. Never add "always allow", automatic approval, a countdown, a default-focused Yes button, or a keyboard shortcut that approves. Enter must never approve.
- Animation must not hide, delay or move the approval card's facts or buttons. The card can fade in, but its buttons must stay still under the pointer.
- "Exact change", "You may notice", "Undo" and the strong warning stay visible without a click.
- Never show progress that was not measured. No fake percentages, no invented steps, no artificial waiting.
- AI keys and ChatGPT tokens stay in Rust and the system's password store. Never send a key back to the window, log it, or put it in `settings.json`, browser storage or a test file.
- Practice mode always works without AI and never spends the user's credit.
- Never set `AUTOMEND_TEST_WRITES` on this computer. Try repairs with "Practice PC" only.
- Never skip, delete or weaken a test.

## 3. Part A: AI connections in Settings

**Today.** `settings.json` holds one `connection` or none. `ui/Settings.tsx` shows eight radio buttons with a form and a Save button below them. The user must know to press "Connect and find models", pick a model from a text field, then Save. Choosing another service replaces the first one.

**Wanted.** Several saved connections, one of them in use.

*Rust (`src-tauri/src/app.rs`)*

- Change `Settings` to a list of connections and the active one. "No AI" is always available and can't be removed.
- Read the old `settings.json` without losing the user's choice. Add a test that loads the old format. If the file is damaged, start with "No AI" and don't crash.
- Allow one connection per provider and address, because `App::slot` keeps one key for each. Changing the model edits that connection.
- Commands: list them with a "has key" flag (never the key), add or update, choose the active one, and remove. Keep them small and typed. Add them to `ui/api.ts` in the same commit.
- Removing a connection also deletes its key from the password store and from `session_keys`. For ChatGPT it does what `chatgpt_sign_out` does. If the active one is removed, go on with "No AI" and say so.
- Keep the existing case where the system has no password store: the key lasts until the app closes, and the user is told.

*Window (`ui/Settings.tsx`)*

- **Your AI**: a list of the saved connections. Each row shows the name, the model, a plain status ("In use", "Ready", "Needs a key", "Signed out"), and actions for Use, Change and Remove. Remove asks once, in place, like deleting a conversation does.
- **Add an AI**: cards for the services that are not connected yet, grouped as "Free and private on this PC" (Ollama, LM Studio), "Uses a plan you pay for" (ChatGPT) and "Needs a key" (Gemini, OpenAI, Claude, another service). Keep the short facts from `CHOICES`: ChatGPT needs a paid plan, and Google may use what is sent on Gemini's free tier.
- Adding is one short flow in place: open the card, paste the key or sign in, press **Connect**. Connect checks the connection, loads the models, selects a sensible one, saves it and puts it in use. No separate Save button. The user can change the model afterwards in a real dropdown, with a text field only for "Another service" or when no list arrives.
- For a key, tell the user where to get it. A link that opens the page needs a fixed address in Rust's known-pages list (`service::known_page`), never an address from the window.
- Errors appear next to the field they belong to, in plain words, with the next step.
- Keep "Look", "Your privacy" and the data folder.

## 4. Part B: change the AI from the chat box

**Today.** The button `.model` in the message box (`ui/Chat.tsx`) only jumps to Settings.

**Wanted.** It opens a small menu above the message box, like the model picker in the Claude desktop app.

- List "No AI" and each saved connection with its model, with a check mark on the current one. The last row is "Add or manage AI", which opens Settings.
- Choosing one applies at once, for the whole app. The next message uses it. Show the new name on the button straight away, and go back with an error message if saving fails.
- While a step is running, the running step keeps its AI. `refresh_brains` uses `try_lock` and skips a busy conversation, so today such a conversation would keep the old AI even afterwards. Fix this: a conversation must pick up the current choice when its next action starts. Add a test.
- A new `AiBrain` starts from `opening(case)`, not from the old AI's messages. Check that this text carries what was already tried and ruled out, so the new AI does not repeat it. If something is missing, add it there, with redaction as in the rest of the file.
- If an approval card is waiting, switching must leave the card, its fingerprint and the decision untouched. Test it.
- When the user switches to an online AI inside a conversation that already has messages, say once near the box: "From now on, this conversation goes to <name>. Personal details are removed first." Don't block them.
- In practice mode, show "No AI" with a short reason, and don't open the menu.
- Full keyboard and screen reader support: arrow keys, Home, End, Enter, Escape, a click outside closes it, and focus returns to the button.

## 5. Part C: the experience

Reference: the Claude desktop app, for calm, spacing and feel. Keep AutoMend's own name, logo and green. The owner rejected an earlier design with a teal sidebar and yellow cards. Keep the colors in `ui/style.css`, the Inter font, and both dark and light.

"Bland" is not fixed by decoration. Fix it by making every action answer, showing what is happening, and guiding the person to the next step.

**Every action answers within 100 ms**

- Buttons have hover, pressed, busy and disabled looks. A pressed button that starts work shows that it is working and can't be pressed twice.
- Sending the first message: show the user's bubble immediately and let the message box travel from the center to the bottom. Today the screen waits for `start_case`, and `key={open ?? "new"}` in `App.tsx` rebuilds the chat. If starting fails, bring the text back into the box.
- "Stop" confirms at once.

**Show the work**

- While checks run, show them as a live list: the current check with a quiet moving mark, finished ones with a check mark, failed ones as "not possible here". Use only the real `checked` events. When the step ends, fold them into the existing line "Ran 3 checks".
- New messages, theories and cards enter with a short fade and rise. Only new ones: opening an old conversation must not replay everything. Items are keyed by their place in the list, so remember how many were already shown.
- Follow new content only when the user is near the bottom. Otherwise show a small "New message" button. Keep the rule that a tall approval card is read from its top.
- The before and after result shows what improved with an icon and words, not only with color.
- "Solved" gets one small, warm moment, for example a check mark that draws itself. No confetti.

**Guide the person**

- Start screen: a friendly greeting, the message box, and problem cards with icons for the current examples. Keep Practice PC easy to find, and say what it is.
- Empty screens (no conversations, no changes, no parts record) say what will appear there and offer the first step.
- Changes and undo: after an undo, the row shows the result in place.
- Settings and other pages open without a jump. Loading areas keep their size.
- Error messages say what happened and what to do next.

**Works at every size**

- From the smallest window (720 x 520, set in `src-tauri/tauri.conf.json`) up to a large screen, and at 200% text size: no sideways scrolling and no cut-off buttons. Below about 760 px, the sidebar becomes a drawer over the content that closes with Escape.
- Pointer targets are at least 32 px.

**Motion rules**

- Define a few CSS variables for time and easing in `ui/style.css`, and use only those. About 120 ms for hover and press, 180 to 240 ms for things that enter, less for things that leave.
- Animate `opacity`, `translate` and `scale`. Avoid animating height or layout where a transform works. Nothing loops except a sign that work is running.
- With `prefers-reduced-motion: reduce`, there is no movement at all, only instant changes or short fades. Extend the existing rule.
- Use CSS and small React code. Don't add an animation or component library without the owner's yes. The app runs in WebView2, WKWebView and WebKitGTK, so check that a new CSS feature works in all three or has a plain fallback.

**Words:** short sentences, no jargon, no blame. A button says exactly what it does. Copy that is true today must stay true.

## 6. How to see and check your work

- `npm run app` starts the real app. Tick "Practice PC" on the start screen. Try "My internet is not working", "There is no sound", "My PC is very slow", "My battery drains fast" and "My printer does not print" to the end, with Yes, with No, with Stop and with Undo.
- The window needs Tauri, so a normal browser at `http://localhost:5173` shows an app without data. If you want to work with a browser, add a stand-in with `mockIPC` from `@tauri-apps/api/mocks`, loaded only in development and only outside Tauri. Check that `npm run build` leaves it out of `dist`.
- Look at dark and light, a small window, keyboard only, and reduced motion. Take before and after pictures for the owner.
- No live AI key is needed. Use a stand-in server or Ollama. Never ask the owner to paste a key into a chat.

Run before each push, and report the real results:

```sh
npm run build
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## 7. Done means

- [ ] A user with an old `settings.json` keeps their AI after the update
- [ ] Add, use, change and remove work for a local AI, a key service, a custom address and ChatGPT, and removing deletes the key
- [ ] The AI can be changed in the chat box by mouse and by keyboard, and the next message uses it, also when the change was made during a running step
- [ ] A waiting approval survives a switch unchanged, and nothing approves without a click on its Yes button
- [ ] The first message appears immediately, and old conversations open without replaying animations
- [ ] Reduced motion, light and dark, 720 x 520 and keyboard use were checked
- [ ] All existing tests pass, with new tests for the old settings format, switching and key removal
- [ ] No key appears in the window's data, `settings.json` or the log

## 8. Finish

- Work in small commits: A, then B, then C. Push `ui-experience` after each part, so that another tool can continue when a usage limit is reached.
- Update `docs/STATUS.md`: what is done, what is not, and what you did not test. Never claim a test that you did not run.
- Open a pull request to `main` with pictures. Don't merge, publish a release or change the version number. The owner decides that.
- Reply to the owner in simple English: what changed, what to try first, and what is still open.
