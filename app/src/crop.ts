import type { Box, Focus } from './api'

export function crop(img: number, box: number, at: Focus) {
  const w = Math.min(1, box / img)
  const h = Math.min(1, img / box)
  const from = (f: number, part: number) => Math.min(1 - part, Math.max(0, f - part / 2))
  return { x: from(at.x, w), y: from(at.y, h), w, h }
}

export function slice(c: Box) {
  const pc = (from: number, part: number) => (part > 0.9999 ? 50 : (from / (1 - part)) * 100)
  return { backgroundSize: `${100 / c.w}% ${100 / c.h}%`, backgroundPosition: `${pc(c.x, c.w)}% ${pc(c.y, c.h)}%` }
}
export const position = (img: number, box: number, at: Focus) => slice(crop(img, box, at)).backgroundPosition

export function around(all: Box[]): Box {
  const [x, y] = [Math.min(...all.map((b) => b.x)), Math.min(...all.map((b) => b.y))]
  return { x, y, w: Math.max(...all.map((b) => b.x + b.w)) - x, h: Math.max(...all.map((b) => b.y + b.h)) - y }
}
/** The part of the picture that `one` gets when it spans `all`. Must match `display::span` in core. */
export function piece(img: number, all: Box[], one: Box, at: Focus): Box {
  const b = around(all)
  const c = crop(img, b.w / b.h, at)
  return {
    x: c.x + ((one.x - b.x) / b.w) * c.w,
    y: c.y + ((one.y - b.y) / b.h) * c.h,
    w: (one.w / b.w) * c.w,
    h: (one.h / b.h) * c.h,
  }
}

export function drag(img: number, box: number, at: Focus, x: number, y: number): Focus {
  const { w, h } = crop(img, box, at)
  const to = (v: number, part: number) => Math.min(1 - part, Math.max(0, v)) + part / 2
  return { x: w < 0.9999 ? to(x, w) : at.x, y: h < 0.9999 ? to(y, h) : at.y }
}
