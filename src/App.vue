<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import {
  Check,
  FolderPlus,
  RefreshCw,
  Sparkles,
  X,
} from "@lucide/vue";
import { open } from "@tauri-apps/plugin-dialog";
import CollectionManager from "./lib/components/CollectionManager.vue";
import IntegratedTitlebar from "./lib/components/IntegratedTitlebar.vue";
import NavigationRail from "./lib/components/NavigationRail.vue";
import WallpaperContactSheet from "./lib/components/WallpaperContactSheet.vue";
import WallpaperInspectorShelf from "./lib/components/WallpaperInspectorShelf.vue";
import WallpaperReviewQueue from "./lib/components/WallpaperReviewQueue.vue";
import { localAssetUrl } from "./lib/asset-url";
import {
  acceptWallpaper,
  addImportSource,
  createCollection,
  deleteCollection,
  emptyWallpaperFilter,
  listCollections,
  listInbox,
  listWallpapers,
  rejectWallpaper,
  updateCollection,
  type WallpaperCollection,
  type WallpaperItem,
} from "./lib/wallpaper-library";
import {
  applyWallpaper,
  listUsageHistory,
  type WallpaperUsageEntry,
} from "./lib/wallpaper-application";

type ActiveView = "inbox" | "library" | "history";

const activeTab = ref<ActiveView>("inbox");
const showingLaunch = ref(true);
const showingAppShell = ref(false);
const importPath = ref("");
const statusMessage = ref("Ready");
const inbox = ref<WallpaperItem[]>([]);
const wallpapers = ref<WallpaperItem[]>([]);
const collections = ref<WallpaperCollection[]>([]);
const history = ref<WallpaperUsageEntry[]>([]);
const selected = ref<WallpaperItem | null>(null);
const reviewTags = ref<string[]>(["calm"]);
const reviewCollectionIds = ref<string[]>([]);
const pendingId = ref<string | null>(null);
const importing = ref(false);
const applying = ref(false);
const importSourceStorageKey = "seren.importSource";
const waitForPaint = async () => {
  await nextTick();
  await new Promise<void>((resolve) => window.requestAnimationFrame(() => resolve()));
};

const parentFolder = (path: string) => {
  const normalized = path.replaceAll("\\", "/");
  const index = normalized.lastIndexOf("/");
  return index > 0 ? normalized.slice(0, index) : "";
};

const folderName = (path: string) => {
  const normalized = path.replaceAll("\\", "/").replace(/\/$/, "");
  const index = normalized.lastIndexOf("/");
  return index >= 0 ? normalized.slice(index + 1) : normalized;
};

const currentSourceName = computed(() => {
  const path = importPath.value.trim();
  return path ? folderName(path) : "No source selected";
});

const sourceCount = computed(() => inbox.value.length + wallpapers.value.length);
const scanStatus = computed(() => {
  if (importing.value) return "Scanning source";
  if (!importPath.value.trim()) return "Choose source";
  return inbox.value.length ? `${inbox.value.length} waiting` : "Scan complete";
});
const reviewProgress = computed(() => {
  const total = sourceCount.value;
  if (!total) return 0;
  return Math.round((wallpapers.value.length / total) * 100);
});
const selectedInboxWallpaper = computed(() =>
  selected.value?.status === "inbox" ? selected.value : null,
);
const selectedAcceptedWallpaper = computed(() =>
  selected.value?.status === "accepted" ? selected.value : null,
);
const visibleWallpaper = computed(() => {
  if (activeTab.value === "inbox") return selectedInboxWallpaper.value;
  return selectedAcceptedWallpaper.value;
});
const visibleSourcePath = computed(() => visibleWallpaper.value?.source_path ?? "No wallpaper selected");
const visiblePreviewUrl = computed(() =>
  localAssetUrl(visibleWallpaper.value?.source_path ?? visibleWallpaper.value?.thumbnail_path),
);

const chooseDefaultSelection = () => {
  if (activeTab.value === "inbox") {
    selected.value = inbox.value[0] ?? null;
    return;
  }

  selected.value = wallpapers.value[0] ?? null;
};

