<script setup lang="ts">
import { computed, ref, useTemplateRef, watch } from 'vue'
import { thumb, tierFor, type Tile } from './api'
import { sizeOf } from './size'

const props = defineProps<{ tiles: Tile[]; on: number | null }>()
const emit = defineEmits<{ pick: [id: number]; view: [first: number | null, last: number | null] }>()

const HIGH = 84
const GAP = 3
const SPARE = 400
const box = useTemplateRef('box')
const size = sizeOf(box)
const left = ref(0)

const xs = computed(() => {
  const out = [0]
  for (const t of props.tiles) out.push(out.at(-1)! + (HIGH * t.w) / t.h + GAP)
  return out
})
function at(x: number) {
  let [a, b] = [0, props.tiles.length - 1]
  while (a < b) {
    const m = (a + b + 1) >> 1
    if (xs.value[m] <= x) a = m
    else b = m - 1
  }
  return a
}
const from = computed(() => at(left.value - SPARE))
const to = computed(() => at(left.value + size.w + SPARE))
const shown = computed(() =>
  props.tiles.slice(from.value, to.value + 1).map((t, k) => {
    const x = xs.value[from.value + k]
    return {
      t,
      style: {
        left: `${x}px`,
        width: `${xs.value[from.value + k + 1] - x - GAP}px`,
        backgroundColor: t.color,
        backgroundImage: `url("${thumb(t.hash, tierFor(HIGH))}")`,
      },
    }
  }),
)
const first = computed(() => props.tiles[at(left.value)]?.id ?? null)
const last = computed(() => props.tiles[at(left.value + size.w)]?.id ?? null)
watch([first, last], ([a, b]) => emit('view', a, b), { immediate: true, flush: 'post' })

function reveal(id: number) {
  const k = props.tiles.findIndex((t) => t.id === id)
  if (k >= 0) box.value!.scrollLeft = (xs.value[k] + xs.value[k + 1] - GAP - box.value!.clientWidth) / 2
}
defineExpose({ reveal })

const roll = (e: WheelEvent) =>
  Math.abs(e.deltaY) > Math.abs(e.deltaX) && box.value!.scrollBy({ left: e.deltaY, behavior: 'instant' })
</script>

<template>
  <div ref="box" class="reel" @scroll.passive="left = box!.scrollLeft" @wheel.passive="roll">
    <div :style="{ width: `${Math.max(0, xs.at(-1)! - GAP)}px` }">
      <button
        v-for="s in shown"
        :key="s.t.id"
        :class="{ on: s.t.id === on }"
        :style="s.style"
        :aria-label="s.t.name"
        :title="s.t.name"
        @click="emit('pick', s.t.id)"
      />
    </div>
  </div>
</template>
