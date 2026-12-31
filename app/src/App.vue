<script setup lang="ts">
import { listen } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, useTemplateRef, watch } from 'vue'
import { api, mac, thumb, type Goal, type Tile } from './api'
import { follow } from './color'
import Console from './Console.vue'
import Context from './Context.vue'
import { halt, halted, hang, lookSettings, undo } from './desk'
import { back, untidy } from './tidy'
import { copy, each, reveal, trash } from './pictures'
import Desktop from './Desktop.vue'
import Detail from './Detail.vue'
import Finder from './Finder.vue'
import Screens from './Screens.vue'
import { create, filing, order, spinChosen, takeOut } from './albums'
import Albums from './Albums.vue'
import Head from './Head.vue'
import Into from './Into.vue'
import Settings from './Settings.vue'
import Tidy from './Tidy.vue'
import {
  add,
  album,
  albums,
  around,
  arriving,
  big,
  broken,
  browse,
  choose,
  chosen,
  clearFilter,
  drag,
  empty,
  filtering,
  found,
  go,
  list,
  load,
  loaded,
  many,
  notice,
  opened,
  outdated,
  page,
  picked,
  say,
  screen,
  screens,
  search,
  SIZES,
  size,
  sorry,
  start,
  step,
  tiles,
  toggle,
  trying,
  tryOn,
  type Page,
} from './shelf'
import { Wall } from './wall'

follow(() => screens.value.find((s) => s.main)?.palette ?? [])

const box = useTemplateRef('box')
const sheet = useTemplateRef('sheet')
const desk = useTemplateRef('desk')
const finder = useTemplateRef('finder')
let wall: Wall | undefined
const edge = mac ? { top: 60, bottom: 146 } : { top: 0, bottom: 8 }

function height() {
  const want = SIZES[size.value]
  if (!(filtering.value || opened.value) || !list.value.length || list.value.length >= 60) return want
  const room = box.value!.clientHeight - edge.top - edge.bottom - over.value
  return [320, 280, 240, 208, 176, 142].find((h) => h >= want && wall!.fits(list.value, h, room)) ?? want
}
function show(keep: boolean) {
  over.value = head.value ? Math.max(0, head.value.offsetHeight - edge.top) : 0
  wall?.set(list.value, { target: height(), flip: arriving.value && !opened.value, head: over.value, ...edge, keep })
}
let from = ''
let home = { key: '', top: 0 }
function relist() {
  const now = opened.value ? `合輯 ${album.value}` : `${arriving.value}${found.value.key}`
  if (opened.value && !from.startsWith('合輯')) home = { key: from, top: box.value!.scrollTop }
  show(now === from)
  if (now !== from && now === home.key) box.value!.scrollTop = home.top
  from = now
}

const over = ref(0)
const head = useTemplateRef('head')
const tall = new ResizeObserver(() => head.value && head.value.offsetHeight - edge.top !== over.value && show(true))
watch(head, (h, old) => {
  if (old) tall.unobserve(old)
  if (h) tall.observe(h)
})
onBeforeUnmount(() => tall.disconnect())

onMounted(async () => {
  wall = new Wall(box.value!, sheet.value!, (a, b) => desk.value?.view(a, b))
  await Promise.all([start(), lookSettings().catch(() => {})])
  await nextTick()
  relist()
  watch(list, relist, { flush: 'post' })
  watch(size, () => show(true), { flush: 'post' })
  watch(many, (ids) => wall!.tick(ids), { flush: 'sync' })
  watch(
    picked,
    (id) => {
      wall!.pick(id)
      if (id !== null && walled.value && (big.value || trying.value)) wall!.reveal(id)
    },
    { flush: 'sync' },
  )
  watch(
    () =>
      screens.value
        .filter((s) => s.image !== null)
        .map((s) => [s.image!, opened.value && s.album === album.value ? '現在這張' : s.name] as const),
    (on) => {
      const uses = new Map<number, string>()
      for (const [id, name] of on)
        if (uses.get(id) !== name) uses.set(id, uses.has(id) ? `${uses.get(id)}、${name}` : name)
      wall!.use(uses)
    },
    { immediate: true },
  )
})
onBeforeUnmount(() => wall?.destroy())

