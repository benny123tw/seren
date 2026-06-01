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
import type { WallpaperCollection, WallpaperItem } from "../wallpaper-library";

const props = defineProps<{
  items: WallpaperItem[];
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
</script>

<template>
  <section class="panel">
    <header class="panel-header">
      <h2>Inbox</h2>
      <span>{{ items.length }}</span>
    </header>
    <div class="review-controls">
      <label>
        <span>Atmosphere tags</span>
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
          <TagsInputInput placeholder="Add tag" />
        </TagsInputRoot>
      </label>

      <div v-if="collections.length" class="collection-choice-list">
        <span>Collections</span>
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
    </div>
    <div class="inbox-list">
      <article v-for="item in items" :key="item.id" class="inbox-item">
        <button class="inbox-preview" type="button" @click="$emit('select', item)">
          <span :style="{ background: item.dominant_colors[0]?.hex ?? '#24352d' }"></span>
        </button>
        <div class="inbox-copy">
          <strong>{{ item.width }}x{{ item.height }}</strong>
          <small>{{ item.quality_flags.map((flag) => flag.code).join(", ") || "ready" }}</small>
        </div>
        <div class="icon-actions">
          <button
            type="button"
            title="Accept"
            :disabled="pendingId === item.id"
            @click="$emit('accept', item)"
          >
            <Check :size="16" aria-hidden="true" />
          </button>
          <button
            type="button"
            title="Reject"
            :disabled="pendingId === item.id"
            @click="$emit('reject', item)"
          >
            <X :size="16" aria-hidden="true" />
          </button>
        </div>
      </article>
      <p v-if="!items.length" class="empty-copy">No imported wallpapers are waiting for review.</p>
    </div>
  </section>
</template>
