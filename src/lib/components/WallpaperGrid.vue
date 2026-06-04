<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useVirtualizer } from "@tanstack/vue-virtual";
import { useElementSize } from "@vueuse/core";
import { localAssetUrl } from "../asset-url";
import type { WallpaperItem } from "../wallpaper-library";

const props = defineProps<{
  wallpapers: WallpaperItem[];
  selectedId?: string | null;
}>();

defineEmits<{
  select: [wallpaper: WallpaperItem];
}>();

const parentRef = ref<HTMLElement | null>(null);
const gridGap = 12;
const cardTextHeight = 40;
const cardGap = 8;
const rowGap = 12;
const { width } = useElementSize(parentRef);
const columns = computed(() => (width.value < 520 ? 2 : 3));
const rowSize = computed(() => {
  const columnCount = columns.value;
  const availableWidth = Math.max(width.value - gridGap * (columnCount - 1), 0);
  const cardWidth = availableWidth / columnCount;
  const thumbnailHeight = cardWidth * (10 / 16);

  return Math.ceil(thumbnailHeight + cardGap + cardTextHeight + rowGap);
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
</script>

<template>
  <div ref="parentRef" class="grid-viewport">
    <div class="grid-spacer" :style="{ height: `${totalSize}px` }">
      <div
        v-for="row in virtualRows"
        :key="String(row.key)"
        class="grid-row"
        :style="{
          transform: `translateY(${row.start}px)`,
          gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`,
        }"
      >
        <button
          v-for="wallpaper in rowWallpapers(row.index)"
          :key="wallpaper.id"
          class="wallpaper-card"
          :class="{ 'wallpaper-card-active': selectedId === wallpaper.id }"
          type="button"
          @click="$emit('select', wallpaper)"
        >
          <span
            class="thumb"
            :style="{ background: wallpaper.dominant_colors[0]?.hex ?? '#24352d' }"
          >
            <img v-if="thumbnailUrl(wallpaper)" :src="thumbnailUrl(wallpaper)" alt="" />
          </span>
          <span class="card-meta">
            <span>{{ wallpaper.width }}x{{ wallpaper.height }}</span>
            <span>{{ wallpaper.tags.map((tag) => tag.name).join(", ") || "untagged" }}</span>
          </span>
        </button>
      </div>
    </div>
  </div>
</template>
