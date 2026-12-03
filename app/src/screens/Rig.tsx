import { Conflicts, describeSync, SyncNotice, useSyncStatus, type SyncStatus } from "../Backup";
import { FilesGuide } from "../FilesGuide";
import { BigFiles } from "../BigFiles";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  FORMAT_HINT,
  FORMAT_LABEL,
  knownVendors,
  openFolder,
  openVendorApp,
  rigName,
  setPluginVendor,
  sourceLabel,
  updates,
  vendorApps,
  type Overview,
  type PluginFormat,
  type ProductRow,
  type Disk,
  type Os,
  type UpdateAlert,
  type VendorApp,
} from "../api";
import { DiskBar, DiskList, DiskSummary, headlineDisk, LowDiskNotice } from "../Disks";
import { ReaperExtensionsNotice } from "../ReaperExtensions";
import { ReaperStartupNotice } from "../ReaperStartup";
import { DeadLinksNotice } from "../DeadLinks";
import { Duplicates } from "../Duplicates";
import { RigNameInput } from "../RigName";
import { useShell } from "../shell";
import {
  Badge,
  Button,
  Chevron,
  ContextMenu,
  Folder,
  FolderControls,
  Glyph,
  inputClass,
  Label,
  Notice,
  Panel,
  Pill,
  scoreColor,
  Tile,
  timeAgo,
  TONE_TINT,
  useFolders,
  type GlyphName,
  type Tone,
} from "../ui";

type Grouping = "vendor" | "format";

interface Props {
  overview: Overview;
  /** The "Set up this machine" line, shown with the other notices. */
  setupOffer?: ReactNode;
  warnings: string[];
  busy: boolean;
  onRescan: () => void;
  onMakeGolden: () => void;
  onReport: () => void;
  onError: (e: string) => void;
  /** When the tray asked to set up syncing; opens the Sync & backup line. */
  syncSetupAt?: number;
  /** This machine's parity with the Primary Rig, once there is one. */
  score?: number | null;
}

/**
 * This machine (decision #128). At first it shows only how things stand
 * (one summary of syncing, and this machine's place next to the Primary
 * Rig) and what needs the user, if anything. Everything else the screen
 * knows (the Sync & backup details, plug-in updates, the plug-in list,
 * drives, presets, vendor apps) is under Advanced, closed until opened and
 * remembered after.
 */

