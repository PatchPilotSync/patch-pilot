import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

// Mirrors the Rust types in src-tauri/src/lib.rs and src-tauri/src/rig.rs
// (and patchpilot_parity::Inventory). Keep them in sync.

export interface AppVersion {
  app: string;
  manifest_schema: number;
}

export type PluginFormat = "vst2" | "vst3" | "au" | "clap" | "aax" | "jsfx";
export type Confidence = "low" | "medium" | "high";
export type Os = "windows" | "macos";

export interface ProductRow {
  id: string;
  name: string;
  formats: PluginFormat[];
  version: string | null;
  confidence: Confidence;
  /** The user set its vendor ("Set vendor"), here or on a linked machine. */
  vendor_set: boolean;
}

export interface VendorGroup {
  /** Empty when no vendor could be read. */
  vendor: string;
  products: ProductRow[];
}

export interface AppRow {
  name: string;
  kind: "vendor_app" | "license_tool";
  version: string | null;
}

export interface Inventory {
  plugins: number;
  products: number;
  formats: { format: PluginFormat; count: number }[];
  vendors: VendorGroup[];
  apps: AppRow[];
  templates: number;
  /** `path` is the folder's full path on this machine; left out when it can't be worked out. */
  presets: { name: string; vendor: string; size: number | null; path?: string }[];
}

/** One drive of a machine (decision #101): patchpilot_core::Disk. */
export interface Disk {
  /** "C:" on Windows, the volume name on a Mac. */
  name: string;
  /** The Windows drive's own label ("Samples"), when it has one. */
  label?: string | null;
  total: number;
  free: number;
  /** "plugins" | "presets" | "daw" | "home" | "vault"; others from newer builds are skipped. Left out when the drive holds none of them. */
  holds?: string[];
  measured_at: number;
}

export interface Overview {
  machine: { id: string; name: string; os: Os; scanned_at: number; disks: Disk[] } | null;
  inventory: Inventory | null;
  golden: {
    version: number;
    created_at: number;
    from_this_machine: boolean;
    /** The name the user gave it (decision #148); left out for "Primary Rig". */
    name?: string;
  } | null;
}

export interface ScanReport {
  overview: Overview;
  unchanged: boolean;
  warnings: string[];
}

export interface Progress {
  step: number;
  of: number;
  label: string;
}

export const appVersion = () => invoke<AppVersion>("app_version");

/** Show a file selected in Finder or Explorer. */
export const revealPath = (path: string) => invoke<void>("reveal_path", { path });
/** Open a folder in Finder or Explorer; a file or Mac bundle is only shown selected. */
export const openFolder = (path: string) => invoke<void>("open_folder", { path });
/** The label for revealPath's button on this OS. */
export const SHOW_IN_FOLDER = /Mac/i.test(navigator.userAgent) ? "Show in Finder" : "Show in Explorer";
export const overview = () => invoke<Overview>("overview");
export const scanMachine = (name: string | null) =>
  invoke<ScanReport>("scan_machine", { name });
export const makeGolden = () => invoke<Overview>("make_golden");
/** File a plug-in under `vendor` on every linked machine; an empty vendor puts back the detected one. */
export const setPluginVendor = (id: string, name: string, vendor: string) =>
  invoke<Overview>("set_plugin_vendor", { id, name, vendor });

/** Rename the Primary Rig on every linked machine; an empty name goes back to "Primary Rig" (decision #148). */
export const renamePrimaryRig = (name: string) => invoke<Overview>("rename_primary_rig", { name });

/** What the Primary Rig is called: the user's name for it, or "Primary Rig". */
export function rigName(name?: string | null): string {
  return name?.trim() || "Primary Rig";
}

/** Longest Primary Rig name, as the Rust side keeps it. */
export const MAX_RIG_NAME = 40;
/** Vendor names the catalog knows, for "Set vendor" to suggest. */
export const knownVendors = () => invoke<string[]>("known_vendors");

/** The rescan on the first launch after an update: true when it starts, false when it ends. */
export const updateScanRunning = () => invoke<boolean>("update_scan_running");
export function onUpdateScan(f: (running: boolean) => void): Promise<UnlistenFn> {
  return listen<boolean>("update-scan", (e) => f(e.payload));
}

export function onScanProgress(f: (p: Progress) => void): Promise<UnlistenFn> {
  return listen<Progress>("scan-progress", (e) => f(e.payload));
}

export const FORMAT_LABEL: Record<PluginFormat, string> = {
  vst3: "VST3",
  au: "AU",
  clap: "CLAP",
  aax: "AAX",
  vst2: "VST2",
  jsfx: "JSFX",
};

// Comparison view (#41): src-tauri/src/compare.rs and patchpilot_parity::Comparison.

export type ParityState =
  | "missing"
  | "incomplete"
  | "outdated"
  | "modified"
  | "version_unknown"
  | "newer_than_golden"
  | "extra"
  | "not_applicable"
  | "in_parity";

export type ItemKind = "plugin" | "daw_asset" | "vendor_app" | "license_tool" | "folder" | "config";

export interface MachineCard {
  id: string;
  name: string;
  os: Os;
  scanned_at: number;
  is_this_machine: boolean;
  /** The latest Primary Rig version was made from this machine. */
  golden_source: boolean;
  profile: { id: string; name: string } | null;
  score: number | null;
  /** Things here the Primary Rig lacks or has older (not ignored); a script package or all of ReaPack counts once. */
  suggestions: number;
  /** The same by kind, in display order. */
  suggestion_groups: [SuggestionGroup, number][];
  /** Its drives as last measured there, home folder's first. */
  disks: Disk[];
}

export type SuggestionGroup = "plugins" | "apps" | "scripts" | "templates" | "presets" | "themes" | "configs" | "other";

/** What one suggestion counts as: a script with the rest of its folder, all of ReaPack as one. */
export interface SuggestionUnit {
  group: SuggestionGroup;
  key: string;
  label: string;
}

export const SUGGESTION_GROUP: Record<SuggestionGroup, [one: string, many: string, title: string]> = {
  plugins: ["plug-in", "plug-ins", "Plug-ins"],
  apps: ["app", "apps", "Apps"],
  scripts: ["script", "scripts", "Scripts"],
  templates: ["template", "templates", "Templates"],
  presets: ["preset", "presets", "Presets"],
  themes: ["theme", "themes", "Themes"],
  configs: ["setting", "settings", "Settings"],
  other: ["other thing", "other things", "Other"],
};

