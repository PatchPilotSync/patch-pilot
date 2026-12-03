import { useCallback, useEffect, useMemo, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  importBundle,
  machines as loadMachines,
  makeGolden,
  onScanProgress,
  onUpdateScan,
  onSyncStatus,
  onVaultChanged,
  overview as loadOverview,
  scanMachine,
  setupView as loadSetupView,
  syncStatus as loadSyncStatus,
  updateScanRunning,
  vaultStatus,
  type MachinesView,
  type Overview,
  type Progress,
  type SetupView,
  type SyncStatus,
} from "./api";
import { LinkDialog, SyncBadge } from "./Link";
import { ReportDialog } from "./Report";
import { Compare, type Focus } from "./screens/Compare";
import { History } from "./screens/History";
import { Rig } from "./screens/Rig";
import { Vault } from "./screens/Vault";
import { Scanning } from "./screens/Scanning";
import { Settings } from "./screens/Settings";
import { Setup, SetupOffer } from "./screens/Setup";
import { ShellContext, type Shell } from "./shell";
import { applyFirstRun, FirstRun, finishLanIfPending, type FirstRunAnswers } from "./FirstRun";
import { resetTour, Tour, tourPending } from "./Tour";
import { Banner, Button, Loading, Mark, NavTab } from "./ui";
import { UpdateBar } from "./Update";

type Tab = "rig" | "compare" | "history" | "vault" | "setup" | "settings";

