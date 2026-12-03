import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  addToGolden,
  rigName,
  bringFiles,
  fileKey,
  filesToBring,
  updateGoldenFrom,
  compareMachine,
  removeMachine,
  ignoreItems,
  ignoreSuggestions,
  unignoreSuggestions,
  isReapack,
  FORMAT_LABEL,
  groupSummary,
  openVendorApp,
  planProgress,
  planTick,
  reaperFileLabel,
  STATE_HINT,
  STATE_LABEL,
  SUGGESTION_GROUP,
  vaultMatches,
  vaultRun,
  vendorApps,
  type BringView,
  type ComparisonRow,
  type Disk,
  type Reason,
  type FileToBring,
  type MachineCard,
  type MachineComparison,
  type MachinesView,
  type Matcher,
  type Os,
  type ParityState,
  type PluginFormat,
  type SetupProgress,
  type SetupStep,
  type SuggestionGroup,
  type TemplateReadiness,
  type VaultMatch,
  type VendorApp,
} from "../api";
import { IgnoreButton, IgnoredNotice, pathRules, productRules, useIgnores } from "../Ignore";
import { bringSummary, type BringSummary, isReaperScript, isTemplate, Needs } from "../bring";
import { OtherFormatsNote, ProgressEdge, StepExtras, StepList, useQuickSteps, type Actions } from "./Setup";
import { formatSize } from "./VaultTriage";
import { TemplateLine, templateInfo } from "../Templates";
import { DiskList, DiskSummary, LowDiskNotice } from "../Disks";
import { ReaperExtensionsNotice } from "../ReaperExtensions";
import { ReaperStartupNotice } from "../ReaperStartup";
import { FilesGuide } from "../FilesGuide";
import {
  Badge,
  Button,
  buildTree,
  Chevron,
  ContextMenu,
  Folder,
  FolderTree,
  Glyph,
  inputClass,
  isConflictCopy,
  Label,
  Loading,
  Notice,
  Panel,
  ScoreBar,
  scoreColor,
  scoreTone,
  Tile,
  timeAgo,
  TONE_TINT,
  treeItems,
  useFolders,
  type GlyphName,
  type Tone,
} from "../ui";

const STATE_ORDER: ParityState[] = [
  "missing",
  "incomplete",
  "outdated",
  "modified",
  "version_unknown",
  "newer_than_golden",
  "extra",
  "not_applicable",
  "in_parity",
];

/** Each parity state's icon and colour (decision #109): red for missing, amber for what needs a look. */
export const STATE_TILE: Record<ParityState, [GlyphName, Tone]> = {
  missing: ["x", "bad"],
  incomplete: ["layers", "warn"],
  outdated: ["download", "warn"],
  modified: ["pencil", "warn"],
  version_unknown: ["question", "warn"],
  newer_than_golden: ["up", "ok"],
  extra: ["plus", "dim"],
  not_applicable: ["minus", "dim"],
  in_parity: ["check", "ok"],
};

/** What a row is, as an icon: a plug-in, an app, a template, a script... */
function kindGlyph(r: ComparisonRow): GlyphName {
  if (r.product_id.startsWith("presets/")) return "folder";
  if (r.product_id.startsWith("reaper-script/") || isReapack(r.product_id)) return "code";
  if (r.product_id.startsWith("reaper-theme/")) return "image";
  if (r.product_id.startsWith("reaper-config/")) return "sliders";
  const kind: Record<ComparisonRow["kind"], GlyphName> = {
    plugin: "knob",
    vendor_app: "apps",
    license_tool: "key",
    daw_asset: "doc",
    folder: "folder",
    config: "sliders",
  };
  return kind[r.kind] ?? "knob";
}

/** States that need work: their rows can be ignored. */
const OPEN_STATES: ParityState[] = ["missing", "incomplete", "outdated", "modified", "version_unknown"];

/** Rows in a state folder above this many are split into vendor folders. */
const FLAT_MAX = 30;

/**
 * A long state group split into one folder per vendor, with ReaPack packages
 * (thousands, sometimes) in one folder of their own. Null when a flat list reads fine.
 */
function subGroups(rows: ComparisonRow[]): [string, ComparisonRow[]][] | null {
  const reapack = rows.filter((r) => isReapack(r.product_id));
  const files = rows.filter(isReaperFile);
  if (rows.length <= FLAT_MAX && reapack.length <= 1 && files.length <= 1) return null;
  const groups = byVendor(rows.filter((r) => !isReapack(r.product_id) && !isReaperFile(r)));
  if (files.length) groups.push([REAPER_FILES, files]);
  if (reapack.length) groups.push(["ReaPack", reapack]);
  return groups.length > 1 || reapack.length > 1 || files.length > 1 ? groups : null;
}

/** The folder Reaper's own files (scripts, themes, templates, key maps) go in, nested by their paths. */
const REAPER_FILES = "Reaper files";

/** A file from Reaper's resource folder; its name is its path there, e.g. `ColorThemes/Default_7.0.ReaperThemeZip`. */
const isReaperFile = (r: ComparisonRow) => /^reaper-(script|theme|config|template)\//.test(r.product_id);

/** Reaper's resource folders under friendlier names. */
const REAPER_FOLDER: Record<string, string> = {
  Scripts: "Scripts",
  ColorThemes: "Themes",
  FXChains: "FX chains",
  TrackTemplates: "Track templates",
  ProjectTemplates: "Project templates",
};

/** `Scripts/ReaTeam Scripts/Items/x.lua` -> Scripts, ReaTeam Scripts, Items. Loose files (`reaper-kb.ini`) are configuration. */
function reaperDirs(r: ComparisonRow): string[] {
  const dirs = r.name.split("/").slice(0, -1);
  if (dirs.length === 0) return ["Configuration"];
  return [REAPER_FOLDER[dirs[0]] ?? dirs[0], ...dirs.slice(1)];
}

/** Rows in one folder per vendor, A to Z. */
function byVendor(rows: ComparisonRow[]): [string, ComparisonRow[]][] {
  const by = new Map<string, ComparisonRow[]>();
  for (const r of rows) {
    const k = r.vendor || "Unknown vendor";
    by.set(k, [...(by.get(k) ?? []), r]);
  }
  return [...by.entries()].sort(([a], [b]) => a.localeCompare(b));
}

function DiffRow({
  r,
  label,
  pad,
  selected,
  onSelect,
  showVendor,
  ignore,
}: {
  r: ComparisonRow;
  /** Shown instead of the name, e.g. just the file name inside a path folder. */
  label?: string;
  /** Left padding in pixels, to line up with the folder title above. */
  pad: number;
  selected: ComparisonRow | null;
  onSelect: (r: ComparisonRow) => void;
  showVendor: boolean;
  /** Ignore it on this machine (rows that need work). */
  ignore?: IgnoreRows;
}) {
  return (
    <li
      className={`group flex items-center pr-3 ${selected?.product_id === r.product_id ? "bg-sel" : "hover:bg-sel/60"}`}
    >
      <button
        onClick={() => onSelect(r)}
        style={{ paddingLeft: pad }}
        className="flex h-7 min-w-0 flex-1 items-center gap-2.5 pr-1 text-left"
      >
        <span className="min-w-0 flex-1 truncate" title={label ? r.name : undefined}>
          {label ?? r.name}
          {showVendor && r.vendor && <span className="ml-2 text-xs text-dim">{r.vendor}</span>}
        </span>
        {isConflictCopy(r.name) && (
          <span title="A copy a sync app (Dropbox, OneDrive...) made when two machines changed this file at once. You can delete it.">
            <Badge tone="amber">conflict copy</Badge>
          </span>
        )}
        {r.works_with_missing.length > 0 && r.state !== "missing" && (
          <span title={`Needs files this machine doesn't have: ${r.works_with_missing.join(", ")}`}>
            <Badge tone="amber">
              needs {r.works_with_missing.length} file{r.works_with_missing.length === 1 ? "" : "s"}
            </Badge>
          </span>
        )}
        {r.needed_by_templates && (
          <span title="A template uses this plug-in, so it counts three times as much towards the score.">
            <Badge tone="amber">template</Badge>
          </span>
        )}
        {r.missing_formats.map((f) => (
          <span key={f} title={`The Primary Rig has this as ${FORMAT_LABEL[f]} too; that format isn't installed.`}>
            <Badge>no {FORMAT_LABEL[f]}</Badge>
          </span>
        ))}
        {(!label || versionPair(r)) && (
          <span className="w-28 shrink-0 text-right font-mono text-[11px] text-dim" title={versionHint(r)}>
            {versionPair(r)}
          </span>
        )}
      </button>
      {ignore && OPEN_STATES.includes(r.state) && (
        <IgnoreButton disabled={ignore.busy} onIgnore={() => ignore.run(label ?? r.name, [r])} />
      )}
    </li>
  );
}

/** Ignore (decision #65) rows of a machine's comparison. */
interface IgnoreRows {
  busy: boolean;
  run: (label: string, rows: ComparisonRow[]) => void;
  /** The same for things with no row: a plug-in or template named by a template's notice. */
  rules: (label: string, rules: Matcher[]) => void;
}

/** What to ignore for these rows: Reaper files by path (a folder as one), ReaPack as a whole, the rest by product. */
function rowRules(rows: ComparisonRow[]): Matcher[] {
  const files = rows.filter(isReaperFile);
  const reapack = rows.some((r) => isReapack(r.product_id));
  const rest = rows.filter((r) => !isReaperFile(r) && !isReapack(r.product_id));
  return [
    ...pathRules(files.map((r) => ({ root: "REAPER_RESOURCES", rel: r.name }))),
    ...(reapack ? [{ vendor: "ReaPack" }] : []),
    ...productRules(rest.map((r) => r.product_id)),
  ];
}

/** A folder header's Ignore, for its rows that need work. */
function IgnoreFolder({ label, rows, ignore }: { label: string; rows: ComparisonRow[]; ignore: IgnoreRows }) {
  const work = rows.filter((r) => OPEN_STATES.includes(r.state));
  if (!work.length) return null;
  return <IgnoreButton disabled={ignore.busy} onIgnore={() => ignore.run(label, work)} />;
}

