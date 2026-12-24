// The one boundary between the interface and whatever runs it.
//
// Every screen talks to the engine, the operating system and other windows
// through `Platform` (see docs/desktop-and-web.md). Only files in this folder
// may import @tauri-apps; scripts/check-platform-imports.mjs enforces that.
// A web implementation of the same interface comes later, so describe what
// the app needs here, never what one platform happens to offer.

import type { Command, CommandArgs, CommandResults } from "./generated";

export type { Command };

/**
 * A command's arguments, as a rest parameter: required when the command has a
 * required argument, optional when it has none or only optional ones.
 */
export type CallArgs<C extends Command> =
  Record<string, never> extends CommandArgs[C] ? [args?: CommandArgs[C]] : [args: CommandArgs[C]];

/** Stops a subscription. Safe to call more than once. */
export type Unsubscribe = () => void;

export type FileDropEvent =
  | { type: "enter" | "over" | "leave" }
  | { type: "drop"; paths: string[] };

/** The app's extra windows: the detached dictionary and chat. */
export type WindowLabel = "dictionary" | "chat";

export interface WindowOptions {
  /** A URL inside the app, such as "/?panel=chat&docId=3". */
  url: string;
  title: string;
  width: number;
  height: number;
}

export interface Platform {
  /**
   * Runs a command and resolves with its result. Commands, their arguments
   * and their results are generated from the engine (src/platform/generated.ts),
   * so a wrong name, argument or result type fails the type check.
   */
  call<C extends Command>(command: C, ...args: CallArgs<C>): Promise<CommandResults[C]>;

  /**
   * Subscribes to an app-wide event, sent by the engine (such as
   * "ai-split-progress") or by any window through `broadcast`.
   */
  on<T = unknown>(event: string, handler: (payload: T) => void): Unsubscribe;

  /** Sends an app-wide event to every window, this one included. */
  broadcast(event: string, payload?: unknown): Promise<void>;

  /** Asks the user to confirm something. Resolves true if they agree. */
  confirm(message: string, options: { title: string; kind?: "info" | "warning" | "error" }): Promise<boolean>;

  /** Reports files being dragged over and dropped on the window. */
  onFileDrop(handler: (event: FileDropEvent) => void): Unsubscribe;

  /** Whether one of the app's extra windows is open. */
  windowExists(label: WindowLabel): Promise<boolean>;

  /** Brings an open extra window to the front. Resolves false if it isn't open. */
  focusWindow(label: WindowLabel): Promise<boolean>;

  /** Opens an extra window. Check `windowExists` first. */
  openWindow(label: WindowLabel, options: WindowOptions): Promise<void>;

  /** Sets the window frame's light or dark look; null follows the system. */
  setWindowTheme(mode: "light" | "dark" | null): Promise<void>;

  /** The app's version, such as "0.1.0". */
  appVersion(): Promise<string>;
}
