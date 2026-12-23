import { useEffect, useState } from "react";
import { platform } from "./platform";
import { Minus, Plus } from "lucide-react";
import { IconButton, Segmented } from "./ui";

export interface ReadingSettings {
  font_family: "sans" | "serif";
  font_size: number;
  line_height: number;
  text_width_pct: number;
}

const DEFAULT_SETTINGS: ReadingSettings = { font_family: "sans", font_size: 18, line_height: 1.8, text_width_pct: 100 };

const FONT_SIZE_MIN = 14;
const FONT_SIZE_MAX = 28;
const FONT_SIZE_STEP = 2;
const LINE_HEIGHT_MIN = 1.4;
const LINE_HEIGHT_MAX = 2.4;
const LINE_HEIGHT_STEP = 0.2;
const TEXT_WIDTH_MIN = 40;
const TEXT_WIDTH_MAX = 100;
const TEXT_WIDTH_STEP = 10;

export function fontFamilyFor(charSet: "simplified" | "traditional", family: "sans" | "serif"): string {
  const base = family === "serif" ? "Noto Serif" : "Noto Sans";
  return `${base} ${charSet === "simplified" ? "SC" : "TC"}`;
}

// Loads once on mount and persists every change via set_reading_settings —
// these are app-wide preferences (like Kindle/Apple Books), not per-document.
export function useReadingSettings() {
  const [settings, setSettings] = useState<ReadingSettings>(DEFAULT_SETTINGS);

  useEffect(() => {
    platform.call<ReadingSettings>("get_reading_settings")
      .then(setSettings)
      .catch(() => {});
  }, []);

  function update(partial: Partial<ReadingSettings>) {
    setSettings((prev) => {
      const next = { ...prev, ...partial };
      platform.call("set_reading_settings", { settings: next }).catch(() => {});
      return next;
    });
  }

  return { settings, update };
}

function Stepper({
  label,
  value,
  onDown,
  onUp,
  canDown,
  canUp,
}: {
  label: string;
  value: string;
  onDown: () => void;
  onUp: () => void;
  canDown: boolean;
  canUp: boolean;
}) {
  return (
    <div className="flex items-center justify-between gap-4">
      <span className="text-sm text-muted">{label}</span>
      <div className="flex items-center gap-1">
        <IconButton icon={Minus} label={`Decrease ${label.toLowerCase()}`} size="sm" onClick={onDown} disabled={!canDown} />
        <span className="w-14 text-center text-sm tabular-nums text-fg">{value}</span>
        <IconButton icon={Plus} label={`Increase ${label.toLowerCase()}`} size="sm" onClick={onUp} disabled={!canUp} />
      </div>
    </div>
  );
}

// The reading controls, shared by the reader's popover and the Settings screen.
export function ReadingControls({
  settings,
  onChange,
}: {
  settings: ReadingSettings;
  onChange: (partial: Partial<ReadingSettings>) => void;
}) {
  return (
    <div className="space-y-3">
      <div className="flex items-center justify-between gap-4">
        <span className="text-sm text-muted">Font</span>
        <Segmented
          value={settings.font_family}
          onChange={(font_family) => onChange({ font_family })}
          options={[
            { value: "sans", label: "Sans" },
            { value: "serif", label: <span className="font-display">Serif</span> },
          ]}
        />
      </div>
      <Stepper
        label="Font size"
        value={`${settings.font_size}px`}
        canDown={settings.font_size > FONT_SIZE_MIN}
        canUp={settings.font_size < FONT_SIZE_MAX}
        onDown={() => onChange({ font_size: Math.max(FONT_SIZE_MIN, settings.font_size - FONT_SIZE_STEP) })}
        onUp={() => onChange({ font_size: Math.min(FONT_SIZE_MAX, settings.font_size + FONT_SIZE_STEP) })}
      />
      <Stepper
        label="Line spacing"
        value={settings.line_height.toFixed(1)}
        canDown={settings.line_height > LINE_HEIGHT_MIN}
        canUp={settings.line_height < LINE_HEIGHT_MAX}
        onDown={() =>
          onChange({ line_height: Math.max(LINE_HEIGHT_MIN, +(settings.line_height - LINE_HEIGHT_STEP).toFixed(1)) })
        }
        onUp={() =>
          onChange({ line_height: Math.min(LINE_HEIGHT_MAX, +(settings.line_height + LINE_HEIGHT_STEP).toFixed(1)) })
        }
      />
      <Stepper
        label="Text width"
        value={`${settings.text_width_pct}%`}
        canDown={settings.text_width_pct > TEXT_WIDTH_MIN}
        canUp={settings.text_width_pct < TEXT_WIDTH_MAX}
        onDown={() => onChange({ text_width_pct: Math.max(TEXT_WIDTH_MIN, settings.text_width_pct - TEXT_WIDTH_STEP) })}
        onUp={() => onChange({ text_width_pct: Math.min(TEXT_WIDTH_MAX, settings.text_width_pct + TEXT_WIDTH_STEP) })}
      />
    </div>
  );
}

export function ReadingSettingsPopover({
  settings,
  onChange,
  onClose,
}: {
  settings: ReadingSettings;
  onChange: (partial: Partial<ReadingSettings>) => void;
  onClose: () => void;
}) {
  return (
    <>
      <div className="fixed inset-0 z-40" onClick={onClose} />
      <div className="absolute top-full right-0 z-50 mt-2 w-72 rounded-xl border border-line bg-surface p-4 shadow-xl">
        <ReadingControls settings={settings} onChange={onChange} />
      </div>
    </>
  );
}
