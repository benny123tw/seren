import { convertFileSrc, invoke } from '@tauri-apps/api/core'

export type Tile = {
  id: number
  name: string
  hash: string
  w: number
  h: number
  color: string
  hue: number | null
  /** How long a video runs. Null for a picture. */
  seconds: number | null
}
export type Lab = { l: number; a: number; b: number }
export type Swatch = { color: Lab; share: number }
export type Focus = { x: number; y: number }
export type Box = { x: number; y: number; w: number; h: number }
export type Screen = {
  id: string
  name: string
  main: boolean
  px: [number, number]
  place: Box
  real: Box
  image: number | null
  album: number | null
  span: boolean
  focus: Focus
  hash: string | null
  palette: Swatch[]
  more: boolean
}
export type Settings = {
  paused: boolean
  battery_pause: boolean
  follow_spaces: boolean
  lock_screen: boolean
  check_updates: boolean
  gap: number
}
export type Plan = { every: 'morning' | 'hour' | 'wake'; shuffle: boolean; night_dark: boolean; paused: boolean }
export type Album = { id: number; name: string; plan: Plan; images: number[] }
export type Glance = {
  screens: Screen[]
  tiles: Tile[]
  spins: Record<number, { name: string; paused: boolean } | undefined>
  paused: boolean
}
export type Goal = 'new' | { old: number }
export type Folder = { id: number; path: string; min_width: number; online: boolean; count: number }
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
  banned: boolean
  palette: { color: string; hue: number | null }[]
  near: number[]
}
export type What = { folder: number } | { image: number }
export type Lost = { what: What; name: string; place: string; unplugged: boolean; count: number; hash: string }
export type Tidy = {
  twins: number[][]
  small: { id: number; scale: number }[]
  frame: string | null
  lost: Lost[]
  about: Record<number, { folder: string; bytes: number; added: number } | undefined>
}
export type Pile = { keep: number[]; out: number[] }
export type Trial = { screen: string; main: boolean; tiles: Tile[]; image: number; palette: Swatch[] }
export type Tried = { image: number; kept: boolean; changed: boolean; fail: Fail | null }
export type Fail = { code: string; message: string }
export type Update = {
  version: string
  found: string | null
  checked: number | null
  step: 'rest' | 'checking' | { getting: number } | 'installing'
  trouble: Fail | null
  /** Why this copy of the app cannot be replaced. */
  stuck: 'outside' | 'copy' | null
}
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
export type Scan = {
  asked: boolean
  found: number
  done: number
  fresh: Tile[]
  end: { done: Summary } | { failed: Fail } | null
  filled: { album: number; count: number; new: boolean } | null
}

