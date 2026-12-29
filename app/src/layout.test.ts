import { expect, test } from 'vitest'
import { tint } from './color'
import { hit, layout, rowAt, vertical } from './layout'

let seed = 7
const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647
const many = Array.from({ length: 1204 }, () => [1.6, 1.778, 2.389, 0.625, 1.5][Math.floor(rnd() * 5)])
const opts = { width: 1296, target: 142, top: 60, bottom: 146 }

test('每一列都填滿寬度，不重疊，也不超過高度', () => {
  const l = layout(many, opts)
  expect(l.rows[0].y).toBe(60)
  l.rows.forEach((r, n) => {
    expect(r.h).toBeLessThanOrEqual(142)
    const [x, , w] = l.pos[r.b]
    if (n < l.rows.length - 1) {
      expect(x + w).toBeCloseTo(1296, 6)
      expect(l.rows[n + 1].y).toBeCloseTo(r.y + r.h + 3, 6)
      expect(l.rows[n + 1].a).toBe(r.b + 1)
    }
    for (let k = r.a; k < r.b; k++) expect(l.pos[k][0] + l.pos[k][2] + 3).toBeCloseTo(l.pos[k + 1][0], 6)
  })
  const last = l.rows.at(-1)!
  expect(last.b).toBe(many.length - 1)
  expect(l.height).toBeCloseTo(last.y + last.h + 146, 6)
})

test('倒過來排時，加新的圖不會動到已經排好的列', () => {
  const flip = { ...opts, flip: true }
  const a = layout(many.slice(0, 600), flip)
  const b = layout(many.slice(0, 640), flip)
  const down = b.height - a.height
  expect(down).toBeGreaterThan(0)
  // 除了還沒排滿的那一列，其他的只是一起往下移
  for (let k = 0; k < a.rows[0].a; k++) {
    expect(b.pos[k][0]).toBe(a.pos[k][0])
    expect(b.pos[k][1]).toBeCloseTo(a.pos[k][1] + down, 6)
    expect(b.pos[k].slice(2)).toEqual(a.pos[k].slice(2))
  }
  expect(b.pos[639][1]).toBe(60) // 最新的在最上面
  for (let n = 1; n < b.rows.length; n++) expect(b.rows[n].y).toBeGreaterThan(b.rows[n - 1].y)
})

test('點得到每一張，點在縫裡和外面就沒有', () => {
  for (const flip of [false, true]) {
    const l = layout(many, { ...opts, flip })
    l.pos.forEach(([x, y, w, h], k) => expect(hit(l, x + w / 2, y + h / 2)).toBe(k))
    const [x, y, w, h] = l.pos[l.rows[3].a]
    expect(hit(l, x + w + 1, y + h / 2)).toBe(-1)
    expect(hit(l, x + 5, y + h + 1)).toBe(-1)
    expect(hit(l, 5, 10)).toBe(-1)
    expect(hit(l, 5, l.height - 5)).toBe(-1)
  }
  expect(hit(layout([], opts), 5, 80)).toBe(-1)
})

test('上下移動會到隔壁列最接近的那張，到頭就停', () => {
  const l = layout(many, opts)
  const from = l.rows[4].a + 1
  const to = vertical(l, from, 1)
  expect(rowAt(l.rows, l.pos[to][1])).toBe(5)
  expect(Math.abs(l.pos[to][0] - l.pos[from][0])).toBeLessThan(300)
  expect(vertical(l, 0, -1)).toBe(0)
  expect(vertical(l, many.length - 1, 1)).toBe(many.length - 1)
})

test('不管桌布什麼顏色，字和底色都看得清楚', () => {
  const lum = (s: string) => {
    const [r, g, b] = s.match(/[\d.]+/g)!.slice(0, 3).map((v) => {
      const c = +v / 255
      return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4
    })
    return 0.2126 * r + 0.7152 * g + 0.0722 * b
  }
  const ratio = (a: string, b: string) => {
    const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p)
    return (x + 0.05) / (y + 0.05)
  }
  for (let deg = 0; deg < 360; deg += 15) {
    for (const C of [0, 0.05, 0.3]) {
      const h = (deg * Math.PI) / 180
      for (const dark of [false, true]) {
        const t = tint([{ color: { l: 0.5, a: C * Math.cos(h), b: C * Math.sin(h) }, share: 1 }], dark)
        expect(ratio(t['--ink'], t['--bg'])).toBeGreaterThan(7)
        expect(ratio(t['--ink2'], t['--bg'])).toBeGreaterThan(4.5)
        expect(ratio(t['--ai'], t['--acc'])).toBeGreaterThan(4.5)
      }
    }
  }
})
