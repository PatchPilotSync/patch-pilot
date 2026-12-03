import { useCallback, useEffect, useState, type ReactNode } from "react";
import {
  goBack,
  goBackPlan,
  history as loadHistory,
  undoChange,
  undoPreview,
  restorePrimaryVersion,
  type FilePreview,
  type GoBackPlan,
  type HistoryEntry,
  type HistoryView,
  type ProductChange,
} from "../api";
import { Badge, Button, Folder, Label, Loading, Notice, Panel, Tile, useFolders, type GlyphName, type Tone } from "../ui";

interface Props {
  /** Bumped when another window or a rescan changed the data. */
  refreshKey: number;
  onError: (e: string) => void;
}

/** One open panel at a time: an undo to confirm or a scan to go back to. */
type Open =
  | { kind: "undo"; id: number; files: FilePreview[] }
  | { kind: "primary"; id: number }
  | { kind: "primary-details"; id: number }
  | { kind: "back"; id: number; plan: GoBackPlan }
  | { kind: "details"; id: number };

/** The last History shown, so reopening the tab shows it at once while it refreshes. */
let lastView: HistoryView | null = null;

export function History({ refreshKey, onError }: Props) {
  const [view, setViewState] = useState<HistoryView | null>(lastView);
  const setView = useCallback((v: HistoryView) => {
    lastView = v;
    setViewState(v);
  }, []);
  const [open, setOpen] = useState<Open | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    loadHistory().then(setView, (e) => onError(String(e)));
  }, [refreshKey, onError, setView]);

  const run = useCallback(
    async (f: () => Promise<HistoryView | void>) => {
      setBusy(true);
      try {
        const v = await f();
        if (v) {
          setView(v);
          setOpen(null);
        }
      } catch (e) {
        onError(String(e));
      } finally {
        setBusy(false);
      }
    },
    [onError, setView],
  );

  if (!view) return <Loading text="Loading History…" compact />;

  return (
    <div className="flex flex-col pb-6">
      <header className="border-b border-line px-4 py-2.5">
        <h1 className="text-sm font-semibold">History</h1>
        <p
          className="text-xs text-dim"
          title="Files go back exactly; plug-ins are listed for you to change, never uninstalled. The latest Primary Rig versions are kept too, so an earlier one can be used again."
        >
          Scans that found a change, Primary Rig versions, and every file Patch Pilot changed here.
        </p>
      </header>
      {view.entries.length === 0 && (
        <Panel className="mx-3 mt-3 p-1">
          <Notice
            tone="dim"
            icon="clock"
            text={<span className="text-dim">Nothing yet. Changes show up here as they happen.</span>}
          />
        </Panel>
      )}
      {/* One panel per day, newest first, so a long history reads as a diary. */}
      {byDay(view.entries).map(([day, entries]) => (
        <section key={day}>
          <Label className="px-4 pb-1 pt-4">{day}</Label>
          <Panel divided className="mx-3">
            {entries.map((e) => {
              if (e.type === "primary") {
                const isOpen = open !== null && open.id === e.version && open.kind.startsWith("primary");
                return (
                  <div key={`p${e.version}`}>
                    <PrimaryRow
                      e={e}
                      busy={busy}
                      open={isOpen ? open : null}
                      onToggle={() =>
                        setOpen(isOpen && open?.kind === "primary-details" ? null : { kind: "primary-details", id: e.version })
                      }
                      onAsk={() => setOpen({ kind: "primary", id: e.version })}
                      onConfirm={() => run(() => restorePrimaryVersion(e.version))}
                      onCancel={() => setOpen(null)}
                    />
                  </div>
                );
              }
              const key = e.type === "scan" ? `s${e.snapshot_id}` : `f${e.id}`;
              const id = e.type === "scan" ? e.snapshot_id : e.id;
              const isOpen =
                open !== null &&
                open.id === id &&
                !open.kind.startsWith("primary") &&
                (e.type === "scan") === (open.kind !== "undo");
              return (
                <div key={key}>
                  {e.type === "scan" ? (
                    <ScanRow
                      e={e}
                      busy={busy}
                      open={isOpen ? open : null}
                      onToggle={() => setOpen(isOpen && open?.kind === "details" ? null : { kind: "details", id })}
                      onGoBack={() =>
                        run(async () => setOpen({ kind: "back", id, plan: await goBackPlan(e.snapshot_id) }))
                      }
                      onConfirm={() => run(() => goBack(e.snapshot_id))}
                      onCancel={() => setOpen(null)}
                    />
                  ) : (
                    <FilesRow
                      e={e}
                      busy={busy}
                      open={isOpen && open?.kind === "undo" ? open.files : null}
                      onUndo={() => run(async () => setOpen({ kind: "undo", id, files: await undoPreview(e.id) }))}
                      onConfirm={() => run(() => undoChange(e.id))}
                      onCancel={() => setOpen(null)}
                    />
                  )}
                </div>
              );
            })}
          </Panel>
        </section>
      ))}
    </div>
  );
}

