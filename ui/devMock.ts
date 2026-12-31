// Dev-only browser stand-in for Tauri IPC. Never loaded in production builds.
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { Case, Change, Connection, Specs } from "./api";

const DEMO_SPECS: Specs = {
  laptop: true,
  maker: "HP",
  model: "HP Practice 15-ab100",
  processor: "Practice processor",
  graphics: ["Practice graphics"],
  sticks: [{ gb: 8, ddr: "DDR4" }],
  drives: [{ name: "Practice hard disk", kind: "HDD", bus: "SATA", gb: 1000, system: true }],
  free_percent: 40,
  memory_percent: 86,
  battery_percent: 58,
};

function makeInternetCase(id: string, text: string): Case {
  return {
    id,
    created: Date.now(),
    title: text.length > 60 ? `${text.slice(0, 57)}...` : text,
    stage: "approve",
    waiting: "approval",
    outcome: null,
    theories: [
      {
        id: "dead-proxy",
        text: "A proxy setting is turned on, and that proxy server does not answer.",
        evidence_for: [
          "Proxy is enabled (10.0.0.50:8080)",
          "The proxy server did not answer",
          "Internet itself is reachable, only web browsing is blocked",
        ],
        evidence_against: [],
        state: "likely",
      },
    ],
    events: [
      { kind: "user", text },
      { kind: "checked", label: "Testing the internet connection", ok: true },
      { kind: "checked", label: "Checking the proxy setting", ok: true },
      { kind: "theory", theory: "dead-proxy" },
      {
        kind: "proposal",
        proposal: {
          id: `prop-${id}`,
          action: { type: "set" },
          card: {
            title: "Turn off the system proxy",
            exact: "Set SystemProxy to false (was true)",
            before: "On (10.0.0.50:8080)",
            after: "Off",
            side_effects: "Web apps will connect directly instead of through the dead proxy.",
            undo: "Turns the proxy setting back on.",
            risk: "strong",
            admin_reason: null,
          },
          fingerprint: `fp-${id}`,
        },
        why: "The proxy server at 10.0.0.50:8080 is not answering, which blocks web pages.",
        workaround: false,
        answer: null,
      },
    ],
    sent: [],
  };
}

function makeSimpleCase(id: string, text: string): Case {
  const lower = text.toLowerCase();
  if (lower.includes("sound") || lower.includes("audio")) {
    return {
      id,
      created: Date.now(),
      title: text,
      stage: "approve",
      waiting: "approval",
      outcome: null,
      theories: [
        {
          id: "muted",
          text: "Your sound output is muted.",
          evidence_for: ["Speakers are muted", "Volume is set to 60%"],
          evidence_against: [],
          state: "likely",
        },
      ],
      events: [
        { kind: "user", text },
        { kind: "checked", label: "Checking the sound output", ok: true },
        { kind: "theory", theory: "muted" },
        {
          kind: "proposal",
          proposal: {
            id: `prop-${id}`,
            action: { type: "set" },
            card: {
              title: "Turn off mute",
              exact: "Set OutputMuted to false (was true)",
              before: "Muted",
              after: "Not muted",
              side_effects: "Sound will play at the current volume (60%).",
              undo: "Mutes the speakers again.",
              risk: "normal",
              admin_reason: null,
            },
            fingerprint: `fp-${id}`,
          },
          why: "The speakers are muted right now.",
          workaround: false,
          answer: null,
        },
      ],
      sent: [],
    };
  }
  return makeInternetCase(id, text);
}