export function Rig({
  overview,
  setupOffer,
  warnings,
  busy,
  onRescan,
  onMakeGolden,
  onReport,
  onError,
  syncSetupAt,
  score = null,
}: Props) {
  const { machine, inventory: inv, golden } = overview;
  const [grouping, setGrouping] = useState<Grouping>("vendor");
  const [query, setQuery] = useState("");
  const [alerts, setAlerts] = useState<UpdateAlert[]>([]);

  // Reloads with the overview, which refreshes after scans, syncs and catalog updates.
  useEffect(() => {
    updates()
      .then((u) => setAlerts(u.alerts))
      .catch(() => setAlerts([]));
  }, [overview]);
  const alertById = useMemo(() => new Map(alerts.map((a) => [a.id, a])), [alerts]);
  const [launchable, setLaunchable] = useState<VendorApp[]>([]);
  useEffect(() => {
    vendorApps().then((a) => setLaunchable(a.filter((x) => x.can_open)), () => {});
  }, [overview]);

  const groups = useMemo(() => {
    if (!inv) return [];
    const q = query.trim().toLowerCase();
    const match = (vendor: string, p: ProductRow) =>
      !q || p.name.toLowerCase().includes(q) || vendor.toLowerCase().includes(q);
    if (grouping === "vendor") {
      return inv.vendors
        .map((v) => ({
          title: v.vendor || "Unknown vendor",
          rows: v.products.filter((p) => match(v.vendor, p)).map((p) => ({ vendor: v.vendor, p })),
        }))
        .filter((g) => g.rows.length > 0);
    }
    return inv.formats
      .map(({ format }) => ({
        title: FORMAT_LABEL[format],
        rows: inv.vendors.flatMap((v) =>
          v.products
            .filter((p) => p.formats.includes(format) && match(v.vendor, p))
            .map((p) => ({ vendor: v.vendor, p })),
        ),
      }))
      .filter((g) => g.rows.length > 0);
  }, [inv, grouping, query]);
  const folders = useFolders(`rig.${grouping}`);
  const extra = useFolders("rig.extra");
  // Short, and what people look for, so open until closed.
  const drives = useFolders("rig.drives", () => true);
  const [warningsOpen, setWarningsOpen] = useState(false);
  // "Set vendor" (decision #141): the row being edited, by group and product.
  const [editing, setEditing] = useState<string | null>(null);
  const [catalogVendors, setCatalogVendors] = useState<string[]>([]);
  useEffect(() => {
    knownVendors().then(setCatalogVendors, () => {});
  }, []);
  const filtering = query.trim() !== "";
  const status = useSyncStatus(onError);
  const advanced = extra.isOpen("advanced");
  // The summary's Set up / Show and the tray's Keep Files in Sync open
  // Advanced with the Sync & backup line open, and bring it into view.
  const [syncOpenAt, setSyncOpenAt] = useState<number | undefined>();
  const syncLine = useRef<HTMLDivElement>(null);
  const showSync = (at: number) => {
    extra.setAll(["advanced"], true);
    setSyncOpenAt(at);
  };
  useEffect(() => {
    if (syncSetupAt) showSync(syncSetupAt);
    // Only when the tray asks again; showSync is new on every render.
  }, [syncSetupAt]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (syncOpenAt) syncLine.current?.scrollIntoView({ block: "nearest" });
  }, [syncOpenAt]);

  if (!machine || !inv) return null;

  const presetBytes = inv.presets.reduce((n, p) => n + (p.size ?? 0), 0);
  const vendorCount = inv.vendors.filter((v) => v.vendor).length;
  const vendorNames = [...new Set([...inv.vendors.map((v) => v.vendor).filter(Boolean), ...catalogVendors])].sort(
    (a, b) => a.localeCompare(b, undefined, { sensitivity: "base" }),
  );
  const saveVendor = (p: ProductRow, vendor: string) => {
    setEditing(null);
    setPluginVendor(p.id, p.name, vendor).catch((e) => onError(String(e)));
  };
  const plural = (n: number, word: string) => `${n.toLocaleString()} ${word}${n === 1 ? "" : "s"}`;

  return (
    <div className="flex flex-col pb-6">
      <header className="flex items-center gap-3 border-b border-line px-4 py-2.5">
        <div className="min-w-0 flex-1">
          <h1 className="truncate text-sm font-semibold">{machine.name}</h1>
          <p className="truncate text-xs text-dim">
            {machine.os === "macos" ? "macOS" : "Windows"} · {plural(inv.products, "plug-in")} · scanned{" "}
            {timeAgo(machine.scanned_at)}
          </p>
        </div>
        <Button
          variant="quiet"
          onClick={onRescan}
          disabled={busy}
          title="Look again at what's installed on this machine. Takes a few seconds and changes nothing. Patch Pilot also rescans by itself when your plug-in folders change."
        >
          Rescan
        </Button>
      </header>

      {/* How things stand, then only what needs the user: each of these lines shows nothing until it does. */}
      <Panel className="mx-3 mt-3 p-1">
        <Summary
          status={status}
          fresh={!golden}
          golden={golden}
          score={score}
          onSync={() => showSync(Date.now())}
        />
        {!golden && <GoldenLine golden={golden} busy={busy} onMakeGolden={onMakeGolden} onError={onError} />}
        {setupOffer}
        {status && <Conflicts sync={status.sync} onSync={status.setSync} onError={onError} />}
        {/* Errors here surface where the files are listed, on Up To Speed. */}
        <BigFiles onError={() => {}} compact only="asks" />
        <LowDiskNotice disks={machine.disks} os={machine.os} />
        <ReaperExtensionsNotice onError={onError} />
        <DeadLinksNotice onError={onError} />
        <ReaperStartupNotice onError={onError} />
      </Panel>

      <div className="mx-3 mt-3 flex h-8 items-center gap-1 rounded-md pr-1 text-xs hover:bg-sel/50">
        <button
          onClick={() => extra.toggle("advanced")}
          aria-expanded={advanced}
          className="flex h-full min-w-0 flex-1 items-center gap-2 pl-3 text-left"
        >
          <Chevron open={advanced} />
          <span
            className="font-medium"
            title="The full detail behind this screen: every plug-in, drive and preset folder, and how sync is set up. Nothing in here needs doing."
          >
            Advanced
          </span>
          <span className="min-w-0 truncate text-dim">
            {advanced ? "Everything Patch Pilot knows about this machine" : advancedHint(inv.products, alerts.length)}
          </span>
        </button>
        {advanced && (
          <Button variant="quiet" className="h-6 px-2" onClick={onReport} title="A summary of this machine to share">
            Share Rig Report
          </Button>
        )}
      </div>

      {advanced && (
        <>
      <Panel className="mx-3 mt-1 p-1">
        {golden && <GoldenLine golden={golden} busy={busy} onMakeGolden={onMakeGolden} onError={onError} />}
        <div ref={syncLine}>
          {status && <SyncNotice status={status} onError={onError} fresh={!golden} openAt={syncOpenAt} />}
        </div>
        <FilesGuide where="rig" />
        <BigFiles onError={() => {}} compact only="rest" />
        {alerts.length > 0 && <Updates alerts={alerts} />}
        {/* Only real read problems land here; a plug-in with no version number is normal. */}
        {warnings.length > 0 && (
          <Notice
            tone="dim"
            icon="info"
            text={`${plural(warnings.length, "file")} couldn't be read fully. Still listed, by name.`}
            open={warningsOpen}
            onToggle={() => setWarningsOpen((o) => !o)}
          >
            <ul className="max-h-32 overflow-auto pb-1 pl-6 text-[11px] text-dim">
              {warnings.map((w) => {
                const { name, reason } = splitWarning(w);
                return (
                  <li key={w} className="truncate" title={w}>
                    {name}
                    {reason && <span className="opacity-70"> · {reason}</span>}
                  </li>
                );
              })}
            </ul>
          </Notice>
        )}
      </Panel>

      {/* The whole plug-in list folds into one folder (closed at first) so the screen stays short. */}
      <Panel className="mx-3 mt-3">
        <Folder
          title="All plug-ins"
          hint="Every plug-in found in this machine's plug-in folders. Patch Pilot reads their names and versions only: it never opens, moves or copies a plug-in."
          count={inv.products}
          icon={<Tile name="knob" />}
          className="pl-3 pr-4"
          open={extra.isOpen("plugins")}
          onToggle={() => extra.toggle("plugins")}
          badges={
            <>
              {alerts.length > 0 && (
                <Badge title="Plug-ins with a newer version out than the one installed here. Patch Pilot only tells you; updating is done with the vendor's own app or installer.">
                  {alerts.length} update{alerts.length === 1 ? "" : "s"}
                </Badge>
              )}
              <span
                className="text-[11px] text-dim"
                title="Files counts each format separately, so one plug-in installed as VST3 and AAX is two files. Read only: Patch Pilot never changes your plug-ins."
              >
                {plural(vendorCount, "vendor")} · {plural(inv.plugins, "file")} · read only
              </span>
            </>
          }
        >
          <div className="flex flex-wrap items-center gap-1 pb-1 pl-16 pr-3 pt-1">
            {(["vendor", "format"] as const).map((g) => (
              <Pill key={g} active={grouping === g} onClick={() => setGrouping(g)}>
                By {g}
              </Pill>
            ))}
            <span className="ml-2 flex flex-wrap gap-2 text-xs text-dim">
              {inv.formats.map((f) => (
                <span key={f.format} title={FORMAT_HINT[f.format]}>
                  {FORMAT_LABEL[f.format]} <span className="tabular-nums">{f.count}</span>
                </span>
              ))}
            </span>
            <span className="flex-1" />
            {!filtering && <FolderControls ids={groups.map((g) => g.title)} folders={folders} className="" />}
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Filter by name or vendor"
              aria-label="Filter plug-ins"
              className={`w-48 ${inputClass}`}
            />
          </div>

          {groups.length === 0 && (
            <p className="py-3 pl-16 pr-4 text-dim">
              {inv.products === 0 ? "No plug-ins found in the standard folders." : "Nothing matches."}
            </p>
          )}
          {groups.map((g) => {
            const updateCount = g.rows.filter(({ p }) => alertById.has(p.id)).length;
            return (
              <Folder
                key={g.title}
                title={g.title}
                count={g.rows.length}
                className="pr-4"
                indent={60}
                open={filtering || folders.isOpen(g.title)}
                onToggle={() => folders.toggle(g.title)}
                badges={
                  updateCount > 0 && (
                    <Badge>
                      {updateCount} update{updateCount === 1 ? "" : "s"}
                    </Badge>
                  )
                }
              >
                <ul className="pb-1">
                  {g.rows.map(({ vendor, p }) =>
                    editing === `${g.title}/${p.id}` ? (
                      <VendorEditor
                        key={`${g.title}/${p.id}`}
                        p={p}
                        vendor={vendor}
                        names={vendorNames}
                        onSave={(v) => saveVendor(p, v)}
                        onCancel={() => setEditing(null)}
                      />
                    ) : (
                      <ProductLine
                        key={`${g.title}/${p.id}`}
                        p={p}
                        vendor={grouping === "format" ? vendor : null}
                        update={alertById.get(p.id)}
                        onSetVendor={() => setEditing(`${g.title}/${p.id}`)}
                        onResetVendor={() => saveVendor(p, "")}
                      />
                    ),
                  )}
                </ul>
              </Folder>
            );
          })}
        </Folder>
      </Panel>

      <Label className="px-4 pb-1 pt-4">Also on this machine</Label>
      <Panel divided className="mx-3">
        {machine.disks.length > 0 && (
          <Folder
            title="Drives"
            hint="This machine's drives and their free space, so you can see whether a sample library or a big install will fit."
            count={machine.disks.length}
            icon={<Tile name="drive" />}
            className="pl-3 pr-4"
            open={drives.isOpen("drives")}
            onToggle={() => drives.toggle("drives")}
            badges={<DriveBadge disks={machine.disks} os={machine.os} />}
          >
            <DiskList disks={machine.disks} os={machine.os} grid className="pb-3 pl-16 pr-4 pt-1" />
          </Folder>
        )}
        {inv.presets.length > 0 && (
          <Folder
            title="Preset folders"
            hint="Folders where your plug-ins and DAWs keep the presets you saved. These are your own small files, so linked machines can bring them over. Factory content and sample libraries are never copied."
            count={inv.presets.length}
            icon={<Tile name="folder" />}
            className="pl-3 pr-4"
            open={extra.isOpen("presets")}
            onToggle={() => extra.toggle("presets")}
            badges={
              <span className="text-[11px] text-dim">
                {presetBytes > 0 && <span className="tabular-nums">{formatSize(presetBytes)} · </span>}
                Linked machines can bring them over
              </span>
            }
          >
            <ul className="pb-1.5">
              {inv.presets.map((p, i) => (
                <li key={p.path ?? `${p.name}/${i}`} className="flex h-7 items-center gap-2 pl-16 pr-4 hover:bg-sel/60">
                  {p.path ? (
                    <button
                      onClick={() => openFolder(p.path!).catch((e) => onError(String(e)))}
                      title={`${p.path}\nClick to open it in ${machine.os === "macos" ? "Finder" : "Explorer"}.`}
                      aria-label={`Open ${p.name} in ${machine.os === "macos" ? "Finder" : "Explorer"}`}
                      className="-m-1 flex shrink-0 rounded p-1 text-dim hover:text-accent focus-visible:text-accent"
                    >
                      <Glyph name="folder" size={12} />
                    </button>
                  ) : (
                    <Glyph name="folder" size={12} className="text-dim" />
                  )}
                  <span className="min-w-0 flex-1 truncate" title={p.path}>
                    {p.name}
                  </span>
                  <span className="font-mono text-[11px] text-dim">{formatSize(p.size)}</span>
                </li>
              ))}
            </ul>
          </Folder>
        )}
        <Duplicates />
        {inv.apps.length > 0 && (
          <Folder
            title="Vendor apps and licensing tools"
            hint="Vendor apps install and update a company's plug-ins (Native Access, Waves Central...). Licensing tools hold your licenses (iLok...). Patch Pilot only notes that they're installed: it never signs in or touches a license."
            count={inv.apps.length}
            icon={<Tile name="apps" />}
            className="pl-3 pr-4"
            open={extra.isOpen("apps")}
            onToggle={() => extra.toggle("apps")}
            badges={<span className="text-[11px] text-dim">{appsSummary(inv.apps)}</span>}
          >
            <ul className="pb-1.5">
              {inv.apps.map((a) => (
                <li key={a.name} className="group flex h-7 items-center gap-2 pl-16 pr-4 hover:bg-sel/60">
                  <Glyph name={a.kind === "license_tool" ? "key" : "apps"} size={12} className="text-dim" />
                  <span className="min-w-0 flex-1 truncate">{a.name}</span>
                  {launchable.some((x) => x.name === a.name) && (
                    <Button
                      variant="quiet"
                      className="h-6 px-2 opacity-0 group-hover:opacity-100 focus:opacity-100"
                      onClick={() => openVendorApp(launchable.find((x) => x.name === a.name)!.id).catch(() => {})}
                    >
                      Open
                    </Button>
                  )}
                  <span className="font-mono text-[11px] text-dim">{a.version ?? ""}</span>
                </li>
              ))}
            </ul>
          </Folder>
        )}
      </Panel>
        </>
      )}
    </div>
  );
}

