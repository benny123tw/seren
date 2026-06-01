<script setup lang="ts">
import { LoaderCircle, MonitorUp } from "@lucide/vue";

defineProps<{
  disabled?: boolean;
  pending?: boolean;
}>();

defineEmits<{
  apply: [];
}>();
</script>

<template>
  <button
    class="apply-button"
    type="button"
    :disabled="disabled || pending"
    @click="$emit('apply')"
  >
    <LoaderCircle v-if="pending" :size="16" class="spin" aria-hidden="true" />
    <MonitorUp v-else :size="16" aria-hidden="true" />
    <span>Apply</span>
  </button>
</template>
