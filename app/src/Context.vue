<script setup lang="ts">
import { computed, onMounted, ref, useTemplateRef } from 'vue'
import { filing, spinChosen, takeOut } from './albums'
import { mac } from './api'
import { BIN, hang } from './desk'
import { walk } from './menu'
import { copy, each, reveal, trash } from './pictures'
import { big, many, opened, picked, screen, screens, tryOn } from './shelf'

/**
 * With `above`, the menu belongs to a button between there and `y`. Without room below or above, it goes to the button's left.
 * It never covers the button, or a double-click would land on an item.
 */
const props = defineProps<{ at: { x: number; y: number; above?: number } }>()
const emit = defineEmits<{ done: [] }>()

type Item = { text: string; key?: string; go: () => unknown }
// On Windows, Delete inside an album takes the picture out of it
const bin = computed(() => (mac ? '⌘⌫' : opened.value ? '' : 'Delete'))
const groups = computed<Item[][]>(() => {
  const into = { text: '加入合輯…', key: mac ? '⌘L' : 'Ctrl+L', go: () => (filing.value = true) }
  const out = opened.value && !big.value ? [{ text: '從合輯拿掉', key: mac ? '⌫' : 'Delete', go: takeOut }] : []
  if (many.value.length) {
    const n = many.value.length.toLocaleString()
    const spin = { text: `在${screen.value?.name}輪播這 ${n} 張`, key: mac ? '↩' : 'Enter', go: spinChosen }
    return [
      [...(opened.value || !screen.value ? [] : [spin]), into, ...out],
      [{ text: `把 ${n} 張移到${BIN}`, key: bin.value, go: trash }],
    ]
  }
  const id = picked.value!
  return [
    [
      ...(big.value ? [] : [{ text: '看大圖', key: mac ? '空白鍵' : 'Space', go: () => (big.value = true) }]),
      { text: '在真的桌面上試看', key: mac ? '⌘T' : 'Ctrl+T', go: tryOn },
    ],
    [
      // On Windows, two monitors of one model have the same name
      ...screens.value.map((s, n) => ({
        text: mac ? `掛到${s.name}` : `掛到螢幕 ${n + 1}（${s.name}）`,
        key: s.id === screen.value?.id ? (mac ? '↩' : 'Enter') : '',
        go: () => hang(s.id, id),
      })),
      ...(screens.value.length > 1 ? [{ text: '掛到每一個螢幕', key: mac ? '⇧↩' : 'Shift+Enter', go: each }] : []),
    ],
    [
      into,
      ...out,
      { text: mac ? '在 Finder 中顯示' : '在檔案總管中顯示', key: mac ? '⌘R' : 'Ctrl+R', go: reveal },
      { text: mac ? '拷貝圖片' : '複製圖片', key: mac ? '⌘C' : 'Ctrl+C', go: copy },
    ],
    [{ text: `移到${BIN}`, key: bin.value, go: trash }],
  ]
})
function run(go: () => unknown) {
  emit('done')
  go()
}

const box = useTemplateRef('box')
const spot = ref({ x: props.at.x, y: props.at.y })
onMounted(() => {
  const { offsetWidth: w, offsetHeight: h } = box.value!
  const { x, y, above } = props.at
  const low = innerHeight - h - 8
  const up = above && y > low ? above - h : null
  const beside = up !== null && up < 8
  spot.value = {
    x: Math.max(8, Math.min(beside ? x - w - 6 : x, innerWidth - w - 8)),
    y: Math.max(8, up === null || beside ? Math.min(y, low) : up),
  }
  box.value!.focus()
})
</script>

<template>
  <div style="position: fixed; inset: 0" @pointerdown="emit('done')" @contextmenu.prevent="emit('done')" />
  <div
    ref="box"
    class="pop menu context rise"
    role="menu"
    aria-label="圖片"
    tabindex="-1"
    :style="{ left: `${spot.x}px`, top: `${spot.y}px` }"
    @contextmenu.prevent
    @keydown.down.prevent.stop="walk(box!, 1)"
    @keydown.up.prevent.stop="walk(box!, -1)"
  >
    <template v-for="(group, k) in groups" :key="k">
      <hr v-if="k" />
      <button v-for="i in group" :key="i.text" role="menuitem" @click="run(i.go)"
        ><span class="cut">{{ i.text }}</span><small class="dim">{{ i.key }}</small></button
      >
    </template>
  </div>
</template>
