import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Waiting = "nothing" | "answer" | "sound_test" | "approval" | "confirmation" | "closed";
export type Stage = "understand" | "investigate" | "test" | "explain" | "approve" | "verify" | "finished";
export type Verdict = "software" | "simple_hardware" | "workshop" | "danger" | "unsure";
export type Provider = "chat_gpt" | "ollama" | "lm_studio" | "open_ai" | "anthropic" | "gemini" | "custom";
export type Reply = "works" | "not_fixed" | "new_problem";

export interface Card {
  title: string;
  exact: string;
  before: string;
  after: string;
  side_effects: string;
  undo: string;
  risk: "normal" | "strong";
  admin_reason: string | null;
}
export interface Theory {
  id: string;
  text: string;
  evidence_for: string[];
  evidence_against: string[];
  state: "possible" | "likely" | "confirmed" | "wrong";
}
export interface PartsReport {
  time: number;
  pc: string;
  other_pc: boolean;
  lines: { kind_name: string; before: string; now: string; answer: "same" | "changed" | "cant_tell" | "not_found" | "added"; note: string }[];
}
export interface PartsSaved {
  key: string;
  restarted: boolean;
  strong: string[];
  weak: string[];
}
export interface Prices {
  low: number;
  high: number;
  sources: { name: string; date: string; url: string; low: number; high: number }[];
}
export interface Specs {
  laptop: boolean | null;
  maker: string;
  model: string;
  processor: string;
  graphics: string[];
  sticks: { gb: number; ddr: string | null }[];
  drives: { name: string; kind: string; bus: string; gb: number; system: boolean }[];
  free_percent: number | null;
  memory_percent: number | null;
  battery_percent: number | null;
}
export interface MakerFacts {
  max_memory: { value: number; quote: string } | null;
  slots: { value: number; quote: string } | null;
  soldered: string | null;
  time: number;
}
export interface Advice {
  title: string;
  fit: "yes" | "no" | "cant_confirm" | "not_needed";
  answer: string;
  because: { text: string; source: string }[];
  check: string[];
  prices: Prices | null;
  money: "fits" | "tight" | "too_much" | null;
  needs_page: boolean;
}
export interface ServiceCard {
  part: string;
  part_name: string;
  brand: string | null;
  model: string | null;
  brand_page: string | null;
  prices: Prices | null;
  map_words: string;
}
export type CaseEvent =
  | { kind: "service"; card: ServiceCard }
  | { kind: "user" | "say" | "problem" | "sound_test"; text: string }
  | { kind: "checked"; label: string; ok: boolean }
  | { kind: "theory"; theory: string }
  | { kind: "verdict"; verdict: Verdict; text: string }
  | { kind: "proposal"; proposal: { id: string; action: { type: string }; card: Card; fingerprint: string }; why: string; workaround: boolean; answer: boolean | null }
  | { kind: "applied"; change_id: string; title: string; before: string; after: string; measured: { label: string; before: string[]; after: string[] } | null }
  | { kind: "guide"; text: string; steps: string[]; open: string | null }
  | { kind: "undone"; title: string }
  | { kind: "finished"; outcome: "solved" | "not_solved"; summary: string[] };

export interface Case {
  id: string;
  created: number;
  title: string;
  stage: Stage;
  waiting: Waiting;
  outcome: "solved" | "not_solved" | null;
  theories: Theory[];
  events: CaseEvent[];
  sent: string[];
}
export interface Change {
  id: string;
  case_id: string;
  time: number;
  action: { type: string };
  card: Card;
  state: "started" | "applied" | "failed" | "undone";
}
export interface Connection {
  provider: Provider;
  model: string;
  url: string;
}
export interface SavedConnection extends Connection {
  id: string;
  has_key: boolean;
}
export interface Info {
  connections: SavedConnection[];
  active: string | null;
  data_folder: string;
}
export interface SaveResult {
  id: string;
  kept: boolean;
}
export interface RemoveResult {
  was_active: boolean;
  told_openai: boolean;
}
export type HealthStatus = "good" | "watch" | "attention" | "unknown";
export interface HealthItem {
  id: string;
  title: string;
  status: HealthStatus;
  summary: string;
  detail: string;
  fix_prompt: string | null;
}
export interface CheckupProgress {
  index: number;
  total: number;
  label: string;
  ok: boolean;
  done: boolean;
}
export interface CheckupReport {
  checked_at: number;
  pc_name: string;
  os: string;
  memory_gb: number | null;
  items: HealthItem[];
  stopped: boolean;
}
export interface RecentUpdate {
  date: string;
  text: string;
}
export interface RecentError {
  date: string;
  source: string;
  text: string;
}
export interface DeviceIssue {
  name: string;
  kind: string;
  code: number;
}
export interface RecentChange {
  id: string;
  case_id: string;
  time: number;
  title: string;
  before: string;
  after: string;
  state: "started" | "applied" | "failed" | "undone";
}
export interface ActivityReport {
  checked_at: number;
  pc_name: string;
  os: string;
  updates: RecentUpdate[];
  errors: RecentError[];
  problem_devices: DeviceIssue[];
  crashes_30d: number;
  hardware_faults_30d: number;
  power_losses_30d: number;
  automend_changes: RecentChange[];
  notes: string[];
}
export type PracticeScenario =
  | "auto"
  | "internet"
  | "sound"
  | "failing_drive"
  | "worn_battery"
  | "low_disk"
  | "printer"
  | "camera"
  | "crashes"
  | "healthy";

