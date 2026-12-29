// 介面共用的狀態：圖庫、螢幕、找圖的條件、讀圖的進度。
import { listen } from '@tauri-apps/api/event'
import { added } from './albums'
import { computed, reactive, ref, shallowRef, triggerRef, watch } from 'vue'
import { api, type Album, type Fail, type Filter, type Fit, type Folder, type Goal, type Scan, type Screen, type Sort, type Summary, type Tile, type Tried } from './api'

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
/** 五段縮圖大小，一列最高幾個點。 */
export const SIZES = [50, 88, 142, 208, 320]

export const tiles = shallowRef(new Map<number, Tile>())
export const folders = shallowRef<Folder[]>([])
export const screens = shallowRef<Screen[]>([])
/** `key` 是問的條件，答案晚一點才到，要靠它才知道這是哪一次的結果。 */
export const found = shallowRef<{ all: number[]; hit: number[] | null; key: string }>({ all: [], hit: null, key: '' })
export const sort = saved<Sort>('sort', 'light', (v) => SORTS.some((s) => s[0] === v))
export const size = saved<number>('size', 2, (v) => v in SIZES)
/** 要掛到哪個螢幕。 */
export const target = saved<string>('target', '', () => true)
export const picked = ref<number | null>(null)
/** 正在看大圖。看的是選取中的那張。 */
export const big = ref(false)
/** 選取中的圖掛在每個螢幕上會怎樣。 */
export const fits = shallowRef<Fit[]>([])
/** 正在桌面上試看，主視窗收起來了。 */
export const trying = ref(false)
export const drag = shallowRef<{ tile: Tile; x: number; y: number; over: string | null } | null>(null)
/** 選了兩張以上時是哪些，照選的順序。只選一張時用 `picked`。 */
export const many = shallowRef<number[]>([])
export const chosen = computed(() => (many.value.length ? many.value : picked.value === null ? [] : [picked.value]))
watch(picked, (id) => id !== null && (many.value = []), { flush: 'sync' })

/** 這幾張就是選取中的，會分清楚是一張還是好幾張。 */
export function choose(ids: number[]) {
  many.value = ids.length > 1 ? ids : []
  picked.value = ids.length === 1 ? ids[0] : null
}
export const toggle = (id: number) => choose(chosen.value.includes(id) ? chosen.value.filter((i) => i !== id) : [...chosen.value, id])

export const albums = shallowRef<Album[]>([])
export const page = ref<'library' | 'albums'>('library')
/** 打開的合輯。在合輯頁但沒有打開哪個，就是看全部的合輯。 */
export const album = shallowRef<number | null>(null)
export const opened = computed(() => albums.value.find((a) => a.id === album.value))
/** 換到別頁，選取的東西就放掉。 */
export function go(to: 'library' | 'albums', id: number | null = null) {
  page.value = to
  album.value = id
  big.value = false
  choose([])
}
export const broken = shallowRef<Fail | null>(null)
export const loaded = ref(false)

const none = (): Filter => ({ hue: null, tone: null, suits: null, unused: false, fresh: false, text: '' })
export const filter = reactive(none())
export const clearFilter = () => Object.assign(filter, none())
export const filtering = computed(() => !!(filter.hue || filter.tone || filter.suits || filter.unused || filter.fresh || filter.text.trim()))

export const screen = computed(() => screens.value.find((s) => s.id === target.value) ?? screens.value.find((s) => s.main) ?? screens.value[0])

// ── 提示 ──

export const notice = shallowRef<{ text: string; undo: boolean } | null>(null)
let fade = 0
export function say(text: string, undo = false) {
  notice.value = { text, undo }
  clearTimeout(fade)
  fade = window.setTimeout(() => (notice.value = null), 6000)
}
export const sorry = (e: unknown) => say((e as Fail)?.message ?? String(e))

// ── 讀圖 ──

export const scan = shallowRef<Pick<Scan, 'asked' | 'found' | 'done'> | null>(null)
export const held = ref(false)
/** 這次加進來的，照讀好的順序。 */
export const arrived = shallowRef<number[]>([])
/** 使用者自己加圖時，圖牆先只放剛進來的。設了條件就回到平常的樣子。 */
export const arriving = computed(() => !!scan.value?.asked && !filtering.value)

export const list = computed(() => (opened.value ? opened.value.images : arriving.value ? arrived.value : (found.value.hit ?? found.value.all)).flatMap((id) => tiles.value.get(id) ?? []))

/** 第一次用：圖庫裡最多只有桌面上那幾張。 */
export const empty = computed(
  () => loaded.value && !folders.value.length && !scan.value?.asked && [...tiles.value.keys()].every((id) => screens.value.some((s) => s.image === id)),
)

