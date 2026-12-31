<script setup lang="ts">
import { computed, nextTick, onMounted, ref, shallowRef, useTemplateRef, watch } from 'vue'
import { EVERY } from './albums'
import { api, fitOf, largeFor, mac, thumb, type Focus, type Screen, type Tile } from './api'
import { around, crop, drag, piece, slice } from './crop'
import { configure, every, halted, hang, hangAll, lookSettings, next, settings, spread } from './desk'
import Reel from './Reel.vue'
import Screens from './Screens.vue'
import { albums, big, found, picked, screen, screens, sorry, target, tiles } from './shelf'
import { sizeOf } from './size'
import Strip from './Strip.vue'

type Mode = 'each' | 'same' | 'span'
const MODES: [Mode, string][] = [
  ['each', '各掛各的'],
  ['same', '全部同一張'],
  ['span', '一張橫跨'],
]
const several = computed(() => screens.value.length > 1)
const mode = ref<Mode>(several.value && screens.value.every((s) => s.span) ? 'span' : 'each')
const spanning = computed(() => several.value && mode.value === 'span')
const hint = computed(() => {
  if (!several.value) return '從下面挑一張圖就換上去。'
  if (spanning.value) return '依螢幕實際大小和位置對齊，邊框擋住的部分也算進去。'
  return mode.value === 'same' ? `從下面挑一張，${every()}一起換。` : '點一個螢幕，再從下面挑圖。'
})

const image = (s?: Screen) => (s?.image == null ? undefined : tiles.value.get(s.image))
function now(s: Screen) {
  const a = albums.value.find((a) => a.id === s.album)
  if (a)
    return `合輯「${a.name}」，${a.plan.paused || halted.value ? '已暫停' : `${EVERY.find((e) => e[0] === a.plan.every)![1]}換一張`}`
  const t = image(s)
  if (!t) return s.hash ? '不在圖庫裡的圖' : '讀不到現在的桌布'
  if (!s.span) return t.name
  const n = screens.value.filter((o) => o.span && o.image === s.image).length
  return `${t.name}，${n > 1 ? `橫跨${every(n)}` : '橫跨的一部分'}`
}
const same = computed(() =>
  screens.value.every((s) => s.image !== null && !s.span && s.image === screens.value[0].image)
    ? image(screens.value[0])
    : undefined,
)

const room = useTemplateRef('room')
const size = sizeOf(room)
const stage = useTemplateRef('stage')

const CAPTION = 52
const pick = shallowRef<{ tile: Tile; focus: Focus } | null>(null)
let asking = 0
async function show(id?: number) {
  const mine = ++asking
  const tile = id === undefined ? undefined : tiles.value.get(id)
  if (!tile) return void (pick.value = null)
  const d = await api.detail(tile.id).catch(sorry)
  if (d && mine === asking) pick.value = { tile, focus: d.focus }
}
const real = computed(() => screens.value.map((s) => s.real))
const whole = computed(() => around(real.value))
const cut = computed(
  () => pick.value && crop(pick.value.tile.w / pick.value.tile.h, whole.value.w / whole.value.h, pick.value.focus),
)
const px = (x: number, y: number, w: number, h: number) => ({
  left: `${x}px`,
  top: `${y}px`,
  width: `${w}px`,
  height: `${h}px`,
})
const spanned = computed(() => {
  const [p, c] = [pick.value, cut.value]
  if (!p || !c) return null
  const [w, h] = [whole.value.w / c.w, whole.value.h / c.h]
  const k = Math.min(size.w / w, size.h / h)
  const [W, H] = [w * k, h * k]
  const sharp = largeFor(H)
  const url = thumb(p.tile.hash, 640)
  const back = {
    backgroundColor: p.tile.color,
    backgroundImage: sharp && p.tile.h > 640 ? `url("${thumb(p.tile.hash, sharp)}"), url("${url}")` : `url("${url}")`,
  }
  const parts = screens.value.map((s) => ({ s, part: piece(p.tile.w / p.tile.h, real.value, s.real, p.focus) }))
  const scale = Math.max(...parts.map(({ s, part }) => s.px[0] / (part.w * p.tile.w)))
  return {
    W,
    H,
    ghost: { ...px((size.w - W) / 2, (size.h - H) / 2, W, H), ...back },
    all: px((size.w - W) / 2 + c.x * W, (size.h - H) / 2 + c.y * H, c.w * W, c.h * H),
    parts: parts.map(({ s, part }) => ({
      s,
      style: { ...px((part.x - c.x) * W, (part.y - c.y) * H, part.w * W, part.h * H), ...back, ...slice(part) },
    })),
    fit: fitOf({ display: '', cut: 1 - c.w * c.h, sides: c.w < c.h, scale, soft: scale > 1.15 }),
  }
})