export const api = {
  startCase: (text: string, practice: boolean, scenario?: PracticeScenario) =>
    invoke<Case>("start_case", { text, practice, scenario: scenario ?? null }),
  send: (id: string, text: string) => invoke<void>("send_message", { id, text }),
  approve: (id: string, fingerprint: string) => invoke<void>("approve", { id, fingerprint }),
  decline: (id: string) => invoke<void>("decline", { id }),
  soundTest: (id: string, yes: boolean) => invoke<void>("sound_test", { id, yes }),
  confirm: (id: string, reply: Reply) => invoke<void>("confirm", { id, reply }),
  stop: (id: string) => invoke<void>("stop", { id }),
  undo: (caseId: string, changeId: string) => invoke<void>("undo", { caseId, changeId }),
  deleteCase: (id: string) => invoke<void>("delete_case", { id }),
  cases: () => invoke<Case[]>("cases"),
  changes: () => invoke<Change[]>("changes"),
  info: () => invoke<Info>("info"),
  listModels: (connection: Connection, key: string) => invoke<string[]>("list_models", { connection, key }),
  saveConnection: (connection: Connection, key: string, activate: boolean) =>
    invoke<SaveResult>("save_connection", { connection, key, activate }),
  selectConnection: (id: string | null) => invoke<void>("select_connection", { id }),
  removeConnection: (id: string) => invoke<RemoveResult>("remove_connection", { id }),
  chatgptStatus: () => invoke<{ email: string | null; earlier: string | null }>("chatgpt_status"),
  chatgptSignIn: (other: boolean) => invoke<boolean>("chatgpt_sign_in", { other }),
  chatgptCancel: () => invoke<void>("chatgpt_cancel"),
  chatgptSignOut: () => invoke<boolean>("chatgpt_sign_out"),
  openPlace: (place: string) => invoke<void>("open_place", { place }),
  openPage: (url: string) => invoke<void>("open_page", { url }),
  openMap: (words: string, city: string) => invoke<void>("open_map", { words, city }),
  runCheckup: (practice: boolean, scenario?: PracticeScenario) =>
    invoke<CheckupReport>("run_checkup", { practice, scenario: scenario ?? null }),
  stopCheckup: () => invoke<void>("stop_checkup"),
  recentActivity: (practice: boolean) => invoke<ActivityReport>("recent_activity", { practice }),
  caseSummary: (id: string) => invoke<string>("case_summary", { id }),
  partsStatus: () => invoke<{ pending: boolean | null; saved: number | null }>("parts_status"),
  partsStart: () => invoke<void>("parts_start"),
  partsCancel: () => invoke<void>("parts_cancel"),
  partsFinish: () => invoke<PartsSaved>("parts_finish"),
  partsExport: () => invoke<boolean>("parts_export"),
  partsCompare: (file: string | null, key: string) => invoke<PartsReport>("parts_compare", { file, key }),
  partsExample: () => invoke<PartsReport>("parts_example"),
  printPage: () => invoke<void>("print_page"),
  myPc: (practice: boolean) => invoke<{ specs: Specs; page: MakerFacts | null }>("my_pc", { practice }),
  upgradeAnswer: (question: string, specs: Specs) => invoke<{ text: string; list: Advice[] }>("upgrade_answer", { question, specs }),
  openSpecsSearch: (model: string) => invoke<void>("open_specs_search", { model }),
  saveMakerPage: (text: string, model: string) => invoke<MakerFacts>("save_maker_page", { text, model }),
  onCase: (f: (c: Case) => void) => listen<Case>("case", (e) => f(e.payload)),
  onCheckupProgress: (f: (p: CheckupProgress) => void) =>
    listen<CheckupProgress>("checkup-progress", (e) => f(e.payload)),
};