/** A request, from the tray popover, to show one machine (and maybe its plan). */
export interface Focus {
  id: string;
  plan: boolean;
  /** Makes repeated requests for the same machine distinct. */
  at: number;
}

interface Props {
  view: MachinesView;
  focus: Focus | null;
  /** The machine the user picked. Kept by App so scans, syncs and tab switches don't lose it. */
  chosen: string | null;
  onChoose: (id: string) => void;
  /** Rescan this machine, from its right-click menu. */
  onRescan: () => void;
  onError: (e: string) => void;
}

/**
 * The last comparison of each machine, shown straight away when it's picked
 * again (or the window reopens) while a fresh one runs. Lives as long as the
 * app, which stays in the tray.
 */
const lastComparison = new Map<string, MachineComparison>();
/** Steps before Get Up To Speed has loaded, one array so effects don't rerun. */
const NO_STEPS: SetupStep[] = [];

export function Compare({ view, focus, chosen, onChoose, onRescan, onError }: Props) {
  // A refresh can briefly list fewer machines (a sync landing); fall back for
  // the moment but keep the choice, so it comes back when the machine does.
  const selected = view.machines.some((m) => m.id === chosen) ? chosen : (view.machines[0]?.id ?? null);
  const card = view.machines.find((m) => m.id === selected) ?? null;
  const [loaded, setData] = useState<MachineComparison | null>(() =>
    selected ? (lastComparison.get(selected) ?? null) : null,
  );
  // True while a fresh comparison runs behind the one shown.
  const [refreshing, setRefreshing] = useState(false);
  // Never show one machine's comparison under another machine's name.
  const data = loaded?.machine.id === selected ? loaded : null;
  const [plan, setPlan] = useState(false);
  const [rowId, setRowId] = useState<string | null>(null);
  const row = data?.comparison.rows.find((r) => r.product_id === rowId) ?? null;
  const setRow = (r: ComparisonRow | null) => setRowId(r?.product_id ?? null);
  const [wantPlan, setWantPlan] = useState(focus?.plan ?? false);
  const [busy, setBusy] = useState(false);
  const bring = useBringHere(data?.machine ?? null, view, onError);

  // Both refresh every window through `data-changed`, which reloads `view`.
  const suggest: SuggestActions = {
    busy,
    add: (ids) => {
      if (!data) return;
      setBusy(true);
      addToGolden(data.machine.id, ids).catch((e) => onError(String(e))).finally(() => setBusy(false));
    },
    update: () => {
      if (!data) return;
      setBusy(true);
      updateGoldenFrom(data.machine.id).catch((e) => onError(String(e))).finally(() => setBusy(false));
    },
    ignore: (rs) => {
      setBusy(true);
      ignoreSuggestions(rs.map((r) => ({ product: r.product_id, version: r.machine_version })))
        .catch((e) => onError(String(e)))
        .finally(() => setBusy(false));
    },
    unignore: (rs) => {
      setBusy(true);
      unignoreSuggestions(rs.map((r) => ({ product: r.product_id, version: r.machine_version })))
        .catch((e) => onError(String(e)))
        .finally(() => setBusy(false));
    },
  };

  useEffect(() => {
    if (focus) setWantPlan(focus.plan);
  }, [focus]);

  useEffect(() => {
    if (!wantPlan || !data || data.machine.id !== selected) return;
    setWantPlan(false);
    setPlan(true);
  }, [wantPlan, data, selected]);

  useEffect(() => {
    setData(selected ? (lastComparison.get(selected) ?? null) : null);
    setPlan(false);
    setRowId(null);
  }, [selected]);

  // A rescan or sync reloads `view`; the open row, checklist and folders stay as they are.
  // Comparing a big rig takes a while and `view` can reload many times
  // meanwhile (a sync landing, a rescan, drive space): starting over each
  // time meant the comparison never arrived on a busy rig. So one runs at a
  // time per machine, its answer always lands if that machine is still
  // picked, and one more runs afterwards if anything changed in between.
  const picked = useRef(selected);
  picked.current = selected;
  const running = useRef<{ id: string; again: boolean } | null>(null);
  const compareNow = useCallback(
    (id: string) => {
      const inFlight = running.current;
      if (inFlight?.id === id) {
        inFlight.again = true;
        return;
      }
      const mine = { id, again: false };
      running.current = mine;
      setRefreshing(true);
      compareMachine(id)
        .then(
          (d) => {
            lastComparison.set(d.machine.id, d);
            if (picked.current === id) setData(d);
          },
          (e) => picked.current === id && onError(String(e)),
        )
        .finally(() => {
          // Another machine was picked meanwhile; its own run reports.
          if (running.current !== mine) return;
          running.current = null;
          if (mine.again && picked.current === id) compareNow(id);
          else setRefreshing(false);
        });
    },
    [onError],
  );
  useEffect(() => {
    if (selected && view.golden_version !== null) compareNow(selected);
  }, [selected, view, compareNow]);

  return (
    <div className="flex h-full min-h-0">
      {/* Both side panes narrow on a small window, so the list in the middle keeps room for names. */}
      <aside className="flex w-52 shrink-0 flex-col border-r border-line bg-panel max-lg:w-44">
        <Label className="px-4 pb-1.5 pt-3">Machines</Label>
        <ul className="flex flex-1 flex-col gap-0.5 overflow-auto px-2">
          {view.machines.map((m) => (
            <MachineItem
              key={m.id}
              m={m}
              active={m.id === selected}
              onClick={() => onChoose(m.id)}
              onRescan={onRescan}
              onError={onError}
            />
          ))}
        </ul>
        {view.machines.length < 2 && (
          <p className="p-4 text-[11px] leading-relaxed text-dim">
            Your other machines show up here once they're linked. Use Link a machine in the top bar.
          </p>
        )}
      </aside>

      <section className="min-w-0 flex-1 overflow-auto">
        {view.golden_version === null ? (
          <Empty text="Make a Primary Rig first. Scan your main machine and choose Make Primary." />
        ) : !data ? (
          selected ? (
            <Loading
              text={
                // The Primary Rig was saved from this one: nothing to compare it "with".
                card?.golden_source
                  ? `Checking what changed ${card.is_this_machine ? "here" : `on ${card.name}`} since the Primary Rig was saved…`
                  : "Comparing with the Primary Rig…"
              }
              compact
            />
          ) : (
            <Empty text="No machines yet." />
          )
        ) : plan ? (
          <PlanView
            id={data.machine.id}
            name={data.machine.name}
            here={data.machine.is_this_machine}
            disks={card?.disks ?? data.machine.disks}
            os={data.machine.os}
            refresh={view}
            onError={onError}
            onBack={() => setPlan(false)}
          />
        ) : (
          <Diff
            data={data}
            selected={row}
            onSelect={setRow}
            suggest={suggest}
            bring={bring}
            onPlan={() => setPlan(true)}
            onError={onError}
            refreshing={refreshing}
            rig={rigName(view.golden_name)}
          />
        )}
      </section>

      {/* Up To Speed is a checklist with nothing to select, so it gets the room. */}
      {!plan && (
        <aside className="w-64 shrink-0 overflow-auto border-l border-line bg-panel max-lg:w-52">
          {row && data ? (
            <Detail
              row={row}
              machine={data.machine}
              version={data.golden_version}
              suggested={data.suggested.includes(row.product_id)}
              suggest={suggest}
              bring={bring}
            />
          ) : (
            <div className="flex flex-col gap-5 p-4">
              <p className="flex items-start gap-2 text-xs text-dim">
                <Glyph name="info" className="mt-px" />
                Select a row to see its versions here and on the Primary Rig.
              </p>
              {card && card.disks.length > 0 && (
                <section className="flex flex-col gap-2">
                  <Label>{card.is_this_machine ? "Drives on this machine" : `Drives on ${card.name}`}</Label>
                  <div className="rounded-lg border border-line bg-canvas px-3 py-2.5">
                    <DiskList disks={card.disks} os={card.os} showWhen={!card.is_this_machine} />
                  </div>
                </section>
              )}
            </div>
          )}
        </aside>
      )}
    </div>
  );
}

/**
 * A machine in the sidebar. Right-click: Rescan for this machine; Remove for
 * the others (decision #100), asked again in place since it forgets its scans.
 */
function MachineItem({
  m,
  active,
  onClick,
  onRescan,
  onError,
}: {
  m: MachineCard;
  active: boolean;
  onClick: () => void;
  onRescan: () => void;
  onError: (e: string) => void;
}) {
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  const closeMenu = useCallback(() => setMenu(null), []);

  if (confirm) {
    return (
      <li className="flex flex-col gap-1.5 rounded-md border border-line bg-canvas px-2.5 py-2 shadow-sm">
        <span className="font-medium">Remove {m.name}?</span>
        <span className="text-[11px] leading-snug text-dim">
          Its scans here are forgotten. The Primary Rig stays as it is. If it scans again while linked, it comes back.
        </span>
        <span className="flex gap-1">
          <Button
            disabled={busy}
            onClick={() => {
              setBusy(true);
              lastComparison.delete(m.id);
              removeMachine(m.id).catch((e) => {
                onError(String(e));
                setBusy(false);
                setConfirm(false);
              });
            }}
          >
            Remove
          </Button>
          <Button variant="quiet" disabled={busy} onClick={() => setConfirm(false)}>
            Cancel
          </Button>
        </span>
      </li>
    );
  }

  return (
    <li>
      {menu && (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          onClose={closeMenu}
          items={
            m.is_this_machine
              ? [{ label: "Rescan this machine", onSelect: onRescan }]
              : [{ label: "Remove from Patch Pilot…", onSelect: () => setConfirm(true), danger: true }]
          }
        />
      )}
      <button
        onClick={onClick}
        onContextMenu={(e) => {
          e.preventDefault();
          setMenu({ x: e.clientX, y: e.clientY });
        }}
        className={`flex w-full flex-col gap-1.5 rounded-md border px-2.5 py-2 text-left ${
          active ? "border-line bg-canvas shadow-sm" : "border-transparent hover:bg-sel/50"
        }`}
      >
        <span className="flex w-full items-baseline gap-2">
          <span className="min-w-0 flex-1 truncate font-medium">{m.name}</span>
          <span className={`font-semibold tabular-nums ${scoreColor(m.score)}`}>{m.score ?? "–"}</span>
        </span>
        <ScoreBar score={m.score} className="w-full" />
        <span className="flex w-full items-baseline gap-2 text-[11px] text-dim">
          <span className="min-w-0 flex-1 truncate">
            {/* Primary first: the line is cut short in the narrow list. */}
            {m.golden_source ? "Primary · " : ""}
            {m.os === "macos" ? "macOS" : "Windows"}
            {m.is_this_machine ? " · this machine" : ""}
            {m.profile ? ` · ${m.profile.name}` : ""}
          </span>
          <DiskSummary disks={m.disks} os={m.os} named={false} className="shrink-0 tabular-nums" />
        </span>
      </button>
    </li>
  );
}

