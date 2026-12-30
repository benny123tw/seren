import { beforeEach, expect, test, vi } from 'vitest'
import type { Pile, Tidy } from './api'

const back = vi.hoisted(() => ({
  calls: [] as unknown[],
  fail: false,
  twins: [] as number[][],
  tidy: null as unknown as { value: Tidy },
}))
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: async () => '/new/a.jpg' }))
vi.mock('./api', () => ({
  mac: true,
  api: {
    keepBoth: async (ids: number[]) => {
      if (back.fail) throw { code: 'db', message: 'cannot write' }
      back.calls.push(['both', ids])
      back.twins = back.twins.filter((g) => String(g) !== String(ids))
      return true
    },
    toss: async (piles: Pile[]) => {
      back.calls.push(['toss', piles])
      const out = piles.flatMap((p) => p.out)
      back.twins = back.twins.map((g) => g.filter((id) => !out.includes(id))).filter((g) => g.length > 1)
      return { done: out.length, failed: 0, why: null }
    },
    undo: async () => (back.calls.push(['undo']), true),
  },
}))
vi.mock('./shelf', async () => {
  const { shallowRef } = await import('vue')
  const tidy = shallowRef<Tidy>({ twins: [], small: [], frame: null, lost: [], about: {} })
  back.tidy = tidy
  const load = async () => void (tidy.value = { ...tidy.value, twins: back.twins })
  return {
    tidy,
    load,
    refresh: load,
    notice: shallowRef(null),
    screens: shallowRef([]),
    say: vi.fn<() => void>(),
    sorry: vi.fn<() => void>(),
    others: () => 0,
  }
})

const { nextTick } = await import('vue')
const {
  back: undo,
  begin,
  decide,
  duel,
  duels,
  forgetTrail,
  out,
  pick,
  piles,
  rival,
  tab,
  toggle,
  toss,
  visit,
} = await import('./tidy')

beforeEach(async () => {
  back.calls = []
  back.twins = [
    [1, 2],
    [3, 4, 5],
    [6, 7],
  ]
  back.tidy.value = { twins: [], small: [], frame: null, lost: [], about: {} }
  await nextTick()
  back.tidy.value = {
    twins: back.twins,
    small: [8, 9].map((id) => ({ id, scale: 2 })),
    frame: '1',
    lost: [],
    about: {},
  }
  await nextTick()
  tab.value = 'twins'
  forgetTrail()
})

test('three versions are compared two at a time, and the kept one goes on', () => {
  const d = begin([3, 4, 5])
  expect(rival(d)).toBe(4)
  const second = decide(d, 'right')
  expect([second.keep, second.out, rival(second)]).toEqual([[4], [3], 5])
  expect(decide(second, 'left')).toMatchObject({ keep: [4], out: [3, 5] })
  const both = decide(d, 'both')
  expect(decide(both, 'right')).toMatchObject({ keep: [5, 4], out: [3] })
  expect(rival(decide(both, 'left'))).toBeUndefined()
})

test('deciding a group moves on to the next, and files only move on confirm', async () => {
  await pick('left')
  expect(duel.value?.ids).toEqual([3, 4, 5])
  await pick('both')
  await pick('right')
  expect([duel.value?.ids, out.value]).toEqual([
    [6, 7],
    [2, 3],
  ])
  expect(back.calls).toEqual([])
  await toss()
  expect(back.calls).toEqual([
    [
      'toss',
      [
        { keep: [1], out: [2] },
        { keep: [5, 4], out: [3] },
      ],
    ],
  ])
  expect(out.value).toEqual([])
})

test('keeping both is remembered at once, without the last step', async () => {
  await pick('both')
  expect(back.calls).toEqual([['both', [1, 2]]])
  expect(duels.value.map((d) => d.ids)).toEqual([
    [3, 4, 5],
    [6, 7],
  ])
})

test('quick repeated presses each count for the next group', async () => {
  await Promise.all([pick('both'), pick('left'), pick('left')])
  expect(back.calls).toEqual([['both', [1, 2]]])
  expect([duel.value?.ids, out.value]).toEqual([
    [6, 7],
    [4, 5],
  ])
  await undo()
  expect(back.calls).toHaveLength(1)
  await undo()
  await undo()
  expect(back.calls).toEqual([['both', [1, 2]], ['undo']])
})

test('a failed save returns to the same group', async () => {
  back.fail = true
  await pick('both')
  back.fail = false
  expect([duel.value?.ids, duels.value.length]).toEqual([[1, 2], 3])
})

test('undo goes back one step at a time and reaches the backend last', async () => {
  await pick('left')
  await pick('both')
  await pick('left')
  expect(out.value).toEqual([2, 5])
  await undo()
  expect([out.value, duel.value?.keep]).toEqual([[2], [3, 4]])
  await undo()
  await undo()
  expect([out.value, duel.value?.ids]).toEqual([[], [1, 2]])
  expect(back.calls).toEqual([])
  await undo()
  expect(back.calls).toEqual([['undo']])
})

test('undo after moving to the trash undoes that move', async () => {
  await pick('left')
  await toss()
  await pick('left')
  await undo()
  await undo()
  expect(back.calls.map((c) => (c as string[])[0])).toEqual(['toss', 'undo'])
})

test('a decided group can be reopened', async () => {
  await pick('left')
  visit(duels.value[0])
  expect([duel.value?.ids, out.value]).toEqual([[1, 2], []])
  await pick('right')
  expect(out.value).toEqual([1])
})

test('small pictures count one by one, and missing ones do not count', async () => {
  await pick('left')
  tab.value = 'small'
  toggle(8)
  toggle(9)
  expect(piles.value).toEqual([{ keep: [], out: [8, 9] }])
  back.tidy.value = { ...back.tidy.value, small: [{ id: 9, scale: 2 }] }
  await nextTick()
  expect(out.value).toEqual([9])
  toggle(9)
  expect(piles.value).toEqual([])
  tab.value = 'twins'
  expect(out.value).toEqual([2])
})
