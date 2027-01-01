<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, shallowRef, watch } from 'vue'
import { filing } from './albums'
import {
  api,
  clock,
  cropOf,
  fitOf,
  largeFor,
  mac,
  thumb,
  tierFor,
  weigh,
  type Detail,
  type Focus,
  type Tile,
} from './api'
import { crop, drag, position } from './crop'
import { act, hang } from './desk'
import { reveal } from './pictures'
import { fits, only, picked, screen, screens, sorry, target, tiles, tryOn } from './shelf'

const props = defineProps<{ tile: Tile }>()
const emit = defineEmits<{ menu: [at: { x: number; y: number; above?: number }] }>()
function more(e: MouseEvent) {
  const r = (e.currentTarget as HTMLElement).getBoundingClientRect()
  emit('menu', { x: r.left, y: r.bottom + 6, above: r.top - 6 })
}

const view = reactive({ w: innerWidth, h: innerHeight })
const resized = () => Object.assign(view, { w: innerWidth, h: innerHeight })
onMounted(() => window.addEventListener('resize', resized))
onBeforeUnmount(() => window.removeEventListener('resize', resized))

const box = computed(() => {
  const [x, y] = [24, mac ? 64 : 62]
  const [w, h] = [view.w - 320, view.h - y - (mac ? 160 : 150)]
  const k = Math.min(w / props.tile.w, h / props.tile.h)
  const [iw, ih] = [props.tile.w * k, props.tile.h * k]
  return { x: x + (w - iw) / 2, y: y + (h - ih) / 2, w: iw, h: ih }
})
const px = (b: { x: number; y: number; w: number; h: number }) => ({
  left: `${b.x}px`,
  top: `${b.y}px`,
  width: `${b.w}px`,
  height: `${b.h}px`,
})

const want = computed(() => {
  const h = largeFor(box.value.h)
  return h && props.tile.h > 640 ? thumb(props.tile.hash, h) : null
})
const sharp = ref<string | null>(null)
watch(
  want,
  (url, _, clean) => {
    sharp.value = null
    const t = setTimeout(() => (sharp.value = url), 120)
    clean(() => clearTimeout(t))
  },
  { immediate: true },
)
const ready = ref('')
const lost = ref('')

const info = shallowRef<Detail | null>(null)
const focus = ref<Focus>({ x: 0.5, y: 0.5 })
let grab: { x: number; y: number; from: { x: number; y: number } } | null = null
watch(
  [() => props.tile, screens] as const,
  async ([{ id }], [old]) => {
    const other = old?.id !== id
    if (other) {
      info.value = null
      focus.value = { x: 0.5, y: 0.5 }
      grab = null
    }
    const d = await api.detail(id).catch(sorry)
    if (!d || props.tile.id !== id) return
    info.value = d
    if (other && !grab) focus.value = d.focus
  },
  { immediate: true },
)
function allow() {
  const { id, name } = props.tile
  return act(
    () => api.ban(id, false, null),
    () => `輪播又會出現「${name}」了`,
  )
}
const facts = computed(() => {
  const d = info.value
  const { w, h, seconds } = props.tile
  return [
    ['尺寸', `${w} × ${h}`],
    ['檔案', d && [d.kind, ...(seconds === null ? [] : [clock(seconds)]), weigh(d.bytes)].join('，')],
    ['加入', d && new Date(d.added).toLocaleDateString('zh-TW', { year: 'numeric', month: 'long', day: 'numeric' })],
    ['用過', d && (d.used ? `${d.used.toLocaleString()} 次` : '還沒用過')],
    ['位置', d?.folder],
  ] as const
})
const title = computed(() => props.tile.name.replace(/\.\w+$/, ''))
const near = computed(() => info.value?.near.flatMap((id) => tiles.value.get(id) ?? []) ?? [])

const shape = computed(() => props.tile.w / props.tile.h)
const goal = computed(() => (screen.value ? screen.value.px[0] / screen.value.px[1] : shape.value))
const seen = computed(() => crop(shape.value, goal.value, focus.value))
const loose = computed(() => seen.value.w < 0.999 || seen.value.h < 0.999)
const frame = computed(() => {
  const { w, h } = box.value
  return px({ x: seen.value.x * w, y: seen.value.y * h, w: seen.value.w * w, h: seen.value.h * h })
})
const fit = computed(() => fits.value.find((f) => f.display === screen.value?.id))

const held = ref(false)
function down(e: PointerEvent) {
  // On a Mac, ⌃ plus click is a right click
  if (e.button || (mac && e.ctrlKey) || !loose.value) return
  grab = { x: e.clientX, y: e.clientY, from: seen.value }
  held.value = true
  ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
}
function move(e: PointerEvent) {
  if (!grab) return
  const { w, h } = box.value
  focus.value = drag(
    shape.value,
    goal.value,
    focus.value,
    grab.from.x + (e.clientX - grab.x) / w,
    grab.from.y + (e.clientY - grab.y) / h,
  )
}
function up() {
  if (grab) save()
  grab = null
  held.value = false
}
const save = () => {
  const [id, at] = [props.tile.id, focus.value]
  act(() => api.focus(id, at))
}
function center() {
  focus.value = { x: 0.5, y: 0.5 }
  save()
}

