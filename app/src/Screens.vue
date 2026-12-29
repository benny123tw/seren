<script setup lang="ts">
// 照真實大小和位置畫出每個螢幕，裡面是現在的桌布。
import { computed } from 'vue'
import { mac, thumb, tierFor } from './api'
import { position } from './crop'
import { drag, screen, screens, tiles } from './shelf'

const props = defineProps<{ width: number; height: number; big?: boolean }>()
defineEmits<{ choose: [id: string] }>()

const map = computed(() => {
  if (!screens.value.length) return { w: 0, h: 0, items: [] }
  const all = screens.value.map((s) => s.place)
  const [x0, y0] = [Math.min(...all.map((p) => p.x)), Math.min(...all.map((p) => p.y))]
  const [w, h] = [Math.max(...all.map((p) => p.x + p.w)) - x0, Math.max(...all.map((p) => p.y + p.h)) - y0]
  const k = Math.min(props.width / w, props.height / h)
  return {
    w: w * k,
    h: h * k,
    items: screens.value.map((s, n) => {
      const box = { left: `${(s.place.x - x0) * k}px`, top: `${(s.place.y - y0) * k}px`, width: `${s.place.w * k}px`, height: `${s.place.h * k}px` }
      const over = drag.value?.over === s.id
      const hash = over ? drag.value!.tile.hash : s.hash
      const t = !over && s.image !== null && tiles.value.get(s.image)
      const at = t && position(t.w / t.h, s.px[0] / s.px[1], s.focus)
      return {
        s,
        no: n + 1,
        on: !props.big && screens.value.length > 1 && (drag.value ? over : screen.value?.id === s.id),
        style: { ...box, ...(hash && { backgroundImage: `url("${thumb(hash, tierFor(s.place.h * k))}")` }), ...(at && { backgroundPosition: at }) },
        label: { left: box.left, width: box.width, top: `${(s.place.y - y0 + s.place.h) * k}px` },
      }
    }),
  }
})
defineExpose({ map })
</script>

<template>
  <template v-for="m in map.items" :key="m.s.id">
    <button class="mini" :class="{ on: m.on }" :style="m.style" :aria-label="m.s.name" :aria-pressed="m.on" :data-screen="m.s.id" @click="$emit('choose', m.s.id)">
      <b v-if="!mac">{{ m.no }}</b>
    </button>
    <span v-if="big" class="cut dim" :style="m.label">{{ m.s.name }}</span>
  </template>
</template>
