import type { Focus } from './api'

export function crop(img: number, box: number, at: Focus) {
  const w = Math.min(1, box / img)
  const h = Math.min(1, img / box)
  const from = (f: number, part: number) => Math.min(1 - part, Math.max(0, f - part / 2))
  return { x: from(at.x, w), y: from(at.y, h), w, h }
}

export function position(img: number, box: number, at: Focus) {
  const c = crop(img, box, at)
  const pc = (from: number, part: number) => (part > 0.9999 ? 50 : (from / (1 - part)) * 100)
  return `${pc(c.x, c.w)}% ${pc(c.y, c.h)}%`
}

export function drag(img: number, box: number, at: Focus, x: number, y: number): Focus {
  const { w, h } = crop(img, box, at)
  const to = (v: number, part: number) => Math.min(1 - part, Math.max(0, v)) + part / 2
  return { x: w < 0.9999 ? to(x, w) : at.x, y: h < 0.9999 ? to(y, h) : at.y }
}