const minis = computed(() =>
  screens.value.map((s, n) => {
    const a = s.px[0] / s.px[1]
    const h = a > 2 ? 46 : a > 1 ? 52 : 72
    const f = fits.value.find((f) => f.display === s.id)
    return {
      s,
      no: n + 1,
      text: f ? fitOf(f) : '',
      soft: f?.soft,
      on: screen.value?.id === s.id,
      style: {
        width: `${h * a}px`,
        height: `${h}px`,
        backgroundImage: `url("${thumb(props.tile.hash, tierFor(h))}")`,
        backgroundPosition: position(shape.value, a, focus.value),
      },
    }
  }),
)
</script>

<template>
  <div class="detail">
    <div
      class="photo"
      :style="{ ...px(box), background: tile.color }"
      @contextmenu.prevent="emit('menu', { x: $event.clientX, y: $event.clientY })"
    >
      <img :key="tile.id" :src="thumb(tile.hash, 640)" alt="" draggable="false" />
      <img
        v-if="sharp && lost !== sharp"
        :key="sharp"
        :src="sharp"
        :class="{ ready: ready === sharp }"
        class="sharp"
        :alt="tile.name"
        draggable="false"
        @load="ready = sharp"
        @error="lost = sharp"
      />
      <div
        v-if="screen"
        class="frame"
        :class="{ loose, held }"
        :style="frame"
        :title="loose ? '拖曳調整裁切位置，點兩下回到中間' : ''"
        @pointerdown="down"
        @pointermove="move"
        @pointerup="up"
        @pointercancel="up"
        @dblclick="loose && center()"
      >
        <span>{{ screen.name }}{{ fit ? `：${cropOf(fit)}` : '' }}</span>
      </div>
    </div>

    <div class="side">
      <h1 class="kai">{{ title }}</h1>
      <div class="swatches">
        <button
          v-for="(c, n) in info?.palette"
          :key="n"
          :style="{ background: c.color, flexGrow: 5 - n }"
          aria-label="找同色的圖"
          title="找同色的圖"
          @click="only(c.hue)"
        />
      </div>
      <div v-for="[k, v] in facts" :key="k" class="fact row">
        <span class="dim">{{ k }}</span><span class="grow cut num" :title="k === '位置' ? (v ?? '') : ''">{{ v }}</span>
      </div>
      <div v-if="info?.banned" class="fact row"
        ><span class="dim">輪播</span><span class="grow">不會出現</span
        ><button class="pick" @click="allow">讓它再出現</button></div
      >
      <template v-if="near.length">
        <p class="dim" style="margin: 14px 0 7px">顏色相近的</p>
        <div class="near">
          <button
            v-for="t in near"
            :key="t.id"
            :style="{ backgroundImage: `url('${thumb(t.hash, 128)}')` }"
            :aria-label="t.name"
            :title="t.name"
            @click="picked = t.id"
          />
        </div>
      </template>
      <button class="soft" style="margin-top: 14px" @click="filing = true"
        >加入合輯… <small>{{ mac ? '⌘L' : 'Ctrl+L' }}</small></button
      >
      <div class="row" style="gap: 8px; margin-top: 8px">
        <button class="soft grow" @click="reveal">{{ mac ? '在 Finder 中顯示' : '在檔案總管中顯示' }}</button>
        <button class="soft" aria-label="更多" title="更多" aria-haspopup="menu" @click="more"
          ><svg width="16" height="4" viewBox="0 0 16 4">
            <path d="M2 2h.01M8 2h.01M14 2h.01" stroke="currentColor" stroke-width="3" stroke-linecap="round" /></svg
        ></button>
      </div>
    </div>

    <div class="console glass low">
      <div class="choices">
        <button
          v-for="m in minis"
          :key="m.s.id"
          class="choice row"
          :class="{ on: m.on, wide: m.s.px[0] > m.s.px[1] * 2 }"
          :aria-pressed="m.on"
          @click="target = m.s.id"
        >
          <span class="mini" :style="m.style"><b v-if="!mac">{{ m.no }}</b></span>
          <span class="grow">
            <b class="cut">{{ m.s.name }}</b>
            <span class="cut" :class="{ dim: !m.soft, bad: m.soft }">{{ m.text }}</span>
          </span>
        </button>
      </div>
      <div class="acts">
        <button class="main" :disabled="!screen" @click="screen && hang(screen.id, tile.id)">
          <span class="cut">掛到{{ screen?.name }}</span> <small>{{ mac ? '↩' : 'Enter' }}</small>
        </button>
        <button class="soft" :disabled="!screen" @click="tryOn"
          >在真的桌面上試看 <small>{{ mac ? '⌘T' : 'Ctrl+T' }}</small></button
        >
      </div>
    </div>
  </div>
</template>
