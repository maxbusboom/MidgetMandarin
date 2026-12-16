import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Send, X } from "lucide-react";
import { IconButton } from "./ui";

interface Message {
  role: "user" | "assistant";
  content: string;
}

export function ChatPanel({
  docId,
  onClose,
  standalone,
}: {
  docId: number;
  onClose: () => void;
  // Rendered as its own detached window (Phase 6) rather than an embedded
  // right-side drawer — fills the window instead of floating over it, and
  // has no close button since the OS window chrome does that job.
  standalone?: boolean;
}) {
  const [messages, setMessages] = useState<Message[]>([]);
  const [input, setInput] = useState("");
  const [sending, setSending] = useState(false);
  const [error, setError] = useState("");

  async function handleSend() {
    const text = input.trim();
    if (!text || sending) return;
    const next = [...messages, { role: "user" as const, content: text }];
    setMessages(next);
    setInput("");
    setSending(true);
    setError("");
    try {
      const reply = await invoke<string>("ai_chat", { docId, messages: next });
      setMessages([...next, { role: "assistant", content: reply }]);
    } catch (e) {
      setError(String(e));
    } finally {
      setSending(false);
    }
  }

  return (
    <div
      className={
        standalone
          ? "flex h-screen w-screen flex-col bg-surface"
          : "fixed top-14 right-0 bottom-0 z-40 flex w-96 flex-col border-l border-line bg-surface shadow-2xl"
      }
    >
      <div className="flex h-12 items-center justify-between border-b border-line px-4">
        <h2 className="font-display font-semibold text-fg">Chat about this document</h2>
        {!standalone && (
          <IconButton icon={X} label="Close chat" size="sm" onClick={onClose} />
        )}
      </div>

      <div className="flex-1 space-y-3 overflow-y-auto p-4">
        {messages.length === 0 && <p className="text-sm text-faint">Ask a question about this document.</p>}
        {messages.map((m, i) => (
          <div
            key={i}
            className={`rounded-2xl px-3.5 py-2 text-sm whitespace-pre-wrap ${
              m.role === "user" ? "ml-8 rounded-br-md bg-accent text-on-accent" : "mr-8 rounded-bl-md bg-subtle text-fg"
            }`}
          >
            {m.content}
          </div>
        ))}
        {sending && <p className="text-sm text-faint">Thinking…</p>}
      </div>

      {error && <div className="border-t border-line bg-danger-soft px-4 py-2 text-xs text-danger">{error}</div>}

      <div className="flex gap-2 border-t border-line p-3">
        <input
          value={input}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && handleSend()}
          placeholder="Ask a question…"
          className="h-9 flex-1 rounded-lg border border-line bg-surface px-3 text-sm text-fg placeholder:text-faint focus:border-accent focus:outline-none"
        />
        <button
          onClick={handleSend}
          disabled={sending}
          aria-label="Send"
          title="Send"
          className="flex h-9 w-9 items-center justify-center rounded-lg bg-accent text-on-accent hover:bg-accent-hover disabled:opacity-50"
        >
          <Send size={16} />
        </button>
      </div>
    </div>
  );
}
