import { expect, test } from 'vitest'
import { crop, drag, piece, position, slice } from './crop'

const mid = { x: 0.5, y: 0.5 }

test('a wide picture on a portrait display loses only its sides, and a focus point near the edge stays inside', () => {
  expect(crop(2, 1, mid)).toEqual({ x: 0.25, y: 0, w: 0.5, h: 1 })
  expect(crop(2, 1, { x: 0.1, y: 0.9 })).toEqual({ x: 0, y: 0, w: 0.5, h: 1 })
  expect(crop(1, 2, { x: 0.5, y: 0.9 })).toEqual({ x: 0, y: 0.5, w: 1, h: 0.5 })
  expect(crop(1.6, 1.6, { x: 0, y: 0 })).toEqual({ x: 0, y: 0, w: 1, h: 1 })
})

test('the position of the small picture matches the frame on the large one', () => {
  expect(position(2, 1, mid)).toBe('50% 50%')
  expect(position(2, 1, { x: 0, y: 0.5 })).toBe('0% 50%')
  expect(position(2, 1, { x: 0.375, y: 0.5 })).toBe('25% 50%')
})

test('the crop follows the drag and stays put where there is nothing to crop', () => {
  const at = drag(2, 1, { x: 0.5, y: 0.2 }, 0.1, 0.7)
  expect(at.y).toBe(0.2)
  expect(crop(2, 1, at).x).toBeCloseTo(0.1)
  expect(drag(2, 1, mid, 9, 0).x).toBeCloseTo(0.75)
  expect(drag(2, 1, mid, -9, 0).x).toBeCloseTo(0.25)
})

test('when spanning, each display gets its part by physical size and gap', () => {
  const all = [
    { x: 0, y: 50, w: 200, h: 100 },
    { x: 220, y: 0, w: 180, h: 200 },
  ]
  const [a, b] = all.map((one) => piece(2, all, one, mid))
  expect(a).toEqual({ x: 0, y: 0.25, w: 0.5, h: 0.5 })
  expect([b.x, b.y, b.w, b.h].map((v) => +v.toFixed(4))).toEqual([0.55, 0, 0.45, 1])
  expect(piece(1, all, all[1], { x: 0.5, y: 0 }).h).toBeCloseTo(0.5)
  expect(slice(a)).toEqual({ backgroundSize: '200% 200%', backgroundPosition: '0% 50%' })
})