/** What Advanced holds, while it's closed: "460 plug-ins · 56 updates · drives, presets, sync details". */
function advancedHint(products: number, updates: number): string {
  return [
    `${products.toLocaleString()} plug-in${products === 1 ? "" : "s"}`,
    updates > 0 && `${updates} update${updates === 1 ? "" : "s"}`,
    "drives, presets, sync details",
  ]
    .filter(Boolean)
    .join(" · ");
}

/**
 * The one thing This machine says first: whether its files are in sync,
 * in a few words, with what it rests on underneath. At its end, this
 * machine's place next to the Primary Rig. It has a button only when the
 * user has something to do; the details are the Sync & backup line under
 * Advanced, which `onSync` opens.
 */
function Summary({
  status,
  fresh,
  golden,
  score,
  onSync,
}: {
  status: SyncStatus | null;
  fresh: boolean;
  golden: Overview["golden"];
  score: number | null;
  onSync: () => void;
}) {
  const shell = useShell();
  let tone: Tone = "dim";
  let glyph: GlyphName = "sync";
  let title = "Checking…";
  let sub: string | null = null;
  let action: ReactNode = null;
  const link = (label: string, onClick: () => void) => (
    <Button variant="link" className="h-7 shrink-0 px-2.5" onClick={onClick}>
      {label}
    </Button>
  );
  if (status) {
    const d = describeSync(status, fresh);
    tone = d.tone;
    sub = d.text;
    switch (d.state) {
      case "unset":
        title = "Sync isn't set up yet";
        action = link("Set up sync", onSync);
        break;
      case "gone":
        title = "Sync is paused";
        action = link("Show", onSync);
        break;
      case "busy":
        title = "Syncing…";
        break;
      case "problem":
        title = "Sync needs a look";
        action = link("Show", onSync);
        break;
      case "offer":
        title = "A backup is ready to sync with";
        action = link("Sync with…", onSync);
        break;
      case "unlinked":
        title = "Backed up";
        sub = "Link another machine to keep files in sync with it.";
        action = shell && link("Link a machine…", shell.link);
        break;
      case "syncing":
        if (d.tone === "ok") {
          title = "Everything's in sync";
          sub = d.text.replace(/^In sync with /, "With ");
        } else if (d.tone === "warn") {
          title = "Sync needs a look";
          action = link("Show", onSync);
        } else {
          title = "Getting in sync";
        }
        break;
      case "backed_up":
        title = "Backed up";
        break;
      case "no_backup":
        title = "Not backed up yet";
        break;
    }
    glyph = tone === "ok" ? "check" : tone === "warn" ? "info" : "sync";
  }
  const behind = golden && !golden.from_this_machine && score !== null && score < 100;
  return (
    <div className="flex min-h-14 items-center gap-3 px-2 py-2">
      <span className={`mx-1 flex size-9 shrink-0 items-center justify-center rounded-lg ${TONE_TINT[tone]}`}>
        <Glyph name={glyph} size={20} />
      </span>
      <div className="min-w-0 flex-1">
        <h2 className="truncate text-sm font-semibold">{title}</h2>
        {sub && (
          <p className="truncate text-xs text-dim" title={sub}>
            {sub}
          </p>
        )}
      </div>
      {action}
      {golden &&
        (golden.from_this_machine ? (
          <span
            className="mr-1 flex shrink-0 items-center gap-1.5 text-xs text-dim"
            title={`${rigName(golden.name)} is your Primary Rig: the setup every machine aims for. It comes from this machine (now version ${golden.version}), so your other machines are measured against this one.`}
          >
            <Glyph name="star" size={13} className="text-ok" />
            {rigName(golden.name)}
          </span>
        ) : (
          <span className="mr-1 flex shrink-0 items-center gap-2 text-xs text-dim">
            {behind && shell?.upToSpeed && link("Get Up To Speed", shell.upToSpeed)}
            {score !== null && (
              <span className={`text-[15px] font-semibold tabular-nums ${scoreColor(score)}`}>{score}</span>
            )}
            <span
              title={`Parity is how closely this machine matches ${rigName(golden.name)}, your Primary Rig: the setup every machine aims for (now version ${golden.version}). 100 means nothing is missing, outdated or changed. Compare shows the reasons.`}
            >
              {score !== null ? "parity with" : "Compared to"} {rigName(golden.name)}
            </span>
          </span>
        ))}
    </div>
  );
}

