import { clock, thumb, tierFor, type Tile } from './api'
import { hit, layout, rowAt, vertical, type Layout } from './layout'

type Live = { el: HTMLImageElement; tier: number; hash: string; check?: HTMLElement; time?: HTMLElement }
export type Look = {
  target: number
  flip: boolean
  head: number
  top: number
  bottom: number
  keep: boolean
}

const BASE = 100
const OVER = 0.4
const SETTLE = 150
const BUDGET = 40
/** Rows lower than this have no room for badges. */
const ROOM = 142
/** Height of each piece of the backdrop. WebKit cuts taller layers into tiles drawn while scrolling, and a fast flick shows gaps. */
const CHUNK = 1000

const div = (cls: string, parent: HTMLElement) => {
  const e = document.createElement('div')
  e.className = cls
  parent.append(e)
  return e
}

export class Wall {
  private tiles: Tile[] = []
  private index = new Map<number, number>()
  private l: Layout = { rows: [], pos: [], height: 0 }
  private look: Look = { target: 142, flip: false, head: 0, top: 0, bottom: 0, keep: false }
  private live = new Map<number, Live>()
  private range: [number, number] = [0, -1]
  private pending = false
  private stale = false
  private zoomed = -1e9
  private last = { top: 0, at: 0 }
  private awake = 0
  private running = false
  private picked: number | null = null
  private hovered = -1
  private many = new Set<number>()
  private uses = new Map<number, string>()
  private under: HTMLElement
  private ring: HTMLElement
  private slot: HTMLElement
  private name: HTMLElement
  private badges: HTMLElement
  private watcher: ResizeObserver
  private width = 0

  constructor(
    private box: HTMLElement,
    private inner: HTMLElement,
    private onView: (first: number | null, last: number | null) => void,
  ) {
    this.under = div('under', inner)
    this.badges = div('badges', inner)
    this.name = div('name', inner)
    this.name.hidden = true
    this.ring = div('ring', inner)
    this.slot = div('slot', inner)
    this.slot.hidden = true
    box.addEventListener('scroll', this.scrolled, { passive: true })
    this.watcher = new ResizeObserver(() => {
      if (box.clientWidth !== this.width) this.set(this.tiles, { ...this.look, keep: true })
      else this.wake()
    })
    this.watcher.observe(box)
  }

  destroy() {
    this.watcher.disconnect()
    this.box.removeEventListener('scroll', this.scrolled)
    this.awake = -1e9
    this.pending = false
    this.inner.replaceChildren()
  }

  private scrolled = () => {
    this.hover(-1)
    this.wake()
  }

  set(tiles: Tile[], look: Look) {
    const { box } = this
    const stay = look.keep && box.scrollTop > 4 ? this.anchor() : null
    if (look.target !== this.look.target) this.zoomed = performance.now()
    this.tiles = tiles
    this.look = look
    this.width = box.clientWidth
    this.index = new Map(tiles.map((t, k) => [t.id, k]))
    this.l = layout(
      tiles.map((t) => t.w / t.h),
      { ...look, top: look.top + look.head, width: this.width },
    )
    this.inner.style.height = `${this.l.height}px`
    const k = stay ? this.index.get(stay.id) : undefined
    if (stay && k !== undefined) box.scrollTop = this.middle(k) - stay.off
    else if (!look.keep) box.scrollTop = 0
    this.stale = true
    this.hover(-1)
    this.placeRing()
    this.placeBadges()
    this.sync(performance.now(), true)
    this.wake()
  }

  private anchor() {
    const { scrollTop: top, clientHeight: vh } = this.box
    let k = this.picked === null ? undefined : this.index.get(this.picked)
    if (k === undefined || this.middle(k) < top || this.middle(k) > top + vh)
      k = this.l.rows[rowAt(this.l.rows, top + vh / 2)]?.a
    return k === undefined ? null : { id: this.tiles[k].id, off: this.middle(k) - top }
  }
  private middle(k: number) {
    return this.l.pos[k][1] + this.l.pos[k][3] / 2
  }

  get height() {
    return this.l.height
  }

