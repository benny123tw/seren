<script setup lang="ts">
import { computed } from "vue";
import { localAssetUrl } from "../asset-url";
import type { WallpaperItem } from "../wallpaper-library";
import ApplyWallpaperButton from "./ApplyWallpaperButton.vue";

const props = defineProps<{
  wallpaper?: WallpaperItem | null;
  applying?: boolean;
}>();

defineEmits<{
  apply: [wallpaper: WallpaperItem];
}>();

const previewUrl = computed(() =>
  localAssetUrl(props.wallpaper?.source_path ?? props.wallpaper?.thumbnail_path),
);
</script>

<template>
  <aside class="panel detail-panel">
    <template v-if="wallpaper">
      <div
        class="detail-preview"
        :style="{ background: wallpaper.dominant_colors[0]?.hex ?? '#24352d' }"
      >
        <img v-if="previewUrl" :src="previewUrl" alt="" />
      </div>
      <dl class="detail-list">
        <div>
          <dt>Status</dt>
          <dd>{{ wallpaper.status }}</dd>
        </div>
        <div>
          <dt>Size</dt>
          <dd>{{ wallpaper.width }}x{{ wallpaper.height }}</dd>
        </div>
        <div>
          <dt>Used</dt>
          <dd>{{ wallpaper.use_count }}</dd>
        </div>
      </dl>
      <div class="tag-row">
        <span v-for="tag in wallpaper.tags" :key="tag.id">{{ tag.name }}</span>
      </div>
      <ApplyWallpaperButton
        :disabled="wallpaper.status !== 'accepted'"
        :pending="applying"
        @apply="$emit('apply', wallpaper)"
      />
    </template>
    <p v-else class="quiet-copy">Select a wallpaper to inspect it.</p>
  </aside>
</template>
