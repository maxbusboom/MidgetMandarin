// Import the platform from here, never from @tauri-apps directly.
import { tauriPlatform } from "./tauri";
import type { Platform } from "./types";

export type { CallArgs, Command, FileDropEvent, Platform, Unsubscribe, WindowLabel, WindowOptions } from "./types";
// The engine's types (generated from the Rust): LibraryEntry, LookupResult, …
export type * from "./generated";

// Only the desktop implementation exists so far. The web one will be chosen
// here, so no other file needs to know which platform it runs on.
export const platform: Platform = tauriPlatform;
