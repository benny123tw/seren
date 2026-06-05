<script setup lang="ts">
import { ExternalLink, Plus } from "@lucide/vue";
import { computed } from "vue";
import { localAssetUrl } from "../asset-url";
import type { WallpaperCollection, WallpaperItem } from "../wallpaper-library";
import ApplyWallpaperButton from "./ApplyWallpaperButton.vue";

const props = defineProps<{
  wallpaper?: WallpaperItem | null;
  collections: WallpaperCollection[];
  applying?: boolean;
}>();

defineEmits<{
  apply: [wallpaper: WallpaperItem];
}>();

const previewUrl = computed(() =>
  localAssetUrl(props.wallpaper?.source_path ?? props.wallpaper?.thumbnail_path),
);
const sourcePath = computed(() => props.wallpaper?.source_path ?? "No wallpaper selected");
const suggestedCollection = computed(() => props.collections[0]);
const tags = computed(() => props.wallpaper?.tags ?? []);
const colors = computed(() => props.wallpaper?.dominant_colors.slice(0, 5) ?? []);
const statusLabel = computed(() => props.wallpaper?.status ?? "None");
const sizeLabel = computed(() =>
  props.wallpaper ? `${props.wallpaper.width}x${props.wallpaper.height}` : "No selection",
);
const ratioLabel = computed(() =>
  props.wallpaper ? props.wallpaper.aspect_ratio.toFixed(2) : "No selection",
);
</script>

<template>
  <aside class="inspector-shelf" aria-label="Wallpaper inspector">
    <header class="inspector-head">
      <div class="inspector-title">
        <span class="micro-label">Inspector shelf</span>
        <h2>{{ wallpaper ? sizeLabel : "Select a wallpaper" }}</h2>
        <p>{{ sourcePath }}</p>
      </div>
      <button class="chrome-icon-button" type="button" disabled title="Open original file">
        <ExternalLink :size="15" aria-hidden="true" />
      </button>
    </header>

    <div
      class="inspector-preview"
      :style="{ background: wallpaper?.dominant_colors[0]?.hex ?? '#24352d' }"
    >
      <img v-if="previewUrl" :src="previewUrl" alt="" />
    </div>

    <div class="inspector-stack">
      <section class="detail-card">
        <header class="detail-head">
          <span class="detail-label">Dominant colors</span>
          <span class="meta-label">{{ colors.length }}</span>
        </header>
        <div v-if="colors.length" class="palette-row">
          <span
            v-for="color in colors"
            :key="color.hex"
            class="swatch"
            :style="{ background: color.hex }"
          ></span>
        </div>
        <p v-else class="quiet-copy">No color analysis yet.</p>
      </section>

      <section class="detail-card">
        <span class="detail-label">File details</span>
        <dl class="detail-grid">
          <div>
            <dt>Status</dt>
            <dd>{{ statusLabel }}</dd>
          </div>
          <div>
            <dt>Size</dt>
            <dd>{{ sizeLabel }}</dd>
          </div>
          <div>
            <dt>Ratio</dt>
            <dd>{{ ratioLabel }}</dd>
          </div>
          <div>
            <dt>Used</dt>
            <dd>{{ wallpaper?.use_count ?? 0 }}</dd>
          </div>
        </dl>
      </section>

      <section class="detail-card">
        <span class="detail-label">Tags</span>
        <div v-if="tags.length" class="tag-row">
          <span v-for="tag in tags" :key="tag.id">{{ tag.name }}</span>
        </div>
        <p v-else class="quiet-copy">No tags attached.</p>
      </section>

      <section v-if="wallpaper && suggestedCollection" class="detail-card">
        <div class="collection-suggestion">
          <div>
            <span class="detail-label">Suggested collection</span>
            <p>{{ suggestedCollection.name }} is available for the next accepted wallpaper.</p>
          </div>
          <button class="chrome-icon-button" type="button" disabled title="Collection suggestions are visual-only">
            <Plus :size="15" aria-hidden="true" />
          </button>
        </div>
      </section>
    </div>

    <div class="inspector-actions">
      <button class="quiet-action" type="button" disabled>Apply later</button>
      <ApplyWallpaperButton
        :disabled="!wallpaper || wallpaper.status !== 'accepted'"
        :pending="applying"
        @apply="wallpaper && $emit('apply', wallpaper)"
      />
    </div>
  </aside>
</template>