const handleGlobalShortcut = (event: KeyboardEvent) => {
  if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "b") {
    event.preventDefault();
    activeTab.value = activeTab.value === "library" ? "inbox" : "library";
  }
};

const inferSourceFromWallpapers = (items: WallpaperItem[]) => {
  const folders = items
    .map((item) => item.source_path)
    .filter((path): path is string => Boolean(path))
    .map(parentFolder)
    .filter(Boolean);
  if (!folders.length) return "";

  return folders.reduce((common, folder) => {
    while (common && folder !== common && !folder.startsWith(`${common}/`)) {
      common = parentFolder(common);
    }
    return common;
  });
};

const importSource = async (path: string) => {
  importing.value = true;
  try {
    window.localStorage.setItem(importSourceStorageKey, path);
    statusMessage.value = "Scanning source...";
    await waitForPaint();
    const summary = await addImportSource(path);
    statusMessage.value = `${summary.discovered} scanned, ${summary.created} added, ${summary.duplicate} duplicate, ${summary.unsupported} unsupported, ${summary.failed} failed`;
    await loadLibrary();
  } finally {
    importing.value = false;
  }
};

const loadLibrary = async () => {
  const [nextInbox, nextWallpapers, nextHistory] = await Promise.all([
    listInbox(),
    listWallpapers(emptyWallpaperFilter()),
    listUsageHistory(),
  ]);
  const nextCollections = await listCollections();
  inbox.value = nextInbox;
  wallpapers.value = nextWallpapers;
  history.value = nextHistory;
  collections.value = nextCollections;
  if (!importPath.value.trim()) {
    const inferredSource = inferSourceFromWallpapers([...nextInbox, ...nextWallpapers]);
    if (inferredSource) {
      importPath.value = inferredSource;
      window.localStorage.setItem(importSourceStorageKey, inferredSource);
    }
  }
  reviewCollectionIds.value = reviewCollectionIds.value.filter((id) =>
    nextCollections.some((collection) => collection.id === id),
  );
  if (selected.value) {
    selected.value =
      nextInbox.find((item) => item.id === selected.value?.id) ??
      nextWallpapers.find((item) => item.id === selected.value?.id) ??
      null;
  }

  if (!selected.value) {
    chooseDefaultSelection();
  } else if (activeTab.value === "inbox" && selected.value.status !== "inbox") {
    chooseDefaultSelection();
  } else if (activeTab.value !== "inbox" && selected.value.status !== "accepted") {
    chooseDefaultSelection();
  }
};

watch(activeTab, () => {
  if (activeTab.value === "inbox") {
    if (selected.value?.status !== "inbox") {
      selected.value = inbox.value[0] ?? null;
    }
  } else {
    if (selected.value?.status !== "accepted") {
      selected.value = wallpapers.value[0] ?? null;
    }
  }
});

const refreshImportSource = async () => {
  const path = importPath.value.trim();
  if (!path) {
    statusMessage.value = "Choose an import source to rescan";
    await loadLibrary();
    return;
  }
  await importSource(path);
};

const chooseImportSource = async () => {
  if (importing.value) return;
  try {
    const selectedPath = await open({
      directory: true,
      multiple: false,
      title: "Choose wallpaper folder",
    });
    if (!selectedPath || Array.isArray(selectedPath)) return;
    importPath.value = selectedPath;
    await importSource(selectedPath);
  } catch (error) {
    statusMessage.value =
      error instanceof Error ? error.message : "Unable to open the source picker";
  }
};

const accept = async (wallpaper: WallpaperItem) => {
  pendingId.value = wallpaper.id;
  try {
    await acceptWallpaper(
      wallpaper.id,
      reviewTags.value.map((tag) => tag.trim()).filter(Boolean),
      reviewCollectionIds.value,
    );
    await loadLibrary();
  } finally {
    pendingId.value = null;
  }
};

