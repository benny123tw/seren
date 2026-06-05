<script setup lang="ts">
import {
  Folder,
  FolderInput,
  History,
  Images,
  RefreshCw,
  Search,
  SlidersHorizontal,
} from "@lucide/vue";

defineProps<{
  activeView: "inbox" | "library" | "history";
  sourceName: string;
  sourceCount: number;
  scanStatus: string;
  importing?: boolean;
}>();

defineEmits<{
  chooseSource: [];
  refreshSource: [];
  "update:activeView": [view: "inbox" | "library" | "history"];
}>();
</script>

<template>
  <header class="integrated-titlebar" data-tauri-drag-region>
    <div class="traffic-pocket" data-tauri-drag-region>
      <span class="traffic-space" aria-hidden="true"></span>
      <strong data-tauri-drag-region>Seren</strong>
    </div>

    <button class="source-capsule" type="button" :title="sourceName" @click="$emit('chooseSource')">
      <Folder :size="14" aria-hidden="true" />
      <strong>{{ sourceName }}</strong>
      <span>{{ sourceCount }}</span>
    </button>

    <div class="scan-capsule" data-tauri-drag-region>
      <span class="scan-pulse" :class="{ 'is-active': importing }" aria-hidden="true"></span>
      <strong>{{ scanStatus }}</strong>
    </div>

    <label class="command-search" aria-label="Search wallpapers">
      <Search :size="14" aria-hidden="true" />
      <input readonly tabindex="-1" value="" placeholder="Search arrives in the next pass" />
      <kbd>⌘K</kbd>
    </label>

    <nav class="mode-tabs" aria-label="Wallpaper workflow">
      <button
        type="button"
        :class="{ 'is-active': activeView === 'inbox' }"
        @click="$emit('update:activeView', 'inbox')"
      >
        <FolderInput :size="14" aria-hidden="true" />
        <span>Inbox</span>
      </button>
      <button
        type="button"
        :class="{ 'is-active': activeView === 'library' }"
        @click="$emit('update:activeView', 'library')"
      >
        <Images :size="14" aria-hidden="true" />
        <span>Library</span>
      </button>
      <button
        type="button"
        :class="{ 'is-active': activeView === 'history' }"
        @click="$emit('update:activeView', 'history')"
      >
        <History :size="14" aria-hidden="true" />
        <span>History</span>
      </button>
    </nav>

    <div class="title-tools">
      <button
        class="chrome-icon-button"
        :class="{ 'is-loading': importing }"
        type="button"
        :disabled="importing"
        title="Rescan source"
        @click="$emit('refreshSource')"
      >
        <RefreshCw :size="15" aria-hidden="true" />
      </button>
      <button class="chrome-icon-button" type="button" disabled title="Filters are visual-only for now">
        <SlidersHorizontal :size="15" aria-hidden="true" />
      </button>
    </div>
  </header>
</template>