let grab: { x: number; y: number; from: { x: number; y: number } } | null = null
const loose = computed(() => !!cut.value && (cut.value.w < 0.999 || cut.value.h < 0.999))
function down(e: PointerEvent) {
  if (e.button || !loose.value) return
  grab = { x: e.clientX, y: e.clientY, from: cut.value! }
  ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
}
function move(e: PointerEvent) {
  const [p, s] = [pick.value, spanned.value]
  if (!grab || !p || !s) return
  const focus = drag(
    p.tile.w / p.tile.h,
    whole.value.w / whole.value.h,
    p.focus,
    grab.from.x + (e.clientX - grab.x) / s.W,
    grab.from.y + (e.clientY - grab.y) / s.H,
  )
  pick.value = { ...p, focus }
}
const center = () => pick.value && (pick.value = { ...pick.value, focus: { x: 0.5, y: 0.5 } })

const wide = ref(false)
const all = computed(() => found.value.all.flatMap((id) => tiles.value.get(id) ?? []))
const reelful = computed(() => {
  if (!spanning.value || !wide.value) return all.value
  return all.value.filter((t) =>
    ((c) => c.w * c.h >= 0.6)(crop(t.w / t.h, whole.value.w / whole.value.h, { x: 0.5, y: 0.5 })),
  )
})
const on = computed(
  () => (spanning.value ? pick.value?.tile.id : mode.value === 'same' ? same.value?.id : screen.value?.image) ?? null,
)
function choose(id: number) {
  if (spanning.value) show(id)
  else if (mode.value === 'same') hangAll(id)
  else if (screen.value) hang(screen.value.id, id)
}
function adjust() {
  picked.value = screen.value!.image
  big.value = true
}

const reel = useTemplateRef('reel')
const strip = useTemplateRef('strip')
const reveal = () => on.value !== null && reel.value?.reveal(on.value)
onMounted(() => {
  lookSettings().catch(sorry)
  reveal()
})
watch(
  spanning,
  async (yes) => {
    if (!yes) return
    const span = screens.value.find((s) => s.span)?.image
    // What hangs on the desktop may have been trashed
    const ids = [span, pick.value?.tile.id, screen.value?.image, all.value[0]?.id]
    await show(ids.find((id) => id != null && tiles.value.has(id)) ?? undefined)
    await nextTick()
    reveal()
  },
  { immediate: true },
)
watch(wide, reveal, { flush: 'post' })

const gap = ref(0)
watch(settings, (s) => s && (gap.value = s.gap), { immediate: true })
const main = computed(() => screens.value.findIndex((s) => s.main) + 1)
const options = computed<[boolean, string][]>(() =>
  mac
    ? [
        [true, '套用到所有空間'],
        [false, '套用到目前的空間'],
      ]
    : [
        [true, `鎖定畫面也用螢幕 ${main.value} 這張`],
        [false, '鎖定畫面不跟著換'],
      ],
)
const option = computed(() => settings.value && (mac ? settings.value.follow_spaces : settings.value.lock_screen))
const opening = ref(false)
function set(yes: boolean) {
  opening.value = false
  configure(mac ? { follow_spaces: yes } : { lock_screen: yes })
}
</script>

