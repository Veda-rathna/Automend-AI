import type { ReactNode } from "react";

/** Bold and code inside one line. Everything stays plain text, never HTML. */
function inline(s: string): ReactNode[] {
  return s.split(/(\*\*[^*]+\*\*|`[^`]+`)/g).map((p, i) => {
    if (p.startsWith("**") && p.length > 4) return <strong key={i}>{p.slice(2, -2)}</strong>;
    if (p.startsWith("`") && p.length > 2) return <code key={i}>{p.slice(1, -1)}</code>;
    return p;
  });
}

/** Shows the small part of Markdown that AI models like to use. */
export function Text({ text }: { text: string }) {
  const out: ReactNode[] = [];
  let list: { ordered: boolean; items: string[] } | null = null;
  const flush = () => {
    if (!list) return;
    const items = list.items.map((x, i) => <li key={i}>{inline(x)}</li>);
    out.push(list.ordered ? <ol key={out.length}>{items}</ol> : <ul key={out.length}>{items}</ul>);
    list = null;
  };
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    const m = /^(?:[-*•]|(\d+)[.)])\s+(.*)$/.exec(line);
    if (m) {
      const ordered = m[1] !== undefined;
      if (list && list.ordered !== ordered) flush();
      list ??= { ordered, items: [] };
      list.items.push(m[2]);
      continue;
    }
    flush();
    if (line) out.push(<p key={out.length}>{inline(line.replace(/^#+\s+/, ""))}</p>);
  }
  flush();
  return <div className="text">{out}</div>;
}
