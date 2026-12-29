// 和後端說話的地方。型別要和 src-tauri/src/shelf.rs 對得上。
import { convertFileSrc, invoke } from '@tauri-apps/api/core'

export type Tile = { id: number; name: string; hash: string; w: number; h: number; color: string; hue: number | null }
export type Lab = { l: number; a: number; b: number }
export type Swatch = { color: Lab; share: number }
/** 裁切時留住的點，0 到 1。 */
export type Focus = { x: number; y: number }
export type Screen = {
  id: string
  name: string
  main: boolean
  px: [number, number]
  place: { x: number; y: number; w: number; h: number }
  image: number | null
  /** 正在輪播哪個合輯。 */
  album: number | null
  focus: Focus
  hash: string | null
  palette: Swatch[]
}
export type Plan = { every: 'morning' | 'hour' | 'wake'; shuffle: boolean; night_dark: boolean; paused: boolean }
export type Album = { id: number; name: string; plan: Plan; images: number[] }
/** 拖進來的檔案要放進哪個合輯。 */
export type Goal = 'new' | { old: number }
export type Folder = { id: number; path: string; min_width: number; online: boolean }
export type Sort = 'light' | 'hue' | 'added' | 'used'
export type Tone = 'dark' | 'mid' | 'light'
export type Filter = {
  hue: 'gray' | { step: number } | null
  tone: Tone | null
  suits: [number, number] | null
  unused: boolean
  fresh: boolean
  text: string
}
export type Fit = { display: string; cut: number; sides: boolean; scale: number; soft: boolean }
export type Detail = {
  folder: string
  kind: string
  bytes: number
  added: number
  used: number
  focus: Focus
  palette: { color: string; hue: number | null }[]
  near: number[]
}
export type Trial = { screen: string; main: boolean; tiles: Tile[]; image: number; palette: Swatch[] }
export type Tried = { image: number; kept: boolean; fail: Fail | null }
export type Fail = { code: string; message: string }
export type Summary = {
  added: number
  updated: number
  moved: number
  narrow: number
  failed: number
  in_cloud: number
  missing: number
  offline: string[]
  unreadable: string[]
  stopped: boolean
}
export type Scan = { asked: boolean; found: number; done: number; fresh: Tile[]; end: { done: Summary } | { failed: Fail } | null; filled: { album: number; count: number; new: boolean } | null }

export const api = {
  open: () => invoke<{ tiles: Tile[]; folders: Folder[] }>('open'),
  find: (filter: Filter, sort: Sort) => invoke<{ all: number[]; hit: number[] | null }>('find', { filter, sort }),
  screens: () => invoke<Screen[]>('screens'),
  fits: (image: number) => invoke<Fit[]>('fits', { image }),
  hang: (display: string, image: number) => invoke<void>('hang', { display, image }),
  undo: () => invoke<boolean>('undo'),
  albums: () => invoke<Album[]>('album_all'),
  albumNew: (images: number[], display: string | null) => invoke<number>('album_new', { images, display }),
  albumName: (album: number, name: string) => invoke<void>('album_name', { album, name }),
  albumPlan: (album: number, plan: Plan) => invoke<void>('album_plan', { album, plan }),
  albumAdd: (album: number, images: number[]) => invoke<number>('album_add', { album, images }),
  albumRemove: (album: number, images: number[]) => invoke<void>('album_remove', { album, images }),
  albumOrder: (album: number, order: number[]) => invoke<void>('album_order', { album, order }),
  albumDelete: (album: number) => invoke<void>('album_delete', { album }),
  albumSpin: (album: number, displays: string[]) => invoke<void>('album_spin', { album, displays }),
  detail: (image: number) => invoke<Detail>('detail', { image }),
  focus: (image: number, at: Focus) => invoke<void>('focus', { image, at }),
  reveal: (image: number) => invoke<void>('reveal', { image }),
  tryStart: (display: string, image: number, list: number[]) => invoke<void>('try_start', { display, image, list }),
  tryInfo: () => invoke<Trial | null>('try_info'),
  tryReady: () => invoke<void>('try_ready'),
  tryShow: (image: number) => invoke<Swatch[]>('try_show', { image }),
  tryEnd: (keep: boolean) => invoke<void>('try_end', { keep }),
  guess: () => invoke<{ path: string; count: number }[]>('guess'),
  add: (paths: string[], goal: Goal | null) => invoke<boolean>('add', { paths, goal }),
  pause: (on: boolean) => invoke<void>('pause', { on }),
}

const TIERS = [128, 320, 640] as const
/** 畫在 h 這麼高的地方時，該用哪一種縮圖。小一點點看不出來，所以放寬一成。 */
export const tierFor = (h: number) => TIERS.find((t) => t >= h * devicePixelRatio * 0.9) ?? 640
/** 比縮圖高的從原圖現做，要等一下。 */
const LARGE = [1080, 1600, 2400] as const
/** 縮圖夠清楚就回傳 null。 */
export const largeFor = (h: number) => (h * devicePixelRatio <= 640 * 1.1 ? null : (LARGE.find((t) => t >= h * devicePixelRatio * 0.9) ?? 2400))
const base = convertFileSrc('', 'thumb')
export const thumb = (hash: string, tier: number) => `${base}${hash}/${tier}`

export const mac = (window.SEREN_OS ?? (navigator.userAgent.includes('Windows') ? 'win' : 'mac')) === 'mac'

/** 掛在這個螢幕上會裁掉多少。 */
export const cropOf = (f: Fit) => (f.cut < 0.02 ? '剛好，不裁切' : `${f.sides ? '左右' : '上下'}裁掉 ${Math.round(f.cut * 100)}%`)
export const fitOf = (f: Fit) => (f.soft ? `放大 ${f.scale.toFixed(1)} 倍，會糊` : cropOf(f))
