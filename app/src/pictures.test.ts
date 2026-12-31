import { beforeEach, expect, test, vi } from 'vitest'
import { nextTick } from 'vue'
import type { Pile } from './api'

const back = vi.hoisted(() => {
  vi.stubGlobal('window', { addEventListener() {}, setTimeout: () => 0 })
  vi.stubGlobal('localStorage', { getItem: () => null, setItem() {} })
  const fresh = () => ({
    ids: [7, 8, 9],
    hit: null as number[] | null,
    screens: [] as { id: string; name: string }[],
    out: [] as number[],
    failed: 0,
    copied: [] as number[],
    refuse: false,
    slow: 0,
  })
  return { ...fresh(), fresh }
})
vi.mock('@tauri-apps/plugin-dialog', () => ({}))
vi.mock('@tauri-apps/api/event', () => ({}))
vi.mock('./api', () => ({
  mac: true,
  api: {
    open: async () => ({ tiles: back.ids.map((id) => ({ id })), folders: [] }),
    find: async () => ({ all: back.ids, hit: back.hit }),
    screens: async () => back.screens,
    hang: async () => true,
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
      if (id === back.slow) await new Promise((r) => setTimeout(r, 20))
      back.copied.push(id)
    },
  },
}))

const { filing } = await import('./albums')
const { copy, each, trash } = await import('./pictures')
const { big, choose, chosen, clearFilter, filter, go, load, notice, outdated, say, search, seeking } =
  await import('./shelf')

beforeEach(async () => {
  Object.assign(back, back.fresh())
  clearFilter()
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

test('pressing faster than it trashes still leaves the pictures that are left', async () => {
  choose([8])
  big.value = true
  await Promise.all([trash(), trash()])
  expect([back.out, chosen.value, big.value]).toEqual([[8, 9], [7], true])
})

test('trashing closes the album list, which would be about the next picture', async () => {
  choose([8])
  big.value = true
  filing.value = true
  await trash()
  expect([chosen.value, filing.value]).toEqual([[9], false])
})

test('pressing faster than it trashes sends every picture once', async () => {
  choose([9])
  big.value = true
  await Promise.all([trash(), trash(), trash()])
  expect([back.out, chosen.value, big.value]).toEqual([[9, 8, 7], [], false])
  expect(notice.value).toEqual({ text: '1 張移到垃圾桶了', undo: true })
})

test('choosing a picture that is on its way to the trash does not send it again', async () => {
  choose([8])
  const first = trash()
  choose([8])
  big.value = true
  await Promise.all([first, trash()])
  expect(back.out).toEqual([8])
  expect([chosen.value, big.value]).toEqual([[], false])
  expect(notice.value).toEqual({ text: '1 張移到垃圾桶了', undo: true })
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

test.each([
  ['library', false],
  ['desk', true],
] as const)('a failure does not choose the picture again on another page, coming from %s', async (from, open) => {
  back.failed = 1
  go(from)
  choose([8])
  big.value = open
  const trashed = trash()
  go('albums')
  await trashed
  expect([chosen.value, big.value]).toEqual([[], false])
})

test('another window acting before the trashing starts does not take its undo away', async () => {
  choose([8])
  const trashed = trash()
  outdated()
  await trashed
  expect(notice.value).toEqual({ text: '1 張移到垃圾桶了', undo: true })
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

test('the picture copied last is the one on the clipboard', async () => {
  back.slow = 8
  choose([8])
  const first = copy()
  choose([9])
  await Promise.all([first, copy()])
  expect(back.copied).toEqual([8, 9])
})

test('a search takes what it hides out of the selection, so it cannot be trashed', async () => {
  choose([7, 8, 9])
  back.hit = [8]
  await search()
  await nextTick()
  expect(chosen.value).toEqual([8])
  back.hit = []
  await search()
  await nextTick()
  expect(chosen.value).toEqual([])
})

test('the big picture view keeps its picture when a search hides it', async () => {
  choose([7])
  big.value = true
  back.hit = [8]
  await search()
  await nextTick()
  expect([chosen.value, big.value]).toEqual([[7], true])
  big.value = false
  await nextTick()
  expect(chosen.value).toEqual([])
})

test('with one display, hanging on every display names it', async () => {
  back.screens = [{ id: 'A', name: 'A' }]
  await load()
  choose([7])
  await each()
  expect(notice.value?.text).toBe('A換好了')
})

test('with several chosen, what takes one picture says so', () => {
  choose([7, 8])
  copy()
  expect(notice.value?.text).toBe('這個動作一次只能用在一張圖')
})

test('a failure does not choose what a search has hidden meanwhile', async () => {
  back.failed = 1
  choose([7, 8])
  const trashed = trash()
  back.hit = [8]
  await search()
  await trashed
  expect(chosen.value).toEqual([8])
})

test('a failure does not open the picture again after the user closed the big picture view', async () => {
  back.failed = 1
  choose([8])
  big.value = true
  const trashed = trash()
  big.value = false
  await trashed
  expect([chosen.value, big.value]).toEqual([[9], false])
})

test('a failure opens the picture again even if the wall no longer shows it', async () => {
  back.failed = 1
  choose([7])
  big.value = true
  back.hit = []
  await search()
  await trash()
  await nextTick()
  expect([chosen.value, big.value]).toEqual([[7], true])
})

test('a failure does not open the picture again over a new search', async () => {
  back.failed = 1
  back.hit = [7]
  await search()
  choose([7])
  big.value = true
  const trashed = trash()
  expect(big.value).toBe(false)
  filter.text = 'sea'
  back.hit = [8]
  await search()
  await trashed
  expect([chosen.value, big.value]).toEqual([[], false])
})

test('a failure does not open the picture again while someone is about to search', async () => {
  back.failed = 1
  back.hit = [7]
  await search()
  choose([7])
  big.value = true
  const trashed = trash()
  seeking.value = true
  await trashed
  seeking.value = false
  expect([chosen.value, big.value]).toEqual([[7], false])
})
