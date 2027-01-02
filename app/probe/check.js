const me = window.__TAURI_INTERNALS__.metadata.currentWindow.label
if (me === 'try' && window.SEREN_CHECK.run === 'stuck') {
  const real = window.fetch
  const headers = { 'Tauri-Response': 'error', 'Content-Type': 'application/json' }
  window.fetch = (url, ...a) =>
    String(url).includes('try_info')
      ? Promise.resolve(
          new Response(JSON.stringify({ code: 'not-found', message: 'cannot read the try-on data' }), { headers }),
        )
      : real(url, ...a)
}
if (['tidy', 'prefs', 'page'].includes(window.SEREN_CHECK.run)) {
  const real = window.fetch
  const headers = { 'Tauri-Response': 'ok', 'Content-Type': 'application/json' }
  window.fetch = (url, ...a) =>
    decodeURIComponent(String(url)).includes('plugin:dialog|open')
      ? Promise.resolve(new Response(JSON.stringify(window.answer), { headers }))
      : real(url, ...a)
}
window.addEventListener('DOMContentLoaded', async () => {
  const cfg = window.SEREN_CHECK
  const call = (c, a) => window.__TAURI_INTERNALS__.invoke(c, a)
  const say = (line) => call('say', { line })
  const wait = (ms) => new Promise((r) => setTimeout(r, ms))
  const $ = (s) => document.querySelector(s)
  const $$ = (s) => [...document.querySelectorAll(s)]
  const shot = async (name) => (await wait(350), call('snapshot', { out: `${cfg.out}/${name}.png` }))
  let bad = 0
  const ok = (what, yes, more = '') => {
    if (!yes) bad++
    return say(`${yes ? 'ok  ' : 'FAIL'} ${what} ${more}`)
  }
  const until = async (what, f, ms = 20000) => {
    const t = performance.now()
    while (!(await f())) {
      if (performance.now() - t > ms) throw new Error(`timed out waiting for: ${what}`)
      await wait(30)
    }
    return Math.round(performance.now() - t)
  }
  const wall = () => $('.wall')
  const point = (type, el, x, y, more = {}) =>
    el.dispatchEvent(
      new PointerEvent(type, {
        bubbles: true,
        cancelable: true,
        clientX: x,
        clientY: y,
        pointerId: 1,
        button: 0,
        ...more,
      }),
    )
  const middle = (el) => {
    const r = el.getBoundingClientRect()
    return [r.x + r.width / 2, r.y + r.height / 2]
  }
  const click = (x, y) => (point('pointerdown', wall(), x, y), point('pointerup', wall(), x, y))
  const ask = (el, x, y) =>
    el.dispatchEvent(
      new MouseEvent('contextmenu', { bubbles: true, cancelable: true, button: 2, clientX: x, clientY: y }),
    )
  const right = (el, [x, y] = middle(el)) => {
    for (const t of ['pointerdown', 'pointerup']) point(t, el, x, y, { button: 2 })
    ask(el, x, y)
  }
  const key = (k, more = {}) =>
    window.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...more }))
  /** In macOS WebKit, the key that ends an input method composition says it is not composing; only the code 229 tells. */
  const composed = (el, k) =>
    el.dispatchEvent(new KeyboardEvent('keydown', { key: k, keyCode: 229, bubbles: true, cancelable: true }))
  const type = (v) => {
    const i = $('.search input')
    i.value = v
    i.dispatchEvent(new Event('input', { bubbles: true }))
  }
  const zoom = async (v) => {
    const i = $('input[type=range]')
    i.value = v
    i.dispatchEvent(new Event('input', { bubbles: true }))
    await wait(500)
  }
  const seen = () =>
    $$('.tile').filter((t) => ((r) => r.bottom > 70 && r.top < innerHeight - 150)(t.getBoundingClientRect()))
  const errors = []
  window.addEventListener('error', (e) => errors.push(e.message))
  window.addEventListener('unhandledrejection', (e) => errors.push(String(e.reason?.message ?? e.reason)))
  const warn = console.warn
  console.warn = (...a) => (errors.push(a.map(String).join(' ').slice(0, 300)), warn(...a))
  // pointer capture only accepts a real mouse
  Element.prototype.setPointerCapture = () => {}

  const run = {
    async tour() {
      await until('first launch screen', () => $('.start h1'))
      await until('pictures on the desktop are taken in', () => $('.start h1').textContent.includes('已經在圖庫裡'))
      ok(
        'all three displays are drawn',
        $$('.stage .mini').length === 3 && $$('.stage .mini').every((m) => m.style.backgroundImage),
      )
      ok('no photo wall yet, so no scroll box', $('.view').hidden)
      await until('guessed where the wallpapers are', () => $$('.places b').length === 1)
      await shot('1-first-launch')

      call('add', { paths: [cfg.pics] })
      await until('reading pictures starts', () => $('.line')?.textContent.includes('正在讀取'))
      await wait(1200)
      ok(
        'browsing while reading',
        $$('.tile').length > 20,
        `${$$('.tile').length} on screen, ${$('.line .num').textContent}`,
      )
      ok('newest are on top', wall().scrollTop === 0)
      await shot('2-reading')
      ;[...$$('.console button.soft')].find((b) => b.textContent.trim() === '暫停').click()
      await wait(700)
      const n = $('.line .num').textContent
      await wait(700)
      ok('no more added while paused', n === $('.line .num').textContent, n)
      ;[...$$('.console button.soft')].find((b) => b.textContent.trim() === '繼續').click()
      const t = performance.now()
      await until('done reading', () => $('.sorter'), 60000)
      await say(
        `     the rest took ${((performance.now() - t) / 1000).toFixed(1)} s, ${$('.toast')?.textContent.trim()}`,
      )
      ok(
        'picture count is right',
        $('.line .num').textContent === `${cfg.total.toLocaleString()} 張`,
        $('.line .num').textContent,
      )

      await wait(500)
      ok(
        'all pictures load',
        seen().length > 10 && seen().every((i) => i.complete && i.naturalWidth),
        `${seen().length} pictures`,
      )
      wall().scrollTop = wall().scrollHeight * 0.45
      await wait(500)
      ok(
        'they load after scrolling too',
        seen().every((i) => i.complete && i.naturalWidth),
        `${seen().length} pictures`,
      )
      ok('search does not cover the traffic lights', $('.search').getBoundingClientRect().left > innerWidth / 2)
      await shot('3-library')

      const y0 = wall().scrollTop
      await call('fling', { x: innerWidth / 2, y: innerHeight / 2 - 40, peak: -3000, ms: 600 })
      await wait(200)
      ok('the trackpad scrolls', wall().scrollTop > y0 + 200, `scrolled ${Math.round(wall().scrollTop - y0)}`)
      const y1 = wall().scrollTop
      await call('fling', { x: innerWidth / 2, y: innerHeight - 30, peak: -3000, ms: 600 })
      await wait(200)
      ok(
        'scrolls with the pointer over the console too',
        wall().scrollTop > y1 + 200,
        `scrolled ${Math.round(wall().scrollTop - y1)}`,
      )

      const mid = document.elementFromPoint(innerWidth / 2, innerHeight / 2 - 40)?.id
      await zoom(0)
      const still = $(`#${mid}`)?.getBoundingClientRect()
      ok(
        'at the smallest size, what you were looking at stays on screen',
        still && still.top > 0 && still.bottom < innerHeight,
        `${seen().length} visible at once`,
      )
      await shot('4-smallest-size')
      await zoom(4)
      ok(
        'the largest size switches to sharp thumbnails',
        seen().every((i) => i.naturalHeight >= 320 || i.naturalHeight >= i.getBoundingClientRect().height * 0.9),
        `thumbnail height ${[...new Set(seen().map((i) => i.naturalHeight))]}`,
      )
      await shot('5-largest-size')
      await zoom(2)

      const tile = seen()[8]
      const [x, y] = middle(tile)
      point('pointermove', wall(), x, y)
      ok('hovering shows the file name', !$('.name').hidden && $('.name').textContent.includes('×'))
      click(x, y)
      await until('console switches to this picture', () => $('.console .main'))
      ok(
        'the selected picture is the clicked one',
        $('.sheet').getAttribute('aria-activedescendant') === tile.id && $('.console .line b').textContent === tile.alt,
        tile.alt,
      )
      $$('.minis .mini')[1].click()
      await until(
        'crop is worked out',
        () => $('.console .main').textContent.includes('Ultrawide') && /裁|糊/.test($('.console .line').textContent),
      )
      await shot('6-one-selected')
      const was = $$('.minis .mini')[1].style.backgroundImage
      key('Enter')
      await until('put up', () => $('.toast')?.textContent.includes('換好了'))
      await until('the small display follows', () => $$('.minis .mini')[1].style.backgroundImage !== was)
      await until('the picture is marked with its display', () => $$('.use').length > 0)
      await shot('7-put-up')
      $('.toast button').click()
      await until('undone', () => $$('.minis .mini')[1].style.backgroundImage === was)
      ok('putting up and undo', true)

      const p0 = $('.sheet').getAttribute('aria-activedescendant')
      key('ArrowDown')
      key('ArrowUp')
      key('ArrowRight')
      key('ArrowLeft')
      ok(
        'a round of arrow keys returns to the start',
        !!p0 && $('.sheet').getAttribute('aria-activedescendant') !== null,
      )
      for (let i = 0; i < 12; i++) key('ArrowDown')
      await wait(200)
      const r = $('.ring').getBoundingClientRect()
      ok(
        'moving down keeps the selection visible',
        r.top >= 59 && r.bottom <= innerHeight - 140,
        `${Math.round(r.top)} to ${Math.round(r.bottom)}`,
      )
      key('Escape')
      await wait(50)
      ok('Esc clears the selection', $('.ring').hidden)

      wall().scrollTop += 200
      await wait(300)
      const from = middle(seen()[5])
      const to = middle($$('.minis .mini')[2])
      const old = $$('.minis .mini')[2].style.backgroundImage
      point('pointerdown', wall(), ...from)
      point('pointermove', wall(), from[0] + 20, from[1] + 20)
      point('pointermove', wall(), to[0], to[1])
      await wait(250)
      ok(
        'dragging over a display previews it',
        $('.ghost') &&
          $$('.minis .mini')[2].classList.contains('on') &&
          $$('.minis .mini')[2].style.backgroundImage !== old,
      )
      await shot('8-drag-onto-display')
      point('pointerup', wall(), to[0], to[1])
      await until('releasing puts it up', () => $('.toast')?.textContent.includes('Portrait'))
      ok('the ghost is gone after release', (await wait(100), !$('.ghost')))

      const s = $('.strip').getBoundingClientRect()
      point('pointermove', $('.strip'), s.x + s.width * 0.8, s.y + 10)
      await wait(100)
      ok('hovering the color band shows pictures', !!$('.peek'))
      await shot('9-color-band')
      const top = wall().scrollTop
      point('pointerdown', $('.strip'), s.x + s.width * 0.9, s.y + 10)
      point('pointerup', $('.strip'), s.x + s.width * 0.9, s.y + 10)
      point('pointerleave', $('.strip'), 0, 0)
      await wait(400)
      ok('clicking the color band scrolls there', wall().scrollTop > top + 500)

      click(...middle(seen()[3]))
      const hung = async () => (await call('screens')).map((s) => s.hash).join()
      const were = await hung()
      $('.search input').focus()
      await until('search panel', () => $('.finder'))
      for (const k of ['Enter', 'Escape']) composed($('.search input'), k)
      await wait(100)
      ok('Enter and Esc for the input method keep search open', !!$('.finder'))
      $('.search input').focus()
      await until('search panel', () => $('.finder'))
      $('.search input').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
      await wait(600)
      ok('Enter in search only closes it, the wallpaper stays', !$('.finder') && (await hung()) === were)
      key('Escape')
      $('.search input').focus()
      await until('search panel', () => $('.finder'))
      $$('.hues button')[8].click()
      await until('only blue left', () => $('.finder .num').textContent !== `${cfg.total.toLocaleString()} 張`)
      const blue = $('.finder .num').textContent
      $$('.suits button')[1].click()
      await until('then add fits the ultrawide', () => $('.finder .num').textContent !== blue)
      ok(
        'more conditions, fewer pictures',
        parseInt($('.finder .num').textContent) < parseInt(blue),
        `${blue} → ${$('.finder .num').textContent}`,
      )
      ok('changing conditions goes back to the top', wall().scrollTop === 0)
      await shot('10-search')
      type('no such file name')
      await until('no results screen', () => $('.none'))
      await shot('11-no-results')
      $('.none button').click()
      await until(
        'clearing brings everything back',
        () => $('.finder .num').textContent === `${cfg.total.toLocaleString()} 張`,
      )
      point('pointerdown', $('.finder').previousElementSibling.previousElementSibling, 5, 5)
      await wait(100)
      ok('clicking outside closes it', !$('.finder'))

      $('.sorter').click()
      await wait(100)
      $$('.sorts button')[1].click()
      await wait(500)
      ok('sorted by hue', $('.sorter').textContent.includes('色相'))
      await shot('12-by-hue')
    },

    async speed() {
      await until('photo wall', () => $$('.tile').length > 20)
      const flat = async (name, size, peak) => {
        await zoom(size)
        wall().scrollTop = wall().scrollHeight * 0.3
        await wait(600)
        await call('track', { height: $('.sheet').offsetHeight })
        const dt = []
        let on = true
        let last = 0
        const tick = (t) => {
          if (last) dt.push(t - last)
          last = t
          if (on) requestAnimationFrame(tick)
        }
        requestAnimationFrame(tick)
        const a = { x: innerWidth / 2, y: innerHeight / 2 - 40, ms: 1500 }
        await call('fling', { ...a, peak: -peak })
        await call('fling', { ...a, peak })
        await call('fling', { ...a, peak: -peak })
        on = false
        const p = (await call('track', { height: null })).filter((s) => s[1] !== null)
        let moving = 0,
          stalls = 0,
          n = 0,
          worst = 0,
          held = 0
        for (let i = 3; i < p.length - 3; i++) {
          if (Math.abs(p[i - 1][1] - p[i - 3][1]) + Math.abs(p[i + 3][1] - p[i][1]) < 12) {
            n = held = 0
            continue
          }
          moving++
          if (Math.abs(p[i][1] - p[i - 1][1]) < 0.5) {
            if (++n === 2) stalls++
            held += p[i][0] - p[i - 1][0]
            worst = Math.max(worst, held)
          } else n = held = 0
        }
        dt.sort((x, y) => x - y)
        const late = seen().filter((i) => !i.complete).length
        ok(
          name,
          moving > 60 && stalls <= 2,
          `moving for ${moving} frames, ${stalls} clear stalls, longest ${(worst * 1000).toFixed(0)} ms; page frame ${dt[dt.length >> 1].toFixed(1)} ms, slowest ${dt.at(-1).toFixed(0)} ms; pictures not ready on stop: ${late}`,
        )
      }
      for (const [d, v] of [
        [0, 2800],
        [2, 7000],
        [4, 9000],
      ])
        await flat(`scrolling, size ${d + 1}`, d, v)
      const t = []
      for (const d of [0, 1, 2, 3, 4, 3, 2, 1, 0]) {
        const i = $('input[type=range]')
        i.value = d
        const a = performance.now()
        i.dispatchEvent(new Event('input', { bubbles: true }))
        await new Promise((r) => requestAnimationFrame(() => setTimeout(r)))
        t.push(performance.now() - a)
        await wait(300)
      }
      ok('changing size', Math.max(...t) < 100, `slowest ${Math.max(...t).toFixed(0)} ms`)
      await wait(1000)
      let frames = 0
      const raf = window.requestAnimationFrame
      window.requestAnimationFrame = (f) => (frames++, raf(f))
      await wait(1000)
      window.requestAnimationFrame = raf
      ok('idle draws nothing', frames === 0, `${frames} frames`)

      let from = performance.now()
      const { small } = await call('tidy')
      const asked = performance.now() - from
      $$('.nav button')[3].click()
      await until('tidy page', () => $('.desktop .seg'))
      from = performance.now()
      $$('.desktop .seg button')[1].click()
      await until('small pictures', () => $('.smalls img'))
      await new Promise((r) => requestAnimationFrame(() => setTimeout(r)))
      const drawn = performance.now() - from
      const gaps = []
      let last = 0
      let going = true
      const tick = (t) => {
        if (last) gaps.push(t - last)
        last = t
        if (going) requestAnimationFrame(tick)
      }
      requestAnimationFrame(tick)
      await call('fling', { x: innerWidth / 2, y: innerHeight / 2, ms: 1500, peak: -7000 })
      going = false
      const slow = gaps.filter((g) => g > 50).length
      ok(
        'tidy page with many small pictures',
        asked < 300 && drawn < 400 && slow <= 3 && $('.scroll').scrollTop > 1000,
        `${small.length} pictures, compare ${asked.toFixed(0)} ms, draw ${drawn.toFixed(0)} ms, scrolled ${Math.round($('.scroll').scrollTop)}, frames over 50 ms: ${slow}, slowest ${Math.max(...gaps).toFixed(0)} ms`,
      )
    },

    async stock() {
      await until('first launch screen', () => $('.start h1'))
      await call('add', { paths: ['pictures', 'downloads', 'external/wallpapers'].map((d) => `${cfg.out}/tidy/${d}`) })
      await until(
        'done reading',
        async () =>
          $('.sorter') && (await call('open')).folders.length === 3 && (await call('open')).tiles.length === cfg.total,
        60000,
      )
    },

    async tidy() {
      await until('photo wall', () => $$('.tile').length > 5)
      const button = (text, where = '.desktop button') =>
        $$(where).find((b) => b.offsetWidth && b.textContent.trim().startsWith(text))
      const press = async (text, where) => (
        await until(`button "${text}"`, () => button(text, where)),
        button(text, where).click()
      )
      const toast = (text) => until(`says "${text}"`, () => $('.toast')?.textContent.includes(text), 8000)
      const undo = async () => (
        $('.toast button').click(),
        await until('undo done', () => !$('.toast'), 8000),
        await wait(150)
      )
      const menu = (id) => call('plugin:event|emit', { event: 'menu', payload: id })
      const box = (el) => el.getBoundingClientRect()
      const tabs = () => $$('.desktop .seg button').map((b) => Number(b.textContent.match(/\d+/)[0]))
      const names = () => $$('.pairs .called').map((e) => e.textContent)
      const sum = () => Number($('.short b')?.textContent.match(/\d+/)[0])
      const count = async () => (await call('open')).tiles.length
      const all = await count()
      await until('knows how much there is to tidy', () => $('.nav small'))

      menu('tidy')
      await until('tidy page', () => names().length === 2)
      const start = tabs()
      ok(
        'tab and navigation counts match',
        String(start) === String([3, 12, 5]) && Number($('.nav small').textContent) === 20,
        start.join(', '),
      )
      ok(
        'library console is hidden',
        $$('.console').filter((c) => c.offsetWidth).length === 1 &&
          button('整理', '.nav button').classList.contains('on'),
      )
      const shots = () => $$('.shot button')
      const whole = () =>
        shots().every(
          (b) =>
            box(b).top > box($('.tools')).bottom &&
            box(b).bottom < box($('.called')).top &&
            box(b).left >= 20 &&
            box(b).right <= innerWidth - 20,
        ) && box($$('.pairs .main')[0]).bottom < box($('.short')).top
      const ratio = () =>
        Math.abs(box(shots()[0]).width / box(shots()[0]).height - box(shots()[1]).width / box(shots()[1]).height) < 0.02
      ok('both pictures are fully visible, nothing covers them', whole() && ratio())
      ok(
        'the larger one is on the left and suggested',
        shots()[0].classList.contains('on') &&
          shots()[0].textContent === '建議留這張' &&
          !shots()[1].textContent &&
          $$('.pairs b').length === 2,
        $$('.pairs .num')
          .map((e) => e.textContent)
          .join(' | '),
      )
      await wait(900)
      await shot('70-duplicates')

      while (!$('.tools').textContent.includes('3 個版本')) {
        key('ArrowLeft')
        await wait(60)
      }
      const before = sum()
      const [one, two] = names()
      key('ArrowRight')
      await until('on to the third version', () => names()[1] !== two)
      ok(
        'keep the right one and compare it with the third',
        names()[0] === two && sum() === before + 1,
        `${one}, ${two} → ${names().join(', ')}`,
      )
      menu('undo')
      await until('one step back', () => String(names()) === String([one, two]))
      ok('⌘Z undoes only the last step', sum() === before)
      key('ArrowLeft')
      await wait(60)
      key('ArrowLeft')
      await wait(60)
      ok('after three versions, two are picked out', sum() === before + 2)

      while (names().length) {
        key('ArrowLeft')
        await wait(60)
      }
      ok(
        'says so when everything is picked',
        $('.none').textContent.includes('都挑完了') && sum() === 4 && $$('.queue .done').length === 3,
      )
      await shot('71-all-picked')
      $$('.queue button')[1].click()
      await until('pick again', () => names().length === 2)
      const again = sum()
      key('ArrowDown')
      await toast('都留著')
      ok('keeping both, the group is not asked again', tabs()[0] === 2)
      await undo()
      ok('undo brings it back', tabs()[0] === 3 && names().length === 2 && sum() === again)
      while (names().length) {
        key('ArrowLeft')
        await wait(60)
      }
      ok('no files move while picking', (await count()) === all)

      await press(`把 ${sum()} 張移到垃圾桶…`)
      await until('asks first', () => $$('.going img').length === 4)
      await wait(400)
      await shot('72-before-trash')
      key('Escape')
      await until('closed', () => !$('.sure'))
      ok('esc keeps the files', (await count()) === all)
      await press('把 4 張移到垃圾桶…')
      await press('移到垃圾桶', '.sure button')
      await toast('4 張移到垃圾桶了')
      ok(
        'only the kept ones remain after trashing',
        (await count()) === all - 4 &&
          tabs()[0] === 0 &&
          $('.none').textContent.includes('沒有重複的圖') &&
          tabs()[1] < start[1],
      )
      await shot('73-trashed')
      await undo()
      ok(
        'undo brings back every picture',
        (await count()) === all && String(tabs()) === String(start) && names().length === 2,
      )

      await press('太小')
      await until('small pictures', () => $$('.smalls img').length === start[1])
      const small = (await call('tidy')).small
      const px = (await call('screens')).find(
        (s) => s.name === $('.tools .dim').textContent.match(/外框是(.+?)，/)[1],
      ).px
      const first = $('.smalls button')
      const tile = (await call('open')).tiles.find((t) => t.id === small[0].id)
      const [f, i] = [box(first.querySelector('.screen')), box(first.querySelector('img'))]
      ok(
        'frame and picture use the same scale',
        Math.abs(f.width / f.height - px[0] / px[1]) < 0.02 &&
          Math.abs(i.width / f.width - tile.w / px[0]) < 0.01 &&
          Math.abs(i.height / f.height - tile.h / px[1]) < 0.01,
        first.innerText.replace(/\n/g, ' | '),
      )
      ok('nothing selected, cannot trash', sum() === 0 && button('把 0 張').disabled)
      for (const n of [0, 2, 3]) $$('.smalls button')[n].click()
      await wait(100)
      $$('.smalls button')[2].click()
      await wait(100)
      ok(
        'click to reject, click again to keep',
        sum() === 2 && $$('.smalls .no').length === 2 && $$('.smalls .no .said').every((e) => e.textContent === '不要'),
      )
      await wait(500)
      await shot('74-small')
      await press('把 2 張移到垃圾桶…')
      await press('移到垃圾桶', '.sure button')
      await toast('2 張移到垃圾桶了')
      ok('two fewer small pictures', tabs()[1] <= start[1] - 2 && (await count()) === all - 2)
      await undo()
      ok('undo restores all, nothing stays selected', String(tabs()) === String(start) && sum() === 0)

      await press('找不到檔案')
      const rows = () => $$('.astray').map((r) => r.querySelector('.called').textContent)
      const of = (name) => $$('.astray').find((r) => r.textContent.includes(name))
      await until('lost files', () => rows().length === 3)
      ok(
        'an unplugged drive takes one row',
        of('wallpapers').textContent.includes('硬碟沒接上，3 張') &&
          of('gone1').textContent.includes('檔案已經不在這裡'),
        rows().join(', '),
      )
      await wait(400)
      await shot('75-lost')
      const buttonIn = (row, text) => [...row.querySelectorAll('button')].find((b) => b.textContent.startsWith(text))
      window.answer = `${cfg.out}/tidy/moved/gone2.jpg`
      buttonIn(of('gone1'), '重新').click()
      await toast('這不是原本那張圖')
      ok('the wrong file is not accepted', rows().length === 3)
      window.answer = `${cfg.out}/tidy/moved/gone1.jpg`
      buttonIn(of('gone1'), '重新').click()
      await toast('找回 2 張')
      ok('files moved together are found together', rows().length === 1 && (await count()) === all + 2)
      await undo()
      ok('undo makes them lost again', rows().length === 3 && (await count()) === all)
      window.answer = null
      buttonIn(of('gone1'), '重新').click()
      await wait(300)
      ok('cancel does nothing', rows().length === 3 && !$('.toast'))
      buttonIn(of('wallpapers'), '從圖庫移除').click()
      await toast('3 張從圖庫移除了')
      ok(
        'removes the whole folder',
        rows().length === 2 && (await call('open')).folders.length === 2 && (await count()) === all - 3,
      )
      await undo()
      await until('folder comes back', () => rows().length === 3)
      ok(
        'undo restores the folder and pictures',
        (await call('open')).folders.length === 3 &&
          (await count()) === all &&
          of('wallpapers').textContent.includes('硬碟沒接上，3 張'),
      )

      await call('size', { w: 780, h: 520 })
      await wait(600)
      for (const [text, q] of [
        ['重複', '.shot'],
        ['太小', '.smalls'],
        ['找不到', '.astray'],
      ]) {
        await press(text)
        await until(text, () => $(q))
        await wait(500)
        ok(
          `fits in the smallest window: ${text}`,
          ['.tools', '.short', '.bar'].every((q) => $(q).scrollWidth <= $(q).clientWidth) &&
            (text !== '重複' || whole()),
        )
        await shot(`76-smallest-${text}`)
      }
      await press('圖庫', '.nav button')
      key('ArrowLeft')
      await wait(200)
      ok('arrow keys return to the photo wall after leaving', $('.ring') && !$('.pairs'))
    },

    async look() {
      await until('opened', () => $('.start h1') || $$('.tile').length)
      if ($('.start h1')) {
        await call('add', { paths: [cfg.pics] })
        await until('done reading', () => $('.sorter'), 50000)
      }
      await until('photo wall', () => $$('.tile').length > 5)
      await zoom(2)
      wall().scrollTop = wall().scrollHeight * (cfg.at ?? 0.45)
      await wait(400)
      await shot(cfg.name)
      if (cfg.albums) {
        const press = (text) =>
          $$('button')
            .find((b) => b.offsetWidth && b.textContent.trim().startsWith(text))
            .click()
        press('合輯')
        await until('list', () => $$('.belt img').length > 5)
        await wait(400)
        await shot(`${cfg.name}-list`)
        $$('.belt')[1].click()
        await until('album page', () => $('.title') && seen().length)
        await wait(400)
        $$('.plan button')[3].click()
        await wait(300)
        await shot(`${cfg.name}-album`)
        press('圖庫')
        await wait(400)
        for (const n of [2, 4, 5, 7]) {
          const [x, y] = middle(seen()[n])
          point('pointerdown', wall(), x, y, { metaKey: true, ctrlKey: true })
          point('pointerup', wall(), x, y)
        }
        await wait(100)
        press('加入合輯')
        await shot(`${cfg.name}-add`)
        key('Escape')
        await wait(50)
        await call('size', { w: 780, h: 560 })
        await wait(500)
        await shot(`${cfg.name}-narrow-four-selected`)
        key('Escape')
        click(...middle(seen()[3]))
        await until('one selected', () => $('.console .main'))
        await wait(200)
        await shot(`${cfg.name}-narrow-one-selected`)
        const fits = [...$$('.bar > *'), ...$$('.console .line > *')].filter((e) => e.offsetWidth)
        ok(
          'nothing overflows at the narrowest',
          fits.every((e) => e.getBoundingClientRect().right <= innerWidth && e.getBoundingClientRect().left >= 0) &&
            $('.console .line').scrollWidth <= $('.console .line').clientWidth,
        )
        press('合輯')
        await until('list', () => $$('.belt').length > 1)
        $$('.belt')[1].click()
        await until('album page', () => $('.title') && seen().length)
        await shot(`${cfg.name}-narrow-album`)
        press('圖庫')
      }
      if (cfg.desk) {
        for (const text of ['桌面', '一張橫跨']) {
          $$('button')
            .find((b) => b.offsetWidth && b.textContent.trim() === text)
            .click()
          await wait(1200)
          await shot(`${cfg.name}-${text}`)
        }
        await call('size', { w: 780, h: 520 })
        await wait(500)
        ok(
          'fits in the smallest window',
          ['.tools', '.deck .line'].every((q) => $(q).scrollWidth <= $(q).clientWidth),
        )
        await shot(`${cfg.name}-smallest`)
      }
      if (cfg.tidy) {
        $$('.nav button')[3].click()
        await until('tidy page', () => $('.desktop .seg'))
        for (const text of ['重複', '太小', '找不到']) {
          $$('.desktop .seg button')
            .find((b) => b.textContent.startsWith(text))
            .click()
          await wait(1200)
          await shot(`${cfg.name}-${text}`)
        }
      }
      if (cfg.finder) {
        $('.search input').focus()
        await wait(300)
        await shot(`${cfg.name}-search`)
        key('Escape')
      }
      if (cfg.big) {
        Object.defineProperty(window, 'devicePixelRatio', { value: 2 })
        click(...middle(seen()[2]))
        key(' ')
        for (let i = 0; i < 5; i++) {
          await until(
            'big picture view',
            () => $('.photo img')?.complete && $$('.fact').every((f) => f.lastChild.textContent),
          )
          const ms = await until('sharp big picture', () => $('.photo .sharp.ready'), 5000).catch(() => null)
          await say(
            `     ${$('.side h1').textContent}: ${$('.fact').lastChild.textContent}, ${ms === null ? 'thumbnail only' : `waited ${ms} ms, height ${$('.photo .sharp').naturalHeight}`}`,
          )
          if (!i) await shot(`${cfg.name}-big-picture`)
          key('ArrowRight')
          await wait(50)
        }
      }
    },

    async detail() {
      await until('photo wall', () => $$('.tile').length > 20)
      await zoom(2)
      wall().scrollTop = wall().scrollHeight * 0.45
      await wait(400)
      const [one, two] = seen().map((t) => t.id)
      const [old, other] = [one, two].map((id) => $(`#${id}`).src.split('/').at(-2))
      const scan = (fresh, end) =>
        call('plugin:event|emit', {
          event: 'scan',
          payload: { asked: false, found: 1, done: 1, fresh, end, filled: null },
        })
      const all = (await call('open')).tiles
      await scan([{ ...all.find((t) => `t${t.id}` === one), hash: other }], null)
      await until('file content changed, so does the wall', () => $(`#${one}`).src.includes(other), 5000)
      await scan([], { done: {} })
      await until('changed back', () => $(`#${one}`).src.includes(old), 5000)
      ok('the wall follows a change in file content', old !== other)
      const tile = seen().find((t) => t.naturalWidth > t.naturalHeight * 1.5)
      click(...middle(tile))
      await until('console', () => $('.console .main'))
      const soft = $$('.console .soft').map((b) => b.textContent.trim())
      ok(
        'console has big picture view and try-on',
        soft.some((t) => t.startsWith('看大圖')) && soft.some((t) => t.startsWith('試看')),
        soft.join(', '),
      )
      key(' ')
      await until(
        'big picture view',
        () =>
          $('.photo img')?.complete &&
          $$('.fact').every((f) => f.lastChild.textContent) &&
          $$('.near button').length === 4,
      )
      ok('library console is hidden', $$('.console').filter((c) => c.offsetWidth).length === 1)
      await say(
        `     ${$$('.fact')
          .map((f) => f.textContent.trim())
          .join(' | ')}`,
      )
      const inside = () => {
        const [a, b] = [$('.frame').getBoundingClientRect(), $('.photo').getBoundingClientRect()]
        return a.left >= b.left - 1 && a.right <= b.right + 1 && a.top >= b.top - 1 && a.bottom <= b.bottom + 1
      }
      const left = () => $('.frame').getBoundingClientRect().left
      const edge = () => $('.photo').getBoundingClientRect().left
      for (const [n, a] of [
        [0, 1.6],
        [1, 3440 / 1440],
        [2, 1200 / 1920],
      ]) {
        $$('.choice')[n].click()
        await wait(60)
        const r = $('.frame').getBoundingClientRect()
        ok(
          `crop box matches the ratio of display ${n + 1}`,
          Math.abs(r.width / r.height / a - 1) < 0.01 && inside(),
          $('.frame').textContent.trim(),
        )
      }
      await shot('20-big-picture')

      const f = $('.frame')
      f.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))
      await wait(60)
      const x0 = left()
      const [x, y] = middle(f)
      point('pointerdown', f, x, y)
      point('pointermove', f, x - 60, y + 30)
      await wait(60)
      ok('the box follows the mouse', Math.abs(left() - (x0 - 60)) < 1.5)
      point('pointermove', f, x - 5000, y)
      await wait(60)
      ok('dragging too far stops at the edge', Math.abs(left() - edge()) < 1.5)
      point('pointerup', f, x - 5000, y)
      await shot('21-crop-dragged')
      const name = $('.side h1').textContent
      key('ArrowRight')
      await until('next picture', () => $('.side h1').textContent !== name && $$('.near button').length === 4)
      key('ArrowLeft')
      await until(
        'back to the previous picture',
        () => $('.side h1').textContent === name && $$('.near button').length === 4,
      )
      await wait(100)
      ok('the dragged position is remembered', Math.abs(left() - edge()) < 1.5)
      const used = $$('.fact')[3].textContent
      key('Enter')
      await until('put up', () => $('.toast')?.textContent.includes('Portrait'))
      await until('use count follows', () => $$('.fact')[3].textContent !== used)
      f.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))
      await wait(60)
      ok('double-click centers it again', Math.abs(left() - x0) < 1.5)

      const was = $('.sheet').getAttribute('aria-activedescendant')
      $$('.near button')[0].click()
      await until('switched to the similar picture', () => $('.side h1').textContent !== name)
      for (let i = 0; i < 40; i++) key('ArrowRight')
      await wait(300)
      key('Escape')
      await until('back to the photo wall', () => !$('.detail'))
      const now = $('.sheet').getAttribute('aria-activedescendant')
      const r = $(`#${now}`)?.getBoundingClientRect()
      ok('color band is still there', $('.strip').offsetWidth > 100 && $('.strip canvas').width > 100)
      ok('returns to the last picture viewed', now !== was && r && r.top > 50 && r.bottom < innerHeight - 130)
      key(' ')
      await until('opened again', () => $$('.swatches button').length > 2)
      $$('.swatches button')[0].click()
      await until('search by swatch', () => !$('.detail') && $('.token') && seen().length)
      ok('search by swatch', true, $('.token').textContent.trim())
      $('.token').click()
      await wait(400)
      const some = seen()[3]
      const [sx, sy] = middle(some)
      some.dispatchEvent(new MouseEvent('dblclick', { bubbles: true, clientX: sx, clientY: sy }))
      await until('double-click opens it too', () => $('.side h1') && some.alt.startsWith($('.side h1').textContent))
      $('.back').click()
      await until('the button goes back too', () => !$('.detail'))
    },

    async desk() {
      await until('photo wall', () => $$('.tile').length > 20)
      const home = wall().scrollTop
      const all = (await call('open')).tiles
      const names = ['Built-in Display', '34-inch Ultrawide', '24-inch Portrait']
      const now = () => call('screens')
      const hashes = async () => (await now()).map((s) => s.hash)
      const button = (text, where = '.desktop button') =>
        $$(where).find((b) => b.offsetWidth && b.textContent.trim().startsWith(text))
      const press = async (text, where) => (
        await until(`button "${text}"`, () => button(text, where)),
        button(text, where).click()
      )
      const toast = (text) => until(`says "${text}"`, () => $('.toast')?.textContent.includes(text), 5000)
      const undo = async () => (
        $('.toast button').click(),
        await until('undo done', () => !$('.toast'), 5000),
        await wait(150)
      )
      const line = () => $('.deck .line').textContent.trim()
      const tags = () => $$('.tag').map((t) => t.textContent)
      const box = (el) => el.getBoundingClientRect()
      const reel = () => $$('.reel button').filter((b) => box(b).right > 0 && box(b).left < innerWidth)
      const other = (n) => reel().filter((b) => !b.classList.contains('on'))[n]
      const hashOf = (el) => el.style.backgroundImage.split('/').at(-2)
      const drag = (el, x, y) => {
        const [a, b] = middle(el)
        point('pointerdown', el, a, b)
        point('pointermove', el, a + x, b + y)
        point('pointerup', el, a + x, b + y)
      }

      const some = all.filter((t) => t.w / t.h > 1.4 && t.w / t.h < 2)
      for (const n of [0, 1, 2]) await call('hang', { display: `${n + 1}`, image: some[n * 9 + 3].id })
      await call('configure', { settings: { ...(await call('settings')), gap: 16, follow_spaces: true } })
      call('plugin:event|emit', { event: 'desk', payload: null })
      await wait(700)
      const start = await hashes()
      call('plugin:event|emit', { event: 'menu', payload: 'desk' })
      await until('desktop page', () => $$('.stage .mini').length === 3 && reel().length > 3)
      await until('pictures loaded', () => $$('.stage .mini').every((m) => m.style.backgroundImage))
      ok(
        'all three displays show name and current picture',
        tags().every((t, n) => t === names[n] + some[n * 9 + 3].name),
        tags().join(', '),
      )
      ok(
        'library console is hidden',
        $$('.console').filter((c) => c.offsetWidth).length === 1 &&
          button('桌面', '.nav button').classList.contains('on'),
      )
      const inside = () =>
        [...$$('.stage .mini'), ...$$('.stage .tag')].every(
          (e) =>
            box(e).top > box($('.tools')).bottom &&
            box(e).bottom < box($('.deck')).top &&
            box(e).left >= 0 &&
            box(e).right <= innerWidth,
        )
      ok('displays and captions sit above the console', inside())
      await shot('60-desktop')

      $$('.stage .mini')[1].click()
      await until('ultrawide selected', () => line().includes('34-inch Ultrawide3440 × 1440'))
      ok(
        'only the selected one has a frame',
        $$('.stage .mini.on').length === 1 && $$('.stage .mini')[1].classList.contains('on'),
      )
      const at = $('.reel').scrollLeft
      const want = hashOf(other(2))
      other(2).click()
      await toast('34-inch Ultrawide換好了')
      ok(
        'clicking the filmstrip hangs it on the selected display only',
        String(await hashes()) === String([start[0], want, start[2]]) && $('.reel').scrollLeft === at,
      )
      ok('the filmstrip marks the current picture', hashOf($('.reel button.on')) === want)
      await undo()
      ok('undo', String(await hashes()) === String(start))
      const [one, two] = [other(1), other(3)]
      const last = hashOf(two)
      one.click()
      two.click()
      await toast('換好了')
      await wait(400)
      ok('two quick clicks keep the second one', (await hashes())[1] === last)

      const frame = () => box($('.deck .view')).left
      const f0 = frame()
      $('.reel').scrollLeft += 4000
      await wait(300)
      ok(
        'scrolling the filmstrip moves the box on the color band',
        Math.abs(frame() - f0) > 5 && reel().length > 3 && $$('.reel button').length < 60,
        `${$$('.reel button').length} near the view`,
      )
      const x0 = $('.reel').scrollLeft
      await call('fling', { x: innerWidth / 2, y: box($('.reel')).y + 40, peak: -2000, ms: 500 })
      await wait(200)
      ok(
        'vertical swipes scroll the filmstrip too',
        $('.reel').scrollLeft > x0 + 100,
        `scrolled ${Math.round($('.reel').scrollLeft - x0)}`,
      )
      const s = box($('.deck .strip'))
      point('pointerdown', $('.deck .strip'), s.x + s.width * 0.9, s.y + 10)
      point('pointerup', $('.deck .strip'), s.x + s.width * 0.9, s.y + 10)
      point('pointerleave', $('.deck .strip'), 0, 0)
      await wait(300)
      ok(
        'clicking the color band goes there',
        Math.abs(frame() + box($('.deck .view')).width / 2 - (s.x + s.width * 0.9)) < 12,
      )

      const each = await hashes()
      await press('全部同一張')
      await wait(500)
      ok(
        'switching tabs leaves the desktop alone',
        String(await hashes()) === String(each) && $$('.stage .mini.on').length === 3,
        line(),
      )
      const every = hashOf(other(1))
      other(1).click()
      await toast('三個螢幕都換好了')
      ok(
        'all three displays change together',
        (await hashes()).every((h) => h === every),
      )
      await wait(200)
      await shot('61-same-on-all')
      await undo()
      ok('one undo brings all three back', String(await hashes()) === String(each))

      await press('一張橫跨')
      await until('preview', () => $$('.spread .mini').length === 3)
      await wait(400)
      ok('switching to span still leaves the desktop alone', String(await hashes()) === String(each))
      const lines = () =>
        $$('.spread .mini').every((m) => {
          const [r, g] = [box(m), box($('.shade'))]
          const [w, h] = m.style.backgroundSize.split(' ').map((v, k) => (parseFloat(v) / 100) * [r.width, r.height][k])
          const [x, y] = m.style.backgroundPosition
            .split(' ')
            .map((v, k) => (parseFloat(v) / 100) * [r.width - w, r.height - h][k])
          return [w - g.width, h - g.height, r.x + x - g.x, r.y + y - g.y].every((d) => Math.abs(d) < 1.5)
        })
      ok('the picture in each display lines up with the whole behind it', lines(), line())
      ok(
        'the whole picture is visible',
        ((g, r) => g.left >= r.left - 1 && g.right <= r.right + 1 && g.top >= r.top - 1 && g.bottom <= r.bottom + 1)(
          box($('.shade')),
          box($('.room')),
        ),
      )
      await shot('62-span')
      const count = () => $('.reel > div').offsetWidth
      const long = count()
      await press('只看夠寬的')
      await wait(300)
      ok('wide enough only', count() < long && $('.deck .soft.on'), `${long} → ${count()}`)
      if (other(1)) other(1).click()
      await wait(500)
      await shot('63-wide-only')
      await press('只看夠寬的')
      await wait(200)
      const tall = reel().find((b) => box(b).width / box(b).height > 1.4 && box(b).width / box(b).height < 1.9)
      tall.click()
      await until('preview another picture', () => $('.shade').style.backgroundImage.includes(hashOf(tall)))
      await wait(100)
      const y0 = box($('.spread')).top
      drag($('.spread'), 0, -25)
      await wait(100)
      ok('after dragging, the pictures still line up', Math.abs(box($('.spread')).top - (y0 - 25)) < 1.5 && lines())
      ok('desktop unchanged before the button is pressed', String(await hashes()) === String(each))
      const id = all.find((t) => t.hash === hashOf(tall)).id
      await press('橫跨三個螢幕')
      await toast('三個螢幕接成一張了')
      let on = await now()
      ok(
        'all three displays show part of this picture',
        on.every((s) => s.span && s.image === id) && on[0].focus.y < 0.5,
      )
      await shot('64-span-hung')
      await undo()
      on = await now()
      ok(
        'undo restores wallpapers and crop position',
        String(await hashes()) === String(each) && !on.some((s) => s.image === id && s.focus.y !== 0.5),
      )
      ok('the preview keeps the dragged position', Math.abs(box($('.spread')).top - (y0 - 25)) < 1.5)
      await press('橫跨三個螢幕')
      await toast('三個螢幕接成一張了')
      on = await now()
      const far = on[1].real.x
      const slide = $('.tools input[type=range]')
      slide.value = 40
      slide.dispatchEvent(new Event('input', { bubbles: true }))
      slide.dispatchEvent(new Event('change', { bubbles: true }))
      await until('gap grew', async () => Math.abs((await now())[1].real.x - far - 24) < 0.01)
      await wait(200)
      ok('the preview follows the gap', lines() && $('.tools').textContent.includes('40 公釐'))
      await press('各掛各的')
      await wait(200)
      ok('caption says it spans', tags().every((t) => t.endsWith('，橫跨三個螢幕')) && !button('調整裁切'), tags()[0])
      await shot('65-desktop-after-span')
      $$('.stage .mini')[2].click()
      await wait(50)
      other(2).click()
      await toast('24-inch Portrait換好了')
      ok(
        'replacing one leaves the other two joined',
        tags().filter((t) => t.endsWith('，橫跨兩個螢幕')).length === 2,
        tags().join(', '),
      )

      const album = await call('album_new', { images: some.slice(40, 46).map((t) => t.id), display: '2' })
      call('plugin:event|emit', { event: 'desk', payload: null })
      $$('.stage .mini')[1].click()
      await until('next picture button', () => button('換下一張'))
      const was = await hashes()
      ok(
        'shows the album and how often it changes',
        tags()[1].includes('合輯「') && tags()[1].endsWith('，每天早上換一張'),
        tags()[1],
      )
      await shot('66-album-hung')
      await press('換下一張')
      await toast('換了下一張')
      on = await now()
      ok(
        'only this display changes, rotation goes on',
        on[1].album === album && on[1].hash !== was[1] && on[0].hash === was[0] && on[2].hash === was[2],
      )

      await press('調整裁切')
      await until('big picture view', () => $('.photo img')?.complete && $('.side h1') && $('.frame'))
      ok(
        'the back button says desktop',
        $('.back').textContent === '桌面' && $('.frame').textContent.startsWith('34-inch Ultrawide'),
        $('.frame').textContent,
      )
      drag($('.frame'), 0, -4000)
      await until('desktop follows the crop', async () => (await now())[1].focus.y < 0.5)
      on = await now()
      ok('rotation goes on after cropping', on[1].album === album)
      const kept = await hashes()
      key('Escape')
      await until('back to the desktop page', () => !$('.detail') && $('.desktop'))
      key('Enter')
      key('Backspace')
      key(' ')
      await wait(400)
      ok('keys do not touch the wallpaper after returning', String(await hashes()) === String(kept) && !$('.detail'))
      await call('album_delete', { album })

      await press('套用到所有空間')
      await until('menu', () => $$('.options button').length === 2)
      await shot('67-spaces')
      await press('套用到目前的空間')
      await until('setting changed', async () => !(await call('settings')).follow_spaces && button('套用到目前的空間'))
      ok('closes after choosing', !$('.options'))

      await call('size', { w: 780, h: 520 })
      await wait(600)
      ok(
        'fits in the smallest window',
        inside() &&
          $('.tools').scrollWidth <= $('.tools').clientWidth &&
          $('.deck .line').scrollWidth <= $('.deck .line').clientWidth,
      )
      ok(
        'labels under the color band stay inside the window',
        $$('.deck .mark span').every((m) => box(m).left >= 0 && box(m).right <= innerWidth),
        $$('.deck .mark')
          .map((m) => m.textContent)
          .join(' | '),
      )
      await shot('68-smallest')
      await press('一張橫跨')
      await until('preview', () => $$('.spread .mini').length === 3)
      await wait(400)
      ok(
        'span is visible in the smallest window',
        lines() &&
          $('.tools').scrollWidth <= $('.tools').clientWidth &&
          $('.deck .line').scrollWidth <= $('.deck .line').clientWidth,
      )
      await shot('69-smallest-span')
      await call('size', { w: 1296, h: 776 })
      await call('configure', { settings: { ...(await call('settings')), gap: 16, follow_spaces: true } })
      await press('圖庫', '.nav button')
      await wait(300)
      ok('the library stays where you were', Math.abs(wall().scrollTop - home) < 2)
    },

    async prefs() {
      const rows = () => $$('.groups section:first-of-type > .row').map((r) => r.textContent.trim())
      const row = (name) =>
        $$('.groups section > .row').find((r) => r.querySelector('.cut').textContent.trim().endsWith(name))
      const windows = async () => Object.fromEntries(await call('windows'))
      const said = (text) => until(text, () => $('.toast')?.textContent.includes(text))
      if (me === 'settings') {
        await until('two folders', () => rows().length === 3 && row('downloads').textContent.includes('5 張'))
        await until('window opened', async () => (await windows()).settings)
        ok(
          'folders, counts, four groups of settings',
          row('wallpapers').textContent.includes('6 張') && $$('.groups h2').length === 4 && $$('.switch').length === 4,
          rows().join(' | '),
        )
        ok(
          'all visible without scrolling',
          $('.prefs').scrollHeight <= $('.prefs').clientHeight + 1,
          `${$('.prefs').scrollHeight} / ${$('.prefs').clientHeight}`,
        )
        await wait(300)
        ok('no button is focused on open', !$('button:focus'))
        await shot('80-settings')

        row('downloads').querySelector('.pick').click()
        await until('width menu', () => $$('.menu button').length === 4)
        await shot('81-width')
        $$('.menu button')[2].click()
        await said('3 張圖從圖庫拿掉了')
        ok(
          'takes only wide enough pictures',
          row('downloads').textContent.includes('2 張，只收寬度 2,560 以上的圖'),
          row('downloads').textContent.trim(),
        )
        await wait(1200)
        ok('⌘Z can be pressed', await call('press', { top: '編輯', item: '復原' }))
        await until(
          'undone in this window',
          () => !$('.toast') && row('downloads').textContent.includes('5 張，有新圖就加進來'),
          3000,
        )
        ok('⌘Z in the settings window undoes the setting', true)
        await wait(1200)

        row('downloads').querySelector('.soft').click()
        await said('移除了「downloads」，5 張圖')
        ok('folder removed', rows().length === 2)
        await shot('82-removed')
        await wait(1200)
        $('.toast button').click()
        await until('put back', () => rows().length === 3 && row('downloads').textContent.includes('5 張'))
        ok('removal can be undone', true)
        await wait(1200)

        window.answer = [`${cfg.out}/prefs/new`]
        row('加入其他資料夾').querySelector('.soft').click()
        await said('加了 2 張')
        ok(
          'adds a folder from here',
          rows().length === 4 && row('new').textContent.includes('2 張'),
          rows().join(' | '),
        )
        await wait(1200)

        const flip = async (name, look) => {
          const s = row(name).querySelector('.switch')
          const was = s.getAttribute('aria-checked')
          s.click()
          await until(
            `${name} flips`,
            async () => s.getAttribute('aria-checked') !== was && String(await look()) !== was,
          )
        }
        const set = (k) => async () => (await call('settings'))[k]
        for (const n of [1, 2]) {
          await flip('用電池時暫停輪播和影片', set('battery_pause'))
          await flip('切換空間時補上同一張', set('follow_spaces'))
          await wait(1500)
          if (n === 1) await shot('83-switched-off')
        }
        ok('both switches save both ways', true)
        ok('start at login is off at first', (await call('login_on')) === false)
        await flip('登入時啟動', () => call('login_on'))
        ok('start at login turns on', (await call('login_on')) === true)
        await shot('84-start-at-login')
        return void call('plugin:window|close', { label: 'settings' })
      }
      await until('first launch screen', () => $('.start h1'))
      await call('add', { paths: ['wallpapers', 'downloads'].map((d) => `${cfg.out}/prefs/${d}`), goal: null })
      const n = (more) =>
        until(`${cfg.total + more} pictures`, () => $('.console .line .num')?.textContent === `${cfg.total + more} 張`)
      await until('photo wall', () => $('.sorter'))
      await n(0)
      ok('the menu has settings', await call('press', { top: 'Seren', item: '設定…' }))
      call('prefs')
      await call('prefs')
      await until('settings window', async () => (await windows()).settings)
      ok('opening three times gives only one', Object.keys(await windows()).length === 2)
      await n(-3)
      ok('the main window drops three pictures too', true)
      await n(0)
      await n(-5)
      await n(0)
      ok('the main window follows removal and undo', true)
      await n(2)
      $$('.nav button')[2].click()
      await until('desktop page', () => $('.tools .soft')?.textContent.includes('所有空間'))
      await until('desktop page option follows', () => $('.tools .soft').textContent.includes('目前的空間'))
      ok('desktop page option follows', true)
      await until('settings window closed', async () => !('settings' in (await windows())))
      ok('closing settings keeps the main window', (await windows()).main)
    },

    async tray() {
      const windows = async () => Object.fromEntries(await call('windows'))
      const open = async () => !!(await windows()).tray
      const hung = async (n) => (await call('screens'))[n]
      const button = (text) => $$('.tray button').find((b) => b.textContent.includes(text))
      const says = (text) => $('.tray > .cut + .cut')?.textContent.includes(text)
      if (me === 'tray') {
        await until('popover opened', open)
        await until('drawn', () => $$('.tray .mini').length === 3)
        await wait(400)
        const r = $('.tray')
        ok(
          'everything just fits',
          r.scrollHeight <= r.clientHeight && r.scrollWidth <= r.clientWidth,
          `${r.scrollHeight} / ${r.clientHeight}`,
        )
        ok(
          'no button is focused, the keyboard is in this window',
          !$('button:focus') && (await call('plugin:window|is_focused', { label: 'tray' })),
        )
        ok(
          'a display without an album cannot skip to the next',
          button('換下一張').disabled && button('暫停').disabled && button('別再出現').disabled,
        )
        await shot('90-no-album')
        $$('.tray .mini')[1].click()
        await until('names the album', () => says('合輯「on repeat」，'))
        ok('display with an album', $('.tray > b').textContent === '34-inch Ultrawide' && !button('換下一張').disabled)
        await shot('91-menu-bar')

        const was = (await hung(1)).hash
        button('換下一張').click()
        await until('picture changed', async () => (await hung(1)).hash !== was)
        await until('name follows', () => says($('.tray > .cut + .cut').title))
        ok('next picture', (await hung(0)).hash !== (await hung(1)).hash)
        await wait(400)
        button('暫停').click()
        await until('paused', () => says('已暫停') && button('繼續'))
        ok('pause', (await call('settings')).paused)
        await shot('92-paused')
        await wait(1500)
        button('繼續').click()
        await until('resumed', () => !says('已暫停') && button('暫停'))
        ok('resume', !(await call('settings')).paused)

        await wait(400)
        const bad = await hung(1)
        button('別再出現').click()
        await until('undo button', () => button('復原，讓「'))
        ok(
          'never show again replaces it at once',
          (await hung(1)).image !== bad.image && (await call('detail', { image: bad.image })).banned,
        )
        await shot('93-never-again')
        await wait(400)
        button('復原，讓「').click()
        await until('changed back', async () => (await hung(1)).image === bad.image && button('這張以後'))
        ok('can be undone at once', !(await call('detail', { image: bad.image })).banned)
        await wait(400)
        button('別再出現').click()
        await until('one more', () => button('復原，讓「'))
        const other = await call('album_new', { images: [bad.image], display: null })
        const now = (await hung(1)).image
        button('復原，讓「').click()
        await until('allowed again', () => button('這張以後'))
        const kept = (await call('album_all')).some((a) => a.id === other)
        ok(
          'after other actions, undo only allows it again',
          kept && (await hung(1)).image === now && !(await call('detail', { image: bad.image })).banned,
        )
        await call('album_delete', { album: other })
        await wait(400)
        button('別再出現').click()
        await until('pressed once more', () => button('復原，讓「'))
        key('Escape')
        await until('Esc closes it', async () => !(await open()))
        ok('Esc closes it', true)

        await until('opened again', open)
        await wait(300)
        ok('on reopening, the earlier undo is gone', !button('復原') && button('這張以後'))
        await until('icon click closes it', async () => !(await open()))
        await until('opened a third time', open)
        await wait(400)
        button('在圖庫裡看這張').click()
        await until('closes itself', async () => !(await open()))
        ok('going to the library closes the popover', true)
        await until('opened one last time', open)
        await wait(400)
        return button('結束 Seren').click()
      }
      await until('photo wall', () => $$('.tile').length > 20)
      for (const a of await call('album_all')) await call('album_delete', { album: a.id })
      const { tiles } = await call('open')
      const some = tiles
        .filter((_, k) => k % 150 === 20)
        .slice(0, 6)
        .map((t) => t.id)
      const [first] = await call('screens')
      await call('hang', { display: first.id, image: tiles[7].id })
      const album = await call('album_new', { images: some, display: '2' })
      await call('album_name', { album, name: 'on repeat' })
      call('plugin:event|emit', { event: 'desk', payload: null })

      const before = await call('stance')
      const at = await call('poke')
      ok('the menu bar has an icon', !!at, JSON.stringify(at))
      await until('popover opened', open)
      await wait(300)
      const after = await call('stance')
      ok(
        'opening the popover does not take focus from other apps',
        after.front === before.front && after.active === before.active,
        JSON.stringify([before, after]),
      )
      const { x, y } = await call('plugin:window|outer_position', { label: 'tray' })
      const k = await call('plugin:window|scale_factor', { label: 'tray' })
      ok(
        'right below the icon',
        y / k >= at[1] + at[3] && y / k < at[1] + at[3] + 20 && x / k < at[0] + at[2] && x / k + 352 > at[0],
        JSON.stringify([x / k, y / k, at]),
      )

      $$('.nav button')[2].click()
      await until('desktop page', () => $('.tools'))
      const third = () => $$('.stage .tag')[1]?.textContent ?? ''
      await until('main window knows it is paused', () => third().includes('已暫停'))
      await until('main window knows it resumed', () => third().includes('每天早上換一張'))
      ok('the main window follows pause and resume', true)
      await until('closed', async () => !(await open()), 30000)
      await wait(600)
      await call('poke')
      await until('opened again', open)
      await wait(900)
      await call('poke')
      await wait(700)
      ok('clicking the icon again closes it', !(await open()))
      const banned = []
      for (const id of some) if ((await call('detail', { image: id })).banned) banned.push(id)
      ok('only one picture is never shown again', banned.length === 1)
      $$('.nav button')[0].click()
      await until('library', () => $('.search input'))
      type('nothing like this')
      await until('filtered down to nothing', () => !seen().length)
      await call('poke')
      await until('shown in the library', () => $('.nav .on').textContent.includes('圖庫') && !$('.ring').hidden)
      const shown = (await hung(1)).image
      await until('scrolled to that picture', () =>
        ((r) => r.top > 60 && r.bottom < innerHeight - 140)($('.ring').getBoundingClientRect()),
      )
      ok(
        'the desktop picture is selected and visible',
        $('.sheet').getAttribute('aria-activedescendant') === `t${shown}`,
      )
      await shot('94-see-in-library')
      ok('the main window came to the front', (await call('stance')).active)

      call('plugin:event|emit', { event: 'see', payload: banned[0] })
      await until(
        'the never-again picture is selected',
        () => $('.sheet').getAttribute('aria-activedescendant') === `t${banned[0]}`,
      )
      key(' ')
      await until('big picture view says it will not appear', () =>
        $$('.side .fact').some((f) => f.textContent.includes('不會出現')),
      )
      await shot('95-will-not-appear')
      $('.side .pick').click()
      await until('restored', () => !$('.side .pick'))
      ok('can be allowed again from the big picture view', !(await call('detail', { image: banned[0] })).banned)
      key('Escape')
      await until('undo is offered', () => $('.toast button'))
      call('plugin:event|emit', { event: 'shelf', payload: 'tray' })
      await until('undo offer removed', () => !$('.toast button'), 2000)
      ok('no undo offer after another window changed things', true)

      const scan = (found, end) =>
        call('plugin:event|emit', {
          event: 'scan',
          payload: { asked: true, found, done: 0, fresh: [], end, filled: null },
        })
      scan(3, null)
      await until('only new arrivals shown while importing', () => !seen().length)
      call('plugin:event|emit', { event: 'see', payload: banned[0] })
      await until(
        'that picture is visible',
        () =>
          !$('.ring').hidden && ((r) => r.top > 60 && r.bottom < innerHeight - 140)($('.ring').getBoundingClientRect()),
      )
      ok(
        'it can be seen in the library in mid-import',
        $('.sheet').getAttribute('aria-activedescendant') === `t${banned[0]}`,
      )
      scan(3, {
        done: {
          added: 0,
          updated: 0,
          moved: 0,
          narrow: 0,
          failed: 0,
          in_cloud: 0,
          missing: 0,
          offline: [],
          unreadable: [],
          stopped: true,
        },
      })
      await wait(600)

      const is = (what, label) => call(`plugin:window|is_${what}`, { label })
      call('plugin:event|emit', { event: 'menu', payload: 'try' })
      await until('try-on panel', async () => (await windows()).try && !(await is('visible', 'main')))
      await wait(500)
      await call('poke')
      await wait(700)
      ok('clicking the icon during try-on returns to its panel', !(await open()) && (await is('focused', 'try')))
      await call('plugin:window|close', { label: 'try' })
      await until('main window is back', () => is('visible', 'main'))
      ok('no errors in the page', !errors.length, errors.join('; '))
      await wait(600)
      await call('poke')
      await wait(8000)
      ok('quitting from the popover ends the app', false)
    },

    async quiet() {
      const windows = async () => Object.fromEntries(await call('windows'))
      if (me === 'tray') {
        await until('popover opened', async () => (await windows()).tray)
        await wait(1200)
        return void $$('.tray button')
          .find((b) => b.textContent.includes('打開 Seren'))
          .click()
      }
      if (me === 'settings') {
        await until('missing folder', () => $('.groups .bad'))
        const row = $('.groups .bad').closest('.row').textContent.trim()
        ok('a missing folder is marked', row.includes('downloads') && row.includes('5 張，現在找不到'), row)
        ok('start at login is still on', $('.switch').getAttribute('aria-checked') === 'true')
        await shot('85-missing-folder')
        return void call('plugin:window|close', { label: 'settings' })
      }
      await until('photo wall', () => $('.sorter'))
      await wait(1500)
      ok('opened at login: no window and nothing in the Dock', !(await windows()).main && !(await call('stance')).dock)
      const before = await call('stance')
      await call('poke')
      await until('popover opened', async () => (await windows()).tray)
      await wait(300)
      const after = await call('stance')
      ok('clicking the popover does not activate the whole app', after.still)
      ok(
        'another app stays in front when the popover opens',
        !before.active && !after.active && !after.dock && after.front === before.front,
        JSON.stringify([before, after]),
      )
      await until('opened from the menu bar', async () => (await windows()).main)
      await wait(500)
      const s = await call('stance')
      ok('once opened it is in the Dock and the menu is ours', s.dock && s.active && s.bar, JSON.stringify(s))
      await call('plugin:window|close', { label: 'main' })
      await until('window closed', async () => !(await windows()).main)
      call('reopen')
      await until('Dock icon click shows it', async () => (await windows()).main)
      ok('clicking the Dock icon shows it', true)
      await wait(500)
      await call('press', { top: 'Seren', item: '設定…' })
      await until('settings window', async () => (await windows()).settings)
      await until('settings window closed', async () => !('settings' in (await windows())))
    },

    async menu() {
      const windows = async () => Object.fromEntries(await call('windows'))
      if (me === 'tray') {
        await until('popover shows the keys', () => $$('.tray .menu button').some((b) => b.textContent.includes('⌥⌘S')))
        await shot('106-popover-keys')
        ok('the popover shows the keys that open Seren', true)
        return void call('plugin:window|close', { label: 'tray' })
      }
      await until('first launch screen', () => $('.start h1'))
      call('add', { paths: [`${cfg.out}/menu`] })
      await until('library', () => $('.sorter') && $$('.tile').length === cfg.total)
      const items = () => $$('.context button span').map((s) => s.textContent)
      const item = (text) => $$('.context button').find((b) => b.textContent.includes(text))
      const hung = async () => (await call('screens')).map((s) => s.image)
      const says = (text) => until(text, () => $('.toast')?.textContent.includes(text))
      const count = () => $$('.tile').length
      const id = (tile) => Number(tile.id.slice(1))
      const picked = () => $('.sheet').getAttribute('aria-activedescendant')
      const back = async () => {
        await call('chord', { key: 'z', code: 6 })
        await until('undone', () => count() === cfg.total && !$('.toast'))
      }

      const tile = $$('.tile')[2]
      right(tile)
      await until('menu', () => $('.context'))
      ok(
        'right-clicking a picture selects it and lists what can be done',
        picked() === tile.id &&
          items().join() ===
            '看大圖,在真的桌面上試看,掛到Built-in Display,掛到34-inch Ultrawide,掛到24-inch Portrait,掛到每一個螢幕,加入合輯…,在 Finder 中顯示,拷貝圖片,移到垃圾桶',
        items().join(),
      )
      await shot('100-menu')
      const cuts = $$('.context .cut').filter((s) => s.scrollWidth > s.clientWidth)
      ok('no item is cut off', !cuts.length, cuts.map((s) => s.textContent).join())
      // Another app may have come to the front meanwhile, and only the front window shows a focus
      await call('plugin:window|set_focus', { label: 'main' })
      await until('window in front', () => document.hasFocus())
      for (const k of ['ArrowDown', 'ArrowDown', 'ArrowUp'])
        document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true }))
      const color = (b) => getComputedStyle(b).backgroundColor
      const [top, ...rest] = $$('.context button')
      ok(
        'arrow keys walk the menu, and it shows where they are',
        document.activeElement === top && color(top) !== color(rest.find((b) => !b.matches(':hover'))),
        `${[top, ...rest].map(color)}`,
      )
      key('Escape')
      await until('menu closed', () => !$('.context'))
      ok('Esc closes only the menu', picked() === tile.id)

      // The event may well come from where the pointer happens to rest
      const other = middle($$('.tile')[5])
      point('pointermove', wall(), ...other)
      key('F10', { shiftKey: true })
      ask(wall(), ...other)
      await until('menu', () => $('.context'))
      ok('asked for by the keyboard, the menu is about the selected picture', picked() === tile.id)
      await call('chord', { key: 'f', code: 3 })
      await until('search', () => $('.finder'))
      ok('searching closes the menu', !$('.context'))
      $('.search input').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
      await until('search closed', () => !$('.finder'))
      key('Escape')
      await until('nothing selected', () => !picked())
      key('F10', { shiftKey: true })
      ask(wall(), ...other)
      await wait(100)
      ok('and with nothing selected there is no menu', !$('.context') && !picked())
      point('pointerdown', $$('.tile')[5], ...other, { button: 2 })
      key('Shift', { shiftKey: true })
      point('pointerup', $$('.tile')[5], ...other, { button: 2 })
      ask($$('.tile')[5], ...other)
      await until('menu', () => $('.context'))
      ok('a key pressed while the right button is down changes nothing', picked() === $$('.tile')[5].id)
      key('Escape')
      await until('menu closed', () => !$('.context'))

      right(tile)
      await until('menu', () => $('.context'))
      item('Ultrawide').click()
      await says('34-inch Ultrawide換好了')
      ok('a menu item hangs it on that display', (await hung())[1] === id(tile) && !$('.context'))
      key('Enter', { shiftKey: true })
      await says('三個螢幕都換好了')
      ok(
        'Shift+Enter hangs it on every display',
        (await hung()).every((i) => i === id(tile)),
      )
      $('.toast button').click()
      await until('undone', async () => !(await hung()).every((i) => i === id(tile)))

      const last = $$('.tile').at(-1)
      right(wall(), [innerWidth - 4, innerHeight - 4])
      await wait(100)
      ok('right-clicking where there is no picture opens nothing', !$('.context'))
      await call('size', { w: 780, h: 520 })
      await wait(500)
      const edge = last.getBoundingClientRect()
      const corner = [edge.right - 3, Math.min(edge.bottom, innerHeight) - 3]
      right(last, corner)
      await until('menu', () => $('.context'))
      const r = $('.context').getBoundingClientRect()
      ok(
        'the menu stays inside the smallest window',
        r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight,
        `${[r.left, r.top, r.right, r.bottom].map(Math.round)} in ${innerWidth} x ${innerHeight}`,
      )
      ok(
        'and had no room where it was asked for',
        corner[0] + r.width > innerWidth || corner[1] + r.height > innerHeight,
      )
      point('pointerdown', $('.context').previousElementSibling, 5, 5)
      await until('closed by clicking elsewhere', () => !$('.context'))
      await call('size', { w: 1296, h: 776 })
      await wait(500)

      const [a, b] = $$('.tile')
      const [ida, idb] = [a.id, b.id]
      click(...middle(a))
      point('pointerdown', wall(), ...middle(b), { metaKey: true })
      point('pointerup', wall(), ...middle(b), { metaKey: true })
      await until('two selected', () => $('.console').textContent.includes('已選 2 張'))
      await shot('101-two-selected')
      await call('size', { w: 780, h: 520 })
      await wait(500)
      const words = $('.console .line .grow')
      ok(
        'the count and every button fit in the smallest window',
        words.scrollWidth <= words.clientWidth &&
          $$('.console .line button').every((b) => b.getBoundingClientRect().right <= innerWidth - 20),
        `${words.scrollWidth} / ${words.clientWidth}`,
      )
      await shot('101-two-selected-smallest')
      await call('size', { w: 1296, h: 776 })
      await wait(500)
      right(b)
      await until('menu', () => $('.context'))
      ok(
        'right-clicking one of several keeps them all',
        items().join() === '在Built-in Display輪播這 2 張,加入合輯…,把 2 張移到垃圾桶',
        items().join(),
      )
      await shot('102-menu-of-two')
      item('垃圾桶').click()
      await says('2 張移到垃圾桶了')
      await until('gone from the wall', () => count() === cfg.total - 2)
      ok('both are gone, the others stay', !$(`#${ida}`) && !$(`#${idb}`))
      await shot('103-trashed')
      await back()
      ok('undo brings both back', !!$(`#${ida}`) && !!$(`#${idb}`))

      click(...middle($$('.tile')[3]))
      await until('selected', () => picked() === $$('.tile')[3].id)
      await call('chord', { key: 'c', code: 8 })
      await says('圖片拷貝好了')
      ok('⌘C reaches the page before the menu bar', true)
      await until('message gone', () => !$('.toast'))
      $('.search input').focus()
      type('x')
      for (const [k, code] of [
        ['c', 8],
        ['\u007f', 51],
      ])
        await call('chord', { key: k, code })
      await wait(400)
      const quiet = !$('.toast')
      type('')
      await until('all back', () => count() === cfg.total)
      ok('⌘C and ⌘⌫ in a text field are about the text', quiet)
      $('.search input').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
      await until('search closed', () => !$('.finder'))
      click(...middle($$('.tile')[3]))
      if (!picked()) click(...middle($$('.tile')[3]))
      key('Backspace', { metaKey: true, repeat: true })
      await wait(200)
      ok('holding the keys down trashes nothing', count() === cfg.total)
      await call('chord', { key: '\u007f', code: 51 })
      await says('1 張移到垃圾桶了')
      ok('⌘⌫ trashes the selected picture', true)
      await until('gone from the wall', () => count() === cfg.total - 1)
      await back()

      const press = async (name) => ok(`the menu bar has ${name}`, await call('press', { top: '圖片', item: name }))
      const one = $$('.tile')[4]
      click(...middle(one))
      await press('掛到每一個螢幕')
      await until('put up by the menu bar', async () => (await hung()).every((i) => i === id(one)))
      await press('移到垃圾桶')
      await until('trashed by the menu bar', () => count() === cfg.total - 1)
      ok(
        'trashing what hangs on the desktop leaves the desktop alone',
        (await call('screens')).every((s) => s.hash),
      )
      await back()

      const [now, then] = [$$('.tile')[1], $$('.tile')[2]].map((t) => t.alt.replace(/\.\w+$/, ''))
      click(...middle($$('.tile')[1]))
      key(' ')
      await until('big picture', () => $('.detail h1')?.textContent === now)
      $('.side [aria-label="更多"]').click()
      await until('menu', () => $('.context'))
      ok('the big picture view opens the same menu', items()[0] === '在真的桌面上試看' && items().length === 9)
      const [dots, sheet] = ['.side [aria-label="更多"]', '.context'].map((s) => $(s).getBoundingClientRect())
      ok(
        'and it does not cover its button, where a double-click would hit an item',
        sheet.bottom <= dots.top || sheet.top >= dots.bottom,
        `${[sheet.top, sheet.bottom, dots.top, dots.bottom].map(Math.round)}`,
      )
      await shot('104-menu-on-big-picture')
      key('Escape')
      await until('menu closed', () => !$('.context'))
      // Windows has taller items. In the smallest window they fit neither below the button nor above it
      await call('size', { w: 780, h: 520 })
      document.documentElement.classList.replace('mac', 'win')
      await wait(500)
      $('.side').scrollTop = $('.side').scrollHeight
      $('.side [aria-label="更多"]').click()
      await until('menu', () => $('.context'))
      const [d, m] = ['.side [aria-label="更多"]', '.context'].map((s) => $(s).getBoundingClientRect())
      ok(
        'nor in the smallest window, where it goes beside the button',
        d.top - m.height < 8 && d.bottom + m.height > innerHeight - 8 && m.right <= d.left,
        `${[m.left, m.right, m.top, m.bottom, d.left, d.top, d.bottom].map(Math.round)}`,
      )
      ok('and all of it is in the window', m.left >= 0 && m.top >= 0 && m.bottom <= innerHeight)
      await shot('104-menu-beside-its-button')
      key('Escape')
      await until('menu closed', () => !$('.context'))
      document.documentElement.classList.replace('win', 'mac')
      await call('size', { w: 1296, h: 776 })
      await wait(500)
      const place = () => JSON.stringify(middle($('.frame')))
      const [was, [fx, fy]] = [place(), middle($('.frame'))]
      point('pointerdown', $('.frame'), fx, fy, { ctrlKey: true })
      for (const t of ['pointermove', 'pointerup']) point(t, $('.frame'), fx - 60, fy - 60, { ctrlKey: true })
      await wait(200)
      ok('⌃ plus click does not move the crop', place() === was)
      $('.side [aria-label="更多"]').click()
      await until('menu', () => $('.context'))
      item('垃圾桶').click()
      await until('next picture', () => $('.detail h1')?.textContent === then)
      ok('after trashing, the next picture takes its place', true)
      await shot('105-next-picture')
      await call('chord', { key: 'z', code: 6 })
      await until('undone', () => !$('.toast'))
      key('Escape')
      await until('back on the wall', () => !$('.detail') && count() === cfg.total)

      const menu = (id) => call('plugin:event|emit', { event: 'menu', payload: id })
      const go = async (text) => {
        const button = () => $$('.desktop button').find((b) => b.offsetWidth && b.textContent.trim() === text)
        await until(text, button)
        button().click()
      }
      const shade = () => $('.shade')?.style.backgroundImage
      const gone = (await call('screens'))[0].hash
      await menu('desk')
      await go('一張橫跨')
      await until('preview', () => shade()?.includes(gone))
      await go('各掛各的')
      await go('調整裁切')
      await until('big picture', () => $('.detail h1'))
      await call('chord', { key: '\u007f', code: 51 })
      await says('1 張移到垃圾桶了')
      await until('back on the desktop page', () => !$('.detail'))
      await go('一張橫跨')
      await until('preview', shade)
      await wait(300)
      ok('a trashed picture is not offered for spanning', !shade()?.includes(gone))
      await call('chord', { key: 'z', code: 6 })
      await until('undone', () => !$('.toast'))
      await menu('library')
      await until('the wall', () => count() === cfg.total)
      click(...middle($$('.tile')[1]))

      ok('the keys are not taken until registered', !(await call('summons')))
      await call('arm', { on: true })
      ok('the global shortcut registers', await call('summons'))
      await call('plugin:window|close', { label: 'main' })
      await until('window closed', async () => !(await windows()).main)
      await call('press', { top: '圖片', item: '移到垃圾桶' })
      await until('window opened', async () => (await windows()).main)
      await wait(500)
      ok('trashing from the menu bar with the window closed only shows the window', !!picked() && count() === cfg.total)
      await call('plugin:window|close', { label: 'main' })
      await until('window closed', async () => !(await windows()).main)
      await call('strike')
      await until('the global shortcut opens Seren', async () => (await windows()).main, 3000)
      ok('the global shortcut opens Seren', true)
      await wait(600)
      await call('poke')
      await until('popover opened', async () => (await windows()).tray)
      await until('popover closed', async () => !(await windows()).tray)
      await call('arm', { on: false })
    },

    async film() {
      await until('first launch screen', () => $('.start h1'))
      const dir = `${cfg.out}/film`
      const count = () => $$('.tile').length
      const times = () => Object.fromEntries($$('.time').map((t) => [t.textContent, t]))
      const over = (a, b) => {
        const [p, q] = [a, b].map((e) => e.getBoundingClientRect())
        return p.left >= q.left - 1 && p.right <= q.right + 1 && p.top >= q.top - 1 && p.bottom <= q.bottom + 1
      }
      call('add', { paths: [dir] })
      await until('library', () => $('.sorter') && count() === cfg.total - 3)
      await until('done reading', () => $('.toast'))
      ok('a folder brings only its pictures in', !$('.time'), $('.toast').textContent.trim())
      call('add', { paths: ['short', 'long', 'tall', 'broken'].map((n) => `${dir}/${n}.mp4`) })
      await until('videos are in', () => count() === cfg.total)
      await until('says what it could not read', () => $('.toast')?.textContent.includes('讀不了'))
      ok('the broken one is mentioned, the others are in', true, $('.toast').textContent.trim())
      const tile = (name) => $$('.tile').find((t) => t.alt.startsWith(name))
      await until('thumbnails', () => $$('.tile').every((t) => t.complete && t.naturalWidth))
      ok(
        'every video wears its length, pictures do not',
        Object.keys(times()).sort().join() === '0:03,0:04,12:34',
        Object.keys(times()).join(),
      )
      ok(
        'each on its own picture',
        over(times()['12:34'].querySelector('span'), tile('long')) &&
          over(times()['0:04'].querySelector('span'), tile('tall')),
      )
      ok('the portrait one stands', tile('tall').naturalHeight > tile('tall').naturalWidth)
      await until('message gone', () => !$('.toast'))
      await shot('120-videos-on-the-wall')
      await zoom(0)
      ok('no lengths when the pictures are small', !$('.time') && count() === cfg.total)
      await zoom(2)
      ok('and back again', $$('.time').length === 3)

      const was = (await call('screens'))[0]
      const film = tile('long')
      click(...middle(film))
      key(' ')
      await until(
        'big picture',
        () => $('.detail h1')?.textContent === 'long' && $$('.fact').every((f) => f.lastChild.textContent),
      )
      const facts = $$('.fact').map((f) => [...f.children].map((c) => c.textContent.trim()).join(' '))
      ok('its length is among the facts', facts[1].startsWith('檔案 MP4，12:34，'), facts.join(' | '))
      await until('first frame', () => $('.photo img')?.complete && $('.photo img').naturalWidth)
      await shot('121-big-picture')
      key('Enter')
      await until('put up', () => $('.toast')?.textContent.includes('換好了'))
      const now = (await call('screens'))[0]
      ok('it hangs like a picture', `t${now.image}` === film.id && now.hash !== was.hash)
      await call('chord', { key: 'z', code: 6 })
      await until('undone', async () => (await call('screens'))[0].hash === was.hash)
      ok('and undo brings the old one back', true)
      key('Escape')
      await until('back to the wall', () => !$('.detail'))

      await call('chord', { key: 'c', code: 8 })
      await until('copied', () => $('.toast')?.textContent.includes('拷貝好了'))
      await call('chord', { key: '\u007f', code: 51 })
      await until('trashed', () => count() === cfg.total - 1)
      ok('its length goes with it', !times()['12:34'])
      await call('chord', { key: 'z', code: 6 })
      await until('back', () => count() === cfg.total && times()['12:34'])
      ok('and comes back with it', over(times()['12:34'].querySelector('span'), tile('long')))
    },

    async play() {
      const on = async (d) => (await call('reels')).filter((r) => r.display === d)
      const playing = async (d, name) => {
        const all = await on(d)
        return all.length === 1 && all[0].shown && all[0].rate === 1 && all[0].file.endsWith(`/${name}.mp4`)
      }
      if (me === 'try') {
        await until('panel', () => $$('.film button').length)
        await until('the tried video plays', () => playing('1', 'two'))
        ok('a try-on plays too', true)
        return key('Escape')
      }
      await until('first launch screen', () => $('.start h1'))
      await call('power', { battery: false })
      await until('pictures on the desktop are taken in', () => $('.start h1').textContent.includes('已經在圖庫裡'))
      const names = ['one', 'two', 'tall', 'late', 'torn']
      call('add', { paths: names.map((n) => `${cfg.out}/play/${n}.mp4`) })
      const tile = (name) => $$('.tile').find((t) => t.alt.startsWith(name))
      await until('videos are in', () => names.every(tile))
      const ids = Object.fromEntries(names.map((n) => [n, Number(tile(n).id.slice(1))]))
      const hang = (display, name) => call('hang', { display, image: ids[name] })
      ok('nothing plays at first', (await call('reels')).length === 0)

      await hang('1', 'one')
      const ms = await until('it plays', () => playing('1', 'one'))
      const [a] = await on('1')
      ok('a hung video plays', true, `after ${ms} ms`)
      ok(
        'as large as the screen, outside every real one',
        a.window[0] < -90000 && a.window[2] === 1440 && a.window[3] === 900,
        a.window.join(),
      )
      const near = (p, q) => p.every((v, i) => Math.abs(v - q[i]) < 0.01)
      ok('its crop fills the screen', near(a.film, [-80, 0, 1600, 900]), a.film.join())
      ok(
        'the edge of the screen is left out of what has to be covered',
        near(a.eye, [a.window[0] + 40, a.window[1] + 40, 1360, 820]),
        a.eye.join(),
      )
      ok('at the level of the desktop, under the icons', a.level === -2147483623, a.level)
      ok('it takes neither clicks nor the keyboard', !a.clicks && !a.focus)
      await call('reel_shot', { display: '1', out: `${cfg.out}/130-playing.png` })

      await wait(600)
      const b = (await on('1'))[0]
      ok('it moves', b.time > a.time + 0.4, `${a.time.toFixed(2)} → ${b.time.toFixed(2)}`)
      await hang('1', 'one')
      await wait(300)
      const c = (await on('1'))[0]
      ok('hung again, it does not start over', (await on('1')).length === 1 && c.time > b.time)

      const held = async (what, command, yes, no) => {
        await call(command, yes)
        await until(what, async () => (await on('1'))[0].rate === 0, 3000)
        const at = (await on('1'))[0].time
        await wait(500)
        const [still] = await on('1')
        ok(`${what}, it stops where it is`, still.shown && still.time === at, at.toFixed(2))
        await call(command, no)
        await until(`no longer ${what}`, () => playing('1', 'one'), 3000)
        const again = (await on('1'))[0].time
        ok(`no longer ${what}, it goes on from there`, again >= at && again < at + 1, again.toFixed(2))
      }
      await held('covered', 'cover', { on: true }, { on: false })
      await held('on battery', 'power', { battery: true }, { battery: false })
      await call('configure', { settings: { battery_pause: false } })
      await call('power', { battery: true })
      await wait(400)
      ok('on battery with that switch off, it plays on', await playing('1', 'one'))
      await call('configure', { settings: { battery_pause: true } })
      await until('the switch works at once', async () => (await on('1'))[0].rate === 0, 1000)
      await call('power', { battery: false })
      await until('plugged in', () => playing('1', 'one'), 1000)

      const before = (await on('1'))[0]
      await call('focus', { image: ids.one, at: { x: 1, y: 0.5 } })
      await until('crop moved', async () => near((await on('1'))[0].film, [-160, 0, 1600, 900]), 3000)
      ok('a moved crop moves the video without starting over', (await on('1'))[0].time > before.time)
      await call('focus', { image: ids.one, at: { x: 0.5, y: 0.5 } })

      await call('calm', { on: true })
      await until('less motion', async () => !(await on('1')).length, 5000)
      ok('with less motion asked for, the first frame stays', (await call('screens'))[0].image === ids.one)
      await call('calm', { on: false })
      await until('motion again', () => playing('1', 'one'), 4000)

      let gap = false
      const swapped = async (name) => {
        const all = await on('1')
        gap ||= !all.some((r) => r.shown)
        return playing('1', name)
      }
      await hang('1', 'two')
      await until('the next one', () => swapped('two'))
      ok('another video takes its place with nothing in between', !gap)
      await call('chord', { key: 'z', code: 6 })
      await until('undone', () => swapped('one'), 3000)
      ok('undo brings the one before back, playing', !gap)

      const visible = (label) => call('plugin:window|is_visible', { label })
      await call('try_start', { display: '1', image: ids.two, list: [ids.one, ids.two] })
      await until('main window put away', async () => !(await visible('main')))
      await until('main window is back', () => visible('main'))
      await until('what was there before plays', () => playing('1', 'one'), 4000)
      ok('after the try-on, the one before is back', true)

      await call('album_new', { images: [ids.one, ids.two], display: '1' })
      const [now, next] = (await call('screens'))[0].image === ids.one ? ['one', 'two'] : ['two', 'one']
      await until('the album is up', () => swapped(now))
      await call('next', { display: '1' })
      await until('its next one', () => swapped(next), 3000)
      ok('an album of videos goes from one to the next', !gap)

      await call('cover', { on: true })
      await call('hang_all', { image: ids.tall })
      const everywhere = async (rate) =>
        (await call('reels')).filter((r) => r.shown && r.rate === rate && r.file.endsWith('/tall.mp4'))
      await until('on every screen', async () => (await everywhere(0)).length === 3, 5000)
      const wide = (await everywhere(0)).map((r) => r.film[2]).sort()
      ok('on all three screens, each with its own crop', wide.join() === '1200,1440,3440', wide.join())
      ok(
        'covered from the start, it waits at the first frame',
        (await everywhere(0)).every((r) => r.time === 0),
      )
      for (const s of await call('screens'))
        await call('reel_shot', { display: s.id, out: `${cfg.out}/131-tall-on-${s.id}.png` })
      await call('cover', { on: false })
      await until('all three play', async () => (await everywhere(1)).length === 3, 3000)
      await call('hang_all', { image: ids.one, span: { x: 0.5, y: 0.5 } })
      await until('one picture across them', async () => !(await call('reels')).length, 3000)
      ok(
        'across all screens, only the first frame',
        (await call('screens')).every((s) => s.span),
      )

      await hang('1', 'late')
      await until('the one that begins with nothing', () => playing('1', 'late'))
      await until('a second round', async () => (await on('1'))[0].rounds >= 2, 8000)
      ok('a video that begins with nothing plays over and over', await playing('1', 'late'))

      // Space changes are the real ones of whoever runs this, and would put the video back
      await call('configure', { settings: { ...(await call('settings')), follow_spaces: false } })
      await call('outside', { display: '1', file: `${cfg.out}/wallpapers/1.jpg` })
      const took = await until('changed by another app', async () => !(await on('1')).length, 5000)
      ok('when another app changes the wallpaper, the video goes away', true, `after ${took} ms`)

      await hang('1', 'torn')
      await wait(5000)
      const [torn] = await on('1')
      const end = torn
        ? `shown ${torn.shown}, rate ${torn.rate}, at ${torn.time.toFixed(2)}, round ${torn.rounds}`
        : 'closed'
      ok('a file that ends early gives way to its first frame', !torn?.shown, end)
      await call('reel_shot', { display: '1', out: `${cfg.out}/132-torn.png` })

      await hang('1', 'one')
      await until('it plays again', () => playing('1', 'one'))
      await call('toss', { piles: [{ keep: [], out: [ids.one] }] })
      await until('trashed', async () => !(await on('1')).length, 3000)
      ok('a trashed video stops playing', true)
      ok('no errors', !errors.length, errors.join(' | '))
    },

    // cfg.name says what the version on offer is like
    async update() {
      const look = () => call('update_look')
      const open = async (w) => !!Object.fromEntries(await call('windows'))[w]
      const row = (name) => $$('.groups section > .row').find((r) => r.textContent.trim().startsWith(name))
      const about = () => row('Seren ')?.textContent ?? ''
      const press = () => row('Seren ').querySelector('.soft').click()
      const flip = () => row('自動檢查更新').querySelector('.switch').click()
      const on = async () => (await call('settings')).check_updates
      const kept = (n) => until(n, async () => (await call('open')).tiles.length === cfg.total)
      const refused = async () => {
        press()
        await until('refused', () => about().includes('簽名不對，沒有安裝'))
        const l = await look()
        ok('a wrong signature is not installed', l.version === '0.0.1' && l.step === 'rest', about())
        ok('it can be tried again', row('Seren ').querySelector('.soft').textContent === '再試一次')
      }
      const { version } = await look()
      if (me === 'tray') {
        await until('popover opened', () => open('tray'))
        const line = () => $('.tray .menu button').textContent.trim()
        await until('offered', () => line() === '更新到 0.0.2 並重新打開')
        const r = $('.tray')
        ok(
          'the popover offers it and still fits',
          r.scrollHeight <= r.clientHeight,
          `${r.scrollHeight} / ${r.clientHeight}`,
        )
        await shot(`a5-popover-${cfg.look}`)
        return void key('Escape')
      }
      if (me === 'settings') {
        await until('settings', () => about() && row('自動檢查更新'))
        await until('window opened', () => open('settings'))
        if (version === '0.0.2') {
          ok('the settings name the new version', about().startsWith('Seren 0.0.2'), about())
          await shot('a7-updated')
        } else if (cfg.name === 'offline') {
          await wait(12000)
          const l = await look()
          ok('a check on its own fails quietly', !l.checked && !l.trouble && about().includes('還沒檢查過'), about())
          const p = $('.prefs')
          ok(
            'all visible without scrolling',
            p.scrollHeight <= p.clientHeight + 1,
            `${p.scrollHeight} / ${p.clientHeight}`,
          )
          await shot('a1-never-checked')
          press()
          await until('says why', () => about().includes('連不上 GitHub'))
          ok('asked to check, it says what is wrong', true, about())
          await shot('a2-offline')
          flip()
          await until('switched off', async () => !(await on()))
          await call('configure', { settings: { follow_spaces: false } })
        } else if (cfg.name === 'altered') {
          await wait(12000)
          ok('switched off, it does not check', !(await look()).checked)
          press()
          await until('found', () => about().includes('有新版 0.0.2，看看改了什麼'))
          await shot('a3-found')
          await refused()
          await shot('a4-wrong-signature')
          flip()
          await until('switched on', on)
        } else if (cfg.name === 'image') {
          press()
          await until('found', () => about().includes('有新版 0.0.2。先把 Seren 搬進'))
          ok('from a disk image it says to move the app first', row('Seren ').querySelector('.soft').disabled, about())
          await shot('a8-disk-image')
        } else {
          await until('found on its own', async () => (await look()).found === '0.0.2')
          press()
          await until('downloading or beyond', async () => (await look()).step !== 'rest')
          return
        }
        return void call('plugin:window|close', { label: 'settings' })
      }
      if (me === 'try') {
        await say('     trying a picture on display 1')
        // Once it is ready, the panel closes the settings
        await until('main window put away', async () => !(await call('plugin:window|is_visible', { label: 'main' })))
        await call('prefs')
        return until('replaced', () => false, 60000)
      }
      if (me !== 'main') return
      const settle = async () => {
        await call('prefs')
        await until('settings window', () => open('settings'))
        await until('settings window closed', async () => !(await open('settings')), 60000)
      }
      if (version === '0.0.2') {
        await say('     opened again as 0.0.2')
        await kept('the library is still there')
        const [s, a] = [await call('settings'), await call('album_all')]
        ok('library, album and settings are kept', !s.follow_spaces && a.length === 1 && a[0].images.length === 2)
        await settle()
        return void setTimeout(() => say('done'), 0)
      }
      if (cfg.name === 'offline') {
        await until('first launch screen', () => $('.start h1'))
        await call('add', { paths: [`${cfg.out}/update/pictures`], goal: null })
        await kept('pictures are in')
        const { tiles } = await call('open')
        await call('album_new', { images: tiles.slice(0, 2).map((t) => t.id), display: null })
      }
      await kept('library')
      if (cfg.name === 'older') {
        await until('found on its own', async () => (await look()).found === '0.0.3')
        ok('switched on again, it finds a version by itself', true)
        await until('photo wall', () => $('.sorter'))
        $('[aria-label="更多"]').click()
        await until('menu', () => $$('.more button').length === 7)
        $$('.more button')[6].click()
        await until('settings page', () => about().includes('有新版 0.0.3'))
        row('自動檢查更新').scrollIntoView()
        await shot('a6-windows')
        return refused()
      }
      if (cfg.name === 'good') {
        await until('found on its own', async () => (await look()).found === '0.0.2')
        await call('poke')
        await until('popover', () => open('tray'))
        await until('popover closed', async () => !(await open('tray')))
        const { tiles } = await call('open')
        const was = (await call('screens'))[0].hash
        const other = tiles.find((t) => t.hash !== was)
        await call('try_start', { display: '1', image: other.id, list: [other.id] })
        await until('trying', async () => (await call('screens'))[0].hash === other.hash)
        // Hidden during a try-on, this page may sleep. Its panel goes on
        return until('replaced', () => false, 60000)
      }
      await settle()
    },
    async page() {
      const drop = () => $$('.groups section:first-of-type .soft').find((b) => b.textContent === '移除')
      await until('photo wall', () => $('.sorter'))
      const more = async (text) => {
        $('[aria-label="更多"]').click()
        await until(text, () => $$('.more button').length === 7 && $$('.more button')[5].textContent === text)
      }
      await more('暫停所有輪播')
      await shot('86-more')
      $$('.more button')[5].click()
      await until('paused', async () => (await call('settings')).paused)
      await more('繼續輪播')
      $$('.more button')[5].click()
      await until('resumed', async () => !(await call('settings')).paused)
      ok('the More menu pauses and resumes all rotations', true)
      const sample = $('.nav').appendChild(document.createElement('button'))
      const edge = (look) => ((sample.className = look), getComputedStyle(sample).boxShadow)
      ok('a pressed button looks pressed on Windows', edge('soft on') !== edge('soft'))
      sample.remove()
      const total = $$('.tile').length
      const tile = $$('.tile')[1]
      right(tile)
      await until('menu', () => $('.context'))
      const list = $$('.context button').map((b) => b.textContent)
      ok(
        'the menu speaks Windows',
        ['在檔案總管中顯示Ctrl+R', '複製圖片Ctrl+C', '移到資源回收筒Delete'].every((t) => list.includes(t)),
        list.join(),
      )
      await shot('86-menu')
      key('Escape')
      await until('menu closed', () => !$('.context'))
      key('Delete')
      await until('Delete trashes it', () => $$('.tile').length === total - 1)
      await until('says so', () => $('.toast')?.textContent.includes('1 張移到資源回收筒了'))
      key('z', { ctrlKey: true })
      await until('Ctrl+Z brings it back', () => $$('.tile').length === total)
      ok('Delete trashes the selected picture on Windows, Ctrl+Z brings it back', true)
      await more('暫停所有輪播')
      $$('.more button')[6].click()
      await until('settings page', () => $$('.switch').length === 4 && $('.prefs h1'))
      ok(
        'the More menu opens the settings page, lock screen is here',
        !$('.more') &&
          $('.groups').textContent.includes('鎖定畫面跟著螢幕 1 換') &&
          !$('.groups').textContent.includes('空間'),
      )
      await shot('87-settings-page')
      const n = $$('.groups section:first-of-type > .row').length
      for (let i = 1; i < n; i++) {
        drop().click()
        await until('one folder fewer', () => $$('.groups section:first-of-type > .row').length === n - i)
      }
      await wait(600)
      ok(
        'after removing all, still on settings and able to leave',
        $('.prefs') && !$('.start') && $$('.nav button').length === 4,
      )
      await shot('88-no-folders')
      key('z', { ctrlKey: true })
      await until('last one is back', () => $$('.groups section:first-of-type > .row').length === 2)
      key('Escape')
      await until('back to the library', () => $$('.tile').length > 0 && !$('.prefs'))
      key(',', { ctrlKey: true })
      await until('Ctrl+,', () => $('.prefs'))
      ok('Esc goes to the library, Ctrl+, comes back', true)
    },

    async try() {
      const hung = async (n) => (await call('screens'))[n].hash
      const visible = (label) => call('plugin:window|is_visible', { label })
      if (me === 'try') {
        const film = () => $$('.film button')
        await until('panel', () => film().length === 9)
        const screen = $('.trial b').textContent.slice(1, -2)
        const n = ['Built-in Display', '34-inch Ultrawide', '24-inch Portrait'].indexOf(screen)
        await until('main window put away', async () => !(await visible('main')) && (await visible('try')))
        await until('settings window closed too', async () => !(await call('windows')).some((w) => w[0] === 'settings'))
        ok(`trying on ${screen}: main window and settings are put away`, n >= 0)
        const acc = () => getComputedStyle(document.documentElement).getPropertyValue('--acc')
        const [first, color] = [await hung(n), acc()]
        await shot(`30-try-on-${n + 1}`)
        ok('no button is focused, so ↩ keeps this picture', document.activeElement === $('.trial'))
        for (let i = 0; i < 6; i++) key('ArrowRight')
        await wait(700)
        const last = await hung(n)
        ok(
          'six quick presses end on the last wallpaper',
          last !== first && film()[4].style.backgroundImage.includes(last),
          $('.trial .dim').textContent,
        )
        film()[1].click()
        await wait(500)
        ok('clicking the filmstrip changes it too', film()[4].style.backgroundImage.includes(await hung(n)))
        key('ArrowRight')
        if (n === 0) {
          await wait(500)
          ok('on the main display, panel color follows the picture', acc() !== color)
          if (!bad) await say('     quitting the app in mid try-on')
          return bad ? undefined : call('terminate')
        }
        return key(n === 1 ? 'Escape' : 'Enter')
      }
      await until('photo wall', () => $$('.tile').length > 20)
      const go = async (n) => {
        $$('.minis .mini')[n].click()
        const was = await hung(n)
        call('plugin:event|emit', { event: 'menu', payload: 'try' })
        await until('main window put away', async () => !(await visible('main')))
        await until('main window is back', () => visible('main'), 40000)
        await wait(500)
        return was
      }
      wall().scrollTop = wall().scrollHeight * 0.3
      await wait(400)
      click(...middle(seen()[6]))
      const from = $('.sheet').getAttribute('aria-activedescendant')
      await call('prefs')
      await until('settings window', async () => (await call('windows')).some((w) => w[0] === 'settings' && w[1]))
      const was = await go(1)
      ok('Esc restores the original', (await hung(1)) === was && !$('.toast'))
      ok(
        'returns with the last viewed picture selected',
        $('.sheet').getAttribute('aria-activedescendant') !== from && !$('.ring').hidden,
      )
      const old = await go(2)
      const kept = await hung(2)
      ok(
        'Enter keeps the current picture',
        kept !== old && $('.toast')?.textContent.includes('Portrait'),
        $('.toast')?.textContent.trim(),
      )
      await shot('31-after-keep')
      $('.toast button').click()
      await until('one undo returns to before the try-on', async () => (await hung(2)) === old)
      ok('one undo returns to before the try-on', true)
      await go(0)
    },

    async albums() {
      await until('photo wall', () => $$('.tile').length > 20)
      for (const a of await call('album_all')) await call('album_delete', { album: a.id })
      call('plugin:event|emit', { event: 'desk', payload: null })
      await wait(700)
      const total = (await call('open')).tiles.length.toLocaleString()
      const menu = (id) => call('plugin:event|emit', { event: 'menu', payload: id })
      const button = (text, where = 'button') =>
        $$(where).find((b) => b.offsetWidth && b.textContent.trim().startsWith(text))
      const press = async (text, where) => (
        await until(`button "${text}"`, () => button(text, where)),
        button(text, where).click()
      )
      const toast = (text) => until(`says "${text}"`, () => $('.toast')?.textContent.includes(text), 5000)
      const undo = async () => (
        $('.toast button').click(),
        await until('undo done', () => !$('.toast'), 5000),
        await wait(150)
      )
      const all = () => call('album_all')
      const line = () => $$('.console .line')[0].textContent.trim()
      const cmd = (el) => {
        const [x, y] = middle(el)
        point('pointerdown', wall(), x, y, { metaKey: true, ctrlKey: true })
        point('pointerup', wall(), x, y)
      }
      const order = () =>
        seen()
          .map((t) => [t.id, ...middle(t)])
          .sort((a, b) => a[2] - b[2] || a[1] - b[1])
          .map((t) => +t[0].slice(1))

      await press('合輯', '.nav button')
      await until('album list', () => $('.fresh'))
      ok('no albums yet', !$('.belt') && line() === '還沒有合輯' && !$('.search'), line())
      await shot('40-no-albums')
      await press('圖庫', '.nav button')

      wall().scrollTop = wall().scrollHeight * 0.4
      await wait(500)
      const home = wall().scrollTop
      const five = [2, 4, 5, 7, 9].map((n) => seen()[n])
      for (const t of five) cmd(t)
      await wait(100)
      ok(
        'five selected, all checked',
        $$('.check').length === 5 && line().startsWith('已選 5 張') && $('.ring').hidden,
        line(),
      )
      await shot('41-five-selected')
      cmd(five[4])
      await wait(50)
      ok('clicking again deselects', $$('.check').length === 4 && line().startsWith('已選 4 張'))
      menu('all')
      await until('select all', () => line().startsWith(`已選 ${total} 張`))
      ok(
        'select all draws only the visible checks',
        $$('.check').length === $$('.tile').length,
        `${$$('.check').length} checks`,
      )
      wall().scrollTop += 900
      await wait(400)
      ok('checks show after scrolling too', $$('.check').length === $$('.tile').length)
      wall().scrollTop = home
      await wait(300)
      key('Escape')
      await wait(50)
      ok('Esc deselects everything', !$$('.check').length && $('.sorter'))

      $$('.minis .mini')[1].click()
      const was = (await call('screens'))[1]
      for (const n of [2, 4, 5, 7, 9]) cmd(seen()[n])
      const ids = [2, 4, 5, 7, 9].map((n) => +seen()[n].id.slice(1))
      await press('在34-inch Ultrawide輪播這 5 張', '.console button')
      await toast('開始輪播這 5 張')
      let now = (await call('screens'))[1]
      ok(
        'rotation starts on the selected display',
        now.album !== null && ids.includes(now.image) && !$$('.check').length,
      )
      await undo()
      now = (await call('screens'))[1]
      ok(
        'undo removes the album and restores the wallpaper',
        !(await all()).length && now.album === null && now.hash === was.hash,
      )
      for (const n of [2, 4, 5, 7, 9]) cmd(seen()[n])
      key('Enter')
      await toast('開始輪播這 5 張')
      const first = (await all())[0]
      ok('kept in selection order', String(first.images) === String(ids), first.name)

      const more = seen()[12]
      click(...middle(more))
      menu('into')
      await until('popup', () => $('.into'))
      ok('focus is on the first album', document.activeElement === $('.into button'))
      await shot('42-add-to-album')
      $('.into button').click()
      await toast('1 張加進「未命名 1」了')
      ok('added at the end', (await all())[0].images.at(-1) === +more.id.slice(1))
      menu('into')
      await until('popup', () => $('.into'))
      $('.into button').click()
      await toast('本來就在')
      ok('no duplicate of one already there', (await all())[0].images.length === 6 && !$('.toast button'))
      menu('into')
      await until('popup', () => $('.into'))
      key('Escape')
      await until('Esc closes the popup', () => !$('.into'))
      ok('Esc only closes the popup, selection stays', !$('.ring').hidden)
      for (const n of [14, 15, 16, 17, 18, 19, 20, 21]) cmd(seen()[n])
      menu('new')
      await until('album page', () => $('.title'))
      await until('waiting for a name', () => document.activeElement === $('.title'))
      const typed = (v) => {
        $('.title').value = v
        $('.title').dispatchEvent(new Event('input', { bubbles: true }))
        $('.title').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
      }
      $('.title').value = 'City'
      $('.title').dispatchEvent(new Event('input', { bubbles: true }))
      call('plugin:event|emit', { event: 'desk', payload: null })
      await wait(700)
      ok(
        'a screen update does not overwrite half-typed text',
        $('.title').value === 'City' && document.activeElement === $('.title'),
      )
      composed($('.title'), 'Enter')
      ok('Enter for the input method does not end naming', document.activeElement === $('.title'))
      $('.title').focus()
      composed($('.title'), 'Escape')
      await wait(100)
      ok(
        'Esc for the input method does not throw the name away',
        $('.title').value === 'City' && document.activeElement === $('.title'),
      )
      $('.title').focus()
      typed('  City at night  ')
      await until('renamed', async () => (await all()).some((a) => a.name === 'City at night'))
      ok(
        'the nine selected become a new, renamed album',
        (await all())[1].images.length === 9 && document.activeElement === wall(),
        $('.title').value,
      )
      await until('pictures arrived', () => seen().length === 9 && seen().every((i) => i.complete))
      ok(
        'the title does not cover the pictures',
        $('.plan').getBoundingClientRect().bottom < Math.min(...seen().map((t) => t.getBoundingClientRect().top)),
      )
      ok('color band shows only these', line().includes('色帶只剩這個合輯的 9 張') && $('.view').hidden, line())
      await wait(200)
      await shot('43-album-page')
      right(seen()[1])
      await until('menu', () => $('.context'))
      ok('the menu in an album can take the picture out of it', $('.context').textContent.includes('從合輯拿掉⌫'))
      key('Escape')
      await until('menu closed', () => !$('.context'))
      key(' ')
      await until('big picture', () => $('.side [aria-label="更多"]'))
      $('.side [aria-label="更多"]').click()
      await until('menu', () => $('.context'))
      ok('but not in the big picture view, where ⌫ does nothing', !$('.context').textContent.includes('從合輯拿掉'))
      key('Escape')
      await until('menu closed', () => !$('.context'))
      key('Escape')
      await until('back in the album', () => !$('.detail'))
      key('Escape')
      await wait(100)

      const plan = async () => (await all())[1].plan
      ok(
        'new album defaults',
        $('.plan').textContent.trim() === '每天早上 換一張，不照順序，晚上只挑暗的，還沒掛到螢幕上。',
        $('.plan').textContent.trim(),
      )
      await press('不照順序', '.plan button')
      await until('in order', async () => !(await plan()).shuffle && button('照我排的順序', '.plan button'))
      await press('晚上只挑暗的', '.plan button')
      await until(
        'no day or night rule',
        async () => !(await plan()).night_dark && button('不分白天晚上', '.plan button'),
      )
      await press('每天早上', '.plan button')
      await until('menu', () => $$('.menu button').length === 3)
      await shot('44-how-often')
      await press('每小時', '.menu button')
      await until('hourly', async () => (await plan()).every === 'hour' && button('每小時', '.plan button'))
      ok('closes after choosing', !$('.menu'))
      await press('還沒掛到螢幕上', '.plan button')
      await until('display menu', () => $$('.menu button').length === 3)
      await press('Built-in Display', '.menu button')
      await toast('Built-in Display開始輪播「City at night」')
      await press('34-inch Ultrawide', '.menu button')
      await toast('34-inch Ultrawide開始輪播')
      await press('24-inch Portrait', '.menu button')
      await until('every display', () => button('每一個螢幕', '.plan button'))
      const id = (await all())[1].id
      ok(
        'all three display it, and pictures are marked',
        (await call('screens')).every((s) => s.album === id) && $$('.use').some((u) => u.textContent === '現在這張'),
        $$('.use')
          .map((u) => u.textContent)
          .join(),
      )
      await shot('45-every-display')
      const kept = (await call('screens'))[2].hash
      await press('24-inch Portrait', '.menu button')
      await toast('24-inch Portrait停在現在這張')
      ok(
        'a removed display keeps its current picture',
        (await call('screens'))[2].album === null && (await call('screens'))[2].hash === kept,
      )
      await wait(50)
      point('pointerdown', $('.menu').previousElementSibling, 5, 5)
      await until('clicking outside closes it', () => !$('.menu'))
      await press('暫停輪播', '.head button')
      await until('paused', async () => (await plan()).paused && button('開始輪播', '.head button'))
      await press('開始輪播', '.head button')
      await until('resumed', async () => !(await plan()).paused && button('暫停輪播', '.head button'))

      const o0 = (await all())[1].images
      ok('screen follows album order', String(order()) === String(o0))
      const [a, z] = [$(`#t${o0[6]}`), $(`#t${o0[1]}`)].map((e) => e.getBoundingClientRect())
      point('pointerdown', wall(), a.x + a.width / 2, a.y + a.height / 2)
      point('pointermove', wall(), a.x + a.width / 2 + 20, a.y + a.height / 2)
      point('pointermove', wall(), z.x + 10, z.y + z.height / 2)
      await wait(100)
      const s = $('.slot').getBoundingClientRect()
      ok(
        'the insertion point is visible',
        !$('.slot').hidden && Math.abs(s.x + 2 - z.x) < 6 && Math.abs(s.height - z.height) < 1,
      )
      await shot('46-reorder')
      point('pointerup', wall(), z.x + 10, z.y + z.height / 2)
      await toast('順序排好了')
      const o1 = (await all())[1].images
      ok(
        'seventh moved to second',
        String(o1) === String([o0[0], o0[6], o0[1], o0[2], o0[3], o0[4], o0[5], o0[7], o0[8]]) && $('.slot').hidden,
      )
      await undo()
      await until('order restored', () => String(order()) === String(o0), 3000)

      cmd(seen()[0])
      cmd(seen()[1])
      await wait(50)
      await shot('47-two-selected-in-album')
      key('Backspace')
      await toast('2 張從「City at night」拿掉了')
      ok('two removed', (await all())[1].images.length === 7 && seen().length === 7 && !$$('.check').length)
      await undo()
      ok('undo restores positions too', String((await all())[1].images) === String(o0))

      click(...middle(seen()[0]))
      key(' ')
      await until('big picture view', () => $('.side h1'))
      ok('the back button shows the album name', $('.back').textContent === 'City at night')
      const names = new Set()
      for (let i = 0; i < 9; i++) {
        names.add($('.side h1').textContent)
        key('ArrowRight')
        await wait(20)
      }
      ok('nine steps make a full loop', names.size === 9)
      menu('into')
      await until('can add to album from big picture view', () => $('.into.high'))
      await shot('48-add-from-big-picture')
      key('Escape')
      await wait(50)
      key('Escape')
      await until('back to the album', () => !$('.detail') && $('.title'))

      key('Escape')
      await wait(50)
      key('Escape')
      await until('list', () => $$('.belt').length === 2)
      await until('list pictures', () => $$('.belt img').every((i) => i.complete && i.naturalWidth))
      const texts = $$('.about').map((b) => [...b.children].map((c) => c.textContent).join('|'))
      ok(
        'the list shows where each rotates',
        texts[0] === '未命名 1|6 張|' && texts[1] === 'City at night|9 張|正在Built-in Display和34-inch Ultrawide輪播',
        texts.join(', '),
      )
      ok(
        'color band marks what is in albums',
        line() === '高的線是已經放進合輯的' && !$$('.mark').length && $('.view').hidden,
      )
      await shot('49-album-list')
      $$('.belt')[0].dispatchEvent(new PointerEvent('pointerenter'))
      await until('hovering marks only this one', () => line() === '「未命名 1」在圖庫裡的位置')
      $$('.belt')[0].dispatchEvent(new PointerEvent('pointerleave'))

      // Coordinates are still in points on Retina
      const ratio = devicePixelRatio
      Object.defineProperty(window, 'devicePixelRatio', { value: 2, configurable: true })
      const drop = (type, at) =>
        call('plugin:event|emit', {
          event: `tauri://drag-${type}`,
          payload: { paths: [`${cfg.out}/wallpapers`], position: { x: at[0], y: at[1] } },
        })
      await drop('enter', middle($$('.belt')[0]))
      await until('says where it will go', () => $('.drop')?.textContent === '放開就放進「未命名 1」')
      await drop('over', middle($('.fresh')))
      await until('empty space starts a new one', () => $('.drop')?.textContent === '放開就開一個新合輯')
      await drop('drop', middle($$('.belt')[0]))
      await toast('加進「未命名 1」了')
      ok(
        'dropped pictures go into the album',
        (await all())[0].images.length > 6 && !$('.drop'),
        $('.toast').textContent,
      )
      await undo()
      await drop('drop', middle($('.fresh')))
      await until('new album opened', () => $('.title')?.value === '未命名 2')
      Object.defineProperty(window, 'devicePixelRatio', { value: ratio, configurable: true })
      ok('a new album holds them', (await all())[2].images.length >= 3)
      await until('done reading', () => !line().includes('正在讀取'))

      await press('刪除合輯', '.head button')
      await toast('「未命名 2」刪掉了')
      ok('back to the list', $$('.belt').length === 2)
      await undo()
      await until('it is back', () => $$('.belt').length === 3)
      $$('.belt')[1].click()
      await until('opened the rotating one', () => $('.title')?.value === 'City at night')
      const before = (await call('screens')).map((s) => s.hash)
      await press('刪除合輯', '.head button')
      await toast('「City at night」刪掉了')
      let after = await call('screens')
      ok(
        'deleting a rotating album keeps the wallpaper',
        after.every((s) => s.album === null) && String(after.map((s) => s.hash)) === String(before),
      )
      await undo()
      after = await call('screens')
      ok(
        'undo resumes rotation',
        after[0].album === id && after[1].album === id && String(after.map((s) => s.hash)) === String(before),
      )

      await press('新增空合輯')
      await until('empty album page', () => $('.none') && document.activeElement === $('.title'))
      ok('an empty one cannot be hung', button('在', '.head button.main').disabled)
      await shot('50-empty-album')
      $('.title').value = 'Winter'
      $('.title').dispatchEvent(new Event('input', { bubbles: true }))
      menu('library')
      await until('the shortcut leaves the album', () => $('.search') && !$('.title'))
      await wait(600)
      ok(
        'leaving by a shortcut keeps the name just typed',
        (await all()).some((a) => a.name === 'Winter'),
      )
      menu('albums')
      await until('album list', () => $$('.belt').length === 4)
      $$('.belt')[3].click()
      await until('empty album page', () => $('.none'))
      await press('到圖庫選圖')
      await until('back to the library', () => $('.search'))
      await wait(300)
      ok(
        'the library stays where you were',
        Math.abs(wall().scrollTop - home) < 2 && !$('.view').hidden,
        `${Math.round(wall().scrollTop)}`,
      )

      const visible = () => call('plugin:window|is_visible', { label: 'main' })
      call('plugin:window|close', { label: 'main' })
      await until('window hidden', async () => !(await visible()))
      await wait(200)
      call('reopen')
      await until('Dock icon click brings it back', visible)
      ok('closing only hides the window, it can be reopened', true)
    },

    async turn() {
      const { tiles } = await call('open')
      const was = ['1.', '2.', '3.'].map((n) => tiles.find((t) => t.name.startsWith(n)).hash)
      await until('missed change made up', async () => (await call('screens'))[0].hash !== was[0], 8000)
      await wait(800)
      const s = await call('screens')
      ok(
        'on open the missed change happens, both displays in the same round',
        s[0].album !== null && s[1].album === s[0].album && s[1].hash !== was[1],
      )
      ok('a display without an album is left alone', s[2].album === null && s[2].hash === was[2])
      await until('interface follows', () => $$('.minis .mini')[0].style.backgroundImage.includes(s[0].hash))
      ok('the interface follows too', true)
    },

    async stuck() {
      await until('photo wall', () => $$('.tile').length > 20)
      const shown = async () => (await call('screens')).map((s) => s.hash).join()
      click(...middle(seen()[6]))
      for (const n of [1, 2]) {
        const was = await shown()
        call('plugin:event|emit', { event: 'menu', payload: 'try' })
        await until('gives the reason', () => $('.toast')?.textContent.includes('cannot read the try-on data'))
        await until('original wallpaper restored', async () => (await shown()) === was)
        await wait(500)
        ok(
          `restores when the panel cannot open (attempt ${n})`,
          await call('plugin:window|is_visible', { label: 'main' }),
        )
        await until('message gone', () => !$('.toast'), 15000)
      }
    },

    async full() {
      const is = (what, label) => call(`plugin:window|is_${what}`, { label })
      if (me === 'try') {
        await until(
          'main window leaves full screen and hides',
          async () => !(await is('visible', 'main')) && !(await is('fullscreen', 'main')),
        )
        await wait(800)
        ok('the panel is visible', await is('visible', 'try'))
        key('ArrowRight')
        await wait(500)
        return void call('plugin:window|close', { label: 'try' })
      }
      await until('photo wall', () => $$('.tile').length > 20)
      await call('full', { on: true })
      await until('full screen', () => is('fullscreen', 'main'))
      await wait(1500)
      const was = (await call('screens')).map((s) => s.hash).join()
      click(...middle(seen()[6]))
      call('plugin:event|emit', { event: 'menu', payload: 'try' })
      await until('main window put away', async () => !(await is('visible', 'main')))
      await until(
        'closing the panel returns to full screen',
        async () => (await is('visible', 'main')) && (await is('fullscreen', 'main')),
      )
      await wait(800)
      ok(
        'closing the panel restores full screen and wallpaper',
        (await call('screens')).map((s) => s.hash).join() === was,
      )
      // macOS ignores this until the full screen animation ends, so ask again now and then
      let n = 0
      await until('left full screen', async () => {
        if (n++ % 60 === 0) await call('full', { on: false })
        return !(await is('fullscreen', 'main'))
      })
      await wait(800)
    },
  }
  if (me === 'try' && !['try', 'full', 'play', 'update'].includes(cfg.run)) return
  if (me === 'settings' && !['prefs', 'quiet', 'update'].includes(cfg.run)) return
  if (me === 'tray' && !['tray', 'quiet', 'menu', 'update'].includes(cfg.run)) return
  try {
    await run[cfg.run]()
  } catch (e) {
    bad++
    await say(`FAIL ${e.message}`)
    await shot(`${cfg.run}-error-${me}`).catch(() => {})
  }
  ok('no errors in the page', !errors.length, errors.join('; '))
  if (me !== 'main' && !bad) return
  await wait(50)
  await call('quit', { code: bad ? 1 : 0 })
})
