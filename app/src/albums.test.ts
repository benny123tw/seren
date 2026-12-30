import { expect, test, vi } from 'vitest'

const desk = vi.hoisted(() => ({ on: {} as Record<string, number | null>, fail: false }))
vi.mock('./api', () => ({
  api: {
    albumSpin: async (id: number, displays: string[]) => {
      await new Promise((r) => setTimeout(r, 5))
      if (desk.fail) throw { code: 'desktop', message: '系統不讓換' }
      for (const d in desk.on) if (desk.on[d] === id) desk.on[d] = null
      for (const d of displays) desk.on[d] = id
    },
  },
}))
vi.mock('./shelf', async () => {
  const { ref } = await import('vue')
  const screens = ref<object[]>([])
  const refresh = async () => (screens.value = Object.entries(desk.on).map(([id, album]) => ({ id, name: id, album })))
  await refresh()
  return {
    screens,
    refresh,
    albums: ref([{ id: 1, name: '夜裡', plan: { paused: false } }]),
    say: vi.fn<() => void>(),
    sorry: vi.fn<() => void>(),
    others: () => 0,
  }
})

const { spin } = await import('./albums')
const { refresh } = await import('./shelf')

test('很快地連點兩個螢幕，兩個都會輪播', async () => {
  desk.on = { A: null, B: null }
  await refresh()
  await Promise.all([spin(1, 'A'), spin(1, 'B')])
  expect(desk.on).toEqual({ A: 1, B: 1 })
  await Promise.all([spin(1, 'A'), spin(1, 'A')])
  expect(desk.on).toEqual({ A: 1, B: 1 })
})

test('一件失敗了，後面的照做', async () => {
  desk.on = { A: null, B: null }
  await refresh()
  desk.fail = true
  const first = spin(1, 'A').then(() => (desk.fail = false))
  await Promise.all([first, spin(1, 'B')])
  expect(desk.on).toEqual({ A: null, B: 1 })
})
