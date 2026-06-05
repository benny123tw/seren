<script setup lang="ts">
import { Clock3, FolderInput, Images, Library, Plus, Sparkles } from "@lucide/vue";

defineProps<{
  activeView: "inbox" | "library" | "history";
  inboxCount: number;
  libraryCount: number;
  historyCount: number;
  reviewProgress: number;
}>();

defineEmits<{
  chooseSource: [];
  "update:activeView": [view: "inbox" | "library" | "history"];
}>();
</script>

<template>
  <aside class="app-rail" aria-label="Primary navigation">
    <div class="rail-mark" aria-hidden="true">
      <Sparkles :size="19" />
    </div>

    <nav class="rail-buttons">
      <button
        class="rail-button"
        :class="{ 'is-active': activeView === 'inbox' }"
        type="button"
        :title="`${inboxCount} inbox wallpapers`"
        @click="$emit('update:activeView', 'inbox')"
      >
        <FolderInput :size="16" aria-hidden="true" />
        <span>Inbox</span>
      </button>
      <button
        class="rail-button"
        :class="{ 'is-active': activeView === 'library' }"
        type="button"
        :title="`${libraryCount} accepted wallpapers`"
        @click="$emit('update:activeView', 'library')"
      >
        <Images :size="16" aria-hidden="true" />
        <span>Library</span>
      </button>
      <button class="rail-button" type="button" title="Add source" @click="$emit('chooseSource')">
        <Plus :size="16" aria-hidden="true" />
        <span>Source</span>
      </button>
      <button
        class="rail-button"
        :class="{ 'is-active': activeView === 'history' }"
        type="button"
        :title="`${historyCount} usage entries`"
        @click="$emit('update:activeView', 'history')"
      >
        <Clock3 :size="16" aria-hidden="true" />
        <span>Used</span>
      </button>
    </nav>

    <div class="rail-meter" aria-label="Review progress">
      <Library :size="14" aria-hidden="true" />
      <span class="meter-track"><span :style="{ height: `${reviewProgress}%` }"></span></span>
      <strong>{{ reviewProgress }}%</strong>
    </div>
  </aside>
</template>
