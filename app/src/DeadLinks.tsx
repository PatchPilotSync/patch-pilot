import { useCallback, useEffect, useState } from "react";
import { deadLinks, fixDeadLinks, type DeadLink } from "./api";
import { Button, Notice } from "./ui";

const folders = (n: number) => `${n} folder${n === 1 ? "" : "s"}`;
const name = (p: string) =>
  p.slice(Math.max(p.lastIndexOf("/"), p.lastIndexOf("\\")) + 1);

/**
 * Dead folder links (decision #151): a folder Patch Pilot puts files in that
 * links to a place that no longer exists, so nothing synced or brought over
 * can land there. One line with one button that swaps each link for an empty
 * real folder (the link points at nothing, so nothing is lost); the files
 * then arrive on the next sync. Shows nothing when there are none.
 */
export function DeadLinksNotice({ onError }: { onError: (e: string) => void }) {
  const [links, setLinks] = useState<DeadLink[]>([]);
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState<string | null>(null);

  const load = useCallback(() => {
    deadLinks().then(setLinks, (e) => onError(String(e)));
  }, [onError]);
  useEffect(() => {
    load();
    window.addEventListener("focus", load);
    return () => window.removeEventListener("focus", load);
  }, [load]);

  async function fix() {
    setBusy(true);
    try {
      const n = await fixDeadLinks(links.map((l) => l.path));
      setDone(
        `Made ${folders(n)}. The files meant for ${n === 1 ? "it" : "them"} arrive with the next sync.`,
      );
      load();
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(false);
    }
  }

  if (links.length === 0) {
    return done ? (
      <Notice
        tone="ok"
        icon="folder"
        text={<span className="text-ok">{done}</span>}
      />
    ) : null;
  }
  const apps = [...new Set(links.map((l) => l.app))].join(" and ");
  const names = links.map((l) => name(l.path)).join(", ");
  return (
    <Notice
      tone="warn"
      icon="folder"
      open={open}
      onToggle={() => setOpen((o) => !o)}
      text={
        <span className="font-medium" title={names}>
          {links.length === 1
            ? `${apps}'s ${names} folder links to a place that no longer exists, so nothing can sync into it.`
            : `${folders(links.length)} in ${apps}'s folder link to places that no longer exist, so nothing can sync into them.`}
        </span>
      }
      actions={
        <Button
          variant="link"
          onClick={fix}
          disabled={busy}
          title="Swaps each dead link for an empty folder. The link points at nothing, so nothing is lost; the files come back with the next sync."
          className="h-6 shrink-0 whitespace-nowrap px-2"
        >
          {busy
            ? "Fixing…"
            : links.length === 1
              ? "Make it a real folder"
              : "Make them real folders"}
        </Button>
      }
    >
      <ul className="flex flex-col gap-1 pb-1.5 pl-6 pr-2 pt-0.5 text-[11px] text-dim">
        {links.map((l) => (
          <li key={l.path} className="break-all">
            {l.path} → {l.target || "somewhere"} (gone)
          </li>
        ))}
      </ul>
    </Notice>
  );
}
