import { listen } from '@tauri-apps/api/event'
import { open } from '@tauri-apps/plugin-dialog'
import { added } from './albums'
import { computed, reactive, ref, shallowRef, triggerRef, watch } from 'vue'
import {
  api,
  type Album,
  type Fail,
  type Filter,
  type Fit,
  type Folder,
  type Goal,
  type Scan,
  type Screen,
  type Sort,
  type Summary,
  type Tidy,
  type Tile,
  type Tried,
} from './api'

const saved = <T extends string | number>(key: string, or: T, ok: (v: T) => boolean) => {
  const raw = localStorage.getItem(key)
  const v = (typeof or === 'number' ? Number(raw) : raw) as T
  const r = ref(raw !== null && ok(v) ? v : or)
  watch(r, (v) => localStorage.setItem(key, String(v)))
  return r
}

export const SORTS: [Sort, string][] = [
  ['light', '從暗到亮'],
  ['hue', '依色相'],
  ['added', '最近加入'],
  ['used', '最常用'],
]
export const SIZES = [50, 88, 142, 208, 320]

export const tiles = shallowRef(new Map<number, Tile>())
export const folders = shallowRef<Folder[]>([])
export const screens = shallowRef<Screen[]>([])
export const found = shallowRef<{ all: number[]; hit: number[] | null; key: string }>({ all: [], hit: null, key: '' })
export const sort = saved<Sort>('sort', 'light', (v) => SORTS.some((s) => s[0] === v))
export const size = saved<number>('size', 2, (v) => v in SIZES)
export const target = saved<string>('target', '', () => true)
export const picked = ref<number | null>(null)
export const big = ref(false)
/** The search field is open. What an input method is still composing is not in `filter` yet. */
export const seeking = ref(false)
export const fits = shallowRef<Fit[]>([])
export const tidy = shallowRef<Tidy>({ twins: [], small: [], frame: null, lost: [], about: {} })
export const trying = ref(false)
export const drag = shallowRef<{ tile: Tile; x: number; y: number; over: string | null } | null>(null)
export const many = shallowRef<number[]>([])
export const chosen = computed(() => (many.value.length ? many.value : picked.value === null ? [] : [picked.value]))
watch(picked, (id) => id !== null && (many.value = []), { flush: 'sync' })

export function choose(ids: number[]) {
  many.value = ids.length > 1 ? ids : []
  picked.value = ids.length === 1 ? ids[0] : null
}
export const toggle = (id: number) =>
  choose(chosen.value.includes(id) ? chosen.value.filter((i) => i !== id) : [...chosen.value, id])

export const albums = shallowRef<Album[]>([])
export type Page = 'library' | 'albums' | 'desk' | 'tidy' | 'settings'
export const page = ref<Page>('library')
export const album = shallowRef<number | null>(null)
export const opened = computed(() => albums.value.find((a) => a.id === album.value))
export function go(to: Page, id: number | null = null) {
  page.value = to
  album.value = id
  big.value = false
  choose([])
}
/**
 * Takes the selection away for an action on it, or moves it on to `next`, which the big picture view then shows. If the
 * action fails, the result puts back what was chosen and shown, unless the user has moved on.
 */
export function lift(next: number[] = []) {
  const now = () => `${page.value} ${album.value} ${big.value} ${chosen.value}`
  const [ids, open, sought] = [chosen.value, big.value, JSON.stringify(filter)]
  choose(next)
  big.value = open && next.length > 0
  const left = now()
  return () => {
    if (now() !== left) return
    choose(ids.filter((id) => tiles.value.has(id)))
    // Not over a new search. And before pruning, which leaves alone what the big picture view shows
    big.value = open && chosen.value.length > 0 && !seeking.value && JSON.stringify(filter) === sought
    prune()
  }
}
export const broken = shallowRef<Fail | null>(null)
export const loaded = ref(false)

