'use strict'
const { invoke, convertFileSrc } = window.__TAURI__.core
const $ = (s) => document.querySelector(s)
const wall = $('#wall'), inner = $('#inner'), vp = $('#vp'), hud = $('#hud')
const TH = [50, 88, 142, 208, 320], TIERS = [128, 320, 640]
const PAD_T = 60, PAD_B = 146
const url = (tier, i) => convertFileSrc(`${tier}/${i}.jpg`, 'thumb').replace(/%2F/gi, '/')
const wait = (ms) => new Promise((r) => setTimeout(r, ms))
const raf = () => new Promise((r) => requestAnimationFrame(r))

let items = [], order = [], L = null, th = TH[0], from = 0, to = -1
const live = new Map()
const rows = new Map()
let lastTop = 0, lastAt = 0, UNDER = true, underStale = true
let MODE = 'flat', LAYER = false, OVER = 0.4, zoomAt = -1e9, budget = 0, pending = false
const M = { on: false, tier2x: true }

function layout(W, th) {
  const gap = th <= 50 ? 2 : 3, R = [], pos = new Array(order.length)
  let r = [], sum = 0, y = PAD_T
  const put = (h, last) => {
    let x = 0
    r.forEach((k, n) => {
      const w = n === r.length - 1 && !last ? W - x : items[order[k]].ar * h
      pos[k] = [x, y, w, h]
      x += w + gap
    })
    R.push({ y, h, a: r[0], b: r[r.length - 1] })
    y += h + gap
    r = []; sum = 0
  }
  for (let k = 0; k < order.length; k++) {
    r.push(k); sum += items[order[k]].ar
    const h = (W - gap * (r.length - 1)) / sum
    if (h <= th) put(h)
  }
  if (r.length) put(Math.min(th, (W - gap * (r.length - 1)) / sum), true)
  return { R, pos, H: y + PAD_B, th }
}
const tierFor = (h) => TIERS.find((t) => t >= h * (M.tier2x ? 2 : devicePixelRatio) * 0.9) || 640