  fits(tiles: Tile[], target: number, room: number) {
    return (
      layout(
        tiles.map((t) => t.w / t.h),
        { width: this.box.clientWidth, target, top: 0, bottom: 0 },
      ).height <= room
    )
  }

  at(clientX: number, clientY: number): Tile | null {
    const r = this.inner.getBoundingClientRect()
    return this.tiles[hit(this.l, clientX - r.left, clientY - r.top)] ?? null
  }

  /** The middle of a picture, in the window. */
  spot(id: number) {
    const k = this.index.get(id)
    if (k === undefined) return null
    const [x, y, w, h] = this.l.pos[k]
    const r = this.inner.getBoundingClientRect()
    return { x: r.left + x + w / 2, y: r.top + y + h / 2 }
  }

  step(id: number, key: 'ArrowLeft' | 'ArrowRight' | 'ArrowUp' | 'ArrowDown'): number {
    const k = this.index.get(id)
    if (k === undefined) return id
    const n =
      key === 'ArrowLeft' ? k - 1 : key === 'ArrowRight' ? k + 1 : vertical(this.l, k, key === 'ArrowUp' ? -1 : 1)
    return this.tiles[n]?.id ?? id
  }
  get first(): number | null {
    return this.tiles[this.seen()[0]]?.id ?? null
  }

  reveal(id: number, center = false) {
    const k = this.index.get(id)
    if (k === undefined) return
    const { box, look } = this
    const [, y, , h] = this.l.pos[k]
    const low = box.clientHeight - look.bottom
    if (center) box.scrollTop = y + h / 2 - (look.top + low) / 2
    else if (y < box.scrollTop + look.top) box.scrollTop = y - look.top
    else if (y + h > box.scrollTop + low) box.scrollTop = y + h - low
    this.wake()
  }

  pick(id: number | null) {
    const old = this.picked
    this.picked = id
    if (old !== null) this.mark(old)
    if (id !== null) this.mark(id)
    if (id === null) this.inner.removeAttribute('aria-activedescendant')
    else this.inner.setAttribute('aria-activedescendant', `t${id}`)
    this.placeRing()
  }

  tick(ids: number[]) {
    const old = this.many
    this.many = new Set(ids)
    for (const id of new Set([...old, ...ids])) this.mark(id)
  }
  private mark(id: number) {
    const t = this.live.get(id)
    const k = this.index.get(id)
    if (!t || k === undefined) return
    const on = this.many.has(id)
    t.el.setAttribute('aria-selected', String(on || id === this.picked))
    if (!on) {
      t.check?.remove()
      t.check = undefined
      return
    }
    if (!t.check) {
      t.check = div('check', this.inner)
      t.check.innerHTML =
        '<i><svg width="12" height="10" viewBox="0 0 12 10"><path d="M1.5 5l3 3 6-6.5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg></i>'
    }
    this.cover(t.check, k)
  }

  gap(clientX: number, clientY: number): number | null {
    const r = this.inner.getBoundingClientRect()
    const row = this.l.rows[rowAt(this.l.rows, clientY - r.top)]
    const y = clientY - r.top
    this.slot.hidden = !row || y < row.y - 20 || y > row.y + row.h + 20
    if (this.slot.hidden) return null
    let k = row.a
    while (k <= row.b && clientX - r.left > this.l.pos[k][0] + this.l.pos[k][2] / 2) k++
    const x = k > row.b ? this.l.pos[row.b][0] + this.l.pos[row.b][2] : this.l.pos[k][0]
    this.slot.style.cssText = `transform:translate(${Math.min(this.width - 5, Math.max(1, x - 3.5))}px,${row.y}px);height:${row.h}px`
    return k
  }
  noGap() {
    this.slot.hidden = true
  }

  hover(id: number) {
    if (this.hovered === id) return
    this.hovered = id
    const k = this.index.get(id)
    this.name.hidden = k === undefined
    if (k === undefined) return
    const t = this.tiles[k]
    this.name.textContent = `${t.name}　${t.w} × ${t.h}`
    this.cover(this.name, k)
  }