const none = (): Filter => ({ hue: null, tone: null, suits: null, unused: false, fresh: false, text: '' })
export const filter = reactive(none())
export const clearFilter = () => Object.assign(filter, none())
export const filtering = computed(
  () => !!(filter.hue || filter.tone || filter.suits || filter.unused || filter.fresh || filter.text.trim()),
)

export const screen = computed(
  () => screens.value.find((s) => s.id === target.value) ?? screens.value.find((s) => s.main) ?? screens.value[0],
)

export const notice = shallowRef<{ text: string; undo: boolean } | null>(null)
let fade = 0
export function say(text: string, undo = false) {
  notice.value = { text, undo }
  clearTimeout(fade)
  fade = window.setTimeout(() => (notice.value = null), 6000)
}
export const sorry = (e: unknown) => say((e as Fail)?.message ?? String(e))
let elsewhere = 0
/** How many things other windows have done. The backend remembers only the last one, so after one of theirs this window cannot offer undo. */
export const others = () => elsewhere
export function outdated() {
  elsewhere++
  if (notice.value?.undo) notice.value = null
}

export const scan = shallowRef<Pick<Scan, 'asked' | 'found' | 'done'> | null>(null)
export const held = ref(false)
export const arrived = shallowRef<number[]>([])
/** While importing, show only the new pictures. Looking for a particular one shows them all. */
export const around = ref(false)
export const arriving = computed(() => !!scan.value?.asked && !filtering.value && !around.value)

export const list = computed(() =>
  (opened.value ? opened.value.images : arriving.value ? arrived.value : (found.value.hit ?? found.value.all)).flatMap(
    (id) => tiles.value.get(id) ?? [],
  ),
)

/** What the wall no longer shows is no longer chosen, or the next action would be about pictures nobody sees. */
function prune() {
  if (big.value || !chosen.value.length || (page.value !== 'library' && !opened.value)) return
  const shown = new Set(list.value.map((t) => t.id))
  const left = chosen.value.filter((id) => shown.has(id))
  if (left.length < chosen.value.length) choose(left)
}
watch([list, big], prune)

export const empty = computed(
  () =>
    loaded.value &&
    !folders.value.length &&
    !scan.value?.asked &&
    [...tiles.value.keys()].every((id) => screens.value.some((s) => s.image === id)),
)

const count = (n: number) => n.toLocaleString()
export function report(s: Summary) {
  const bad = [
    s.failed && `${count(s.failed)} 張讀不了`,
    s.in_cloud && `${count(s.in_cloud)} 張還在雲端，下載後會自動加進來`,
    s.unreadable.length && `沒有權限讀「${s.unreadable[0]}」`,
  ].filter(Boolean)
  const got = s.added + s.moved
  const head = got ? `加了 ${count(got)} 張` : bad.length ? '' : s.stopped ? '' : '這次沒有加入新的圖'
  const text = [head, ...bad].filter(Boolean).join('，')
  if (text) say(text)
}

async function onScan(s: Scan) {
  if (s.asked && !scan.value?.asked) {
    arrived.value = []
    around.value = false
    held.value = false
  }
  for (const t of s.fresh) tiles.value.set(t.id, t)
  if (s.fresh.length) {
    triggerRef(tiles)
    if (s.asked) arrived.value = [...arrived.value, ...s.fresh.map((t) => t.id)]
  }
  if (!s.end) {
    scan.value = { asked: s.asked, found: s.found, done: s.done }
    if (s.asked && s.fresh.length) await search()
    return
  }
  const was = others()
  try {
    await load()
  } finally {
    scan.value = null
  }
  if ('failed' in s.end) sorry(s.end.failed)
  else if (s.filled) landed(s.filled, was)
  else if (s.asked) report(s.end.done)
}
function landed({ album: id, count: n, new: fresh }: NonNullable<Scan['filled']>, was: number) {
  if (fresh && page.value === 'albums') go('albums', id)
  say(added(id, n), n > 0 && was === others())
}

let asking = 0
export async function search() {
  const mine = ++asking
  const key = JSON.stringify([filter, sort.value])
  const f = await api.find({ ...filter }, sort.value)
  if (mine === asking) found.value = { ...f, key }
}

