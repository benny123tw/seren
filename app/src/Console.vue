<script setup lang="ts">
import { computed, ref, useTemplateRef } from 'vue'
import { filing, lit, spinChosen, takeOut } from './albums'
import { fitOf, mac } from './api'
import { BIN, hang } from './desk'
import { trash } from './pictures'
import Screens from './Screens.vue'
import Strip from './Strip.vue'
import {
  albums,
  big,
  choose,
  empty,
  fits,
  found,
  held,
  many,
  opened,
  page,
  pause,
  picked,
  scan,
  screen,
  SIZES,
  size,
  sort,
  SORTS,
  target,
  tiles,
  tryOn,
} from './shelf'

defineEmits<{ jump: [id: number]; roll: [e: WheelEvent] }>()
const strip = useTemplateRef('strip')
defineExpose({ view: (a: number | null, b: number | null) => strip.value?.view(a, b) })

const sorting = ref(false)
const sorted = computed(() => SORTS.find((s) => s[0] === sort.value)![1])
const n = (v: number) => v.toLocaleString()
const total = computed(() =>
  found.value.hit
    ? `${n(found.value.hit.length)} 張符合，共 ${n(found.value.all.length)} 張`
    : `${n(found.value.all.length)} 張`,
)
const reading = computed(() =>
  scan.value && (scan.value.asked || scan.value.found > 20) && scan.value.found > 0 ? scan.value : null,
)

const tile = computed(() => (picked.value === null ? undefined : tiles.value.get(picked.value)))
const fit = computed(() => {
  const f = fits.value.find((f) => f.display === screen.value?.id)
  return f ? fitOf(f) : ''
})
const about = computed(() => {
  if (opened.value)
    return opened.value.images.length ? `色帶只剩這個合輯的 ${n(opened.value.images.length)} 張` : '這個合輯還沒有圖'
  const a = albums.value.find((a) => a.id === lit.value)
  return a ? `「${a.name}」在圖庫裡的位置` : albums.value.length ? '高的線是已經放進合輯的' : '還沒有合輯'
})
const go = () => screen.value && tile.value && hang(screen.value.id, tile.value.id)
</script>

<template>
  <div class="console glass" @pointerdown="sorting = false" @wheel.passive="$emit('roll', $event)">
    <div class="minis"><Screens mark="target" :width="220" :height="72" @choose="target = $event" /></div>

    <div v-if="many.length" class="line row">
      <div class="grow cut">
        <b class="num">已選 {{ n(many.length) }} 張</b
        ><button class="dim" style="margin-left: 12px" @click="choose([])">取消選取</button>
      </div>
      <button v-if="!opened" class="soft roomy" @click="trash"
        >移到{{ BIN }} <small>{{ mac ? '⌘⌫' : 'Delete' }}</small></button
      >
      <button v-if="opened" class="soft" @click="takeOut">從合輯拿掉 <small>{{ mac ? '⌫' : 'Delete' }}</small></button>
      <button class="soft" @click="filing = true">加入合輯… <small>{{ mac ? '⌘L' : 'Ctrl+L' }}</small></button>
      <button v-if="!opened" class="main" :disabled="!screen" @click="spinChosen"
        ><span class="cut">在{{ screen?.name }}輪播這 {{ n(many.length) }} 張</span></button
      >
    </div>
    <div v-else-if="tile" class="line row">
      <div class="grow cut">
        <b>{{ tile.name }}</b>
        <span class="dim num" style="margin-left: 10px"
          >{{ tile.w }} × {{ tile.h }}<template v-if="fit">　在{{ screen?.name }}{{ fit }}</template></span
        >
      </div>
      <button v-if="opened" class="soft" @click="takeOut">從合輯拿掉</button>
      <button v-else class="soft" @click="filing = true">加入合輯…</button>
      <button class="soft roomy" @click="big = true">看大圖 <small>{{ mac ? '空白鍵' : 'Space' }}</small></button>
      <button class="soft" :disabled="!screen" @click="tryOn">試看 <small>{{ mac ? '⌘T' : 'Ctrl+T' }}</small></button>
      <button class="main" :disabled="!screen" @click="go">
        <span class="cut">掛到{{ screen?.name }}</span> <small>{{ mac ? '↩' : 'Enter' }}</small>
      </button>
    </div>
    <div v-else-if="reading" class="line row">
      <div class="grow cut">
        <b>正在讀取</b><span class="num" style="margin-left: 10px">{{ n(reading.done) }} / {{ n(reading.found) }}</span>
        <span class="dim" style="margin-left: 14px">已經讀進來的可以先用。</span>
      </div>
      <button class="soft" @click="pause(!held)">{{ held ? '繼續' : '暫停' }}</button>
    </div>
    <div v-else-if="empty" class="line row dim">每張圖都會在這裡變成一條線，從暗排到亮。</div>
    <div v-else-if="page === 'albums' && !opened" class="line row dim">{{ about }}</div>
    <div v-else class="line row">
      <span v-if="opened" class="dim num grow cut">{{ about }}</span>
      <button v-if="!opened" class="sorter row" :aria-expanded="sorting" @pointerdown.stop @click="sorting = !sorting">
        {{ sorted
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
      <span v-if="!opened" class="dim num grow cut">{{ total }}</span>
      <svg width="14" height="14" viewBox="0 0 14 14">
        <path
          d="M1 1h3v3H1zM5.5 1h3v3h-3zM10 1h3v3h-3zM1 5.5h3v3H1zM5.5 5.5h3v3h-3zM10 5.5h3v3h-3zM1 10h3v3H1zM5.5 10h3v3h-3zM10 10h3v3h-3z"
          fill="currentColor"
        />
      </svg>
      <input v-model.number="size" type="range" min="0" :max="SIZES.length - 1" step="1" aria-label="縮圖大小" />
      <svg width="16" height="14" viewBox="0 0 16 14">
        <rect x="1" y="1" width="14" height="12" fill="currentColor" />
      </svg>
    </div>
    <Strip ref="strip" @jump="$emit('jump', $event)" />
  </div>

  <template v-if="sorting">
    <div style="position: absolute; inset: 0" @pointerdown="sorting = false" />
    <div class="pop menu sorts rise">
      <button v-for="[id, text] in SORTS" :key="id" @click="((sort = id), (sorting = false))">
        <span>{{ text }}</span>{{ sort === id ? '✓' : '' }}
      </button>
    </div>
  </template>
</template>