/**
 * What the score lost to, in points off 100 (decision #134): one line naming
 * the biggest reason, which opens to every reason on its own row, biggest first.
 */
function ScoreWhy({
  score,
  reasons,
  since,
}: {
  score: number;
  reasons: Reason[];
  /** On the Primary machine, where the reasons are changes made since its version was saved: "here" / "on Studio PC". */
  since?: string;
}) {
  const [open, setOpen] = useState(false);
  const sorted = useMemo(() => [...reasons].sort((a, b) => b.points - a.points), [reasons]);
  const rest = sorted.length - 1;
  return (
    <Notice
      tone={scoreTone(score)}
      icon="info"
      text={
        <>
          Why {score}, not 100
          <span className="ml-2 text-dim">
            {sorted[0].text}
            {rest > 0 && ` and ${rest} smaller thing${rest === 1 ? "" : "s"}`}
          </span>
        </>
      }
      open={open}
      onToggle={() => setOpen(!open)}
    >
      <ul className="flex flex-col gap-1">
        {sorted.map((r) => {
          const n = Math.round(r.points);
          return (
            <li key={r.text} className="flex items-baseline gap-3">
              <span className="min-w-0 flex-1 truncate" title={r.text}>
                {r.text}
              </span>
              {n >= 1 ? (
                <span className="shrink-0 tabular-nums">
                  −{n} point{n === 1 ? "" : "s"}
                </span>
              ) : (
                <span className="shrink-0 text-dim">under a point</span>
              )}
            </li>
          );
        })}
      </ul>
      <p className="text-[11px] text-dim">
        {since && `All of it changed ${since} since the Primary Rig was saved. `}
        Each item weighs by kind. Anything a template needs counts three times as much.
      </p>
    </Notice>
  );
}

/**
 * "Update Primary Rig" at the top of the Primary machine's comparison. It
 * changes what every machine is measured against, so it asks once first.
 */
function UpdatePrimary({
  name,
  next,
  busy,
  onUpdate,
}: {
  name: string;
  next: number;
  busy: boolean;
  onUpdate: () => void;
}) {
  const [asking, setAsking] = useState(false);
  if (!asking)
    return (
      <Button
        disabled={busy}
        onClick={() => setAsking(true)}
        className="shrink-0"
        title={`Saves ${name}'s latest scan as Primary Rig v${next}, for every linked machine.`}
      >
        Update Primary Rig
      </Button>
    );
  return (
    <div className="flex min-w-0 shrink items-center gap-1.5">
      <span className="min-w-0 truncate text-[11px] text-dim" title={`Every linked machine is then compared with v${next}.`}>
        Save {name}'s latest scan as v{next}?
      </span>
      <Button variant="quiet" onClick={() => setAsking(false)} className="shrink-0">
        Cancel
      </Button>
      <Button
        disabled={busy}
        onClick={() => {
          setAsking(false);
          onUpdate();
        }}
        className="shrink-0"
      >
        Save v{next}
      </Button>
    </div>
  );
}

function Empty({ text }: { text: string }) {
  return <p className="p-6 text-dim">{text}</p>;
}

