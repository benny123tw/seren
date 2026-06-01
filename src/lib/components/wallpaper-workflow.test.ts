// @vitest-environment happy-dom
import { createApp, nextTick, type Component } from "vue";
import { describe, expect, it } from "vitest";
import CollectionManager from "./CollectionManager.vue";
import UsageHistoryPanel from "./UsageHistoryPanel.vue";
import WallpaperDetail from "./WallpaperDetail.vue";
import WallpaperInbox from "./WallpaperInbox.vue";
import type { WallpaperUsageEntry } from "../wallpaper-application";
import type { WallpaperCollection, WallpaperItem } from "../wallpaper-library";

const mountComponent = (component: Component, props: Record<string, unknown>) => {
  const container = document.createElement("div");
  document.body.append(container);
  const app = createApp(component, props);
  app.mount(container);
  return {
    container,
    unmount: () => {
      app.unmount();
      container.remove();
    },
  };
};

const click = async (element: Element | null) => {
  expect(element).not.toBeNull();
  element?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
  await nextTick();
};

const setInputValue = async (input: HTMLInputElement | null, value: string) => {
  expect(input).not.toBeNull();
  if (!input) return;
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await nextTick();
};

const collection: WallpaperCollection = {
  id: "collection-focus",
  name: "Focus",
  description: "Quiet work",
  created_at: "2026-05-30T00:00:00Z",
  updated_at: "2026-05-30T00:00:00Z",
};

const wallpaper: WallpaperItem = {
  id: "wallpaper-1",
  status: "inbox",
  source_kind: "copied_file",
  source_path: "/Pictures/a.jpg",
  managed_asset_path: "/AppData/a.jpg",
  thumbnail_path: "/AppData/thumbs/a.jpg",
  width: 3840,
  height: 2160,
  aspect_ratio: 1.777,
  dominant_colors: [{ hex: "#24352d", red: 36, green: 53, blue: 45 }],
  content_hash: "hash",
  perceptual_hash: "phash",
  duplicate_group_id: null,
  quality_flags: [],
  tags: [],
  collection_ids: [],
  created_at: "2026-05-30T00:00:00Z",
  updated_at: "2026-05-30T00:00:00Z",
  accepted_at: null,
  rejected_at: null,
  last_applied_at: null,
  use_count: 0,
};

describe("wallpaper workflow components", () => {
  it("renders inbox review controls and emits review actions", async () => {
    const events: Record<string, unknown[][]> = {};
    const pushEvent = (name: string, payload: unknown[]) => {
      events[name] = [...(events[name] ?? []), payload];
    };
    const wrapper = mountComponent(WallpaperInbox, {
      items: [wallpaper],
      collections: [collection],
      selectedTags: ["calm"],
      selectedCollectionIds: [],
      onAccept: (item: WallpaperItem) => pushEvent("accept", [item]),
      onReject: (item: WallpaperItem) => pushEvent("reject", [item]),
      "onUpdate:selectedCollectionIds": (ids: string[]) =>
        pushEvent("update:selectedCollectionIds", [ids]),
    });

    expect(wrapper.container.textContent).toContain("Atmosphere tags");
    expect(wrapper.container.textContent).toContain("Focus");
    await click(wrapper.container.querySelector("button[title='Accept']"));
    await click(wrapper.container.querySelector("button[title='Reject']"));
    await click(wrapper.container.querySelector(".checkbox-root"));

    expect(events.accept?.[0]).toEqual([wallpaper]);
    expect(events.reject?.[0]).toEqual([wallpaper]);
    expect(events["update:selectedCollectionIds"]?.[0]).toEqual([["collection-focus"]]);
    wrapper.unmount();
  });

  it("supports collection create, edit, and delete controls", async () => {
    const events: Record<string, unknown[][]> = {};
    const pushEvent = (name: string, payload: unknown[]) => {
      events[name] = [...(events[name] ?? []), payload];
    };
    const wrapper = mountComponent(CollectionManager, {
      collections: [collection],
      onCreate: (name: string) => pushEvent("create", [name]),
      onDelete: (id: string) => pushEvent("delete", [id]),
    });

    await setInputValue(
      wrapper.container.querySelector("input[aria-label='Collection name']"),
      "Evening",
    );
    wrapper.container
      .querySelector("form.collection-form")
      ?.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    await nextTick();
    await click(wrapper.container.querySelector("button[title='Edit collection']"));
    await click(wrapper.container.querySelector("button[title='Delete collection']"));

    expect(events.create?.[0]).toEqual(["Evening"]);
    expect(document.body.textContent).toContain("Edit collection");
    expect(events.delete?.[0]).toEqual(["collection-focus"]);
    wrapper.unmount();
  });

  it("only enables wallpaper application for accepted wallpapers", async () => {
    const acceptedWallpaper: WallpaperItem = {
      ...wallpaper,
      status: "accepted",
      tags: [
        {
          id: "tag-calm",
          name: "calm",
          kind: "atmosphere",
          created_at: "2026-05-30T00:00:00Z",
        },
      ],
      accepted_at: "2026-05-30T00:01:00Z",
    };
    const events: unknown[][] = [];
    const wrapper = mountComponent(WallpaperDetail, {
      wallpaper: acceptedWallpaper,
      applying: false,
      onApply: (item: WallpaperItem) => events.push([item]),
    });

    await click(wrapper.container.querySelector(".apply-button"));

    expect(wrapper.container.textContent).toContain("calm");
    expect(events[0]).toEqual([acceptedWallpaper]);
    wrapper.unmount();
  });

  it("renders usage history newest-first data from command responses", () => {
    const history: WallpaperUsageEntry[] = [
      {
        id: "usage-2",
        wallpaper_id: "wallpaper-b",
        applied_at: "2026-05-30T10:00:00Z",
        display_target: "all_displays",
        platform_result: { adapter: "fake", message: "applied" },
        previous_wallpaper_reference: null,
      },
      {
        id: "usage-1",
        wallpaper_id: "wallpaper-a",
        applied_at: "2026-05-30T09:00:00Z",
        display_target: "all_displays",
        platform_result: { adapter: "fake", message: "applied" },
        previous_wallpaper_reference: null,
      },
    ];

    const wrapper = mountComponent(UsageHistoryPanel, { history });
    const entries = wrapper.container.querySelectorAll(".history-list li");

    expect(entries).toHaveLength(2);
    expect(entries[0]?.textContent).toContain("wallpaper-b");
    expect(entries[1]?.textContent).toContain("wallpaper-a");
    wrapper.unmount();
  });
});