/** The Drives row's end: the headline drive's free space after a short bar of how full it is. */
function DriveBadge({ disks, os }: { disks: Disk[]; os: Os }) {
  const d = headlineDisk(disks);
  if (!d) return null;
  return (
    <span className="flex items-center gap-2.5 text-[11px] text-dim">
      <DiskBar disk={d} className="w-16" />
      <DiskSummary disks={disks} os={os} />
    </span>
  );
}

/** "1 licensing tool · 12 vendor apps". */
function appsSummary(apps: { kind: string }[]): string {
  const tools = apps.filter((a) => a.kind === "license_tool").length;
  const others = apps.length - tools;
  const parts = [];
  if (tools > 0) parts.push(`${tools} licensing tool${tools === 1 ? "" : "s"}`);
  if (others > 0) parts.push(`${others} vendor app${others === 1 ? "" : "s"}`);
  return parts.join(" · ");
}

function formatSize(bytes: number | null): string {
  if (bytes === null) return "";
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  return `${(bytes / 1024 / 1024 / 1024).toFixed(1)} GB`;
}

function Updates({ alerts }: { alerts: UpdateAlert[] }) {
  const [open, setOpen] = useState(false);
  return (
    <Notice
      icon="download"
      text={`${alerts.length} plug-in update${alerts.length === 1 ? "" : "s"} available`}
      open={open}
      onToggle={() => setOpen((o) => !o)}
    >
      <ul>
        {alerts.map((a) => (
          <li key={a.id} className="flex h-6 items-center gap-3">
            <span className="min-w-0 flex-1 truncate">
              {a.name}
              {a.vendor && <span className="ml-2 text-dim">{a.vendor}</span>}
            </span>
            <span className="font-mono text-[11px] text-dim">
              {a.installed} → <span className="text-fg">{a.latest}</span>
            </span>
            <span className="w-36 truncate text-right text-[11px] text-dim" title="Where the newer version was seen.">
              {sourceLabel(a.source)}
            </span>
          </li>
        ))}
      </ul>
    </Notice>
  );
}