  use(uses: Map<number, string>) {
    this.uses = uses
    this.placeBadges()
  }

  private cover(e: HTMLElement, k: number) {
    const [x, y, w, h] = this.l.pos[k]
    e.style.cssText = `transform:translate(${x}px,${y}px);width:${w}px;height:${h}px`
  }
  private placeRing() {
    const k = this.picked === null ? undefined : this.index.get(this.picked)
    this.ring.hidden = k === undefined
    if (k !== undefined) this.cover(this.ring, k)
  }
  private placeBadges() {
    this.badges.replaceChildren()
    if (this.look.target < ROOM) return
    for (const [id, text] of this.uses) {
      const k = this.index.get(id)
      if (k === undefined) continue
      const e = div('use', this.badges)
      this.cover(e, k)
      const s = document.createElement('span')
      s.textContent = text
      e.append(s)
    }
  }

  private wake() {
    this.awake = performance.now()
    if (this.running) return
    this.running = true
    requestAnimationFrame(this.frame)
  }
  private frame = (now: number) => {
    this.sync(now, false)
    if (this.pending || now - this.awake < SETTLE * 2) requestAnimationFrame(this.frame)
    else this.running = false
  }

  private span(from: number, to: number): [number, number] {
    const a = this.l.rows[rowAt(this.l.rows, from)]
    const b = this.l.rows[rowAt(this.l.rows, to)]
    return a ? [Math.min(a.a, b.a), Math.max(a.b, b.b)] : [0, -1]
  }
  private seen(): [number, number] {
    const { rows } = this.l
    if (!rows.length) return [0, -1]
    const from = this.box.scrollTop + this.look.top - 10
    const to = this.box.scrollTop + this.box.clientHeight - this.look.bottom + 10
    let a = rowAt(rows, from)
    let b = rowAt(rows, to)
    if (a < b && rows[a].y + rows[a].h / 2 < from) a++
    if (b > a && rows[b].y + rows[b].h / 2 > to) b--
    return this.look.flip ? [rows[b].a, rows[a].b] : [rows[a].a, rows[b].b]
  }

  private sync(now: number, again: boolean) {
    const { box, l, live, tiles } = this
    const top = box.scrollTop
    const vh = box.clientHeight
    const busy = now - this.zoomed < SETTLE
    const v = !again && now > this.last.at ? (top - this.last.top) / (now - this.last.at) : 0
    this.last = { top, at: now }
    if (this.stale && !busy) this.paintUnder()
    const over = vh * (busy ? 0.1 : OVER)
    const ahead = busy ? 0 : Math.min(vh * 2, Math.abs(v) * 150)
    const [a, b] = this.span(top - over - (v < 0 ? ahead : 0), top + vh + over + (v > 0 ? ahead : 0))
    if (again || a !== this.range[0] || b !== this.range[1]) {
      for (const [id, t] of live) {
        const k = this.index.get(id)
        if (k === undefined || k < a || k > b) {
          t.el.remove()
          t.check?.remove()
          t.time?.remove()
          live.delete(id)
        } else if (again) {
          this.fit(t.el, k)
          if (t.check) this.cover(t.check, k)
          this.time(t, k)
        }
      }
      this.range = [a, b]
      this.pending = true
    }
    if (busy) this.pending = true
    if (this.pending && b >= a) {
      this.pending = busy
      let left = BUDGET
      const tier = tierFor(l.rows[rowAt(l.rows, top)].h)
      const visit = (k: number, must: boolean) => {
        const t = live.get(tiles[k].id)
        if (!t) {
          if (!must && left <= 0) return void (this.pending = true)
          left--
          this.add(k, tier)
        } else if ((t.tier !== tier || t.hash !== tiles[k].hash) && !busy) {
          if (left <= 0) return void (this.pending = true)
          left -= 2
          this.swap(t, k, tier)
        }
      }
      const [v0, v1] = this.span(top, top + vh)
      for (let k = v0; k <= v1; k++) visit(k, true)
      for (let d = 1; v1 + d <= b || v0 - d >= a; d++) {
        if (v1 + d <= b) visit(v1 + d, false)
        if (v0 - d >= a) visit(v0 - d, false)
      }
    } else if (b < a) this.pending = false
    const [first, end] = this.seen()
    this.onView(tiles[first]?.id ?? null, tiles[end]?.id ?? null)
  }