function Diff({
  data,
  selected,
  onSelect,
  suggest,
  bring,
  onPlan,
  onError,
  refreshing,
  rig,
}: {
  data: MachineComparison;
  selected: ComparisonRow | null;
  onSelect: (r: ComparisonRow) => void;
  suggest: SuggestActions;
  bring: BringHere;
  onPlan: () => void;
  onError: (e: string) => void;
  /** The last comparison is shown while a fresh one runs. */
  refreshing: boolean;
  /** What the Primary Rig is called (decision #148). */
  rig: string;
}) {
  const { machine, comparison: c } = data;
  const [ignoring, setIgnoring] = useState(false);
  // `data-changed` reloads the comparison without what was ignored.
  const ignoreRules = (label: string, rules: Matcher[]) => {
    if (!rules.length) return;
    setIgnoring(true);
    ignoreItems(machine.id, label, rules)
      .catch((e) => onError(String(e)))
      .finally(() => setIgnoring(false));
  };
  const ignore: IgnoreRows = {
    busy: ignoring,
    run: (label, rs) => ignoreRules(label, rowRules(rs)),
    rules: ignoreRules,
  };
  const [vendor, setVendor] = useState("");
  const [format, setFormat] = useState<PluginFormat | "">("");
  const [filtering, setFiltering] = useState(false);
  // Every group starts folded (decision #134): the counts say where to look.
  const folders = useFolders("compare");
  // The whole list can be put away (decision #140); the choice is remembered.
  const panel = useFolders("compare.panel", () => true);
  const showItems = panel.isOpen("items");

  const vendors = useMemo(() => [...new Set(c.rows.map((r) => r.vendor).filter(Boolean))].sort(), [c]);
  const formats = useMemo(
    () => [...new Set(c.rows.flatMap((r) => [...r.golden_items, ...r.machine_items].map((i) => i.format)))]
      .filter((f): f is PluginFormat => f !== null),
    [c],
  );

  const filtered = vendor !== "" || format !== "";
  // The rows that pass the filters, by state.
  const byState = useMemo(() => {
    const by = new Map<ParityState, ComparisonRow[]>();
    for (const r of c.rows) {
      if (vendor && r.vendor !== vendor) continue;
      if (format && ![...r.golden_items, ...r.machine_items].some((i) => i.format === format)) continue;
      const list = by.get(r.state);
      if (list) list.push(r);
      else by.set(r.state, [r]);
    }
    return by;
  }, [c, vendor, format]);
  const shownStates = STATE_ORDER.filter((s) => byState.has(s));
  const anyOpen = shownStates.some((s) => folders.isOpen(s));
  const needLook = c.rows.filter((r) => OPEN_STATES.includes(r.state)).length;
  const hasWork = c.rows.some((r) => ["missing", "incomplete", "outdated"].includes(r.state));
  // Anything a new Primary Rig version from this machine would change.
  const changed = c.rows.some((r) => r.state !== "in_parity" && r.state !== "not_applicable");
  const here = machine.is_this_machine ? "here" : `on ${machine.name}`;

  return (
    <div className="flex flex-col pb-6">
      <header className="flex items-center gap-4 border-b border-line px-4 py-2.5">
        <span
          className={`text-3xl font-semibold leading-none tracking-tight tabular-nums ${scoreColor(c.score)}`}
          title={`Parity score, out of 100: how closely ${machine.name} matches ${machine.profile ? `its ${machine.profile.name} profile of the Primary Rig` : "the Primary Rig"}. 100 means nothing is missing, outdated or changed. Things only this machine has don't lower it.`}
        >
          {c.score}
        </span>
        <div className="min-w-0 flex-1">
          <h1 className="truncate text-sm font-semibold">{machine.name}</h1>
          <p
            className="truncate text-xs text-dim"
            title={
              machine.golden_source
                ? `The Primary Rig is a saved copy of this machine's setup (now v${data.golden_version}), and every other machine is measured against it. Changes here are saved to it on their own after each scan, unless Settings › Primary Rig says to wait for Update Primary Rig. This screen shows what has changed ${here} since it was last saved.`
                : `${machine.name} measured against ${rig} (Primary Rig v${data.golden_version}), the saved setup every machine aims for${machine.profile ? `, leaving out what the ${machine.profile.name} profile excludes` : ""}.`
            }
          >
            {machine.golden_source
              ? `Primary machine · what changed ${here} since the Primary Rig was saved`
              : `vs ${rig}`}{" "}
            · {machine.profile ? `${machine.profile.name} profile` : "whole rig"} · scanned {timeAgo(machine.scanned_at)}
            {refreshing && " · updating…"}
          </p>
        </div>
        {/* On the Primary machine a difference is usually a change to keep, so that leads. */}
        {machine.golden_source && changed && (
          <>
            {hasWork && machine.is_this_machine && (
              <Button variant="link" onClick={onPlan} className="shrink-0">
                Get Up To Speed
              </Button>
            )}
            <UpdatePrimary name={machine.name} next={data.golden_version + 1} busy={suggest.busy} onUpdate={suggest.update} />
          </>
        )}
        {hasWork &&
          !machine.golden_source &&
          (machine.is_this_machine ? (
            <Button onClick={onPlan}>Get Up To Speed</Button>
          ) : (
            // Installing happens on that machine, so nothing here asks for a click.
            <div className="flex min-w-0 max-w-80 shrink flex-col items-end gap-0.5 text-right text-[11px] text-dim">
              <span className="max-w-full truncate" title={`Open Patch Pilot on ${machine.name} to get it up to speed.`}>
                Get Up To Speed runs on that machine
              </span>
              <Button variant="link" onClick={onPlan} className="h-5 px-1.5 text-[11px]">
                See its checklist
              </Button>
            </div>
          ))}
      </header>

      {/* The score and what it lost to, then one line each for what can be done about it, as on This machine. */}
      <Panel divided className="mx-3 mt-3">
        {c.reasons.length > 0 ? (
          <div className="flex flex-col gap-1 p-1">
            <div className="mx-2 mt-2 flex h-1.5 overflow-hidden rounded-full bg-track" aria-hidden="true">
              <span className="bg-ok" style={{ width: `${c.score}%` }} />
              {c.reasons.map((r, i) => (
                <span
                  key={r.text}
                  className="bg-bad"
                  style={{ width: `${r.points}%`, opacity: Math.max(1 - i * 0.15, 0.35) }}
                />
              ))}
            </div>
            <ScoreWhy score={c.score} reasons={c.reasons} since={machine.golden_source ? here : undefined} />
          </div>
        ) : (
          <div className="p-1">
            <Notice
              tone="ok"
              icon="check"
              text={
                <span className="text-ok">
                  {machine.golden_source
                    ? `Everything in ${rig} is still ${here}, unchanged.`
                    : "At parity with the Primary Rig."}
                </span>
              }
            />
          </div>
        )}

        <div className="flex flex-col p-1 empty:hidden">
          {bring.scripts.files.length > 0 && (
            <Notice
              icon="code"
              text={
                <>
                  {bring.scripts.files.length.toLocaleString()} Reaper script file
                  {bring.scripts.files.length === 1 ? "" : "s"}{" "}
                  {bring.from
                    ? `on ${machine.name} ${bring.scripts.files.length === 1 ? "differs" : "differ"} from this machine's`
                    : `from the Primary Rig ${bring.scripts.files.length === 1 ? "isn't" : "aren't"} here yet`}
                  {bring.scripts.tooLarge > 0 && (
                    <span className="text-dim"> ({bring.scripts.tooLarge} too large to send)</span>
                  )}
                </>
              }
              actions={
                <Button
                  variant="link"
                  disabled={bring.busy}
                  onClick={() => bring.bring(bring.scripts.files, bring.scripts.tooLarge)}
                  className="h-6 shrink-0 px-2"
                  title={`Every script and ReaPack package, each with the files it needs. ${bring.hint}`}
                >
                  {bring.from ? "Copy all Reaper scripts here" : "Bring over all Reaper scripts"}
                </Button>
              }
            />
          )}

          {bring.templates.files.length > 0 && (
            <Notice
              icon="doc"
              text={
                <>
                  {bring.templates.files.length.toLocaleString()} template
                  {bring.templates.files.length === 1 ? "" : "s"}{" "}
                  {bring.from
                    ? `on ${machine.name} ${bring.templates.files.length === 1 ? "differs" : "differ"} from this machine's`
                    : `from the Primary Rig ${bring.templates.files.length === 1 ? "isn't" : "aren't"} here yet`}
                  {bring.templates.tooLarge > 0 && (
                    <span className="text-dim"> ({bring.templates.tooLarge} too large to send)</span>
                  )}
                </>
              }
              actions={
                <Button
                  variant="link"
                  disabled={bring.busy}
                  onClick={() => bring.bring(bring.templates.files, bring.templates.tooLarge)}
                  className="h-6 shrink-0 px-2"
                  title={`Every Reaper track and project template and Ableton template. ${bring.hint}`}
                >
                  {bring.from ? "Copy all templates here" : "Bring over all templates"}
                </Button>
              }
            />
          )}

          {bring.message && (
            <p className={`px-2 py-1 text-xs ${bring.message.ok ? "text-ok" : "text-warn"}`}>
              {bring.message.text}
              {bring.message.warn && <span className="text-warn"> {bring.message.warn}</span>}
            </p>
          )}

          <TemplatesNotice
            data={data}
            selected={selected}
            onSelect={onSelect}
            onPlan={onPlan}
            ignore={ignore}
            onError={onError}
          />
          {/* On the Primary machine "new here" is mostly what sync placed or what Patch Pilot started tracking
              since the version was saved: not news. It stays in the "New here" group below, and the header's
              Update Primary Rig saves it. */}
          {!machine.golden_source && (
            <SuggestionsNotice data={data} selected={selected} onSelect={onSelect} suggest={suggest} />
          )}
          <IgnoredNotice
            ignores={data.ignores}
            machine={machine.is_this_machine ? null : machine.id}
            name={machine.name}
            onError={onError}
          />
        </div>
      </Panel>

      {/* Every row, in one folded group per state. The counts live on the groups, so nothing above repeats them. */}
      <Panel divided className="mx-3 mt-3">
        <div className="flex flex-col gap-1.5 py-1.5 pl-4 pr-2">
          <div className="flex items-center gap-1">
            <Label className="min-w-0 flex-1 truncate">
              <span
                title={`Everything Patch Pilot compared ${machine.golden_source ? `${here} with the saved Primary Rig` : `between ${machine.name} and the Primary Rig`}: plug-ins, apps, templates, scripts and presets, grouped by how they differ. Click a group to open it. Hover a group's name to see what it means.`}
              >
                Item by item
              </span>
              {!showItems &&
                ` · ${needLook > 0 ? `${needLook.toLocaleString()} ${needLook === 1 ? "needs" : "need"} a look` : "nothing needs a look"}`}
            </Label>
            {showItems && (
              <Button
                variant={filtered ? "link" : "quiet"}
                className="h-6 shrink-0 gap-1.5 px-2"
                aria-expanded={filtering}
                onClick={() => setFiltering(!filtering)}
                title="Show only one vendor's items, or only one plug-in format."
              >
                <Glyph name="sliders" size={12} />
                {filtered ? `Filter: ${[vendor, format && FORMAT_LABEL[format]].filter(Boolean).join(", ")}` : "Filter"}
              </Button>
            )}
            {showItems && shownStates.length > 1 && (
              <Button
                variant="quiet"
                className="h-6 shrink-0 px-2"
                onClick={() => folders.setAll(shownStates, !anyOpen)}
              >
                {anyOpen ? "Collapse all" : "Expand all"}
              </Button>
            )}
            <Button
              variant="quiet"
              className="h-6 shrink-0 gap-2 px-2"
              aria-expanded={showItems}
              onClick={() => panel.toggle("items")}
              title={
                showItems
                  ? "Put this list away. The score above still counts everything, and Patch Pilot remembers your choice."
                  : "Show every compared item, grouped by how it differs."
              }
            >
              {showItems ? "Hide" : "Show"}
              <Chevron open={showItems} />
            </Button>
          </div>
          {showItems && filtering && (
            <div className="flex items-center gap-1.5 pb-1">
              <select
                value={vendor}
                onChange={(e) => setVendor(e.target.value)}
                aria-label="Vendor"
                className={`h-6 max-w-40 ${inputClass}`}
              >
                <option value="">All vendors</option>
                {vendors.map((v) => (
                  <option key={v}>{v}</option>
                ))}
              </select>
              <select
                value={format}
                onChange={(e) => setFormat(e.target.value as PluginFormat | "")}
                aria-label="Format"
                className={`h-6 ${inputClass}`}
              >
                <option value="">All formats</option>
                {formats.map((f) => (
                  <option key={f} value={f}>
                    {FORMAT_LABEL[f]}
                  </option>
                ))}
              </select>
              {filtered && (
                <Button
                  variant="quiet"
                  className="h-6 px-2"
                  onClick={() => {
                    setVendor("");
                    setFormat("");
                  }}
                >
                  Clear
                </Button>
              )}
            </div>
          )}
        </div>

        {/* What needs work first, apart from what's only different. */}
        {showItems &&
          (
          [
            [
              "Needs a look",
              "Differences that lower the score, or that you may want to do something about.",
              shownStates.filter((s) => OPEN_STATES.includes(s)),
            ],
            [
              "Fine as they are",
              "Nothing to do here: these either match the Primary Rig or differ in a way that doesn't lower the score.",
              shownStates.filter((s) => !OPEN_STATES.includes(s)),
            ],
          ] as const
        ).map(
          ([heading, hint, group]) =>
            group.length > 0 && (
              <div key={heading}>
                <Label className="px-4 pb-0.5 pt-2">
                  <span title={hint}>{heading}</span>
                </Label>
                <div className="divide-y divide-line">
                  {group.map((s) => {
                const all = byState.get(s) ?? [];
                // A folded section builds nothing: "New here" can hold ten thousand rows.
                const shown = filtered || folders.isOpen(s);
                const subs = shown ? subGroups(all) : null;
                const [glyph, tone] = STATE_TILE[s];
                return (
                  <Folder
                    key={s}
                    title={stateLabel(s, machine)}
                    hint={stateHint(s, machine, data.golden_version)}
                    count={all.length}
                    icon={<Tile name={glyph} tone={tone} />}
                    className="pl-3 pr-4"
                    open={filtered || folders.isOpen(s)}
                    onToggle={() => folders.toggle(s)}
                  >
                    <div className="pb-1">
                      {!shown ? null : subs ? (
                        subs.map(([name, rs]) => {
                          const id = `${s}/${name}`;
                          return (
                            <Folder
                              key={id}
                              title={name}
                              count={rs.length}
                              className="pr-3"
                              indent={60}
                              open={folders.isOpen(id)}
                              onToggle={() => folders.toggle(id)}
                              actions={
                                <>
                                  <IgnoreFolder label={name === REAPER_FILES ? "Reaper files" : name} rows={rs} ignore={ignore} />
                                  {name === REAPER_FILES && <BringButton rows={rs} bring={bring} />}
                                </>
                              }
                            >
                              {!folders.isOpen(id) ? null : name === REAPER_FILES ? (
                                <FolderTree
                                  node={buildTree(rs, reaperDirs, id)}
                                  folders={folders}
                                  indent={76}
                                  actions={(node) => (
                                    <>
                                      <IgnoreFolder label={node.name} rows={treeItems(node)} ignore={ignore} />
                                      <BringButton rows={treeItems(node)} bring={bring} />
                                    </>
                                  )}
                                  renderItems={(items, indent) => (
                                    <ul>
                                      {items.map((r) => (
                                        <DiffRow
                                          key={r.product_id}
                                          r={r}
                                          label={reaperFileLabel(r.name)}
                                          pad={indent}
                                          selected={selected}
                                          onSelect={onSelect}
                                          showVendor={false}
                                          ignore={ignore}
                                        />
                                      ))}
                                    </ul>
                                  )}
                                />
                              ) : (
                                <ul>
                                  {rs.map((r) => (
                                    <DiffRow
                                      key={r.product_id}
                                      r={r}
                                      pad={76}
                                      selected={selected}
                                      onSelect={onSelect}
                                      showVendor={false}
                                      ignore={ignore}
                                    />
                                  ))}
                                </ul>
                              )}
                            </Folder>
                          );
                        })
                      ) : (
                        <ul>
                          {all.map((r) => (
                            <DiffRow
                              key={r.product_id}
                              r={r}
                              pad={64}
                              selected={selected}
                              onSelect={onSelect}
                              showVendor
                              ignore={ignore}
                            />
                          ))}
                        </ul>
                      )}
                    </div>
                  </Folder>
                );
              })}
                </div>
              </div>
            ),
        )}
        {showItems && !shownStates.length && filtered && (
          <p className="px-4 py-2.5 text-xs text-dim">Nothing to show with these filters.</p>
        )}
      </Panel>
      {c.unresolved > 0 && (
        <p className="px-4 pt-2 text-[11px] text-dim">
          {c.unresolved} file{c.unresolved === 1 ? "" : "s"} on this machine couldn't be identified, so{" "}
          {c.unresolved === 1 ? "it isn't" : "they aren't"} compared.
        </p>
      )}
    </div>
  );
}