function ProductLine({
  p,
  vendor,
  update,
  onSetVendor,
  onResetVendor,
}: {
  p: ProductRow;
  vendor: string | null;
  update?: UpdateAlert;
  onSetVendor: () => void;
  onResetVendor: () => void;
}) {
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  return (
    <li
      className="group flex h-7 items-center gap-3 pl-20 pr-4 hover:bg-sel/60"
      onContextMenu={(e) => {
        e.preventDefault();
        setMenu({ x: e.clientX, y: e.clientY });
      }}
    >
      {menu && (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          onClose={() => setMenu(null)}
          items={[
            { label: "Set vendor…", onSelect: onSetVendor },
            ...(p.vendor_set ? [{ label: "Use the detected vendor", onSelect: onResetVendor }] : []),
          ]}
        />
      )}
      <span
        className="min-w-0 flex-1 truncate"
        title={p.confidence === "low" ? "Known by its file name only: no version info inside the plug-in" : undefined}
      >
        {p.name}
        {vendor && <span className="ml-2 text-xs text-dim">{vendor}</span>}
      </span>
      <Button
        variant="quiet"
        className="h-6 px-2 opacity-0 group-hover:opacity-100 focus:opacity-100"
        onClick={onSetVendor}
        title="File this plug-in under another vendor, here and on every linked machine"
      >
        Set vendor
      </Button>
      {update && (
        <span
          title={`Version ${update.latest} is out (${sourceLabel(update.source)}). Patch Pilot only tells you: update with the vendor's own app or installer.`}
        >
          <Badge>update</Badge>
        </span>
      )}
      <span className="text-xs text-dim">{p.formats.map((f: PluginFormat) => FORMAT_LABEL[f]).join(" · ")}</span>
      <span
        className="w-16 text-right font-mono text-[11px] text-dim"
        title={p.version ? undefined : "This plug-in's files don't say which version it is."}
      >
        {p.version ?? "?"}
      </span>
    </li>
  );
}