function rowBox(r) {
  let b = rows.get(r)
  if (!b) { b = document.createElement('div'); b.className = 'row'; b.style.top = L.R[r].y + 'px'; b.style.height = L.R[r].h + 'px'; rows.set(r, b) }
  return b
}
function tile(k) {
  if (MODE !== 'naive') return { el: null, k, tier: 0, ready: false, seen: 0 }
  const el = document.createElement('div')
  el.className = 't'
  el.style.background = items[order[k]].c
  const t = { el, k, tier: 0, ready: false, seen: 0 }
  inner.append(el)
  return t
}
const BASE = 100
function fit(t) {
  const [x, y, w, h] = L.pos[t.k]
  t.el.style.transform = `translate(${x}px,${y}px) scale(${w / (BASE * items[order[t.k]].ar)},${h / BASE})`
}
function flatImg(t, tier) {
  const it = items[order[t.k]], img = new Image(), first = !t.el
  img.className = 'f'
  img.style.cssText = `width:${BASE * it.ar}px;height:${BASE}px;background:${it.c}`
  img.src = url(tier, order[t.k])
  if (first) {
    t.el = img; fit(t); inner.append(img)
    img.onload = () => { if (!t.ready && t.seen && M.on) M.waits.push(performance.now() - t.seen); t.ready = true }
  } else img.decode().then(() => {
    if (t.tier !== tier || !live.has(t.k)) return
    const old = t.el; t.el = img; fit(t); old.replaceWith(img); t.ready = true
  }, () => {})
}
function setImg(t, tier) {
  if (t.tier === tier) return
  t.tier = tier
  if (MODE === 'flat') return flatImg(t, tier)
  const img = new Image()
  img.decoding = 'async'
  img.src = url(tier, order[t.k])
  if (MODE === 'row') {
    const [x, , w, h] = L.pos[t.k]
    img.style.cssText = `${LAYER ? 'will-change:transform;' : ''}left:${x}px;width:${w}px;height:${h}px;background:${items[order[t.k]].c}`
    if (t.el) t.el.replaceWith(img)
    t.el = img
    img.onload = () => { if (t.el !== img) return; if (!t.ready && t.seen && M.on) M.waits.push(performance.now() - t.seen); t.ready = true }
    return
  }
  img.decode().then(() => {
    if (t.tier !== tier || !t.el.isConnected) return
    t.el.replaceChildren(img)
    if (!t.ready && t.seen && M.on) M.waits.push(performance.now() - t.seen)
    t.ready = true
  }, () => {})
}
function place(t) {
  const [x, y, w, h] = L.pos[t.k]
  t.el.style.cssText += `;left:0;top:0;width:${w}px;height:${h}px;transform:translate(${x}px,${y}px)`
}
const rowAt = (y) => {
  let a = 0, b = L.R.length - 1
  while (a < b) { const m = (a + b + 1) >> 1; if (L.R[m].y <= y) a = m; else b = m - 1 }
  return a
}
function sync(now, relayout) {
  const top = wall.scrollTop, vh = wall.clientHeight
  const busy = MODE === 'flat' && now - zoomAt < 150
  const v = now > lastAt ? (top - lastTop) / (now - lastAt) : 0
  if (!relayout) { lastTop = top; lastAt = now }
  const over = vh * (busy ? 0.1 : OVER), ahead = busy ? 0 : Math.min(vh * 2, Math.abs(v) * 150)
  if (UNDER && underStale && !busy) paintUnder()
  const ra = rowAt(top - over - (v < 0 ? ahead : 0)), rb = rowAt(top + vh + over + (v > 0 ? ahead : 0))
  const a = L.R[ra].a, b = L.R[rb].b, tier = tierFor(L.R[ra].h)
  if (M.on && !relayout && to >= from && L.pos[from]) {
    const y0 = L.pos[from][1], p = L.pos[to], y1 = p[1] + p[3]
    if (top + 2 < Math.min(y0, top + vh) && y0 > PAD_T + 1 || top + vh > y1 + 4 && to < order.length - 1) M.exposed++
  }
  if (MODE === 'row' && (a !== from || b !== to || relayout)) {
    for (const [r, box] of rows) if (r < ra || r > rb || relayout) { box.remove(); rows.delete(r) }
    for (const [k] of live) if (k < a || k > b || relayout) live.delete(k)
    const frag = document.createDocumentFragment()
    for (let r = ra; r <= rb; r++) {
      if (rows.has(r)) continue
      const box = rowBox(r)
      for (let k = L.R[r].a; k <= L.R[r].b; k++) { const t = tile(k); live.set(k, t); setImg(t, tier); box.append(t.el) }
      frag.append(box)
    }
    inner.append(frag)
    from = a; to = b
  } else if (MODE === 'flat') {
    if (a !== from || b !== to || relayout) {
      for (const [k, t] of live) if (k < a || k > b) { t.el.remove(); live.delete(k) } else if (relayout) fit(t)
      from = a; to = b; pending = true
    }
    if (pending) {
      budget = 40; pending = false
      const v0 = L.R[rowAt(top)].a, v1 = L.R[rowAt(top + vh)].b
      const visit = (k, must) => {
        let t = live.get(k)
        if (!t) { if (!must && budget <= 0) { pending = true; return } budget--; live.set(k, (t = tile(k))); setImg(t, tier) }
        else if (t.tier !== tier) { if (busy || budget <= 0) { pending = true; return } budget -= 2; setImg(t, tier) }
      }
      for (let k = v0; k <= v1; k++) visit(k, true)
      for (let d = 1; v1 + d <= b || v0 - d >= a; d++) { if (v1 + d <= b) visit(v1 + d); if (v0 - d >= a) visit(v0 - d) }
    }
  } else if (a !== from || b !== to || relayout) {
    for (const [k, t] of live) if (k < a || k > b) { t.el.remove(); live.delete(k) }
    for (let k = a; k <= b; k++) {
      let t = live.get(k)
      const isNew = !t
      if (isNew) live.set(k, (t = tile(k)))
      if (MODE === 'flat') { setImg(t, tier); if (relayout) fit(t) }
      else { if (isNew || relayout) place(t); setImg(t, tier) }
    }
    from = a; to = b
  }
  if (M.on) {
    let vis = 0, miss = 0
    for (const [k, t] of live) {
      const p = L.pos[k]
      if (p[1] + p[3] < top || p[1] > top + vh) continue
      vis++
      if (!t.ready) { miss++; t.seen ||= now }
    }
    M.vis += vis; M.miss += miss; M.maxVis = Math.max(M.maxVis, vis)
    if (miss) M.missFrames++
  }
  const span = L.H - vh
  vp.style.transform = `translateX(${(top / span) * ($('#sw').clientWidth - 20)}px)`
}
/** WebKit cuts layers taller than about 2,000px into 512px tiles drawn while scrolling, and a fast flick still shows gaps.
 *  So use several small canvases, each small in its own size and scaled up with transform, which are not cut */