/** One plug-in that templates on this machine use but it doesn't have. */
interface NeededPlugin {
  id: string;
  name: string;
  vendor: string;
  /** Its comparison row, when the Primary Rig has it. */
  row: ComparisonRow | null;
  /** The templates that use it, A to Z. */
  templates: TemplateReadiness[];
}

/** The not-ready templates of one app, with the plug-ins they lack. */
interface AppTemplates {
  app: string;
  templates: number;
  plugins: NeededPlugin[];
}

/** The app a template product belongs to, from its ID prefix: `reaper-template/...` -> Reaper. */
function templateApp(productId: string): string {
  const app = productId.split("/")[0].split("-")[0];
  return app ? app.charAt(0).toUpperCase() + app.slice(1) : "Other";
}

/**
 * Templates that would open with empty plug-in slots: one line, expandable to
 * the plug-ins they lack, grouped by the app the templates belong to. Each
 * plug-in opens to the templates that use it.
 */
function TemplatesNotice({
  data,
  selected,
  onSelect,
  onPlan,
  ignore,
  onError,
}: {
  data: MachineComparison;
  selected: ComparisonRow | null;
  onSelect: (r: ComparisonRow) => void;
  onPlan: () => void;
  ignore: IgnoreRows;
  onError: (e: string) => void;
}) {
  const c = data.comparison;
  const [open, setOpen] = useState(false);
  const folders = useFolders("templates");
  const apps = useMemo(() => {
    const rows = new Map(c.rows.map((r) => [r.product_id, r]));
    const byApp = new Map<string, { templates: number; plugins: Map<string, NeededPlugin> }>();
    for (const t of c.templates) {
      if (!t.missing.length) continue;
      const app = templateApp(t.product_id);
      let group = byApp.get(app);
      if (!group) byApp.set(app, (group = { templates: 0, plugins: new Map() }));
      group.templates += 1;
      for (const id of t.missing) {
        let p = group.plugins.get(id);
        if (!p) {
          const row = rows.get(id) ?? null;
          p = { id, ...(row ? { name: row.name, vendor: row.vendor } : nameFromId(id)), row, templates: [] };
          group.plugins.set(id, p);
        }
        p.templates.push(t);
      }
    }
    return [...byApp]
      .map(([app, g]): AppTemplates => ({
        app,
        templates: g.templates,
        plugins: [...g.plugins.values()]
          .map((p) => ({ ...p, templates: p.templates.sort((a, b) => a.name.localeCompare(b.name)) }))
          // In the Primary Rig first: those count in the score.
          .sort(
            (a, b) =>
              Number(!a.row) - Number(!b.row) ||
              b.templates.length - a.templates.length ||
              a.name.localeCompare(b.name),
          ),
      }))
      .sort((a, b) => a.app.localeCompare(b.app));
  }, [c]);
  if (!apps.length) return null;

  const t = apps.reduce((n, a) => n + a.templates, 0);
  const p = new Set(apps.flatMap((a) => a.plugins.map((n) => n.id))).size;
  const anyInGolden = apps.some((a) => a.plugins.some((n) => n.row));
  const anyOutside = apps.some((a) => a.plugins.some((n) => !n.row));
  const who = data.machine.is_this_machine ? "this machine doesn't have" : `${data.machine.name} doesn't have`;
  const on = data.machine.is_this_machine ? "on this machine" : `on ${data.machine.name}`;
  // Ignoring is by plug-in (decision #131): the templates stay checked, and
  // a plug-in they start using later still shows up here.
  const ignorePlugins = (label: string, plugins: NeededPlugin[]) =>
    ignore.rules(label, productRules(plugins.map((n) => n.id)));
  const everyPlugin = [...new Map(apps.flatMap((a) => a.plugins).map((n) => [n.id, n])).values()];
  const allLabel = `${plural(p, "plug-in")} that templates use`;
  const allTitle = `Stop asking for ${p === 1 ? "this plug-in" : `these ${p} plug-ins`} ${on}. Templates that use ${p === 1 ? "it" : "them"} no longer count as missing anything. Undo under "ignored" below.`;
  return (
    <Notice
      tone="warn"
      icon="doc"
      text={
        <span title={`${plural(t, "template")} use ${plural(p, "plug-in")} ${who}`}>
          {t} {apps.length === 1 ? `${apps[0].app} ` : ""}
          {t === 1 ? `template is missing ${p === 1 ? "a plug-in" : "plug-ins"}` : "templates are missing plug-ins"}
        </span>
      }
      actions={
        <IgnoreButton disabled={ignore.busy} title={allTitle} onIgnore={() => ignorePlugins(allLabel, everyPlugin)} />
      }
      open={open}
      onToggle={() => setOpen(!open)}
    >
      <div className="flex flex-wrap items-center gap-x-2">
        <p className="min-w-[12rem] flex-1 text-dim">
          They'd open with empty plug-in slots.
          {anyOutside && " Only plug-ins in the Primary Rig count in the score."} Ignore a plug-in or a template to
          stop being asked about it.
        </p>
        {anyInGolden && (
          <Button variant="link" onClick={onPlan} className="-ml-2 h-6 shrink-0 px-2">
            {data.machine.is_this_machine ? "Open Up To Speed" : "See its checklist"}
          </Button>
        )}
        <Button
          variant="quiet"
          disabled={ignore.busy}
          title={allTitle}
          onClick={() => ignorePlugins(allLabel, everyPlugin)}
          className="h-6 shrink-0 px-2"
        >
          Ignore all
        </Button>
      </div>
      <div className="-mx-2">
        {apps.map((a) => (
          <Folder
            key={a.app}
            title={a.app}
            count={a.plugins.length}
            className="rounded-[5px] px-2"
            // A lone app needs no extra click.
            open={apps.length === 1 || folders.isOpen(a.app)}
            onToggle={() => folders.toggle(a.app)}
            // The count sits after Ignore, as on the plug-in lines below, so the counts line up.
            actions={
              <>
                {apps.length > 1 && (
                  <IgnoreButton
                    disabled={ignore.busy}
                    title={`Stop asking for the plug-ins ${a.app} templates use ${on}.`}
                    onIgnore={() =>
                      ignorePlugins(`${plural(a.plugins.length, "plug-in")} that ${a.app} templates use`, a.plugins)
                    }
                  />
                )}
                <span className="shrink-0 text-[11px] text-dim">{plural(a.templates, "template")}</span>
              </>
            }
          >
            <ul className="flex flex-col">
              {a.plugins.map((n, i) => (
                <NeededPluginRow
                  heading={!n.row && (i === 0 || a.plugins[i - 1].row) ? "Not in the Primary Rig" : undefined}
                  key={n.id}
                  plugin={n}
                  on={on}
                  busy={ignore.busy}
                  onIgnore={() => ignorePlugins(n.vendor ? `${n.name} (${n.vendor})` : n.name, [n])}
                  onIgnoreTemplate={(tpl) => {
                    const info = templateInfo(tpl.name);
                    ignore.rules(`${info.label} (${info.kind})`, productRules([tpl.product_id]));
                  }}
                  here={data.machine.is_this_machine}
                  open={folders.isOpen(`${a.app}/${n.id}`)}
                  onToggle={() => {
                    folders.toggle(`${a.app}/${n.id}`);
                    if (n.row) onSelect(n.row);
                  }}
                  selected={selected?.product_id === n.id}
                  onError={onError}
                />
              ))}
            </ul>
          </Folder>
        ))}
      </div>
    </Notice>
  );
}

/** A missing plug-in that opens to the templates that use it. */
function NeededPluginRow({
  plugin: n,
  heading,
  here,
  on,
  open,
  onToggle,
  selected,
  busy,
  onIgnore,
  onIgnoreTemplate,
  onError,
}: {
  plugin: NeededPlugin;
  /** A divider label above this row. */
  heading?: string;
  here: boolean;
  /** "on this machine" / "on Travel Laptop", for the Ignore hints. */
  on: string;
  open: boolean;
  onToggle: () => void;
  selected: boolean;
  busy: boolean;
  onIgnore: () => void;
  onIgnoreTemplate: (t: TemplateReadiness) => void;
  onError: (e: string) => void;
}) {
  return (
    <li>
      {heading && <p className="pb-0.5 pl-5 pt-1.5 text-[11px] text-dim">{heading}</p>}
      <div className={`group flex h-6 items-center gap-1.5 rounded-[5px] pr-2 ${selected ? "bg-sel" : "hover:bg-sel/50"}`}>
        <button
          onClick={onToggle}
          aria-expanded={open}
          className="flex h-full min-w-0 flex-1 items-center gap-1.5 pl-5 text-left"
        >
          <Chevron open={open} />
          <span className="max-w-[70%] shrink-0 truncate">{n.name}</span>
          <span className="min-w-0 flex-1 truncate text-dim">{n.vendor}</span>
        </button>
        <IgnoreButton
          disabled={busy}
          title={`Stop asking for ${n.name} ${on}. Templates that use it no longer count as missing it.`}
          onIgnore={onIgnore}
        />
        <span className="shrink-0 whitespace-nowrap text-[11px] tabular-nums text-dim">
          {plural(n.templates.length, "template")}
        </span>
      </div>
      {open && (
        <ul className="pb-1">
          {n.templates.map((t) => (
            <TemplateLine
              key={t.product_id}
              template={t}
              here={here}
              className="pl-9 pr-2"
              actions={
                <IgnoreButton
                  disabled={busy}
                  title={`Stop checking this template ${on}, whatever it's missing.`}
                  onIgnore={() => onIgnoreTemplate(t)}
                />
              }
              onError={onError}
            />
          ))}
        </ul>
      )}
    </li>
  );
}

