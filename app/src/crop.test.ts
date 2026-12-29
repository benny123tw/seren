import { expect, test } from 'vitest'
import { crop, drag, piece, position, slice } from './crop'

const mid = { x: 0.5, y: 0.5 }

test('寬的圖掛在直的螢幕上只裁左右，焦點靠邊時不會超出去', () => {
  expect(crop(2, 1, mid)).toEqual({ x: 0.25, y: 0, w: 0.5, h: 1 })
  expect(crop(2, 1, { x: 0.1, y: 0.9 })).toEqual({ x: 0, y: 0, w: 0.5, h: 1 })
  expect(crop(1, 2, { x: 0.5, y: 0.9 })).toEqual({ x: 0, y: 0.5, w: 1, h: 0.5 })
  expect(crop(1.6, 1.6, { x: 0, y: 0 })).toEqual({ x: 0, y: 0, w: 1, h: 1 })
})

test('小圖的位置和大圖的框對得上', () => {
  expect(position(2, 1, mid)).toBe('50% 50%')
  expect(position(2, 1, { x: 0, y: 0.5 })).toBe('0% 50%')
  expect(position(2, 1, { x: 0.375, y: 0.5 })).toBe('25% 50%')
})

test('拖到哪就裁到哪，裁不到的方向不動', () => {
  const at = drag(2, 1, { x: 0.5, y: 0.2 }, 0.1, 0.7)
  expect(at.y).toBe(0.2)
  expect(crop(2, 1, at).x).toBeCloseTo(0.1)
  expect(drag(2, 1, mid, 9, 0).x).toBeCloseTo(0.75)
  expect(drag(2, 1, mid, -9, 0).x).toBeCloseTo(0.25)
})

test('橫跨時每個螢幕分到的那塊，照實際大小和間隔', () => {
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
