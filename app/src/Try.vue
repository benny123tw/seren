<script setup lang="ts">
import { emit } from '@tauri-apps/api/event'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, useTemplateRef } from 'vue'
import { api, mac, thumb, type Fail, type Swatch, type Trial } from './api'
import { follow } from './color'

const panel = useTemplateRef('panel')
const info = shallowRef<Trial | null>(null)
const palette = shallowRef<Swatch[]>([])
const at = ref(0)
const trouble = ref('')
const why = (e: unknown) => (trouble.value = (e as Fail)?.message ?? String(e))

follow(() => palette.value)

const n = computed(() => info.value?.tiles.length ?? 0)
const tile = computed(() => info.value?.tiles[at.value])
const film = computed(() => {
  const side = Math.min(4, Math.floor((n.value - 1) / 2))
  const all = []
  for (let k = -side; k <= side; k++) {
    const i = (at.value + k + n.value) % n.value
    all.push({ i, on: !k, t: info.value!.tiles[i] })
  }
  if (n.value > 1 && n.value < 9 && n.value % 2 === 0)
    all.push({
      i: (at.value + n.value / 2) % n.value,
      on: false,
      t: info.value!.tiles[(at.value + n.value / 2) % n.value],
    })
  return all
})

let busy = false
let going = Promise.resolve()
let shown = 0
let over = false
function go(to: number) {
  if (!n.value || over) return
  at.value = (to + n.value) % n.value
  if (!busy) going = chase()
}
async function chase() {
  busy = true
  while (shown !== at.value) {
    const k = at.value
    trouble.value = ''
    const colors = await api.tryShow(info.value!.tiles[k].id).catch((e) => void why(e))
    if (colors && info.value!.main) palette.value = colors
    shown = k
  }
  busy = false
}
async function end(keep: boolean) {
  if (over) return
  over = true
  if (keep) await going
  if (!keep || !trouble.value) await api.tryEnd(keep).catch(why)
  over = false
}

function key(e: KeyboardEvent) {
  if (e.metaKey || e.ctrlKey || e.altKey) return
  if (e.key === 'ArrowRight') go(at.value + 1)
  else if (e.key === 'ArrowLeft') go(at.value - 1)
  else if (e.key === 'Escape') end(false)
  else if (e.key === 'Enter' && !e.repeat && !(e.target as Element).matches?.('button:focus-visible')) end(true)
  else return
  e.preventDefault()
}
onMounted(async () => {
  window.addEventListener('keydown', key)
  try {
    const t = await api.tryInfo()
    if (!t) return
    info.value = t
    palette.value = t.palette
    at.value = shown = Math.max(
      0,
      t.tiles.findIndex((x) => x.id === t.image),
    )
    await nextTick()
    await api.tryReady()
  } catch (e) {
    // The panel is not visible yet, so there is nowhere to click to go back
    await emit('trouble', e)
    return api.tryEnd(false)
  }
  // As soon as the window appears the system focuses the first button, and ↩ would press it
  panel.value?.focus()
})
onBeforeUnmount(() => window.removeEventListener('keydown', key))
</script>

<template>
  <div v-if="info" ref="panel" class="trial pop" tabindex="-1">
    <div class="film row">
      <button
        v-for="f in film"
        :key="f.t.id"
        :class="{ on: f.on }"
        :style="{ backgroundImage: `url('${thumb(f.t.hash, 128)}')`, backgroundColor: f.t.color }"
        :aria-label="f.t.name"
        :title="f.t.name"
        @click="go(f.i)"
      />
    </div>
    <div class="row" style="gap: 10px; margin-top: 12px">
      <button class="soft" aria-label="上一張" @click="go(at - 1)">←</button>
      <button class="soft" aria-label="下一張" @click="go(at + 1)">→</button>
      <div class="grow cut" style="padding-left: 6px">
        <b>在{{ info.screen }}試看</b
        ><span :class="trouble ? 'bad' : 'dim'" style="margin-left: 10px">{{ trouble || tile?.name }}</span>
      </div>
      <button class="soft" @click="end(false)">還原 <small>Esc</small></button>
      <button class="main" :disabled="!!trouble" @click="end(true)"
        >留下這張 <small>{{ mac ? '↩' : 'Enter' }}</small></button
      >
    </div>
  </div>
</template>
