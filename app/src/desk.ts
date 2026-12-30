import { computed, shallowRef } from 'vue'
import { api, type Focus, type Settings } from './api'
import { load, notice, others, refresh, say, screen, screens, sorry } from './shelf'

let line: Promise<unknown> = Promise.resolve()
/** One action at a time: the next one has to see the displays and albums as the last one left them. */
export function act<T>(work: () => Promise<T>, done?: (r: T) => string, after = refresh) {
  const mine = line.then(() => run(work, done, after))
  line = mine.catch(() => {})
  return mine
}
async function run<T>(work: () => Promise<T>, done: ((r: T) => string) | undefined, after: () => Promise<void>) {
  const was = others()
  try {
    const r = await work()
    await after()
    if (done) say(done(r), was === others())
    return r
  } catch (e) {
    await after()
    sorry(e)
  }
}

export const every = (n = screens.value.length) => `${'零一兩三四五六七八九'[n] ?? n}個螢幕`
const nameOf = (display: string) => screens.value.find((s) => s.id === display)?.name ?? '桌布'

export const hang = (display: string, image: number) =>
  act(
    () => api.hang(display, image),
    () => `${nameOf(display)}換好了`,
  )
export const hangAll = (image: number) =>
  act(
    () => api.hangAll(image, null),
    () => `${every()}都換好了`,
  )
export const spread = (image: number, at: Focus) =>
  act(
    () => api.hangAll(image, at),
    () => `${every()}接成一張了`,
  )
export const next = (display: string) =>
  act(
    () => api.next(display),
    () => `${nameOf(display)}換了下一張`,
  )
export const undo = (after = load) =>
  act(async () => ((await api.undo()) ? (notice.value = null) : null), undefined, after)

export const settings = shallowRef<Settings | null>(null)
export const lookSettings = async () => (settings.value = await api.settings())
/** All rotation is paused. Switched from the menu bar icon and the More (更多) menu. */
export const halted = computed(() => !!settings.value?.paused)
export const configure = (change: Partial<Settings>) => act(() => api.configure(change).finally(lookSettings))
export const halt = (on: boolean) => act(() => api.halt(screen.value?.id ?? '', on).finally(lookSettings))