let grab: { tile: Tile; x: number; y: number; more: boolean } | null = null
let slot: number | null = null
/** Whether a key came last, not a mouse button. A menu asked for by the keyboard does not say so itself. */
let keyed = false
const track = (e: Event) => (keyed = e.type === 'keydown')
function down(e: PointerEvent) {
  if (e.button || (e.target as Element).closest('.head :is(button, input)')) return
  box.value!.focus({ preventScroll: true })
  const tile = wall!.at(e.clientX, e.clientY)
  // On a Mac, ⌃ plus click is a right click
  const more = e.shiftKey || (mac ? e.metaKey : e.ctrlKey)
  if (!tile) return more ? undefined : choose([])
  grab = { tile, x: e.clientX, y: e.clientY, more }
  box.value!.setPointerCapture(e.pointerId)
}
const context = shallowRef<{ x: number; y: number; above?: number } | null>(null)
// Its items are about what is chosen, so it goes away as soon as that changes
watch([chosen, page, album, big, filing, trying], () => (context.value = null), { flush: 'sync' })
function ask(e: MouseEvent) {
  if ((e.target as Element).closest('.head input')) return
  e.preventDefault()
  // A Mac sends ⌃ plus click as a left press first
  const dragged = drag.value
  drop()
  if (dragged) return
  // Asked for by the keyboard it is about what is chosen, wherever the event says it comes from
  if (keyed) {
    const id = chosen.value.at(-1)
    if (id === undefined) return
    wall!.reveal(id)
    context.value = wall!.spot(id)
    return
  }
  const tile = wall!.at(e.clientX, e.clientY)
  if (!tile) return
  if (!chosen.value.includes(tile.id)) choose([tile.id])
  context.value = { x: e.clientX, y: e.clientY }
}
function shut() {
  context.value = null
  if (!big.value) box.value?.focus({ preventScroll: true })
}
function move(e: PointerEvent) {
  if (!grab) return wall!.hover(wall!.at(e.clientX, e.clientY)?.id ?? -1)
  if (!drag.value && Math.hypot(e.clientX - grab.x, e.clientY - grab.y) < 7) return
  const under = document.elementFromPoint(e.clientX, e.clientY)
  const on = under?.closest<HTMLElement>('[data-screen]')
  slot = opened.value && under?.closest('.wall') ? wall!.gap(e.clientX, e.clientY) : null
  if (slot === null) wall!.noGap()
  if (opened.value && !drag.value) requestAnimationFrame(creep)
  drag.value = { tile: grab.tile, x: e.clientX, y: e.clientY, over: on?.dataset.screen ?? null }
}
function creep() {
  const d = drag.value
  if (!d) return
  const r = box.value!.getBoundingClientRect()
  const [up, low] = [r.top + edge.top + 40 - d.y, d.y - (r.bottom - edge.bottom - 40)]
  if (up > 0) box.value!.scrollTop -= Math.min(16, up / 4)
  else if (low > 0 && !d.over && slot !== null) box.value!.scrollTop += Math.min(16, low / 4)
  if (slot !== null && (up > 0 || low > 0)) slot = wall!.gap(d.x, d.y)
  requestAnimationFrame(creep)
}
function settle(at: number, tile: Tile) {
  const ids = list.value.map((t) => t.id)
  const moved = many.value.includes(tile.id) ? ids.filter((id) => many.value.includes(id)) : [tile.id]
  const rest = (part: number[]) => part.filter((id) => !moved.includes(id))
  const to = [...rest(ids.slice(0, at)), ...moved, ...rest(ids.slice(at))]
  if (String(to) !== String(ids)) order(to)
}
function up() {
  if (drag.value?.over) hang(drag.value.over, drag.value.tile.id)
  else if (drag.value && slot !== null) settle(slot, drag.value.tile)
  else if (grab?.more && !drag.value) toggle(grab.tile.id)
  else if (grab && !drag.value) picked.value = picked.value === grab.tile.id ? null : grab.tile.id
  drop()
}
function twice(e: MouseEvent) {
  const tile = wall!.at(e.clientX, e.clientY)
  if (!tile || e.shiftKey || e.metaKey || e.ctrlKey) return
  picked.value = tile.id
  big.value = true
}
function drop() {
  grab = null
  slot = null
  drag.value = null
  wall?.noGap()
}
const ghost = computed(() => {
  const d = drag.value
  if (!d) return null
  const w = (112 * d.tile.w) / d.tile.h
  return {
    left: `${d.x - w * 0.35}px`,
    top: `${d.y - 112 * (d.over ? 1.02 : 0.6)}px`,
    width: `${w}px`,
    background: d.tile.color,
  }
})
const wheel = (e: WheelEvent) => !big.value && box.value!.scrollBy({ top: e.deltaY, behavior: 'instant' })