const under = document.createElement('div'), K = 0.125, CHUNK = 1000
under.id = 'under'
function paintUnder() {
  underStale = false
  const w = Math.ceil(wall.clientWidth * K), all = Math.floor(L.H * K), n = Math.ceil(all / CHUNK), pens = []
  while (under.children.length > n) under.lastChild.remove()
  for (let i = 0; i < n; i++) {
    const c = under.children[i] || under.appendChild(document.createElement('canvas'))
    c.width = w; c.height = Math.min(CHUNK, all - i * CHUNK)
    c.style.cssText = `width:${w}px;height:${c.height}px;transform:translateY(${(i * CHUNK) / K}px) scale(${1 / K})`
    pens.push(c.getContext('2d'))
  }
  L.pos.forEach(([x, y, tw, h], j) => {
    const top = y * K, bot = (y + h) * K + 0.5
    for (let i = Math.floor(top / CHUNK); i <= Math.min(n - 1, Math.floor(bot / CHUNK)); i++) { pens[i].fillStyle = items[order[j]].c; pens[i].fillRect(x * K, top - i * CHUNK, tw * K + 0.5, bot - top) }
  })
}
function setHeight(h) {
  const vh = wall.clientHeight, mid = L ? wall.scrollTop + vh / 2 : 0
  const k = L ? L.R[rowAt(mid)].a : 0
  if (L) zoomAt = performance.now()
  th = h; L = layout(wall.clientWidth, th)
  inner.style.height = L.H + 'px'; underStale = true
  if (mid) wall.scrollTop = L.pos[k][1] - vh / 2
  sync(performance.now(), true)
}
function drawStrip() {
  const c = $('#strip'), W = (c.width = c.clientWidth * 2), H = (c.height = 76), x = c.getContext('2d')
  order.forEach((i, j) => { x.fillStyle = items[i].c; x.fillRect(Math.floor((j * W) / order.length), 0, Math.ceil(W / order.length) + 1, H) })
}

let prev = 0, acc = []
function loop(t) {
  if (prev) { const d = t - prev; if (M.on) M.dt.push(d); acc.push(d); if (acc.length > 90) acc.shift() }
  prev = t
  if (M.each) M.each(t)
  sync(t)
  if (!M.on && acc.length && Math.random() < 0.05) hud.textContent = `${Math.round(1000 / (acc.reduce((a, b) => a + b) / acc.length))} fps, slowest ${Math.max(...acc).toFixed(0)} ms, ${live.size} tiles`
  requestAnimationFrame(loop)
}
const q = (a, p) => a[Math.min(a.length - 1, Math.floor(a.length * p))] ?? 0
function screen(p) {
  if (!p.length || p.every((s) => s[1] == null)) throw new Error('the screen probe measured nothing')
  const lost = p.filter((s) => s[1] == null).length; p = p.filter((s) => s[1] != null)
  let moving = 0, stuck = 0, run = 0, worst = 0, n = 0, long = 0
  for (let i = 3; i < p.length - 3; i++) {
    const before = Math.abs(p[i - 1][1] - p[i - 3][1]), after = Math.abs(p[i + 3][1] - p[i][1])
    if (before + after < 12) { run = n = 0; continue }
    moving++
    const gap = p[i][0] - p[i - 1][0]
    if (Math.abs(p[i][1] - p[i - 1][1]) < 0.5) { stuck++; if (++n === 2) long++; run += gap; worst = Math.max(worst, run) } else { run = n = 0; worst = Math.max(worst, gap) }
  }
  return { screenTicks: p.length, screenLost: lost, screenMoving: moving, screenStuckPct: +((stuck * 100) / Math.max(1, moving)).toFixed(2), screenLongStalls: long, screenWorstMs: +(worst * 1000).toFixed(1) }
}
async function measure_(name, fn) {
  Object.assign(M, { dt: [], waits: [], vis: 0, miss: 0, maxVis: 0, missFrames: 0, exposed: 0 })
  const s0 = wall.scrollTop, t0 = performance.now()
  const scr = M.native && /scroll/.test(name)
  if (scr) await invoke('probe', { height: L.H })
  M.on = true
  await fn()
  M.on = false; M.each = null
  const on = scr ? screen(await invoke('probe', { height: null })) : {}
  const ms = performance.now() - t0, a = [...M.dt].sort((x, y) => x - y), w = [...M.waits].sort((x, y) => x - y)
  const P = M.period, drop = a.reduce((n, d) => n + Math.max(0, Math.round(d / P) - 1), 0)
  const r = {
    name, seconds: +(ms / 1000).toFixed(1), frames: a.length, fps: +((a.length * 1000) / ms).toFixed(1),
    dropped: drop, droppedPct: +((drop * 100) / (a.length + drop)).toFixed(2),
    p50: +q(a, 0.5).toFixed(1), p95: +q(a, 0.95).toFixed(1), p99: +q(a, 0.99).toFixed(1), worst: +(a[a.length - 1] || 0).toFixed(1),
    maxVisible: M.maxVis, notReadyPct: +((M.miss * 100) / Math.max(1, M.vis)).toFixed(2), waitP95: +q(w, 0.95).toFixed(0), waitWorst: +(w[w.length - 1] || 0).toFixed(0),
    exposedFrames: M.exposed, ...on, movedPx: Math.round(Math.abs(wall.scrollTop - s0)),
  }
  await invoke('progress', { line: `${name.padEnd(30)} ${'screenTicks' in r ? `screen stuck ${String(r.screenStuckPct).padStart(5)}% long stalls ${String(r.screenLongStalls).padStart(2)} longest ${String(r.screenWorstMs).padStart(5)}ms (${r.screenMoving}/${r.screenTicks} frames moving${r.screenLost ? `, ${r.screenLost} not measured` : ''}) | ` : ''}page ${String(r.fps).padStart(5)} fps dropped ${String(r.droppedPct).padStart(5)}%  p99 ${String(r.p99).padStart(5)}  slowest ${String(r.worst).padStart(5)}ms  not ready ${String(r.notReadyPct).padStart(5)}%  longest wait ${r.waitWorst}ms  gaps ${r.exposedFrames}  on screen ${r.maxVisible}` })
  return r
}

