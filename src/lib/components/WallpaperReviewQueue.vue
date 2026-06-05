<script setup lang="ts">
import { Check, X } from "@lucide/vue";
import { computed } from "vue";
import {
  CheckboxIndicator,
  CheckboxRoot,
  TagsInputInput,
  TagsInputItem,
  TagsInputItemDelete,
  TagsInputItemText,
  TagsInputRoot,
} from "reka-ui";
import { localAssetUrl } from "../asset-url";
import type { WallpaperCollection, WallpaperItem } from "../wallpaper-library";

const props = defineProps<{
  items: WallpaperItem[];
  selectedId?: string | null;
  collections: WallpaperCollection[];
  selectedTags: string[];
  selectedCollectionIds: string[];
  pendingId?: string | null;
}>();

const emit = defineEmits<{
  accept: [wallpaper: WallpaperItem];
  reject: [wallpaper: WallpaperItem];
  select: [wallpaper: WallpaperItem];
  "update:selectedTags": [tags: string[]];
  "update:selectedCollectionIds": [collectionIds: string[]];
}>();

const tagsModel = computed({
  get: () => props.selectedTags,
  set: (tags: string[]) => {
    emit("update:selectedTags", tags.map((tag) => tag.trim()).filter(Boolean));
  },
});

const updateCollectionSelection = (collectionId: string, selected: boolean) => {
  const nextIds = selected
    ? [...new Set([...props.selectedCollectionIds, collectionId])]
    : props.selectedCollectionIds.filter((id) => id !== collectionId);
  emit("update:selectedCollectionIds", nextIds);
};

const thumbnailUrl = (wallpaper: WallpaperItem) => localAssetUrl(wallpaper.thumbnail_path);
</script>

<template>
  <section v-if="items.length" class="review-controls-card">
    <header class="section-head">
      <div>
        <span class="micro-label">Review controls</span>
        <h2>Inbox atmosphere</h2>
      </div>
      <span class="count-chip">{{ items.length }}</span>
    </header>

    <label class="tag-editor">
      <span class="sr-only">Atmosphere tags</span>
      <TagsInputRoot
        v-model="tagsModel"
        class="tags-input"
        add-on-blur
        add-on-paste
        delimiter=","
      >
        <TagsInputItem v-for="tag in tagsModel" :key="tag" :value="tag" class="tag-token">
          <TagsInputItemText />
          <TagsInputItemDelete class="tag-delete" title="Remove tag">
            <X :size="12" aria-hidden="true" />
          </TagsInputItemDelete>
        </TagsInputItem>
        <TagsInputInput placeholder="Add atmosphere tag" />
      </TagsInputRoot>
    </label>

    <div v-if="collections.length" class="collection-pills" aria-label="Collections">
      <label v-for="collection in collections" :key="collection.id" class="collection-choice">
        <CheckboxRoot
          class="checkbox-root"
          :model-value="selectedCollectionIds.includes(collection.id)"
          @update:model-value="updateCollectionSelection(collection.id, $event === true)"
        >
          <CheckboxIndicator>
            <Check :size="12" aria-hidden="true" />
          </CheckboxIndicator>
        </CheckboxRoot>
        <span>{{ collection.name }}</span>
      </label>
    </div>
  </section>

  <section class="queue-card">
    <header class="section-head">
      <div>
        <span class="micro-label">Queue</span>
        <h2>Waiting review</h2>
      </div>
      <span class="count-chip">{{ items.length }}</span>
    </header>

    <div v-if="items.length" class="queue-list">
      <article
        v-for="item in items"
        :key="item.id"
        class="queue-item"
        :class="{ 'is-selected': selectedId === item.id }"
      >
        <button class="queue-preview" type="button" @click="$emit('select', item)">
          <span :style="{ background: item.dominant_colors[0]?.hex ?? '#24352d' }">
            <img v-if="thumbnailUrl(item)" :src="thumbnailUrl(item)" alt="" />
          </span>
        </button>
        <button class="queue-copy" type="button" @click="$emit('select', item)">
          <strong>{{ item.width }}x{{ item.height }}</strong>
          <small>{{ item.quality_flags.map((flag) => flag.code).join(", ") || "ready" }}</small>
        </button>
        <div class="queue-actions">
          <button
            type="button"
            title="Accept"
            :disabled="pendingId === item.id"
            @click="$emit('accept', item)"
          >
            <Check :size="15" aria-hidden="true" />
          </button>
          <button
            type="button"
            title="Reject"
            :disabled="pendingId === item.id"
            @click="$emit('reject', item)"
          >
            <X :size="15" aria-hidden="true" />
          </button>
        </div>
      </article>
    </div>
    <p v-else class="empty-state-copy">No imported wallpapers are waiting for review.</p>
  </section>
</template>
