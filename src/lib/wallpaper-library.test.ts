import { describe, expect, it } from "vitest";
import {
  acceptWallpaper,
  addImportSource,
  createCollection,
  deleteCollection,
  emptyWallpaperFilter,
  listCollections,
  listWallpapers,
  updateCollection,
  upsertTags,
} from "./wallpaper-library";
import type { Invoke } from "./tauri";

describe("wallpaper library command bindings", () => {
  it("sends typed request shapes to Tauri commands", async () => {
    const calls: Array<[string, Record<string, unknown> | undefined]> = [];
    const invoke: Invoke = async <T>(command: string, args?: Record<string, unknown>) => {
      calls.push([command, args]);
      return {} as T;
    };

    await addImportSource("/wallpapers", invoke);
    await acceptWallpaper("wallpaper-1", ["calm"], ["collection-focus"], invoke);
    await listWallpapers(
      {
        ...emptyWallpaperFilter(),
        tag_names: ["calm"],
        collection_ids: ["collection-focus"],
      },
      invoke,
    );
    await createCollection("Focus", "Quiet work", invoke);
    await updateCollection("collection-focus", "Deep Focus", "Less visual noise", invoke);
    await listCollections(invoke);
    await deleteCollection("collection-focus", invoke);
    await upsertTags(["Calm"], "atmosphere", invoke);

    expect(calls[0]).toEqual([
      "add_import_source",
      {
        request: { path: "/wallpapers" },
      },
    ]);
    expect(calls[1]).toEqual([
      "accept_wallpaper",
      {
        request: {
          id: "wallpaper-1",
          tags: ["calm"],
          collection_ids: ["collection-focus"],
        },
      },
    ]);
    expect(calls[2]).toEqual([
      "list_wallpapers",
      {
        filter: {
          tag_names: ["calm"],
          collection_ids: ["collection-focus"],
          quality_flags: [],
        },
      },
    ]);
    expect(calls[3]).toEqual([
      "create_collection",
      {
        request: { name: "Focus", description: "Quiet work" },
      },
    ]);
    expect(calls[4]).toEqual([
      "update_collection",
      {
        request: {
          id: "collection-focus",
          name: "Deep Focus",
          description: "Less visual noise",
        },
      },
    ]);
    expect(calls[5]).toEqual(["list_collections", undefined]);
    expect(calls[6]).toEqual([
      "delete_collection",
      {
        id: "collection-focus",
      },
    ]);
    expect(calls[7]).toEqual([
      "upsert_tags",
      {
        request: { names: ["Calm"], kind: "atmosphere" },
      },
    ]);
  });
});