const plural = (n: number, word: string) => `${n.toLocaleString()} ${word}${n === 1 ? "" : "s"}`;

/** A readable name for a product ID (`acme-audio/acme-verb`) the comparison has no row for. */
function nameFromId(id: string): { name: string; vendor: string } {
  const words = (s: string) => s.split("-").map((w) => w.charAt(0).toUpperCase() + w.slice(1)).join(" ");
  const [vendor, name] = id.includes("/") ? id.split("/", 2) : ["unknown", id];
  return { name: words(name), vendor: vendor === "unknown" ? "" : words(vendor) };
}

function versionPair(r: ComparisonRow): string {
  const g = r.golden_version ?? "";
  const m = r.machine_version ?? "";
  if (r.state === "missing") return g;
  if (r.state === "extra" || g === m) return m;
  // Old to new, whichever side has the new one.
  if (r.state === "newer_than_golden") return `${g || "?"} → ${m || "?"}`;
  return `${m || "?"} → ${g || "?"}`;
}

/** The versions behind {@link versionPair}, each named. */
function versionHint(r: ComparisonRow): string | undefined {
  const g = r.golden_version ?? "";
  const m = r.machine_version ?? "";
  if (!g && !m) return undefined;
  if (r.state === "missing") return `Version in the Primary Rig: ${g}`;
  if (r.state === "extra" || g === m) return `Installed version: ${m}`;
  return `Installed: ${m || "unknown"}\nIn the Primary Rig: ${g || "unknown"}`;
}

/**
 * The Primary Rig is a saved copy of the machine it was made from, so on that
 * machine "Not in Primary" reads as missing from itself. Say what happened there
 * in plain words instead; the version number stays in the hover hint.
 */
function stateLabel(s: ParityState, m: MachineCard): string {
  if (!m.golden_source) return STATE_LABEL[s];
  // Every difference on the Primary machine is a change made there since its version was saved.
  const here = m.is_this_machine ? "here" : `on ${m.name}`;
  switch (s) {
    case "extra":
      return `New ${here}`;
    case "missing":
      return `Removed ${here}`;
    case "modified":
      return `Edited ${here}`;
    case "newer_than_golden":
      return `Updated ${here}`;
    case "outdated":
      return `Older version ${here}`;
    default:
      return STATE_LABEL[s];
  }
}

function stateHint(s: ParityState, m: MachineCard, version: number): string {
  // The hints are written for this machine; another machine goes by its name.
  if (!m.golden_source) {
    return m.is_this_machine
      ? STATE_HINT[s]
      : STATE_HINT[s].replaceAll("This machine", m.name).replaceAll("this machine", m.name);
  }
  const rig = `Primary Rig v${version}`;
  const here = m.is_this_machine ? "on this machine" : `on ${m.name}`;
  switch (s) {
    case "extra":
      return `${cap(here)}, but not in the saved ${rig} yet: installed or added since it was saved, or a kind of file Patch Pilot only began tracking later. Nothing is wrong and the score isn't lowered. Update Primary Rig makes these part of the rig your other machines aim for.`;
    case "missing":
      return `In the saved ${rig}, but no longer found ${here}: uninstalled, moved or renamed since. Put it back, or choose Update Primary Rig if you meant to drop it.`;
    case "modified":
      return `The file ${here} no longer matches the copy saved in ${rig}: it was edited since. Update Primary Rig keeps the edit as the new standard for every machine.`;
    case "newer_than_golden":
      return `A newer version is installed ${here} than when ${rig} was saved. Nothing to fix. Update Primary Rig makes the newer version the one other machines aim for.`;
    case "outdated":
      return `An older version is installed ${here} than when ${rig} was saved. Update it, or choose Update Primary Rig if you rolled it back on purpose.`;
    default:
      return STATE_HINT[s];
  }
}

function cap(s: string): string {
  return s.charAt(0).toUpperCase() + s.slice(1);
}

/** "Propose to Primary Rig" (M9): add or ignore what a machine has that the Primary Rig doesn't. */
interface SuggestActions {
  busy: boolean;
  add: (productIds: string[]) => void;
  /** The machine's whole latest scan becomes the next Primary Rig version. */
  update: () => void;
  ignore: (rows: ComparisonRow[]) => void;
  /** Suggest ignored ones again. */
  unignore: (rows: ComparisonRow[]) => void;
}

/** "1 script" / "8,071 scripts and effects" for a group of ReaPack rows. */
function reapackLabel(rows: ComparisonRow[]): string {
  const n = rows.filter((r) => r.product_id.startsWith("reapack/")).length;
  return `ReaPack: ${n.toLocaleString()} package${n === 1 ? "" : "s"}`;
}

/**
 * Products on this machine that the Primary Rig lacks or has an older version
 * of, each with Add and Ignore. Collapsed by default, like the templates line.
 */
function SuggestionsNotice({
  data,
  selected,
  onSelect,
  suggest,
}: {
  data: MachineComparison;
  selected: ComparisonRow | null;
  onSelect: (r: ComparisonRow) => void;
  suggest: SuggestActions;
}) {
  const [open, setOpen] = useState(false);
  const folders = useFolders("suggestions");
  // Worked out once per comparison, not per redraw: a rig can have ten
  // thousand of these (every Reaper script since the Primary Rig was saved),
  // and looking each row up in a list froze the window for a second a time.
  const { rows, ignored, groups } = useMemo(() => {
    const suggested = new Set(data.suggested);
    const hidden = new Set(data.suggested_ignored);
    const rows: ComparisonRow[] = [];
    const ignored: ComparisonRow[] = [];
    // By kind, then by unit: a script package or all of ReaPack is one row.
    const groups = new Map<SuggestionGroup, Map<string, ComparisonRow[]>>();
    for (const r of data.comparison.rows) {
      if (hidden.has(r.product_id)) ignored.push(r);
      if (!suggested.has(r.product_id)) continue;
      rows.push(r);
      const u = data.suggestion_units[r.product_id] ?? { group: "other", key: r.product_id, label: r.name };
      const units = groups.get(u.group) ?? new Map<string, ComparisonRow[]>();
      const unit = units.get(u.key);
      if (unit) unit.push(r);
      else units.set(u.key, [r]);
      groups.set(u.group, units);
    }
    return { rows, ignored, groups };
  }, [data]);
  if (!rows.length)
    return ignored.length ? (
      <div className="px-2 py-1">
        <IgnoredSuggestions rows={ignored} suggest={suggest} />
      </div>
    ) : null;
  const order = data.machine.suggestion_groups.map(([g]) => g);
  const n = data.machine.suggestions;
  const firstRows = [...(groups.get(order[0])?.values() ?? [])][0] ?? [];
  const firstLabel = firstRows[0] ? (data.suggestion_units[firstRows[0].product_id]?.label ?? firstRows[0].name) : "";
  const what = n === 1 ? firstLabel : groupSummary(data.machine.suggestion_groups);
  const where = data.machine.is_this_machine ? "this machine" : data.machine.name;
  const unitRow = (key: string, rs: ComparisonRow[]) => {
    const reapack = isReapack(rs[0].product_id);
    if (rs.length === 1 && !reapack) return null;
    return (
      <li key={key} className="flex h-7 items-center gap-2 rounded-[5px] px-2 hover:bg-sel/50">
        <span className="min-w-0 flex-1 truncate">
          {reapack ? reapackLabel(rs) : data.suggestion_units[rs[0].product_id]?.label}
          <span className="ml-2 text-dim">
            {reapack ? "scripts, effects and themes; ReaPack installs them" : `${rs.length.toLocaleString()} files`}
          </span>
        </span>
        <Button variant="quiet" disabled={suggest.busy} onClick={() => suggest.ignore(rs)} className="h-6 px-2">
          Ignore
        </Button>
        <Button disabled={suggest.busy} onClick={() => suggest.add(rs.map((r) => r.product_id))} className="h-6 px-2.5">
          Add
        </Button>
      </li>
    );
  };
  const suggestionRow = (r: ComparisonRow, label?: string) => (
    <li
      key={r.product_id}
      className={`flex h-7 items-center gap-2 rounded-[5px] px-2 ${
        selected?.product_id === r.product_id ? "bg-sel" : "hover:bg-sel/50"
      }`}
    >
      <button onClick={() => onSelect(r)} className="flex min-w-0 flex-1 items-center gap-2 text-left">
        <span className="min-w-0 flex-1 truncate" title={label ? r.name : undefined}>
          {label ?? r.name}
          {!label && r.vendor && <span className="ml-2 text-dim">{r.vendor}</span>}
        </span>
        {isConflictCopy(r.name) && <Badge tone="amber">conflict copy</Badge>}
        <span className="shrink-0 font-mono text-[11px] text-dim">
          {r.state !== "extra"
            ? `${r.golden_version ?? "?"} → ${r.machine_version ?? "?"}`
            : "not in Primary Rig"}
        </span>
      </button>
      <Button variant="quiet" disabled={suggest.busy} onClick={() => suggest.ignore([r])} className="h-6 px-2">
        Ignore
      </Button>
      <Button disabled={suggest.busy} onClick={() => suggest.add([r.product_id])} className="h-6 px-2.5">
        Add
      </Button>
    </li>
  );
  return (
    <Notice
      icon="star"
      text={`Could go into the Primary Rig from ${where}: ${what}`}
      open={open}
      onToggle={() => setOpen(!open)}
      toggle={["Review", "Hide"]}
    >
      <div className="flex items-center justify-end gap-2">
        {n > 1 && (
          <Button
            variant="link"
            disabled={suggest.busy}
            title="Puts these in a new Primary Rig version for every machine."
            onClick={() => suggest.add(rows.map((r) => r.product_id))}
            className="h-6 shrink-0 px-2"
          >
            Add all
          </Button>
        )}
      </div>
      <ul className="-mx-2">
        {/* Built only while it shows: thousands of rows, and this redraws with everything else. */}
        {(open ? order : []).map((g) => {
          const units = [...(groups.get(g) ?? new Map<string, ComparisonRow[]>()).entries()];
          const count = data.machine.suggestion_groups.find(([x]) => x === g)?.[1] ?? units.length;
          const shown = folders.isOpen(g);
          const singles = shown
            ? units.filter(([, rs]) => rs.length === 1 && !isReapack(rs[0].product_id)).map(([, rs]) => rs[0])
            : [];
          const multi = shown ? units.filter(([, rs]) => rs.length > 1 || isReapack(rs[0].product_id)) : [];
          const sub = singles.length > FLAT_MAX ? subGroups(singles) : null;
          return (
            <li key={g}>
              <Folder
                title={SUGGESTION_GROUP[g][2]}
                count={count}
                className="rounded-[5px] px-2"
                open={folders.isOpen(g)}
                onToggle={() => folders.toggle(g)}
                actions={
                  <IgnoreButton
                    disabled={suggest.busy}
                    title="Stop suggesting these versions for the Primary Rig, on every linked machine."
                    onIgnore={() => suggest.ignore(units.flatMap(([, rs]) => rs))}
                  />
                }
              >
                <ul className="pl-4">
                  {multi.map(([key, rs]) => unitRow(key, rs))}
                  {sub
                    ? sub.map(([vendor, rs]) => (
                        <li key={vendor}>
                          <Folder
                            title={vendor}
                            count={rs.length}
                            className="rounded-[5px] px-2"
                            open={folders.isOpen(`${g}/${vendor}`)}
                            onToggle={() => folders.toggle(`${g}/${vendor}`)}
                          >
                            {!folders.isOpen(`${g}/${vendor}`) ? null : vendor === REAPER_FILES ? (
                              <FolderTree
                                node={buildTree(rs, reaperDirs, `${g}/files`)}
                                folders={folders}
                                indent={22}
                                renderItems={(items, indent) => (
                                  <ul style={{ paddingLeft: indent - 8 }}>
                                    {items.map((r) => suggestionRow(r, r.name.split("/").pop()))}
                                  </ul>
                                )}
                              />
                            ) : (
                              <ul className="pl-4">{rs.map((r) => suggestionRow(r))}</ul>
                            )}
                          </Folder>
                        </li>
                      ))
                    : singles.map((r) => suggestionRow(r))}
                </ul>
              </Folder>
            </li>
          );
        })}
      </ul>
      <IgnoredSuggestions rows={ignored} suggest={suggest} />
    </Notice>
  );
}