export default function App() {
  const [overview, setOverview] = useState<Overview | null>(null);
  const [view, setView] = useState<MachinesView | null>(null);
  const [tab, setTab] = useState<Tab>("rig");
  const [syncSetupAt, setSyncSetupAt] = useState<number | undefined>();
  const [progress, setProgress] = useState<Progress | null>(null);
  const [scanning, setScanning] = useState(false);
  // The rescan on the first launch after an update.
  const [updateScan, setUpdateScan] = useState(false);
  const [busy, setBusy] = useState(false);
  const [warnings, setWarnings] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string[] | null>(null);
  const [focus, setFocus] = useState<Focus | null>(null);
  const [compareId, setCompareId] = useState<string | null>(null);
  // On a first run the questions stand in for the tour (decision #121); a
  // machine scanned before it existed still gets it once.
  const [tour, setTour] = useState(false);
  // "Replay First Run" in the tray menu (temporary, for testing onboarding):
  // the welcome screen and tour as a new user sees them. Saved data is untouched;
  // scanning from there just rescans this machine.
  const [replay, setReplay] = useState(false);
  const [sync, setSync] = useState<SyncStatus | null>(null);
  const [linking, setLinking] = useState<false | "choose" | "enter">(false);
  const [setup, setSetup] = useState<SetupView | null>(null);
  // Bumped on every refresh so History reloads with the rest.
  const [dataVersion, setDataVersion] = useState(0);
  const [dropped, setDropped] = useState<{ paths: string[]; at: number } | null>(null);
  const [vaultCount, setVaultCount] = useState(0);
  const [reporting, setReporting] = useState(false);

  const refresh = useCallback(() => {
    loadOverview().then(setOverview, (e) => setError(String(e)));
    loadMachines().then(setView, (e) => setError(String(e)));
    loadSetupView().then(setSetup, (e) => setError(String(e)));
    setDataVersion((v) => v + 1);
  }, []);
  const onError = useCallback((e: string) => setError(e), []);
  const onNotice = useCallback((lines: string[]) => setNotice(lines), []);

  useEffect(() => {
    refresh();
    // Event-driven, no polling: nothing runs while the app sits idle.
    const unlistenProgress = onScanProgress(setProgress);
    updateScanRunning().then(setUpdateScan, () => {});
    const unlistenUpdateScan = onUpdateScan((running) => {
      setProgress(null);
      setUpdateScan(running);
      if (!running) refresh();
    });
    loadSyncStatus().then(setSync, () => {});
    const unlistenSync = onSyncStatus(setSync);
    // Drop a `patchpilot export` file anywhere to add that machine.
    const unlistenDrop = getCurrentWebview().onDragDropEvent(async (e) => {
      if (e.payload.type !== "drop") return;
      // Anything else (installers, a folder) goes to the Installer Vault.
      const others = e.payload.paths.filter((p) => !p.toLowerCase().endsWith(".json"));
      if (others.length > 0) {
        setDropped({ paths: others, at: Date.now() });
        setTab("vault");
      }
      for (const path of e.payload.paths.filter((p) => p.toLowerCase().endsWith(".json"))) {
        try {
          setNotice((await importBundle(path)).lines);
          setError(null);
          setTab("compare");
        } catch (err) {
          setError(String(err));
        }
      }
      refresh();
    });
    // The tray popover's Expand / Get Up To Speed buttons land here.
    const unlistenShow = listen<{ id: string; plan: boolean }>("show-machine", (e) => {
      setFocus({ ...e.payload, at: Date.now() });
      setCompareId(e.payload.id);
      setTab("compare");
    });
    // A rescan from the tray popover.
    const unlistenChanged = listen("data-changed", refresh);
    // The Vault tab's badge: installers waiting in Downloads.
    const vaultCount = () => vaultStatus().then((v) => setVaultCount(v.inbox.length), () => {});
    vaultCount();
    const unlistenVault = onVaultChanged(vaultCount);
    // The tray's Keep Files in Sync, before a cloud folder is picked.
    const unlistenSyncSetup = listen("set-up-sync", () => {
      setTab("rig");
      setSyncSetupAt(Date.now());
    });
    // The tray menu's Settings…
    const unlistenSettings = listen("open-settings", () => setTab("settings"));
    const unlistenReplay = listen("replay-first-run", () => {
      resetTour();
      setReplay(true);
      setTour(false);
      setError(null);
      setNotice(null);
    });
    return () => {
      unlistenShow.then((f) => f());
      unlistenChanged.then((f) => f());
      unlistenVault.then((f) => f());
      unlistenReplay.then((f) => f());
      unlistenSettings.then((f) => f());
      unlistenSyncSetup.then((f) => f());
      unlistenProgress.then((f) => f());
      unlistenUpdateScan.then((f) => f());
      unlistenSync.then((f) => f());
      unlistenDrop.then((f) => f());
    };
  }, [refresh]);

  // A machine scanned before the first-run questions existed sees the tour once.
  const hasMachine = !!overview?.machine;
  useEffect(() => {
    if (hasMachine && !replay && tourPending()) setTour(true);
  }, [hasMachine, replay]);

  // The first-run "home network" answer goes on once this machine is linked.
  const linked = !!sync?.linked;
  useEffect(() => {
    if (!linked) return;
    finishLanIfPending().then(
      (line) => line && setNotice([line]),
      (e) => setError(String(e)),
    );
  }, [linked]);

  async function firstRun(answers: FirstRunAnswers) {
    const report = await scan(answers.name);
    if (!report) return;
    try {
      const { lines, link } = await applyFirstRun(answers, report.overview);
      if (lines.length) setNotice(lines);
      if (link) setLinking(link === "enter" && !sync?.linked ? "enter" : "choose");
      if (sync?.linked) {
        const line = await finishLanIfPending();
        if (line) setNotice([...lines, line]);
      }
    } catch (e) {
      setError(String(e));
    }
    refresh();
  }

  async function scan(name: string | null) {
    setError(null);
    setProgress(null);
    setScanning(true);
    setReplay(false);
    try {
      const report = await scanMachine(name);
      setOverview(report.overview);
      setWarnings(report.warnings);
      setDataVersion((v) => v + 1);
      loadMachines().then(setView, (e) => setError(String(e)));
      loadSetupView().then(setSetup, (e) => setError(String(e)));
      return report;
    } catch (e) {
      setError(String(e));
      return null;
    } finally {
      setScanning(false);
    }
  }

  async function golden() {
    setError(null);
    setBusy(true);
    try {
      setOverview(await makeGolden());
      loadMachines().then(setView, (e) => setError(String(e)));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  const canCompare = !!view && view.golden_version !== null && view.machines.length > 0;

  // For parts deep in a screen (the files guide): the Link dialog, tabs, and
  // whether this is the Primary Rig's machine.
  const isPrimary = !!view?.machines.some((m) => m.golden_source && m.is_this_machine);
  const thisId = overview?.machine?.id ?? null;
  const ownPlan = canCompare && !!thisId && !isPrimary;
  const shell = useMemo<Shell>(
    () => ({
      linked,
      isPrimary,
      link: () => setLinking("choose"),
      setUpSync: () => {
        setTab("rig");
        setSyncSetupAt(Date.now());
      },
      settings: () => setTab("settings"),
      upToSpeed:
        ownPlan && thisId
          ? () => {
              setFocus({ id: thisId, plan: true, at: Date.now() });
              setCompareId(thisId);
              setTab("compare");
            }
          : null,
    }),
    [linked, isPrimary, ownPlan, thisId],
  );

  return (
    <ShellContext.Provider value={shell}>
    <main className="flex h-full flex-col bg-canvas text-fg antialiased">
      {overview?.machine && !scanning && !updateScan && !replay && (
        <nav className="flex h-10 shrink-0 items-center gap-0.5 border-b border-line bg-panel px-2">
          <span className="mr-2.5 flex items-center gap-1.5 pl-1 font-semibold">
            <Mark className="text-accent-text" />
            Patch Pilot
          </span>
          {(
            [
              ["rig", "This machine", "What's on this machine: its plug-ins, apps, drives, and whether its files are in sync."],
              [
                "compare",
                "Compare",
                "Each machine measured against the Primary Rig, the saved setup every machine aims for, with what's missing or different.",
              ],
              [
                "vault",
                "Vault",
                "Your plug-in installers, kept in a folder of your own so a new machine can be set up without hunting for downloads.",
              ],
              ["history", "History", "Every change Patch Pilot found or made on this machine, with Undo."],
              ...(setup?.active || tab === "setup"
                ? ([["setup", "Set up", "The checklist for getting this machine ready."]] as const)
                : []),
            ] as const
          ).map(([t, label, hint]) => (
            <NavTab
              key={t}
              active={tab === t}
              disabled={t === "compare" && !canCompare}
              title={
                t === "compare" && !canCompare
                  ? "Nothing to compare with yet. Make a Primary Rig first, on This machine."
                  : hint
              }
              onClick={() => setTab(t)}
            >
              {label}
              {t === "vault" && vaultCount > 0 && (
                <span className="rounded bg-accent px-1 text-[10px] font-semibold text-on-accent">{vaultCount}</span>
              )}
            </NavTab>
          ))}
          <span className="flex-1" />
          <SyncBadge status={sync} onClick={() => setLinking("choose")} />
          <NavTab onClick={() => setTour(true)} title="A short tour of what Patch Pilot does.">
            How it works
          </NavTab>
          <NavTab active={tab === "settings"} onClick={() => setTab("settings")}>
            Settings
          </NavTab>
        </nav>
      )}
      {replay && (
        <Banner
          icon="flag"
          tone="dim"
          text={<span className="text-dim">Replaying the first run. Your saved machines and Primary Rig are untouched.</span>}
          actions={
            <Button variant="quiet" onClick={() => setReplay(false)}>
              Exit
            </Button>
          }
        />
      )}
      <UpdateBar />
      {error && (
        <Banner
          icon="info"
          tone="bad"
          text={<span className="text-bad">{error}</span>}
          actions={
            <Button variant="quiet" onClick={() => setError(null)}>
              Dismiss
            </Button>
          }
        />
      )}
      {notice && (
        <Banner
          icon="check"
          tone="ok"
          text={
            <ul>
              {notice.map((l) => (
                <li key={l}>{l}</li>
              ))}
            </ul>
          }
          actions={
            <Button variant="quiet" onClick={() => setNotice(null)}>
              Dismiss
            </Button>
          }
        />
      )}
      <div className="min-h-0 flex-1 overflow-auto">
        {overview === null ? (
          <Loading text="Loading your rig…" />
        ) : scanning || updateScan ? (
          <Scanning progress={progress} updated={updateScan && !scanning} />
        ) : !overview.machine || replay ? (
          <FirstRun onScan={firstRun} onTour={() => setTour(true)} onError={onError} />
        ) : tab === "settings" ? (
          <Settings
            machines={view?.machines ?? []}
            rigName={view?.golden_name}
            link={sync}
            refreshKey={dataVersion}
            onLink={() => setLinking("choose")}
            onError={onError}
          />
        ) : tab === "setup" ? (
          <Setup onRescan={() => scan(null)} onError={onError} onChange={setSetup} />
        ) : tab === "vault" ? (
          <Vault dropped={dropped} onError={onError} onNotice={onNotice} onCount={setVaultCount} />
        ) : tab === "history" ? (
          <History refreshKey={dataVersion} onError={onError} />
        ) : tab === "compare" && view && canCompare ? (
          <Compare
            view={view}
            focus={focus}
            chosen={compareId}
            onChoose={setCompareId}
            onRescan={() => scan(null)}
            onError={onError}
          />
        ) : (
          <Rig
            overview={overview}
            setupOffer={setup?.offer && <SetupOffer onOpen={() => setTab("setup")} />}
            warnings={warnings}
            busy={busy}
            onRescan={() => scan(null)}
            onMakeGolden={golden}
            onReport={() => setReporting(true)}
            onError={onError}
            syncSetupAt={syncSetupAt}
            score={view?.machines.find((m) => m.is_this_machine)?.score ?? null}
          />
        )}
      </div>
      {tour && overview !== null && !scanning && !updateScan && <Tour onClose={() => setTour(false)} />}
      {linking && <LinkDialog status={sync} start={linking} onClose={() => setLinking(false)} />}
      {reporting && overview?.machine && (
        <ReportDialog
          machineName={overview.machine.name}
          hasGolden={!!overview.golden}
          onClose={() => setReporting(false)}
        />
      )}
    </main>
    </ShellContext.Provider>
  );
}