const reject = async (wallpaper: WallpaperItem) => {
  pendingId.value = wallpaper.id;
  try {
    await rejectWallpaper(wallpaper.id, "not for this library");
    await loadLibrary();
  } finally {
    pendingId.value = null;
  }
};

const createAtmosphereCollection = async (name: string) => {
  const collection = await createCollection(name);
  collections.value = [...collections.value, collection];
};

const renameCollection = async (id: string, name: string, description?: string | null) => {
  await updateCollection(id, name, description ?? undefined);
  await loadLibrary();
};

const removeCollection = async (id: string) => {
  await deleteCollection(id);
  collections.value = collections.value.filter((collection) => collection.id !== id);
  reviewCollectionIds.value = reviewCollectionIds.value.filter(
    (collectionId) => collectionId !== id,
  );
};

const applySelected = async (wallpaper: WallpaperItem) => {
  applying.value = true;
  try {
    await applyWallpaper(wallpaper.id);
    statusMessage.value = "Wallpaper applied";
    await loadLibrary();
  } finally {
    applying.value = false;
  }
};

onMounted(() => {
  importPath.value = window.localStorage.getItem(importSourceStorageKey) ?? "";
  window.addEventListener("keydown", handleGlobalShortcut);
  loadLibrary()
    .catch((error) => {
      statusMessage.value = error instanceof Error ? error.message : "Unable to load library";
    })
    .finally(() => {
      window.setTimeout(() => {
        showingLaunch.value = false;
        showingAppShell.value = true;
      }, 720);
    });
});

onUnmounted(() => {
  window.removeEventListener("keydown", handleGlobalShortcut);
});
</script>