export const api = {
  open: () => invoke<{ tiles: Tile[]; folders: Folder[] }>('open'),
  find: (filter: Filter, sort: Sort) => invoke<{ all: number[]; hit: number[] | null }>('find', { filter, sort }),
  screens: () => invoke<Screen[]>('screens'),
  fits: (image: number) => invoke<Fit[]>('fits', { image }),
  /** False: that display already showed it, so there is nothing new to undo. */
  hang: (display: string, image: number) => invoke<boolean>('hang', { display, image }),
  hangAll: (image: number, span: Focus | null) => invoke<boolean>('hang_all', { image, span }),
  next: (display: string) => invoke<void>('next', { display }),
  settings: () => invoke<Settings>('settings'),
  configure: (settings: Partial<Settings>) => invoke<void>('configure', { settings }),
  folders: () => invoke<Folder[]>('folders'),
  narrow: (folder: number, width: number) => invoke<number>('narrow', { folder, width }),
  loginOn: () => invoke<boolean | null>('login_on'),
  loginSet: (on: boolean) => invoke<void>('login_set', { on }),
  prefs: () => invoke<void>('prefs'),
  /** Null: not available in this build. */
  updateLook: () => invoke<Update | null>('update_look'),
  updateCheck: () => invoke<void>('update_check'),
  updateInstall: () => invoke<void>('update_install'),
  updateNotes: () => invoke<void>('update_notes'),
  undo: () => invoke<boolean>('undo'),
  glance: () => invoke<Glance>('glance'),
  trayReady: () => invoke<void>('tray_ready'),
  /** Whether the keys that open Seren from anywhere are ours. */
  summons: () => invoke<boolean>('summons'),
  halt: (display: string, on: boolean) => invoke<void>('halt', { display, on }),
  ban: (image: number, on: boolean, display: string | null) => invoke<void>('ban', { image, on, display }),
  unban: (image: number) => invoke<void>('unban', { image }),
  see: (image: number | null) => invoke<void>('see', { image }),
  leave: () => invoke<void>('leave'),
  tidy: () => invoke<Tidy>('tidy'),
  keepBoth: (images: number[]) => invoke<void>('keep_both', { images }).then(() => true),
  toss: (piles: Pile[]) => invoke<{ done: number; failed: number; why: Fail | null }>('toss', { piles }),
  relink: (what: What, to: string) => invoke<number>('relink', { what, to }),
  forget: (what: What) => invoke<number>('forget', { what }),
  albums: () => invoke<Album[]>('album_all'),
  albumNew: (images: number[], display: string | null) => invoke<number>('album_new', { images, display }),
  /** True: the album was new and now stays, so making it can no longer be undone. `albumPlan` too. */
  albumName: (album: number, name: string) => invoke<boolean>('album_name', { album, name }),
  albumPlan: (album: number, plan: Partial<Plan>) => invoke<boolean>('album_plan', { album, plan }),
  albumAdd: (album: number, images: number[]) => invoke<number>('album_add', { album, images }),
  albumRemove: (album: number, images: number[]) => invoke<void>('album_remove', { album, images }),
  albumOrder: (album: number, order: number[]) => invoke<void>('album_order', { album, order }),
  albumDelete: (album: number) => invoke<void>('album_delete', { album }),
  albumSpin: (album: number, displays: string[]) => invoke<void>('album_spin', { album, displays }),
  detail: (image: number) => invoke<Detail>('detail', { image }),
  focus: (image: number, at: Focus) => invoke<void>('focus', { image, at }),
  reveal: (image: number) => invoke<void>('reveal', { image }),
  copy: (image: number) => invoke<void>('copy', { image }),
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
export const tierFor = (h: number) => TIERS.find((t) => t >= h * devicePixelRatio * 0.9) ?? 640
const LARGE = [1080, 1600, 2400] as const
export const largeFor = (h: number) =>
  h * devicePixelRatio <= 640 * 1.1 ? null : (LARGE.find((t) => t >= h * devicePixelRatio * 0.9) ?? 2400)
const base = convertFileSrc('', 'thumb')
export const thumb = (hash: string, tier: number) => `${base}${hash}/${tier}`

export const mac = (window.SEREN_OS ?? (navigator.userAgent.includes('Windows') ? 'win' : 'mac')) === 'mac'

/** The key that ends an input method composition belongs to the input method. In macOS WebKit only its code tells. */
export const composing = (e: KeyboardEvent) => e.isComposing || e.keyCode === 229

export const weigh = (n: number) =>
  n < 1e6 ? `${Math.max(1, Math.round(n / 1e3)).toLocaleString()} KB` : `${(n / 1e6).toFixed(1)} MB`
/** 0:07, 12:30, 1:02:03 */
export const clock = (seconds: number) => {
  const t = Math.max(1, Math.round(seconds))
  const two = (n: number) => String(n % 60).padStart(2, '0')
  const m = Math.floor(t / 60)
  return m < 60 ? `${m}:${two(t)}` : `${Math.floor(m / 60)}:${two(m)}:${two(t)}`
}
export const cropOf = (f: Fit) =>
  f.cut < 0.02 ? '剛好，不裁切' : `${f.sides ? '左右' : '上下'}裁掉 ${Math.round(f.cut * 100)}%`
export const fitOf = (f: Fit) => (f.soft ? `放大 ${f.scale.toFixed(1)} 倍，會糊` : cropOf(f))