// Pinch to zoom on a trackpad: gesture events on a Mac, the wheel with Ctrl held on Windows
let spread = 1
const zoom = (by: number) => !big.value && (size.value = Math.min(SIZES.length - 1, Math.max(0, size.value + by)))
function pinch(e: Event & { scale?: number }) {
  e.preventDefault()
  if (e.type === 'gesturestart') spread = 1
  const k = (e.scale ?? 1) / spread
  if (k < 1.25 && k > 0.8) return
  spread = e.scale!
  zoom(k > 1 ? 1 : -1)
}
let rolled = 0
function roll(e: WheelEvent) {
  if (!e.ctrlKey) return
  e.preventDefault()
  rolled += e.deltaY
  if (Math.abs(rolled) < 60) return
  zoom(rolled < 0 ? 1 : -1)
  rolled = 0
}

const typing = () => document.activeElement instanceof HTMLInputElement && document.activeElement.type === 'text'
const peek = () => (picked.value === null ? say('先選一張圖') : (big.value = !big.value))
const put = () =>
  many.value.length
    ? opened.value
      ? say('一次只能掛一張')
      : spinChosen()
    : picked.value === null
      ? say('先選一張圖')
      : screen.value && hang(screen.value.id, picked.value)
const turn = (to: Page) => (empty.value ? say('先加入放桌布的資料夾') : go(to))
const revert = () => (page.value === 'tidy' ? back() : undo())
const acts: Record<string, () => void> = {
  add: browse,
  new: () => (empty.value ? turn('albums') : create()),
  library: () => turn('library'),
  albums: () => turn('albums'),
  desk: () => turn('desk'),
  tidy: () => turn('tidy'),
  halt: () => halt(!halted.value),
  settings: () => (mac ? void api.prefs().catch(sorry) : go('settings')),
  into: () => (chosen.value.length ? (filing.value = true) : say('先選一張圖')),
  all: () => {
    if (typing()) document.execCommand('selectAll')
    else if (!big.value && (page.value === 'library' || opened.value)) choose(list.value.map((t) => t.id))
  },
  find: async () => {
    context.value = null
    if (page.value !== 'library') turn('library')
    big.value = false
    await nextTick()
    finder.value?.focus()
  },
  big: peek,
  try: tryOn,
  hang: put,
  each,
  reveal,
  copy,
  trash,
  bigger: () => zoom(1),
  smaller: () => zoom(-1),
  undo: () => (typing() ? document.execCommand('undo') : revert()),
}
const KEYS: Record<string, string> = {
  n: 'new',
  l: 'into',
  a: 'all',
  1: 'library',
  2: 'albums',
  3: 'desk',
  4: 'tidy',
  ',': 'settings',
  o: 'add',
  f: 'find',
  '=': 'bigger',
  '+': 'bigger',
  '-': 'smaller',
  t: 'try',
  z: 'undo',
  r: 'reveal',
  c: 'copy',
}
// On a Mac the menu bar listens for the rest. In a text field these belong to the text
const MAC: Record<string, string> = { backspace: 'trash', c: 'copy' }
const TEXT = ['undo', 'all', 'copy', 'trash']
const ONCE = ['copy', 'reveal', 'trash']

