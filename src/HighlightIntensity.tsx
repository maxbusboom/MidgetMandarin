import { DEFAULT_APPEARANCE, useAppearanceContext } from "./theme";

/** Faint ↔ strong slider for the part-of-speech colours. The opacities it
 * maps to are bounded in theme.ts (HL_ALPHA_RANGE) so that neither the
 * highlights nor the text under them can disappear. Double-click resets. */
export function HighlightIntensity({ className = "" }: { className?: string }) {
  const { appearance, update } = useAppearanceContext();
  return (
    <div className={`flex items-center gap-2 ${className}`}>
      <span className="text-[11px] text-faint">Faint</span>
      <input
        type="range"
        min={0}
        max={100}
        step={5}
        value={appearance.hlIntensity}
        onChange={(e) => update({ hlIntensity: Number(e.target.value) })}
        onDoubleClick={() => update({ hlIntensity: DEFAULT_APPEARANCE.hlIntensity })}
        aria-label="Highlight intensity"
        title="Highlight intensity (double-click to reset)"
        className="h-1 min-w-0 flex-1 cursor-pointer accent-accent"
      />
      <span className="text-[11px] text-faint">Strong</span>
    </div>
  );
}
