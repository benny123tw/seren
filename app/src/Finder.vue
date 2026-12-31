<script setup lang="ts">
import { computed, onBeforeUnmount, useTemplateRef } from 'vue'
import { composing, mac, type Tone } from './api'
import { HUES, hueColor } from './color'
import { filter, filtering, found, screens, seeking as open, tiles } from './shelf'

onBeforeUnmount(() => (open.value = false))
const input = useTemplateRef('input')
defineExpose({ focus: () => input.value?.focus() })

const TONES: [Tone | null, string][] = [
  [null, '不限'],
  ['dark', '暗'],
  ['mid', '中間'],
  ['light', '亮'],
]
const hue = computed(() => (filter.hue === null ? null : filter.hue === 'gray' ? 12 : filter.hue.step))
const setHue = (h: number) => (filter.hue = hue.value === h ? null : h === 12 ? 'gray' : { step: h })
const share = computed(() => {
  const n = new Array<number>(13).fill(0)
  if (open.value) for (const t of tiles.value.values()) n[t.hue ?? 12]++
  const most = Math.max(1, ...n)
  return n.map((v) => 0.55 + 1.85 * (v / most))
})
const suits = computed(() => screens.value.find((s) => String(s.px) === String(filter.suits)))
const setSuits = (px: [number, number]) => (filter.suits = String(filter.suits) === String(px) ? null : px)

const tokens = computed(
  () =>
    [
      hue.value !== null && { text: HUES[hue.value], color: hueColor(hue.value), off: () => (filter.hue = null) },
      filter.tone && { text: TONES.find((t) => t[0] === filter.tone)![1], off: () => (filter.tone = null) },
      filter.suits && { text: `適合${suits.value?.name ?? '螢幕'}`, off: () => (filter.suits = null) },
      filter.unused && { text: '沒用過', off: () => (filter.unused = false) },
      filter.fresh && { text: '最近兩個月', off: () => (filter.fresh = false) },
    ].filter((t) => !!t) as { text: string; color?: string; off: () => void }[],
)
const search = useTemplateRef('search')
const left = computed(() =>
  mac || !open.value ? undefined : { left: `${search.value!.getBoundingClientRect().left}px` },
)
function esc() {
  open.value = false
  input.value?.blur()
}
</script>

<template>
  <div v-if="open" style="position: fixed; inset: 0" @pointerdown="esc" />
  <div ref="search" class="search glass" :class="{ wide: tokens.length }">
    <svg width="14" height="14" viewBox="0 0 14 14">
      <circle cx="6" cy="6" r="4.6" fill="none" stroke="currentColor" stroke-width="1.6" />
      <path d="M9.5 9.5L13 13" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
    </svg>
    <button v-for="t in tokens" :key="t.text" class="token" :aria-label="`移除條件：${t.text}`" @click="t.off">
      <i v-if="t.color" :style="{ background: t.color }" />{{ t.text }}
      <svg width="8" height="8" viewBox="0 0 8 8">
        <path d="M1 1l6 6M7 1L1 7" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
      </svg>
    </button>
    <input
      ref="input"
      v-model="filter.text"
      aria-label="找圖"
      :placeholder="tokens.length ? '' : '找圖：顏色、明暗、檔名'"
      spellcheck="false"
      @focus="open = true"
      @keydown.esc.stop="composing($event) || esc()"
      @keydown.enter.stop="composing($event) || esc()"
    />
  </div>

  <div v-if="open" class="pop finder rise" :style="left">
    <div class="row" style="margin-bottom: 8px"
      ><b class="grow">顏色</b><span class="dim">從圖庫裡實際的顏色挑</span></div
    >
    <div class="hues">
      <button
        v-for="(name, h) in HUES"
        :key="h"
        :class="{ on: hue === h }"
        :style="{ background: hueColor(h), flexGrow: share[h] }"
        :aria-label="name"
        :title="name"
        :aria-pressed="hue === h"
        @click="setHue(h)"
      />
    </div>
    <b>明暗</b>
    <div class="seg">
      <button
        v-for="[tone, text] in TONES"
        :key="text"
        :class="{ on: filter.tone === tone }"
        @click="filter.tone = tone"
        >{{ text }}</button
      >
    </div>
    <b>不裁切、不放大就能用在</b>
    <div class="row suits">
      <button
        v-for="s in screens"
        :key="s.id"
        class="grow"
        :class="{ on: String(filter.suits) === String(s.px) }"
        @click="setSuits(s.px)"
      >
        <i
          :style="{
            '--ar': s.px[0] / s.px[1],
            '--h': s.px[0] > s.px[1] * 2 ? '22px' : s.px[0] > s.px[1] ? '26px' : '34px',
          }"
        />
        <span class="cut">{{ s.name }}</span>
      </button>
    </div>
    <div class="row" style="gap: 8px; margin-top: 18px">
      <button class="token" :class="{ on: filter.unused }" @click="filter.unused = !filter.unused">沒用過</button>
      <button class="token" :class="{ on: filter.fresh }" @click="filter.fresh = !filter.fresh">最近兩個月</button>
      <span class="grow" />
      <b class="num">{{ (filtering && found.hit ? found.hit : found.all).length.toLocaleString() }} 張</b>
    </div>
  </div>
</template>