/**
 * "Set vendor" on one plug-in (decision #141): type or pick a vendor, Enter
 * saves it for every linked machine, Escape leaves it as it was.
 */
function VendorEditor({
  p,
  vendor,
  names,
  onSave,
  onCancel,
}: {
  p: ProductRow;
  vendor: string;
  names: string[];
  onSave: (vendor: string) => void;
  onCancel: () => void;
}) {
  const [value, setValue] = useState(vendor);
  const listId = `vendors-${p.id}`;
  const save = () => {
    const v = value.trim();
    if (v && v !== vendor) onSave(v);
    else onCancel();
  };
  return (
    <li className="flex h-8 items-center gap-2 bg-sel/60 pl-20 pr-4">
      <span className="min-w-0 shrink truncate">{p.name}</span>
      <span className="shrink-0 text-xs text-dim">by</span>
      <input
        autoFocus
        onFocus={(e) => e.target.select()}
        value={value}
        onChange={(e) => setValue(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") save();
          if (e.key === "Escape") onCancel();
        }}
        list={listId}
        placeholder="Vendor"
        aria-label={`Vendor of ${p.name}`}
        className={`h-6 w-52 ${inputClass}`}
      />
      <datalist id={listId}>
        {names.map((n) => (
          <option key={n} value={n} />
        ))}
      </datalist>
      <span className="flex-1" />
      <Button variant="link" className="h-6 px-2" onClick={save} disabled={!value.trim()}>
        Save
      </Button>
      <Button variant="quiet" className="h-6 px-2" onClick={onCancel}>
        Cancel
      </Button>
    </li>
  );
}

