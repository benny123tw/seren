<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, useTemplateRef, watch } from 'vue'
import { drop, EVERY, names, naming, on, plan, rename, spin } from './albums'
import { composing, type Album } from './api'
import { configure, halted } from './desk'
import { go, screen, screens } from './shelf'

const props = defineProps<{ album: Album }>()
const emit = defineEmits<{ done: [] }>()
const hung = computed(() => on(props.album.id))
const stopped = computed(() => props.album.plan.paused || halted.value)
async function turn() {
  const { id, plan: was } = props.album
  if (!stopped.value) return plan(id, { paused: true })
  if (halted.value) await configure({ paused: false })
  if (was.paused) await plan(id, { paused: false })
}
const every = computed(() => EVERY.find((e) => e[0] === props.album.plan.every)![1])

const title = useTemplateRef('title')
const text = ref(props.album.name)
watch(
  () => props.album.name,
  (name) => (text.value = name),
)
function named() {
  text.value = text.value.trim() || props.album.name
  if (text.value !== props.album.name) rename(props.album.id, text.value)
}
function leave(back: boolean) {
  if (back) text.value = props.album.name
  title.value!.blur()
  emit('done')
}
async function ask() {
  if (!naming.value) return
  naming.value = false
  await nextTick()
  title.value?.focus()
  title.value?.select()
}
watch(naming, ask)
onMounted(ask)
// WebKit sends no blur when a menu shortcut takes the page away
onBeforeUnmount(named)

const menu = ref<{ of: 'every' | 'screens'; left: string; top: string } | null>(null)
function open(of: 'every' | 'screens', e: MouseEvent) {
  const el = e.currentTarget as HTMLElement
  menu.value = { of, left: `${el.offsetLeft - 8}px`, top: `${el.offsetTop + el.offsetHeight + 6}px` }
}
</script>

<template>
  <div @keydown.esc="menu && ((menu = null), $event.stopPropagation())">
    <div class="row" style="gap: 12px">
      <button class="soft" @click="go('albums')">‹ 合輯</button>
      <span class="dim num">{{ album.images.length.toLocaleString() }} 張</span>
      <span class="grow" />
      <button class="soft" @click="drop">刪除合輯</button>
      <button v-if="hung.length" class="soft" @click="turn">{{ stopped ? '開始輪播' : '暫停輪播' }}</button>
      <button v-else class="main" :disabled="!screen || !album.images.length" @click="spin(album.id, screen!.id)"
        ><span class="cut">在{{ screen?.name }}輪播</span></button
      >
    </div>
    <input
      ref="title"
      v-model="text"
      type="text"
      class="title kai"
      aria-label="合輯的名字"
      title="點一下改名"
      spellcheck="false"
      maxlength="60"
      @blur="named"
      @keydown.enter.stop="composing($event) || leave(false)"
      @keydown.esc.stop="composing($event) || leave(true)"
    />
    <p class="kai plan">
      <button aria-haspopup="menu" @click="open('every', $event)">{{ every }}</button> 換一張，<button
        @click="plan(album.id, { shuffle: !album.plan.shuffle })"
        >{{ album.plan.shuffle ? '不照順序' : '照我排的順序' }}</button>，<button
        @click="plan(album.id, { night_dark: !album.plan.night_dark })"
        >{{ album.plan.night_dark ? '晚上只挑暗的' : '不分白天晚上' }}</button>，{{ hung.length ? '掛在 ' : ''
      }}<button aria-haspopup="menu" @click="open('screens', $event)">{{
        hung.length ? names(hung) : '還沒掛到螢幕上'
      }}</button>。
    </p>
    <template v-if="menu">
      <div style="position: fixed; inset: 0" @pointerdown.stop="menu = null" />
      <div class="pop menu rise" :style="{ left: menu.left, top: menu.top }">
        <template v-if="menu.of === 'every'">
          <button v-for="[id, text] in EVERY" :key="id" @click="(plan(album.id, { every: id }), (menu = null))"
            ><span>{{ text }}</span>{{ album.plan.every === id ? '✓' : '' }}</button
          >
        </template>
        <template v-else>
          <button v-for="s in screens" :key="s.id" :disabled="!album.images.length" @click="spin(album.id, s.id)"
            ><span class="cut">{{ s.name }}</span>{{ s.album === album.id ? '✓' : '' }}</button
          >
        </template>
      </div>
    </template>
  </div>
</template>
