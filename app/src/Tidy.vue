<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, useTemplateRef, watch } from 'vue'
import { largeFor, mac, thumb, tierFor, weigh, type Lost, type Tile } from './api'
import { every } from './desk'
import { albums, screens, tidy, tiles } from './shelf'
import { sizeOf } from './size'
import {
  BIN,
  duel,
  duels,
  find,
  forget,
  forgetTrail,
  losing,
  out,
  pick,
  rival,
  tab,
  toggle,
  toss,
  unwanted,
  visit,
  type Tab,
} from './tidy'

const n = (v: number) => v.toLocaleString()
const TABS = computed<[Tab, string][]>(() => [
  ['twins', `重複 ${n(tidy.value.twins.length)} 組`],
  ['small', `太小 ${n(tidy.value.small.length)} 張`],
  ['lost', `找不到檔案 ${n(losing.value)} 張`],
])
const frame = computed(() => screens.value.find((s) => s.id === tidy.value.frame))
const hint = computed(() => {
  if (tab.value === 'lost') return '檔案被移走，或外接硬碟沒接上。'
  if (tab.value === 'small')
    return frame.value
      ? `${screens.value.length > 1 ? `在${every()}上都會糊。` : ''}外框是${frame.value.name}，圖用原尺寸放進去。點一下決定要不要。`
      : ''
  const many = duel.value?.ids.length ?? 2
  return many > 2 ? `這張圖有 ${many} 個版本，一次比兩個。點一下要留的那張。` : '同一張圖的兩個版本。點一下要留的那張。'
})

const room = useTemplateRef('room')
const size = sizeOf(room)
const FOOT = 58
const month = (t: number) => new Date(t).toLocaleDateString('zh-TW', { year: 'numeric', month: 'long' })
const area = (t: Tile) => t.w * t.h
const pair = computed(() => {
  const d = duel.value
  const both = d ? [d.keep[0], rival(d)!].flatMap((id) => tiles.value.get(id) ?? []) : []
  if (both.length < 2) return []
  const about = both.map((t) => tidy.value.about[t.id])
  return both.map((t, k) => {
    const [other, a] = [both[1 - k], about[k]]
    const s = Math.min((size.w - 24) / 2 / t.w, (size.h - FOOT) / t.h)
    const [w, h] = [Math.max(0, t.w * s), Math.max(0, t.h * s)]
    const sharp = largeFor(h)
    const url = `url("${thumb(t.hash, 640)}")`
    return {
      t,
      best: k === 0,
      style: {
        width: `${w}px`,
        height: `${h}px`,
        backgroundColor: t.color,
        backgroundImage: sharp && t.h > 640 ? `url("${thumb(t.hash, sharp)}"), ${url}` : url,
      },
      bigger: area(t) > area(other),
      weight: a ? weigh(a.bytes) : '',
      heavier: !!a && a.bytes > (about[1 - k]?.bytes ?? 0),
      folder: a?.folder ?? '',
      where: a ? `${a.folder.split(/[/\\]/).filter(Boolean).at(-1) ?? a.folder}，${month(a.added)}` : '',
    }
  })
})
const SIDES = ['left', 'right'] as const

const smalls = computed(() => {
  const s = frame.value
  if (!s) return []
  return tidy.value.small.flatMap(({ id, scale }) => {
    const t = tiles.value.get(id)
    return t
      ? {
          t,
          no: unwanted.value.has(id),
          note: `${t.w} × ${t.h}，要放大 ${scale.toFixed(1)} 倍`,
          style: { width: `${(t.w / s.px[0]) * 100}%`, height: `${(t.h / s.px[1]) * 100}%`, background: t.color },
        }
      : []
  })
})
const shape = computed(() =>
  frame.value
    ? {
        aspectRatio: `${frame.value.px[0]} / ${frame.value.px[1]}`,
        width: `min(100%, ${Math.round((300 * frame.value.px[0]) / frame.value.px[1])}px)`,
      }
    : {},
)
const why = (l: Lost) => {
  const what = 'folder' in l.what ? '資料夾' : '檔案'
  return `${l.unplugged ? '硬碟沒接上' : `${what}已經不在這裡`}${'folder' in l.what ? `，${n(l.count)} 張` : ''}`
}

