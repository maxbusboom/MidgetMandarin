import { useCallback, useEffect, useState } from "react";
import { platform } from "./platform";
import { Check } from "lucide-react";
import { Alert, Badge } from "./ui";

type Choice = "ltp-base" | "ltp-small" | "pkuseg" | "llm";

interface SplitterOptions {
  choice: Choice;
  installed: string[];
  ai_enabled: boolean;
  ai_has_key: boolean;
  ai_provider: string;
  ai_model: string;
}

const PROVIDER_NAMES: Record<string, string> = { anthropic: "Anthropic", openai: "OpenAI" };

interface OptionInfo {
  id: Choice;
  name: string;
  tag?: string;
  description: string;
  facts: string[];
}

const LOCAL_OPTIONS: OptionInfo[] = [
  {
    id: "ltp-base",
    name: "LTP base",
    tag: "Most accurate offline",
    description:
      "A small neural network that reads each sentence as a whole before deciding where words begin and end, so it gets ambiguous phrases right far more often.",
    facts: ["Offline", "About 100 MB", "About 5 seconds for a long paper"],
  },
  {
    id: "ltp-small",
    name: "LTP small",
    description: "The same approach in a model eight times smaller and three times faster, and nearly as accurate.",
    facts: ["Offline", "About 13 MB", "About 2 seconds for a long paper"],
  },
  {
    id: "pkuseg",
    name: "pkuseg",
    description:
      "The original statistical splitter. The fastest, but it looks at only a few characters at a time and misreads more ambiguous phrases.",
    facts: ["Offline", "Built in", "Instant"],
  },
];

/** Settings → Word splitter. The choice is stored by the Rust core
 * (splitter.rs); documents are re-split with it the next time they open. */
export function SplitterSettingsSection() {
  const [options, setOptions] = useState<SplitterOptions | null>(null);
  const [error, setError] = useState("");

  const refresh = useCallback(() => {
    platform.call<SplitterOptions>("get_splitter_options")
      .then(setOptions)
      .catch((e) => setError(String(e)));
  }, []);

  useEffect(() => {
    refresh();
    window.addEventListener("ai-settings-changed", refresh);
    return () => window.removeEventListener("ai-settings-changed", refresh);
  }, [refresh]);

  function choose(choice: Choice) {
    if (!options || choice === options.choice) return;
    setError("");
    setOptions({ ...options, choice });
    platform.call("set_splitter", { choice }).catch((e) => {
      setError(String(e));
      refresh();
    });
  }

  if (!options) return error ? <Alert tone="error">{error}</Alert> : null;

  const aiReady = options.ai_enabled && options.ai_has_key;
  const provider = PROVIDER_NAMES[options.ai_provider] ?? options.ai_provider;
  const aiOption: OptionInfo = {
    id: "llm",
    name: "Your AI model",
    tag: options.ai_model ? `${provider} · ${options.ai_model}` : undefined,
    description:
      "Sends each paragraph to your AI provider and asks the model to split it. Often the best with new terms and names, but it costs a little per document and needs an internet connection. A document is split locally first and refined in the background; each paragraph is only sent once.",
    facts: ["Online", "Uses your API key", "About a minute for a long paper"],
  };
  const aiBlocker = !options.ai_enabled
    ? "Turn on AI features in the AI section below to use this."
    : !options.ai_has_key
      ? "Save an API key in the AI section below to use this."
      : "";

  return (
    <div className="space-y-4">
      <p className="text-sm leading-relaxed text-muted">
        Chinese is written without spaces, so before the app can colour parts of speech or look up a word you click, it
        has to work out where each word starts and ends. That's the word splitter's job. A better splitter means more
        accurate colours and better lookups: in 他从小学钢琴 it should hand you <span className="text-fg">从小</span>{" "}
        "since childhood", not <span className="text-fg">小学</span> "primary school".
      </p>

      <div role="radiogroup" aria-label="Word splitter" className="space-y-2">
        {LOCAL_OPTIONS.map((opt) => {
          const installed = options.installed.includes(opt.id);
          return (
            <OptionCard
              key={opt.id}
              option={opt}
              selected={options.choice === opt.id}
              disabled={!installed}
              note={
                installed
                  ? opt.id.startsWith("ltp")
                    ? "LTP model by HIT-SCIR: free for research use; other use needs their licence."
                    : undefined
                  : "Not installed. Export it with scripts/export_neural_model.py (see changes.md)."
              }
              onSelect={() => choose(opt.id)}
            />
          );
        })}
        <OptionCard
          option={aiOption}
          selected={options.choice === "llm"}
          disabled={!aiReady && options.choice !== "llm"}
          note={aiBlocker || "The text of documents you open is sent to your provider."}
          noteTone={aiBlocker ? "warning" : undefined}
          onSelect={() => choose("llm")}
        />
      </div>

      <p className="text-xs text-faint">
        Documents are re-split with the splitter you choose the next time you open them; an open document updates
        straight away.
      </p>
      {error && <Alert tone="error" onDismiss={() => setError("")}>{error}</Alert>}
    </div>
  );
}

function OptionCard({
  option,
  selected,
  disabled,
  note,
  noteTone,
  onSelect,
}: {
  option: OptionInfo;
  selected: boolean;
  disabled: boolean;
  note?: string;
  noteTone?: "warning";
  onSelect: () => void;
}) {
  return (
    <button
      role="radio"
      aria-checked={selected}
      disabled={disabled}
      onClick={onSelect}
      className={`flex w-full items-start gap-3 rounded-lg border px-4 py-3 text-left transition-colors ${
        selected ? "border-accent bg-accent-soft" : "border-line hover:bg-subtle"
      } ${disabled ? "cursor-not-allowed opacity-55 hover:bg-transparent" : ""}`}
    >
      <span
        className={`mt-0.5 flex size-4 shrink-0 items-center justify-center rounded-full border ${
          selected ? "border-accent bg-accent text-on-accent" : "border-line bg-surface"
        }`}
      >
        {selected && <Check size={10} strokeWidth={3} />}
      </span>
      <span className="min-w-0 flex-1">
        <span className="flex flex-wrap items-center gap-2">
          <span className="text-sm font-medium text-fg">{option.name}</span>
          {option.tag && <Badge>{option.tag}</Badge>}
        </span>
        <span className="mt-1 block text-sm text-muted">{option.description}</span>
        <span className="mt-1.5 block text-xs text-faint">{option.facts.join(" · ")}</span>
        {note && (
          <span className={`mt-1 block text-xs ${noteTone === "warning" ? "text-danger" : "text-faint"}`}>{note}</span>
        )}
      </span>
    </button>
  );
}
