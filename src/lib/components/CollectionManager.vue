<script setup lang="ts">
import { Check, Pencil, Plus, Trash2, X } from "@lucide/vue";
import { ref } from "vue";
import {
  DialogClose,
  DialogContent,
  DialogOverlay,
  DialogPortal,
  DialogRoot,
  DialogTitle,
} from "reka-ui";
import type { WallpaperCollection } from "../wallpaper-library";

const props = defineProps<{
  collections: WallpaperCollection[];
}>();

const emit = defineEmits<{
  create: [name: string];
  rename: [id: string, name: string, description?: string | null];
  delete: [id: string];
}>();

const collectionName = ref("");
const editOpen = ref(false);
const editingId = ref<string | null>(null);
const editName = ref("");
const editDescription = ref("");

const create = () => {
  const name = collectionName.value.trim();
  if (!name) return;
  emit("create", name);
  collectionName.value = "";
};

const openEditor = (collection: WallpaperCollection) => {
  editingId.value = collection.id;
  editName.value = collection.name;
  editDescription.value = collection.description ?? "";
  editOpen.value = true;
};

const rename = () => {
  const name = editName.value.trim();
  if (!editingId.value || !name) return;
  emit("rename", editingId.value, name, editDescription.value.trim() || null);
  editOpen.value = false;
};

const selectedCollection = () =>
  props.collections.find((collection) => collection.id === editingId.value);
</script>

<template>
  <section class="panel">
    <header class="panel-header">
      <h2>Collections</h2>
      <span>{{ collections.length }}</span>
    </header>
    <form class="collection-form" @submit.prevent="create">
      <input v-model="collectionName" aria-label="Collection name" placeholder="New collection" />
      <button type="submit" title="Create collection">
        <Plus :size="16" aria-hidden="true" />
      </button>
    </form>
    <div class="collection-list">
      <article v-for="collection in collections" :key="collection.id" class="collection-item">
        <span class="collection-name">{{ collection.name }}</span>
        <div class="icon-actions">
          <button type="button" title="Edit collection" @click="openEditor(collection)">
            <Pencil :size="14" aria-hidden="true" />
          </button>
          <button type="button" title="Delete collection" @click="emit('delete', collection.id)">
            <Trash2 :size="14" aria-hidden="true" />
          </button>
        </div>
      </article>
      <p v-if="!collections.length" class="empty-copy">
        Create a collection for accepted wallpapers.
      </p>
    </div>

    <DialogRoot v-model:open="editOpen">
      <DialogPortal>
        <DialogOverlay class="dialog-overlay" />
        <DialogContent class="dialog-content">
          <header class="dialog-header">
            <DialogTitle>Edit collection</DialogTitle>
            <DialogClose class="dialog-close" title="Close">
              <X :size="16" aria-hidden="true" />
            </DialogClose>
          </header>
          <form class="edit-collection-form" @submit.prevent="rename">
            <label>
              <span>Name</span>
              <input v-model="editName" placeholder="Collection name" />
            </label>
            <label>
              <span>Description</span>
              <input v-model="editDescription" placeholder="Optional description" />
            </label>
            <button type="submit" class="save-button" :disabled="!editName.trim()">
              <Check :size="16" aria-hidden="true" />
              <span>Save</span>
            </button>
          </form>
          <p v-if="selectedCollection()?.description" class="quiet-copy">
            {{ selectedCollection()?.description }}
          </p>
        </DialogContent>
      </DialogPortal>
    </DialogRoot>
  </section>
</template>
