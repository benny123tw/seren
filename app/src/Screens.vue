<script setup lang="ts">
import { computed } from 'vue'
import { mac, thumb, tierFor } from './api'
import { around, crop, piece, slice } from './crop'
import { drag, screen, screens, tiles } from './shelf'

const props = defineProps<{ width: number; height: number; big?: boolean; mark?: 'target' | 'all' }>()
defineEmits<{ choose: [id: string] }>()

const map = computed(() => {
  if (!screens.value.length) return { w: 0, h: 0, items: [] }
  const all = screens.value.map((s) => s.place)
  const { x: x0, y: y0, w, h } = around(all)
  const k = Math.max(0, Math.min(props.width / w, props.height / h))
  return {
    w: w * k,
    h: h * k,
    items: screens.value.map((s, n) => {
      const box = {
        left: `${(s.place.x - x0) * k}px`,
        top: `${(s.place.y - y0) * k}px`,
        width: `${s.place.w * k}px`,
        height: `${s.place.h * k}px`,
      }
      const over = drag.value?.over === s.id
      const hash = over ? drag.value!.tile.hash : s.hash
      const t = !over && s.image !== null && tiles.value.get(s.image)
      const at =
        t &&
        (s.span
          ? piece(
              t.w / t.h,
              screens.value.map((o) => o.real),
              s.real,
              s.focus,
            )
          : crop(t.w / t.h, s.px[0] / s.px[1], s.focus))
      const below = all.some(
        (o) => o.y >= s.place.y + s.place.h && o.x < s.place.x + s.place.w && o.x + o.w > s.place.x,
      )
      return {
        s,
        no: n + 1,
        on:
          screens.value.length > 1 &&
          (props.mark === 'all' || (props.mark === 'target' && (drag.value ? over : screen.value?.id === s.id))),
        below,
        style: {
          ...box,
          ...(hash && { backgroundImage: `url("${thumb(hash, tierFor(s.place.h * k))}")` }),
          ...(at && slice(at)),
        },
        label: { left: box.left, width: box.width, top: `${(s.place.y - y0 + s.place.h) * k}px` },
      }
    }),
  }
})
defineExpose({ map })
</script>

<template>
  <template v-for="m in map.items" :key="m.s.id">
    <button
      class="mini"
      :class="{ on: m.on }"
      :style="m.style"
      :aria-label="m.s.name"
      :aria-pressed="m.on"
      :data-screen="m.s.id"
      @click="$emit('choose', m.s.id)"
    >
      <b v-if="!mac">{{ m.no }}</b>
    </button>
    <div v-if="big" class="tag" :class="{ inside: m.below }" :style="m.label">
      <slot :s="m.s"><span class="cut dim">{{ m.s.name }}</span></slot>
    </div>
  </template>
</template>
