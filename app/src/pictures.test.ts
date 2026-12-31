import { beforeEach, expect, test, vi } from 'vitest'
import type { Pile } from './api'

const back = vi.hoisted(() => {
  vi.stubGlobal('window', { addEventListener() {}, setTimeout: () => 0 })
  vi.stubGlobal('localStorage', { getItem: () => null, setItem() {} })
  return { ids: [7, 8, 9], out: [] as number[], failed: 0, copied: [] as number[], refuse: false }
})
vi.mock('@tauri-apps/plugin-dialog', () => ({}))
vi.mock('@tauri-apps/api/event', () => ({}))
vi.mock('./api', () => ({
  mac: true,
  api: {
    open: async () => ({ tiles: back.ids.map((id) => ({ id })), folders: [] }),
    find: async () => ({ all: back.ids, hit: null }),
    screens: async () => [],
    albums: async () => [],
    tidy: async () => ({ twins: [], small: [], frame: null, lost: [], about: {} }),
    fits: async () => [],
    toss: async (piles: Pile[]) => {
      const out = piles.flatMap((p) => p.out)
      if (back.failed) return { done: 0, failed: out.length, why: { message: 'the drive is gone' } }
      back.out.push(...out)
      back.ids = back.ids.filter((id) => !out.includes(id))
      return { done: out.length, failed: 0, why: null }
    },
    copy: async (id: number) => {
      if (back.refuse) throw { code: 'clipboard', message: 'the clipboard is busy' }
      back.copied.push(id)
    },
  },
}))

const { copy, trash } = await import('./pictures')
const { big, choose, chosen, go, load, notice, say } = await import('./shelf')

beforeEach(async () => {
  Object.assign(back, { ids: [7, 8, 9], out: [], failed: 0, copied: [], refuse: false })
  await load()
  go('library')
  notice.value = null
})

test('trashes everything chosen and offers undo', async () => {
  choose([7, 9])
  await trash()
  expect(back.out).toEqual([7, 9])
  expect(chosen.value).toEqual([])
  expect(notice.value).toEqual({ text: '2 張移到垃圾桶了', undo: true })
})

test('pressing twice does not trash the same picture twice', async () => {
  choose([8])
  await Promise.all([trash(), trash()])
  expect(back.out).toEqual([8])
  expect(notice.value?.undo).toBe(true)
})

test('in the big picture view the next picture takes its place, then the one before', async () => {
  choose([8])
  big.value = true
  await trash()
  expect([chosen.value, big.value]).toEqual([[9], true])
  await trash()
  expect([chosen.value, big.value]).toEqual([[7], true])
  await trash()
  expect([chosen.value, big.value]).toEqual([[], false])
})

test('a picture opened from the desktop page closes when trashed', async () => {
  go('desk')
  choose([8])
  big.value = true
  await trash()
  expect([chosen.value, big.value]).toEqual([[], false])
})

test('when nothing could be trashed, the same pictures stay chosen', async () => {
  back.failed = 1
  choose([8])
  big.value = true
  await trash()
  expect([chosen.value, big.value]).toEqual([[8], true])
  expect(notice.value).toEqual({ text: '1 張沒辦法丟，the drive is gone', undo: false })
})

test('with nothing chosen it says so, but leaves an undo on offer', async () => {
  await trash()
  expect(notice.value?.text).toBe('先選一張圖')
  say('done', true)
  await trash()
  expect(notice.value).toEqual({ text: 'done', undo: true })
})

test('copying says whether it worked', async () => {
  choose([8])
  await copy()
  expect([back.copied, notice.value?.text]).toEqual([[8], '圖片拷貝好了'])
  back.refuse = true
  await copy()
  expect(notice.value?.text).toBe('the clipboard is busy')
})
