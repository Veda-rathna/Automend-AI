import {
  AlertCircle,
  AlertTriangle,
  ArrowRight,
  Check,
  CheckCircle2,
  CircleMinus,
  Clock,
  FlaskConical,
  HelpCircle,
  Play,
  RefreshCw,
  ShieldCheck,
  Square,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  api,
  type ActivityReport,
  type CheckupProgress,
  type CheckupReport,
  type HealthItem,
  type HealthStatus,
  type PracticeScenario,
} from "./api";
import type { Guard } from "./Shared";

interface Props {
  guard: Guard;
  onFix: (prompt: string, practice: boolean, scenario?: PracticeScenario) => Promise<void>;
}

type Tab = "health" | "activity";

const STATUS_LABEL: Record<HealthStatus, string> = {
  good: "Good",
  watch: "Watch",
  attention: "Needs attention",
  unknown: "Can't tell",
};

const PRACTICE_CHECKUP_OPTIONS: { value: PracticeScenario; label: string }[] = [
  { value: "worn_battery", label: "Worn battery (default)" },
  { value: "failing_drive", label: "Failing drive" },
  { value: "low_disk", label: "Low disk space" },
  { value: "internet", label: "Blocked internet proxy" },
  { value: "camera", label: "Camera device error" },
  { value: "healthy", label: "Healthy PC" },
];

const CHECKUP_SCENARIO_FOR_ITEM: Record<string, PracticeScenario> = {
  drive: "failing_drive",
  battery: "worn_battery",
  storage: "low_disk",
  internet: "internet",
  devices: "camera",
  stability: "crashes",
};

function formatDateTime(ms: number): string {
  return new Date(ms).toLocaleString(undefined, {
    day: "numeric",
    month: "short",
    hour: "numeric",
    minute: "2-digit",
  });
}

function StatusIcon({ status }: { status: HealthStatus }) {
  switch (status) {
    case "good":
      return <CheckCircle2 className="in ok-icon" aria-hidden />;
    case "watch":
      return <AlertTriangle className="in warn-icon" aria-hidden />;
    case "attention":
      return <AlertCircle className="in bad-icon" aria-hidden />;
    case "unknown":
      return <HelpCircle className="in quiet-icon" aria-hidden />;
  }
}

function statusTagClass(status: HealthStatus): string {
  switch (status) {
    case "good":
      return "tag same";
    case "watch":
      return "tag warn";
    case "attention":
      return "tag changed";
    case "unknown":
      return "tag";
  }
}