/** Replies can overtake each other. One that is older than what is already shown is dropped. */
function inOrder<T>(ask: () => Promise<T>, show: (now: T) => void) {
  let [asked, shown] = [0, 0]
  return async () => {
    const mine = ++asked
    const now = await ask()
    if (mine < shown) return
    shown = mine
    show(now)
  }
}
export const lookAround = inOrder(
  () => api.screens(),
  (now) => (screens.value = now),
)
export const lookAlbums = inOrder(
  () => api.albums(),
  (now) => {
    albums.value = now
    if (album.value !== null && !opened.value) go('albums')
  },
)
const lookUntidy = inOrder(
  () => api.tidy(),
  (now) => (tidy.value = now),
)
export async function refresh() {
  await Promise.all([lookAround(), lookAlbums(), lookUntidy()])
  if (sort.value === 'used' || filter.unused) await search()
}

export async function load() {
  const o = await api.open()
  tiles.value = new Map(o.tiles.map((t) => [t.id, t]))
  folders.value = o.folders
  if (picked.value !== null && !tiles.value.has(picked.value)) picked.value = null
  if (many.value.some((id) => !tiles.value.has(id))) choose(many.value.filter((id) => tiles.value.has(id)))
  await Promise.all([search(), lookAround(), lookAlbums(), lookUntidy()])
}

export async function add(paths: string[], goal: Goal | null = null) {
  try {
    if (!(await api.add(paths, goal))) say('這裡面沒有能當桌布的圖')
    else clearFilter()
  } catch (e) {
    sorry(e)
  }
}

export async function browse() {
  const dir = await open({ directory: true, multiple: true, title: '選擇放桌布的資料夾' })
  if (dir) await add([dir].flat())
}

export async function pause(on: boolean) {
  held.value = on
  await api.pause(on)
}

watch([picked, screens], async ([id], [old]) => {
  if (id !== old) fits.value = []
  if (id === null) return void (big.value = false)
  const f = await api.fits(id).catch(() => [])
  if (picked.value === id) fits.value = f
})

export function step(by: number) {
  const n = list.value.length
  if (!n) return
  const k = list.value.findIndex((t) => t.id === picked.value)
  picked.value = list.value[k < 0 ? 0 : (k + by + n) % n].id
}

export function only(hue: number | null) {
  go('library')
  clearFilter()
  filter.hue = hue === null ? 'gray' : { step: hue }
}

export async function tryOn() {
  const [id, s] = [picked.value, screen.value]
  if (id === null) return say('先選一張圖')
  if (!s || trying.value) return
  const ids = list.value.map((t) => t.id)
  trying.value = true
  try {
    await api.tryStart(s.id, id, ids.includes(id) ? ids : [id, ...ids])
  } catch (e) {
    trying.value = false
    sorry(e)
  }
}
async function onTried({ image, kept, changed, fail }: Tried) {
  const was = others()
  picked.value = image
  trying.value = false
  await refresh()
  if (fail) sorry(fail)
  else if (changed) say(`${screen.value?.name ?? '桌布'}換好了`, was === others())
  else if (kept && !notice.value?.undo) say(`${screen.value?.name ?? '桌布'}已經是這張了`)
}

export async function start() {
  try {
    let line = Promise.resolve()
    await listen<Scan>('scan', (e) => (line = line.then(() => onScan(e.payload)).catch(sorry)))
    await listen<Tried>('tried', (e) => onTried(e.payload).catch(sorry))
    let soon = 0
    const later = () => {
      clearTimeout(soon)
      soon = window.setTimeout(refresh, 400)
    }
    await listen('desk', later)
    await listen<Fail>('trouble', (e) => sorry(e.payload))
    window.addEventListener('focus', later)
    await load()
    loaded.value = true
  } catch (e) {
    broken.value = e as Fail
  }
  watch([() => ({ ...filter }), sort], search)
}
