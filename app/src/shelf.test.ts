import { beforeEach, expect, test, vi } from 'vitest'
import type { Scan, Screen, Summary } from './api'

const back = vi.hoisted(() => {
  vi.stubGlobal('window', { addEventListener() {}, setTimeout: () => 0 })
  vi.stubGlobal('localStorage', { getItem: () => null, setItem() {} })
  return {
    heard: {} as Record<string, (e: { payload: unknown }) => unknown>,
    open: async (): Promise<unknown> => ({ tiles: [], folders: [] }),
    screens: async (): Promise<unknown> => [],
  }
})
vi.mock('@tauri-apps/plugin-dialog', () => ({}))
vi.mock('@tauri-apps/api/event', () => ({
  listen: async (name: string, f: (e: { payload: unknown }) => unknown) => (back.heard[name] = f),
}))
vi.mock('./api', () => ({
  mac: true,
  api: {
    open: () => back.open(),
    screens: () => back.screens(),
    find: async () => ({ all: [], hit: null }),
    albums: async () => [],
    tidy: async () => ({ twins: [], small: [], frame: null, lost: [], about: {} }),
  },
}))

const { lookAround, notice, report, scan, screens, start } = await import('./shelf')

const nothing: Summary = {
  added: 0,
  updated: 0,
  moved: 0,
  narrow: 0,
  failed: 0,
  in_cloud: 0,
  missing: 0,
  offline: [],
  unreadable: [],
  stopped: false,
}
const settled = () => new Promise((r) => setTimeout(r))

beforeEach(() => {
  back.open = async () => ({ tiles: [], folders: [] })
  back.screens = async () => []
  notice.value = null
})

test('a folder that adds nothing never claims its pictures are in the library', () => {
  report({ ...nothing, narrow: 3 })
  expect(notice.value?.text).toBe('這次沒有加入新的圖')
  // Pictures skipped by an earlier scan are not counted at all
  report(nothing)
  expect(notice.value?.text).toBe('這次沒有加入新的圖')
})

test('an older reply about the displays does not replace a newer one', async () => {
  const replies: ((now: Partial<Screen>[]) => void)[] = []
  back.screens = () => new Promise((r) => replies.push(r))
  const looks = [lookAround(), lookAround(), lookAround()]
  replies[0]([{ id: 'first' }])
  await looks[0]
  expect(screens.value[0].id).toBe('first')
  replies[2]([{ id: 'third' }])
  await looks[2]
  replies[1]([{ id: 'second' }])
  await looks[1]
  expect(screens.value[0].id).toBe('third')
})

test('reading ends on screen even when the library cannot be loaded afterwards', async () => {
  await start()
  const told: Scan = { asked: true, found: 9, done: 4, fresh: [], end: null, filled: null }
  back.heard.scan({ payload: told })
  await settled()
  expect(scan.value).toEqual({ asked: true, found: 9, done: 4 })
  back.open = async () => {
    throw { code: 'db', message: 'cannot read the library' }
  }
  back.heard.scan({ payload: { ...told, done: 9, end: { done: nothing } } })
  await settled()
  expect(scan.value).toBeNull()
  expect(notice.value?.text).toBe('cannot read the library')
})