/** Ignored suggestions shown on this machine, to suggest again. */
const IGNORED_SHOWN = 20;

function IgnoredSuggestions({ rows, suggest }: { rows: ComparisonRow[]; suggest: SuggestActions }) {
  const [open, setOpen] = useState(false);
  if (!rows.length) return null;
  return (
    <div className="text-[11px]">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className="text-dim underline-offset-2 hover:text-fg hover:underline"
      >
        {rows.length.toLocaleString()} ignored suggestion{rows.length === 1 ? "" : "s"}
        {open ? "" : "…"}
      </button>
      {open && (
        <ul className="mt-1 flex flex-col">
          {rows.slice(0, IGNORED_SHOWN).map((r) => (
            <li key={r.product_id} className="flex h-7 items-center gap-2 rounded-[5px] px-1 hover:bg-sel/50">
              <span className="min-w-0 flex-1 truncate text-xs" title={r.name}>
                {r.name}
                {r.machine_version && <span className="ml-2 font-mono text-dim">{r.machine_version}</span>}
              </span>
              <Button variant="quiet" className="h-6 px-2" disabled={suggest.busy} onClick={() => suggest.unignore([r])}>
                Suggest again
              </Button>
            </li>
          ))}
          <li className="flex h-7 items-center gap-2 px-1">
            <span className="min-w-0 flex-1 text-dim">
              {rows.length > IGNORED_SHOWN ? `and ${(rows.length - IGNORED_SHOWN).toLocaleString()} more` : ""}
            </span>
            {rows.length > 1 && (
              <Button variant="quiet" className="h-6 px-2" disabled={suggest.busy} onClick={() => suggest.unignore(rows)}>
                Suggest all again
              </Button>
            )}
          </li>
        </ul>
      )}
    </div>
  );
}

