import { Check, ExternalLink, Laptop, KeyRound, Plus, RefreshCw, Sparkles, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { api, type Connection, type Info, type Provider, type SavedConnection } from "./api";
import { applyTheme, savedTheme } from "./theme";

interface ProviderMeta {
  id: Provider;
  name: string;
  text: string;
  group: "local" | "plan" | "key";
  local: boolean;
  needsKey: boolean;
  pageUrl?: string;
  pageLabel?: string;
  setupHint: string;
}

const PROVIDERS: ProviderMeta[] = [
  {
    id: "ollama",
    name: "Ollama",
    text: "An AI that runs on this PC. Free and private. Install Ollama and a model first.",
    group: "local",
    local: true,
    needsKey: false,
    pageUrl: "https://ollama.com/download",
    pageLabel: "Get Ollama",
    setupHint: "Make sure Ollama is open with at least one model installed, then press Connect.",
  },
  {
    id: "lm_studio",
    name: "LM Studio",
    text: "An AI that runs on this PC. Start its local server first.",
    group: "local",
    local: true,
    needsKey: false,
    pageUrl: "https://lmstudio.ai/",
    pageLabel: "Get LM Studio",
    setupHint: "Open LM Studio, load a model and start its local server, then press Connect.",
  },
  {
    id: "chat_gpt",
    name: "ChatGPT",
    text: "Needs a paid plan: Go, Plus, Pro or Business. A free account does not work.",
    group: "plan",
    local: false,
    needsKey: false,
    setupHint: "AutoMend never sees your password. What it uses counts toward your ChatGPT plan's limits.",
  },
  {
    id: "gemini",
    name: "Google Gemini",
    text: "Free with a key from aistudio.google.com. On the free tier, Google may use what is sent to improve its products.",
    group: "key",
    local: false,
    needsKey: true,
    pageUrl: "https://aistudio.google.com/apikey",
    pageLabel: "Get a Gemini key",
    setupHint: "Create a free key in Google AI Studio and paste it below.",
  },
  {
    id: "open_ai",
    name: "OpenAI",
    text: "Needs an API key, which is billed per use. With a ChatGPT plan, choose ChatGPT above.",
    group: "key",
    local: false,
    needsKey: true,
    pageUrl: "https://platform.openai.com/api-keys",
    pageLabel: "Get an OpenAI key",
    setupHint: "Create an API key on OpenAI's site and paste it below.",
  },
  {
    id: "anthropic",
    name: "Claude",
    text: "Needs an API key. This is billed separately from a Claude plan.",
    group: "key",
    local: false,
    needsKey: true,
    pageUrl: "https://console.anthropic.com/settings/keys",
    pageLabel: "Get a Claude key",
    setupHint: "Create an API key in the Anthropic Console and paste it below.",
  },
  {
    id: "custom",
    name: "Another service",
    text: "Any service that works like OpenAI's.",
    group: "key",
    local: false,
    needsKey: false,
    setupHint: "Enter the service address starting with https:// (or http://localhost for this PC). Add a key if the service asks for one.",
  },
];

const GROUPS: { id: ProviderMeta["group"]; title: string; icon: typeof Laptop }[] = [
  { id: "local", title: "Free and private on this PC", icon: Laptop },
  { id: "plan", title: "Uses a plan you pay for", icon: Sparkles },
  { id: "key", title: "Needs a key", icon: KeyRound },
];

export const providerMeta = (p: Provider): ProviderMeta => PROVIDERS.find((x) => x.id === p)!;

export const isLocalProvider = (p: Provider): boolean => providerMeta(p).local;

export function connectionName(c: Pick<Connection, "provider" | "url">): string {
  const base = providerMeta(c.provider).name;
  if (c.provider !== "custom" || !c.url.trim()) return base;
  try {
    return `${base} · ${new URL(c.url).host}`;
  } catch {
    return `${base} · ${c.url.trim()}`;
  }
}

export function isConnectionReady(c: SavedConnection): boolean {
  if (c.provider === "ollama" || c.provider === "lm_studio") return true;
  if (c.provider === "custom") return true;
  return c.has_key;
}

function connectionStatus(c: SavedConnection, activeId: string | null): { text: string; tone: string } {
  if (c.provider === "chat_gpt" && !c.has_key) return { text: "Signed out", tone: "warn" };
  if (providerMeta(c.provider).needsKey && !c.has_key) return { text: "Needs a key", tone: "warn" };
  if (c.id === activeId) return { text: "In use", tone: "same" };
  return { text: "Ready", tone: "" };
}

function pickDefaultModel(provider: Provider, models: string[]): string {
  if (models.length === 0) return "";
  const prefer = (names: string[]) => names.find((n) => models.includes(n));
  if (provider === "anthropic") {
    return prefer(["claude-opus-5-6"]) ?? models.find((m) => m.includes("sonnet")) ?? models[0];
  }
  if (provider === "open_ai") {
    return prefer(["gpt-4o-mini", "gpt-4.1-mini", "gpt-4o"]) ?? models[0];
  }
  if (provider === "gemini") {
    return prefer(["gemini-2.5-flash", "gemini-2.0-flash"]) ?? models.find((m) => m.includes("flash")) ?? models[0];
  }
  return models[0];
}

export function Settings({ info, refresh }: { info: Info | null; refresh: () => Promise<void> }) {
  const [theme, setTheme] = useState(savedTheme());
  const [account, setAccount] = useState<{ email: string | null; earlier: string | null }>({ email: null, earlier: null });
  const [note, setNote] = useState<{ text: string; bad?: boolean } | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [adding, setAdding] = useState<Provider | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);

  useEffect(() => {
    api.chatgptStatus().then(setAccount).catch(() => {});
  }, []);

  if (!info) {
    return (
      <section className="page">
        <div>
          <h1>Settings</h1>
          <h2>Look</h2>
          <div className="segment" aria-hidden>
            <button disabled>Dark</button>
            <button disabled>Light</button>
          </div>
          <h2>Your AI</h2>
          <div className="skeleton-list" aria-busy="true" aria-label="Loading your settings">
            <div className="skeleton-row" />
            <div className="skeleton-row" />
          </div>
        </div>
      </section>
    );
  }

  const activeConn = info.connections.find((c) => c.id === info.active) ?? null;

  async function selectAi(id: string | null, label: string) {
    setBusyId(id ?? "none");
    setNote(null);
    try {
      await api.selectConnection(id);
      await refresh();
      setNote({ text: `Now using ${label}.` });
    } catch (e) {
      setNote({ text: String(e), bad: true });
    }
    setBusyId(null);
  }

  async function removeAi(c: SavedConnection) {
    setBusyId(c.id);
    setRemoving(null);
    setNote(null);
    try {
      const res = await api.removeConnection(c.id);
      if (c.provider === "chat_gpt") {
        setAccount(await api.chatgptStatus().catch(() => ({ email: null, earlier: null })));
      }
      if (editing === c.id) setEditing(null);
      await refresh();
      const name = connectionName(c);
      if (c.provider === "chat_gpt" && !res.told_openai) {
        setNote({
          text: `${res.was_active ? `Removed ${name}. AutoMend is now using No AI. ` : `Removed ${name}. `}I couldn't tell OpenAI, so please also disconnect AutoMend in ChatGPT under Settings, Security and login.`,
        });
      } else {
        setNote({
          text: res.was_active
            ? `Removed ${name}. AutoMend is now using No AI.`
            : `Removed ${name} and deleted its saved key.`,
        });
      }
    } catch (e) {
      setNote({ text: String(e), bad: true });
    }
    setBusyId(null);
  }

  const connectedProviders = new Set(info.connections.map((c) => c.provider));
  const available = PROVIDERS.filter((p) => p.id === "custom" || !connectedProviders.has(p.id));

  return (
    <section className="page">
      <div>
        <h1>Settings</h1>

        <h2>Look</h2>
        <div className="segment">
          {(["dark", "light"] as const).map((t) => (
            <button key={t} aria-pressed={theme === t} onClick={() => { setTheme(t); applyTheme(t); }}>
              {t === "dark" ? "Dark" : "Light"}
            </button>
          ))}
        </div>

        <h2>Your AI</h2>
        {note && <p className={note.bad ? "problem" : "note"} role="status">{note.text}</p>}
        <ul className="list conn-list">
          <li className="conn-row">
            <div className="conn-info">
              <div className="conn-head">
                <b>No AI</b>
                <span className={`tag ${info.active === null ? "same" : ""}`}>
                  {info.active === null ? "In use" : "Ready"}
                </span>
              </div>
              <small>Solves the common problems with built-in steps. Works offline.</small>
            </div>
            <div className="conn-actions">
              {info.active !== null && (
                <button disabled={busyId !== null} onClick={() => void selectAi(null, "No AI")}>
                  {busyId === "none" ? "Switching..." : "Use"}
                </button>
              )}
            </div>
          </li>

          {info.connections.map((c) => {
            const st = connectionStatus(c, info.active);
            const ready = isConnectionReady(c);
            const isActive = c.id === info.active;
            const name = connectionName(c);
            return (
              <li key={c.id} className="conn-row-wrap">
                <div className="conn-row">
                  <div className="conn-info">
                    <div className="conn-head">
                      <b>{name}</b>
                      <span className={`tag ${st.tone}`}>{st.text}</span>
                    </div>
                    <small>{c.model}</small>
                    {c.provider === "chat_gpt" && account.email && <small>Signed in as {account.email}</small>}
                  </div>
                  <div className="conn-actions">
                    {removing === c.id ? (
                      <>
                        <span className="confirm-text">Remove {c.provider === "chat_gpt" ? "and sign out" : "and its key"}?</span>
                        <button className="mini danger-btn" disabled={busyId !== null} onClick={() => void removeAi(c)}>
                          <Trash2 className="in" />Remove
                        </button>
                        <button className="mini" onClick={() => setRemoving(null)}>Keep</button>
                      </>
                    ) : (
                      <>
                        {!isActive && ready && (
                          <button disabled={busyId !== null} onClick={() => void selectAi(c.id, name)}>
                            {busyId === c.id ? "Switching..." : "Use"}
                          </button>
                        )}
                        <button
                          aria-expanded={editing === c.id}
                          onClick={() => { setEditing(editing === c.id ? null : c.id); setRemoving(null); }}
                        >
                          {editing === c.id ? "Close" : "Change"}
                        </button>
                        <button
                          className="icon"
                          aria-label={`Remove ${name}`}
                          title={`Remove ${name}`}
                          disabled={busyId !== null}
                          onClick={() => { setRemoving(c.id); setEditing(null); }}
                        >
                          <Trash2 />
                        </button>
                      </>
                    )}
                  </div>
                </div>
                {editing === c.id && (
                  <EditConnection
                    conn={c}
                    account={account}
                    onAccount={setAccount}
                    onSaved={async (msg) => {
                      await refresh();
                      setEditing(null);
                      setNote({ text: msg });
                    }}
                  />
                )}
              </li>
            );
          })}
        </ul>

        {available.length > 0 && (
          <>
            <h2>Add an AI</h2>
            {GROUPS.map((g) => {
              const items = available.filter((p) => p.group === g.id);
              if (items.length === 0) return null;
              const Icon = g.icon;
              return (
                <div key={g.id} className="provider-group">
                  <h3 className="group-title"><Icon className="in" />{g.title}</h3>
                  <div className="provider-grid">
                    {items.map((p) => {
                      const open = adding === p.id;
                      return (
                        <div key={p.id} className={open ? "card provider-card open" : "card provider-card"}>
                          <div className="head">
                            <div>
                              <h3>{p.name}</h3>
                              <p>{p.text}</p>
                            </div>
                            <button
                              className={open ? "" : "fit"}
                              aria-expanded={open}
                              onClick={() => { setAdding(open ? null : p.id); setNote(null); }}
                            >
                              {open ? "Close" : <><Plus className="in" />Set up</>}
                            </button>
                          </div>
                          {open && (
                            <AddForm
                              meta={p}
                              account={account}
                              onAccount={setAccount}
                              onConnected={async (msg) => {
                                await refresh();
                                setAdding(null);
                                setNote({ text: msg });
                              }}
                            />
                          )}
                        </div>
                      );
                    })}
                  </div>
                </div>
              );
            })}
          </>
        )}

        <h2>Your privacy</h2>
        <p>
          {activeConn && !isLocalProvider(activeConn.provider)
            ? "Your messages and the check results AutoMend needs go to this AI service. Your user name, computer name, email addresses and hardware addresses are removed first. Each conversation has a link that shows exactly what was sent."
            : "With this choice, your messages and check results stay on this computer."}
        </p>
        <p>Conversations, backups and the log are kept in <code>{info.data_folder}</code></p>
      </div>
    </section>
  );
}

