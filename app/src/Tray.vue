<script setup lang="ts">
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { computed, nextTick, onMounted, ref, shallowRef, useTemplateRef } from 'vue'
import { api, mac, type Fail, type Glance } from './api'
import { follow } from './color'
import Screens from './Screens.vue'
import { screen, screens, target, tiles } from './shelf'
import { line, update, watch } from './update'

follow(() => screens.value.find((s) => s.main)?.palette ?? [])

const seen = shallowRef<Glance | null>(null)
const trouble = ref('')
const banned = shallowRef<{ id: number; name: string } | null>(null)
const why = (e: unknown) => (trouble.value = (e as Fail)?.message ?? String(e))

let asking = 0
async function look() {
  const mine = ++asking
  const g = await api.glance().catch((e) => {
    if (mine === asking) throw e
  })
  if (!g || mine !== asking) return
  seen.value = g
  tiles.value = new Map(g.tiles.map((t) => [t.id, t]))
  screens.value = g.screens
}

const tile = computed(() =>
  !seen.value || screen.value?.image == null ? undefined : tiles.value.get(screen.value.image),
)
const spin = computed(() => (screen.value?.album == null ? undefined : seen.value?.spins[screen.value.album]))
const stopped = computed(() => !!(seen.value?.paused || spin.value?.paused))
const now = computed(() => {
  if (trouble.value) return trouble.value
  const name = tile.value?.name ?? (screen.value?.hash ? '不在圖庫裡的圖' : '讀不到現在的桌布')
  return spin.value ? `合輯「${spin.value.name}」${stopped.value ? '，已暫停' : ''}，${name}` : name
})

let [busy, times] = [false, 0]
async function act(work: () => Promise<unknown>, gone: typeof banned.value = null) {
  if (busy) return
  const mine = times
  busy = true
  trouble.value = ''
  try {
    await work()
    if (mine === times) banned.value = gone
  } catch (e) {
    if (mine === times) why(e)
  }
  await look().catch(why)
  busy = false
}
const next = () => act(() => api.next(screen.value!.id))
const halt = () => act(() => api.halt(screen.value!.id, !stopped.value))
function ban() {
  const [back, t, s] = [banned.value, tile.value, screen.value]
  if (back) return act(() => api.unban(back.id))
  if (t && s) return act(() => api.ban(t.id, true, s.id), t)
}
const summons = ref(false)
const newer = ref(false)
const see = (id: number | null) => api.see(id).catch(why)

const root = useTemplateRef('root')
const stage = useTemplateRef('stage')
const win = getCurrentWindow()
function fresh() {
  times++
  trouble.value = ''
  banned.value = null
  root.value?.focus()
  return Promise.all([look(), watch()]).catch(why)
}
async function open() {
  // Until fresh data arrives, nothing can be clicked on the previous picture
  seen.value = null
  await fresh()
  // The window was made high enough for it, or not, when it opened
  newer.value = !!line(update.value)
  await nextTick()
  await api.trayReady().catch(why)
}
onMounted(async () => {
  window.addEventListener('keydown', (e) => e.key === 'Escape' && win.close())
  api.summons().then((on) => (summons.value = on), why)
  await listen('glance', open)
  await listen('desk', () => look().catch(why))
  await listen<string>('shelf', (e) => e.payload !== win.label && look().catch(why))
  await open()
  root.value?.focus()
})
</script>

<template>
  <div ref="root" class="tray pop" tabindex="-1">
    <div class="map">
      <div class="stage" :style="{ width: `${stage?.map.w ?? 0}px`, height: `${stage?.map.h ?? 0}px` }"
        ><Screens ref="stage" mark="target" :width="316" :height="100" @choose="target = $event"
      /></div>
    </div>
    <template v-if="seen && screen">
      <b class="cut">{{ screen.name }}</b>
      <div class="cut" :class="trouble ? 'bad' : 'dim'" :title="now">{{ now }}</div>
      <div class="row" style="gap: 8px; margin: 12px 0 10px">
        <button class="main" style="flex: 1" :disabled="!screen.more" @click="next">換下一張</button>
        <button class="soft" :disabled="!spin && !stopped" title="所有螢幕的輪播" @click="halt">{{
          stopped ? '繼續' : '暫停'
        }}</button>
      </div>
    </template>
    <div v-else class="grow" :class="{ bad: trouble }">{{ trouble }}</div>
    <div class="menu">
      <button
        v-if="newer && line(update)"
        :disabled="update?.step !== 'rest'"
        :title="update?.trouble?.message"
        @click="api.updateInstall().catch(why)"
      >
        <span class="cut num">{{ line(update) }}</span>
      </button>
      <button :disabled="!banned && !(tile && screen?.more)" @click="ban">
        <span class="cut">{{ banned ? `復原，讓「${banned.name}」再出現` : '這張以後別再出現' }}</span>
      </button>
      <button :disabled="!tile" @click="see(tile!.id)"><span>在圖庫裡看這張</span></button>
      <button @click="see(null)"
        ><span>打開 Seren</span><small v-if="summons" class="dim">{{ mac ? '⌥⌘S' : 'Ctrl+Alt+S' }}</small></button
      >
      <button @click="api.leave()"><span>結束 Seren</span></button>
    </div>
  </div>
</template>