export function Checkup({ guard, onFix }: Props) {
  const [tab, setTab] = useState<Tab>("health");
  const [practice, setPractice] = useState(false);
  const [scenario, setScenario] = useState<PracticeScenario>("worn_battery");

  // Health check-up state
  const [running, setRunning] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [progress, setProgress] = useState<CheckupProgress[]>([]);
  const [report, setReport] = useState<CheckupReport | null>(null);
  const [fixingId, setFixingId] = useState<string | null>(null);

  // What changed? state
  const [loadingActivity, setLoadingActivity] = useState(false);
  const [activity, setActivity] = useState<ActivityReport | null>(null);
  const activityPracticeRef = useRef<boolean | null>(null);

  useEffect(() => {
    const off = api.onCheckupProgress((p) => {
      setProgress((prev) => {
        const next = prev.filter((x) => x.index !== p.index);
        next.push(p);
        next.sort((a, b) => a.index - b.index);
        return next;
      });
    });
    return () => void off.then((f) => f());
  }, []);

  const loadActivity = useCallback(
    async (usePractice: boolean) => {
      setLoadingActivity(true);
      activityPracticeRef.current = usePractice;
      await guard(
        api.recentActivity(usePractice).then((r) => {
          setActivity(r);
        }),
      );
      setLoadingActivity(false);
    },
    [guard],
  );

  useEffect(() => {
    if (tab === "activity" && (activity === null || activityPracticeRef.current !== practice)) {
      void loadActivity(practice);
    }
  }, [tab, practice, activity, loadActivity]);

  async function runCheckup() {
    setRunning(true);
    setStopping(false);
    setProgress([]);
    await guard(
      api.runCheckup(practice, practice ? scenario : undefined).then((r) => {
        setReport(r);
      }),
    );
    setRunning(false);
    setStopping(false);
  }

  function stopCheckup() {
    setStopping(true);
    void api.stopCheckup();
  }

  async function handleFix(item: HealthItem) {
    if (!item.fix_prompt) return;
    setFixingId(item.id);
    const fixScenario = practice
      ? CHECKUP_SCENARIO_FOR_ITEM[item.id] ?? scenario
      : undefined;
    try {
      await onFix(item.fix_prompt, practice, fixScenario);
    } finally {
      setFixingId(null);
    }
  }

  const attentionCount = report?.items.filter((i) => i.status === "attention").length ?? 0;
  const watchCount = report?.items.filter((i) => i.status === "watch").length ?? 0;

  return (
    <section className="page">
      <div>
        <div className="head">
          <h1>PC Check-up</h1>
          <div className="segment" role="tablist" aria-label="Check-up view">
            <button
              type="button"
              role="tab"
              aria-selected={tab === "health"}
              aria-pressed={tab === "health"}
              onClick={() => setTab("health")}
            >
              Health check-up
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={tab === "activity"}
              aria-pressed={tab === "activity"}
              onClick={() => setTab("activity")}
            >
              What changed?
            </button>
          </div>
        </div>
        <p>
          {tab === "health"
            ? "Look at drive health, battery wear, free space, startup apps, and internet in one read-only scan. Nothing on your PC is changed."
            : "See recent updates, system errors, problem devices, and AutoMend changes so you can spot what started a problem."}
        </p>

        <div className="checkup-bar">
          <label className="check">
            <input
              type="checkbox"
              checked={practice}
              disabled={running}
              onChange={(e) => setPractice(e.target.checked)}
            />
            <FlaskConical className="in" aria-hidden />
            <span>Use a practice PC</span>
          </label>
          {practice && tab === "health" && (
            <label className="practice-select">
              <small>Practice PC condition</small>
              <select
                aria-label="Practice PC condition"
                value={scenario}
                disabled={running}
                onChange={(e) => setScenario(e.target.value as PracticeScenario)}
              >
                {PRACTICE_CHECKUP_OPTIONS.map((opt) => (
                  <option key={opt.value} value={opt.value}>
                    {opt.label}
                  </option>
                ))}
              </select>
            </label>
          )}
        </div>

        {tab === "health" && (
          <>
            <div className="line-up">
              {running ? (
                <button
                  type="button"
                  className="danger-btn"
                  disabled={stopping}
                  onClick={stopCheckup}
                >
                  <Square className="in" aria-hidden />
                  {stopping ? "Stopping..." : "Stop check-up"}
                </button>
              ) : (
                <button type="button" className="primary" onClick={() => void runCheckup()}>
                  {report ? <RefreshCw className="in" aria-hidden /> : <Play className="in" aria-hidden />}
                  {report ? "Run check-up again" : "Run health check-up"}
                </button>
              )}
            </div>

            {running && (
              <div className="checks-live" role="status" aria-live="polite">
                <ul>
                  {progress.map((p) => (
                    <li key={p.index} className={p.done && !p.ok ? "failed" : ""}>
                      {p.done ? (
                        p.ok ? (
                          <Check className="in ok-icon" aria-hidden />
                        ) : (
                          <CircleMinus className="in" aria-hidden />
                        )
                      ) : (
                        <span className="live-dot" aria-hidden />
                      )}
                      <span>
                        {p.label}
                        {p.done && !p.ok && " — not possible here"}
                      </span>
                    </li>
                  ))}
                </ul>
                <p className="busy">
                  <span aria-hidden />
                  {stopping
                    ? "Stopping..."
                    : progress.length > 0
                      ? `Checking ${progress.filter((p) => p.done).length} of ${progress[0].total}...`
                      : "Starting read-only checks..."}
                </p>
              </div>
            )}

            {!running && !report && (
              <div className="empty-state">
                <span className="empty-icon" aria-hidden>
                  <ShieldCheck />
                </span>
                <h3>Ready whenever you are</h3>
                <p>
                  This scan only reads health signs from your PC. It takes a few seconds and never installs or changes anything.
                </p>
              </div>
            )}

            {!running && report && (
              <>
                <div
                  className={`card checkup-summary enter ${
                    attentionCount > 0 ? "has-attention" : watchCount === 0 && !report.stopped ? "all-good" : ""
                  }`}
                >
                  <div className="head">
                    <h3>
                      {report.stopped
                        ? "Check-up stopped early"
                        : attentionCount > 0
                          ? `${attentionCount} ${attentionCount === 1 ? "item needs" : "items need"} attention`
                          : watchCount > 0
                            ? `${watchCount} ${watchCount === 1 ? "item" : "items"} worth keeping an eye on`
                            : "Everything checked looks healthy"}
                    </h3>
                    <small>{formatDateTime(report.checked_at)}</small>
                  </div>
                  <p>
                    {report.pc_name} · {report.os}
                    {report.memory_gb !== null ? ` · ${report.memory_gb} GB memory` : ""}
                  </p>
                  {report.stopped && (
                    <small>Only checks that finished before you pressed Stop are shown below.</small>
                  )}
                </div>

                <ul className="list checkup-list">
                  {report.items.map((item) => (
                    <li key={item.id} className="checkup-row">
                      <div className="checkup-main">
                        <div className="conn-head">
                          <StatusIcon status={item.status} />
                          <b>{item.title}</b>
                          <span className={statusTagClass(item.status)}>
                            {STATUS_LABEL[item.status]}
                          </span>
                        </div>
                        <p className="checkup-sum">{item.summary}</p>
                        {item.detail && <small>{item.detail}</small>}
                      </div>
                      {item.fix_prompt && (
                        <button
                          type="button"
                          className={item.status === "attention" ? "primary" : ""}
                          disabled={fixingId !== null}
                          onClick={() => void handleFix(item)}
                        >
                          {fixingId === item.id ? "Opening..." : "Fix with AutoMend"}
                          <ArrowRight className="in after" aria-hidden />
                        </button>
                      )}
                    </li>
                  ))}
                </ul>
              </>
            )}
          </>
        )}

        {tab === "activity" && (
          <>
            <div className="line-up">
              <button
                type="button"
                disabled={loadingActivity}
                onClick={() => void loadActivity(practice)}
              >
                <RefreshCw className="in" aria-hidden />
                {loadingActivity ? "Checking..." : "Refresh"}
              </button>
              <button
                type="button"
                onClick={() =>
                  void onFix(
                    "My computer started having problems after a recent update",
                    practice,
                    practice ? "low_disk" : undefined,
                  )
                }
              >
                Problem started after an update? Ask AutoMend
              </button>
            </div>

            {loadingActivity && !activity && (
              <div className="skeleton-list" aria-busy="true" aria-label="Reading recent activity">
                <div className="skeleton-row" />
                <div className="skeleton-row" />
                <div className="skeleton-row" />
              </div>
            )}

            {activity && (
              <div className="activity-stack enter">
                <div className="stat-grid">
                  <div className="stat-card">
                    <small>Unexpected crashes (30 days)</small>
                    <strong>{activity.crashes_30d}</strong>
                  </div>
                  <div className="stat-card">
                    <small>Hardware errors (30 days)</small>
                    <strong>{activity.hardware_faults_30d}</strong>
                  </div>
                  <div className="stat-card">
                    <small>Sudden power losses (30 days)</small>
                    <strong>{activity.power_losses_30d}</strong>
                  </div>
                </div>

                {activity.problem_devices.length > 0 && (
                  <>
                    <h2>Devices reporting an error</h2>
                    <ul className="list">
                      {activity.problem_devices.map((d, i) => (
                        <li key={`${d.name}-${i}`}>
                          <div>
                            <b>{d.name}</b>
                            <small>
                              {d.kind || "Device"} · Error code {d.code}
                            </small>
                          </div>
                          <button
                            type="button"
                            onClick={() =>
                              void onFix(
                                `My ${d.name} is not working (error code ${d.code})`,
                                practice,
                                practice ? "camera" : undefined,
                              )
                            }
                          >
                            Check with AutoMend
                          </button>
                        </li>
                      ))}
                    </ul>
                  </>
                )}

                <h2>Recent system updates</h2>
                {activity.updates.length > 0 ? (
                  <ul className="list">
                    {activity.updates.map((u, i) => (
                      <li key={`${u.date}-${i}`}>
                        <div>
                          <b>{u.text}</b>
                          {u.date && (
                            <small>
                              <Clock className="in" aria-hidden />
                              {u.date}
                            </small>
                          )}
                        </div>
                      </li>
                    ))}
                  </ul>
                ) : (
                  <p>No recent system updates were reported on this PC.</p>
                )}

                <h2>Recent system errors</h2>
                {activity.errors.length > 0 ? (
                  <ul className="list">
                    {activity.errors.map((err, i) => (
                      <li key={`${err.date}-${i}`}>
                        <div>
                          <b>{err.source || "System"}</b>
                          <p>{err.text}</p>
                          {err.date && <small>{err.date}</small>}
                        </div>
                      </li>
                    ))}
                  </ul>
                ) : (
                  <p>No recent system errors were reported.</p>
                )}

                <h2>Changes made by AutoMend</h2>
                {activity.automend_changes.length > 0 ? (
                  <ul className="list">
                    {activity.automend_changes.map((ch) => (
                      <li key={ch.id}>
                        <div>
                          <b>{ch.title}</b>
                          <small>
                            {ch.before} → {ch.after} · {formatDateTime(ch.time)}
                          </small>
                        </div>
                        <span className={ch.state === "applied" ? "tag same" : "tag"}>
                          {ch.state === "undone"
                            ? "Put back"
                            : ch.state === "applied"
                              ? "Active"
                              : ch.state}
                        </span>
                      </li>
                    ))}
                  </ul>
                ) : (
                  <p>AutoMend has not changed any settings on this PC.</p>
                )}

                {activity.notes.length > 0 && (
                  <div className="note">
                    {activity.notes.map((n) => (
                      <p key={n}>{n}</p>
                    ))}
                  </div>
                )}
              </div>
            )}
          </>
        )}
      </div>
    </section>
  );
}
