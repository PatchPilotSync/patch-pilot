import { useCallback, useEffect, useState } from "react";
import {
  bringFiles,
  reaperStartup,
  type StartupAction,
  type StartupCheck,
} from "./api";
import { bringSummary } from "./bring";
import { Button, Notice } from "./ui";

const ROOT = "REAPER_RESOURCES";
const STARTUP_SCRIPT = "Scripts/__startup.lua";

/** "Custom: JMD_Startup", or its id when the key map doesn't name it. */
function named(a: StartupAction): string {
  if (a.name) return a.name;
  return a.kind === "native" ? `Reaper action ${a.id}` : a.id;
}

const scripts = (n: number) => `${n} script${n === 1 ? "" : "s"}`;

/** The line, and the files its fix brings over from the Primary Rig (none on the Primary Rig itself). */
interface Line {
  text: string;
  detail: string | null;
  /** Files the fix brings from the Primary Rig. */
  keys: string[];
  /** Files it copies from another linked machine instead (decision #144). */
  from?: { id: string; name: string; keys: string[] } | null;
  fix: string;
}

function what(c: StartupCheck): Line | null {
  // A custom action this machine doesn't have comes with the Primary Rig's key map.
  const sws = [
    `${ROOT}/S&M.ini`,
    ...(c.primary_unknown ? [`${ROOT}/reaper-kb.ini`] : []),
  ];
  const theirs = c.primary ? named(c.primary) : null;
  const viaKeyMap = c.primary_unknown
    ? "It's a custom action this machine doesn't have yet, so your key map comes over with it."
    : null;
  switch (c.status) {
    case "not_set":
      return {
        text: theirs
          ? `Reaper here doesn't run ${theirs} when it opens, as the Primary Rig does.`
          : "Reaper here doesn't run the Primary Rig's startup action when it opens.",
        detail: viaKeyMap,
        keys: sws,
        fix: "Set it",
      };
    case "different":
      return {
        text: `Reaper here runs ${named(c.here!)} when it opens; the Primary Rig runs ${theirs ?? "another action"}.`,
        detail: viaKeyMap,
        keys: sws,
        fix: "Use the Primary Rig's",
      };
    case "not_found":
      return {
        text: `Reaper's startup action here (${c.here!.id}) isn't one of this machine's actions, so it doesn't run.`,
        detail: c.has_primary
          ? "Set another in Extensions > Startup actions, or bring over the Primary Rig's key map."
          : "Set another in Extensions > Startup actions.",
        keys: c.has_primary ? [`${ROOT}/reaper-kb.ini`] : [],
        fix: "Bring over key map",
      };
    case "ok":
      break;
  }
  if (c.missing_scripts.length > 0 && c.here) {
    // From the Primary Rig what it has, the rest from a linked machine that has them.
    const hidden = c.hidden_scripts.length;
    const other = c.elsewhere;
    const nowhere =
      c.missing_scripts.length -
      c.bringable_scripts.length -
      hidden -
      (other?.scripts.length ?? 0);
    const them = (n: number) => (n === 1 ? "it" : "them");
    const n = other?.scripts.length ?? 0;
    const all = n === c.missing_scripts.length;
    const why = [
      c.blocked
        ? `${c.blocked}, so nothing can be put in it. Reconnect it or remove it (Reaper makes a new folder), then press Rescan.`
        : null,
      other
        ? c.has_primary
          ? `The Primary Rig doesn't have ${all ? "them" : scripts(n)}, so ${n === 1 ? "it comes" : "they come"} from ${other.machine_name}.`
          : `${all ? (n === 1 ? "It comes" : "They come") : `${scripts(n)} come`} from ${other.machine_name}.`
        : null,
      nowhere > 0
        ? `${nowhere === c.missing_scripts.length ? "No linked machine has them" : `No linked machine has ${nowhere} of them`}: install ${them(nowhere)} in Reaper (Extensions > ReaPack), or take ${them(nowhere)} out of the action.`
        : null,
      hidden > 0
        ? `${scripts(hidden)} ${hidden === 1 ? "is" : "are"} hidden on this machine: show ${them(hidden)} again in Settings > Hidden items to bring ${them(hidden)} over.`
        : null,
    ].filter(Boolean);
    const count = c.bringable_scripts.length + (other?.scripts.length ?? 0);
    return {
      text: `Reaper's startup action, ${named(c.here)}, runs ${scripts(c.missing_scripts.length)} this machine doesn't have.`,
      detail: [...c.missing_scripts, ...why].join("\n"),
      // A Scripts folder that isn't one can't take files: say why rather than fail.
      keys: c.blocked ? [] : c.bringable_scripts.map((rel) => `${ROOT}/${rel}`),
      from:
        other && !c.blocked
          ? {
              id: other.machine_id,
              name: other.machine_name,
              keys: other.scripts.map((rel) => `${ROOT}/${rel}`),
            }
          : null,
      fix: count === 1 ? "Bring it over" : "Bring them over",
    };
  }
  if (c.startup_script_differs) {
    return {
      text: "The Primary Rig's startup script (__startup.lua) isn't the same here.",
      detail: null,
      keys: [`${ROOT}/${STARTUP_SCRIPT}`],
      fix: "Bring it over",
    };
  }
  return null;
}

