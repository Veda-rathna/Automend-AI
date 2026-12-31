import { getCurrentWindow } from "@tauri-apps/api/window";

export type Theme = "dark" | "light";

export const savedTheme = (): Theme => (localStorage.getItem("theme") === "light" ? "light" : "dark");

export function applyTheme(t: Theme) {
  localStorage.setItem("theme", t);
  document.documentElement.dataset.theme = t;
  // The title bar belongs to the system and is told separately.
  try {
    void getCurrentWindow().setTheme(t).catch(() => {});
  } catch {
    // Running outside Tauri (e.g. dev browser preview).
  }
}
