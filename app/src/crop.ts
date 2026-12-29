// 裁切的算法，要和 core 的 `display::cover` 一致：填滿螢幕，多的裁掉，盡量把焦點留在中間。
import type { Focus } from './api'

/** 圖上看得到的範圍，0 到 1。`img` 和 `box` 是寬除以高。 */
export function crop(img: number, box: number, at: Focus) {
  const w = Math.min(1, box / img)
  const h = Math.min(1, img / box)
  const from = (f: number, part: number) => Math.min(1 - part, Math.max(0, f - part / 2))
  return { x: from(at.x, w), y: from(at.y, h), w, h }
}

/** 同一件事，寫成 `background-size: cover` 要的位置。 */
export function position(img: number, box: number, at: Focus) {
  const c = crop(img, box, at)
  const pc = (from: number, part: number) => (part > 0.9999 ? 50 : (from / (1 - part)) * 100)
  return `${pc(c.x, c.w)}% ${pc(c.y, c.h)}%`
}

/** 把看得到的範圍拖到這裡之後的焦點。裁不到的那個方向不動，那是給別的螢幕用的。 */
export function drag(img: number, box: number, at: Focus, x: number, y: number): Focus {
  const { w, h } = crop(img, box, at)
  const to = (v: number, part: number) => Math.min(1 - part, Math.max(0, v)) + part / 2
  return { x: w < 0.9999 ? to(x, w) : at.x, y: h < 0.9999 ? to(y, h) : at.y }
}
