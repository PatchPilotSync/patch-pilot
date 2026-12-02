import { useCallback, useEffect, useState, type ButtonHTMLAttributes, type ReactNode } from "react";

export function Button({
  variant = "primary",
  className = "",
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  /** primary: the one main action of a screen or card. link: a secondary action that still moves the work on. quiet: the rest. */
  variant?: "primary" | "quiet" | "link";
}) {
  const look =
    variant === "primary"
      ? "bg-accent text-on-accent font-semibold hover:brightness-110"
      : variant === "link"
        ? "text-accent-text hover:bg-sel"
        : "text-dim hover:bg-sel hover:text-fg";
  return (
    <button
      className={`inline-flex h-7 items-center justify-center rounded-md px-3 text-xs transition-colors disabled:cursor-not-allowed disabled:opacity-50 ${look} ${className}`}
      {...props}
    />
  );
}

export function Badge({
  children,
  tone = "neutral",
  title,
}: {
  children: ReactNode;
  tone?: "neutral" | "amber";
  /** What the tag means, shown on hover. */
  title?: string;
}) {
  const look = tone === "amber" ? "bg-warn/15 text-warn" : "bg-sel text-dim";
  return (
    <span
      title={title}
      className={`inline-flex shrink-0 items-center rounded px-1.5 py-px text-[11px] font-medium ${look}`}
    >
      {children}
    </span>
  );
}

/** The pixel-plane logo (docs/brand/mark-mono.svg), tinted by the text colour. Keep sizes whole pixels. */
export function Mark({ size = 16, className = "" }: { size?: number; className?: string }) {
  return (
    <svg width={size} height={size} viewBox="0 0 16 16" shapeRendering="crispEdges" aria-hidden="true" className={className}>
      <path
        fill="currentColor"
        d="M7 2h2v1h-2zM7 3h2v1h-2zM7 5h2v1h-2zM6 6h4v1h-4zM4 7h8v1h-8zM1 8h14v1h-14zM0 9h1v1h-1zM1 9h6v1h-6zM7 9h2v1h-2zM9 9h6v1h-6zM15 9h1v1h-1zM7 10h2v1h-2zM7 11h2v1h-2zM7 12h2v1h-2zM5 13h6v1h-6zM4 14h1v1h-1zM5 14h2v1h-2zM7 14h2v1h-2zM9 14h2v1h-2zM11 14h1v1h-1z"
      />
    </svg>
  );
}

/**
 * What a window or pane shows while its first data loads, so it's never blank:
 * the logo, one status line and a moving bar. After a few seconds a second
 * line says it's still going. `compact` sits at the top of a pane instead of
 * the middle of a window.
 */
export function Loading({ text, compact = false }: { text: string; compact?: boolean }) {
  const [slow, setSlow] = useState(false);
  useEffect(() => {
    const t = setTimeout(() => setSlow(true), 4000);
    return () => clearTimeout(t);
  }, []);
  return (
    <div
      role="status"
      aria-live="polite"
      className={`flex flex-col items-center gap-3 text-center ${compact ? "px-6 pt-[12vh]" : "h-full justify-center px-6 pb-10"}`}
    >
      {!compact && <Mark size={32} className="text-accent-text" />}
      <p className="text-dim">{text}</p>
      <div className="pp-loading-bar h-[3px] w-28 overflow-hidden rounded-full bg-track" />
      <p className={`text-[11px] text-dim transition-opacity duration-500 ${slow ? "opacity-100" : "opacity-0"}`}>
        Still working. A big rig can take a moment.
      </p>
    </div>
  );
}

/** Text colour for a parity score. */
export function scoreColor(score: number | null): string {
  if (score === null) return "text-dim";
  if (score >= 95) return "text-ok";
  if (score >= 75) return "text-warn";
  return "text-bad";
}

/** Background colour matching scoreColor, for bars and dots. */
export function scoreFill(score: number | null): string {
  if (score === null) return "bg-dim";
  if (score >= 95) return "bg-ok";
  if (score >= 75) return "bg-warn";
  return "bg-bad";
}

