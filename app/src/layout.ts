export type Box = [number, number, number, number]
export type Row = { y: number; h: number; a: number; b: number }
export type Layout = { rows: Row[]; pos: Box[]; height: number }

export type Options = {
  width: number
  target: number
  top: number
  bottom: number
  flip?: boolean
}

export const gapFor = (target: number) => (target <= 50 ? 2 : 3)

export function layout(ratios: ArrayLike<number>, { width, target, top, bottom, flip }: Options): Layout {
  const gap = gapFor(target)
  const rows: Row[] = []
  const pos = new Array<Box>(ratios.length)
  let first = 0
  let sum = 0
  let y = 0
  const put = (end: number, h: number, full: boolean) => {
    let x = 0
    for (let k = first; k <= end; k++) {
      const w = k === end && full ? width - x : ratios[k] * h
      pos[k] = [x, y, w, h]
      x += w + gap
    }
    rows.push({ y, h, a: first, b: end })
    y += h + gap
    first = end + 1
    sum = 0
  }
  for (let k = 0; k < ratios.length; k++) {
    sum += ratios[k]
    const h = (width - gap * (k - first)) / sum
    if (h <= target) put(k, h, true)
  }
  if (first < ratios.length) {
    const end = ratios.length - 1
    put(end, Math.min(target, (width - gap * (end - first)) / sum), false)
  }
  const all = Math.max(0, y - gap)
  const at = flip ? (y0: number, h: number) => top + all - y0 - h : (y0: number) => top + y0
  for (const r of rows) r.y = at(r.y, r.h)
  for (const p of pos) p[1] = at(p[1], p[3])
  if (flip) rows.reverse()
  return { rows, pos, height: top + all + bottom }
}

export function rowAt(rows: Row[], y: number): number {
  let a = 0
  let b = rows.length - 1
  while (a < b) {
    const m = (a + b + 1) >> 1
    if (rows[m].y <= y) a = m
    else b = m - 1
  }
  return a
}

export function hit(l: Layout, x: number, y: number): number {
  const r = l.rows[rowAt(l.rows, y)]
  if (!r || y < r.y || y >= r.y + r.h) return -1
  for (let k = r.a; k <= r.b; k++) if (x >= l.pos[k][0] && x < l.pos[k][0] + l.pos[k][2]) return k
  return -1
}

export function vertical(l: Layout, k: number, step: 1 | -1): number {
  const [x, y, w] = l.pos[k]
  const r = l.rows[rowAt(l.rows, y) + step]
  if (!r) return k
  const mid = x + w / 2
  let best = r.a
  const far = (i: number) => Math.abs(l.pos[i][0] + l.pos[i][2] / 2 - mid)
  for (let i = r.a; i <= r.b; i++) if (far(i) < far(best)) best = i
  return best
}
