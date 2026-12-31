// Dev-only browser stand-in for Tauri IPC. Never loaded in production builds.
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type {
  ActivityReport,
  Case,
  CaseEvent,
  Change,
  CheckupReport,
  Connection,
  HealthItem,
  PracticeScenario,
  Specs,
} from "./api";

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

interface Scenario {
  checks: { label: string; ok: boolean }[];
  end: (id: string) => {
    stage: Case["stage"];
    waiting: Case["waiting"];
    theories: Case["theories"];
    events: CaseEvent[];
    measured?: { label: string; before: string[]; after: string[] };
  };
}

function scenarioFor(text: string, scenario?: PracticeScenario | null): Scenario {
  const lower = text.toLowerCase();
  const key = scenario && scenario !== "auto" ? scenario : null;

  if (key === "camera" || (!key && (lower.includes("camera") || lower.includes("webcam")))) {
    return {
      checks: [
        { label: "Looking for parts reporting an error", ok: true },
        { label: "Reading recent system errors", ok: true },
      ],
      end: () => ({
        stage: "verify",
        waiting: "confirmation",
        theories: [
          {
            id: "camera-device",
            text: "Your Integrated Webcam is reporting an error (code 43).",
            evidence_for: [
              "Device reported an error: Integrated Webcam (Camera, code 43)",
              "A restart or camera privacy check often clears temporary camera locks",
            ],
            evidence_against: [],
            state: "likely",
          },
        ],
        events: [
          { kind: "theory", theory: "camera-device" },
          {
            kind: "guide",
            text: "Check the camera privacy switch and camera permissions first.",
            steps: [
              "Check if your laptop has a tiny sliding cover or keyboard camera key.",
              "Open Camera settings below and make sure Camera access is turned on.",
              "Restart the computer once if another app (like Zoom or Teams) still holds the camera.",
            ],
            open: "camera",
          },
        ],
      }),
    };
  }

  if (key === "low_disk" || (!key && (lower.includes("update") || lower.includes("disk") || lower.includes("space")))) {
    return {
      checks: [
        { label: "Measuring processor, memory and storage use", ok: true },
        { label: "Reading recent updates", ok: true },
        { label: "Reading recent system errors", ok: true },
      ],
      end: () => ({
        stage: "verify",
        waiting: "confirmation",
        theories: [
          {
            id: "updates-low-space",
            text: "Your main drive only has 6% free space left, so system updates cannot unpack.",
            evidence_for: [
              "Main drive has 6% free space (updates usually need at least 15%)",
              "Recent update install failed after running low on disk space",
            ],
            evidence_against: [],
            state: "likely",
          },
        ],
        events: [
          { kind: "theory", theory: "updates-low-space" },
          {
            kind: "guide",
            text: "Free up space on your main drive, then try the update again.",
            steps: [
              "Open Storage settings below and empty Temporary files and the Recycle Bin.",
              "Move large videos or downloads you want to keep onto an external drive.",
              "Try running the system update again once at least 15% of the drive is free.",
            ],
            open: "storage",
          },
        ],
      }),
    };
  }

  if (key === "sound" || (!key && (lower.includes("sound") || lower.includes("audio")))) {
    return {
      checks: [
        { label: "Checking the sound output", ok: true },
        { label: "Checking speaker levels", ok: true },
      ],
      end: (id) => ({
        stage: "approve",
        waiting: "approval",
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
        measured: {
          label: "Checking the sound output",
          before: ["Muted", "Volume 60%"],
          after: ["Not muted", "Volume 60%"],
        },
      }),
    };
  }

  if (key === "failing_drive" || (!key && (lower.includes("slow") || lower.includes("storage")))) {
    return {
      checks: [
        { label: "Measuring processor, memory and storage use", ok: true },
        { label: "Checking the health of your drives", ok: true },
        { label: "Looking at your PC model and system", ok: true },
      ],
      end: () => ({
        stage: "verify",
        waiting: "confirmation",
        theories: [
          {
            id: "drive-warning",
            text: "Your storage drive is reporting a health warning.",
            evidence_for: ["Drive reported status: Warning", "Processor and memory look normal"],
            evidence_against: [],
            state: "likely",
          },
        ],
        events: [
          { kind: "theory", theory: "drive-warning" },
          {
            kind: "verdict",
            verdict: "workshop",
            text: "Your storage drive shows early signs of failure. Back up your important files first, then have it checked or replaced.",
          },
          {
            kind: "service",
            card: {
              part: "drive",
              part_name: "storage drive",
              brand: "HP",
              model: "Practice laptop",
              brand_page: "https://support.hp.com/in-en/help/service-center",
              prices: {
                low: 2000,
                high: 8000,
                sources: [
                  { name: "24 Bit System, India", date: "August 2026", url: "https://www.24bitsystem.com/laptop-repair-cost-comparison-india-2026", low: 2000, high: 7000 },
                  { name: "Laptop Repair Hub, Hyderabad", date: "December 2026", url: "https://laptoprepairhub.in/hyderabad-laptop-repair-cost-guide-2026/", low: 2000, high: 8000 },
                ],
              },
              map_words: "HP authorized service center",
            },
          },
          {
            kind: "guide",
            text: "Before handing the PC in, protect your files and record your parts.",
            steps: ["Copy important photos and documents to a USB drive or cloud storage.", "Save a Parts check record before visiting the shop."],
            open: null,
          },
        ],
      }),
    };
  }

  if (key === "worn_battery" || (!key && (lower.includes("battery") || lower.includes("drain")))) {
    return {
      checks: [
        { label: "Measuring how worn the battery is", ok: true },
        { label: "Looking at your PC model and system", ok: true },
      ],
      end: () => ({
        stage: "verify",
        waiting: "confirmation",
        theories: [
          {
            id: "worn-battery",
            text: "Your battery can hold less than half of its original charge.",
            evidence_for: ["Full charge capacity is 18,000 mWh vs 41,000 mWh when new (43%)"],
            evidence_against: [],
            state: "likely",
          },
        ],
        events: [
          { kind: "theory", theory: "worn-battery" },
          {
            kind: "verdict",
            verdict: "workshop",
            text: "The battery is heavily worn out. Software settings cannot bring back lost capacity.",
          },
          {
            kind: "service",
            card: {
              part: "battery",
              part_name: "battery",
              brand: "HP",
              model: "Practice laptop",
              brand_page: "https://support.hp.com/in-en/help/service-center",
              prices: {
                low: 800,
                high: 5000,
                sources: [
                  { name: "24 Bit System, India", date: "August 2026", url: "https://www.24bitsystem.com/laptop-repair-cost-comparison-india-2026", low: 1500, high: 5000 },
                  { name: "CNC System, Delhi", date: "December 2026", url: "https://www.cnc-system.com/blog/laptop-repair-cost-delhi/", low: 799, high: 5000 },
                ],
              },
              map_words: "HP authorized service center",
            },
          },
          {
            kind: "guide",
            text: "Check warranty and keep your bill handy.",
            steps: ["Check if your laptop is still under warranty.", "Make a Parts check record before handing it over."],
            open: "battery",
          },
        ],
      }),
    };
  }

  if (key === "printer" || (!key && (lower.includes("printer") || lower.includes("print")))) {
    return {
      checks: [
        { label: "Checking your printers", ok: true },
        { label: "Reading recent system errors", ok: false },
      ],
      end: (id) => ({
        stage: "approve",
        waiting: "approval",
        theories: [
          {
            id: "printing-stopped",
            text: "The printing service is stopped.",
            evidence_for: ["Printing service is not running", "1 document is waiting in the queue"],
            evidence_against: [],
            state: "likely",
          },
        ],
        events: [
          { kind: "theory", theory: "printing-stopped" },
          {
            kind: "proposal",
            proposal: {
              id: `prop-${id}`,
              action: { type: "set" },
              card: {
                title: "Start the printing service",
                exact: "Set ServiceRunning(Printing) to true (was false)",
                before: "Stopped",
                after: "Running",
                side_effects: "Documents waiting in the queue may start printing right away.",
                undo: "Stops the printing service again.",
                risk: "strong",
                admin_reason: "Starting a system service requires administrator permission.",
              },
              fingerprint: `fp-${id}`,
            },
            why: "Your printer cannot receive jobs while the printing service is stopped.",
            workaround: false,
            answer: null,
          },
        ],
        measured: {
          label: "Checking your printers",
          before: ["Printing service stopped"],
          after: ["Printing service running"],
        },
      }),
    };
  }

  // Default: internet dead proxy scenario.
  return {
    checks: [
      { label: "Testing the internet connection", ok: true },
      { label: "Checking the proxy setting", ok: true },
      { label: "Checking the address lookup (DNS)", ok: true },
    ],
    end: (id) => ({
      stage: "approve",
      waiting: "approval",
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
      measured: {
        label: "Testing the internet connection",
        before: ["Internet reachable", "Website names found", "Websites do not open"],
        after: ["Internet reachable", "Website names found", "Websites open"],
      },
    }),
  };
}

