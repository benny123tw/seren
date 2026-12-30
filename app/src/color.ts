import { ref, watchEffect } from 'vue'
import type { Swatch } from './api'

const byte = (v: number) => {
  const c = v <= 0.0031308 ? v * 12.92 : 1.055 * Math.max(v, 0) ** (1 / 2.4) - 0.055
  return Math.round(Math.min(1, Math.max(0, c)) * 255)
}

export type Rgb = [number, number, number]
export function lch(L: number, C: number, h: number): Rgb {
  const a = C * Math.cos(h)
  const b = C * Math.sin(h)
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3
  return [
    byte(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
    byte(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
    byte(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s),
  ]
}
export const css = (c: Rgb, alpha = 1) => `rgba(${c.join(',')},${alpha})`

const WEIGHT = [1, 0.72, 0.42, 0.28, 0.2]

export function tint(palette: Swatch[], dark: boolean): Record<string, string> {
  const best = palette
    .map(({ color: { a, b } }, k) => ({
      C: Math.hypot(a, b),
      h: Math.atan2(b, a),
      w: Math.hypot(a, b) * (WEIGHT[k] ?? 0),
    }))
    .reduce((x, y) => (y.w > x.w ? y : x), { C: 0, h: 0, w: 0 })
  const c = Math.min(1, best.C / 0.1)
  const at = (L: number, C: number, more = 0) => lch(L, C * c + more, best.h)
  const v = dark
    ? {
        bg: at(0.232, 0.03),
        bg2: at(0.285, 0.034),
        bg3: at(0.335, 0.038),
        line: at(0.4, 0.036),
        ink: at(0.955, 0.012),
        ink2: at(0.785, 0.028),
        acc: at(0.84, 0.105, 0.01),
        ai: at(0.21, 0.04),
      }
    : {
        bg: at(0.918, 0.03),
        bg2: at(0.966, 0.015),
        bg3: at(0.868, 0.038),
        line: at(0.8, 0.038),
        ink: at(0.235, 0.042),
        ink2: at(0.435, 0.05),
        acc: at(0.445, 0.115, 0.005),
        ai: [255, 255, 255] as Rgb,
      }
  return {
    '--bg': css(v.bg),
    '--bg2': css(v.bg2),
    '--bg3': css(v.bg3),
    '--line': css(v.line),
    '--ink': css(v.ink),
    '--ink2': css(v.ink2),
    '--acc': css(v.acc),
    '--ai': css(v.ai),
    '--glass': css(v.bg2, dark ? 0.74 : 0.8),
    '--soft': css(v.ink, dark ? 0.12 : 0.085),
    '--soft2': css(v.ink, dark ? 0.2 : 0.15),
    '--veil': css(v.bg, 0.86),
    '--scrim': css(v.bg, 0.62),
    '--veil0': css(v.bg, 0),
  }
}

export function dress(palette: Swatch[], dark: boolean) {
  const root = document.documentElement
  root.classList.toggle('dark', dark)
  root.style.colorScheme = dark ? 'dark' : 'light'
  for (const [k, v] of Object.entries(tint(palette, dark))) root.style.setProperty(k, v)
}

export function follow(palette: () => Swatch[]) {
  const night = matchMedia('(prefers-color-scheme: dark)')
  const dark = ref(night.matches)
  night.addEventListener('change', (e) => (dark.value = e.matches))
  watchEffect(() => dress(palette(), dark.value))
}

export const HUES = ['粉紅', '紅', '橘', '黃', '黃綠', '綠', '青綠', '青', '藍', '靛', '紫', '紫紅', '灰階']
export const hueColor = (h: number) =>
  h === 12 ? '#8a8a8a' : css(lch(0.68, 0.135, ((h + 0.5) / 12 - 0.02) * Math.PI * 2))
