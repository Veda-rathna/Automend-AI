import { useEffect, useState } from "react";
import { api, type Connection, type Info, type Provider } from "./api";
import { applyTheme, savedTheme } from "./theme";

const CHOICES: { id: Provider | "none"; name: string; text: string }[] = [
  { id: "none", name: "No AI", text: "Solves the common problems with built-in steps. Works offline." },
  { id: "chat_gpt", name: "ChatGPT", text: "Needs a paid plan: Go, Plus, Pro or Business. A free account does not work." },
  { id: "ollama", name: "Ollama", text: "An AI that runs on this PC. Free and private. Install Ollama and a model first." },
  { id: "lm_studio", name: "LM Studio", text: "An AI that runs on this PC. Start its local server first." },
  { id: "gemini", name: "Google Gemini", text: "Free with a key from aistudio.google.com. On the free tier, Google may use what is sent to improve its products." },
  { id: "open_ai", name: "OpenAI", text: "Needs an API key, which is billed per use. With a ChatGPT plan, choose ChatGPT above." },
  { id: "anthropic", name: "Claude", text: "Needs an API key. This is billed separately from a Claude plan." },
  { id: "custom", name: "Another service", text: "Any service that works like OpenAI's." },
];

export function Settings({ info, refresh }: { info: Info; refresh: () => Promise<void> }) {
  const now = info.settings.connection;
  const [pick, setPick] = useState<Provider | "none">(now?.provider ?? "none");
  const [model, setModel] = useState(now?.model ?? "");
  const [url, setUrl] = useState(now?.url ?? "");
  const [key, setKey] = useState("");
  const [models, setModels] = useState<string[]>([]);
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  const [theme, setTheme] = useState(savedTheme());

  const [account, setAccount] = useState<{ email: string | null; earlier: string | null }>({ email: null, earlier: null });
  const [waiting, setWaiting] = useState(false);
  const chatgpt = pick === "chat_gpt";
  useEffect(() => { api.chatgptStatus().then(setAccount).catch(() => {}); }, []);

  const local = pick === "ollama" || pick === "lm_studio";
  const conn: Connection | null = pick === "none" ? null : { provider: pick, model: model.trim(), url: pick === "custom" ? url : "" };
  const saved = info.has_key && now?.provider === pick && now.url === conn?.url;

  async function work(f: () => Promise<string>) {
    setBusy(true);
    setNote("");
    try {
      setNote(await f());
    } catch (e) {
      setNote(String(e));
    }
    setBusy(false);
  }
  const test = () => work(async () => {
    const m = await api.listModels(conn!, key);
    setModels(m);
    if (m.length === 0) return "Connected, but no model is installed yet.";
    if (!m.includes(model)) setModel(pick === "anthropic" && m.includes("claude-opus-5-6") ? "claude-opus-5-6" : m[0]);
    return `Connected. ${m.length} models found.`;
  });
  const signIn = (other: boolean) => work(async () => {
    setWaiting(true);
    try {
      const kept = await api.chatgptSignIn(other);
      setAccount(await api.chatgptStatus());
      const m = await api.listModels(conn!, "");
      setModels(m);
      if (!m.includes(model)) setModel(m[0] ?? "");
      return kept ? "Signed in. Choose a model and save." : "Signed in. This system has no password store, so you'll need to sign in again next time.";
    } finally {
      setWaiting(false);
    }
  });
  const signOut = () => work(async () => {
    const told = await api.chatgptSignOut();
    setAccount(await api.chatgptStatus());
    setModels([]);
    await refresh();
    return told ? "Signed out." : "Signed out on this computer. I couldn't tell OpenAI, so please also disconnect AutoMend in ChatGPT under Settings, Security and login.";
  });
  const save = () => work(async () => {
    const kept = await api.saveSettings(conn, key);
    setKey("");
    await refresh();
    return kept ? "Saved." : "Saved. This system has no password store, so you'll need to enter the key again next time.";
  });

  return (
    <section className="page"><div>
      <h1>Settings</h1>
      <h2>Look</h2>
      <div className="segment">
        {(["dark", "light"] as const).map((t) => (
          <button key={t} aria-pressed={theme === t} onClick={() => { setTheme(t); applyTheme(t); }}>{t === "dark" ? "Dark" : "Light"}</button>
        ))}
      </div>
      <h2>Which AI should help?</h2>
      <ul className="list choices" role="radiogroup" aria-label="AI">
        {CHOICES.map((c) => (
          <li key={c.id}><label>
            <input type="radio" name="ai" checked={pick === c.id}
              onChange={() => { setPick(c.id); setModels([]); setModel(now?.provider === c.id ? now.model : ""); setKey(""); setNote(""); }} />
            <span><b>{c.name}</b>{c.text}</span>
          </label></li>
        ))}
      </ul>
      {conn && (
        <div className="fields">
          {pick === "custom" && (
            <label>Address<input value={url} placeholder="https://" onChange={(e) => setUrl(e.target.value)} /></label>
          )}
          {chatgpt && (account.email !== null
            ? <p>Signed in{account.email && ` as ${account.email}`}. <button className="link" disabled={busy} onClick={signOut}>Sign out</button></p>
            : waiting
              ? <p role="status">Please finish the sign-in in your browser. <button className="link" onClick={() => api.chatgptCancel()}>Cancel</button></p>
              : <>
                <button className="primary" disabled={busy} onClick={() => signIn(false)}>Continue with ChatGPT</button>
                {account.earlier && <button className="link" disabled={busy} onClick={() => signIn(true)}>Use another account</button>}
                <small>Only have a free ChatGPT account? Choose Google Gemini or Ollama above, or use AutoMend without AI.</small>
                <small>AutoMend never sees your password. What it uses counts toward your ChatGPT plan's limits.</small>
              </>)}
          {!local && !chatgpt && (
            <label>Key
              <input type="password" autoComplete="off" value={key} placeholder={saved ? "Saved in this computer's password store" : ""} onChange={(e) => setKey(e.target.value)} />
            </label>
          )}
          {(!chatgpt || account.email !== null) && <><button disabled={busy} onClick={test}>{busy ? "Connecting" : chatgpt ? "Find models" : "Connect and find models"}</button>
          <label>Model
            <input list="models" value={model} onChange={(e) => setModel(e.target.value)} />
            <datalist id="models">{models.map((m) => <option key={m} value={m} />)}</datalist>
          </label></>}
          {saved && !chatgpt && <button className="link" onClick={() => work(async () => { await api.forgetKey(conn); await refresh(); return "Key removed."; })}>Remove the saved key</button>}
        </div>
      )}
      <button className="primary" disabled={busy || (!!conn && !conn.model) || (chatgpt && account.email === null)} onClick={save}>Save</button>
      {note && <p className="note" role="status">{note}</p>}

      <h2>Your privacy</h2>
      <p>
        {conn && !local
          ? "Your messages and the check results AutoMend needs go to this AI service. Your user name, computer name, email addresses and hardware addresses are removed first. Each conversation has a link that shows exactly what was sent."
          : "With this choice, your messages and check results stay on this computer."}
      </p>
      <p>Conversations, backups and the log are kept in <code>{info.data_folder}</code></p>
    </div></section>
  );
}