  private fit(el: HTMLElement, k: number) {
    const [x, y, w, h] = this.l.pos[k]
    const t = this.tiles[k]
    el.style.transform = `translate(${x}px,${y}px) scale(${w / ((BASE * t.w) / t.h)},${h / BASE})`
  }
  private make(k: number, tier: number) {
    const t = this.tiles[k]
    const el = new Image()
    el.id = `t${t.id}`
    el.className = 'tile'
    el.alt = t.seconds === null ? t.name : `${t.name}，影片`
    el.draggable = false
    el.setAttribute('role', 'option')
    el.setAttribute('aria-selected', String(t.id === this.picked || this.many.has(t.id)))
    el.style.cssText = `width:${(BASE * t.w) / t.h}px;height:${BASE}px;background:${t.color}`
    el.src = thumb(t.hash, tier)
    this.fit(el, k)
    return el
  }
  private add(k: number, tier: number) {
    const t: Live = { el: this.make(k, tier), tier, hash: this.tiles[k].hash }
    this.live.set(this.tiles[k].id, t)
    this.inner.append(t.el)
    this.time(t, k)
    if (this.many.has(this.tiles[k].id)) this.mark(this.tiles[k].id)
  }
  /** A video wears its length. Like the other badges, not when the pictures are too small for it. */
  private time(t: Live, k: number) {
    const { seconds } = this.tiles[k]
    if (seconds === null || this.look.target < ROOM) {
      t.time?.remove()
      t.time = undefined
      return
    }
    t.time ??= div('time', this.inner)
    t.time.innerHTML = `<span><svg width="8" height="9" viewBox="0 0 8 9"><path d="M0 0l8 4.5L0 9z" fill="currentColor"/></svg>${clock(seconds)}</span>`
    this.cover(t.time, k)
  }
  private swap(t: Live, k: number, tier: number) {
    const { id, hash } = this.tiles[k]
    const el = this.make(k, tier)
    t.tier = tier
    t.hash = hash
    el.decode().then(
      () => {
        const now = this.index.get(id)
        if (this.live.get(id) !== t || t.tier !== tier || t.hash !== hash || now === undefined) return
        this.fit(el, now)
        el.setAttribute('aria-selected', String(id === this.picked || this.many.has(id)))
        t.el.replaceWith(el)
        t.el = el
      },
      () => {},
    )
  }

  private paintUnder() {
    this.stale = false
    const { l, tiles, under } = this
    const K = Math.min(0.125, 16000 / Math.max(1, l.height))
    const w = Math.ceil(this.width * K)
    const all = Math.floor(l.height * K)
    const n = Math.ceil(all / CHUNK)
    while (under.children.length > n) under.lastChild!.remove()
    const pens = Array.from({ length: n }, (_, i) => {
      const c = (under.children[i] as HTMLCanvasElement) ?? under.appendChild(document.createElement('canvas'))
      c.width = w
      c.height = Math.min(CHUNK, all - i * CHUNK)
      c.style.cssText = `width:${w}px;height:${c.height}px;transform:translateY(${(i * CHUNK) / K}px) scale(${1 / K})`
      return c.getContext('2d')!
    })
    l.pos.forEach(([x, y, tw, h], k) => {
      const [dx, dy] = [Math.min(1, tw * K * 0.25), Math.min(1, h * K * 0.25)]
      const [top, bot] = [y * K + dy, (y + h) * K - dy]
      for (let i = Math.floor(top / CHUNK); i <= Math.min(n - 1, Math.floor(bot / CHUNK)); i++) {
        pens[i].fillStyle = tiles[k].color
        pens[i].fillRect(x * K + dx, top - i * CHUNK, tw * K - dx * 2, bot - top)
      }
    })
  }
}
