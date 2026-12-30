<script setup lang="ts">
import { onMounted, useTemplateRef } from 'vue'
import { create, file, filing } from './albums'
import { mac, thumb } from './api'
import { albums, big, tiles } from './shelf'

const box = useTemplateRef('box')
onMounted(() => box.value!.querySelector('button')!.focus())
function walk(by: number) {
  const all = [...box.value!.querySelectorAll('button')]
  all[(all.indexOf(document.activeElement as HTMLButtonElement) + by + all.length) % all.length].focus()
}
const face = (images: number[]) => {
  const t = images.map((id) => tiles.value.get(id)).find((t) => t)
  return t && { backgroundImage: `url('${thumb(t.hash, 128)}')` }
}
</script>

<template>
  <div style="position: absolute; inset: 0" @pointerdown="filing = false" />
  <div
    ref="box"
    class="pop into rise"
    :class="{ high: big }"
    role="menu"
    aria-label="加入合輯"
    @keydown.down.prevent.stop="walk(1)"
    @keydown.up.prevent.stop="walk(-1)"
  >
    <div v-if="albums.length" class="all">
      <button v-for="a in albums" :key="a.id" role="menuitem" @click="file(a.id)">
        <i :style="face(a.images)" /><span class="grow cut">{{ a.name }}</span
        ><span class="dim num">{{ a.images.length.toLocaleString() }} 張</span>
      </button>
    </div>
    <hr v-if="albums.length" />
    <button role="menuitem" @click="create"
      ><span class="grow">用選好的圖開新合輯</span><span class="dim">{{ mac ? '⌘N' : 'Ctrl+N' }}</span></button
    >
  </div>
</template>
