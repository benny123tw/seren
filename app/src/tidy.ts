import { open } from '@tauri-apps/plugin-dialog'
import { computed, ref, shallowRef, watch } from 'vue'
import { api, mac, type Lost, type Pile } from './api'
import { act, undo } from './desk'
import { load, notice, others, say, tidy } from './shelf'

export type Tab = 'twins' | 'small' | 'lost'
export const BIN = mac ? '垃圾桶' : '資源回收筒'
const n = (v: number) => v.toLocaleString()

/** Two at a time within a group: `keep[0]` against the next one not compared yet. */
export type Duel = Pile & { ids: number[] }
export type Pick = 'left' | 'right' | 'both'
export const begin = (ids: number[]): Duel => ({ ids, keep: [ids[0]], out: [] })
export const rival = (d: Duel): number | undefined => d.ids[d.keep.length + d.out.length]
export function decide(d: Duel, pick: Pick): Duel {
  const [[top, ...rest], next] = [d.keep, rival(d)]
  if (next === undefined) return d
  if (pick === 'both') return { ...d, keep: [top, ...rest, next] }
  return pick === 'left' ? { ...d, out: [...d.out, next] } : { ...d, keep: [next, ...rest], out: [...d.out, top] }
}
const keyOf = (ids: number[]) => ids.join()

export const tab = ref<Tab>('twins')
const picks = shallowRef(new Map<string, Duel>())
const spot = ref('')
export const unwanted = shallowRef(new Set<number>())
export const duels = computed(() => tidy.value.twins.map((ids) => picks.value.get(keyOf(ids)) ?? begin(ids)))
export const duel = computed(() => {
  const todo = duels.value.filter((d) => rival(d) !== undefined)
  return todo.find((d) => keyOf(d.ids) === spot.value) ?? todo[0]
})
export const losing = computed(() => tidy.value.lost.reduce((sum, l) => sum + l.count, 0))
export const untidy = computed(() => tidy.value.twins.length + tidy.value.small.length + losing.value)

export const piles = computed<Pile[]>(() => {
  if (tab.value === 'twins') return duels.value.filter((d) => d.out.length).map(({ keep, out }) => ({ keep, out }))
  const out = tab.value === 'small' ? tidy.value.small.map((s) => s.id).filter((id) => unwanted.value.has(id)) : []
  return out.length ? [{ keep: [], out }] : []
})
export const out = computed(() => piles.value.flatMap((p) => p.out))

watch(tidy, (t) => {
  const keys = new Set(t.twins.map(keyOf))
  const small = new Set(t.small.map((s) => s.id))
  picks.value = new Map([...picks.value].filter(([k]) => keys.has(k)))
  unwanted.value = new Set([...unwanted.value].filter((id) => small.has(id)))
})

// The backend remembers only the last action, so it takes at most one slot
let trail: (() => unknown)[] = []
const done = () => (trail = [...trail.filter((t) => t !== undo), undo])
export const forgetTrail = () => (trail = [])
export const back = () => (trail.pop() ?? undo)()

function mark(d: Duel, now: Duel | undefined) {
  const next = new Map(picks.value)
  if (now) next.set(keyOf(d.ids), now)
  else next.delete(keyOf(d.ids))
  picks.value = next
}
function put(d: Duel, now: Duel | undefined) {
  const [was, at] = [picks.value, spot.value]
  mark(d, now)
  notice.value = null
  trail.push(() => {
    picks.value = was
    spot.value = at
  })
}
export async function pick(how: Pick) {
  const d = duel.value
  if (!d) return
  const now = decide(d, how)
  if (rival(now) !== undefined || now.out.length) return put(d, now)
  // Move to the next group first, so quick repeated presses do not land on the same one
  mark(d, now)
  done()
  if (
    (await act(
      () => api.keepBoth(d.ids),
      () => '都留著，以後不會再問',
      load,
    )) !== undefined
  )
    return
  mark(d, undefined)
  trail = trail.filter((t) => t !== undo)
}
/** Clicking a group that was already decided reopens it. */
export function visit(d: Duel) {
  if (rival(d) === undefined) put(d, undefined)
  spot.value = keyOf(d.ids)
}
export function toggle(id: number) {
  const next = new Set(unwanted.value)
  if (!next.delete(id)) next.add(id)
  unwanted.value = next
}

export async function toss() {
  const [all, was] = [piles.value, others()]
  const r = await act(() => api.toss(all), undefined, load)
  if (!r) return
  const bad = r.failed ? `${n(r.failed)} 張沒辦法丟，${r.why?.message}` : ''
  say([r.done && `${n(r.done)} 張移到${BIN}了`, bad].filter(Boolean).join('；'), r.done > 0 && was === others())
  if (!r.done) return
  forgetTrail()
  done()
}

export async function find(l: Lost) {
  const folder = 'folder' in l.what
  const to = await open({
    directory: folder,
    title: folder ? `「${l.name}」現在在哪裡？` : `「${l.name}」這個檔案現在在哪裡？`,
  })
  if (typeof to !== 'string') return
  if (
    (await act(
      () => api.relink(l.what, to),
      (k) => (k > 1 ? `找回 ${n(k)} 張` : '找回來了'),
      load,
    )) !== undefined
  )
    done()
}
export async function forget(l: Lost) {
  if (
    (await act(
      () => api.forget(l.what),
      (k) => `${n(k)} 張從圖庫移除了，檔案沒有動`,
      load,
    )) !== undefined
  )
    done()
}