const native = async (dir, peak) => invoke('fling', { x: wall.clientWidth / 2, y: wall.clientHeight / 2, peak: -dir * peak, ms: 1600 })
async function flings(peak) { await native(1, peak); await native(-1, peak); await native(1, peak) }
async function scripted(speed, ms) {
  const end = performance.now() + ms; let last = 0, dir = 1
  await new Promise((done) => { M.each = (t) => {
    const d = last ? Math.min(50, t - last) : 0; last = t
    if (wall.scrollTop + wall.clientHeight >= wall.scrollHeight - 2) dir = -1; else if (wall.scrollTop <= 0) dir = 1
    wall.scrollTop += (dir * speed * d) / 1000
    if (t > end) { M.each = null; done() }
  } })
}
async function steps() { for (const d of [1, 2, 3, 4, 3, 2, 1, 0]) { $('#z').value = d; setHeight(TH[d]); await wait(350) } }
async function smooth() {
  const t0 = performance.now(), T = 3000
  await new Promise((done) => { M.each = (t) => {
    const u = Math.min(1, (t - t0) / T), e = 0.5 - 0.5 * Math.cos(u * 2 * Math.PI)
    setHeight(50 * Math.pow(320 / 50, e))
    if (u >= 1) { M.each = null; done() }
  } })
}
const glass = (on) => { document.body.classList.toggle('off', !on); $('#g').checked = on }
const mid = async (d) => { $('#z').value = d; setHeight(TH[d]); wall.scrollTop = L.H * 0.3; await wait(700) }

