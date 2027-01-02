import { beforeEach, expect, test, vi } from 'vitest'
import type { Update } from './api'

const back = vi.hoisted(() => ({
  hear: (() => {}) as (e: { payload: unknown }) => void,
  look: () => Promise.resolve<unknown>(null),
  listens: 0,
}))
vi.mock('@tauri-apps/api/event', () => ({
  listen: async (_: string, on: (e: { payload: unknown }) => void) => void (back.listens++, (back.hear = on)),
}))
vi.mock('./api', () => ({
  api: { updateLook: () => back.look(), updateCheck: 'check', updateInstall: 'install' },
}))
const { line, more, offer, stand, update, watch } = await import('./update')

const now = new Date(2027, 0, 2, 14, 30).getTime()
const at = (day: number, h: number, m: number) => new Date(2027, 0, day, h, m).getTime()
const calm: Update = { version: '0.1.1', found: null, checked: null, step: 'rest', trouble: null, stuck: null }
const fresh: Update = { ...calm, found: '0.1.2', checked: now }
const trouble = { code: 'offline', message: '連不上 GitHub，等一下再試' }

beforeEach(() => (update.value = null))

test('says when it last looked', () => {
  expect(stand(calm, now)).toBe('還沒檢查過有沒有新版')
  expect(stand({ ...calm, checked: at(2, 9, 5) }, now)).toBe('已經是最新版，今天 09:05 檢查過')
  expect(stand({ ...calm, checked: at(1, 23, 59) }, now)).toBe('已經是最新版，昨天 23:59 檢查過')
  expect(stand({ ...calm, checked: new Date(2026, 11, 30).getTime() }, now)).toBe('已經是最新版，12 月 30 日 檢查過')
})

test('a new version can be installed once, and only where it can be replaced', () => {
  expect(offer(fresh)).toEqual({ name: '更新並重新打開', go: 'install', off: false })
  expect(offer({ ...fresh, step: { getting: 43 } }).off).toBe(true)
  expect(offer({ ...fresh, stuck: 'outside' }).off).toBe(true)
  expect(stand({ ...fresh, stuck: 'outside' }, now)).toBe('有新版 0.1.2。先把 Seren 搬進「應用程式」資料夾，才能更新')
  expect(stand({ ...fresh, step: { getting: 43 } }, now)).toBe('正在下載 0.1.2，43%')
  expect(offer(null).off).toBe(true)
})

test('a copy that macOS made cannot be replaced, so it points to the download', () => {
  const copy: Update = { ...fresh, stuck: 'copy' }
  expect([more(fresh), more(copy), more({ ...fresh, stuck: 'outside' })]).toEqual([
    '看看改了什麼',
    '到 GitHub 下載',
    null,
  ])
  expect([more(null), more(calm), more({ ...fresh, trouble }), more({ ...fresh, step: 'installing' })]).toEqual([
    null,
    null,
    null,
    null,
  ])
  expect(stand(copy, now)).toBe('有新版 0.1.2。macOS 用唯讀的複本打開 Seren，要自己裝')
  expect(offer(copy).off).toBe(true)
})

test('trying again repeats what failed', () => {
  expect(offer({ ...calm, trouble })).toMatchObject({ name: '再試一次', go: 'check' })
  expect(offer({ ...fresh, trouble })).toMatchObject({ name: '再試一次', go: 'install' })
  expect(stand({ ...fresh, trouble }, now)).toBe(trouble.message)
})

test('the popover stays quiet until there is something to install', () => {
  expect([line(null), line(calm), line({ ...calm, trouble }), line({ ...fresh, stuck: 'outside' })]).toEqual([
    null,
    null,
    null,
    null,
  ])
  expect(line(fresh)).toBe('更新到 0.1.2 並重新打開')
  expect(line({ ...fresh, trouble })).toBe('沒有更新成功，再試一次')
  expect(line({ ...fresh, step: 'installing' })).toBe('正在安裝，馬上重新打開')
})

test('an older answer does not replace newer news', async () => {
  let answer: (u: unknown) => void = () => {}
  back.look = () => new Promise((r) => (answer = r))
  const done = watch()
  await vi.waitFor(() => expect(back.listens).toBe(1))
  await Promise.resolve()
  back.hear({ payload: fresh })
  answer(calm)
  await done
  expect(update.value).toEqual(fresh)
  back.look = async () => calm
  await watch()
  expect(update.value).toEqual(calm)
  expect(back.listens).toBe(1)
})
