<script setup lang="ts">
import type { WallpaperItem } from "../wallpaper-library";
import WallpaperGrid from "./WallpaperGrid.vue";

defineProps<{
  wallpapers: WallpaperItem[];
  selectedId?: string | null;
}>();

defineEmits<{
  select: [wallpaper: WallpaperItem];
}>();
</script>

<template>
  <section class="panel library-panel">
    <header class="panel-header">
      <h2>Library</h2>
      <span>{{ wallpapers.length }}</span>
    </header>
    <WallpaperGrid
      :wallpapers="wallpapers"
      :selected-id="selectedId"
      @select="$emit('select', $event)"
    />
    <p v-if="!wallpapers.length" class="empty-copy">Accepted wallpapers will appear here.</p>
  </section>
</template>
