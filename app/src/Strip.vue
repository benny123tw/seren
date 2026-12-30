<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, useTemplateRef, watch } from 'vue'
import { mac, thumb } from './api'
import { lit } from './albums'
import { albums, arriving, empty, found, opened, page, picked, scan, screens, tiles } from './shelf'

const props = withDefaults(defineProps<{ tall?: number; only?: number[] | null }>(), { tall: 38, only: undefined })
const emit = defineEmits<{ jump: [id: number] }>()
const box = useTemplateRef('box')
const canvas = useTemplateRef('canvas')
const frame = useTemplateRef('frame')
const width = ref(0)

const browsing = computed(() => page.value === 'albums' && !opened.value)
const all = computed(() => {
  if (!opened.value) return found.value.all
  const mine = new Set(opened.value.images)
  return found.value.all.filter((id) => mine.has(id))
})
const hit = computed(() => {
  if (props.only !== undefined) return props.only
  if (opened.value) return null
  if (!browsing.value) return found.value.hit
  const some = albums.value.filter((a) => lit.value === null || a.id === lit.value)
  return [...new Set(some.flatMap((a) => a.images))].filter((id) => place.value.has(id))
})
const place = computed(() => new Map(all.value.map((id, k) => [id, k])))
const share = computed(() =>
  scan.value?.asked && scan.value.found && !opened.value ? Math.min(1, scan.value.done / scan.value.found) : 1,
)
const at = (id: number) => {
  const k = place.value.get(id)
  return k === undefined ? null : ((k + 0.5) / all.value.length) * share.value
}

function draw() {
  const c = canvas.value
  if (!c || !width.value) return
  const W = (c.width = Math.round(width.value * devicePixelRatio))
  const H = (c.height = Math.round(props.tall * devicePixelRatio))
  const pen = c.getContext('2d')!
  // Clip the round corners here: with CSS, WebKit leaves the previous color in the corners when it repaints
  pen.beginPath()
  pen.roundRect(0, 0, W * share.value, H, (mac ? 6 : 2) * devicePixelRatio)
  pen.clip()
  const on = hit.value && new Set(hit.value)
  const w = (W * share.value) / all.value.length
  const gap = w > 14 ? Math.min(6, w * 0.08) : 0
  const bar = (id: number, k: number, tall: boolean) => {
    const h = tall ? H : H * 0.22
    pen.globalAlpha = tall ? 1 : 0.55
    pen.fillStyle = tiles.value.get(id)?.color ?? 'transparent'
    pen.fillRect(Math.floor(k * w), H - h, gap ? w - gap : Math.max(on && tall ? 3 : 0, Math.ceil(w) + 0.5), h)
  }
  all.value.forEach((id, k) => (!on || !on.has(id)) && bar(id, k, !on))
  if (on) all.value.forEach((id, k) => on.has(id) && bar(id, k, true))
}

type Mark = { left: number; text: string; n: number }
const marks = computed(() => {
  if (browsing.value) return []
  const here = opened.value?.id
  const list: Mark[] = screens.value
    .filter((s) => here === undefined || s.album === here)
    .flatMap((s) => {
      const x = s.image === null ? null : at(s.image)
      return x === null ? [] : [{ left: x, text: here === undefined ? s.name : '現在', n: 1 }]
    })
    .sort((a, b) => a.left - b.left)
  const out: Mark[] = []
  for (const m of list) {
    const z = out.at(-1)
    if (z && m.left - z.left < 0.1)
      Object.assign(z, {
        left: (z.left + m.left) / 2,
        text: here === undefined ? `${z.text}、${m.text}` : z.text,
        n: z.n + 1,
      })
    else out.push(m)
  }
  for (const m of out) if (here === undefined && m.n > 1 && m.n === screens.value.length) m.text = '每個螢幕'
  const x = picked.value === null ? null : at(picked.value)
  return x === null ? out : [...out.filter((m) => Math.abs(m.left - x) > 0.08), { left: x, text: '選取中', n: 1 }]
})

const peek = shallowRef<{ id: number; x: number } | null>(null)
let held = false
function under(e: PointerEvent) {
  const r = box.value!.getBoundingClientRect()
  const n = all.value.length
  let k = Math.min(n - 1, Math.max(0, Math.floor(((e.clientX - r.left) / r.width / share.value) * n)))
  if (hit.value?.length)
    k = hit.value.map((id) => place.value.get(id)!).reduce((a, b) => (Math.abs(b - k) < Math.abs(a - k) ? b : a))
  const id = all.value[k]
  return id === undefined ? null : { id, x: at(id)! * r.width }
}
function down(e: PointerEvent) {
  held = true
  box.value!.setPointerCapture(e.pointerId)
  move(e)
}
function move(e: PointerEvent) {
  peek.value = under(e)
  if (held && peek.value) emit('jump', peek.value.id)
}
const image = computed(() => (peek.value ? tiles.value.get(peek.value.id) : undefined))

let shown: [number | null, number | null] = [null, null]
function view(first: number | null, last: number | null) {
  shown = [first, last]
  const f = frame.value
  if (!f) return
  const [a, b] = [first === null ? null : at(first), last === null ? null : at(last)]
  const hide =
    a === null ||
    b === null ||
    arriving.value ||
    empty.value ||
    (props.only === undefined && (page.value !== 'library' || found.value.hit !== null))
  f.hidden = hide
  if (hide) return
  const w = width.value
  const half = (share.value / all.value.length / 2) * w
  const wide = Math.max(10, Math.abs(b - a) * w + half * 2 + 4)
  const left = Math.min(w - wide + 2, Math.max(-2, Math.min(a, b) * w - half - 2))
  f.style.width = `${wide}px`
  f.style.transform = `translateX(${left}px)`
}
defineExpose({ view })

/** Center the text where possible and move it inward near an edge. The arrow stays put. */
const inward = (x: number) => ({
  transform: `translateX(clamp(${-x - 8}px, -50%, calc(${width.value + 8 - x}px - 100%)))`,
})

let watcher: ResizeObserver
onMounted(() => {
  watcher = new ResizeObserver(() => (width.value = box.value!.clientWidth || width.value))
  watcher.observe(box.value!)
})
onBeforeUnmount(() => watcher.disconnect())
watch([width, all, hit, share, tiles], draw, { flush: 'post' })
watch([page, opened, all, width], () => view(...shown), { flush: 'post' })
</script>

<template>
  <div
    ref="box"
    class="strip"
    :style="{ height: `${tall}px` }"
    @pointerdown="down"
    @pointermove="move"
    @pointerup="held = false"
    @pointercancel="held = false"
    @pointerleave="peek = null"
  >
    <canvas ref="canvas" aria-hidden="true" />
    <div ref="frame" class="view" hidden />
    <span v-for="(m, k) in marks" :key="k" class="mark" :style="{ left: `${m.left * 100}%` }"
      ><span :style="inward(m.left * width)">{{ m.text }}</span></span
    >
    <img
      v-if="image"
      class="peek"
      :src="thumb(image.hash, 320)"
      alt=""
      :style="{ left: `${peek!.x}px`, background: image.color, aspectRatio: image.w / image.h }"
    />
  </div>
</template>