/** "3 plug-ins, 12 scripts and 2 templates". */
export function groupSummary(groups: [SuggestionGroup, number][]): string {
  const parts = groups.map(([g, n]) => `${n.toLocaleString()} ${SUGGESTION_GROUP[g][n === 1 ? 0 : 1]}`);
  return parts.length > 1 ? `${parts.slice(0, -1).join(", ")} and ${parts[parts.length - 1]}` : (parts[0] ?? "");
}

export interface MachinesView {
  golden_version: number | null;
  /** The name the user gave the Primary Rig (decision #148); left out for "Primary Rig". */
  golden_name?: string;
  machines: MachineCard[];
}

export interface ItemSide {
  format: PluginFormat | null;
  platform: Os;
  version: string | null;
  /** Bytes, for preset folders. */
  size: number | null;
  /** Where a preset folder lives, e.g. "Documents\\Kilohearts". */
  location: string | null;
}

export interface ComparisonRow {
  product_id: string;
  name: string;
  vendor: string;
  kind: ItemKind;
  state: ParityState;
  golden_version: string | null;
  machine_version: string | null;
  missing_formats: PluginFormat[];
  confidence: Confidence;
  needed_by_templates: boolean;
  golden_items: ItemSide[];
  machine_items: ItemSide[];
  /** Other files this one needs beside it to work (decision #62): paths below its root. */
  works_with: string[];
  /** Those of `works_with` the machine has no copy of. */
  works_with_missing: string[];
}

export interface Reason {
  text: string;
  products: string[];
  points: number;
}

export interface TemplateReadiness {
  product_id: string;
  /** Path below its app's folder, e.g. `TrackTemplates/Vocals/Lead Vocal.RTrackTemplate`. */
  name: string;
  /** Full path on its machine, when known. */
  path: string | null;
  missing: string[];
}

export interface Comparison {
  score: number;
  reasons: Reason[];
  rows: ComparisonRow[];
  templates: TemplateReadiness[];
  unresolved: number;
}

export interface MachineComparison {
  machine: MachineCard;
  golden_version: number;
  comparison: Comparison;
  /** Product IDs of rows that could go into the Primary Rig, not ignored. */
  suggested: string[];
  /** What each of `suggested` counts as, by product ID. */
  suggestion_units: Record<string, SuggestionUnit>;
  /** Product IDs of rows that would be suggested but were ignored. */
  suggested_ignored: string[];
  /** What the user ignored on this machine, left out of the comparison. */
  ignores: IgnoreView[];
}

export type Phase = "foundation" | "vendor_handoff" | "manual";

export interface Step {
  number: number;
  phase: Phase;
  title: string;
  details: string[];
  products: string[];
  after: number[];
  /** Vendor app this step uses (e.g. "native-access"), so it can be opened. */
  app: string | null;
  /** The vendor's website, for plug-ins from the vendor's own downloads. */
  link: string | null;
  /** No known vendor: each plug-in is best found by searching for it. */
  search: boolean;
}

export const machines = () => invoke<MachinesView>("machines");
/** Forget another machine and its scans here; it comes back only if it scans again (decision #100). */
export const removeMachine = (id: string) => invoke<void>("remove_machine", { id });
export const compareMachine = (id: string) => invoke<MachineComparison>("compare_machine", { id });
export const planMachine = (id: string) => invoke<{ steps: Step[] }>("plan_machine", { id });
/** Get Up To Speed with each step ticked off once a rescan shows it done. */
export const planProgress = (id: string) => invoke<SetupProgress>("plan_progress", { id });
export const planTick = (id: string, key: string, done: boolean) =>
  invoke<SetupProgress>("plan_tick", { id, key, done });
/** "Propose to Primary Rig": a new Primary Rig version taking these products from the machine. Returns the version. */
export const addToGolden = (machine: string, products: string[]) =>
  invoke<number>("add_to_golden", { machine, products });
/** The machine's whole latest scan becomes the next Primary Rig version. */
export const updateGoldenFrom = (machine: string) => invoke<number>("update_golden_from", { machine });
/** Stop suggesting this version of the product, on every linked machine. */
export const ignoreSuggestions = (items: { product: string; version: string | null }[]) =>
  invoke<void>("ignore_suggestions", { items });
/** Suggest these versions again, on every linked machine. */
export const unignoreSuggestions = (items: { product: string; version: string | null }[]) =>
  invoke<void>("unignore_suggestions", { items });

// Ignore (decision #66): src-tauri/src/compare.rs and patchpilot_local::ignore.

/** What an ignore hides: a product, a path (`ROOT/rel`, `**` for a folder) or a vendor. */
export type Matcher = { product: string } | { path_glob: string } | { vendor: string };

export interface IgnoreView {
  key: string;
  label: string;
  /** Applies on every linked machine, not just this one. */
  every_machine: boolean;
  /** Primary Rig products it leaves out. */
  hidden: number;
  /** Files it keeps out of Bring over (Bring over's list only). */
  files: number;
}

/**
 * Stop asking for what `rules` match on a machine (this one when null), or on every
 * linked machine: it drops out of the score, Get Up To Speed and Bring over.
 */
export const ignoreItems = (machine: string | null, label: string, rules: Matcher[], everyMachine = false) =>
  invoke<void>("ignore_items", { machine, label, rules, everyMachine });
/** Ask for it again. */
export const unignore = (machine: string | null, key: string) => invoke<void>("unignore", { machine, key });
export const ignoreList = (machine: string | null) => invoke<IgnoreView[]>("ignore_list", { machine });

/** ReaPack repositories and packages (patchpilot_parity::reapack), which can number in the thousands. */
export const isReapack = (productId: string) =>
  productId.startsWith("reapack/") || productId.startsWith("reapack-repo/");
export const importBundle = (path: string) => invoke<{ lines: string[] }>("import_bundle", { path });

// Bring over (decision #47); mirrors src-tauri/src/bring.rs and patchpilot_local::bring.

