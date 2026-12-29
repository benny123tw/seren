<script setup lang="ts">
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { computed, nextTick, onMounted, ref, shallowRef, useTemplateRef } from 'vue'
import { api, type Fail, type Glance } from './api'
import { follow } from './color'
import Screens from './Screens.vue'
import { screen, screens, target, tiles } from './shelf'

follow(() => screens.value.find((s) => s.main)?.palette ?? [])

const seen = shallowRef<Glance | null>(null)
const trouble = ref('')
const banned = ref<string | null>(null)
const why = (e: unknown) => (trouble.value = (e as Fail)?.message ?? String(e))

async function look() {
  const g = await api.glance()
  seen.value = g
  tiles.value = new Map(g.tiles.map((t) => [t.id, t]))
  screens.value = g.screens
}

const tile = computed(() => (screen.value?.image == null ? undefined : tiles.value.get(screen.value.image)))
const spin = computed(() => (screen.value?.album == null ? undefined : seen.value?.spins[screen.value.album]))
const stopped = computed(() => !!(seen.value?.paused || spin.value?.paused))
const now = computed(() => {
  if (trouble.value) return trouble.value
  const name = tile.value?.name ?? (screen.value?.hash ? '不在圖庫裡的圖' : '讀不到現在的桌布')
  return spin.value ? `合輯「${spin.value.name}」${stopped.value ? '，已暫停' : ''}，${name}` : name
})

let busy = false
async function act(work: () => Promise<unknown>, gone: string | null = null) {
  if (busy) return
  busy = true
  trouble.value = ''
  try {
    await work()
    banned.value = gone
  } catch (e) {
    why(e)
  }
  await look().catch(why)
  busy = false
}
const next = () => act(() => api.next(screen.value!.id))
const halt = () => act(() => api.halt(screen.value!.id, !stopped.value))
const ban = () => (banned.value ? act(api.undo) : act(() => api.ban(tile.value!.id, true, screen.value!.id), tile.value!.name))

const root = useTemplateRef('root')
const stage = useTemplateRef('stage')
const win = getCurrentWindow()
function fresh() {
  trouble.value = ''
  banned.value = null
  root.value?.focus()
  return look().catch(why)
}
onMounted(async () => {
  window.addEventListener('keydown', (e) => e.key === 'Escape' && win.close())
  await listen('glance', fresh)
  await listen('desk', () => look().catch(why))
  await listen<string>('shelf', (e) => e.payload !== win.label && look().catch(why))
  await fresh()
  await nextTick()
  await api.trayReady()
  root.value?.focus()
})
</script>

<template>
  <div ref="root" class="tray pop" tabindex="-1">
    <div class="map">
      <div class="stage" :style="{ width: `${stage?.map.w ?? 0}px`, height: `${stage?.map.h ?? 0}px` }"><Screens ref="stage" mark="target" :width="316" :height="100" @choose="target = $event" /></div>
    </div>
    <template v-if="seen && screen">
      <b class="cut">{{ screen.name }}</b>
      <div class="cut" :class="trouble ? 'bad' : 'dim'" :title="now">{{ now }}</div>
      <div class="row" style="gap: 8px; margin: 12px 0 10px">
        <button class="main" style="flex: 1" :disabled="!spin?.more" @click="next">換下一張</button>
        <button class="soft" :disabled="!spin && !stopped" title="所有螢幕的輪播" @click="halt">{{ stopped ? '繼續' : '暫停' }}</button>
      </div>
    </template>
    <div v-else class="grow" :class="{ bad: trouble }">{{ trouble }}</div>
    <div class="menu">
      <button :disabled="!banned && !(tile && spin?.more)" @click="ban">
        <span class="cut">{{ banned ? `復原，讓「${banned}」再出現` : '這張以後別再出現' }}</span>
      </button>
      <button :disabled="!tile" @click="api.see(tile!.id)"><span>在圖庫裡看這張</span></button>
      <button @click="api.see(null)"><span>打開 Seren</span></button>
      <button @click="api.leave()"><span>結束 Seren</span></button>
    </div>
  </div>
</template>