/** A thin track filled to `score` percent. */
export function ScoreBar({ score, className = "" }: { score: number | null; className?: string }) {
  return (
    <div className={`h-[3px] overflow-hidden rounded-full bg-track ${className}`} aria-hidden="true">
      <div className={`h-full rounded-full ${scoreFill(score)}`} style={{ width: `${score ?? 0}%` }} />
    </div>
  );
}

/** Small tab-like toggle used for filters and groupings. */
export function Pill({
  active,
  children,
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { active: boolean }) {
  return (
    <button
      className={`h-6 rounded-[5px] px-2.5 text-xs transition-colors ${
        active ? "bg-sel font-medium text-fg" : "text-dim hover:text-fg"
      }`}
      {...props}
    >
      {children}
    </button>
  );
}

export const inputClass =
  "h-7 rounded-md border border-line bg-canvas px-2 text-xs text-fg outline-none placeholder:text-dim focus:border-accent";

export function timeAgo(unixSeconds: number): string {
  const s = Math.max(0, Date.now() / 1000 - unixSeconds);
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  if (s < 2 * 86400) return "yesterday";
  if (s < 7 * 86400) return `${Math.floor(s / 86400)} days ago`;
  return new Date(unixSeconds * 1000).toLocaleDateString();
}

const TONE_DOT = { accent: "bg-accent", warn: "bg-warn", ok: "bg-ok", bad: "bg-bad", dim: "bg-dim" } as const;

/** Line icons for section rows, on a 16 grid, drawn in the text colour. */
const GLYPHS = {
  drive: "M2.5 9.5 4 3.5h8l1.5 6M2.5 9.5h11v3h-11zM11 11h.01",
  folder: "M2 4.5v8h12V6H8L6.5 4.5z",
  copies: "M5.5 5.5h7v7h-7zM10.5 5.5v-2h-7v7h2",
  key: "M7.3 8.7 13 3M10.5 5.5 12 7M5.5 13a2.5 2.5 0 1 1 0-5 2.5 2.5 0 0 1 0 5z",
  apps: "M3 3h4v4H3zM9 3h4v4H9zM3 9h4v4H3zM9 9h4v4H9z",
  star: "M8 2.2 9.8 5.9l4 .6-2.9 2.8.7 4L8 11.4l-3.6 1.9.7-4-2.9-2.8 4-.6z",
  sync: "M12.6 6.2A5 5 0 0 0 3.4 5.5M3.4 9.8a5 5 0 0 0 9.2.7M3.2 2.8v2.9h2.9M12.8 13.2v-2.9H9.9",
  cloud: "M4.5 12.5h7a2.5 2.5 0 0 0 .3-5 4 4 0 0 0-7.6-1 3 3 0 0 0 .3 6z",
  download: "M8 2.5v8M4.5 7 8 10.5 11.5 7M3 13.5h10",
  plug: "M6 2.5v3M10 2.5v3M4.5 5.5h7v2a3.5 3.5 0 0 1-7 0zM8 11v2.5",
  laptop: "M3.5 4h9v6.5h-9zM2 12.5h12",
  knob: "M8 14A6 6 0 1 0 8 2a6 6 0 0 0 0 12zM8 8l2.5-2.5",
  info: "M8 7.5v3.5M8 5h.01M8 14A6 6 0 1 0 8 2a6 6 0 0 0 0 12z",
  check: "M3.5 8.5l3 3 6-7",
  x: "M4.5 4.5l7 7M11.5 4.5l-7 7",
  plus: "M8 3.5v9M3.5 8h9",
  minus: "M3.5 8h9",
  up: "M8 13V3.5M4.5 7 8 3.5 11.5 7",
  layers: "M8 2.5l5.5 3-5.5 3-5.5-3zM2.5 8.5l5.5 3 5.5-3",
  flag: "M4 13.5V2.5M4 3h7.5l-1.5 2.5L11.5 8H4",
  pencil: "M10.5 3.5l2 2-7 7H3.5v-2z",
  question: "M6 6a2 2 0 1 1 2.8 1.8c-.5.3-.8.7-.8 1.2v.5M8 11.8h.01",
  doc: "M4 2.5h5.5L12 5v8.5H4zM9.5 2.5V5H12",
  code: "M5.5 5 2.5 8l3 3M10.5 5l3 3-3 3",
  sliders: "M3 5h10M3 11h10M6 3.5v3M10 9.5v3",
  image: "M2.5 3.5h11v9h-11zM2.5 10.5 6 7l3 3 1.5-1.5 3 3",
  desktop: "M2.5 3.5h11v7.5h-11zM6 13.5h4M8 11v2.5",
  clock: "M8 14A6 6 0 1 0 8 2a6 6 0 0 0 0 12zM8 4.8V8l2.2 1.4",
  undo: "M5.5 4 3 6.5 5.5 9M3 6.5h6.5a3.5 3.5 0 0 1 0 7H7",
  box: "M2.5 5.5 8 2.5l5.5 3v5L8 13.5l-5.5-3zM2.5 5.5 8 8.5l5.5-3M8 8.5v5",
  link: "M6.8 9.2a2.5 2.5 0 0 0 3.5 0l2.2-2.2a2.5 2.5 0 0 0-3.5-3.5l-.8.8M9.2 6.8a2.5 2.5 0 0 0-3.5 0L3.5 9a2.5 2.5 0 0 0 3.5 3.5l.8-.8",
  hidden: "M2.5 8s2-3.5 5.5-3.5S13.5 8 13.5 8s-2 3.5-5.5 3.5S2.5 8 2.5 8zM8 9.5a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3zM3 13 13 3",
  bell: "M4 11.5V7a4 4 0 0 1 8 0v4.5l1 1H3zM6.5 13.5a1.5 1.5 0 0 0 3 0",
  power: "M8 2.5v5M5 4.2a5 5 0 1 0 6 0",
  sun: "M8 10.5a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5zM8 1.8v1.4M8 12.8v1.4M1.8 8h1.4M12.8 8h1.4M3.6 3.6l1 1M11.4 11.4l1 1M3.6 12.4l1-1M11.4 4.6l1-1",
  search: "M7 11.5a4.5 4.5 0 1 0 0-9 4.5 4.5 0 0 0 0 9zM10.3 10.3 13.5 13.5",
  data: "M3 4c0-1 2.2-1.5 5-1.5s5 .5 5 1.5-2.2 1.5-5 1.5S3 5 3 4zM3 4v8c0 1 2.2 1.5 5 1.5s5-.5 5-1.5V4M3 8c0 1 2.2 1.5 5 1.5s5-.5 5-1.5",
  list: "M6.5 4.5h7M6.5 8h7M6.5 11.5h7M2.5 4.5h.01M2.5 8h.01M2.5 11.5h.01",
} as const;

export type GlyphName = keyof typeof GLYPHS;

export function Glyph({ name, size = 14, className = "" }: { name: GlyphName; size?: number; className?: string }) {
  return (
    <svg width={size} height={size} viewBox="0 0 16 16" aria-hidden="true" className={`shrink-0 ${className}`}>
      <path d={GLYPHS[name]} fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

/** Tinted background and text for each tone, for tiles and small labels. */
export const TONE_TINT = {
  accent: "bg-accent/15 text-accent-text",
  warn: "bg-warn/15 text-warn",
  ok: "bg-ok/15 text-ok",
  bad: "bg-bad/15 text-bad",
  dim: "bg-sel text-dim",
} as const;

export type Tone = keyof typeof TONE_TINT;

/** A small tinted square holding a {@link Glyph}, at the start of a section row or {@link Notice}. */
export function Tile({ name, tone = "accent", className = "mx-1" }: { name: GlyphName; tone?: Tone; className?: string }) {
  return (
    <span className={`flex size-[22px] shrink-0 items-center justify-center rounded-md ${TONE_TINT[tone]} ${className}`}>
      <Glyph name={name} />
    </span>
  );
}

/** A tile's tone for a parity score, matching {@link scoreColor}. */
export function scoreTone(score: number | null): Tone {
  if (score === null) return "dim";
  if (score >= 95) return "ok";
  if (score >= 75) return "warn";
  return "bad";
}

/**
 * The rounded box a screen's sections sit in (decisions #106 and #109):
 * `divided` puts hairlines between its children. Cards and opened Notice
 * details inside one take the canvas colour, so they still stand out.
 */
export function Panel({
  divided = false,
  className = "",
  children,
}: {
  divided?: boolean;
  className?: string;
  children: ReactNode;
}) {
  return (
    <div
      className={`pp-panel flex flex-col overflow-hidden rounded-lg border border-line bg-panel ${
        divided ? "divide-y divide-line" : ""
      } ${className}`}
    >
      {children}
    </div>
  );
}

/**
 * A strip under the top bar for news about the whole app (an update, an
 * error, what just happened): a {@link Tile}, the text and its buttons, with
 * anything longer (release notes) below the text.
 */
export function Banner({
  icon,
  tone = "accent",
  text,
  actions,
  children,
}: {
  icon: GlyphName;
  tone?: Tone;
  text: ReactNode;
  actions?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <div className="pp-panel shrink-0 border-b border-line bg-panel px-2 text-xs">
      <div className="flex min-h-10 items-center gap-2.5">
        <Tile name={icon} tone={tone} />
        <div className="min-w-0 flex-1 py-1.5">{text}</div>
        {actions && <div className="flex shrink-0 items-center gap-1 pr-1">{actions}</div>}
      </div>
      {children && <div className="pb-2 pl-10 pr-2">{children}</div>}
    </div>
  );
}

/** What just happened after a click (saved, linked, failed), in a dialog: a {@link Tile} and text that may wrap. */
export function Message({ tone, icon, children }: { tone: Tone; icon: GlyphName; children: ReactNode }) {
  const colour = { accent: "", warn: "", ok: "text-ok", bad: "text-bad", dim: "text-dim" }[tone];
  return (
    <p className={`flex items-start gap-2.5 text-xs leading-relaxed ${colour}`}>
      <Tile name={icon} tone={tone} className="" />
      <span className="min-w-0 flex-1 pt-[3px]">{children}</span>
    </p>
  );
}

/** A tab in the top bar: a word, with the open one on a raised pill. */
export function NavTab({
  active = false,
  className = "",
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { active?: boolean }) {
  return (
    <button
      className={`flex h-7 items-center gap-1.5 rounded-md px-2.5 disabled:opacity-40 ${
        active ? "bg-sel font-medium text-fg" : "text-dim enabled:hover:bg-sel/50 enabled:hover:text-fg"
      } ${className}`}
      {...props}
    />
  );
}

export function Chevron({ open }: { open: boolean }) {
  return (
    <svg
      width="10"
      height="10"
      viewBox="0 0 10 10"
      aria-hidden="true"
      className={`shrink-0 text-dim transition-transform ${open ? "rotate-90" : ""}`}
    >
      <path d="M3.5 2 6.5 5 3.5 8" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

/**
 * A one-line status on a screen (decision #68): a dot (accent = something to
 * do, warn = needs a look, ok = all good), one line of text, and at its end
 * either buttons or a Show/Hide toggle that opens `children` below it. With
 * `icon`, a {@link Tile} in the dot's colour takes the dot's place.
 */
export function Notice({
  tone = "accent",
  icon,
  text,
  actions,
  open = false,
  onToggle,
  toggle = ["Show", "Hide"],
  children,
}: {
  tone?: keyof typeof TONE_DOT;
  icon?: GlyphName;
  text: ReactNode;
  actions?: ReactNode;
  open?: boolean;
  /** Makes the line a toggle for `children`. */
  onToggle?: () => void;
  toggle?: [closed: string, open: string];
  children?: ReactNode;
}) {
  const line = (
    <>
      {icon ? (
        <Tile name={icon} tone={tone} />
      ) : (
        <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${TONE_DOT[tone]}`} aria-hidden="true" />
      )}
      <span className="min-w-0 flex-1 truncate">{text}</span>
    </>
  );
  const h = icon ? "h-9" : "h-7";
  return (
    <div className="text-xs">
      {/* A `group`, so a hover-only button among `actions` (Ignore) shows with the line. */}
      <div className={`group flex ${icon ? "min-h-9" : "min-h-7"} items-center gap-2 rounded-[5px] px-2 hover:bg-sel/50`}>
        {onToggle ? (
          <button onClick={onToggle} aria-expanded={open} className={`flex ${h} min-w-0 flex-1 items-center gap-2.5 text-left`}>
            {line}
          </button>
        ) : (
          <span className={`flex ${h} min-w-0 flex-1 items-center gap-2.5`}>{line}</span>
        )}
        {actions}
        {/* The toggle stays at the line's end, after any buttons, so every Show lines up. */}
        {onToggle && (
          <button onClick={onToggle} aria-expanded={open} tabIndex={-1} className={`flex ${h} shrink-0 items-center gap-2.5`}>
            <span className="text-dim">{open ? toggle[1] : toggle[0]}</span>
            <Chevron open={open} />
          </button>
        )}
      </div>
      {open && children && (
        <div className="mx-2 mb-1 mt-0.5 flex flex-col gap-2 rounded-md border border-line bg-panel px-3 py-2.5 in-[.pp-panel]:bg-canvas">
          {children}
        </div>
      )}
    </div>
  );
}

/**
 * A tool with its own list (Bring over, Big files, Reaper setup): a framed
 * panel whose header has a title, one short line and its buttons. At most one
 * primary button per card; the rest are quiet or link.
 */
export function Card({
  title,
  sub,
  icon,
  actions,
  className = "",
  children,
}: {
  title: ReactNode;
  sub?: ReactNode;
  icon?: ReactNode;
  actions?: ReactNode;
  className?: string;
  children?: ReactNode;
}) {
  return (
    <section className={`rounded-lg border border-line bg-panel px-3 py-2.5 in-[.pp-panel]:bg-canvas ${className}`}>
      <header className="flex items-center gap-3">
        {icon}
        <div className="min-w-0 flex-1">
          <h2 className="text-xs font-semibold">{title}</h2>
          {sub && <p className="truncate text-[11px] text-dim">{sub}</p>}
        </div>
        {actions}
      </header>
      {children}
    </section>
  );
}

/** The small grey heading over a group on a screen ("Machines", "Also on this machine"). */
export function Label({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <h3 className={`text-[11px] text-dim ${className}`}>{children}</h3>;
}

/**
 * Open/closed state for a set of collapsible folders, remembered across launches.
 * `scope` keeps lists apart (e.g. "rig.vendor"); null forgets on close, for short-lived
 * lists. Folders not yet toggled use `fallback`.
 */
export function useFolders(scope: string | null, fallback: (id: string) => boolean = () => false) {
  const key = scope && `pp.folders.${scope}`;
  const [saved, setSaved] = useState<Record<string, boolean>>(() => {
    if (!key) return {};
    try {
      return JSON.parse(localStorage.getItem(key) ?? "{}");
    } catch {
      return {};
    }
  });
  const save = useCallback(
    (update: (prev: Record<string, boolean>) => Record<string, boolean>) =>
      setSaved((prev) => {
        const next = update(prev);
        try {
          if (key) localStorage.setItem(key, JSON.stringify(next));
        } catch {
          // Not remembered; still works for this session.
        }
        return next;
      }),
    [key],
  );
  return {
    isOpen: (id: string) => saved[id] ?? fallback(id),
    toggle: (id: string) => save((prev) => ({ ...prev, [id]: !(prev[id] ?? fallback(id)) })),
    setAll: (ids: string[], open: boolean) =>
      save((prev) => ({ ...prev, ...Object.fromEntries(ids.map((id) => [id, open])) })),
  };
}

/** A collapsible group: a one-line header (chevron, title, count, badges) over its rows. */
export function Folder({
  title,
  count,
  badges,
  actions,
  icon,
  open,
  onToggle,
  className = "px-4",
  indent,
  hint,
  children,
}: {
  title: ReactNode;
  count: number;
  /** What the group holds, in a sentence or two, shown on hovering anywhere on its header. */
  hint?: string;
  badges?: ReactNode;
  /** Buttons or a checkbox at the header's end, outside the toggle. */
  actions?: ReactNode;
  /** A {@link Tile} after the chevron; makes the header a little taller, for a screen's sections. */
  icon?: ReactNode;
  open: boolean;
  onToggle: () => void;
  /** Horizontal padding of the header, to line up with the rows. */
  className?: string;
  /** Left padding in pixels, for nested folders (overrides the className's). */
  indent?: number;
  children: ReactNode;
}) {
  return (
    <section>
      <div
        className={`group flex ${icon ? "h-9" : "h-7"} w-full items-center gap-1.5 hover:bg-sel/60 ${className}`}
        style={indent === undefined ? undefined : { paddingLeft: indent }}
        title={hint}
      >
        <button
          onClick={onToggle}
          aria-expanded={open}
          className="flex h-full min-w-0 flex-1 items-center gap-1.5 text-left"
        >
          <Chevron open={open} />
          {icon}
          <span className="min-w-0 truncate font-medium">{title}</span>
          <span className="tabular-nums text-xs text-dim">{count}</span>
          <span className="flex-1" />
          {badges}
        </button>
        {actions}
      </div>
      {open && children}
    </section>
  );
}

/** "Expand all · Collapse all" for a list of folders. */
export function FolderControls({
  ids,
  folders,
  className = "px-3",
}: {
  ids: string[];
  folders: ReturnType<typeof useFolders>;
  className?: string;
}) {
  if (ids.length < 2) return null;
  return (
    <div className={`flex justify-end gap-1 ${className}`}>
      <Button variant="quiet" className="h-6 px-2" onClick={() => folders.setAll(ids, true)}>
        Expand all
      </Button>
      <Button variant="quiet" className="h-6 px-2" onClick={() => folders.setAll(ids, false)}>
        Collapse all
      </Button>
    </div>
  );
}

/** One folder of a path tree: subfolders first, then the items directly inside. */
export interface TreeNode<T> {
  name: string;
  /** The folder's path from the tree's root, for remembering it open. */
  id: string;
  dirs: TreeNode<T>[];
  items: T[];
  count: number;
}

/**
 * Items nested by their folder path (`dirsOf` gives the folder names, outermost
 * first), A to Z. A folder holding only one subfolder merges with it
 * ("ReaTeam Scripts / Items Editing") so deep paths don't cost a click each.
 */
export function buildTree<T>(items: T[], dirsOf: (item: T) => string[], id = ""): TreeNode<T> {
  const root: TreeNode<T> = { name: "", id, dirs: [], items: [], count: 0 };
  for (const item of items) {
    let node = root;
    node.count++;
    for (const dir of dirsOf(item)) {
      let next = node.dirs.find((d) => d.name === dir);
      if (!next) node.dirs.push((next = { name: dir, id: `${node.id}/${dir}`, dirs: [], items: [], count: 0 }));
      next.count++;
      node = next;
    }
    node.items.push(item);
  }
  const tidy = (n: TreeNode<T>): TreeNode<T> => {
    let dirs = n.dirs.map(tidy);
    dirs = dirs.map((d) =>
      d.items.length === 0 && d.dirs.length === 1 ? { ...d.dirs[0], name: `${d.name} / ${d.dirs[0].name}` } : d,
    );
    dirs.sort((a, b) => a.name.localeCompare(b.name));
    return { ...n, dirs };
  };
  return tidy(root);
}

/** Every item in a folder and its subfolders. */
export function treeItems<T>(node: TreeNode<T>): T[] {
  return [...node.items, ...node.dirs.flatMap(treeItems)];
}

/** A path tree as nested folders, each level indented `step` pixels more. */
export function FolderTree<T>({
  node,
  folders,
  indent,
  step = 14,
  renderItems,
  actions,
}: {
  node: TreeNode<T>;
  folders: ReturnType<typeof useFolders>;
  /** Left padding of this level's folder headers, in pixels. */
  indent: number;
  step?: number;
  /** The items directly in a folder, given the left padding for their rows. */
  renderItems: (items: T[], indent: number) => ReactNode;
  /** Header buttons for a folder, e.g. "Bring over 12". */
  actions?: (node: TreeNode<T>) => ReactNode;
}) {
  return (
    <>
      {node.dirs.map((d) => (
        <Folder
          key={d.id}
          title={d.name}
          count={d.count}
          className="rounded-[5px] pr-2"
          indent={indent}
          open={folders.isOpen(d.id)}
          onToggle={() => folders.toggle(d.id)}
          actions={actions?.(d)}
        >
          <FolderTree
            node={d}
            folders={folders}
            indent={indent + step}
            step={step}
            renderItems={renderItems}
            actions={actions}
          />
        </Folder>
      ))}
      {node.items.length > 0 && renderItems(node.items, indent + 16)}
    </>
  );
}

/** Dropbox, Google Drive and OneDrive name the copies they make when two machines change one file like this. */
export function isConflictCopy(path: string): boolean {
  return /conflicted copy|conflict copy|\(conflict\)|-conflict-/i.test(path);
}

/** One choice in a {@link ContextMenu}. */
export interface MenuItem {
  label: string;
  onSelect: () => void;
  danger?: boolean;
}

/**
 * A right-click menu at the pointer, kept inside the window. Closes on a
 * choice, a click elsewhere, Escape, scrolling or the window losing focus.
 */
export function ContextMenu({
  x,
  y,
  items,
  onClose,
}: {
  x: number;
  y: number;
  items: MenuItem[];
  onClose: () => void;
}) {
  const [at, setAt] = useState({ x, y });
  const place = useCallback(
    (el: HTMLDivElement | null) => {
      if (!el) return;
      const r = el.getBoundingClientRect();
      setAt({
        x: Math.max(4, Math.min(x, window.innerWidth - r.width - 4)),
        y: Math.max(4, Math.min(y, window.innerHeight - r.height - 4)),
      });
      el.focus();
    },
    [x, y],
  );
  useEffect(() => {
    const key = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", key);
    window.addEventListener("blur", onClose);
    window.addEventListener("resize", onClose);
    window.addEventListener("scroll", onClose, true);
    return () => {
      window.removeEventListener("keydown", key);
      window.removeEventListener("blur", onClose);
      window.removeEventListener("resize", onClose);
      window.removeEventListener("scroll", onClose, true);
    };
  }, [onClose]);
  return (
    <div
      className="fixed inset-0 z-50"
      onMouseDown={onClose}
      onContextMenu={(e) => {
        e.preventDefault();
        onClose();
      }}
    >
      <div
        ref={place}
        role="menu"
        tabIndex={-1}
        style={{ left: at.x, top: at.y }}
        onMouseDown={(e) => e.stopPropagation()}
        className="fixed min-w-40 rounded-md border border-line bg-panel p-1 text-xs shadow-lg outline-none"
      >
        {items.map((i) => (
          <button
            key={i.label}
            role="menuitem"
            onClick={() => {
              onClose();
              i.onSelect();
            }}
            className={`block w-full rounded px-2.5 py-1.5 text-left hover:bg-sel ${i.danger ? "text-bad" : ""}`}
          >
            {i.label}
          </button>
        ))}
      </div>
    </div>
  );
}