export interface FileToBring {
  /** Group heading: "Reaper". */
  app: string;
  /** "Track template", "FX chain", "Script", "Theme", ... */
  kind: string;
  root: string;
  /** `/`-separated path below the root. */
  rel: string;
  hash: string;
  size: number | null;
  /** This machine has a different copy, backed up before it is replaced. */
  replaces: boolean;
  /** This machine's different copy was saved after this one (or either time is unknown). */
  newer_here: boolean;
  too_large: boolean;
  /** Its product, to match it with comparison rows. */
  product_id: string | null;
  /** Keys (`root/rel`) of other listed files it needs beside it to work; they come with it (decision #62). */
  needs: string[];
  /** It, or a file it needs, can't travel, so it isn't brought over. */
  incomplete: boolean;
}

export interface BringView {
  linked: boolean;
  /** There is a Primary Rig (or the machine asked for) to bring from. */
  has_source: boolean;
  files: FileToBring[];
  /** The cloud folder big files come through ("Dropbox"), if one is picked here. */
  cloud: string | null;
  /** Left out because the user ignored them here. */
  ignored: FileToBring[];
  /** The ignores behind `ignored`. */
  ignores: IgnoreView[];
  /** This machine is the Primary Rig's own (and nothing was asked `from` another). */
  primary_here: boolean;
  /** On the Primary machine: files changed here after the Primary Rig saved them (decision #126). */
  changed_here: FileToBring[];
  /** The latest Primary Rig version. */
  golden_version: number | null;
}

export interface BringResult {
  written: number;
  /** Replaced files, saved first so History can undo the bring-over. */
  backed_up: number;
  /** Already the same here, so nothing was written. */
  same: number;
  /** Files that came because a chosen file needs them. */
  companions: number;
  unavailable: string[];
  /** Too big for the link: asked for through the cloud folder instead. */
  requested: string[];
  /** Left behind because a file they need didn't arrive. */
  held_back: string[];
  /** Asked for but not among the files to bring, each with why. */
  skipped: SkippedFile[];
}
/** here: already on this machine; not_in_source: the machine they'd come from lacks it too; hidden: ignored on this machine. */
export interface SkippedFile {
  rel: string;
  why: "here" | "not_in_source" | "hidden";
}

export const fileKey = (f: FileToBring) => `${f.root}/${f.rel}`;
/** What this machine could bring over from the Primary Rig, or `from` another linked machine. */
export const filesToBring = (from?: string) => invoke<BringView>("files_to_bring", { from: from ?? null });
/** Bring these files and every file they need; from the Primary Rig unless `from` names a linked machine. */
export const bringFiles = (keys: string[], from?: string) =>
  invoke<BringResult>("bring_files", { keys, from: from ?? null });
/** On the Primary machine: put this machine's copies of these changed files into a new Primary Rig version. */
export const keepChangesInGolden = (keys: string[]) => invoke<number>("keep_changes_in_golden", { keys });

// Big-file hand-off (decision #64); mirrors src-tauri/src/transfer.rs and patchpilot_local::transfer.

export interface CloudFolder {
  /** dropbox, onedrive, google-drive, icloud, box, pcloud, sync, mega, other */
  id: string;
  name: string;
  path: string;
}

export interface TransferSettings {
  /** A CloudFolder id, or "custom"; null until picked. */
  service: string | null;
  folder: string | null;
}

export interface Sendable {
  root: string;
  rel: string;
  size: number;
  /** Linked machines that need it, by name. */
  machines: string[];
  /** Already in the cloud folder, waiting to be picked up. */
  sent: boolean;
}

export interface ReceiveReport {
  placed: number;
  waiting: number;
  cleaned: number;
  /** Why arrived files weren't placed: their drive is too full. */
  no_room: string | null;
}

export interface TransferView {
  clouds: CloudFolder[];
  settings: TransferSettings;
  /** The transfers folder in use, if the folder picked is there. */
  dir: string | null;
  sendable: Sendable[];
  /** Big files this machine needs. */
  needed: number;
  /** Big files this machine asked for that haven't arrived yet. */
  requested: number;
  last: ReceiveReport;
  /** Files not sent yet go on their own, so there's nothing to press (decision #128). */
  auto_send: boolean;
}

export const transferView = () => invoke<TransferView>("transfer_view");
export const setTransferFolder = (service: string | null, folder: string | null) =>
  invoke<TransferView>("set_transfer_folder", { service, folder });
export const sendBigFiles = () => invoke<number>("send_big_files");
export const onTransfersChanged = (f: () => void): Promise<UnlistenFn> => listen("transfers-changed", f);

// Back up everything (decision #67); mirrors src-tauri/src/backup.rs and patchpilot_local::backup.

export interface BackupSettings {
  /** A CloudFolder id, or "custom"; null until picked. */
  service: string | null;
  folder: string | null;
  /** Back up after every scan that finds a change. */
  auto: boolean;
  /** Keep files in sync with linked machines (decision #70); backs up after every change too. */
  keep_in_sync: boolean;
}

export interface BackupInfo {
  /** "2026-10-26 02.48.38" (UTC); names the backup. */
  stamp: string;
  made_at: number;
  files: number;
  bytes: number;
}

/** One machine's backups, newest first. */
export interface BackupSet {
  /** The machine's folder name in the backup. */
  folder: string;
  machine_id: string;
  machine_name: string;
  os: "windows" | "macos";
  backups: BackupInfo[];
}

/** A file left out of a backup, and why. */
export interface SkippedFile {
  name: string;
  /** Where it is on this machine. */
  path: string;
  /** Its size, when it was too big to back up. */
  too_big: number | null;
  /** Why it couldn't be read, otherwise. */
  error: string | null;
}

export interface BackupReport {
  copied: number;
  /** Earlier copies moved to Versions. */
  versioned: number;
  files: number;
  skipped: SkippedFile[];
  stamp: string | null;
  /** Nothing changed since the last backup. */
  unchanged: boolean;
}

export interface BackupView {
  clouds: CloudFolder[];
  settings: BackupSettings;
  /** The backup folder in use, if the folder picked is there. */
  dir: string | null;
  /** Machines to update before backups move into the one Patch Pilot folder (decision #130). */
  one_folder_waiting: string[];
  /** "owner/name" while backups and syncing go through a GitHub repo (decision #73). */
  github: string | null;
  /** How far a long GitHub sync has got, while one runs. */
  github_progress: GitHubProgress | null;
  /** Why the last GitHub sync didn't finish; it tries again on its own. */
  github_error: string | null;
  /** Linked machines on the home network, while syncing over it (decision #94). */
  lan: LanView | null;
  /** The big-file folder, offered first when picking. */
  transfer_folder: string | null;
  /** This machine's backups first. */
  sets: BackupSet[];
  this_machine: string | null;
  last: BackupReport | null;
  /** What went wrong with the last automatic backup. */
  error: string | null;
  running: boolean;
}

