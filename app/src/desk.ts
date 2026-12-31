import { computed, shallowRef } from 'vue'
import { api, mac, type Focus, type Pile, type Settings } from './api'
import { load, notice, others, refresh, say, screen, screens, sorry } from './shelf'

let line: Promise<unknown> = Promise.resolve()
/**
 * One action at a time: the next one has to see the displays and albums as the last one left them.
 * `done` says how it went, and `undoable` whether there is something to undo.
 */
export function act<T>(
  work: () => Promise<T>,
  done?: (r: T) => string,
  after = refresh,
  undoable: (r: T) => boolean = () => true,
) {
  const mine = line.then(() => run(work, done, after, undoable))
  line = mine.catch(() => {})
  return mine
}
async function run<T>(
  work: () => Promise<T>,
  done: ((r: T) => string) | undefined,
  after: () => Promise<void>,
  undoable: (r: T) => boolean,
) {
  const was = others()
  try {
    const r = await work()
    await after().catch(sorry)
    const text = done?.(r)
    if (text) say(text, undoable(r) && was === others())
    return r
  } catch (e) {
    await after().catch(sorry)
    sorry(e)
  }
}

export const every = (n = screens.value.length) => `${'零一兩三四五六七八九'[n] ?? n}個螢幕`
const nameOf = (display: string) => screens.value.find((s) => s.id === display)?.name ?? '桌布'

/** Putting up what is already there leaves nothing new to undo, so an undo still on offer stays. */
const put = (work: () => Promise<boolean>, done: () => string, already: () => string) =>
  act(
    work,
    (changed) => (changed ? done() : notice.value?.undo ? '' : already()),
    refresh,
    (changed) => changed,
  )
export const hang = (display: string, image: number) =>
  put(
    () => api.hang(display, image),
    () => `${nameOf(display)}換好了`,
    () => `${nameOf(display)}已經是這張了`,
  )
export const hangAll = (image: number) =>
  put(
    () => api.hangAll(image, null),
    () => `${every()}都換好了`,
    () => `${every()}都已經是這張了`,
  )
export const spread = (image: number, at: Focus) =>
  put(
    () => api.hangAll(image, at),
    () => `${every()}接成一張了`,
    () => `${every()}已經接成這張了`,
  )
export const next = (display: string) =>
  act(
    () => api.next(display),
    () => `${nameOf(display)}換了下一張`,
  )
export const undo = (after = load) =>
  act(async () => ((await api.undo()) ? (notice.value = null) : say('沒有可以復原的動作')), undefined, after)

export const BIN = mac ? '垃圾桶' : '資源回收筒'
/** Returns how many went. */
export async function toss(piles: Pile[]) {
  const n = (v: number) => v.toLocaleString()
  const r = await act(
    () => api.toss(piles),
    ({ done, failed, why }) => {
      const bad = failed ? `${n(failed)} 張沒辦法丟，${why?.message}` : ''
      return [done && `${n(done)} 張移到${BIN}了`, bad].filter(Boolean).join('；')
    },
    load,
    ({ done }) => done > 0,
  )
  return r?.done ?? 0
}

export const settings = shallowRef<Settings | null>(null)
export const lookSettings = async () => (settings.value = await api.settings())
/** All rotation is paused. Switched from the menu bar icon and the More (更多) menu. */
export const halted = computed(() => !!settings.value?.paused)
export const configure = (change: Partial<Settings>) => act(() => api.configure(change).finally(lookSettings))
export const halt = (on: boolean) => act(() => api.halt(screen.value?.id ?? '', on).finally(lookSettings))
