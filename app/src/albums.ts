import { ref } from 'vue'
import { api, type Plan, type Screen } from './api'
import { act } from './desk'
import { album, albums, choose, chosen, go, lift, many, notice, opened, refresh, screen, screens } from './shelf'

export const lit = ref<number | null>(null)
export const filing = ref(false)
export const naming = ref(false)

const n = (v: number) => v.toLocaleString()
const nameOf = (id: number) => albums.value.find((a) => a.id === id)?.name ?? '合輯'
export const added = (id: number, count: number) =>
  count ? `${n(count)} 張加進「${nameOf(id)}」了` : `本來就在「${nameOf(id)}」了`
export const EVERY: [Plan['every'], string][] = [
  ['morning', '每天早上'],
  ['hour', '每小時'],
  ['wake', '每次喚醒電腦'],
]
export const on = (id: number): Screen[] => screens.value.filter((s) => s.album === id)
export const names = (list: Screen[]) =>
  list.length > 1 && list.length === screens.value.length ? '每一個螢幕' : list.map((s) => s.name).join('和')

export async function create() {
  const ids = chosen.value
  filing.value = false
  const id = await act(() => api.albumNew(ids, null), ids.length ? () => `${n(ids.length)} 張放進新合輯了` : undefined)
  if (id === undefined) return
  go('albums', id)
  naming.value = true
}

export function file(id: number) {
  const ids = chosen.value
  filing.value = false
  return act(
    () => api.albumAdd(id, ids),
    (count) => added(id, count),
    refresh,
    (count) => count > 0,
  )
}

export async function spinChosen() {
  const [ids, s] = [many.value, screen.value]
  if (!s || !ids.length) return
  // Before it is done, so pressing again does not make a second album
  const again = lift()
  const id = await act(
    () => api.albumNew(ids, s.id),
    () => `${s.name}開始輪播這 ${n(ids.length)} 張`,
  )
  if (id === undefined) again()
}

export async function takeOut() {
  const [a, ids] = [opened.value, chosen.value]
  if (!a || !ids.length) return
  choose([])
  await act(
    () => api.albumRemove(a.id, ids),
    () => `${n(ids.length)} 張從「${a.name}」拿掉了，圖還在圖庫裡`,
  )
}

const find = (id: number) => albums.value.find((a) => a.id === id)

export function order(ids: number[]) {
  const a = opened.value
  return (
    a &&
    act(
      () => api.albumOrder(a.id, ids),
      () => (find(a.id)?.plan.shuffle ? '順序排好了，不過現在是不照順序換' : '順序排好了'),
    )
  )
}

/** Working on a new album keeps it. An undo still on offer for making it would do nothing. */
const settle = (work: () => Promise<boolean>) =>
  act(async () => {
    if ((await work()) && notice.value?.undo) notice.value = null
  })
export const rename = (id: number, name: string) => settle(() => api.albumName(id, name))
export const plan = (id: number, change: Partial<Plan>) => settle(() => api.albumPlan(id, change))

export async function drop() {
  const a = opened.value
  if (!a) return
  if (
    (await act(
      () => api.albumDelete(a.id),
      () => `「${a.name}」刪掉了，圖還在圖庫裡`,
    )) !== undefined
  )
    album.value = null
}

export function spin(id: number, display: string) {
  const s = screens.value.find((s) => s.id === display)!
  let has = false
  return act(
    async () => {
      const now = on(id).map((s) => s.id)
      has = now.includes(display)
      if (!has && find(id)?.plan.paused) await api.albumPlan(id, { paused: false })
      await api.albumSpin(id, has ? now.filter((d) => d !== display) : [...now, display])
    },
    () => (has ? `${s.name}停在現在這張` : `${s.name}開始輪播「${nameOf(id)}」`),
  )
}