export interface RestoreView {
  machine_name: string;
  stamp: string;
  files: FileToBring[];
}

/** Same fields as a bring-over's result. */
export type RestoreReport = Omit<BringResult, "skipped">;

export const backupView = () => invoke<BackupView>("backup_view");
export const setBackupFolder = (service: string | null, folder: string | null) =>
  invoke<BackupView>("set_backup_folder", { service, folder });
export const setBackupAuto = (on: boolean) => invoke<BackupView>("set_backup_auto", { on });
export const backUpNow = () => invoke<BackupReport>("back_up_now");
export const backupRestoreList = (folder: string, stamp: string) =>
  invoke<RestoreView>("backup_restore_list", { folder, stamp });
export const restoreBackup = (folder: string, stamp: string, keys: string[]) =>
  invoke<RestoreReport>("restore_backup", { folder, stamp, keys });
export const onBackupChanged = (f: () => void): Promise<UnlistenFn> => listen("backup-changed", f);

// Advanced: sync with GitHub (decision #73); mirrors src-tauri/src/github.rs and patchpilot_local::github.

export interface GitHubReport {
  /** Files from other machines brought in, or taken out. */
  pulled: number;
  /** This machine's files sent. */
  pushed: number;
  too_big: string[];
  unsafe_paths: string[];
}

/** "Uploading 3,200 of 15,456 files". */
export interface GitHubProgress {
  /** Sending this machine's files; otherwise bringing others' in. */
  uploading: boolean;
  done: number;
  total: number;
}

export interface GitHubView {
  /** Signing in opens GitHub with a code; otherwise it takes a pasted token. */
  device_sign_in: boolean;
  login: string | null;
  /** "owner/name" of the repo picked. */
  repo: string | null;
  /** Backups and syncing go through the repo now. */
  in_use: boolean;
  synced_at: number | null;
  /** A sign-in waiting for this code to be entered on GitHub. */
  device: { user_code: string; verification_uri: string } | null;
  error: string | null;
  last: GitHubReport | null;
  progress: GitHubProgress | null;
  default_repo: string;
}

export const githubView = () => invoke<GitHubView>("github_view");
export const githubSignIn = () => invoke<GitHubView>("github_sign_in");
export const githubCancelSignIn = () => invoke<GitHubView>("github_cancel_sign_in");
export const githubUseToken = (token: string) => invoke<GitHubView>("github_use_token", { token });
export const githubUseRepo = (name: string) => invoke<GitHubView>("github_use_repo", { name });
export const githubSignOut = () => invoke<GitHubView>("github_sign_out");
export const githubOpen = (page: "device" | "token" | "repo") => invoke<void>("github_open", { page });
export const onGitHubChanged = (f: () => void): Promise<UnlistenFn> => listen("github-changed", f);
/** A long sync's progress, then null when it ends. */
export const onGitHubProgress = (f: (p: GitHubProgress | null) => void): Promise<UnlistenFn> =>
  listen<GitHubProgress | null>("github-progress", (e) => f(e.payload));

// Sync over the home network (decision #94); mirrors src-tauri/src/lan.rs and patchpilot_local::lan.

export interface LanProgress {
  /** The machine files are coming from. */
  from: string;
  done: number;
  total: number;
}

export interface LanPeer {
  machine_name: string;
  seen_at: number;
  /** Heard from in the last 45 s. */
  here: boolean;
}

/** Why a linked machine can't be found (decision #123); mirrors patchpilot_local::lan_diagnosis::Cause. */
export type LanCause =
  | { kind: "other_version" }
  | { kind: "no_lan" }
  | { kind: "vpn"; adapter?: string }
  | { kind: "virtual_adapter"; name: string }
  | { kind: "vpn_blocks"; adapter?: string }
  | { kind: "local_network_denied" }
  | { kind: "public_network" }
  | { kind: "other_rig" }
  | { kind: "vpn_on"; adapter?: string };

/** Why one machine can't be found, from its own report over the relay; mirrors patchpilot_local::lan_diagnosis::Why. */
export type LanWhy =
  | { kind: "off" }
  | { kind: "cant_listen" }
  | { kind: "quiet"; since: number }
  | { kind: "their_vpn" }
  | { kind: "their_virtual"; name: string }
  | { kind: "their_vpn_on" }
  | { kind: "one_way" }
  | { kind: "other_network" }
  | { kind: "blocked" };

/** Who's on this network, who's missing and why; mirrors patchpilot_local::lan_diagnosis::Diagnosis. */
export interface LanDiagnosis {
  /** Linked machines on this network now, by name. */
  here: string[];
  /** Linked machines not on this network now; `seen_at` if heard since launch, `why` from its own report. */
  missing: { name: string; seen_at?: number; why?: LanWhy }[];
  /** Still in the first 30 s: "Looking for…", not "Can't find…". */
  looking: boolean;
  cause?: LanCause;
  /** Machines heard here that say they don't hear this one, by name. */
  deaf?: string[];
  /** Why they can't hear this machine, when this machine can tell. */
  deaf_cause?: LanCause;
}

export interface LanView {
  /** Linked machines heard on this network, most recent first. */
  peers: LanPeer[];
  error: string | null;
  progress: LanProgress | null;
  last: { at: number; report: { machines: string[]; copied: number; removed: number } } | null;
  diagnosis: LanDiagnosis;
}

export const lanUse = () => invoke<void>("lan_use");
export const onLanProgress = (f: (p: LanProgress | null) => void): Promise<UnlistenFn> =>
  listen<LanProgress | null>("lan-progress", (e) => f(e.payload));

// Keep files in sync (decision #70); mirrors src-tauri/src/autosync.rs and patchpilot_local::autosync.

/** A file changed here and on another machine since they were last in sync. */
export interface SyncConflict {
  app: string;
  kind: string;
  root: string;
  rel: string;
  machine_id: string;
  machine_name: string;
  theirs: string;
  changed_at: number;
}