/**
 * Reaper's startup action (decision #108): one Notice line when the action
 * SWS runs as Reaper opens here isn't the Primary Rig's, can't run here, or
 * runs scripts this machine lacks. Its fix brings the Primary Rig's over
 * (only that line of S&M.ini; Reaper closed, undo in History). Shows nothing
 * when all is well. Rechecked when the window comes back to the front.
 */
export function ReaperStartupNotice({
  onError,
}: {
  onError: (e: string) => void;
}) {
  const [check, setCheck] = useState<StartupCheck | null>(null);
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  // What the fix did. Only green when it worked: "nothing was brought over" is not a success.
  const [done, setDone] = useState<{ text: string; ok: boolean } | null>(null);

  const load = useCallback(() => {
    reaperStartup().then(setCheck, (e) => onError(String(e)));
  }, [onError]);
  useEffect(() => {
    load();
    window.addEventListener("focus", load);
    return () => window.removeEventListener("focus", load);
  }, [load]);

  if (!check) return null;
  const line = what(check);
  if (!line)
    return done?.ok ? (
      <Notice
        tone="ok"
        icon="knob"
        text={<span className="text-ok">{done.text}</span>}
      />
    ) : null;

  async function fix(line: Line) {
    setBusy(true);
    setDone(null);
    try {
      const batches = [
        ...(line.keys.length
          ? [{ keys: line.keys, from: undefined, name: "the Primary Rig" }]
          : []),
        ...(line.from
          ? [{ keys: line.from.keys, from: line.from.id, name: line.from.name }]
          : []),
      ];
      const parts: string[] = [];
      let wrote = 0;
      let good = true;
      for (const b of batches) {
        const r = await bringFiles(b.keys, b.from);
        const { text, warn, ok } = bringSummary(r, b.name);
        wrote += r.written;
        good &&= ok && !warn;
        parts.push(...[text, warn].filter((t): t is string => !!t));
      }
      if (wrote > 0) parts.push("Reopen Reaper to run it.");
      setDone({ text: parts.join(" "), ok: good });
      // What didn't come, and why, is in the folded part: show it.
      if (!good) setOpen(true);
      load();
    } catch (e) {
      onError(String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Notice
      tone="warn"
      icon="knob"
      open={open}
      onToggle={() => setOpen((o) => !o)}
      text={<span className="font-medium">{line.text}</span>}
      actions={
        (line.keys.length > 0 || !!line.from) && (
          <Button
            variant="link"
            onClick={() => fix(line)}
            disabled={busy}
            title={`${line.from ? `Copies from ${line.from.name}. ` : ""}Reaper must be closed. Undo in History.`}
            className="h-6 shrink-0 whitespace-nowrap px-2"
          >
            {busy ? "Bringing over…" : line.fix}
          </Button>
        )
      }
    >
      <div className="flex flex-col gap-1 pb-1.5 pl-6 pr-2 pt-0.5 text-[11px] text-dim">
        {done && (
          <p className={done.ok ? "text-ok" : "text-warn"}>{done.text}</p>
        )}
        {line.detail && <p className="whitespace-pre-line">{line.detail}</p>}
        <p>
          SWS runs it each time Reaper opens (Extensions &gt; Startup actions).
          Reaper must be closed to change it.
        </p>
      </div>
    </Notice>
  );
}