const none = computed(() => {
  if (tab.value === 'small') return tidy.value.small.length ? null : ['沒有太小的圖', '每張圖至少在一個螢幕上夠清楚。']
  if (tab.value === 'lost') return tidy.value.lost.length ? null : ['每個檔案都找得到', '']
  if (duel.value) return null
  return tidy.value.twins.length
    ? ['都挑完了', '按右下角的按鈕才會動到檔案。想重挑就點左下角的縮圖。']
    : ['沒有重複的圖', '看起來一樣、大小或格式不同的，會在這裡讓你挑。']
})

const queue = useTemplateRef('queue')
watch([duel, tab], () =>
  nextTick(() => queue.value?.querySelector('.on')?.scrollIntoView({ block: 'nearest', inline: 'center' })),
)

const asking = ref(false)
const sure = useTemplateRef('sure')
async function ask() {
  asking.value = true
  await nextTick()
  sure.value?.focus()
}
function go() {
  asking.value = false
  toss()
}
watch(out, (ids) => ids.length || (asking.value = false))
watch(tab, () => (asking.value = false))
const going = computed(() => out.value.flatMap((id) => tiles.value.get(id) ?? []))
const after = computed(() => {
  const ids = new Set(out.value)
  const filed = new Set(albums.value.flatMap((a) => a.images).filter((id) => ids.has(id))).size
  return [
    filed && (tab.value === 'twins' ? '合輯裡的會換成留下的那張。' : `其中 ${n(filed)} 張在合輯裡，會一起拿掉。`),
    screens.value.some((s) => s.image !== null && ids.has(s.image)) && '正掛在桌面上的會先留一份，桌面不會變空白。',
  ].filter(Boolean)
})

const KEYS: Record<string, 'left' | 'right' | 'both'> = { ArrowLeft: 'left', ArrowRight: 'right', ArrowDown: 'both' }
function key(e: KeyboardEvent) {
  if (e.key === 'Escape' && asking.value) return void (asking.value = false)
  const how = KEYS[e.key]
  if (!how || tab.value !== 'twins' || asking.value || e.metaKey || e.ctrlKey || e.altKey || e.repeat) return
  e.preventDefault()
  pick(how)
}
onMounted(() => window.addEventListener('keydown', key))
onBeforeUnmount(() => {
  window.removeEventListener('keydown', key)
  forgetTrail()
})
</script>