export interface SyncPlaced {
  machine_name: string;
  app: string;
  files: number;
  /** New here, rather than a newer copy. */
  new: number;
  /** Renamed or moved here, as they were on that machine. */
  renamed: number;
  /** What the files written are ("Collection names"), each once. */
  kinds: string[];
  /** Of `files`, those also changed here, where the other copy won (decision #128). */
  settled: number;
  restore_point: number | null;
}

/** A file changed here and on another machine that settled itself (decision #128). */
export interface SyncSettled {
  app: string;
  kind: string;
  root: string;
  rel: string;
  /** The other machine. */
  machine_name: string;
  /** This machine's copy was kept; false when the other's replaced it here. */
  kept_here: boolean;
  at: number;
}

/** How a file changed on two machines is settled. Mirrors `BothChanged` in `crates/local/src/app_prefs.rs`. */
export type BothChanged = "newest" | "primary" | "ask";

export interface SyncReport {
  placed: SyncPlaced[];
  new_conflicts: number;
  /** Why files are waiting, e.g. "Ableton Live is open". */
  waiting: string[];
  /** Files the cloud app hasn't downloaded yet. */
  downloading: number;
  /** Each other machine's latest backup, as this machine sees it. */
  sources: SyncSource[];
  looked_at: number;
  /** Live Places on linked machines whose folder isn't on this one (yet), by name. */
  missing_places: string[];
  /** Files changed on two machines that settled themselves this time. */
  settled: number;
  /** Files changed on two machines waiting for the other one's update to settle. */
  undecided: number;
}

export interface SyncSource {
  machine_id: string;
  machine_name: string;
  made_at: number;
  /** Files in it that sync (every one but the Installer Vault's index). */
  files: number;
  same: number;
  placed: number;
  /** Renamed or moved here this time, as they were there. */
  renamed: number;
  to_choose: number;
  /** Changed on both machines, waiting for that machine's update to say which copy is newer. */
  undecided: number;
  downloading: number;
  /** False for a machine not linked to this one: its backup is left alone. */
  linked: boolean;
  /** Its latest backup isn't signed with the rig key although it should be, so it was left alone (decision #118). */
  unsigned?: boolean;
}

/** The last look that brought anything over. */
export interface SyncRecent {
  at: number;
  /** "1 Ableton file (Collection names) from Studio PC". */
  what: string;
}

export interface SyncView {
  on: boolean;
  folder_ready: boolean;
  /** Other machines linked to this one. */
  linked: number;
  conflicts: SyncConflict[];
  rule: BothChanged;
  /** Files that settled themselves, newest first (the last 100). */
  settled: SyncSettled[];
  /** How many did, of the last 500. */
  settled_count: number;
  last: SyncReport | null;
  recent: SyncRecent | null;
  error: string | null;
}

export const syncView = () => invoke<SyncView>("sync_view");
export const syncLookNow = () => invoke<SyncView>("sync_look_now");
/** One kind of file or setting and whether it syncs on this machine (decision #80). */
export interface SyncKind {
  id: string;
  /** "Reaper", "Ableton Live" or "Plug-ins". */
  app: string;
  label: string;
  on: boolean;
}
export const syncPrefsView = () => invoke<SyncKind[]>("sync_prefs_view");
export const setSyncKind = (id: string, on: boolean) => invoke<SyncKind[]>("set_sync_kind", { id, on });
/** Reaper shortcuts on a Mac (decision #81): the setting and what it moves. */
export interface MacKeysView {
  on: boolean;
  /** This machine is a Mac, so the setting applies here. */
  here: boolean;
  /** Waiting for Reaper to close to move them. */
  waiting: boolean;
  shortcuts: {
    /** ["Cmd+H", "Control+H", count]. */
    moved: [string, string, number][];
    /** Keys a Mac keyboard doesn't have: ["Insert", count]. */
    missing: [string, number][];
  };
}
export const macKeysView = () => invoke<MacKeysView>("mac_keys_view");
export const setMacKeys = (on: boolean) => invoke<MacKeysView>("set_mac_keys", { on });
export const setKeepInSync = (on: boolean) => invoke<SyncView>("set_keep_in_sync", { on });
export const settleConflict = (c: SyncConflict, theirs: boolean) =>
  invoke<SyncView>("settle_conflict", { root: c.root, rel: c.rel, machineId: c.machine_id, theirs });
export const onSyncChanged = (f: () => void): Promise<UnlistenFn> => listen("sync-changed", f);

/** What each plug-in format is, for hover hints. */
export const FORMAT_HINT: Record<PluginFormat, string> = {
  vst3: "VST3: today's standard plug-in format, used by most DAWs on Windows and Mac.",
  au: "AU (Audio Units): Apple's plug-in format. Mac only; Logic needs it, and Ableton and Reaper can use it.",
  clap: "CLAP: a newer open plug-in format. Reaper and Bitwig load it.",
  aax: "AAX: the plug-in format Pro Tools uses.",
  vst2: "VST2: the older VST format. Many plug-ins still ship it, and Reaper and Ableton still load it.",
  jsfx: "JSFX: Reaper's own small effects, written as scripts. They only work in Reaper.",
};

export const STATE_LABEL: Record<ParityState, string> = {
  missing: "Missing",
  incomplete: "Incomplete",
  outdated: "Outdated",
  modified: "Modified",
  version_unknown: "Version unclear",
  newer_than_golden: "Newer than Primary",
  extra: "Not in Primary",
  not_applicable: "Not for this OS",
  in_parity: "In parity",
};

/** What each group in Compare means, in a sentence or two, for its hover hint. */
export const STATE_HINT: Record<ParityState, string> = {
  missing: "The Primary Rig has this, but it wasn't found on this machine. Install it or bring it over, or Ignore it if this machine doesn't need it. Lowers the score.",
  incomplete:
    "Installed, but not in every plug-in format the Primary Rig has (for example VST3 is here but AAX isn't). Lowers the score.",
  outdated: "An older version than the Primary Rig's. Update it to match. Lowers the score.",
  modified:
    "Same file, different contents: it was edited on one machine and not the other. Bring over the Primary Rig's copy, or keep this one.",
  version_unknown:
    "The two version numbers are different, but Patch Pilot can't tell which is newer. Worth a look by eye.",
  newer_than_golden:
    "This machine has a newer version than the Primary Rig. Nothing to fix here; the Primary Rig is the one that's behind.",
  extra:
    "On this machine but not in the Primary Rig: something only this machine has. Nothing is wrong and the score isn't lowered. It can be suggested for the Primary Rig.",
  not_applicable:
    "The Primary Rig has this only in a form that doesn't exist for this machine's operating system (for example Audio Units on Windows). Not counted.",
  in_parity: "Matches the Primary Rig: same item, same version, same contents.",
};