function AddForm({
  meta,
  account,
  onAccount,
  onConnected,
}: {
  meta: ProviderMeta;
  account: { email: string | null; earlier: string | null };
  onAccount: (a: { email: string | null; earlier: string | null }) => void;
  onConnected: (msg: string) => Promise<void>;
}) {
  const [url, setUrl] = useState("");
  const [key, setKey] = useState("");
  const [model, setModel] = useState("");
  const [needsManualModel, setNeedsManualModel] = useState(false);
  const [busy, setBusy] = useState(false);
  const [waitingBrowser, setWaitingBrowser] = useState(false);
  const [fieldErr, setFieldErr] = useState<{ field: "url" | "key" | "model" | "general"; text: string } | null>(null);

  async function finishSave(targetUrl: string, targetModel: string, targetKey: string, keptHint?: boolean) {
    const res = await api.saveConnection(
      { provider: meta.id, model: targetModel, url: meta.id === "custom" ? targetUrl.trim() : "" },
      targetKey,
      true,
    );
    setKey("");
    const kept = keptHint === undefined ? res.kept : res.kept && keptHint;
    const msg = kept
      ? `Connected ${meta.name} (${targetModel}). It is now in use.`
      : `Connected ${meta.name} (${targetModel}). This system has no password store, so you'll need to enter it again next time.`;
    await onConnected(msg);
  }

  async function connect() {
    setFieldErr(null);
    if (meta.id === "custom" && !url.trim()) {
      setFieldErr({ field: "url", text: "Enter the service address first, starting with https:// or http://localhost." });
      return;
    }
    if (meta.needsKey && !key.trim()) {
      setFieldErr({ field: "key", text: `Paste your ${meta.name} key first, then press Connect.` });
      return;
    }
    setBusy(true);
    try {
      const draft: Connection = {
        provider: meta.id,
        model: model.trim(),
        url: meta.id === "custom" ? url.trim() : "",
      };
      if (needsManualModel && model.trim()) {
        await finishSave(draft.url, model.trim(), key.trim());
        return;
      }
      const models = await api.listModels(draft, key.trim());
      if (models.length === 0) {
        setNeedsManualModel(true);
        setFieldErr({
          field: "model",
          text: meta.local
            ? `Connected to ${meta.name}, but no model is installed yet. Install a model or type its name below.`
            : "Connected, but the service sent no model list. Type the model name below to finish.",
        });
        setBusy(false);
        return;
      }
      const chosen = model.trim() && models.includes(model.trim()) ? model.trim() : pickDefaultModel(meta.id, models);
      await finishSave(draft.url, chosen, key.trim());
    } catch (e) {
      const text = String(e);
      const field =
        meta.id === "custom" && text.toLowerCase().includes("address")
          ? "url"
          : meta.needsKey && text.toLowerCase().includes("key")
            ? "key"
            : "general";
      setFieldErr({ field, text });
    }
    setBusy(false);
  }

  async function signInChatGpt(other: boolean) {
    setFieldErr(null);
    setBusy(true);
    setWaitingBrowser(true);
    try {
      const kept = await api.chatgptSignIn(other);
      onAccount(await api.chatgptStatus().catch(() => ({ email: "", earlier: null })));
      const models = await api.listModels({ provider: "chat_gpt", model: "", url: "" }, "");
      if (models.length === 0) {
        setNeedsManualModel(true);
        setFieldErr({ field: "model", text: "Signed in, but no models were listed. Type a model name below to finish." });
      } else {
        await finishSave("", pickDefaultModel("chat_gpt", models), "", kept);
      }
    } catch (e) {
      setFieldErr({ field: "general", text: String(e) });
    }
    setWaitingBrowser(false);
    setBusy(false);
  }

  return (
    <form
      className="fields"
      onSubmit={(e) => {
        e.preventDefault();
        if (meta.id !== "chat_gpt") void connect();
      }}
    >
      <p className="hint left">{meta.setupHint}</p>
      {meta.pageUrl && meta.pageLabel && (
        <button type="button" className="link" onClick={() => void api.openPage(meta.pageUrl!)}>
          {meta.pageLabel} <ExternalLink className="in" />
        </button>
      )}

      {meta.id === "custom" && (
        <label>
          Address
          <input
            value={url}
            placeholder="https://api.example.com/v1"
            aria-invalid={fieldErr?.field === "url"}
            onChange={(e) => { setUrl(e.target.value); if (fieldErr?.field === "url") setFieldErr(null); }}
          />
          {fieldErr?.field === "url" && <span className="field-err" role="alert">{fieldErr.text}</span>}
        </label>
      )}

      {meta.id === "chat_gpt" ? (
        waitingBrowser ? (
          <p className="busy" role="status">
            <span aria-hidden />
            Please finish the sign-in in your browser.{" "}
            <button type="button" className="link" onClick={() => void api.chatgptCancel()}>Cancel</button>
          </p>
        ) : (
          <div className="line-up">
            <button type="button" className="primary" disabled={busy} onClick={() => void signInChatGpt(false)}>
              {busy ? "Connecting..." : "Continue with ChatGPT"}
            </button>
            {account.earlier && (
              <button type="button" className="link" disabled={busy} onClick={() => void signInChatGpt(true)}>
                Use another account
              </button>
            )}
          </div>
        )
      ) : null}

      {meta.id === "chat_gpt" && !waitingBrowser && (
        <small>Only have a free ChatGPT account? Choose Google Gemini or Ollama instead, or use AutoMend without AI.</small>
      )}

      {(meta.needsKey || meta.id === "custom") && (
        <label>
          {meta.id === "custom" ? "Key (optional)" : "API key"}
          <input
            type="password"
            autoComplete="off"
            value={key}
            placeholder="Paste your key here"
            aria-invalid={fieldErr?.field === "key"}
            onChange={(e) => { setKey(e.target.value); if (fieldErr?.field === "key") setFieldErr(null); }}
          />
          {fieldErr?.field === "key" && <span className="field-err" role="alert">{fieldErr.text}</span>}
        </label>
      )}

      {needsManualModel && (
        <label>
          Model name
          <input
            value={model}
            placeholder="Type a model name"
            aria-invalid={fieldErr?.field === "model"}
            onChange={(e) => { setModel(e.target.value); if (fieldErr?.field === "model") setFieldErr(null); }}
          />
          {fieldErr?.field === "model" && <span className="field-err" role="alert">{fieldErr.text}</span>}
        </label>
      )}

      {fieldErr?.field === "general" && <p className="field-err" role="alert">{fieldErr.text}</p>}

      {meta.id !== "chat_gpt" && (
        <button className="primary" disabled={busy}>
          {busy ? "Connecting..." : "Connect"}
        </button>
      )}
      {meta.id === "chat_gpt" && needsManualModel && (
        <button
          type="button"
          className="primary"
          disabled={busy || !model.trim()}
          onClick={() => void finishSave("", model.trim(), "").catch((e) => setFieldErr({ field: "general", text: String(e) }))}
        >
          Use this model
        </button>
      )}
    </form>
  );
}