/** Entries under "Today", "Yesterday", "Monday" or "12 October", newest first as they come. */
function byDay(entries: HistoryEntry[]): [string, HistoryEntry[]][] {
  const days: [string, HistoryEntry[]][] = [];
  for (const e of entries) {
    const day = dayLabel(e.at);
    const last = days[days.length - 1];
    if (last && last[0] === day) last[1].push(e);
    else days.push([day, [e]]);
  }
  return days;
}

function dayLabel(at: number): string {
  const d = new Date(at * 1000);
  const start = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const days = Math.round((start(new Date()) - start(d)) / 86400000);
  if (days <= 0) return "Today";
  if (days === 1) return "Yesterday";
  if (days < 7) return d.toLocaleDateString(undefined, { weekday: "long" });
  return d.toLocaleDateString(undefined, {
    day: "numeric",
    month: "long",
    year: d.getFullYear() === new Date().getFullYear() ? undefined : "numeric",
  });
}

function when(at: number): string {
  return new Date(at * 1000).toLocaleString(undefined, {
    day: "numeric",
    month: "short",
    hour: "numeric",
    minute: "2-digit",
  });
}

/** The time of day, for a line under its day's heading. */
function time(at: number): string {
  return new Date(at * 1000).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
}

function plural(n: number, word: string): string {
  return `${n} ${word}${n === 1 ? "" : "s"}`;
}

function summary(changes: ProductChange[]): string {
  const count = (c: ProductChange["change"]) => changes.filter((x) => x.change === c).length;
  return [
    [count("added"), "added"],
    [count("removed"), "removed"],
    [count("updated"), "updated"],
    [count("downgraded"), "downgraded"],
  ]
    .filter(([n]) => n)
    .map(([n, w], i) => (i === 0 ? `${plural(n as number, "plug-in")} ${w}` : `${n} ${w}`))
    .join(", ");
}

function Row({
  icon,
  tone,
  title,
  sub,
  right,
}: {
  icon: GlyphName;
  tone: Tone;
  title: ReactNode;
  sub?: ReactNode;
  right: ReactNode;
}) {
  return (
    <div className="flex items-center gap-2.5 py-1.5 pl-3 pr-4">
      <Tile name={icon} tone={tone} className="" />
      <div className="min-w-0 flex-1">
        <div className="truncate">{title}</div>
        {sub && <div className="truncate text-xs text-dim">{sub}</div>}
      </div>
      {right}
    </div>
  );
}