export const PHASE_LABEL: Record<Phase, string> = {
  foundation: "Foundation",
  vendor_handoff: "Vendor apps",
  manual: "Manual steps",
};

/** Shows the main window (from the tray popover), optionally on one machine's comparison or plan. */
export const openMainWindow = (machine: string | null = null, plan = false) =>
  invoke<void>("open_main_window", { machine, plan });

// Live sync (src-tauri/src/sync.rs, decision #38).

export interface SyncStatus {
  linked: boolean;
  online: boolean;
  error: string | null;
}

export const syncStatus = () => invoke<SyncStatus>("sync_status");
/** Shows a code for another machine to type. `link-finished` fires when it has joined. */
export const linkStart = () => invoke<string>("link_start");
export const linkJoin = (code: string) => invoke<void>("link_join", { code });
export const unlink = () => invoke<void>("unlink");
export const onSyncStatus = (f: (s: SyncStatus) => void): Promise<UnlistenFn> =>
  listen<SyncStatus>("sync-status", (e) => f(e.payload));
export const onLinkFinished = (f: (r: { ok: boolean; error: string | null }) => void): Promise<UnlistenFn> =>
  listen<{ ok: boolean; error: string | null }>("link-finished", (e) => f(e.payload));

// Update alerts (decision #47): a newer version on another machine, in the
// Primary Rig, or in the plug-in catalog.
export type UpdateSource =
  | { kind: "machine"; name: string }
  | { kind: "golden"; version: number }
  | { kind: "catalog"; released: string | null };

export interface UpdateAlert {
  id: string;
  vendor: string;
  name: string;
  formats: PluginFormat[];
  installed: string;
  latest: string;
  source: UpdateSource;
  website: string | null;
}

export interface UpdatesView {
  alerts: UpdateAlert[];
  catalog_updated: string;
}

export const updates = () => invoke<UpdatesView>("updates");

export function sourceLabel(s: UpdateSource): string {
  switch (s.kind) {
    case "machine":
      return `on ${s.name}`;
    case "golden":
      return `in Primary Rig v${s.version}`;
    case "catalog":
      return s.released ? `released ${s.released}` : "latest release";
  }
}


// Installer Vault and vendor apps (src-tauri/src/vault.rs).

export type Arch = "x86_64" | "aarch64" | "universal";

export interface Product {
  canonical_id: string;
  vendor: string;
  name: string;
}

export interface VaultEntry {
  id: string;
  hash: string;
  size: number;
  file: string;
  vendor: string;
  product: string;
  product_id?: string;
  version?: string;
  os?: Os;
  arch?: Arch;
  source_name: string;
  signer?: string;
  added_at: number;
  fits_here: boolean;
  missing: boolean;
}

export interface InboxItem {
  path: string;
  file_name: string;
  size: number;
  modified: number;
  guess: { name: string; version: string | null; os: Os | null; arch: Arch | null };
  product: Product | null;
}

export interface VaultView {
  root: string | null;
  suggested_root: string | null;
  downloads: string | null;
  entries: VaultEntry[];
  inbox: InboxItem[];
  skipped: InboxItem[];
  products: Product[];
  problem: string | null;
}

export interface NewEntry {
  vendor: string;
  product: string;
  product_id: string | null;
  version: string | null;
  os: Os | null;
  arch: Arch | null;
}

export interface VaultMatch {
  product_id: string;
  entry_id: string;
  file_name: string;
  version: string | null;
}

export interface VendorApp {
  id: string;
  name: string;
  installed: boolean;
  can_open: boolean;
  download_url: string;
}

export const vaultStatus = () => invoke<VaultView>("vault_status");
export const vaultSetRoot = (path: string) => invoke<VaultView>("vault_set_root", { path });
export const vaultAdd = (path: string, meta: NewEntry) =>
  invoke<{ entry: VaultEntry; already: boolean; signer_warning: string | null }>("vault_add", { path, meta });
export const vaultInspect = (paths: string[]) => invoke<InboxItem[]>("vault_inspect", { paths });
/** Skip downloads (not for the vault), or with `skip` false bring them back. */
export const vaultSkip = (paths: string[], skip = true) => invoke<void>("vault_skip", { paths, skip });
/** Undo an add: deletes the vault's copy only. */
export const vaultRemove = (entryId: string) => invoke<void>("vault_remove", { entryId });
export const vaultMatches = (products: string[]) => invoke<VaultMatch[]>("vault_matches", { products });
export const vaultRun = (entryId: string) => invoke<void>("vault_run", { entryId });
export const vaultReveal = (entryId: string | null = null) => invoke<void>("vault_reveal", { entryId });
export const vendorApps = () => invoke<VendorApp[]>("vendor_apps");
export const openVendorApp = (id: string) => invoke<"app" | "download_page">("open_vendor_app", { id });
/** Open an https:// page (a vendor's website, a web search) in the browser. */
export const openWebPage = (url: string) => invoke<void>("open_web_page", { url });
export const onVaultChanged = (f: () => void): Promise<UnlistenFn> => listen("vault-changed", () => f());

// New-machine setup (src-tauri/src/setup.rs, patchpilot_parity::SetupProgress).

export type StepStatus = "todo" | "partly" | "done" | "skipped";

export interface SetupStep {
  /** `step:<n>` or `check:<name>`, stable for the whole setup. */
  key: string;
  number: number | null;
  group: string;
  title: string;
  /** Vendor app or licensing tool adapter ID, for an Open button. */
  app: string | null;
  /** The vendor's website, for plug-ins from the vendor's own downloads. */
  link: string | null;
  /** No known vendor: each open line gets a web search link. */
  search: boolean;
  status: StepStatus;
  /** Ticked by Patch Pilot after a rescan; false for final checks the user ticks. */
  automatic: boolean;
  open: string[];
  finished: string[];
  open_products: string[];
  /** Per open product: "install" (not here in any format) or "update" (here, older). */
  open_needs: ("install" | "update")[];
  after: number[];
}

