import { invokeCommand, type Invoke } from "./tauri";

export type WallpaperStatus = "inbox" | "accepted" | "rejected";
export type WallpaperSourceKind = "copied_file" | "watched_file";
export type TagKind = "atmosphere" | "technical" | "custom";
export type QualityFlagCode =
  | "too-small"
  | "unsupported-format"
  | "unreadable-file"
  | "aspect-mismatch"
  | "duplicate"
  | "missing-file";

export interface QualityFlag {
  code: QualityFlagCode;
  message: string;
}

export interface DominantColor {
  hex: string;
  red: number;
  green: number;
  blue: number;
}

export interface WallpaperTag {
  id: string;
  name: string;
  kind: TagKind;
  created_at: string;
}

export interface WallpaperItem {
  id: string;
  status: WallpaperStatus;
  source_kind: WallpaperSourceKind;
  source_path?: string | null;
  managed_asset_path?: string | null;
  thumbnail_path?: string | null;
  width: number;
  height: number;
  aspect_ratio: number;
  dominant_colors: DominantColor[];
  content_hash: string;
  perceptual_hash?: string | null;
  duplicate_group_id?: string | null;
  quality_flags: QualityFlag[];
  tags: WallpaperTag[];
  collection_ids: string[];
  created_at: string;
  updated_at: string;
  accepted_at?: string | null;
  rejected_at?: string | null;
  last_applied_at?: string | null;
  use_count: number;
}

export interface WallpaperCollection {
  id: string;
  name: string;
  description?: string | null;
  created_at: string;
  updated_at: string;
}

export interface ImportScanSummary {
  discovered: number;
  created: number;
  duplicate: number;
  unsupported: number;
  failed: number;
}

export interface WallpaperFilter {
  tag_names: string[];
  collection_ids: string[];
  quality_flags: QualityFlagCode[];
  min_aspect_ratio?: number | null;
  max_aspect_ratio?: number | null;
  query?: string | null;
  used_after?: string | null;
  used_before?: string | null;
}

export const emptyWallpaperFilter = (): WallpaperFilter => ({
  tag_names: [],
  collection_ids: [],
  quality_flags: [],
});

export const addImportSource = (path: string, invoke: Invoke = invokeCommand) =>
  invoke<ImportScanSummary>("add_import_source", { request: { path } });

export const listInbox = (invoke: Invoke = invokeCommand) => invoke<WallpaperItem[]>("list_inbox");

export const acceptWallpaper = (
  id: string,
  tags: string[],
  collectionIds: string[],
  invoke: Invoke = invokeCommand,
) =>
  invoke<WallpaperItem>("accept_wallpaper", {
    request: { id, tags, collection_ids: collectionIds },
  });

export const rejectWallpaper = (id: string, reason?: string, invoke: Invoke = invokeCommand) =>
  invoke<WallpaperItem>("reject_wallpaper", {
    request: { id, reason: reason ?? null },
  });

export const listWallpapers = (
  filter: WallpaperFilter = emptyWallpaperFilter(),
  invoke: Invoke = invokeCommand,
) => invoke<WallpaperItem[]>("list_wallpapers", { filter });

export const createCollection = (
  name: string,
  description?: string,
  invoke: Invoke = invokeCommand,
) =>
  invoke<WallpaperCollection>("create_collection", {
    request: { name, description: description ?? null },
  });

export const updateCollection = (
  id: string,
  name: string,
  description?: string,
  invoke: Invoke = invokeCommand,
) =>
  invoke<WallpaperCollection>("update_collection", {
    request: { id, name, description: description ?? null },
  });

export const listCollections = (invoke: Invoke = invokeCommand) =>
  invoke<WallpaperCollection[]>("list_collections");

export const deleteCollection = (id: string, invoke: Invoke = invokeCommand) =>
  invoke<void>("delete_collection", { id });

export const upsertTags = (names: string[], kind: TagKind, invoke: Invoke = invokeCommand) =>
  invoke<WallpaperTag[]>("upsert_tags", { request: { names, kind } });