function buildMockCheckup(scenario?: PracticeScenario | null): CheckupReport {
  const sc = scenario && scenario !== "auto" ? scenario : "worn_battery";
  const items: HealthItem[] = [
    {
      id: "drive",
      title: "Storage drive health",
      status: sc === "failing_drive" ? "attention" : "good",
      summary: sc === "failing_drive" ? "Drive is reporting a health warning" : "All drives report Healthy",
      detail: sc === "failing_drive"
        ? "Back up important files soon and check the drive before it fails completely."
        : "No failing drive signs were reported.",
      fix_prompt: sc === "failing_drive" ? "My PC is very slow and the drive may be failing" : null,
    },
    {
      id: "battery",
      title: "Battery health",
      status: sc === "worn_battery" ? "attention" : "good",
      summary: sc === "worn_battery" ? "Holds 43% of its original charge" : "Holds 91% of its original charge",
      detail: sc === "worn_battery"
        ? "A battery below 50% capacity drains quickly and usually needs replacement."
        : "Battery capacity looks healthy for everyday use.",
      fix_prompt: sc === "worn_battery" ? "My battery drains very fast" : null,
    },
    {
      id: "storage",
      title: "Free storage space",
      status: sc === "low_disk" ? "attention" : "good",
      summary: sc === "low_disk" ? "Only 6% free space left" : "42% free space available",
      detail: sc === "low_disk"
        ? "Very low space can slow down the computer and block system updates."
        : "Plenty of room for everyday files and system updates.",
      fix_prompt: sc === "low_disk" ? "My main drive is almost full and updates fail" : null,
    },
    {
      id: "memory",
      title: "Memory and speed",
      status: "good",
      summary: "Memory use is 48%, processor use is 14%",
      detail: "Memory and processor have comfortable headroom.",
      fix_prompt: null,
    },
    {
      id: "startup",
      title: "Startup apps",
      status: "good",
      summary: "4 apps start when you turn on the PC",
      detail: "A small list of startup apps keeps boot time quick.",
      fix_prompt: null,
    },
    {
      id: "stability",
      title: "Recent stability (30 days)",
      status: "good",
      summary: "No unexpected crashes or hardware errors",
      detail: "No blue screens or hardware fault records in the last 30 days.",
      fix_prompt: null,
    },
    {
      id: "devices",
      title: "Hardware devices",
      status: sc === "camera" ? "attention" : "good",
      summary: sc === "camera" ? "Integrated Webcam reports error code 43" : "No hardware parts reporting an error",
      detail: sc === "camera"
        ? "Camera privacy settings or a restart often resolves this."
        : "All checked devices are working normally.",
      fix_prompt: sc === "camera" ? "My camera is not working" : null,
    },
    {
      id: "internet",
      title: "Internet connection",
      status: sc === "internet" ? "attention" : "good",
      summary: sc === "internet" ? "Websites do not open (proxy may be blocking them)" : "Connected and websites open normally",
      detail: sc === "internet"
        ? "The network itself is reachable, which points to a proxy or DNS setting."
        : "Network, DNS lookup, and web access all answered.",
      fix_prompt: sc === "internet" ? "My internet is not working" : null,
    },
  ];

  return {
    checked_at: Date.now(),
    pc_name: "HP Practice 15-ab100",
    os: "Practice PC",
    memory_gb: 8,
    items,
    stopped: false,
  };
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
  const measuredMap = new Map<string, { label: string; before: string[]; after: string[] }>();
  const timers = new Map<string, number[]>();
  let checkupStopped = false;

  const clearTimers = (id: string) => {
    const list = timers.get(id) ?? [];
    for (const t of list) window.clearTimeout(t);
    timers.delete(id);
  };

  const pushCase = (c: Case) => {
    const idx = cases.findIndex((x) => x.id === c.id);
    if (idx < 0) cases.unshift(c);
    else cases[idx] = c;
    void emit("case", structuredClone(c));
  };

  const scheduleScenario = (c: Case, text: string, scenario?: PracticeScenario | null) => {
    clearTimers(c.id);
    const sc = scenarioFor(text, scenario);
    const list: number[] = [];
    sc.checks.forEach((chk, i) => {
      const t = window.setTimeout(() => {
        c.events.push({ kind: "checked", label: chk.label, ok: chk.ok });
        pushCase(c);
      }, 240 * (i + 1));
      list.push(t);
    });
    const endTimer = window.setTimeout(() => {
      timers.delete(c.id);
      const done = sc.end(c.id);
      c.stage = done.stage;
      c.waiting = done.waiting;
      c.theories = done.theories;
      c.events.push(...done.events);
      if (done.measured) measuredMap.set(c.id, done.measured);
      pushCase(c);
    }, 240 * (sc.checks.length + 1) + 160);
    list.push(endTimer);
    timers.set(c.id, list);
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
        case "print_page":
          return null;
        case "my_pc":
          return { specs: DEMO_SPECS, page: null };
        case "run_checkup": {
          checkupStopped = false;
          const sc = (args.scenario as PracticeScenario | null) ?? null;
          const labels = [
            "Looking at your PC model and system",
            "Checking the health of your drives",
            "Measuring how worn the battery is",
            "Measuring processor, memory and storage use",
            "Listing apps that start with the PC",
            "Checking for crashes and hardware errors",
            "Looking for parts reporting an error",
            "Testing the internet connection",
          ];
          return new Promise<CheckupReport>((resolve) => {
            let idx = 0;
            const step = () => {
              if (checkupStopped) {
                const partial = buildMockCheckup(sc);
                partial.stopped = true;
                partial.items = partial.items.slice(0, Math.max(1, idx));
                resolve(partial);
                return;
              }
              if (idx >= labels.length) {
                resolve(buildMockCheckup(sc));
                return;
              }
              const current = idx;
              void emit("checkup-progress", {
                index: current,
                total: labels.length,
                label: labels[current],
                ok: true,
                done: false,
              });
              window.setTimeout(() => {
                void emit("checkup-progress", {
                  index: current,
                  total: labels.length,
                  label: labels[current],
                  ok: true,
                  done: true,
                });
                idx += 1;
                step();
              }, 110);
            };
            step();
          });
        }
        case "stop_checkup":
          checkupStopped = true;
          return null;
        case "recent_activity": {
          const isPractice = Boolean(args.practice);
          const report: ActivityReport = {
            checked_at: Date.now(),
            pc_name: isPractice ? "HP Practice 15-ab100" : "This computer",
            os: isPractice ? "Practice PC" : "Linux",
            updates: [
              { date: "2026-12-27", text: "Security update for system components (KB5049981)" },
              { date: "2026-12-19", text: "Display driver update 31.0.101" },
            ],
            errors: [
              {
                date: "2026-12-28 09:14",
                source: "DisplayDriver",
                text: "Graphics driver stopped responding and recovered cleanly.",
              },
            ],
            problem_devices: isPractice
              ? [{ name: "Integrated Webcam", kind: "Camera", code: 43 }]
              : [],
            crashes_30d: isPractice ? 2 : 0,
            hardware_faults_30d: 0,
            power_losses_30d: isPractice ? 1 : 0,
            automend_changes: changes.map((ch) => ({
              id: ch.id,
              case_id: ch.case_id,
              time: ch.time,
              title: ch.card.title,
              before: ch.card.before,
              after: ch.card.after,
              state: ch.state,
            })),
            notes: isPractice
              ? []
              : ["Update and system error logs are read in full on Windows. On Linux and macOS, only available local signals are shown."],
          };
          return report;
        }
        case "case_summary": {
          const c = cases.find((x) => x.id === String(args.id ?? ""));
          if (!c) throw "This conversation could not be found.";
          const redact = (s: string) => s.replace(/\S+@\S+\.\S+/g, "[email]");
          const lines = [
            `AutoMend case summary: ${redact(c.title)}`,
            `Status: ${c.outcome === "solved" ? "Solved" : c.outcome === "not_solved" ? "Not solved yet" : "In progress"}`,
            "",
            "What was found:",
            ...(c.theories.length
              ? c.theories.map((t) => `- ${redact(t.text)}`)
              : ["- Checks are still in progress."]),
          ];
          const caseChanges = changes.filter((x) => x.case_id === c.id);
          if (caseChanges.length) {
            lines.push("", "Changes made:");
            for (const ch of caseChanges) {
              lines.push(`- ${ch.card.title}: ${ch.card.before} -> ${ch.card.after} (${ch.state})`);
            }
          }
          return lines.join("\n");
        }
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
        case "open_place":
        case "open_map":
          return null;
        case "start_case": {
          const id = `demo-${nextId++}`;
          const text = String(args.text ?? "").trim();
          const scenario = (args.scenario as PracticeScenario | null) ?? null;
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
          scheduleScenario(started, text, scenario);
          return structuredClone(started);
        }
        case "send_message": {
          const c = cases.find((x) => x.id === String(args.id ?? ""));
          if (!c) return null;
          const text = String(args.text ?? "").trim();
          c.events.push({ kind: "user", text });
          if (c.waiting === "approval") {
            c.events.push({ kind: "say", text: "Please use the buttons on the card above to say yes or no." });
          } else {
            c.waiting = "answer";
            c.events.push({ kind: "say", text: "Thanks for the extra detail. Let me know if you want me to check again." });
          }
          pushCase(c);
          return null;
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
            measured: measuredMap.get(c.id) ?? null,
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
          c.events.push({ kind: "say", text: "Okay, I did not make that change. Nothing on your PC was touched." });
          pushCase(c);
          return null;
        }
        case "confirm": {
          const c = cases.find((x) => x.id === String(args.id ?? ""));
          if (!c) return null;
          if (args.reply === "works") {
            const activeChanges = changes.filter((x) => x.case_id === c.id && x.state === "applied");
            const summary = activeChanges.length
              ? [
                  ...activeChanges.map((ch) => `Changed: ${ch.card.title} (was "${ch.card.before}", now "${ch.card.after}")`),
                  "You can undo a change at any time with its Undo button here or under Changes.",
                ]
              : ["No settings on your PC were changed."];
            c.stage = "finished";
            c.waiting = "closed";
            c.outcome = "solved";
            c.events.push({ kind: "finished", outcome: "solved", summary });
          } else if (args.reply === "not_fixed") {
            const chg = changes.find((x) => x.case_id === c.id && x.state === "applied");
            if (chg) {
              chg.state = "undone";
              c.events.push({ kind: "undone", title: chg.card.title });
            }
            c.waiting = "answer";
            c.events.push({ kind: "say", text: "That wasn't it, so I put the setting back. Tell me what else you notice." });
          } else {
            c.waiting = "answer";
            c.events.push({ kind: "say", text: "Good to know. I'll keep that change. What is wrong now?" });
          }
          pushCase(c);
          return null;
        }
        case "stop": {
          const id = String(args.id ?? "");
          clearTimers(id);
          const c = cases.find((x) => x.id === id);
          if (c) {
            c.waiting = "answer";
            c.events.push({ kind: "say", text: "Stopped. Nothing else will run until you write to me." });
            pushCase(c);
          }
          return null;
        }
        case "undo": {
          const chg = changes.find((x) => x.id === String(args.changeId ?? ""));
          if (chg) {
            chg.state = "undone";
            const c = cases.find((x) => x.id === chg.case_id);
            if (c) {
              c.events.push({ kind: "undone", title: chg.card.title });
              pushCase(c);
            }
          }
          return null;
        }
        case "delete_case": {
          const id = String(args.id ?? "");
          clearTimers(id);
          const idx = cases.findIndex((x) => x.id === id);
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