/** A plug-in here in other formats than the Primary Rig's; it counts as installed. */
export interface OtherFormats {
  product_id: string;
  name: string;
  /** Formats here, e.g. ["VST3"]. */
  here: string[];
  /** The Primary Rig's formats this machine lacks, e.g. ["VST2"]. */
  missing: string[];
}

export interface SetupProgress {
  steps: SetupStep[];
  done: number;
  total: number;
  score_before: number;
  score_now: number;
  templates: TemplateReadiness[];
  templates_ready: number;
  complete: boolean;
  other_formats: OtherFormats[];
}

export interface SetupView {
  offer: boolean;
  profiles: { id: string; name: string }[];
  profile_id: string | null;
  active: {
    machine: string;
    profile: string | null;
    golden_version: number;
    started_at: number;
    finished_at: number | null;
    progress: SetupProgress;
  } | null;
}

export const setupView = () => invoke<SetupView>("setup_view");
export const setupStart = (profileId: string | null) => invoke<SetupView>("setup_start", { profileId });
export const setupTick = (key: string, done: boolean) => invoke<SetupView>("setup_tick", { key, done });
export const setupFinish = () => invoke<SetupView>("setup_finish");
export const setupClose = () => invoke<SetupView>("setup_close");
export const setupReportText = () => invoke<string>("setup_report_text");
/** Saves the report to Downloads and returns its path. */
export const setupSaveReport = () => invoke<string>("setup_save_report");

// Reaper extras (decision #52): ReaPack restore and folder settings.
export interface ReaPackRemote {
  name: string;
  url: string;
  enabled: boolean;
}
export interface ReaPackPackage {
  remote: string;
  category: string;
  package: string;
  desc: string;
  version: string;
  kind: number;
}
export type FolderSetting = { type: "key"; key: string } | { type: "explorer"; label: string };
export interface FolderFix {
  setting: FolderSetting;
  name: string;
  golden: string;
  current: string | null;
  proposed: string | null;
}
export interface ReaperExtras {
  reaper_found: boolean;
  reapack_installed: boolean;
  reapack: { missing_remotes: ReaPackRemote[]; missing_packages: ReaPackPackage[] };
  folders: FolderFix[];
}
export const reaperExtras = () => invoke<ReaperExtras | null>("reaper_extras");
export const restoreReapack = () => invoke<ReaperExtras | null>("restore_reapack");
export const fixReaperFolders = () => invoke<ReaperExtras | null>("fix_reaper_folders");

// Reaper extensions (decision #104): patchpilot_local::reaper_ext::ExtensionCheck.
export type ExtensionStatus =
  | "blocked"
  | "in_subfolder"
  | "wrong_cpu"
  | "wrong_os"
  | "damaged"
  | "missing"
  | "two_copies"
  | "ok";
export type ExtensionFixAction = "unblock" | "move_up" | "remove";
export interface ExtensionState {
  product_id: string;
  name: string;
  status: ExtensionStatus;
  /** Below UserPlugins. */
  file: string | null;
  detail: string;
  fix: { action: ExtensionFixAction; file: string } | null;
  download: { page: string; file: string | null; reapack: boolean } | null;
  /** Scripts that call it, below Reaper's resource folder. */
  needed_by: string[];
}
export interface ExtensionCheck {
  /** UserPlugins on this machine. */
  folder: string;
  reaper_cpu: "x86" | "x86_64" | "arm64";
  extensions: ExtensionState[];
}
export const reaperExtensions = () => invoke<ExtensionCheck | null>("reaper_extensions");
export const fixReaperExtension = (file: string, action: ExtensionFixAction) =>
  invoke<ExtensionCheck | null>("fix_reaper_extension", { file, action });

// Reaper's startup action (decision #108): patchpilot_local::reaper_startup::StartupCheck.
export type StartupActionKind = "native" | "custom" | "script" | "extension" | "missing";
export interface StartupAction {
  /** As SWS keeps it: `_8f3c…` or `40044`. */
  id: string;
  /** As the Action list shows it: "Custom: JMD_Startup". */
  name: string | null;
  kind: StartupActionKind;
  /** Scripts it runs, below Reaper's resource folder. */
  scripts: string[];
}
export interface StartupCheck {
  status: "ok" | "not_set" | "different" | "not_found";
  here: StartupAction | null;
  /** The Primary Rig's, when this machine's key map has it too. */
  primary: StartupAction | null;
  /** The Primary Rig has one this machine's key map doesn't: it comes with the key map. */
  primary_unknown: boolean;
  missing_scripts: string[];
  /** Those of them the Primary Rig has, so Bring over can fetch them. */
  bringable_scripts: string[];
  /** Those of them the Primary Rig has but this machine hides (Ignore). */
  hidden_scripts: string[];
  /** Why they can't be put in place here: a folder on the way is a broken link or a file. */
  blocked: string | null;
  /** A linked machine that has missing scripts the Primary Rig lacks, to copy them from. */
  elsewhere: { machine_id: string; machine_name: string; scripts: string[] } | null;
  /** The Primary Rig's `Scripts/__startup.lua` is missing here or differs. */
  startup_script_differs: boolean;
  /** There is a Primary Rig to bring files from (and this isn't it). */
  has_primary: boolean;
}
export const reaperStartup = () => invoke<StartupCheck | null>("reaper_startup");
/** A folder Patch Pilot puts files in that links to a place that no longer exists (decision #151). */
export interface DeadLink {
  app: string;
  path: string;
  target: string;
}
export const deadLinks = () => invoke<DeadLink[]>("dead_links");
/** Replace these dead links with empty folders, then rescan. Returns how many were replaced. */
export const fixDeadLinks = (paths: string[]) => invoke<number>("fix_dead_links", { paths });
/** SWS's settings file, of which only the startup action is shared. */
export const SWS_INI = "S&M.ini";
/** How a Reaper file is named in a list: its file name, or for `S&M.ini` what it holds. */
export const reaperFileLabel = (rel: string) =>
  rel === SWS_INI ? "Startup action (S&M.ini)" : rel.slice(rel.lastIndexOf("/") + 1);

// Rig Report (src-tauri/src/report.rs and patchpilot_parity::ReportOptions).

export interface ReportOptions {
  title: string;
  date: string;
  plugins: boolean;
  versions: boolean;
  apps: boolean;
  parity: boolean;
}

