import { useEffect, useRef, useState } from "react";
import { MAX_RIG_NAME, renamePrimaryRig, rigName } from "./api";
import { inputClass } from "./ui";

/**
 * The Primary Rig's name, typed in place (decision #148). Saved on Enter or
 * when the field loses focus; Escape puts the old name back. An empty name
 * goes back to "Primary Rig". The new name reaches every linked machine.
 */
export function RigNameInput({
  name,
  autoFocus = false,
  onDone,
  onError,
  className = "",
}: {
  /** The name the user gave it, if any. */
  name: string | undefined | null;
  autoFocus?: boolean;
  /** After saving or cancelling. */
  onDone?: () => void;
  onError: (e: string) => void;
  className?: string;
}) {
  const [text, setText] = useState(name ?? "");
  const cancelled = useRef(false);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => setText(name ?? ""), [name]);
  useEffect(() => {
    if (autoFocus) input.current?.select();
  }, [autoFocus]);

  async function save() {
    if (cancelled.current) {
      cancelled.current = false;
      setText(name ?? "");
      onDone?.();
      return;
    }
    const next = text.trim();
    if (next !== (name ?? "").trim()) {
      try {
        await renamePrimaryRig(next);
      } catch (e) {
        onError(String(e));
        setText(name ?? "");
      }
    }
    onDone?.();
  }

  return (
    <input
      ref={input}
      autoFocus={autoFocus}
      value={text}
      maxLength={MAX_RIG_NAME}
      placeholder={rigName(null)}
      aria-label="Primary Rig name"
      title="What your Primary Rig is called on every linked machine. Leave it empty for 'Primary Rig'."
      onChange={(e) => setText(e.target.value)}
      onBlur={save}
      onKeyDown={(e) => {
        if (e.key === "Enter") e.currentTarget.blur();
        if (e.key === "Escape") {
          cancelled.current = true;
          e.currentTarget.blur();
        }
      }}
      className={`${inputClass} ${className}`}
    />
  );
}