function ScanRow({
  e,
  busy,
  open,
  onToggle,
  onGoBack,
  onConfirm,
  onCancel,
}: {
  e: Extract<HistoryEntry, { type: "scan" }>;
  busy: boolean;
  open: Open | null;
  onToggle: () => void;
  onGoBack: () => void;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const title = e.first ? `First scan · ${plural(e.plugins, "plug-in")}` : summary(e.changes);
  return (
    <>
      <Row
        icon={e.first ? "flag" : "search"}
        tone="dim"
        title={
          e.changes.length > 0 ? (
            <button onClick={onToggle} className="hover:underline" aria-expanded={open?.kind === "details"}>
              {title}
            </button>
          ) : (
            title
          )
        }
        sub={`Scan · ${time(e.at)}`}
        right={
          e.latest ? (
            <span className="text-xs text-dim" title="The latest scan: this is how the machine is now.">
              Now
            </span>
          ) : (
            <Button
              variant="quiet"
              disabled={busy}
              onClick={onGoBack}
              title="Shows what it would take to get this machine back to how it was at this scan. Files Patch Pilot changed can be put back exactly; plug-ins are listed for you to reinstall or remove yourself. Nothing happens until you confirm."
            >
              Go back…
            </Button>
          )
        }
      />
      {open?.kind === "details" && (
        <ChangeGroups changes={e.changes} />
      )}
      {open?.kind === "back" && <GoBackPanel plan={open.plan} busy={busy} onConfirm={onConfirm} onCancel={onCancel} />}
    </>
  );
}

/**
 * A Primary Rig version (decision #145). Versions saved on their own from the
 * Primary machine land here, so a change can be taken back: "Use this version"
 * makes an earlier one the next version again.
 */
function PrimaryRow({
  e,
  busy,
  open,
  onToggle,
  onAsk,
  onConfirm,
  onCancel,
}: {
  e: Extract<HistoryEntry, { type: "primary" }>;
  busy: boolean;
  open: Open | null;
  onToggle: () => void;
  onAsk: () => void;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const what = e.changes.length > 0 ? ` · ${summary(e.changes)}` : "";
  const title = `Primary Rig v${e.version}${what}`;
  return (
    <>
      <Row
        icon="star"
        tone="accent"
        title={
          e.changes.length > 0 ? (
            <button onClick={onToggle} className="hover:underline" aria-expanded={open?.kind === "primary-details"}>
              {title}
            </button>
          ) : (
            title
          )
        }
        sub={`${e.note ?? "Saved"} · ${time(e.at)}`}
        right={
          e.latest ? (
            <span className="text-xs text-dim" title="The latest Primary Rig version: what every machine aims for now.">
              Now
            </span>
          ) : (
            <Button
              variant="quiet"
              disabled={busy}
              onClick={onAsk}
              title="Makes this version the Primary Rig again, for every machine. Nothing is installed or removed; machines are just measured against it."
            >
              Use this version…
            </Button>
          )
        }
      />
      {open?.kind === "primary-details" && <ChangeGroups changes={e.changes} />}
      {open?.kind === "primary" && (
        <div className="mb-2 ml-[46px] mr-4 rounded-md border border-line bg-canvas px-3 py-2 text-xs">
          <p className="font-medium">Make v{e.version} the Primary Rig again?</p>
          <p className="mt-1 text-dim">
            Every machine is then measured against it. If this is the Primary machine, its automatic updates turn off
            so the next scan doesn't save over it; turn them back on in Settings.
          </p>
          <div className="mt-2 flex justify-end gap-2">
            <Button variant="quiet" onClick={onCancel}>
              Cancel
            </Button>
            <Button disabled={busy} onClick={onConfirm}>
              Use v{e.version}
            </Button>
          </div>
        </div>
      )}
    </>
  );
}

const CHANGED: Record<ProductChange["change"], string> = {
  added: "Added",
  removed: "Removed",
  updated: "Updated",
  downgraded: "Downgraded",
};

function versions(c: ProductChange): string {
  if (c.change === "added") return c.to ?? "";
  if (c.change === "removed") return c.from ?? "";
  return `${c.from} → ${c.to}`;
}

/** What to do by hand to get a plug-in back to how it was then. */
function backStep(c: ProductChange): string {
  switch (c.change) {
    case "added":
      return `Reinstall ${c.name}${c.to ? ` ${c.to}` : ""}`;
    case "removed":
      return `Uninstall ${c.name}`;
    case "updated":
      return `Update ${c.name} to ${c.to}`;
    case "downgraded":
      return `Install ${c.name} ${c.to} (now ${c.from})`;
  }
}

function GoBackPanel({
  plan,
  busy,
  onConfirm,
  onCancel,
}: {
  plan: GoBackPlan;
  busy: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const blocked = plan.files.some((f) => f.missing_backup);
  const nothing = plan.files.length === 0 && plan.plugins.length === 0;
  return (
    <div className="mb-2 ml-[46px] mr-4 rounded-md border border-line bg-canvas px-3 py-2 text-xs">
      <p className="font-medium">Back to how this machine was on {when(plan.at)}</p>
      {nothing && <p className="mt-1 text-dim">Nothing to do: this machine already matches that scan.</p>}
      {plan.files.length > 0 && (
        <>
          <p className="mt-2 text-dim">Patch Pilot puts these files back:</p>
          <FileList files={plan.files} />
        </>
      )}
      {plan.plugins.length > 0 && (
        <>
          <p className="mt-2 text-dim">
            Plug-ins to change yourself (Patch Pilot never installs or uninstalls them):
          </p>
          <ul className="mt-1">
            {plan.plugins.map((c) => (
              <li key={c.product_id} className="flex gap-2 py-0.5">
                <span className="text-dim" aria-hidden="true">
                  ☐
                </span>
                <span className="min-w-0 flex-1 truncate">{backStep(c)}</span>
                {c.vendor && <span className="text-dim">{c.vendor}</span>}
              </li>
            ))}
          </ul>
        </>
      )}
      <div className="mt-2 flex justify-end gap-2">
        <Button variant="quiet" onClick={onCancel}>
          {plan.files.length > 0 ? "Cancel" : "Close"}
        </Button>
        {plan.files.length > 0 && (
          <Button disabled={busy || blocked} onClick={onConfirm}>
            Put {plural(plan.files.length, "file")} back
          </Button>
        )}
      </div>
    </div>
  );
}

function FilesRow({
  e,
  busy,
  open,
  onUndo,
  onConfirm,
  onCancel,
}: {
  e: Extract<HistoryEntry, { type: "files" }>;
  busy: boolean;
  open: FilePreview[] | null;
  onUndo: () => void;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const where = e.files.length === 1 ? `${e.files[0].folder}/${e.files[0].name}` : plural(e.files.length, "file");
  const blocked = open?.some((f) => f.missing_backup) ?? false;
  return (
    <>
      <Row
        icon={e.undone ? "undo" : "copies"}
        tone={e.undone ? "dim" : "accent"}
        title={<span className={e.undone ? "text-dim" : undefined}>{e.label}</span>}
        sub={`${where} · ${time(e.at)}`}
        right={
          e.undone ? (
            <Badge title="This change was undone: the files are back as they were before it.">Undone</Badge>
          ) : (
            <Button
              variant="quiet"
              disabled={busy || open !== null}
              onClick={onUndo}
              title="Puts these files back exactly as they were before this change. You see the list first."
            >
              Undo
            </Button>
          )
        }
      />
      {open && (
        <div className="mb-2 ml-[46px] mr-4 rounded-md border border-line bg-canvas px-3 py-2 text-xs">
          <FileList files={open} />
          {open.some((f) => f.changed_since) && (
            <p className="mt-1.5 text-warn">
              Files marked "edited since" changed after this. Undo saves them first, so you can undo the undo.
            </p>
          )}
          <div className="mt-2 flex justify-end gap-2">
            <Button variant="quiet" onClick={onCancel}>
              Cancel
            </Button>
            <Button disabled={busy || blocked} onClick={onConfirm}>
              Undo change
            </Button>
          </div>
        </div>
      )}
    </>
  );
}

/** A scan's changes, one folder per kind (Added, Updated, ...); short lists start open. */
function ChangeGroups({ changes }: { changes: ProductChange[] }) {
  const groups = (Object.keys(CHANGED) as ProductChange["change"][])
    .map((kind) => [kind, changes.filter((c) => c.change === kind)] as const)
    .filter(([, cs]) => cs.length > 0);
  const folders = useFolders(null, () => changes.length <= 12);
  return (
    <div className="pb-2 pl-[46px] pr-4 text-xs">
      {groups.map(([kind, cs]) => (
        <Folder
          key={kind}
          title={CHANGED[kind]}
          count={cs.length}
          className="px-0"
          open={folders.isOpen(kind)}
          onToggle={() => folders.toggle(kind)}
        >
          <ul className="pl-4">
            {cs.map((c) => (
              <li key={c.product_id} className="flex gap-2 py-0.5">
                <span className="min-w-0 flex-1 truncate">
                  {c.name}
                  {c.vendor && <span className="ml-2 text-dim">{c.vendor}</span>}
                </span>
                <span className="font-mono text-[11px] text-dim">{versions(c)}</span>
              </li>
            ))}
          </ul>
        </Folder>
      ))}
    </div>
  );
}

function FileList({ files }: { files: FilePreview[] }) {
  return (
    <ul className="mt-1">
      {files.map((f) => (
        <li key={f.path} className="flex items-center gap-2 py-0.5" title={f.path}>
          <span className="w-16 shrink-0 text-dim">{f.restore ? "Put back" : "Remove"}</span>
          <span className="min-w-0 flex-1 truncate">
            {f.name}
            <span className="ml-2 text-dim">{f.folder}</span>
          </span>
          {f.missing_backup ? (
            <span
              className="text-bad"
              title="The copy Patch Pilot saved before this change is gone from its data folder, so this file can't be put back."
            >
              saved copy missing
            </span>
          ) : (
            f.changed_since && (
              <Badge tone="amber" title="This file was changed again after Patch Pilot's change. Undo would replace that newer edit, which is saved first.">
                edited since
              </Badge>
            )
          )}
        </li>
      ))}
    </ul>
  );
}
