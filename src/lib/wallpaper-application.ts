import { invokeCommand, type Invoke } from "./tauri";

export type DisplayTarget = "all_displays";

export interface PlatformResult {
  adapter: string;
  message: string;
}

export interface WallpaperUsageEntry {
  id: string;
  wallpaper_id: string;
  applied_at: string;
  display_target: DisplayTarget;
  platform_result: PlatformResult;
  previous_wallpaper_reference?: string | null;
}

export interface UsageHistoryFilter {
  wallpaper_id?: string | null;
  applied_after?: string | null;
  applied_before?: string | null;
}

export const applyWallpaper = (id: string, invoke: Invoke = invokeCommand) =>
  invoke<WallpaperUsageEntry>("apply_wallpaper", { request: { id } });

export const listUsageHistory = (filter: UsageHistoryFilter = {}, invoke: Invoke = invokeCommand) =>
  invoke<WallpaperUsageEntry[]>("list_usage_history", { filter });
