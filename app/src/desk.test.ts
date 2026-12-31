import { beforeEach, expect, test, vi } from 'vitest'
import type { Album, Screen, Tried } from './api'

const broken = { code: 'db', message: 'cannot read' }
const back = vi.hoisted(() => {
  vi.stubGlobal('window', { addEventListener() {}, setTimeout: () => 0 })
  vi.stubGlobal('localStorage', { getItem: () => null, setItem() {} })
  return {
    calls: [] as string[],
    fail: {} as Record<string, unknown>,
    changed: true,
    undone: true,
    settled: false,
    hit: null as number[] | null,
    heard: {} as Record<string, (e: { payload: unknown }) => unknown>,
  }
})
vi.mock('@tauri-apps/plugin-dialog', () => ({}))
vi.mock('@tauri-apps/api/event', () => ({
  listen: async (name: string, on: (e: { payload: unknown }) => unknown) => void (back.heard[name] = on),
}))
vi.mock('./api', () => {
  const answer = (name: string, of: () => unknown) => async () => {
    back.calls.push(name)
    if (back.fail[name]) throw back.fail[name]
    return of()
  }
  const album: Album = {
    id: 1,
    name: 'Night',
    plan: { every: 'hour', shuffle: false, night_dark: false, paused: false },
    images: [7, 8, 9],
  }
  return {
    mac: true,
    api: {
      open: answer('open', () => ({ tiles: [7, 8, 9].map((id) => ({ id })), folders: [] })),
      find: answer('find', () => ({ all: [7, 8, 9], hit: back.hit })),
      screens: answer('screens', () => [{ id: 'A', name: 'A', main: true } as Screen]),
      albums: answer('albums', () => [album]),
      tidy: answer('tidy', () => ({ twins: [], small: [{ id: 7, scale: 2 }], frame: null, lost: [], about: {} })),
      fits: answer('fits', () => []),
      hang: answer('hang', () => back.changed),
      hangAll: answer('hangAll', () => back.changed),
      undo: answer('undo', () => back.undone),
      albumNew: answer('albumNew', () => 2),
      albumRemove: answer('albumRemove', () => null),
      albumName: answer('albumName', () => back.settled),
      toss: answer('toss', () => ({ done: 1, failed: 0, why: null })),
    },
  }
})

const { hang, hangAll, undo } = await import('./desk')
const { create, rename, spinChosen, takeOut } = await import('./albums')
const { choose, chosen, go, load, notice, outdated, search, start } = await import('./shelf')
const { tab, toggle, toss } = await import('./tidy')

const times = (name: string) => back.calls.filter((c) => c === name).length

beforeEach(async () => {
  Object.assign(back, { fail: {}, changed: true, undone: true, settled: false, hit: null })
  await load()
  go('library')
  back.calls = []
  notice.value = null
})

test('a failed refresh does not hide that the action worked', async () => {
  back.fail = { screens: broken }
  await hang('A', 7)
  expect(notice.value).toEqual({ text: 'A換好了', undo: true })
})

test('a failed refresh does not hide why the action failed', async () => {
  back.fail = { screens: broken, hang: { code: 'desktop', message: 'the system refused' } }
  await hang('A', 7)
  expect(notice.value).toEqual({ text: 'the system refused', undo: false })
})

test('undo says so when there is nothing to undo', async () => {
  back.undone = false
  await undo()
  expect(notice.value).toEqual({ text: '沒有可以復原的動作', undo: false })
})

test('hanging what is already there offers no undo of its own', async () => {
  back.changed = false
  await hang('A', 7)
  expect(notice.value).toEqual({ text: 'A已經是這張了', undo: false })
  notice.value = null
  await hangAll(7)
  expect(notice.value).toEqual({ text: '一個螢幕都已經是這張了', undo: false })
})

test('pressing twice keeps the undo that the first press offered', async () => {
  await hang('A', 7)
  back.changed = false
  await hang('A', 7)
  expect(notice.value).toEqual({ text: 'A換好了', undo: true })
})

test('another window acting before this action starts does not take its undo away', async () => {
  const hung = hang('A', 7)
  outdated()
  await hung
  expect(notice.value).toEqual({ text: 'A換好了', undo: true })
})

test('taking pictures out twice in a row sends it once', async () => {
  go('albums', 1)
  choose([7, 8])
  await Promise.all([takeOut(), takeOut()])
  expect(times('albumRemove')).toBe(1)
  expect(notice.value).toEqual({ text: '2 張從「Night」拿掉了，圖還在圖庫裡', undo: true })
})

test('starting a rotation twice in a row makes one album', async () => {
  choose([7, 8])
  await Promise.all([spinChosen(), spinChosen()])
  expect(times('albumNew')).toBe(1)
  expect(chosen.value).toEqual([])
})

test('a rotation that could not start keeps the pictures chosen', async () => {
  back.fail = { albumNew: broken }
  choose([7, 8])
  await spinChosen()
  expect(chosen.value).toEqual([7, 8])
})

test('a rotation that could not start chooses nothing on the page opened since', async () => {
  back.fail = { albumNew: broken }
  choose([7, 8])
  const started = spinChosen()
  go('desk')
  await started
  expect(chosen.value).toEqual([])
})

test('a rotation that could not start does not choose what a search has hidden meanwhile', async () => {
  back.fail = { albumNew: broken }
  choose([7, 8, 9])
  const started = spinChosen()
  back.hit = [8, 9]
  await search()
  await started
  expect(chosen.value).toEqual([8, 9])
})

test('naming a new album takes back the undo for making it, which would do nothing', async () => {
  choose([7, 8])
  await create()
  expect(notice.value).toEqual({ text: '2 張放進新合輯了', undo: true })
  await rename(2, 'Day')
  expect(notice.value?.undo).toBe(true)
  back.settled = true
  await rename(2, 'Night')
  expect(notice.value).toBe(null)
})

test('keeping a try-on says what it did, and an undo from before stays', async () => {
  await start()
  const kept = (changed: boolean) =>
    back.heard.tried({ payload: { image: 7, kept: true, changed, fail: null } satisfies Tried })
  await kept(false)
  expect(notice.value).toEqual({ text: 'A已經是這張了', undo: false })
  await kept(true)
  expect(notice.value).toEqual({ text: 'A換好了', undo: true })
  await kept(false)
  expect(notice.value).toEqual({ text: 'A換好了', undo: true })
})

test('another window acting before the trashing starts does not take its undo away', async () => {
  tab.value = 'small'
  toggle(7)
  const tossed = toss()
  outdated()
  await tossed
  expect(notice.value).toEqual({ text: '1 張移到垃圾桶了', undo: true })
})