<template>
  <main class="seren-window">
    <Transition name="launch-screen">
      <section v-if="showingLaunch" class="launch-screen" aria-label="Seren is launching">
        <div class="launch-logo" data-tauri-drag-region>
          <Sparkles :size="42" aria-hidden="true" />
          <span>Seren</span>
        </div>
      </section>
    </Transition>
    <Transition name="app-shell">
      <section v-if="showingAppShell" class="integrated-shell">
        <IntegratedTitlebar
          v-model:active-view="activeTab"
          :source-name="currentSourceName"
          :source-count="sourceCount"
          :scan-status="scanStatus"
          :importing="importing"
          @choose-source="chooseImportSource"
          @refresh-source="refreshImportSource"
        />

        <div class="app-surface" :class="`is-${activeTab}`">
          <NavigationRail
            v-model:active-view="activeTab"
            :inbox-count="inbox.length"
            :library-count="wallpapers.length"
            :history-count="history.length"
            :review-progress="reviewProgress"
            @choose-source="chooseImportSource"
          />

          <section class="stage" aria-label="Wallpaper workspace">
            <header class="stage-topline">
              <div class="stage-title">
                <span class="micro-label">{{ activeTab }}</span>
                <h1>
                  {{
                    activeTab === "inbox"
                      ? "Review the next desktop mood"
                      : activeTab === "library"
                        ? "Browse accepted wallpaper moods"
                        : "Restore a previous desktop mood"
                  }}
                </h1>
                <p>{{ statusMessage }}</p>
              </div>
              <div v-if="activeTab === 'inbox' && selectedInboxWallpaper" class="stage-actions">
                <button
                  class="quiet-action"
                  type="button"
                  :disabled="pendingId === selectedInboxWallpaper.id"
                  @click="reject(selectedInboxWallpaper)"
                >
                  <X :size="15" aria-hidden="true" />
                  <span>Reject</span>
                </button>
                <button
                  class="primary-action"
                  type="button"
                  :disabled="pendingId === selectedInboxWallpaper.id"
                  @click="accept(selectedInboxWallpaper)"
                >
                  <Check :size="15" aria-hidden="true" />
                  <span>Accept</span>
                </button>
              </div>
              <div v-else-if="activeTab === 'inbox'" class="stage-actions">
                <button
                  class="primary-action"
                  :class="{ 'is-loading': importing }"
                  type="button"
                  :disabled="importing"
                  @click="refreshImportSource"
                >
                  <RefreshCw :size="15" aria-hidden="true" />
                  <span>Rescan</span>
                </button>
              </div>
            </header>

            <div v-if="activeTab === 'inbox'" class="review-surface">
              <div class="review-column">
                <WallpaperReviewQueue
                  :items="inbox"
                  :selected-id="selected?.id"
                  v-model:selected-tags="reviewTags"
                  v-model:selected-collection-ids="reviewCollectionIds"
                  :collections="collections"
                  :pending-id="pendingId"
                  @accept="accept"
                  @reject="reject"
                  @select="selected = $event"
                />
              </div>

              <section class="preview-deck" aria-label="Selected wallpaper preview">
                <div
                  class="preview-art"
                  :class="{ 'is-empty': !visibleWallpaper }"
                  :style="{ background: visibleWallpaper?.dominant_colors[0]?.hex ?? '#24352d' }"
                >
                  <img v-if="visiblePreviewUrl" :src="visiblePreviewUrl" alt="" />
                  <div v-else class="preview-empty-copy">
                    <Sparkles :size="24" aria-hidden="true" />
                    <strong>Inbox clear</strong>
                    <span>Accepted wallpapers stay in Library until a new source scan adds review items.</span>
                  </div>
                </div>
                <div class="preview-meta">
                  <div>
                    <strong>{{
                      visibleWallpaper
                        ? `${visibleWallpaper.width}x${visibleWallpaper.height}`
                        : "No wallpaper selected"
                    }}</strong>
                    <span>{{ visibleSourcePath }}</span>
                  </div>
                  <div v-if="visibleWallpaper" class="tag-row">
                    <span v-for="tag in visibleWallpaper?.tags ?? []" :key="tag.id">{{ tag.name }}</span>
                    <span v-if="!(visibleWallpaper?.tags.length)">untagged</span>
                  </div>
                </div>
              </section>
            </div>

            <div v-else-if="activeTab === 'library'" class="library-surface">
              <WallpaperContactSheet
                density="gallery"
                :wallpapers="wallpapers"
                :selected-id="visibleWallpaper?.id"
                @select="selected = $event"
              />
              <section class="collection-dock">
                <CollectionManager
                  :collections="collections"
                  @create="createAtmosphereCollection"
                  @rename="renameCollection"
                  @delete="removeCollection"
                />
              </section>
            </div>

            <section v-else class="history-surface">
              <header class="section-head">
                <div>
                  <span class="micro-label">Usage history</span>
                  <h2>{{ history.length }} applied wallpapers</h2>
                </div>
              </header>
              <ol v-if="history.length" class="history-timeline">
                <li v-for="entry in history" :key="entry.id">
                  <span class="history-dot" aria-hidden="true"></span>
                  <div>
                    <strong>{{ entry.wallpaper_id }}</strong>
                    <small>{{ entry.applied_at }}</small>
                    <p>{{ entry.platform_result.message }}</p>
                  </div>
                </li>
              </ol>
              <p v-else class="empty-state-copy">Applied wallpapers will appear here.</p>
            </section>

            <section v-if="!importPath.trim() && !sourceCount" class="source-setup-card">
              <div>
                <span class="micro-label">Source setup</span>
                <h2>Choose a wallpaper folder to begin.</h2>
                <p>Seren will scan supported images, place new items in Inbox, and keep duplicates out of your review queue.</p>
              </div>
              <button class="primary-action" type="button" :disabled="importing" @click="chooseImportSource">
                <FolderPlus :size="16" aria-hidden="true" />
                <span>Choose folder</span>
              </button>
            </section>
          </section>

          <WallpaperInspectorShelf
            :wallpaper="visibleWallpaper"
            :collections="collections"
            :applying="applying"
            @apply="applySelected"
          />
        </div>

        <footer class="statusbar">
          <span>{{ statusMessage }}</span>
          <span>{{ currentSourceName }}</span>
          <span>⌘B toggles Inbox/Library</span>
        </footer>
      </section>
    </Transition>
  </main>
</template>
