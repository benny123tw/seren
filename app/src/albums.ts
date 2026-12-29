// 合輯能做的事。每一件都可以復原，做完重拿一次合輯和螢幕。
import { ref } from 'vue'
import { api, type Plan, type Screen } from './api'
import { album, albums, choose, chosen, go, many, opened, refresh, say, screen, screens, sorry } from './shelf'

/** 滑鼠停在哪個合輯上，色帶會標出它的圖在哪裡。 */
export const lit = ref<number | null>(null)
/** 正在挑要加進哪個合輯。 */
export const filing = ref(false)
/** 剛開的合輯，名字等著改。 */
export const naming = ref(false)

const n = (v: number) => v.toLocaleString()
const nameOf = (id: number) => albums.value.find((a) => a.id === id)?.name ?? '合輯'
export const added = (id: number, count: number) => (count ? `${n(count)} 張加進「${nameOf(id)}」了` : `本來就在「${nameOf(id)}」了`)
export const EVERY: [Plan['every'], string][] = [
  ['morning', '每天早上'],
  ['hour', '每小時'],
  ['wake', '每次喚醒電腦'],
]
/** 掛著這個合輯的螢幕。 */
export const on = (id: number): Screen[] => screens.value.filter((s) => s.album === id)
export const names = (list: Screen[]) => (list.length > 1 && list.length === screens.value.length ? '每一個螢幕' : list.map((s) => s.name).join('和'))

/** 做一件事，成功就說一聲。 */
async function act<T>(work: () => Promise<T>, done?: (r: T) => string) {
  try {
    const r = await work()
    await refresh()
    if (done) say(done(r), true)
    return r
  } catch (e) {
    await refresh()
    sorry(e)
  }
}

/** 開一個新合輯，裝選好的圖，沒選就是空的。然後等著取名字。 */
export async function create() {
  const ids = chosen.value
  filing.value = false
  const id = await act(() => api.albumNew(ids, null), ids.length ? () => `${n(ids.length)} 張放進新合輯了` : undefined)
  if (id === undefined) return
  go('albums', id)
  naming.value = true
}

export async function file(id: number) {
  const ids = chosen.value
  filing.value = false
  const count = await act(() => api.albumAdd(id, ids))
  if (count !== undefined) say(added(id, count), count > 0)
}

/** 選好的這幾張直接在選定的螢幕上輪播。 */
export async function spinChosen() {
  const [ids, s] = [many.value, screen.value]
  if (!s || !ids.length) return
  if ((await act(() => api.albumNew(ids, s.id), () => `${s.name}開始輪播這 ${n(ids.length)} 張`)) !== undefined) choose([])
}

export async function takeOut() {
  const [a, ids] = [opened.value, chosen.value]
  if (!a || !ids.length) return
  await act(() => api.albumRemove(a.id, ids), () => `${n(ids.length)} 張從「${a.name}」拿掉了，圖還在圖庫裡`)
  choose([])
}

export const order = (ids: number[]) =>
  opened.value && act(() => api.albumOrder(opened.value!.id, ids), () => (opened.value?.plan.shuffle ? '順序排好了，不過現在是不照順序換' : '順序排好了'))

export const rename = (id: number, name: string) => act(() => api.albumName(id, name))
export const plan = (change: Partial<Plan>) => opened.value && act(() => api.albumPlan(opened.value!.id, { ...opened.value!.plan, ...change }))

export async function drop() {
  const a = opened.value
  if (!a) return
  if ((await act(() => api.albumDelete(a.id), () => `「${a.name}」刪掉了，圖還在圖庫裡`)) !== undefined) album.value = null
}

/** 掛上去或拿下來。拿下來的螢幕留著現在那張。 */
export function spin(id: number, display: string) {
  const s = screens.value.find((s) => s.id === display)!
  const now = on(id).map((s) => s.id)
  const has = now.includes(display)
  const p = albums.value.find((a) => a.id === id)!.plan
  return act(
    async () => {
      if (!has && p.paused) await api.albumPlan(id, { ...p, paused: false })
      await api.albumSpin(id, has ? now.filter((d) => d !== display) : [...now, display])
    },
    () => (has ? `${s.name}停在現在這張` : `${s.name}開始輪播「${nameOf(id)}」`),
  )
}
