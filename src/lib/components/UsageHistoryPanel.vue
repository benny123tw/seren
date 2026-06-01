<script setup lang="ts">
import type { WallpaperUsageEntry } from "../wallpaper-application";

defineProps<{
  history: WallpaperUsageEntry[];
}>();
</script>

<template>
  <section class="panel history-panel">
    <header class="panel-header">
      <h2>Usage history</h2>
      <span>{{ history.length }}</span>
    </header>
    <ol class="history-list">
      <li v-for="entry in history" :key="entry.id">
        <strong>{{ entry.wallpaper_id }}</strong>
        <span>{{ entry.applied_at }}</span>
      </li>
    </ol>
    <p v-if="!history.length" class="empty-copy">Applied wallpapers will appear here.</p>
  </section>
</template>
