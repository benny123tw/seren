<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { mac, type Folder, type Settings } from './api'
import { configure, settings } from './desk'
import { drop, login, look, narrow, rule, setLogin, WIDTHS } from './settings'
import { browse, folders, scan, screens, sorry } from './shelf'

onMounted(() => look().catch(sorry))

const reading = computed(() =>
  scan.value?.asked ? `正在讀取 ${scan.value.done.toLocaleString()} / ${scan.value.found.toLocaleString()}` : null,
)

const menu = ref<{ of: Folder; left: string; top: string } | null>(null)
function open(of: Folder, e: MouseEvent) {
  const el = e.currentTarget as HTMLElement
  menu.value = { of, left: `${el.offsetLeft - 8}px`, top: `${el.offsetTop + el.offsetHeight + 6}px` }
}

type Switch = { name: string; note: string; on: boolean; off?: boolean; set: (on: boolean) => void }
const keep = (key: keyof Settings) => (on: boolean) => void configure({ [key]: on })
const groups = computed<{ title: string; rows: Switch[] }[]>(() => {
  const s = settings.value
  if (!s) return []
  const main = screens.value.findIndex((s) => s.main) + 1 || 1
  return [
    {
      title: '常駐',
      rows: [
        {
          name: '登入時啟動',
          note:
            login.value === null
              ? '打包後的 app 才能用'
              : `只在${mac ? '選單列' : '系統匣'}留一個圖示，輪播才會照時間換`,
          on: !!login.value,
          off: login.value === null,
          set: setLogin,
        },
        {
          name: mac ? '用電池時暫停輪播和影片' : '用電池時暫停輪播',
          note: '插上電源後繼續',
          on: s.battery_pause,
          set: keep('battery_pause'),
        },
      ],
    },
    mac
      ? {
          title: '空間',
          rows: [
            {
              name: '切換空間時補上同一張',
              note: 'macOS 一次只能換目前這個空間的桌布，其他空間會在你切過去時補上',
              on: s.follow_spaces,
              set: keep('follow_spaces'),
            },
          ],
        }
      : {
          title: '鎖定畫面',
          rows: [
            {
              name: `鎖定畫面跟著螢幕 ${main} 換`,
              note: 'Windows 把鎖定畫面和桌面分開存，Seren 會一起換',
              on: s.lock_screen,
              set: keep('lock_screen'),
            },
          ],
        },
  ]
})
</script>

<template>
  <div class="groups" @keydown.esc="menu && ((menu = null), $event.stopPropagation())">
    <h2>桌布資料夾</h2>
    <section>
      <div v-for="f in folders" :key="f.id" class="row">
        <div class="grow">
          <div class="cut" :title="f.path">{{ f.path }}</div>
          <div class="dim num">
            {{ f.count.toLocaleString() }} 張，<button
              v-if="f.online"
              class="pick"
              aria-haspopup="menu"
              :aria-expanded="menu?.of.id === f.id"
              @click="open(f, $event)"
              >{{ rule(f.min_width) }}</button><span v-else class="bad">現在找不到這個資料夾</span>
          </div>
        </div>
        <button class="soft" :aria-label="`移除 ${f.path}`" @click="drop(f)">移除</button>
      </div>
      <div class="row">
        <div class="grow">
          <div class="cut">{{ folders.length ? '加入其他資料夾' : '加入資料夾' }}</div>
          <div class="dim num cut">{{ reading ?? '檔案留在原處，Seren 只記得它們在哪' }}</div>
        </div>
        <button class="soft" @click="browse">選擇…</button>
      </div>
    </section>
    <template v-for="g in groups" :key="g.title">
      <h2>{{ g.title }}</h2>
      <section>
        <div v-for="r in g.rows" :key="r.name" class="row">
          <div class="grow">
            <div class="cut">{{ r.name }}</div>
            <div class="dim cut" :title="r.note">{{ r.note }}</div>
          </div>
          <button
            class="switch"
            role="switch"
            :aria-checked="r.on"
            :aria-label="r.name"
            :disabled="r.off"
            @click="r.set(!r.on)"
          />
        </div>
      </section>
    </template>

    <template v-if="menu">
      <div style="position: fixed; inset: 0" @pointerdown="menu = null" />
      <div class="pop menu rise" role="menu" :style="{ left: menu.left, top: menu.top }">
        <button
          v-for="w in WIDTHS"
          :key="w"
          role="menuitemradio"
          :aria-checked="menu.of.min_width === w"
          @click="(menu.of.min_width !== w && narrow(menu.of, w), (menu = null))"
          ><span>{{ rule(w) }}</span>{{ menu.of.min_width === w ? '✓' : '' }}</button
        >
      </div>
    </template>
  </div>
</template>
