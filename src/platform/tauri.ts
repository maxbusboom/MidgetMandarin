// The desktop implementation of Platform, on Tauri v2.
import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { emit, listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { confirm } from "@tauri-apps/plugin-dialog";
import type { Platform, Unsubscribe } from "./types";

// Tauri hands back its unlisten function asynchronously. Wrap it so callers
// get a plain function they can call at any time, even before it resolves.
function unsubscriber(pending: Promise<UnlistenFn>): Unsubscribe {
  let done = false;
  return () => {
    if (done) return;
    done = true;
    pending.then((unlisten) => unlisten()).catch(() => {});
  };
}

export const tauriPlatform: Platform = {
  // The generated types (Platform["call"]) check every call site; Tauri itself
  // takes any command name and arguments.
  call: ((command: string, args?: Record<string, unknown>) => invoke(command, args)) as Platform["call"],

  on: (event, handler) => unsubscriber(listen(event, (e) => handler(e.payload as never))),

  broadcast: (event, payload) => emit(event, payload),

  // Browser window.confirm() isn't reliably wired up in Tauri's WKWebView:
  // it silently resolved truthy with no dialog shown in testing. The dialog
  // plugin's confirm() shows a real native dialog instead.
  confirm: (message, { title, kind }) => confirm(message, { title, kind }),

  onFileDrop: (handler) =>
    unsubscriber(
      getCurrentWebview().onDragDropEvent((event) => {
        const p = event.payload;
        handler(p.type === "drop" ? { type: "drop", paths: p.paths } : { type: p.type });
      }),
    ),

  windowExists: async (label) => (await WebviewWindow.getByLabel(label)) !== null,

  focusWindow: async (label) => {
    const win = await WebviewWindow.getByLabel(label);
    if (!win) return false;
    await win.setFocus();
    return true;
  },

  openWindow: async (label, options) => {
    new WebviewWindow(label, options);
  },

  setWindowTheme: (mode) => getCurrentWindow().setTheme(mode),

  appVersion: () => getVersion(),
};
