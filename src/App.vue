<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref } from "vue";
import { TabsContent, TabsIndicator, TabsList, TabsRoot, TabsTrigger } from "reka-ui";
import {
  Folder,
  FolderInput,
  FolderPlus,
  History,
  Images,
  PanelLeftClose,
  PanelLeftOpen,
  RefreshCw,
  Settings2,
  Sparkles,
} from "@lucide/vue";
import { open } from "@tauri-apps/plugin-dialog";
import CollectionManager from "./lib/components/CollectionManager.vue";
import UsageHistoryPanel from "./lib/components/UsageHistoryPanel.vue";
import WallpaperDetail from "./lib/components/WallpaperDetail.vue";
import WallpaperInbox from "./lib/components/WallpaperInbox.vue";
import WallpaperLibrary from "./lib/components/WallpaperLibrary.vue";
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

const activeTab = ref("inbox");
const showingLaunch = ref(true);
const showingAppShell = ref(false);
const showingSidebar = ref(true);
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
const showingSourceManager = ref(false);
const peekingSidebar = ref(false);
const importSourceStorageKey = "seren.importSource";
const sidebarStorageKey = "seren.showingSidebar";
let sidebarPeekTimeout: number | undefined;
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

const sidebarToggleLabel = computed(() => (showingSidebar.value ? "Hide sidebar" : "Show sidebar"));

const clearSidebarPeekTimeout = () => {
  if (sidebarPeekTimeout === undefined) return;
  window.clearTimeout(sidebarPeekTimeout);
  sidebarPeekTimeout = undefined;
};

const revealSidebarPeek = () => {
  if (showingSidebar.value) return;
  clearSidebarPeekTimeout();
  peekingSidebar.value = true;
};

const scheduleHideSidebarPeek = () => {
  if (showingSidebar.value) return;
  clearSidebarPeekTimeout();
  sidebarPeekTimeout = window.setTimeout(() => {
    peekingSidebar.value = false;
    sidebarPeekTimeout = undefined;
  }, 140);
};

const toggleSidebar = () => {
  clearSidebarPeekTimeout();
  showingSidebar.value = !showingSidebar.value;
  peekingSidebar.value = false;
  window.localStorage.setItem(sidebarStorageKey, String(showingSidebar.value));
};

const handleGlobalShortcut = (event: KeyboardEvent) => {
  if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "b") {
    event.preventDefault();
    toggleSidebar();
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
      selected.value;
  }
};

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
  showingSidebar.value = window.localStorage.getItem(sidebarStorageKey) !== "false";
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
  clearSidebarPeekTimeout();
  window.removeEventListener("keydown", handleGlobalShortcut);
});
</script>

