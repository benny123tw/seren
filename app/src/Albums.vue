<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, useTemplateRef } from 'vue'
import { create, lit, names, on } from './albums'
import { mac, thumb, tierFor, type Album, type Tile } from './api'
import { halted } from './desk'
import { albums, go, tiles } from './shelf'

const HIGH = 128
const GAP = 3
const box = useTemplateRef('box')
const width = ref(innerWidth)
function front(a: Album) {
  const out: (Tile & { wide: number })[] = []
  let x = 0
  for (const id of a.images) {
    if (x > width.value) break
    const t = tiles.value.get(id)
    if (!t) continue
    out.push({ ...t, wide: (HIGH * t.w) / t.h })
    x += out.at(-1)!.wide + GAP
  }
  return out
}
const belts = computed(() =>
  albums.value.map((a) => {
    const at = on(a.id)
    return {
      a,
      tiles: front(a),
      text: !at.length ? '' : a.plan.paused || halted.value ? '輪播已暫停' : `正在${names(at)}輪播`,
    }
  }),
)
const tier = tierFor(HIGH)

let watcher: ResizeObserver
onMounted(() => {
  watcher = new ResizeObserver(() => (width.value = box.value!.clientWidth))
  watcher.observe(box.value!)
})
onBeforeUnmount(() => {
  watcher.disconnect()
  lit.value = null
})
</script>

<template>
  <div ref="box" class="belts">
    <button
      v-for="b in belts"
      :key="b.a.id"
      class="belt"
      :data-album="b.a.id"
      @click="go('albums', b.a.id)"
      @pointerenter="lit = b.a.id"
      @pointerleave="lit = null"
      @focus="lit = b.a.id"
      @blur="lit = null"
    >
      <span class="about">
        <span class="kai cut">{{ b.a.name }}</span>
        <span class="dim num">{{ b.a.images.length.toLocaleString() }} 張</span>
        <span class="now">{{ b.text }}</span>
      </span>
      <img
        v-for="t in b.tiles"
        :key="t.id"
        :src="thumb(t.hash, tier)"
        alt=""
        loading="lazy"
        draggable="false"
        :style="{ width: `${t.wide}px`, background: t.color }"
      />
    </button>
    <div class="fresh">
      <span class="kai dim">新合輯</span>
      <div class="row">
        <span class="grow dim">把圖拖進來就開一個新的。也可以先在圖庫選好幾張，再按「加入合輯」。</span>
        <button class="soft" @click="create">新增空合輯 <small>{{ mac ? '⌘N' : 'Ctrl+N' }}</small></button>
      </div>
    </div>
  </div>
</template>