function GoldenLine({
  golden,
  busy,
  onMakeGolden,
  onError,
}: {
  golden: Overview["golden"];
  busy: boolean;
  onMakeGolden: () => void;
  onError: (e: string) => void;
}) {
  const [renaming, setRenaming] = useState(false);
  if (golden) {
    return (
      <Notice
        tone="ok"
        icon="star"
        text={
          renaming ? (
            <RigNameInput
              name={golden.name}
              autoFocus
              onDone={() => setRenaming(false)}
              onError={onError}
              className="h-6 w-56"
            />
          ) : (
            <>
              <span
                className="font-medium"
                title={`Version ${golden.version}, updated ${timeAgo(golden.created_at)}. Earlier versions are in History.`}
              >
                {rigName(golden.name)}
              </span>
              <span className="text-dim">
                {golden.from_this_machine
                  ? " comes from this machine. Your other machines are compared to it."
                  : " comes from another machine. Compare shows what this one is missing."}
              </span>
            </>
          )
        }
        actions={
          !renaming && (
            <Button
              variant="link"
              onClick={() => setRenaming(true)}
              className="h-6 shrink-0 px-2 text-[11px] opacity-0 focus:opacity-100 group-hover:opacity-100"
              title="Give your Primary Rig a name of your own. It changes on every linked machine."
            >
              Rename
            </Button>
          )
        }
      />
    );
  }
  return (
    <Notice
      icon="star"
      text={
        <>
          <span className="font-medium">Make this your Primary Rig?</span>
          <span className="text-dim"> Your other machines will be compared against it. You can change it later.</span>
        </>
      }
      actions={
        <Button
          onClick={onMakeGolden}
          disabled={busy}
          className="h-6 shrink-0 px-2.5"
          title="Saves a list of what's installed on this machine now as the Primary Rig: the setup your other machines are measured against. No files are copied, and you can update it any time."
        >
          Make Primary
        </Button>
      }
    />
  );
}

/** "C:\…\Acme.vst3: invalid moduleinfo.json: …" → the file name and the reason. */
function splitWarning(w: string): { name: string; reason: string } {
  const at = w.indexOf(": ");
  if (at < 0) return { name: w, reason: "" };
  const path = w.slice(0, at);
  return { name: path.split(/[\\/]/).pop() || path, reason: w.slice(at + 2) };
}