<template>
  <main class="min-h-screen text-stone-100">
    <div class="window-drag-region" data-tauri-drag-region aria-hidden="true"></div>
    <button
      v-if="showingAppShell"
      class="titlebar-sidebar-toggle"
      type="button"
      :title="`${sidebarToggleLabel} (⌘B)`"
      :aria-label="sidebarToggleLabel"
      :aria-expanded="showingSidebar"
      aria-controls="seren-sidebar"
      @click="toggleSidebar"
      @mouseenter="revealSidebarPeek"
      @mouseleave="scheduleHideSidebarPeek"
      @focus="revealSidebarPeek"
      @blur="scheduleHideSidebarPeek"
    >
      <PanelLeftClose v-if="showingSidebar" :size="15" aria-hidden="true" />
      <PanelLeftOpen v-else :size="15" aria-hidden="true" />
    </button>
    <p
      v-if="showingAppShell"
      class="titlebar-window-title"
      :class="{ 'is-offset-by-sidebar': showingSidebar }"
    >
      Wallpaper management
    </p>
    <Transition name="launch-screen">
      <section v-if="showingLaunch" class="launch-screen" aria-label="Seren is launching">
        <div class="launch-logo" data-tauri-drag-region>
          <Sparkles :size="42" aria-hidden="true" />
          <span>Seren</span>
        </div>
      </section>
    </Transition>
    <Transition name="app-shell">
      <section
        v-if="showingAppShell"
        class="app-shell"
        :class="{
          'is-sidebar-hidden': !showingSidebar,
          'is-sidebar-peeking': peekingSidebar && !showingSidebar,
        }"
      >
        <aside
          id="seren-sidebar"
          class="sidebar"
          @mouseenter="revealSidebarPeek"
          @mouseleave="scheduleHideSidebarPeek"
        >
          <nav class="sidebar-nav" aria-label="Wallpaper sources">
            <section class="sidebar-section">
              <p class="sidebar-heading">Sources</p>
              <button
                class="sidebar-item sidebar-item-primary"
                type="button"
                :disabled="importing"
                @click="chooseImportSource"
              >
                <FolderPlus :size="16" aria-hidden="true" />
                <span>Add source folder</span>
              </button>
              <button
                class="sidebar-item"
                :class="{ 'is-loading': importing }"
                type="button"
                :disabled="importing || !importPath.trim()"
                @click="refreshImportSource"
              >
                <RefreshCw :size="16" aria-hidden="true" />
                <span>Rescan source</span>
              </button>
              <button
                class="sidebar-item"
                type="button"
                :aria-expanded="showingSourceManager"
                @click="showingSourceManager = !showingSourceManager"
              >
                <Settings2 :size="16" aria-hidden="true" />
                <span>Manage sources</span>
              </button>

              <div v-if="showingSourceManager" class="source-summary">
                <div>
                  <Folder :size="15" aria-hidden="true" />
                  <strong>{{ currentSourceName }}</strong>
                </div>
                <p>{{ importPath.trim() || "Choose a folder to begin." }}</p>
              </div>
            </section>
          </nav>

          <p class="status-line sidebar-status">{{ statusMessage }}</p>
        </aside>

        <TabsRoot v-model="activeTab" class="workspace">
          <header class="workspace-command-bar">
            <h1 class="sr-only">Wallpaper management</h1>
            <div class="workspace-metrics" aria-label="Wallpaper library summary">
              <div>
                <span>Inbox</span>
                <strong>{{ inbox.length }}</strong>
              </div>
              <div>
                <span>Library</span>
                <strong>{{ wallpapers.length }}</strong>
              </div>
              <div>
                <span>Used</span>
                <strong>{{ history.length }}</strong>
              </div>
            </div>
            <TabsList class="tab-list" aria-label="Wallpaper workflow">
              <TabsTrigger class="tab-trigger" value="inbox">
                <FolderInput :size="16" aria-hidden="true" />
                <span>Inbox</span>
              </TabsTrigger>
              <TabsTrigger class="tab-trigger" value="library">
                <Images :size="16" aria-hidden="true" />
                <span>Library</span>
              </TabsTrigger>
              <TabsTrigger class="tab-trigger" value="history">
                <History :size="16" aria-hidden="true" />
                <span>History</span>
              </TabsTrigger>
              <TabsIndicator class="tab-indicator" />
            </TabsList>
            <button
              class="refresh-button"
              :class="{ 'is-loading': importing }"
              type="button"
              :title="importPath.trim() ? 'Rescan import source' : 'Refresh library'"
              :disabled="importing"
              @click="refreshImportSource"
            >
              <RefreshCw :size="16" aria-hidden="true" />
            </button>
          </header>

          <TabsContent value="inbox" class="workflow-grid">
            <WallpaperInbox
              :items="inbox"
              v-model:selected-tags="reviewTags"
              v-model:selected-collection-ids="reviewCollectionIds"
              :collections="collections"
              :pending-id="pendingId"
              @accept="accept"
              @reject="reject"
              @select="selected = $event"
            />
            <WallpaperDetail :wallpaper="selected" :applying="applying" @apply="applySelected" />
          </TabsContent>

          <TabsContent value="library" class="workflow-grid">
            <WallpaperLibrary
              :wallpapers="wallpapers"
              :selected-id="selected?.id"
              @select="selected = $event"
            />
            <div class="side-stack">
              <CollectionManager
                :collections="collections"
                @create="createAtmosphereCollection"
                @rename="renameCollection"
                @delete="removeCollection"
              />
              <WallpaperDetail :wallpaper="selected" :applying="applying" @apply="applySelected" />
            </div>
          </TabsContent>

          <TabsContent value="history">
            <UsageHistoryPanel :history="history" />
          </TabsContent>
        </TabsRoot>
      </section>
    </Transition>
  </main>
</template>