const more = ref(false)
const MORE = computed<([string, string, string] | null)[]>(() => [
  ['add', '加入資料夾…', 'Ctrl+O'],
  ['new', '新合輯', 'Ctrl+N'],
  null,
  ['undo', '復原', 'Ctrl+Z'],
  ['bigger', '縮圖放大', 'Ctrl++'],
  ['smaller', '縮圖縮小', 'Ctrl+-'],
  null,
  ['halt', halted.value ? '繼續輪播' : '暫停所有輪播', ''],
  ['settings', '設定', 'Ctrl+,'],
])

const onButton = (e: Event) => e.target instanceof Element && e.target.matches('button:focus-visible')

function key(e: KeyboardEvent) {
  if (trying.value) return
  if (e.metaKey || e.ctrlKey || e.altKey) {
    const ours = !e.altKey && (mac ? e.metaKey && !e.ctrlKey && !e.shiftKey : e.ctrlKey)
    const act = ours && (mac ? MAC : KEYS)[e.key.toLowerCase()]
    if (!act || (TEXT.includes(act) && typing())) return
    e.preventDefault()
    // Holding the keys down must not go through the pictures one after another, or do the same again and again
    return e.repeat && ONCE.includes(act) ? undefined : acts[act]()
  }
  if (filing.value) return e.key === 'Escape' ? void (filing.value = false) : undefined
  if (context.value) return e.key === 'Escape' ? shut() : undefined
  if (typing() || !wall) return
  if (e.key === 'Escape') {
    if (drag.value) drop()
    else if (big.value) big.value = false
    else if (chosen.value.length) choose([])
    else if (opened.value) go('albums')
    else if (page.value === 'settings') go('library')
  } else if (!walled.value && !big.value) {
    return
  } else if ((e.key === 'Backspace' || e.key === 'Delete') && opened.value && !big.value) {
    takeOut()
  } else if (e.key === 'Delete' && !mac && !opened.value) {
    if (!e.repeat) trash()
  } else if (e.key === ' ' && picked.value !== null && !onButton(e)) {
    e.preventDefault()
    if (!e.repeat) big.value = !big.value
  } else if (e.key === 'Enter' && chosen.value.length && !onButton(e)) {
    e.preventDefault()
    if (e.repeat) return
    if (e.shiftKey && !many.value.length) each()
    else put()
  } else if (e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'ArrowUp' || e.key === 'ArrowDown') {
    if (document.activeElement instanceof HTMLInputElement) return
    e.preventDefault()
    if (big.value) return e.key === 'ArrowLeft' ? step(-1) : e.key === 'ArrowRight' ? step(1) : undefined
    const to = picked.value === null ? wall.first : wall.step(picked.value, e.key)
    if (to === null) return
    picked.value = to
    wall.reveal(to)
  }
}

async function see(id: number) {
  go('library')
  clearFilter()
  around.value = true
  // Changing a filter searches by itself. Let that go first, so it does not overwrite the search below
  await nextTick()
  await search()
  picked.value = id
  await nextTick()
  wall?.reveal(id, true)
}