export function setupDevMock() {
  mockWindows("main");

  let nextId = 1;
  const savedConnections: { id: string; provider: Connection["provider"]; model: string; url: string; has_key: boolean }[] = [];
  let activeId: string | null = null;
  let chatgptEmail: string | null = null;
  const slotOf = (c: Connection) => {
    const map: Record<Connection["provider"], string> = {
      chat_gpt: "ChatGpt",
      ollama: "Ollama",
      lm_studio: "LmStudio",
      open_ai: "OpenAi",
      anthropic: "Anthropic",
      gemini: "Gemini",
      custom: "Custom",
    };
    return `${map[c.provider]} ${c.url.trim()}`;
  };
  const cases: Case[] = [];
  const changes: Change[] = [];
  const timers = new Set<number>();

  const pushCase = (c: Case) => {
    const idx = cases.findIndex((x) => x.id === c.id);
    if (idx < 0) cases.unshift(c);
    else cases[idx] = c;
    void emit("case", structuredClone(c));
  };

  mockIPC(
    (cmd, rawArgs) => {
      const args = (rawArgs ?? {}) as Record<string, unknown>;
      switch (cmd) {
        case "plugin:window|set_theme":
          return null;
        case "info":
          return {
            connections: structuredClone(savedConnections),
            active: activeId,
            data_folder: "/home/demo/.local/share/io.github.vedarathna.automend",
          };
        case "cases":
          return structuredClone(cases);
        case "changes":
          return structuredClone(changes);
        case "chatgpt_status":
          return { email: chatgptEmail, earlier: chatgptEmail };
        case "chatgpt_sign_in":
          chatgptEmail = "demo@example.com";
          return true;
        case "chatgpt_cancel":
          return null;
        case "chatgpt_sign_out":
          chatgptEmail = null;
          for (const c of savedConnections) {
            if (c.provider === "chat_gpt") c.has_key = false;
          }
          if (savedConnections.find((c) => c.id === activeId)?.provider === "chat_gpt") {
            activeId = null;
          }
          return true;
        case "parts_status":
          return { pending: null, saved: null };
        case "my_pc":
          return { specs: DEMO_SPECS, page: null };
        case "list_models": {
          const conn = args.connection as Connection;
          if (conn.provider === "ollama") return ["llama3.2", "qwen2.5:7b", "mistral"];
          if (conn.provider === "lm_studio") return ["local-model", "qwen2.5-7b-instruct"];
          if (conn.provider === "anthropic") return ["claude-opus-5-6", "claude-sonnet-4"];
          if (conn.provider === "gemini") return ["gemini-2.5-flash", "gemini-2.5-pro"];
          if (conn.provider === "chat_gpt") return ["gpt-5", "gpt-5-mini"];
          if (conn.provider === "open_ai") return ["gpt-4o-mini", "gpt-4.1-mini", "gpt-4o"];
          return ["custom-model"];
        }
        case "save_connection": {
          const conn = args.connection as Connection;
          const id = slotOf(conn);
          const url = conn.provider === "custom" ? conn.url.trim() : "";
          const model = conn.model.trim();
          const key = String(args.key ?? "").trim();
          if (!model) throw "Please choose a model.";
          if (conn.provider === "custom" && !(url.startsWith("https://") || url.startsWith("http://localhost") || url.startsWith("http://127.0.0.1"))) {
            throw "The address must start with https://, or be on this PC.";
          }
          const existing = savedConnections.find((x) => x.id === id);
          const has_key =
            conn.provider === "chat_gpt"
              ? chatgptEmail !== null
              : conn.provider === "ollama" || conn.provider === "lm_studio"
                ? false
                : Boolean(key) || Boolean(existing?.has_key);
          if (existing) {
            existing.model = model;
            existing.has_key = has_key;
          } else {
            savedConnections.push({ id, provider: conn.provider, model, url, has_key });
          }
          if (args.activate) activeId = id;
          return { id, kept: true };
        }
        case "select_connection": {
          const target = (args.id as string | null) ?? null;
          if (target !== null && !savedConnections.some((x) => x.id === target)) {
            throw "That AI connection could not be found.";
          }
          activeId = target;
          return null;
        }
        case "remove_connection": {
          const target = String(args.id ?? "");
          const idx = savedConnections.findIndex((x) => x.id === target);
          if (idx < 0) throw "That AI connection could not be found.";
          const [removed] = savedConnections.splice(idx, 1);
          if (removed.provider === "chat_gpt") chatgptEmail = null;
          const was_active = activeId === target;
          if (was_active) activeId = null;
          return { was_active, told_openai: true };
        }
        case "open_page":
          return null;
        case "start_case": {
          const id = `demo-${nextId++}`;
          const text = String(args.text ?? "").trim();
          if (!text) throw "Please describe the problem.";
          const started: Case = {
            id,
            created: Date.now(),
            title: text.length > 60 ? `${text.slice(0, 57)}...` : text,
            stage: "investigate",
            waiting: "nothing",
            outcome: null,
            theories: [],
            events: [{ kind: "user", text }],
            sent: [],
          };
          cases.unshift(started);
          const timer = window.setTimeout(() => {
            timers.delete(timer);
            pushCase(makeSimpleCase(id, text));
          }, 300);
          timers.add(timer);
          return structuredClone(started);
        }
        case "approve": {
          const id = String(args.id ?? "");
          const fp = String(args.fingerprint ?? "");
          const c = cases.find((x) => x.id === id);
          if (!c) return null;
          const prop = [...c.events].reverse().find((e) => e.kind === "proposal" && e.answer === null);
          if (!prop || prop.kind !== "proposal" || prop.proposal.fingerprint !== fp) return null;
          prop.answer = true;
          const changeId = `chg-${nextId++}`;
          changes.unshift({
            id: changeId,
            case_id: c.id,
            time: Date.now(),
            action: prop.proposal.action,
            card: prop.proposal.card,
            state: "applied",
          });
          c.stage = "verify";
          c.waiting = "confirmation";
          c.events.push({
            kind: "applied",
            change_id: changeId,
            title: prop.proposal.card.title,
            before: prop.proposal.card.before,
            after: prop.proposal.card.after,
            measured: {
              label: "Testing the internet connection",
              before: ["Internet reachable", "Website names found", "Websites do not open"],
              after: ["Internet reachable", "Website names found", "Websites open"],
            },
          });
          pushCase(c);
          return null;
        }
        case "decline": {
          const c = cases.find((x) => x.id === String(args.id ?? ""));
          if (!c) return null;
          const prop = [...c.events].reverse().find((e) => e.kind === "proposal" && e.answer === null);
          if (prop && prop.kind === "proposal") prop.answer = false;
          c.waiting = "answer";
          c.events.push({ kind: "say", text: "Okay, I did not make that change." });
          pushCase(c);
          return null;
        }
        case "confirm": {
          const c = cases.find((x) => x.id === String(args.id ?? ""));
          if (!c) return null;
          if (args.reply === "works") {
            c.stage = "finished";
            c.waiting = "closed";
            c.outcome = "solved";
            c.events.push({
              kind: "finished",
              outcome: "solved",
              summary: ["You confirmed the problem is solved."],
            });
          } else {
            c.waiting = "answer";
            c.events.push({ kind: "say", text: "Got it. Tell me what happens now." });
          }
          pushCase(c);
          return null;
        }
        case "stop":
          for (const t of timers) window.clearTimeout(t);
          timers.clear();
          return null;
        case "undo": {
          const chg = changes.find((x) => x.id === String(args.changeId ?? ""));
          if (chg) chg.state = "undone";
          return null;
        }
        case "delete_case": {
          const idx = cases.findIndex((x) => x.id === String(args.id ?? ""));
          if (idx >= 0) cases.splice(idx, 1);
          return null;
        }
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
}