<template>
  <div class="desktop">
    <div class="tools row">
      <div class="seg">
        <button
          v-for="[id, text] in TABS"
          :key="id"
          class="num"
          :class="{ on: tab === id }"
          :aria-pressed="tab === id"
          @click="tab = id"
          >{{ text }}</button
        >
      </div>
      <span v-if="!none" class="grow cut dim" :title="hint">{{ hint }}</span>
    </div>

    <div ref="room" class="pairs" :hidden="tab !== 'twins'">
      <div v-for="(p, k) in pair" :key="p.t.id">
        <div class="shot">
          <button :class="{ on: p.best }" :style="p.style" :aria-label="`留下 ${p.t.name}`" @click="pick(SIDES[k])"
            ><span v-if="p.best">建議留這張</span></button
          >
        </div>
        <div class="row" style="gap: 14px">
          <div class="grow">
            <div class="cut called" :title="p.t.name">{{ p.t.name }}</div>
            <div class="row num cut" style="gap: 14px">
              <component :is="p.bigger ? 'b' : 'span'">{{ p.t.w }} × {{ p.t.h }}</component>
              <component :is="p.heavier ? 'b' : 'span'">{{ p.weight }}</component>
              <span class="dim cut" :title="p.folder">{{ p.where }}</span>
            </div>
          </div>
          <button :class="p.best ? 'main' : 'soft'" @click="pick(SIDES[k])"
            >留這張 <small>{{ k ? '→' : '←' }}</small></button
          >
        </div>
      </div>
    </div>

    <div v-if="tab === 'small' && !none" class="scroll">
      <div class="smalls">
        <button
          v-for="s in smalls"
          :key="s.t.id"
          :class="{ no: s.no }"
          :aria-pressed="s.no"
          :aria-label="`不要 ${s.t.name}`"
          @click="toggle(s.t.id)"
        >
          <span class="screen" :style="shape"
            ><img :src="thumb(s.t.hash, tierFor(160))" alt="" loading="lazy" draggable="false" :style="s.style"
          /></span>
          <span class="row" style="gap: 8px; margin-top: 9px"
            ><b class="grow cut">{{ s.t.name }}</b><span class="said">{{ s.no ? '不要' : '先留著' }}</span></span
          >
          <span class="dim num cut" style="display: block; margin-top: 2px">{{ s.note }}</span>
        </button>
      </div>
    </div>

    <div v-if="tab === 'lost' && !none" class="scroll">
      <div v-for="l in tidy.lost" :key="JSON.stringify(l.what)" class="astray row">
        <img :src="thumb(l.hash, 320)" alt="" loading="lazy" draggable="false" />
        <div class="grow">
          <div class="cut called">{{ l.name }}</div>
          <div class="row dim num" :title="l.place"
            ><span class="cut">{{ l.place }}</span><span style="flex: none">，{{ why(l) }}</span></div
          >
        </div>
        <button class="soft" @click="find(l)">重新指定位置…</button>
        <button class="soft" @click="forget(l)">從圖庫移除</button>
      </div>
    </div>

    <div v-if="none" class="none">
      <p class="kai" style="font-size: 28px; margin-bottom: 8px">{{ none[0] }}</p>
      <p class="dim">{{ none[1] }}</p>
    </div>

    <div class="console glass short row">
      <div v-if="tab === 'twins' && duels.length" ref="queue" class="queue">
        <button
          v-for="d in duels"
          :key="d.ids.join()"
          :class="{ on: d === duel, done: rival(d) === undefined }"
          :style="{ backgroundImage: `url(&quot;${thumb(tiles.get(d.keep[0])?.hash ?? '', 128)}&quot;)` }"
          :aria-label="`${rival(d) === undefined ? '重挑' : '挑'} ${tiles.get(d.keep[0])?.name}`"
          @click="visit(d)"
        />
      </div>
      <span v-if="tab === 'lost'" class="grow cut dim"
        >接上硬碟或把檔案放回原處，就會自己恢復。從圖庫移除只是不再列出來，不會動到檔案。</span
      >
      <template v-else>
        <span class="grow cut"
          ><b class="num">已經挑出 {{ n(out.length) }} 張不要的</b
          ><span class="dim" style="margin-left: 10px">到這一步才會動到檔案，還可以從{{ BIN }}救回來。</span></span
        >
        <button v-if="tab === 'twins' && duel" class="soft" @click="pick('both')">兩張都留 <small>↓</small></button>
        <button class="main num" :disabled="!out.length" aria-haspopup="dialog" @click="ask"
          >把 {{ n(out.length) }} 張移到{{ BIN }}…</button
        >
      </template>
    </div>

    <template v-if="asking">
      <div style="position: absolute; inset: 0" @pointerdown="asking = false" />
      <div class="pop sure rise" role="dialog" :aria-label="`移到${BIN}`">
        <p class="kai" style="font-size: 23px">把 {{ n(out.length) }} 張移到{{ BIN }}？</p>
        <div class="going"
          ><img
            v-for="t in going"
            :key="t.id"
            :src="thumb(t.hash, 128)"
            :alt="t.name"
            :title="t.name"
            loading="lazy"
            draggable="false"
            :style="{ aspectRatio: `${t.w} / ${t.h}`, background: t.color }"
        /></div>
        <p v-for="line in after" :key="String(line)" class="dim">{{ line }}</p>
        <div class="row" style="gap: 8px; margin-top: 16px; justify-content: flex-end">
          <button class="soft" @click="asking = false">取消 <small>{{ mac ? 'esc' : 'Esc' }}</small></button>
          <button ref="sure" class="main" @click="go">移到{{ BIN }}</button>
        </div>
      </div>
    </template>
  </div>
</template>