const dropping = shallowRef<{ text: string; goal: Goal | null } | null>(null)
function landing(at: { x: number; y: number }) {
  if (page.value !== 'albums' || empty.value) return { text: '放開就加進圖庫', goal: null }
  // Tauri says pixels, but on a Mac these are points
  const k = mac ? 1 : devicePixelRatio
  const belt = document.elementFromPoint(at.x / k, at.y / k)?.closest<HTMLElement>('[data-album]')
  const a = opened.value ?? albums.value.find((a) => String(a.id) === belt?.dataset.album)
  return a
    ? { text: `放開就放進「${a.name}」`, goal: { old: a.id } }
    : { text: '放開就開一個新合輯', goal: 'new' as const }
}
const guesses = shallowRef<{ path: string; count: number }[]>([])
watch(empty, async (on) => (guesses.value = on ? await api.guess().catch(() => []) : []))
const offs: (() => void)[] = []
onMounted(async () => {
  window.addEventListener('keydown', key)
  offs.push(() => window.removeEventListener('keydown', key))
  // On Windows the menu comes with the release of the button, on a Mac with the press
  for (const t of ['pointerdown', 'pointerup', 'keydown'] as const) {
    window.addEventListener(t, track, true)
    offs.push(() => window.removeEventListener(t, track, true))
  }
  for (const t of ['gesturestart', 'gesturechange', 'gestureend'])
    box.value!.addEventListener(t, pinch as (e: Event) => void)
  // A listener that can block scrolling makes every scroll wait for the main thread. A Mac does not need it
  if (!mac) box.value!.addEventListener('wheel', roll, { passive: false })
  offs.push(await listen<string>('menu', (e) => !trying.value && acts[e.payload]?.()))
  offs.push(await listen<number>('see', (e) => !trying.value && see(e.payload).catch(sorry)))
  offs.push(
    await listen<string>('shelf', (e) => {
      if (e.payload === win.label) return
      outdated()
      Promise.all([load(), lookSettings()]).catch(sorry)
    }),
  )
  offs.push(
    await getCurrentWebview().onDragDropEvent(({ payload: p }) => {
      dropping.value = p.type === 'enter' || p.type === 'over' ? landing(p.position) : null
      if (p.type === 'drop') add(p.paths, landing(p.position).goal)
    }),
  )
})
onBeforeUnmount(() => offs.forEach((off) => off()))

const win = getCurrentWindow()
const large = computed(() => (big.value && picked.value !== null ? tiles.value.get(picked.value) : undefined))
const stage = useTemplateRef('stage')
watch(
  large,
  (on) => {
    if (on) return
    if (page.value === 'desk') choose([])
    box.value?.focus({ preventScroll: true })
  },
  { flush: 'post' },
)
watch(chosen, (ids) => ids.length || (filing.value = false))

const walled = computed(() => page.value === 'library' || !!opened.value)
const first = computed(() => empty.value && page.value !== 'settings')
async function jump(id: number) {
  if (!walled.value) go('library')
  await nextTick()
  wall?.reveal(id, true)
}
</script>