<template>
  <div class="desktop" @keydown.esc="opening && ((opening = false), $event.stopPropagation())">
    <div class="tools row">
      <div v-if="several" class="seg">
        <button
          v-for="[id, text] in MODES"
          :key="id"
          :class="{ on: mode === id }"
          :aria-pressed="mode === id"
          @click="mode = id"
          >{{ text }}</button
        >
      </div>
      <span class="grow cut dim" :title="hint">{{ hint }}</span>
      <label
        v-if="spanning && settings"
        class="row"
        style="gap: 8px"
        title="兩個螢幕的畫面之間隔多遠，也就是兩道邊框加起來的寬度"
      >
        螢幕間隔
        <input v-model.number="gap" type="range" min="0" max="60" step="1" @change="configure({ gap })" /> <span
          class="num"
          style="width: 4.4em"
          >{{ gap }} 公釐</span
        >
      </label>
      <button v-if="settings" class="soft" aria-haspopup="menu" :aria-expanded="opening" @click="opening = !opening">
        {{ options.find((o) => o[0] === option)![1]
        }}<svg width="9" height="6" viewBox="0 0 9 6">
          <path
            d="M1 1l3.5 3.5L8 1"
            fill="none"
            stroke="currentColor"
            stroke-width="1.6"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
        </svg>
      </button>
    </div>

    <div ref="room" class="room">
      <template v-if="spanning">
        <template v-if="spanned">
          <div class="shade" :style="spanned.ghost" />
          <div
            class="spread"
            :class="{ loose }"
            :style="spanned.all"
            :title="loose ? '拖曳調整位置，點兩下回到中間' : ''"
            @pointerdown="down"
            @pointermove="move"
            @pointerup="grab = null"
            @pointercancel="grab = null"
            @dblclick="center"
          >
            <div v-for="(p, n) in spanned.parts" :key="p.s.id" class="mini" :style="p.style" :aria-label="p.s.name"
              ><b v-if="!mac">{{ n + 1 }}</b></div
            >
          </div>
        </template>
      </template>
      <div
        v-else
        class="stage"
        :style="{ width: `${stage?.map.w ?? 0}px`, height: `${(stage?.map.h ?? 0) + CAPTION}px` }"
      >
        <Screens
          ref="stage"
          v-slot="{ s }"
          big
          :mark="mode === 'same' ? 'all' : 'target'"
          :width="size.w"
          :height="size.h - CAPTION"
          @choose="target = $event"
        >
          <b class="cut">{{ s.name }}</b>
          <span class="cut dim" :title="now(s)">{{ now(s) }}</span>
        </Screens>
      </div>
    </div>

    <div class="console glass deck">
      <div v-if="spanning" class="line row">
        <div class="grow cut">
          <template v-if="pick">
            <b>{{ pick.tile.name }}</b
            ><span class="dim num" style="margin-left: 10px"
              >{{ pick.tile.w }} × {{ pick.tile.h }}　{{ spanned?.fit }}</span
            >
          </template>
        </div>
        <button class="soft" :class="{ on: wide }" :aria-pressed="wide" @click="wide = !wide">只看夠寬的</button>
        <button class="main" :disabled="!pick" @click="spread(pick!.tile.id, pick!.focus)">橫跨{{ every() }}</button>
      </div>
      <div v-else-if="mode === 'same' && several" class="line row">
        <div class="grow cut">
          <b>{{ every() }}</b><span style="margin-left: 14px">{{ same?.name ?? '現在掛的不一樣' }}</span>
        </div>
      </div>
      <div v-else-if="screen" class="line row">
        <div class="grow cut">
          <b>{{ screen.name }}</b
          ><span class="dim num" style="margin-left: 10px">{{ screen.px[0] }} × {{ screen.px[1] }}</span
          ><span style="margin-left: 14px">{{ now(screen) }}</span>
        </div>
        <button v-if="screen.more" class="soft" @click="next(screen.id)">換下一張</button>
        <button v-if="image(screen) && !screen.span" class="soft" @click="adjust">調整裁切</button>
      </div>
      <Reel ref="reel" :tiles="reelful" :on="on" @pick="choose" @view="(a, b) => strip?.view(a, b)" />
      <p v-if="!reelful.length" class="dim few">圖庫裡沒有夠寬的圖。</p>
      <Strip
        ref="strip"
        :tall="28"
        :only="reelful === all ? null : reelful.map((t) => t.id)"
        @jump="reel?.reveal($event)"
      />
    </div>

    <template v-if="opening">
      <div style="position: absolute; inset: 0" @pointerdown="opening = false" />
      <div class="pop menu rise options">
        <button v-for="[yes, text] in options" :key="text" @click="set(yes)"
          ><span>{{ text }}</span>{{ option === yes ? '✓' : '' }}</button
        >
      </div>
    </template>
  </div>
</template>