async function period() {
  const a = []; let p = await raf()
  for (let i = 0; i < 90; i++) { const t = await raf(); a.push(t - p); p = t }
  return a.reduce((x, y) => x + y) / a.length
}
async function suite(cfg) {
  const out = []
  const measure = async (name, fn) => (!cfg.only || new RegExp(cfg.only).test(name)) && out.push(await measure_(name, fn))
  for (const g of cfg.flip ? [false, true] : [true, false]) {
    glass(g)
    const n = g ? 'glass' : 'no glass'
    if (cfg.native) for (const [d, v] of [[0, 2800], [2, 7000], [4, 9000]]) { await mid(d); await measure(`${n} gesture scroll size ${d + 1}`, () => flings(v)) }
    await mid(0); await measure(`${n} scripted scroll size 1`, () => scripted(4000, 4000))
    await mid(0); await measure(`${n} five-step zoom`, steps)
    await mid(0); await measure(`${n} smooth zoom`, smooth)
  }
  return out
}
async function blank(cfg) {
  const out = []
  for (const [d, v] of cfg.only === 'raw' ? [[0, 12000]] : [[0, 5000], [0, 12000], [2, 7000], [2, 16000], [4, 9000], [4, 20000]]) {
    await mid(d)
    await invoke('probe', { height: L.H })
    await wait(200)
    const [r0] = await invoke('watch', { ms: 120, name: `${cfg.label}-rest` })
    if (r0[2] == null) throw new Error('no scroll position while capturing')
    const zero = r0[2] + wall.scrollTop
    const [seen] = await Promise.all([invoke('watch', { ms: 3300, name: `${cfg.label}-blank-${d + 1}-${v}` }), native(1, v).then(() => native(-1, v))])
    const trace = await invoke('probe', { height: null })
    const far = (p) => { const s = zero - p[2]; return s < -1 ? -s : Math.max(0, s - (L.H - wall.clientHeight)) }
    const more = (n, a) => a.map((p) => Math.max(0, p[n] - r0[n])), top = (a) => +Math.max(0, ...a).toFixed(1), many = (a) => a.filter((p) => p > 3).length
    const inside = seen.filter((p) => far(p) <= 1), beyond = seen.filter((p) => far(p) > 1)
    const b = more(0, inside), f = more(1, inside), r = { size: d + 1, peak: v, shots: seen.length, insideShots: inside.length, blankWorst: top(b), blankShots: many(b), plainWorst: top(f), plainShots: many(f), beyondShots: beyond.length, beyondWorst: top(more(0, beyond)), beyondPx: Math.round(Math.max(0, ...seen.map(far))), lostShots: seen.filter((p) => p[2] == null).length, zero, height: L.H, view: wall.clientHeight, raw: seen, trace }
    out.push(r)
    await invoke('progress', { line: `size ${d + 1} at ${v}px per second: ${r.insideShots} shots in range, blank at most ${r.blankWorst}% (${r.blankShots} over 3%), blank or plain color at most ${r.plainWorst}% (${r.plainShots} over 3%) | ${r.beyondShots} shots past the end, ${r.beyondPx}px at most, blank at most ${r.beyondWorst}%` })
  }
  return out
}
async function soak(cfg) {
  const mem = [], end = performance.now() + cfg.seconds * 1000, t0 = performance.now()
  glass(true)
  let i = 0
  const m = await measure_('long mixed use', async () => {
    while (performance.now() < end) {
      const d = i++ % 5; setHeight(TH[d]); await wait(100)
      if (cfg.native) { await native(i % 3 ? 1 : -1, 5000 + 1500 * d) } else await scripted(6000, 1600)
      if (i % 3 === 0) mem.push({ t: Math.round((performance.now() - t0) / 1000), ...(await invoke('memory').catch(() => ({}))) })
    }
  })
  return { m, mem }
}

async function main() {
  const cfg = await invoke('config')
  MODE = { naive: 'naive', row: 'row', layer: 'row' }[cfg.mode] || 'flat'; LAYER = cfg.mode === 'layer'; OVER = +cfg.over || 0.4; UNDER = MODE === 'flat' && !cfg.nounder; if (UNDER) inner.append(under); M.native = cfg.native
  items = await invoke('manifest')
  const lum = (c) => { const n = parseInt(c.slice(1), 16); return 0.2126 * (n >> 16) + 0.7152 * ((n >> 8) & 255) + 0.0722 * (n & 255) }
  order = items.map((_, i) => i).sort((a, b) => lum(items[a].c) - lum(items[b].c))
  setHeight(TH[0]); drawStrip()
  addEventListener('resize', () => { setHeight(th); drawStrip() })
  $('#z').oninput = (e) => setHeight(TH[+e.target.value])
  $('#g').onchange = (e) => glass(e.target.checked)
  requestAnimationFrame(loop)
  if (!cfg.run) return
  await wait(1200)
  M.period = await period()
  cfg.flip = cfg.label.endsWith('b')
  const env = { label: cfg.label, mode: cfg.mode || 'flat', os: cfg.os, ua: navigator.userAgent, dpr: devicePixelRatio, size: [innerWidth, innerHeight], count: items.length, periodMs: +M.period.toFixed(2), hidden: document.hidden }
  await invoke('progress', { line: `setup ${env.size.join('x')}  dpr ${env.dpr}  one frame ${env.periodMs}ms (${(1000 / M.period).toFixed(0)} fps)` })
  if (cfg.native) { await mid(1); await invoke('snapshot', { name: `${cfg.label}-glass` }).then((p) => invoke('progress', { line: 'screenshot ' + p }), (e) => invoke('progress', { line: 'screenshot failed ' + e })) }
  if (cfg.only === 'layers') { await mid(0); await invoke('progress', { line: `content height ${L.H}\n` + (await invoke('layers')) }); cfg.only = 'glass gesture scroll size 1' }
  const data = cfg.run === 'soak' ? await soak(cfg) : cfg.run === 'blank' ? { blank: await blank(cfg) } : { runs: await suite(cfg) }
  await invoke('report', { data: { ...env, ...data } })
}
main().catch((e) => invoke('progress', { line: 'error ' + (e.stack || e) }))