<template>
  <div
    v-show="!empty && !broken"
    ref="box"
    class="wall"
    :class="{ away: !walled }"
    tabindex="0"
    :inert="!!large || !walled"
    @pointerdown="down"
    @pointermove="move"
    @pointerup="up"
    @pointercancel="drop"
    @pointerleave="wall?.hover(-1)"
    @dblclick="twice"
    @contextmenu="ask"
  >
    <div ref="sheet" class="sheet" role="listbox" aria-multiselectable="true" :aria-label="opened?.name ?? '圖庫'" />
    <div v-if="opened" ref="head" class="head"
      ><Head :key="opened.id" :album="opened" @done="box?.focus({ preventScroll: true })"
    /></div>
    <div v-if="opened && !list.length" class="none" :style="{ top: `${over + edge.top + 40}px` }">
      <p class="kai" style="font-size: 28px; margin-bottom: 8px">這裡還沒有圖</p>
      <p class="dim" style="margin-bottom: 16px">在圖庫選幾張，再按「加入合輯」。也可以把圖檔拖進這個視窗。</p>
      <button class="soft" @click="go('library')">到圖庫選圖</button>
    </div>
    <div v-else-if="loaded && !list.length && !arriving && !empty" class="none">
      <template v-if="filtering">
        <p class="kai" style="font-size: 28px; margin-bottom: 8px">沒有這樣的圖</p>
        <p class="dim" style="margin-bottom: 16px">少一個條件試試看。</p>
        <button class="soft" @click="clearFilter">清掉條件</button>
      </template>
      <template v-else>
        <p class="kai" style="font-size: 28px; margin-bottom: 8px">這裡還沒有圖</p>
        <p class="dim">把圖放進資料夾，Seren 會自己發現。</p>
      </template>
    </div>
  </div>

  <template v-if="loaded && !walled && !first && !broken">
    <Desktop v-if="page === 'desk'" :inert="!!large" />
    <Tidy v-else-if="page === 'tidy'" />
    <div v-else-if="page === 'settings'" class="desktop">
      <div class="prefs"><h1 class="kai">設定</h1><Settings /></div>
    </div>
    <Albums v-else />
  </template>

  <div v-if="broken" class="start">
    <h1 class="kai">圖庫打不開</h1>
    <p class="dim">{{ broken.message }}</p>
  </div>
  <div v-else-if="first" class="start">
    <h1 class="kai">{{ list.length ? '桌面上現在的圖，已經在圖庫裡了' : '你的桌布放在哪裡？' }}</h1>
    <p class="dim">{{ list.length ? '再告訴 Seren 其他桌布放在哪。' : '' }}檔案會留在原處，不搬動也不改名。</p>
    <div class="stage" :style="{ width: `${stage?.map.w ?? 0}px`, height: `${stage?.map.h ?? 0}px` }"
      ><Screens ref="stage" big :width="600" :height="196"
    /></div>
    <div class="places">
      <div v-for="g in guesses" :key="g.path" class="row">
        <svg width="26" height="22" viewBox="0 0 54 46">
          <path
            d="M3 9a5 5 0 0 1 5-5h11l5 6h22a5 5 0 0 1 5 5v22a5 5 0 0 1-5 5H8a5 5 0 0 1-5-5z"
            fill="none"
            stroke="var(--ink2)"
            stroke-width="4"
          />
        </svg>
        <div class="grow">
          <div class="cut"><b>{{ g.path }}</b></div>
          <div class="dim cut">{{ g.count.toLocaleString() }} 張，現在的桌布就放在這裡</div>
        </div>
        <button class="main" @click="add([g.path])">加入</button>
      </div>
      <div class="row">
        <span class="grow dim">也可以把圖片或資料夾直接拖進這個視窗。</span>
        <button :class="guesses.length ? 'soft' : 'main'" @click="browse"
          >選擇資料夾… <small>{{ mac ? '⌘O' : 'Ctrl+O' }}</small></button
        >
      </div>
    </div>
  </div>

  <Transition name="big"><Detail v-if="large" :tile="large" @menu="context = $event" /></Transition>

  <div v-if="!large && walled" class="veil" />
  <div class="bar row" data-tauri-drag-region @wheel.passive="wheel">
    <span v-if="!mac" class="logo" />
    <template v-if="large">
      <div class="round glass"
        ><button class="back" @click="big = false"
          ><svg width="8" height="12" viewBox="0 0 8 12">
            <path
              d="M7 1L2 6l5 5"
              fill="none"
              stroke="currentColor"
              stroke-width="1.6"
              stroke-linecap="round"
              stroke-linejoin="round"
            /></svg
          ><span class="cut" style="max-width: 200px">{{
            opened?.name ?? (page === 'desk' ? '桌面' : '圖庫')
          }}</span></button
        ></div
      >
      <span class="grow" data-tauri-drag-region />
      <div class="round glass row">
        <button class="icon" aria-label="上一張" title="上一張" @click="step(-1)"
          ><svg width="8" height="12" viewBox="0 0 8 12">
            <path
              d="M7 1L2 6l5 5"
              fill="none"
              stroke="currentColor"
              stroke-width="1.6"
              stroke-linecap="round"
              stroke-linejoin="round"
            /></svg
        ></button>
        <button class="icon" aria-label="下一張" title="下一張" @click="step(1)"
          ><svg width="8" height="12" viewBox="0 0 8 12">
            <path
              d="M1 1l5 5-5 5"
              fill="none"
              stroke="currentColor"
              stroke-width="1.6"
              stroke-linecap="round"
              stroke-linejoin="round"
            /></svg
        ></button>
      </div>
    </template>
    <template v-else-if="!first && !broken">
      <nav class="nav glass">
        <button :class="{ on: page === 'library' }" :aria-current="page === 'library'" @click="go('library')"
          >圖庫</button
        >
        <button :class="{ on: page === 'albums' }" :aria-current="page === 'albums'" @click="go('albums')">合輯</button>
        <button :class="{ on: page === 'desk' }" :aria-current="page === 'desk'" @click="go('desk')">桌面</button>
        <button :class="{ on: page === 'tidy' }" :aria-current="page === 'tidy'" @click="go('tidy')"
          >整理<small v-if="untidy" class="num">{{ untidy.toLocaleString() }}</small></button
        >
      </nav>
      <span v-if="mac" class="grow" data-tauri-drag-region />
      <Finder v-if="page === 'library'" ref="finder" />
      <div v-if="page === 'library'" class="round glass"
        ><button class="icon" aria-label="加入資料夾" title="加入資料夾" @click="browse"
          ><svg width="15" height="15" viewBox="0 0 15 15">
            <path
              d="M7.5 1.5v12M1.5 7.5h12"
              stroke="currentColor"
              stroke-width="1.8"
              stroke-linecap="round"
            /></svg></button
      ></div>
    </template>
    <template v-if="!mac">
      <span v-if="!large" class="grow" data-tauri-drag-region />
      <button
        v-if="!broken"
        class="icon"
        aria-label="更多"
        title="更多"
        aria-haspopup="menu"
        :aria-expanded="more"
        @click="more = !more"
        ><svg width="16" height="4" viewBox="0 0 16 4">
          <path d="M2 2h.01M8 2h.01M14 2h.01" stroke="currentColor" stroke-width="3" stroke-linecap="round" /></svg
      ></button>
      <div class="caps">
        <button aria-label="縮到最小" @click="win.minimize()"
          ><svg width="10" height="10"><path d="M0 5h10" stroke="currentColor" /></svg
        ></button>
        <button aria-label="放到最大" @click="win.toggleMaximize()"
          ><svg width="10" height="10">
            <rect x=".5" y=".5" width="9" height="9" rx="1.4" fill="none" stroke="currentColor" /></svg
        ></button>
        <button aria-label="關閉" @click="win.close()"
          ><svg width="10" height="10"><path d="M0 0l10 10M10 0L0 10" stroke="currentColor" /></svg
        ></button>
      </div>
    </template>
  </div>

  <template v-if="more">
    <div style="position: absolute; inset: 0" @pointerdown="more = false" />
    <div class="pop menu rise more" role="menu" @keydown.esc.stop="more = false">
      <template v-for="(m, k) in MORE" :key="k">
        <button v-if="m" role="menuitem" @click="((more = false), acts[m[0]]())"
          ><span>{{ m[1] }}</span><small class="dim">{{ m[2] }}</small></button
        >
        <hr v-else />
      </template>
    </div>
  </template>

  <div v-show="!large && !['desk', 'tidy', 'settings'].includes(page)"
    ><Console v-if="loaded && !broken" ref="desk" @roll="wheel" @jump="jump"
  /></div>

  <Into v-if="filing && chosen.length" />
  <Context v-if="context" :at="context" @done="shut" />

  <div
    v-if="notice"
    class="pop toast"
    :class="{ high: page === 'desk' && !large, brief: page === 'tidy' && !empty, last: page === 'settings' }"
    role="status"
  >
    <span>{{ notice.text }}</span><button v-if="notice.undo" @click="revert">復原 {{ mac ? '⌘Z' : 'Ctrl+Z' }}</button>
  </div>
  <img v-if="drag" class="ghost" :src="thumb(drag.tile.hash, 320)" alt="" :style="ghost!" />
  <div v-if="dropping" class="drop kai">{{ dropping.text }}</div>
</template>
