<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useVirtualizer } from "@tanstack/vue-virtual";
import { useElementSize } from "@vueuse/core";
import { localAssetUrl } from "../asset-url";
import type { WallpaperItem } from "../wallpaper-library";

const props = defineProps<{
  wallpapers: WallpaperItem[];
  selectedId?: string | null;
  density?: "compact" | "gallery";
}>();

defineEmits<{
  select: [wallpaper: WallpaperItem];
}>();

const parentRef = ref<HTMLElement | null>(null);
const isGallery = computed(() => props.density === "gallery");
const gap = computed(() => (isGallery.value ? 14 : 10));
const textHeight = computed(() => (isGallery.value ? 46 : 38));
const rowGap = computed(() => (isGallery.value ? 14 : 10));
const { width } = useElementSize(parentRef);
const columns = computed(() => {
  if (isGallery.value) {
    if (width.value < 500) return 2;
    if (width.value < 820) return 3;
    if (width.value < 1120) return 4;
    return 5;
  }
  if (width.value < 520) return 2;
  if (width.value < 760) return 3;
  if (width.value < 980) return 4;
  if (width.value < 1220) return 5;
  return 6;
});
const rowSize = computed(() => {
  const columnCount = columns.value;
  const availableWidth = Math.max(width.value - gap.value * (columnCount - 1), 0);
  const cardWidth = availableWidth / columnCount;
  return Math.ceil(cardWidth * (10 / 16) + textHeight.value + rowGap.value + 10);
});
const rowCount = computed(() => Math.ceil(props.wallpapers.length / columns.value));

const rowVirtualizer = useVirtualizer(
  computed(() => ({
    count: rowCount.value,
    getScrollElement: () => parentRef.value,
    estimateSize: () => rowSize.value,
    overscan: 4,
  })),
);

watch(rowSize, (size) => {
  for (let index = 0; index < rowCount.value; index += 1) {
    rowVirtualizer.value.resizeItem(index, size);
  }
});

const virtualRows = computed(() => rowVirtualizer.value.getVirtualItems());
const totalSize = computed(() => rowVirtualizer.value.getTotalSize());
const rowWallpapers = (rowIndex: number) => {
  const start = rowIndex * columns.value;
  return props.wallpapers.slice(start, start + columns.value);
};
const thumbnailUrl = (wallpaper: WallpaperItem) => localAssetUrl(wallpaper.thumbnail_path);
const wallpaperTags = (wallpaper: WallpaperItem) =>
  wallpaper.tags.map((tag) => tag.name).join(", ") || "untagged";
</script>

<template>
  <section class="contact-sheet" :class="{ 'is-gallery': isGallery }">
    <header class="section-head">
      <div>
        <span class="micro-label">Library contact sheet</span>
        <h2>{{ wallpapers.length }} accepted wallpapers</h2>
      </div>
    </header>

    <div v-if="wallpapers.length" ref="parentRef" class="contact-viewport">
      <div class="contact-spacer" :style="{ height: `${totalSize}px` }">
        <div
          v-for="row in virtualRows"
          :key="String(row.key)"
            class="contact-row"
            :style="{
              transform: `translateY(${row.start}px)`,
              gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`,
              gap: `${gap}px`,
            }"
        >
          <button
            v-for="wallpaper in rowWallpapers(row.index)"
            :key="wallpaper.id"
            class="contact-card"
            :class="{ 'is-selected': selectedId === wallpaper.id }"
            type="button"
            @click="$emit('select', wallpaper)"
          >
            <span
              class="contact-thumb"
              :style="{ background: wallpaper.dominant_colors[0]?.hex ?? '#24352d' }"
            >
              <img v-if="thumbnailUrl(wallpaper)" :src="thumbnailUrl(wallpaper)" alt="" />
            </span>
            <span class="contact-copy">
              <strong>{{ wallpaper.width }}x{{ wallpaper.height }}</strong>
              <small>{{ wallpaperTags(wallpaper) }}</small>
            </span>
          </button>
        </div>
      </div>
    </div>
    <p v-else class="empty-state-copy">Accepted wallpapers will appear here.</p>
  </section>
</template>