export const rigReportPreview = (options: ReportOptions) =>
  invoke<{ html: string; markdown: string }>("rig_report_preview", { options });
/** Markdown when `path` ends in .md, otherwise the web page. */
export const saveRigReport = (path: string, options: ReportOptions) =>
  invoke<void>("save_rig_report", { path, options });

// History (decision #45): src-tauri/src/history.rs and patchpilot_parity::ProductChange.

export type Change = "added" | "removed" | "updated" | "downgraded";

export interface ProductChange {
  product_id: string;
  name: string;
  vendor: string;
  change: Change;
  from: string | null;
  to: string | null;
}

export interface FileLine {
  name: string;
  /** The last two folders, e.g. "REAPER/TrackTemplates". */
  folder: string;
  path: string;
}

export interface FilePreview extends FileLine {
  /** Put back; false means the change created it, so it's removed. */
  restore: boolean;
  changed_since: boolean;
  missing_backup: boolean;
}

export type HistoryEntry =
  | {
      type: "scan";
      snapshot_id: number;
      at: number;
      first: boolean;
      latest: boolean;
      plugins: number;
      changes: ProductChange[];
    }
  | {
      type: "primary";
      version: number;
      at: number;
      note: string | null;
      latest: boolean;
      /** Plug-ins changed since the version before. */
      changes: ProductChange[];
    }
  | { type: "files"; id: number; at: number; label: string; undo: boolean; undone: boolean; files: FileLine[] };

export interface HistoryView {
  entries: HistoryEntry[];
}

export interface GoBackPlan {
  at: number;
  files: FilePreview[];
  /** From now to then: added = reinstall, removed = uninstall. */
  plugins: ProductChange[];
}

export const history = () => invoke<HistoryView>("history");
export const undoPreview = (id: number) => invoke<FilePreview[]>("undo_preview", { id });
export const undoChange = (id: number) => invoke<HistoryView>("undo_change", { id });
export const goBackPlan = (snapshotId: number) => invoke<GoBackPlan>("go_back_plan", { snapshotId });
export const goBack = (snapshotId: number) => invoke<HistoryView>("go_back", { snapshotId });
/** An earlier Primary Rig version becomes the next one again (decision #146). */
export const restorePrimaryVersion = (version: number) => invoke<HistoryView>("use_primary_version", { version });

// Duplicate presets (decision #66); mirrors patchpilot_local::duplicates.

/** Where a copy lives, best place to keep first. */
export type PlaceKind = "standard" | "daw" | "personal" | "loose";

export interface DuplicateCopy {
  path: string;
  /** "Serum presets", "Reaper FX chains", "Downloads". */
  place: string;
  kind: PlaceKind;
  mtime: number | null;
}

export interface DuplicateGroup {
  hash: string;
  name: string;
  size: number;
  /** The suggested copy to keep comes first. */
  copies: DuplicateCopy[];
}

export interface Duplicates {
  /** Largest waste first. */
  groups: DuplicateGroup[];
  /** Preset files looked at. */
  files: number;
  places: string[];
}

export interface CleanUp {
  removed: number;
  freed: number;
  /** Copies left alone: changed since the search, or the kept copy is gone. */
  skipped: string[];
  restore_point: number | null;
}

/** Look for the same preset in several folders on this machine. */
export const findDuplicates = () => invoke<Duplicates>("find_duplicates");
/** Remove the extra copies as one restore point (History can undo it), then rescan. */
export const cleanUpDuplicates = (choices: { keep: string; remove: string[] }[]) =>
  invoke<CleanUp>("clean_up_duplicates", { choices });

// ---- Settings (decision #96) ----

export type Theme = "system" | "light" | "dark";

/** Mirrors `SettingsView` in `src-tauri/src/settings.rs`. */
export interface SettingsView {
  open_at_login: boolean;
  drift_alerts: boolean;
  /** The main window's zoom, one of `text_sizes`; 1 is the default. */
  text_size: number;
  theme: Theme;
  text_sizes: number[];
  compact: boolean;
  prefs: AppPrefs;
  /** This machine watches Reaper / Ableton Live (decision #97). */
  reaper: boolean;
  live: boolean;
  data_dir: string;
}

/** Mirrors `AppPrefs` in `crates/local/src/app_prefs.rs` (decision #97). */
export interface AppPrefs {
  rescan: "on_changes" | "daily" | "manual";
  rescan_after_update: boolean;
  /** Local hours 0-23; `from` after `to` wraps past midnight. */
  quiet_hours: { from: number; to: number } | null;
  sync_notices: boolean;
  update_notices: boolean;
  window_at_login: boolean;
  extra_folders: { format: PluginFormat; path: string }[];
  /** Forget restore points older than this; null keeps them all. */
  restore_days: number | null;
  /** How a file changed on two machines is settled (decision #128). */
  both_changed: BothChanged;
  /** Send big files linked machines need without asking. */
  send_big_files: boolean;
  /** On the Primary machine: its scans update the Primary Rig on their own (decision #146). */
  primary_updates: "auto" | "manual";
}

export const settingsView = () => invoke<SettingsView>("settings_view");
export const setOpenAtLogin = (on: boolean) => invoke<SettingsView>("set_open_at_login", { on });
export const setDriftAlerts = (on: boolean) => invoke<SettingsView>("set_drift_alerts", { on });
export const setTextSize = (size: number) => invoke<SettingsView>("set_text_size", { size });
export const setTheme = (theme: Theme) => invoke<SettingsView>("set_theme", { theme });
export const setCompact = (compact: boolean) => invoke<SettingsView>("set_compact", { compact });
export const setAppPrefs = (prefs: AppPrefs) => invoke<SettingsView>("set_app_prefs", { prefs });
export const setDawWatched = (daw: "reaper" | "live", on: boolean) =>
  invoke<SettingsView>("set_daw_watched", { daw, on });
export const openDataFolder = () => invoke<void>("open_data_folder");
/** Start over at the next launch; restart the app after. */
export const resetThisMachine = () => invoke<void>("reset_this_machine");
/** Text size or theme changed, in either window. */
export const onUiChanged = (f: (v: SettingsView) => void): Promise<UnlistenFn> =>
  listen<SettingsView>("ui-changed", (e) => f(e.payload));
/** The tray menu changed Open at Login or Drift Alerts. */
export const onSettingsChanged = (f: () => void): Promise<UnlistenFn> => listen("settings-changed", f);
