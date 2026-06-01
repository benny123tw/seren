import { describe, expect, it } from "vitest";
import { applyWallpaper, listUsageHistory } from "./wallpaper-application";
import type { Invoke } from "./tauri";

describe("wallpaper application command bindings", () => {
  it("sends platform-neutral application requests", async () => {
    const calls: Array<[string, Record<string, unknown> | undefined]> = [];
    const invoke: Invoke = async <T>(command: string, args?: Record<string, unknown>) => {
      calls.push([command, args]);
      return {} as T;
    };

    await applyWallpaper("wallpaper-1", invoke);
    await listUsageHistory({ wallpaper_id: "wallpaper-1" }, invoke);

    expect(calls[0]).toEqual([
      "apply_wallpaper",
      {
        request: { id: "wallpaper-1" },
      },
    ]);
    expect(calls[1]).toEqual([
      "list_usage_history",
      {
        filter: { wallpaper_id: "wallpaper-1" },
      },
    ]);
  });
});
