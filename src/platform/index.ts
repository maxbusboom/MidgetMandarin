// Import the platform from here, never from @tauri-apps directly.
import { tauriPlatform } from "./tauri";
import type { Platform } from "./types";

export type { Command, FileDropEvent, Platform, Unsubscribe, WindowLabel, WindowOptions } from "./types";

// Only the desktop implementation exists so far. The web one will be chosen
// here, so no other file needs to know which platform it runs on.
export const platform: Platform = tauriPlatform;
