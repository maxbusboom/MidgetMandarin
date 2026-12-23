import { useEffect, useState } from "react";
import { platform } from "./platform";
import { Alert, Button, Segmented, TextInput, Toggle } from "./ui";

interface AiSettings {
  enabled: boolean;
  provider: "anthropic" | "openai";
  model: string;
}

const DEFAULT_MODELS: Record<string, string> = {
  anthropic: "claude-haiku-4-5-20251001",
  openai: "gpt-4o-mini",
};

/** Tells the Word splitter section (SplitterSettings.tsx) to re-check
 * whether the AI option is usable. */
function announceChange() {
  window.dispatchEvent(new Event("ai-settings-changed"));
}

export function AiSettingsSection() {
  const [settings, setSettings] = useState<AiSettings>({
    enabled: false,
    provider: "anthropic",
    model: DEFAULT_MODELS.anthropic,
  });
  const [apiKey, setApiKey] = useState("");
  const [hasKey, setHasKey] = useState(false);
  const [error, setError] = useState("");
  const [status, setStatus] = useState("");

  useEffect(() => {
    platform.call<AiSettings>("get_ai_settings")
      .then(setSettings)
      .catch(() => {});
  }, []);

  useEffect(() => {
    platform.call<boolean>("has_api_key", { provider: settings.provider })
      .then(setHasKey)
      .catch(() => {});
  }, [settings.provider]);

  function update(partial: Partial<AiSettings>) {
    const next = { ...settings, ...partial };
    setSettings(next);
    platform.call("set_ai_settings", { settings: next })
      .then(announceChange)
      .catch((e) => setError(String(e)));
  }

  async function handleSaveKey() {
    if (!apiKey.trim()) {
      setError("Enter an API key first.");
      return;
    }
    setError("");
    try {
      await platform.call("save_api_key", { provider: settings.provider, key: apiKey.trim() });
      announceChange();
      setApiKey("");
      setHasKey(true);
      setStatus("API key saved.");
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleClearKey() {
    setError("");
    try {
      await platform.call("delete_api_key", { provider: settings.provider });
      announceChange();
      setHasKey(false);
      setStatus("API key removed.");
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <div className="space-y-5">
      <div className="flex items-center justify-between gap-6">
        <div>
          <div className="text-sm font-medium text-fg">Enable AI features</div>
          <p className="mt-0.5 text-sm text-muted">
            Chat, "use in a sentence" and "explain in context". Off by default. Your key is only ever sent to the
            provider you choose.
          </p>
        </div>
        <Toggle label="Enable AI features" checked={settings.enabled} onChange={(enabled) => update({ enabled })} />
      </div>

      <div className="flex items-center justify-between gap-6">
        <span className="text-sm text-muted">Provider</span>
        <Segmented
          value={settings.provider}
          onChange={(provider) => update({ provider, model: DEFAULT_MODELS[provider] })}
          options={[
            { value: "anthropic", label: "Anthropic" },
            { value: "openai", label: "OpenAI" },
          ]}
        />
      </div>

      <div className="flex items-center justify-between gap-6">
        <label htmlFor="ai-model" className="shrink-0 text-sm text-muted">
          Model
        </label>
        <TextInput id="ai-model" value={settings.model} onChange={(e) => update({ model: e.target.value })} className="max-w-xs" />
      </div>

      <div className="flex items-center justify-between gap-6">
        <span className="shrink-0 text-sm text-muted">API key</span>
        {hasKey ? (
          <div className="flex items-center gap-3">
            <span className="text-sm text-fg">●●●●●●●● saved</span>
            <Button variant="danger" size="sm" onClick={handleClearKey}>
              Remove
            </Button>
          </div>
        ) : (
          <div className="flex w-full max-w-xs gap-2">
            <TextInput
              type="password"
              value={apiKey}
              onChange={(e) => setApiKey(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && handleSaveKey()}
              placeholder={`${settings.provider === "anthropic" ? "Anthropic" : "OpenAI"} API key`}
            />
            <Button variant="primary" onClick={handleSaveKey}>
              Save
            </Button>
          </div>
        )}
      </div>

      {status && <Alert tone="success">{status}</Alert>}
      {error && <Alert tone="error">{error}</Alert>}
    </div>
  );
}
