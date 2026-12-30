<script setup lang="ts">
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { nextTick, onMounted, useTemplateRef } from 'vue'
import type { Scan } from './api'
import { follow } from './color'
import { back, look } from './settings'
import Settings from './Settings.vue'
import { browse, lookAround, notice, outdated, report, scan, screens, sorry } from './shelf'

follow(() => screens.value.find((s) => s.main)?.palette ?? [])

const body = useTemplateRef('body')
const acts: Record<string, () => void> = { undo: back, add: browse }
async function heard(s: Scan) {
  scan.value = s.end ? null : s
  if (!s.end) return
  await look()
  if ('failed' in s.end) sorry(s.end.failed)
  else if (s.asked) report(s.end.done)
}

onMounted(async () => {
  const win = getCurrentWindow()
  try {
    await listen<string>('settings-menu', (e) => acts[e.payload]?.())
    await listen<Scan>('scan', (e) => heard(e.payload).catch(sorry))
    await listen<string>('shelf', (e) => e.payload !== win.label && (outdated(), look().catch(sorry)))
    await listen('desk', () => lookAround().catch(sorry))
    await Promise.all([look(), lookAround()])
  } catch (e) {
    sorry(e)
  }
  await nextTick()
  await win.show()
  await win.setFocus()
  // Otherwise the system focuses the first button, which looks as if something were selected
  body.value?.focus()
})
</script>

<template>
  <div class="cap" data-tauri-drag-region><b data-tauri-drag-region>設定</b></div>
  <div ref="body" class="prefs" tabindex="-1"><Settings /></div>
  <div v-if="notice" class="pop toast" role="status">
    <span>{{ notice.text }}</span><button v-if="notice.undo" @click="back">復原 ⌘Z</button>
  </div>
</template>
