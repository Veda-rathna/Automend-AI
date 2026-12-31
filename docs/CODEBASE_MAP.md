# AutoMend Codebase Map

Quick map for engineers and AI agents so you can jump straight to the right file without broad scans.

## Workspace layout

```text
crates/core/          Pure Rust engine, playbooks, safety gate, diagnostics, platform adapters
  src/action.rs       Typed Action / Setting / Service / Card definitions (only allowed writes)
  src/gate.rs         Permit creator, approval fingerprint, backup-before-write, verify, undo (DO NOT WEAKEN)
  src/engine.rs       Case state machine; Brain trait only proposes steps
  src/case.rs         Case, Event, Stage, Waiting, VerdictKind, Place types
  src/playbooks.rs    Offline rule-based playbooks (no AI or internet required)
  src/checkup.rs      Read-only PC health check-up, "What changed?" timeline, redacted case summary
  src/ai.rs           AI providers (Ollama, LM Studio, OpenAI, Claude, Gemini, Custom, ChatGPT) + opening()
  src/redact.rs       Removes usernames, home paths, hostnames, emails, and MAC addresses
  src/chatgpt.rs      ChatGPT OAuth sign-in, token refresh, and requests
  src/service.rs      Brand service URLs (known_page allowlist) and dated India repair prices
  src/parts.rs        Encrypted parts record, restart stability verification, comparison
  src/upgrade.rs      Hardware upgrade rules and dated India prices
  src/store.rs        Local JSON storage for cases and change backups
  src/sim.rs          SimPc practice computer and deterministic test faults
  src/platform/       Real OS checks/writes: mod.rs (shared), windows.rs, unix.rs, macos.rs, linux.rs
  tests/acceptance.rs Safety-rule acceptance tests

src-tauri/            Tauri v2 desktop shell
  src/main.rs         Entry point + Windows elevated single-action helper hook
  src/app.rs          App state, Settings, OsKeyStore, BrainSource (brain_gen), Tauri IPC commands
  src/chatgpt.rs      Keyring-backed ChatGPT token storage and OAuth window flow
  src/parts.rs        Parts check IPC commands and export dialog
  src/upgrade.rs      Upgrade checker IPC commands

ui/                   React 19 + TypeScript + Vite desktop window
  main.tsx            Bootstraps theme, optional devMock (DEV only), and <App />
  api.ts              Typed Tauri IPC bridge (mirrors Rust serde types by hand)
  App.tsx             Shell, sidebar/drawer navigation, keyboard shortcuts, view routing
  Chat.tsx            Welcome cards, Practice PC picker, live checks, approval cards, inline undo, AI switcher
  Checkup.tsx         One-click PC Health Check-up and "What changed?" timeline
  ServicePrep.tsx     "Ready for service" checklist and printable Fault Report
  Parts.tsx           Before/after hardware parts check workflow
  Upgrades.tsx        Budget and part-compatibility upgrade checker
  Changes.tsx         Full change history and one-click undo
  Settings.tsx        Multi-connection AI setup, theme, privacy notice, data folder
  HelpModal.tsx       Quick safety guide and keyboard shortcuts
  Shared.tsx          Shared Fold, Sources, rupee formatting
  Text.tsx            Safe plain-text markdown-like paragraph renderer
  style.css           Warm dark + crisp light tokens, motion tokens, print stylesheet
  devMock.ts          Dev-only mockIPC harness for browser preview (stripped from dist/)
```

## Key cross-layer invariants

1. **All writes go through `gate.rs`:** `Pc::write` and `Pc::run` require `&Permit`, constructible only inside `crates/core/src/gate.rs`.
2. **Rust ↔ TypeScript sync:** Any serde change in `case.rs`, `checkup.rs`, `gate.rs`, `parts.rs`, `upgrade.rs`, or `src-tauri/src/app.rs` must be mirrored in `ui/api.ts` (and `ui/devMock.ts` for browser previews).
3. **Secrets stay in Rust:** API keys and ChatGPT tokens live in OS keyring (`OsKeyStore`) or `session_keys` memory — never serialized to `settings.json` or sent to `ui/`.
4. **URL allowlist:** `open_page` only opens URLs approved by `service::known_page`.
5. **Skill sync:** `.agents/skills/` and `.claude/skills/` must always remain identical.
