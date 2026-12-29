// 圖牆的畫面。每張圖自己一個圖層，位置和大小只靠 transform，捲動和縮放才會順
// （比較過幾種排法，數字在 experiments/wall-glass）。不經過 Vue，因為一次會有上百張在動。
import { thumb, tierFor, type Tile } from './api'
import { hit, layout, rowAt, vertical, type Layout } from './layout'

type Live = { el: HTMLImageElement; tier: number; check?: HTMLElement }
export type Look = {
  target: number
  flip: boolean
  /** 圖牆最上面空出來的高度，會跟著捲走。 */
  head: number
  top: number
  bottom: number
  /** 盡量讓正在看的那張留在原地。false 就回到最上面。 */
  keep: boolean
}

/** 圖層的基準高度，實際大小用 scale 調。 */
const BASE = 100
/** 上下各預載幾個畫面高。 */
const OVER = 0.4
/** 縮放後這段時間內先不換解析度，也少預載一點。 */
const SETTLE = 150
/** 一格最多新增幾張看不見的圖。 */
const BUDGET = 40
/** 底圖每一塊多高。太高的圖層會被 WebKit 切成小塊隨捲隨畫，甩快了會露白。 */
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
    /** 看得到的第一張和最後一張變了。沒有圖就是 null。 */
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

  /** 換一批圖或換大小。 */
  set(tiles: Tile[], look: Look) {
    const { box } = this
    const stay = look.keep && box.scrollTop > 4 ? this.anchor() : null
    if (look.target !== this.look.target) this.zoomed = performance.now()
    this.tiles = tiles
    this.look = look
    this.width = box.clientWidth
    this.index = new Map(tiles.map((t, k) => [t.id, k]))
    this.l = layout(tiles.map((t) => t.w / t.h), { ...look, top: look.top + look.head, width: this.width })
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

  /** 縮放和改視窗大小時留在原地的那張：選取中的優先，不然就是畫面中間那列。 */
  private anchor() {
    const { scrollTop: top, clientHeight: vh } = this.box
    let k = this.picked === null ? undefined : this.index.get(this.picked)
    if (k === undefined || this.middle(k) < top || this.middle(k) > top + vh) k = this.l.rows[rowAt(this.l.rows, top + vh / 2)]?.a
    return k === undefined ? null : { id: this.tiles[k].id, off: this.middle(k) - top }
  }
  private middle(k: number) {
    return this.l.pos[k][1] + this.l.pos[k][3] / 2
  }

  get height() {
    return this.l.height
  }

  /** 這個大小的話，不用捲就看得完嗎。 */
  fits(tiles: Tile[], target: number, room: number) {
    return layout(tiles.map((t) => t.w / t.h), { width: this.box.clientWidth, target, top: 0, bottom: 0 }).height <= room
  }

  /** 畫面座標上的圖。 */
  at(clientX: number, clientY: number): Tile | null {
    const r = this.inner.getBoundingClientRect()
    return this.tiles[hit(this.l, clientX - r.left, clientY - r.top)] ?? null
  }

  /** 從這張往旁邊走。 */
  step(id: number, key: 'ArrowLeft' | 'ArrowRight' | 'ArrowUp' | 'ArrowDown'): number {
    const k = this.index.get(id)
    if (k === undefined) return id
    const n = key === 'ArrowLeft' ? k - 1 : key === 'ArrowRight' ? k + 1 : vertical(this.l, k, key === 'ArrowUp' ? -1 : 1)
    return this.tiles[n]?.id ?? id
  }
  /** 看得到的第一張，還沒選圖就按方向鍵時從這裡開始。 */
  get first(): number | null {
    return this.tiles[this.seen()[0]]?.id ?? null
  }

  /** 捲到看得見這張。`center` 是直接擺到中間。 */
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

  /** 選了好幾張時，打勾的是哪些。 */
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
      t.check.innerHTML = '<i><svg width="12" height="10" viewBox="0 0 12 10"><path d="M1.5 5l3 3 6-6.5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg></i>'
    }
    this.cover(t.check, k)
  }

  /** 拖到這裡放開，會排在第幾張前面。不在圖牆上就是 null。會順便畫出那條線。 */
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

  /** 哪些圖正掛在螢幕上，直接寫在圖上。 */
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
    if (this.look.target < 142) return // 太小了放不下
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

  // ── 每一格 ──

  private wake() {
    this.awake = performance.now()
    if (this.running) return
    this.running = true
    requestAnimationFrame(this.frame)
  }
  private frame = (now: number) => {
    this.sync(now, false)
    // 沒事就停下來，不要一直耗電
    if (this.pending || now - this.awake < SETTLE * 2) requestAnimationFrame(this.frame)
    else this.running = false
  }

  private span(from: number, to: number): [number, number] {
    const a = this.l.rows[rowAt(this.l.rows, from)]
    const b = this.l.rows[rowAt(this.l.rows, to)]
    return a ? [Math.min(a.a, b.a), Math.max(a.b, b.b)] : [0, -1]
  }
  /** 看得到的範圍，以每張圖的中間為準。 */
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
    // 捲得越快，前方多預載：大約 0.15 秒會捲到的距離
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
          live.delete(id)
        } else if (again) {
          this.fit(t.el, k)
          if (t.check) this.cover(t.check, k)
        }
      }
      this.range = [a, b]
      this.pending = true
    }
    if (busy) this.pending = true // 等停下來再換成合適的解析度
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
        } else if (t.tier !== tier && !busy) {
          if (left <= 0) return void (this.pending = true)
          left -= 2
          this.swap(t, k, tier)
        }
      }
      // 看得到的先放，再往兩邊補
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
    el.alt = t.name
    el.draggable = false
    el.setAttribute('role', 'option')
    el.setAttribute('aria-selected', String(t.id === this.picked || this.many.has(t.id)))
    // 圖還沒好之前先露出平均色
    el.style.cssText = `width:${(BASE * t.w) / t.h}px;height:${BASE}px;background:${t.color}`
    el.src = thumb(t.hash, tier)
    this.fit(el, k)
    return el
  }
  private add(k: number, tier: number) {
    const el = this.make(k, tier)
    this.live.set(this.tiles[k].id, { el, tier })
    this.inner.append(el)
    if (this.many.has(this.tiles[k].id)) this.mark(this.tiles[k].id)
  }
  /** 換解析度：新的解好才換上，舊的先頂著。 */
  private swap(t: Live, k: number, tier: number) {
    const id = this.tiles[k].id
    const el = this.make(k, tier)
    t.tier = tier
    el.decode().then(
      () => {
        const now = this.index.get(id)
        if (this.live.get(id) !== t || t.tier !== tier || now === undefined) return
        this.fit(el, now)
        el.setAttribute('aria-selected', String(id === this.picked || this.many.has(id)))
        t.el.replaceWith(el)
        t.el = el
      },
      () => {},
    )
  }

  /** 墊在底下的平均色地圖：甩得太快、圖還沒補上時看到的是它，不是空白。 */
  private paintUnder() {
    this.stale = false
    const { l, tiles, under } = this
    // 圖很多時縮得更小，免得吃太多記憶體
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
      // 放大後邊緣會糊開，往內縮一點才不會在圖的外面留一圈
      const [dx, dy] = [Math.min(1, tw * K * 0.25), Math.min(1, h * K * 0.25)]
      const [top, bot] = [y * K + dy, (y + h) * K - dy]
      for (let i = Math.floor(top / CHUNK); i <= Math.min(n - 1, Math.floor(bot / CHUNK)); i++) {
        pens[i].fillStyle = tiles[k].color
        pens[i].fillRect(x * K + dx, top - i * CHUNK, tw * K - dx * 2, bot - top)
      }
    })
  }
}