const count = (n: number) => n.toLocaleString()
function report(s: Summary) {
  const bad = [
    s.failed && `${count(s.failed)} 張讀不了`,
    s.in_cloud && `${count(s.in_cloud)} 張還在雲端，下載後會自動加進來`,
    s.unreadable.length && `沒有權限讀「${s.unreadable[0]}」`,
  ].filter(Boolean)
  const got = s.added + s.moved
  const head = got ? `加了 ${count(got)} 張` : bad.length ? '' : s.stopped ? '' : '這裡的圖都在圖庫裡了'
  const text = [head, ...bad].filter(Boolean).join('，')
  if (text) say(text)
}

async function onScan(s: Scan) {
  if (s.asked && !scan.value?.asked) {
    arrived.value = []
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
  // 收尾：有些圖可能不見了或回來了，全部重拿一次
  await load()
  scan.value = null
  if ('failed' in s.end) sorry(s.end.failed)
  else if (s.filled) landed(s.filled)
  else if (s.asked) report(s.end.done)
}
function landed({ album: id, count: n, new: fresh }: NonNullable<Scan['filled']>) {
  if (fresh && page.value === 'albums') go('albums', id)
  say(added(id, n), n > 0)
}

// ── 和後端要資料 ──

let asking = 0
export async function search() {
  const mine = ++asking
  const key = JSON.stringify([filter, sort.value])
  const f = await api.find({ ...filter }, sort.value)
  if (mine === asking) found.value = { ...f, key } // 打字很快時，只留最後一次的結果
}

export async function lookAround() {
  screens.value = await api.screens()
}
export async function lookAlbums() {
  albums.value = await api.albums()
  if (album.value !== null && !opened.value) go('albums')
}
/** 換過桌布或動過合輯之後。 */
export async function refresh() {
  await Promise.all([lookAround(), lookAlbums()])
  if (sort.value === 'used' || filter.unused) await search()
}

async function load() {
  const o = await api.open()
  tiles.value = new Map(o.tiles.map((t) => [t.id, t]))
  folders.value = o.folders
  if (picked.value !== null && !tiles.value.has(picked.value)) picked.value = null
  if (many.value.some((id) => !tiles.value.has(id))) choose(many.value.filter((id) => tiles.value.has(id)))
  await Promise.all([search(), lookAround(), lookAlbums()])
}

export async function add(paths: string[], goal: Goal | null = null) {
  try {
    if (!(await api.add(paths, goal))) say('這裡面沒有能當桌布的圖')
    else clearFilter()
  } catch (e) {
    sorry(e)
  }
}

export async function pause(on: boolean) {
  held.value = on
  await api.pause(on)
}

// ── 選取中的圖 ──

watch([picked, screens], async ([id], [old]) => {
  if (id !== old) fits.value = []
  if (id === null) return void (big.value = false)
  const f = await api.fits(id).catch(() => [])
  if (picked.value === id) fits.value = f
})

/** 往前或往後一張，到底就繞回來。 */
export function step(by: number) {
  const n = list.value.length
  if (!n) return
  const k = list.value.findIndex((t) => t.id === picked.value)
  picked.value = list.value[k < 0 ? 0 : (k + by + n) % n].id
}

/** 只看某種顏色。 */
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
async function onTried({ image, kept, fail }: Tried) {
  picked.value = image
  trying.value = false
  await refresh()
  if (fail) sorry(fail)
  else if (kept) say(`${screen.value?.name ?? '桌布'}換好了`, true)
}

// ── 掛圖 ──

export async function hang(display: string, image: number) {
  const s = screens.value.find((s) => s.id === display)
  try {
    await api.hang(display, image)
    say(`${s?.name ?? '桌布'}換好了`, true)
  } catch (e) {
    sorry(e)
  }
  await refresh()
}

export async function undo() {
  try {
    if (await api.undo()) notice.value = null
  } catch (e) {
    sorry(e)
  }
  await refresh()
}

export async function start() {
  try {
    let line = Promise.resolve() // 一個一個處理，免得上一輪的收尾蓋掉新的一輪
    await listen<Scan>('scan', (e) => (line = line.then(() => onScan(e.payload)).catch(sorry)))
    await listen<Tried>('tried', (e) => onTried(e.payload).catch(sorry))
    let soon = 0
    const later = () => {
      clearTimeout(soon) // 插拔螢幕會連續通知好幾次
      soon = window.setTimeout(refresh, 400)
    }
    await listen('desk', later) // 輪播換了一張也會通知
    await listen<Fail>('trouble', (e) => sorry(e.payload))
    window.addEventListener('focus', later) // 可能剛在系統設定換了桌布
    await load()
    loaded.value = true
  } catch (e) {
    broken.value = e as Fail
  }
  watch([() => ({ ...filter }), sort], search)
}