function EditConnection({
  conn,
  account,
  onAccount,
  onSaved,
}: {
  conn: SavedConnection;
  account: { email: string | null; earlier: string | null };
  onAccount: (a: { email: string | null; earlier: string | null }) => void;
  onSaved: (msg: string) => Promise<void>;
}) {
  const meta = providerMeta(conn.provider);
  const [model, setModel] = useState(conn.model);
  const [key, setKey] = useState("");
  const [models, setModels] = useState<string[]>([]);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [waitingBrowser, setWaitingBrowser] = useState(false);
  const [err, setErr] = useState("");

  const fetchModels = async (overrideKey = key.trim()) => {
    if (conn.provider === "chat_gpt" && !conn.has_key && !account.email) return;
    setLoading(true);
    setErr("");
    try {
      const list = await api.listModels({ provider: conn.provider, model, url: conn.url }, overrideKey);
      setModels(list);
      if (list.length > 0 && !list.includes(model)) {
        setModel(pickDefaultModel(conn.provider, list));
      }
    } catch (e) {
      setErr(String(e));
    }
    setLoading(false);
  };

  useEffect(() => {
    if (conn.provider !== "custom" && (meta.local || conn.has_key)) {
      void fetchModels("");
    }
    // Load once when opening the editor for this connection.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [conn.id]);

  async function save() {
    if (!model.trim()) {
      setErr("Choose or type a model name first.");
      return;
    }
    setBusy(true);
    setErr("");
    try {
      const res = await api.saveConnection(
        { provider: conn.provider, model: model.trim(), url: conn.url },
        key.trim(),
        false,
      );
      setKey("");
      const name = connectionName(conn);
      await onSaved(
        res.kept
          ? `Updated ${name} to ${model.trim()}.`
          : `Updated ${name}. This system has no password store, so you'll need to enter the key again next time.`,
      );
    } catch (e) {
      setErr(String(e));
    }
    setBusy(false);
  }

  async function reconnectChatGpt(other: boolean) {
    setBusy(true);
    setWaitingBrowser(true);
    setErr("");
    try {
      const kept = await api.chatgptSignIn(other);
      const nextAcc = await api.chatgptStatus().catch(() => ({ email: "", earlier: null }));
      onAccount(nextAcc);
      const list = await api.listModels({ provider: "chat_gpt", model: "", url: "" }, "");
      setModels(list);
      const nextModel = list.includes(model) ? model : pickDefaultModel("chat_gpt", list) || model;
      if (nextModel) {
        const res = await api.saveConnection({ provider: "chat_gpt", model: nextModel, url: "" }, "", true);
        await onSaved(
          kept && res.kept
            ? `Signed in to ChatGPT (${nextModel}).`
            : "Signed in to ChatGPT. This system has no password store, so you'll need to sign in again next time.",
        );
      }
    } catch (e) {
      setErr(String(e));
    }
    setWaitingBrowser(false);
    setBusy(false);
  }

  const useText = conn.provider === "custom" || models.length === 0;

  return (
    <form
      className="conn-edit fields"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      {conn.provider === "chat_gpt" && conn.has_key && (
        <div className="line-up">
          <button
            type="button"
            disabled={busy}
            onClick={() => {
              setBusy(true);
              setErr("");
              void api.chatgptSignOut()
                .then(async (told) => {
                  onAccount(await api.chatgptStatus().catch(() => ({ email: null, earlier: null })));
                  setModels([]);
                  await onSaved(
                    told
                      ? "Signed out of ChatGPT."
                      : "Signed out on this computer. I couldn't tell OpenAI, so please also disconnect AutoMend in ChatGPT under Settings, Security and login.",
                  );
                })
                .catch((e) => setErr(String(e)))
                .finally(() => setBusy(false));
            }}
          >
            Sign out
          </button>
        </div>
      )}

      {conn.provider === "chat_gpt" && !conn.has_key && (
        waitingBrowser ? (
          <p className="busy" role="status">
            <span aria-hidden />
            Please finish the sign-in in your browser.{" "}
            <button type="button" className="link" onClick={() => void api.chatgptCancel()}>Cancel</button>
          </p>
        ) : (
          <div className="line-up">
            <button type="button" className="primary" disabled={busy} onClick={() => void reconnectChatGpt(false)}>
              Sign in again
            </button>
            {account.earlier && (
              <button type="button" className="link" disabled={busy} onClick={() => void reconnectChatGpt(true)}>
                Use another account
              </button>
            )}
          </div>
        )
      )}

      {(!meta.local && conn.provider !== "chat_gpt") && (
        <label>
          Replace key (optional)
          <input
            type="password"
            autoComplete="off"
            value={key}
            placeholder={conn.has_key ? "Saved in this computer's password store" : "Paste your key here"}
            onChange={(e) => setKey(e.target.value)}
          />
        </label>
      )}

      <div className="model-field-row">
        <label>
          Model
          {useText ? (
            <input value={model} placeholder="Type a model name" onChange={(e) => setModel(e.target.value)} />
          ) : (
            <select value={model} onChange={(e) => setModel(e.target.value)}>
              {!models.includes(model) && model && <option value={model}>{model}</option>}
              {models.map((m) => <option key={m} value={m}>{m}</option>)}
            </select>
          )}
        </label>
        <button
          type="button"
          className="refresh-btn"
          disabled={loading || (conn.provider === "chat_gpt" && !conn.has_key)}
          onClick={() => void fetchModels()}
        >
          <RefreshCw className="in" />
          {loading ? "Loading..." : "Refresh models"}
        </button>
      </div>

      {err && <p className="field-err" role="alert">{err}</p>}

      <div className="line-up">
        <button className="primary" disabled={busy || !model.trim()}>
          {busy ? "Saving..." : <><Check className="in" />Save changes</>}
        </button>
      </div>
    </form>
  );
}