function Detail({
  row,
  machine,
  version,
  suggested,
  suggest,
  bring,
}: {
  row: ComparisonRow;
  machine: MachineCard;
  version: number;
  suggested: boolean;
  suggest: SuggestActions;
  bring: BringHere;
}) {
  const file = bring.file(row.product_id);
  const along = file ? bring.needs.withNeeds([fileKey(file)]).size - 1 : 0;
  return (
    <div className="flex flex-col gap-4 p-4">
      <div className="flex items-start gap-2.5">
        <Tile name={kindGlyph(row)} className="mt-px" />
        <div className="min-w-0">
          <div className="break-words text-sm font-semibold">{row.name}</div>
          <div className="text-xs text-dim">{row.vendor || "Unknown vendor"}</div>
        </div>
      </div>
      <div className="flex flex-col items-start gap-1.5">
        <StateChip state={row.state} label={stateLabel(row.state, machine)} />
        <p className="text-xs leading-relaxed text-dim">{stateHint(row.state, machine, version)}</p>
      </div>
      <div className="flex flex-col gap-2">
        <Side title="Primary Rig" glyph="star" items={row.golden_items} />
        <Side title={machine.name} glyph="desktop" items={row.machine_items} />
      </div>
      {row.product_id.startsWith("presets/") && (
        <p className="text-xs leading-relaxed text-dim">
          A preset folder with files in it (empty ones are skipped). Patch Pilot compares a fingerprint of its files to
          spot changes; it never copies or changes them.
        </p>
      )}
      {row.works_with.length > 0 && (
        <div className="text-xs leading-relaxed">
          <p className="text-dim">
            Works together with {row.works_with.length} other file{row.works_with.length === 1 ? "" : "s"} (its
            ReaPack package, files it loads, or a theme's images).{" "}
            {row.works_with_missing.length > 0 ? (
              <span className="text-warn">
                {row.works_with_missing.length} {row.works_with_missing.length === 1 ? "isn't" : "aren't"} on{" "}
                {machine.name}, so it may not work there.
              </span>
            ) : (
              `All of them are on ${machine.name}.`
            )}
          </p>
          <ul className="mt-1 flex flex-col">
            {row.works_with.slice(0, 8).map((f) => (
              <li
                key={f}
                className={`truncate font-mono text-[11px] ${row.works_with_missing.includes(f) ? "text-warn" : "text-dim"}`}
                title={f}
              >
                {f.slice(f.lastIndexOf("/") + 1)}
              </li>
            ))}
            {row.works_with.length > 8 && (
              <li className="text-[11px] text-dim">and {row.works_with.length - 8} more</li>
            )}
          </ul>
        </div>
      )}
      {file && (
        <div className="flex flex-col gap-1.5">
          <Button disabled={bring.busy} onClick={() => bring.bring([file])} className="self-start">
            {bring.from ? "Copy to this machine" : "Bring over to this machine"}
          </Button>
          <p className="text-[11px] leading-relaxed text-dim">
            {along > 0
              ? `Comes with the ${along} file${along === 1 ? "" : "s"} it needs. `
              : ""}
            {bring.hint}
          </p>
        </div>
      )}
      {row.state === "modified" && row.machine_items.length > 0 && (
        <div className="flex flex-col gap-1.5">
          <Button variant="quiet" disabled={suggest.busy} onClick={() => suggest.add([row.product_id])} className="self-start">
            Use {machine.name}'s copy in Primary Rig
          </Button>
          <p className="text-[11px] leading-relaxed text-dim">
            Makes a new Primary Rig version with this copy, so other machines get it.
          </p>
        </div>
      )}
      {row.needed_by_templates && (
        <p className="text-xs text-dim">A template uses this plug-in, so it counts three times in the score.</p>
      )}
      {row.confidence === "low" && (
        <p className="text-xs text-dim">Identified from the file name only, so the match may be wrong.</p>
      )}
      {suggested && (
        <div className="flex flex-col gap-1.5">
          <div className="flex flex-wrap gap-1.5">
            <Button disabled={suggest.busy} onClick={() => suggest.add([row.product_id])}>
              Add {machine.name}'s copy to Primary Rig
            </Button>
            <Button variant="quiet" disabled={suggest.busy} onClick={() => suggest.ignore([row])}>
              Ignore
            </Button>
          </div>
          <p className="text-[11px] leading-relaxed text-dim">
            Makes a new Primary Rig version with it. Machines without it are then asked to install it.
          </p>
        </div>
      )}
    </div>
  );
}

/** A parity state as a small tinted label with its icon, e.g. "Outdated". */
function StateChip({ state, label }: { state: ParityState; label: string }) {
  const [glyph, tone] = STATE_TILE[state];
  return (
    <span className={`inline-flex h-6 items-center gap-1.5 rounded-md pl-1.5 pr-2 text-xs font-medium ${TONE_TINT[tone]}`}>
      <Glyph name={glyph} size={12} />
      {label}
    </span>
  );
}

function Side({ title, glyph, items }: { title: string; glyph: GlyphName; items: ComparisonRow["golden_items"] }) {
  return (
    <div className="rounded-lg border border-line bg-canvas px-2.5 py-2">
      <div className="mb-1 flex items-center gap-1.5 text-[11px] text-dim">
        <Glyph name={glyph} size={12} />
        <span className="min-w-0 truncate">{title}</span>
      </div>
      {items.length === 0 ? (
        <p className="text-xs text-bad">Not installed</p>
      ) : (
        <ul className="flex flex-col gap-1">
          {items.map((i, n) =>
            i.location ? (
              <li key={n} className="flex flex-col text-xs">
                <span className="flex items-center justify-between">
                  <span>
                    Preset folder <span className="text-dim">{i.platform === "macos" ? "macOS" : "Windows"}</span>
                  </span>
                  {i.size !== null && <span className="text-[11px] text-dim">{formatSize(i.size)}</span>}
                </span>
                <span className="break-all font-mono text-[11px] text-dim">{i.location}</span>
              </li>
            ) : (
              <li key={n} className="flex items-center justify-between text-xs">
                <span>
                  {i.format ? FORMAT_LABEL[i.format] : "—"}{" "}
                  <span className="text-dim">{i.platform === "macos" ? "macOS" : "Windows"}</span>
                </span>
                <span className="font-mono text-[11px] text-dim">{i.version ?? "?"}</span>
              </li>
            ),
          )}
        </ul>
      )}
    </div>
  );
}

/** Bringing files onto this machine from Compare's folders and detail pane. */
interface BringHere {
  /** The file a row's product can bring, if it can come. */
  file: (productId: string) => FileToBring | undefined;
  needs: Needs;
  /** The machine files come from; undefined for the Primary Rig. */
  from: string | undefined;
  busy: boolean;
  /** "Bring over 12" or "Copy 12 here". */
  label: (n: number) => string;
  hint: string;
  bring: (files: FileToBring[], tooLarge?: number) => void;
  message: BringSummary | null;
  /** Every Reaper script (and package file) that can come, and how many can't (too large). */
  scripts: { files: FileToBring[]; tooLarge: number };
  /** The same for every template. */
  templates: { files: FileToBring[]; tooLarge: number };
}

/**
 * Looking at this machine, files come from the Primary Rig; looking at
 * another linked machine, they're copied from it. Either way each file comes
 * with every file it needs (decision #62).
 */
function useBringHere(machine: MachineCard | null, refresh: unknown, onError: (e: string) => void): BringHere {
  const from = machine && !machine.is_this_machine ? machine.id : undefined;
  const [view, setView] = useState<BringView | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<BringHere["message"]>(null);
  const id = machine?.id;
  useEffect(() => {
    setMessage(null);
  }, [id]);
  useEffect(() => {
    if (!id) return;
    let current = true;
    filesToBring(from).then(
      (v) => current && setView(v),
      () => current && setView(null),
    );
    return () => {
      current = false;
    };
  }, [id, from, refresh]);
  const byProduct = useMemo(
    () =>
      new Map(
        view?.linked ? view.files.filter((f) => f.product_id && !f.incomplete).map((f) => [f.product_id!, f]) : [],
      ),
    [view],
  );
  const needs = useMemo(() => new Needs(view?.files ?? []), [view]);
  const catchAll = useCallback(
    (which: (f: FileToBring) => boolean) => {
      const all = view?.linked ? view.files.filter(which) : [];
      return {
        files: all.filter((f) => !f.incomplete && !isConflictCopy(f.rel)),
        tooLarge: all.filter((f) => f.incomplete).length,
      };
    },
    [view],
  );
  const scripts = useMemo(() => catchAll(isReaperScript), [catchAll]);
  const templates = useMemo(() => catchAll(isTemplate), [catchAll]);
  const source = from ? (machine?.name ?? "that machine") : "the Primary machine";
  return {
    file: (p) => byProduct.get(p),
    needs,
    from,
    busy,
    label: (n) => (from ? `Copy ${n} here` : `Bring over ${n}`),
    hint: from
      ? `Copies ${machine?.name}'s files onto this machine. Anything replaced is saved first; undo in History.`
      : "Brings the Primary Rig's copy onto this machine. Anything replaced is saved first; undo in History.",
    bring: (files, tooLarge = 0) => {
      setBusy(true);
      setMessage(null);
      bringFiles(files.map(fileKey), from)
        .then((r) => setMessage(bringSummary(r, source, tooLarge)))
        .catch((e) => onError(String(e)))
        .finally(() => setBusy(false));
    },
    message,
    scripts,
    templates,
  };
}

/** A folder's "Bring over 12" / "Copy 12 here": the rows in it this machine can get. */
function BringButton({ rows, bring }: { rows: ComparisonRow[]; bring: BringHere }) {
  const files = rows.map((r) => bring.file(r.product_id)).filter((f): f is FileToBring => f !== undefined);
  if (files.length === 0) return null;
  const along = bring.needs.withNeeds(files.map(fileKey)).size - files.length;
  return (
    <Button
      variant="link"
      disabled={bring.busy}
      onClick={() => bring.bring(files)}
      className="h-6 shrink-0 px-2"
      title={`${along > 0 ? `Also brings the ${along} file${along === 1 ? "" : "s"} they need. ` : ""}${bring.hint}`}
    >
      {bring.label(files.length)}
    </Button>
  );
}

function PlanView({
  id,
  name,
  here,
  disks,
  os,
  refresh,
  onError,
  onBack,
}: {
  id: string;
  name: string;
  /** The plan is for this machine, so its apps and installers can be opened. */
  here: boolean;
  /** The machine's drives, to warn before installing onto a full one. */
  disks: Disk[];
  os: Os;
  /** Changes after every rescan, to reload the ticks. */
  refresh: unknown;
  onError: (e: string) => void;
  onBack: () => void;
}) {
  const [progress, setProgress] = useState<SetupProgress | null>(null);
  const quick = useQuickSteps(progress?.steps ?? NO_STEPS);
  const [apps, setApps] = useState<VendorApp[]>([]);
  const [installers, setInstallers] = useState<Map<string, VaultMatch>>(new Map());
  useEffect(() => {
    let current = true;
    planProgress(id).then(
      (p) => current && setProgress(p),
      (e) => current && onError(String(e)),
    );
    return () => {
      current = false;
    };
  }, [id, refresh, onError]);
  const wanted = progress?.steps.flatMap((s) => s.open_products).join("\n") ?? "";
  useEffect(() => {
    if (!here) return;
    vendorApps().then(setApps, () => {});
    const products = wanted ? wanted.split("\n") : [];
    vaultMatches(products).then(
      (m) => setInstallers(new Map(m.map((x) => [x.product_id, x]))),
      () => {},
    );
  }, [here, wanted]);
  const actions: Actions = {
    app: (app) => (here ? apps.find((a) => a.id === app) : undefined),
    installer: (product) => (here ? installers.get(product) : undefined),
    open: (app) => openVendorApp(app).catch((e) => onError(String(e))),
    run: (entry) => vaultRun(entry).catch((e) => onError(String(e))),
    onError,
    // This machine's own checklist does the work inside its steps, as Set up does.
    bringOver: here,
    ignore: (label, products) =>
      quick.hide(products, ignoreItems(id, label, productRules(products))).catch((e) => onError(String(e))),
  };
  const ignores = useIgnores(id, refresh);
  const tick = (key: string, done: boolean) =>
    quick.tick(
      key,
      done,
      planTick(id, key, done).then(setProgress, (e) => {
        onError(String(e));
        throw e;
      }),
    );
  const steps = quick.steps;
  const done = steps.filter((s) => s.status === "done" || s.status === "skipped").length;
  return (
    <div className="flex flex-col pb-6">
      <header className="flex items-center gap-4 px-4 py-2.5">
        <div className="min-w-0 flex-1">
          <h1 className="truncate text-sm font-semibold">
            {here ? `Up To Speed: ${name}` : `${name}'s checklist`}
          </h1>
          <p className="truncate text-xs text-dim">
            {here
              ? "Work down the list. Steps tick themselves off as Patch Pilot sees them done."
              : `To work through it, open Patch Pilot on ${name}. Steps tick themselves off as ${name} finds them done.`}
          </p>
        </div>
        {progress && (
          <span className="text-xs tabular-nums text-dim">
            {done} of {progress.total}
          </span>
        )}
        <Button variant="quiet" onClick={onBack} className="shrink-0 whitespace-nowrap">
          Back to Compare
        </Button>
      </header>
      <ProgressEdge done={done} total={progress?.total ?? 0} />
      <Panel className="mx-3 mt-3 p-1 empty:hidden">
        {here && <LowDiskNotice disks={disks} os={os} />}
        {here && <ReaperExtensionsNotice onError={onError} />}
        {here && <ReaperStartupNotice onError={onError} />}
        {progress && steps.length === 0 && <Notice tone="ok" icon="check" text="Nothing to do." />}
        {progress?.complete && steps.length > 0 && (
          <Notice tone="ok" icon="check" text={<span className="font-medium text-ok">Every step is done.</span>} />
        )}
        {progress && <OtherFormatsNote items={progress.other_formats} />}
        <IgnoredNotice ignores={ignores} machine={here ? null : id} name={name} onError={onError} />
        {here && <FilesGuide where="plan" />}
      </Panel>
      <StepList steps={steps} scope={`plan.${id}`} onTick={tick} actions={actions} className="mx-3 mt-3" />
      {here && progress && <StepExtras steps={steps} onError={onError} className="mx-3 mt-3" />}
    </div>
  );
}

/** "Open Native Access", or "Get Native Access" when it isn't installed here. */
export function AppButton({ app, onOpen }: { app: VendorApp | undefined; onOpen: (id: string) => void }) {
  if (!app || (!app.can_open && !app.download_url)) return null;
  return (
    <Button
      variant="quiet"
      className="shrink-0 self-start"
      title={app.can_open ? undefined : "Opens the vendor's download page"}
      onClick={(e) => {
        e.preventDefault();
        onOpen(app.id);
      }}
    >
      {app.can_open ? "Open" : "Get"} {app.name}
    </Button>
  );
}
