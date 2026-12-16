import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { BookMarked, LibraryBig, Monitor, Moon, Settings as SettingsIcon, Sun, type LucideIcon } from "lucide-react";
import { Library } from "./Library";
import { Reader } from "./Reader";
import { Vocab } from "./Vocab";
import { Settings } from "./Settings";
import { ChatPanel } from "./ChatPanel";
import { DictionaryWindow } from "./DictionaryWindow";
import { AppearanceContext, useAppearance, useAppearanceContext, type Mode } from "./theme";

type View = { kind: "library" } | { kind: "reader"; id: number } | { kind: "vocab" } | { kind: "settings" };
type Section = "library" | "vocab" | "settings";

function NavItem({
  icon: Icon,
  label,
  active,
  count,
  onClick,
}: {
  icon: LucideIcon;
  label: string;
  active: boolean;
  count?: number;
  onClick: () => void;
}) {
  return (
    <button
      onClick={onClick}
      title={label}
      aria-current={active ? "page" : undefined}
      className={`flex h-10 w-full items-center justify-center gap-3 rounded-lg px-3 text-sm font-medium transition-colors lg:justify-start ${
        active ? "bg-accent-soft text-accent-fg" : "text-muted hover:bg-subtle hover:text-fg"
      }`}
    >
      <Icon size={18} className="shrink-0" />
      <span className="hidden flex-1 text-left lg:inline">{label}</span>
      {count != null && count > 0 && (
        <span className="hidden rounded-full bg-surface px-2 text-xs tabular-nums text-muted lg:inline">{count}</span>
      )}
    </button>
  );
}

const MODE_CYCLE: Record<Mode, { next: Mode; icon: LucideIcon; label: string }> = {
  system: { next: "light", icon: Monitor, label: "Appearance: System" },
  light: { next: "dark", icon: Sun, label: "Appearance: Light" },
  dark: { next: "system", icon: Moon, label: "Appearance: Dark" },
};

function Sidebar({ section, onNavigate }: { section: Section; onNavigate: (s: Section) => void }) {
  const { appearance, update } = useAppearanceContext();
  const [vocabCount, setVocabCount] = useState<number>();

  useEffect(() => {
    const refresh = () =>
      invoke<unknown[]>("list_vocab")
        .then((v) => setVocabCount(v.length))
        .catch(() => {});
    refresh();
    const unlisten = listen("vocab-changed", refresh);
    return () => {
      unlisten.then((f) => f());
    };
  }, [section]);

  const mode = MODE_CYCLE[appearance.mode];

  return (
    <nav className="flex w-16 shrink-0 flex-col border-r border-line bg-canvas px-2 py-4 lg:w-56 lg:px-3">
      <div className="mb-6 flex items-center justify-center gap-2.5 px-1 lg:justify-start">
        <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-accent font-display text-lg font-semibold text-on-accent shadow-sm">
          <span className="font-zh-simplified">中</span>
        </div>
        <div className="hidden leading-tight lg:block">
          <div className="font-display text-base font-semibold text-fg">Midget Mandarin</div>
          <div className="text-[11px] text-faint">Chinese reader</div>
        </div>
      </div>

      <div className="space-y-1">
        <NavItem icon={LibraryBig} label="Library" active={section === "library"} onClick={() => onNavigate("library")} />
        <NavItem
          icon={BookMarked}
          label="Vocabulary"
          count={vocabCount}
          active={section === "vocab"}
          onClick={() => onNavigate("vocab")}
        />
        <NavItem icon={SettingsIcon} label="Settings" active={section === "settings"} onClick={() => onNavigate("settings")} />
      </div>

      <div className="mt-auto">
        <button
          onClick={() => update({ mode: mode.next })}
          title={`${mode.label} (click to change)`}
          className="flex h-9 w-full items-center justify-center gap-3 rounded-lg px-3 text-xs text-muted transition-colors hover:bg-subtle hover:text-fg lg:justify-start"
        >
          <mode.icon size={16} className="shrink-0" />
          <span className="hidden lg:inline">{mode.label.replace("Appearance: ", "")}</span>
        </button>
      </div>
    </nav>
  );
}

function MainWindow() {
  const [view, setView] = useState<View>({ kind: "library" });
  // Bumped by ⌘O; the Library opens the file picker when it changes.
  const [importRequest, setImportRequest] = useState(0);

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (!e.metaKey && !e.ctrlKey) return;
      if (e.key === ",") {
        e.preventDefault();
        setView({ kind: "settings" });
      } else if (e.key.toLowerCase() === "o") {
        e.preventDefault();
        setView({ kind: "library" });
        setImportRequest((n) => n + 1);
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  if (view.kind === "reader") {
    return <Reader id={view.id} onBack={() => setView({ kind: "library" })} />;
  }

  return (
    <div className="flex h-full">
      <Sidebar section={view.kind} onNavigate={(kind) => setView({ kind })} />
      <main className="min-w-0 flex-1 overflow-y-auto">
        {view.kind === "vocab" && <Vocab />}
        {view.kind === "settings" && <Settings />}
        {view.kind === "library" && (
          <Library onOpen={(id) => setView({ kind: "reader", id })} importRequest={importRequest} />
        )}
      </main>
    </div>
  );
}

function App() {
  // Every window (main and the detached chat/dictionary ones) follows
  // theme changes made in any other window.
  const appearance = useAppearance();

  // Detached chat/dictionary popouts (Phase 6) load this same bundle at a
  // distinct URL (see Reader/WordPopup's WebviewWindow calls).
  const params = new URLSearchParams(window.location.search);
  const panel = params.get("panel");

  return (
    <AppearanceContext.Provider value={appearance}>
      {panel === "chat" ? (
        <ChatPanel docId={Number(params.get("docId"))} onClose={() => {}} standalone />
      ) : panel === "dictionary" ? (
        <DictionaryWindow />
      ) : (
        <MainWindow />
      )}
    </AppearanceContext.Provider>
  );
}

export default App;
