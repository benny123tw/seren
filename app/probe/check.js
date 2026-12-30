const me = window.__TAURI_INTERNALS__.metadata.currentWindow.label
if (me === 'try' && window.SEREN_CHECK.run === 'stuck') {
  const real = window.fetch
  const headers = { 'Tauri-Response': 'error', 'Content-Type': 'application/json' }
  window.fetch = (url, ...a) =>
    String(url).includes('try_info')
      ? Promise.resolve(new Response(JSON.stringify({ code: 'not-found', message: '讀不到試看的資料' }), { headers }))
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
    return say(`${yes ? '好　' : '壞了'} ${what} ${more}`)
  }
  const until = async (what, f, ms = 20000) => {
    const t = performance.now()
    while (!(await f())) {
      if (performance.now() - t > ms) throw new Error(`等不到：${what}`)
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
  const key = (k, more = {}) =>
    window.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...more }))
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
  // pointer capture 只認真的滑鼠
  Element.prototype.setPointerCapture = () => {}

  const run = {
    async tour() {
      await until('第一次的畫面', () => $('.start h1'))
      await until('桌面上的圖收進來', () => $('.start h1').textContent.includes('已經在圖庫裡'))
      ok(
        '三個螢幕都畫出來',
        $$('.stage .mini').length === 3 && $$('.stage .mini').every((m) => m.style.backgroundImage),
      )
      ok('還沒有圖牆，不畫捲動框', $('.view').hidden)
      await until('猜到放桌布的地方', () => $$('.places b').length === 1)
      await shot('1-第一次開')

      call('add', { paths: [cfg.pics] })
      await until('開始讀圖', () => $('.line')?.textContent.includes('正在讀取'))
      await wait(1200)
      ok('邊讀邊看', $$('.tile').length > 20, `${$$('.tile').length} 張在畫面上，${$('.line .num').textContent}`)
      ok('新的在最上面', wall().scrollTop === 0)
      await shot('2-讀圖中')
      ;[...$$('.console button.soft')].find((b) => b.textContent.trim() === '暫停').click()
      await wait(700)
      const n = $('.line .num').textContent
      await wait(700)
      ok('暫停就不再增加', n === $('.line .num').textContent, n)
      ;[...$$('.console button.soft')].find((b) => b.textContent.trim() === '繼續').click()
      const t = performance.now()
      await until('讀完', () => $('.sorter'), 60000)
      await say(`　　 剩下的花了 ${((performance.now() - t) / 1000).toFixed(1)} 秒，${$('.toast')?.textContent.trim()}`)
      ok('張數對', $('.line .num').textContent === `${cfg.total.toLocaleString()} 張`, $('.line .num').textContent)

      await wait(500)
      ok(
        '全部的圖都載得到',
        seen().length > 10 && seen().every((i) => i.complete && i.naturalWidth),
        `${seen().length} 張`,
      )
      wall().scrollTop = wall().scrollHeight * 0.45
      await wait(500)
      ok(
        '捲過去也都載得到',
        seen().every((i) => i.complete && i.naturalWidth),
        `${seen().length} 張`,
      )
      ok('搜尋沒有壓到紅綠燈', $('.search').getBoundingClientRect().left > innerWidth / 2)
      await shot('3-圖庫')

      const y0 = wall().scrollTop
      await call('fling', { x: innerWidth / 2, y: innerHeight / 2 - 40, peak: -3000, ms: 600 })
      await wait(200)
      ok('觸控板捲得動', wall().scrollTop > y0 + 200, `捲了 ${Math.round(wall().scrollTop - y0)}`)
      const y1 = wall().scrollTop
      await call('fling', { x: innerWidth / 2, y: innerHeight - 30, peak: -3000, ms: 600 })
      await wait(200)
      ok('停在主控台上也捲得動', wall().scrollTop > y1 + 200, `捲了 ${Math.round(wall().scrollTop - y1)}`)

      const mid = document.elementFromPoint(innerWidth / 2, innerHeight / 2 - 40)?.id
      await zoom(0)
      const still = $(`#${mid}`)?.getBoundingClientRect()
      ok(
        '縮到最小時，正在看的那附近還在畫面上',
        still && still.top > 0 && still.bottom < innerHeight,
        `${seen().length} 張同時看得到`,
      )
      await shot('4-縮到最小')
      await zoom(4)
      ok(
        '放到最大會換清楚的縮圖',
        seen().every((i) => i.naturalHeight >= 320 || i.naturalHeight >= i.getBoundingClientRect().height * 0.9),
        `縮圖高 ${[...new Set(seen().map((i) => i.naturalHeight))]}`,
      )
      await shot('5-放到最大')
      await zoom(2)

      const tile = seen()[8]
      const [x, y] = middle(tile)
      point('pointermove', wall(), x, y)
      ok('滑過去看得到檔名', !$('.name').hidden && $('.name').textContent.includes('×'))
      click(x, y)
      await until('主控台換成這張', () => $('.console .main'))
      ok(
        '選到的就是點的那張',
        $('.sheet').getAttribute('aria-activedescendant') === tile.id && $('.console .line b').textContent === tile.alt,
        tile.alt,
      )
      $$('.minis .mini')[1].click()
      await until(
        '算出裁切',
        () => $('.console .main').textContent.includes('超寬') && /裁|糊/.test($('.console .line').textContent),
      )
      await shot('6-選了一張')
      const was = $$('.minis .mini')[1].style.backgroundImage
      key('Enter')
      await until('掛好', () => $('.toast')?.textContent.includes('換好了'))
      await until('小螢幕跟著換', () => $$('.minis .mini')[1].style.backgroundImage !== was)
      await until('圖上標出螢幕', () => $$('.use').length > 0)
      await shot('7-掛好了')
      $('.toast button').click()
      await until('復原', () => $$('.minis .mini')[1].style.backgroundImage === was)
      ok('掛上去和復原', true)

      const p0 = $('.sheet').getAttribute('aria-activedescendant')
      key('ArrowDown')
      key('ArrowUp')
      key('ArrowRight')
      key('ArrowLeft')
      ok('右左走一圈回到原位', !!p0 && $('.sheet').getAttribute('aria-activedescendant') !== null)
      for (let i = 0; i < 12; i++) key('ArrowDown')
      await wait(200)
      const r = $('.ring').getBoundingClientRect()
      ok(
        '一直往下，選取的還在看得到的地方',
        r.top >= 59 && r.bottom <= innerHeight - 140,
        `${Math.round(r.top)} 到 ${Math.round(r.bottom)}`,
      )
      key('Escape')
      await wait(50)
      ok('Esc 取消選取', $('.ring').hidden)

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
        '拖過去會預覽',
        $('.ghost') &&
          $$('.minis .mini')[2].classList.contains('on') &&
          $$('.minis .mini')[2].style.backgroundImage !== old,
      )
      await shot('8-拖到螢幕上')
      point('pointerup', wall(), to[0], to[1])
      await until('放開就掛', () => $('.toast')?.textContent.includes('直立'))
      ok('放開後影子不見', (await wait(100), !$('.ghost')))

      const s = $('.strip').getBoundingClientRect()
      point('pointermove', $('.strip'), s.x + s.width * 0.8, s.y + 10)
      await wait(100)
      ok('滑過色帶看得到圖', !!$('.peek'))
      await shot('9-色帶')
      const top = wall().scrollTop
      point('pointerdown', $('.strip'), s.x + s.width * 0.9, s.y + 10)
      point('pointerup', $('.strip'), s.x + s.width * 0.9, s.y + 10)
      point('pointerleave', $('.strip'), 0, 0)
      await wait(400)
      ok('點色帶就捲過去', wall().scrollTop > top + 500)

      click(...middle(seen()[3]))
      const hung = async () => (await call('screens')).map((s) => s.hash).join()
      const were = await hung()
      $('.search input').focus()
      await until('找圖的面板', () => $('.finder'))
      $('.search input').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
      await wait(600)
      ok('在找圖按 Enter 只是收起來，不會換桌布', !$('.finder') && (await hung()) === were)
      key('Escape')
      $('.search input').focus()
      await until('找圖的面板', () => $('.finder'))
      $$('.hues button')[8].click()
      await until('只剩藍的', () => $('.finder .num').textContent !== `${cfg.total.toLocaleString()} 張`)
      const blue = $('.finder .num').textContent
      $$('.suits button')[1].click()
      await until('再加適合超寬螢幕', () => $('.finder .num').textContent !== blue)
      ok(
        '條件越多越少',
        parseInt($('.finder .num').textContent) < parseInt(blue),
        `${blue} → ${$('.finder .num').textContent}`,
      )
      ok('換了條件就從頭看', wall().scrollTop === 0)
      await shot('10-找圖')
      type('沒有這個檔名')
      await until('找不到的畫面', () => $('.none'))
      await shot('11-找不到')
      $('.none button').click()
      await until('清掉後全部回來', () => $('.finder .num').textContent === `${cfg.total.toLocaleString()} 張`)
      point('pointerdown', $('.finder').previousElementSibling.previousElementSibling, 5, 5)
      await wait(100)
      ok('點外面就關', !$('.finder'))

      $('.sorter').click()
      await wait(100)
      $$('.sorts button')[1].click()
      await wait(500)
      ok('依色相排', $('.sorter').textContent.includes('色相'))
      await shot('12-依色相')
    },

    async speed() {
      await until('圖牆', () => $$('.tile').length > 20)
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
          `在動 ${moving} 格，明顯停頓 ${stalls} 次，最久 ${(worst * 1000).toFixed(0)} ms；網頁一格 ${dt[dt.length >> 1].toFixed(1)} ms，最慢 ${dt.at(-1).toFixed(0)} ms；停下來時還沒好的圖 ${late} 張`,
        )
      }
      for (const [d, v] of [
        [0, 2800],
        [2, 7000],
        [4, 9000],
      ])
        await flat(`捲動，大小 ${d + 1}`, d, v)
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
      ok('換大小', Math.max(...t) < 100, `最慢 ${Math.max(...t).toFixed(0)} ms`)
      await wait(1000)
      let frames = 0
      const raf = window.requestAnimationFrame
      window.requestAnimationFrame = (f) => (frames++, raf(f))
      await wait(1000)
      window.requestAnimationFrame = raf
      ok('停著就不耗電', frames === 0, `${frames} 格`)

      let from = performance.now()
      const { small } = await call('tidy')
      const asked = performance.now() - from
      $$('.nav button')[3].click()
      await until('整理頁', () => $('.desktop .seg'))
      from = performance.now()
      $$('.desktop .seg button')[1].click()
      await until('太小的圖', () => $('.smalls img'))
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
        '整理頁有很多張太小的圖',
        asked < 300 && drawn < 400 && slow <= 3 && $('.scroll').scrollTop > 1000,
        `${small.length} 張，比對 ${asked.toFixed(0)} ms，畫出來 ${drawn.toFixed(0)} ms，捲了 ${Math.round($('.scroll').scrollTop)}，超過 50 ms 的格 ${slow}，最慢 ${Math.max(...gaps).toFixed(0)} ms`,
      )
    },

    async stock() {
      await until('第一次的畫面', () => $('.start h1'))
      await call('add', { paths: ['圖', '下載', '外接/桌布'].map((d) => `${cfg.out}/整理/${d}`) })
      await until(
        '讀完',
        async () =>
          $('.sorter') && (await call('open')).folders.length === 3 && (await call('open')).tiles.length === cfg.total,
        60000,
      )
    },

    async tidy() {
      await until('圖牆', () => $$('.tile').length > 5)
      const button = (text, where = '.desktop button') =>
        $$(where).find((b) => b.offsetWidth && b.textContent.trim().startsWith(text))
      const press = async (text, where) => (
        await until(`按鈕「${text}」`, () => button(text, where)),
        button(text, where).click()
      )
      const toast = (text) => until(`說「${text}」`, () => $('.toast')?.textContent.includes(text), 8000)
      const undo = async () => (
        $('.toast button').click(),
        await until('復原完', () => !$('.toast'), 8000),
        await wait(150)
      )
      const menu = (id) => call('plugin:event|emit', { event: 'menu', payload: id })
      const box = (el) => el.getBoundingClientRect()
      const tabs = () => $$('.desktop .seg button').map((b) => Number(b.textContent.match(/\d+/)[0]))
      const names = () => $$('.pairs .called').map((e) => e.textContent)
      const sum = () => Number($('.short b')?.textContent.match(/\d+/)[0])
      const count = async () => (await call('open')).tiles.length
      const all = await count()
      await until('知道有多少要整理', () => $('.nav small'))

      menu('tidy')
      await until('整理頁', () => names().length === 2)
      const start = tabs()
      ok(
        '分頁和導覽列的數字對得上',
        String(start) === String([3, 12, 5]) && Number($('.nav small').textContent) === 20,
        start.join('、'),
      )
      ok(
        '圖庫的主控台收起來了',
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
      ok('兩張都看得到全部，沒有被蓋住', whole() && ratio())
      ok(
        '大的在左邊，建議留它',
        shots()[0].classList.contains('on') &&
          shots()[0].textContent === '建議留這張' &&
          !shots()[1].textContent &&
          $$('.pairs b').length === 2,
        $$('.pairs .num')
          .map((e) => e.textContent)
          .join('｜'),
      )
      await wait(900)
      await shot('70-重複')

      while (!$('.tools').textContent.includes('3 個版本')) {
        key('ArrowLeft')
        await wait(60)
      }
      const before = sum()
      const [one, two] = names()
      key('ArrowRight')
      await until('換第三個版本', () => names()[1] !== two)
      ok(
        '留右邊那張，換它跟第三個比',
        names()[0] === two && sum() === before + 1,
        `${one}、${two} → ${names().join('、')}`,
      )
      menu('undo')
      await until('退一步', () => String(names()) === String([one, two]))
      ok('⌘Z 只退剛才那一步', sum() === before)
      key('ArrowLeft')
      await wait(60)
      key('ArrowLeft')
      await wait(60)
      ok('三個版本比完，挑出兩張', sum() === before + 2)

      while (names().length) {
        key('ArrowLeft')
        await wait(60)
      }
      ok(
        '全部挑完就說挑完了',
        $('.none').textContent.includes('都挑完了') && sum() === 4 && $$('.queue .done').length === 3,
      )
      await shot('71-挑完了')
      $$('.queue button')[1].click()
      await until('重挑', () => names().length === 2)
      const again = sum()
      key('ArrowDown')
      await toast('都留著')
      ok('都留著，這組就不再問', tabs()[0] === 2)
      await undo()
      ok('復原後又回來了', tabs()[0] === 3 && names().length === 2 && sum() === again)
      while (names().length) {
        key('ArrowLeft')
        await wait(60)
      }
      ok('挑的時候檔案都沒動', (await count()) === all)

      await press(`把 ${sum()} 張移到垃圾桶…`)
      await until('先問一次', () => $$('.going img').length === 4)
      await wait(400)
      await shot('72-丟之前')
      key('Escape')
      await until('關起來', () => !$('.sure'))
      ok('按 esc 就不丟', (await count()) === all)
      await press('把 4 張移到垃圾桶…')
      await press('移到垃圾桶', '.sure button')
      await toast('4 張移到垃圾桶了')
      ok(
        '丟掉後只剩留下的',
        (await count()) === all - 4 &&
          tabs()[0] === 0 &&
          $('.none').textContent.includes('沒有重複的圖') &&
          tabs()[1] < start[1],
      )
      await shot('73-丟完了')
      await undo()
      ok('復原後一張不少', (await count()) === all && String(tabs()) === String(start) && names().length === 2)

      await press('太小')
      await until('太小的圖', () => $$('.smalls img').length === start[1])
      const small = (await call('tidy')).small
      const px = (await call('screens')).find(
        (s) => s.name === $('.tools .dim').textContent.match(/外框是(.+?)，/)[1],
      ).px
      const first = $('.smalls button')
      const tile = (await call('open')).tiles.find((t) => t.id === small[0].id)
      const [f, i] = [box(first.querySelector('.screen')), box(first.querySelector('img'))]
      ok(
        '外框和圖照同一個比例',
        Math.abs(f.width / f.height - px[0] / px[1]) < 0.02 &&
          Math.abs(i.width / f.width - tile.w / px[0]) < 0.01 &&
          Math.abs(i.height / f.height - tile.h / px[1]) < 0.01,
        first.innerText.replace(/\n/g, '｜'),
      )
      ok('一張都還沒選，不能丟', sum() === 0 && button('把 0 張').disabled)
      for (const n of [0, 2, 3]) $$('.smalls button')[n].click()
      await wait(100)
      $$('.smalls button')[2].click()
      await wait(100)
      ok(
        '點一下不要，再點一下留著',
        sum() === 2 && $$('.smalls .no').length === 2 && $$('.smalls .no .said').every((e) => e.textContent === '不要'),
      )
      await wait(500)
      await shot('74-太小')
      await press('把 2 張移到垃圾桶…')
      await press('移到垃圾桶', '.sure button')
      await toast('2 張移到垃圾桶了')
      ok('太小的少兩張', tabs()[1] <= start[1] - 2 && (await count()) === all - 2)
      await undo()
      ok('復原後都回來，沒有還選著的', String(tabs()) === String(start) && sum() === 0)

      await press('找不到檔案')
      const rows = () => $$('.astray').map((r) => r.querySelector('.called').textContent)
      const of = (name) => $$('.astray').find((r) => r.textContent.includes(name))
      await until('不見的檔案', () => rows().length === 3)
      ok(
        '拔掉的硬碟只佔一行',
        of('桌布').textContent.includes('硬碟沒接上，3 張') && of('不見1').textContent.includes('檔案已經不在這裡'),
        rows().join('、'),
      )
      await wait(400)
      await shot('75-找不到')
      const buttonIn = (row, text) => [...row.querySelectorAll('button')].find((b) => b.textContent.startsWith(text))
      window.answer = `${cfg.out}/整理/搬走/不見2.jpg`
      buttonIn(of('不見1'), '重新').click()
      await toast('這不是原本那張圖')
      ok('指錯檔案不會認', rows().length === 3)
      window.answer = `${cfg.out}/整理/搬走/不見1.jpg`
      buttonIn(of('不見1'), '重新').click()
      await toast('找回 2 張')
      ok('同一批搬走的一起找回來', rows().length === 1 && (await count()) === all + 2)
      await undo()
      ok('復原後又找不到', rows().length === 3 && (await count()) === all)
      window.answer = null
      buttonIn(of('不見1'), '重新').click()
      await wait(300)
      ok('取消就什麼都不做', rows().length === 3 && !$('.toast'))
      buttonIn(of('桌布'), '從圖庫移除').click()
      await toast('3 張從圖庫移除了')
      ok(
        '整個資料夾一起移除',
        rows().length === 2 && (await call('open')).folders.length === 2 && (await count()) === all - 3,
      )
      await undo()
      await until('資料夾回來', () => rows().length === 3)
      ok(
        '復原後資料夾和圖都在',
        (await call('open')).folders.length === 3 &&
          (await count()) === all &&
          of('桌布').textContent.includes('硬碟沒接上，3 張'),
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
          `最小的視窗也放得下：${text}`,
          ['.tools', '.short', '.bar'].every((q) => $(q).scrollWidth <= $(q).clientWidth) &&
            (text !== '重複' || whole()),
        )
        await shot(`76-最小-${text}`)
      }
      await press('圖庫', '.nav button')
      key('ArrowLeft')
      await wait(200)
      ok('離開後方向鍵還給圖牆', $('.ring') && !$('.pairs'))
    },

    async look() {
      await until('打開', () => $('.start h1') || $$('.tile').length)
      if ($('.start h1')) {
        await call('add', { paths: [cfg.pics] })
        await until('讀完', () => $('.sorter'), 50000)
      }
      await until('圖牆', () => $$('.tile').length > 5)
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
        await until('清單', () => $$('.belt img').length > 5)
        await wait(400)
        await shot(`${cfg.name}-清單`)
        $$('.belt')[1].click()
        await until('合輯頁', () => $('.title') && seen().length)
        await wait(400)
        $$('.plan button')[3].click()
        await wait(300)
        await shot(`${cfg.name}-合輯`)
        press('圖庫')
        await wait(400)
        for (const n of [2, 4, 5, 7]) {
          const [x, y] = middle(seen()[n])
          point('pointerdown', wall(), x, y, { metaKey: true, ctrlKey: true })
          point('pointerup', wall(), x, y)
        }
        await wait(100)
        press('加入合輯')
        await shot(`${cfg.name}-加入`)
        key('Escape')
        await wait(50)
        await call('size', { w: 780, h: 560 })
        await wait(500)
        await shot(`${cfg.name}-窄-選四張`)
        key('Escape')
        click(...middle(seen()[3]))
        await until('選了一張', () => $('.console .main'))
        await wait(200)
        await shot(`${cfg.name}-窄-選一張`)
        const fits = [...$$('.bar > *'), ...$$('.console .line > *')].filter((e) => e.offsetWidth)
        ok(
          '最窄時沒有東西超出去',
          fits.every((e) => e.getBoundingClientRect().right <= innerWidth && e.getBoundingClientRect().left >= 0) &&
            $('.console .line').scrollWidth <= $('.console .line').clientWidth,
        )
        press('合輯')
        await until('清單', () => $$('.belt').length > 1)
        $$('.belt')[1].click()
        await until('合輯頁', () => $('.title') && seen().length)
        await shot(`${cfg.name}-窄-合輯`)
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
          '最小的視窗也放得下',
          ['.tools', '.deck .line'].every((q) => $(q).scrollWidth <= $(q).clientWidth),
        )
        await shot(`${cfg.name}-最小`)
      }
      if (cfg.tidy) {
        $$('.nav button')[3].click()
        await until('整理頁', () => $('.desktop .seg'))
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
        await shot(`${cfg.name}-找圖`)
        key('Escape')
      }
      if (cfg.big) {
        Object.defineProperty(window, 'devicePixelRatio', { value: 2 })
        click(...middle(seen()[2]))
        key(' ')
        for (let i = 0; i < 5; i++) {
          await until('大圖', () => $('.photo img')?.complete && $$('.fact').every((f) => f.lastChild.textContent))
          const ms = await until('清楚的大圖', () => $('.photo .sharp.ready'), 5000).catch(() => null)
          await say(
            `　　 ${$('.side h1').textContent}：${$('.fact').lastChild.textContent}，${ms === null ? '只有縮圖' : `等 ${ms} ms，高 ${$('.photo .sharp').naturalHeight}`}`,
          )
          if (!i) await shot(`${cfg.name}-大圖`)
          key('ArrowRight')
          await wait(50)
        }
      }
    },

    async detail() {
      await until('圖牆', () => $$('.tile').length > 20)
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
      await until('檔案內容換了，牆上也換', () => $(`#${one}`).src.includes(other), 5000)
      await scan([], { done: {} })
      await until('換回來', () => $(`#${one}`).src.includes(old), 5000)
      ok('檔案內容換了，牆上的圖跟著換', old !== other)
      const tile = seen().find((t) => t.naturalWidth > t.naturalHeight * 1.5)
      click(...middle(tile))
      await until('主控台', () => $('.console .main'))
      const soft = $$('.console .soft').map((b) => b.textContent.trim())
      ok(
        '主控台有看大圖和試看',
        soft.some((t) => t.startsWith('看大圖')) && soft.some((t) => t.startsWith('試看')),
        soft.join('、'),
      )
      key(' ')
      await until(
        '大圖',
        () =>
          $('.photo img')?.complete &&
          $$('.fact').every((f) => f.lastChild.textContent) &&
          $$('.near button').length === 4,
      )
      ok('圖庫的主控台收起來了', $$('.console').filter((c) => c.offsetWidth).length === 1)
      await say(
        `　　 ${$$('.fact')
          .map((f) => f.textContent.trim())
          .join('｜')}`,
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
          `裁切框和螢幕 ${n + 1} 同比例`,
          Math.abs(r.width / r.height / a - 1) < 0.01 && inside(),
          $('.frame').textContent.trim(),
        )
      }
      await shot('20-大圖')

      const f = $('.frame')
      f.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))
      await wait(60)
      const x0 = left()
      const [x, y] = middle(f)
      point('pointerdown', f, x, y)
      point('pointermove', f, x - 60, y + 30)
      await wait(60)
      ok('框跟著滑鼠走', Math.abs(left() - (x0 - 60)) < 1.5)
      point('pointermove', f, x - 5000, y)
      await wait(60)
      ok('拖過頭停在邊上', Math.abs(left() - edge()) < 1.5)
      point('pointerup', f, x - 5000, y)
      await shot('21-拖了裁切')
      const name = $('.side h1').textContent
      key('ArrowRight')
      await until('下一張', () => $('.side h1').textContent !== name && $$('.near button').length === 4)
      key('ArrowLeft')
      await until('回到剛剛那張', () => $('.side h1').textContent === name && $$('.near button').length === 4)
      await wait(100)
      ok('記得拖過的位置', Math.abs(left() - edge()) < 1.5)
      const used = $$('.fact')[3].textContent
      key('Enter')
      await until('掛好', () => $('.toast')?.textContent.includes('直立'))
      await until('次數跟著變', () => $$('.fact')[3].textContent !== used)
      f.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }))
      await wait(60)
      ok('點兩下回到中間', Math.abs(left() - x0) < 1.5)

      const was = $('.sheet').getAttribute('aria-activedescendant')
      $$('.near button')[0].click()
      await until('換成相近的那張', () => $('.side h1').textContent !== name)
      for (let i = 0; i < 40; i++) key('ArrowRight')
      await wait(300)
      key('Escape')
      await until('回到圖牆', () => !$('.detail'))
      const now = $('.sheet').getAttribute('aria-activedescendant')
      const r = $(`#${now}`)?.getBoundingClientRect()
      ok('色帶還在', $('.strip').offsetWidth > 100 && $('.strip canvas').width > 100)
      ok('回來時停在最後看的那張', now !== was && r && r.top > 50 && r.bottom < innerHeight - 130)
      key(' ')
      await until('再打開', () => $$('.swatches button').length > 2)
      $$('.swatches button')[0].click()
      await until('照色票找圖', () => !$('.detail') && $('.token') && seen().length)
      ok('照色票找圖', true, $('.token').textContent.trim())
      $('.token').click()
      await wait(400)
      const some = seen()[3]
      const [sx, sy] = middle(some)
      some.dispatchEvent(new MouseEvent('dblclick', { bubbles: true, clientX: sx, clientY: sy }))
      await until('點兩下也能打開', () => $('.side h1') && some.alt.startsWith($('.side h1').textContent))
      $('.back').click()
      await until('按鈕也能回去', () => !$('.detail'))
    },

    async desk() {
      await until('圖牆', () => $$('.tile').length > 20)
      const home = wall().scrollTop
      const all = (await call('open')).tiles
      const names = ['內建顯示器', '34 吋超寬螢幕', '24 吋直立螢幕']
      const now = () => call('screens')
      const hashes = async () => (await now()).map((s) => s.hash)
      const button = (text, where = '.desktop button') =>
        $$(where).find((b) => b.offsetWidth && b.textContent.trim().startsWith(text))
      const press = async (text, where) => (
        await until(`按鈕「${text}」`, () => button(text, where)),
        button(text, where).click()
      )
      const toast = (text) => until(`說「${text}」`, () => $('.toast')?.textContent.includes(text), 5000)
      const undo = async () => (
        $('.toast button').click(),
        await until('復原完', () => !$('.toast'), 5000),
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
      await until('桌面頁', () => $$('.stage .mini').length === 3 && reel().length > 3)
      await until('圖都載到', () => $$('.stage .mini').every((m) => m.style.backgroundImage))
      ok(
        '三個螢幕都標出名字和現在的圖',
        tags().every((t, n) => t === names[n] + some[n * 9 + 3].name),
        tags().join('、'),
      )
      ok(
        '圖庫的主控台收起來了',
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
      ok('螢幕和說明都在主控台上面', inside())
      await shot('60-桌面')

      $$('.stage .mini')[1].click()
      await until('選了超寬螢幕', () => line().includes('34 吋超寬螢幕3440 × 1440'))
      ok('只有選的那個有框', $$('.stage .mini.on').length === 1 && $$('.stage .mini')[1].classList.contains('on'))
      const at = $('.reel').scrollLeft
      const want = hashOf(other(2))
      other(2).click()
      await toast('34 吋超寬螢幕換好了')
      ok(
        '點底片就掛到選的螢幕，別的不動',
        String(await hashes()) === String([start[0], want, start[2]]) && $('.reel').scrollLeft === at,
      )
      ok('底片標出現在這張', hashOf($('.reel button.on')) === want)
      await undo()
      ok('復原', String(await hashes()) === String(start))
      const [one, two] = [other(1), other(3)]
      const last = hashOf(two)
      one.click()
      two.click()
      await toast('換好了')
      await wait(400)
      ok('連點兩張，留下後點的那張', (await hashes())[1] === last)

      const frame = () => box($('.deck .view')).left
      const f0 = frame()
      $('.reel').scrollLeft += 4000
      await wait(300)
      ok(
        '捲底片，色帶上的框跟著走',
        Math.abs(frame() - f0) > 5 && reel().length > 3 && $$('.reel button').length < 60,
        `${$$('.reel button').length} 張在畫面附近`,
      )
      const x0 = $('.reel').scrollLeft
      await call('fling', { x: innerWidth / 2, y: box($('.reel')).y + 40, peak: -2000, ms: 500 })
      await wait(200)
      ok('上下滑也能捲底片', $('.reel').scrollLeft > x0 + 100, `捲了 ${Math.round($('.reel').scrollLeft - x0)}`)
      const s = box($('.deck .strip'))
      point('pointerdown', $('.deck .strip'), s.x + s.width * 0.9, s.y + 10)
      point('pointerup', $('.deck .strip'), s.x + s.width * 0.9, s.y + 10)
      point('pointerleave', $('.deck .strip'), 0, 0)
      await wait(300)
      ok('點色帶就到那裡', Math.abs(frame() + box($('.deck .view')).width / 2 - (s.x + s.width * 0.9)) < 12)

      const each = await hashes()
      await press('全部同一張')
      await wait(500)
      ok(
        '只切換分頁，桌面不會變',
        String(await hashes()) === String(each) && $$('.stage .mini.on').length === 3,
        line(),
      )
      const every = hashOf(other(1))
      other(1).click()
      await toast('三個螢幕都換好了')
      ok(
        '三個螢幕一起換',
        (await hashes()).every((h) => h === every),
      )
      await wait(200)
      await shot('61-全部同一張')
      await undo()
      ok('復原一次，三個都回來', String(await hashes()) === String(each))

      await press('一張橫跨')
      await until('預覽', () => $$('.spread .mini').length === 3)
      await wait(400)
      ok('切到橫跨，桌面還是不變', String(await hashes()) === String(each))
      const lines = () =>
        $$('.spread .mini').every((m) => {
          const [r, g] = [box(m), box($('.shade'))]
          const [w, h] = m.style.backgroundSize.split(' ').map((v, k) => (parseFloat(v) / 100) * [r.width, r.height][k])
          const [x, y] = m.style.backgroundPosition
            .split(' ')
            .map((v, k) => (parseFloat(v) / 100) * [r.width - w, r.height - h][k])
          return [w - g.width, h - g.height, r.x + x - g.x, r.y + y - g.y].every((d) => Math.abs(d) < 1.5)
        })
      ok('每個螢幕裡的圖，和後面整張對得上', lines(), line())
      ok(
        '整張圖都看得到',
        ((g, r) => g.left >= r.left - 1 && g.right <= r.right + 1 && g.top >= r.top - 1 && g.bottom <= r.bottom + 1)(
          box($('.shade')),
          box($('.room')),
        ),
      )
      await shot('62-一張橫跨')
      const count = () => $('.reel > div').offsetWidth
      const long = count()
      await press('只看夠寬的')
      await wait(300)
      ok('只看夠寬的', count() < long && $('.deck .soft.on'), `${long} → ${count()}`)
      if (other(1)) other(1).click()
      await wait(500)
      await shot('63-只看夠寬的')
      await press('只看夠寬的')
      await wait(200)
      const tall = reel().find((b) => box(b).width / box(b).height > 1.4 && box(b).width / box(b).height < 1.9)
      tall.click()
      await until('換一張預覽', () => $('.shade').style.backgroundImage.includes(hashOf(tall)))
      await wait(100)
      const y0 = box($('.spread')).top
      drag($('.spread'), 0, -25)
      await wait(100)
      ok('拖曳調整位置，圖還是對得上', Math.abs(box($('.spread')).top - (y0 - 25)) < 1.5 && lines())
      ok('還沒按按鈕，桌面不變', String(await hashes()) === String(each))
      const id = all.find((t) => t.hash === hashOf(tall)).id
      await press('橫跨三個螢幕')
      await toast('三個螢幕接成一張了')
      let on = await now()
      ok('三個螢幕都是這張的一部分', on.every((s) => s.span && s.image === id) && on[0].focus.y < 0.5)
      await shot('64-橫跨掛好了')
      await undo()
      on = await now()
      ok(
        '復原後桌布和裁切位置都回去',
        String(await hashes()) === String(each) && !on.some((s) => s.image === id && s.focus.y !== 0.5),
      )
      ok('預覽還留著拖過的位置', Math.abs(box($('.spread')).top - (y0 - 25)) < 1.5)
      await press('橫跨三個螢幕')
      await toast('三個螢幕接成一張了')
      on = await now()
      const far = on[1].real.x
      const slide = $('.tools input[type=range]')
      slide.value = 40
      slide.dispatchEvent(new Event('input', { bubbles: true }))
      slide.dispatchEvent(new Event('change', { bubbles: true }))
      await until('間隔變大', async () => Math.abs((await now())[1].real.x - far - 24) < 0.01)
      await wait(200)
      ok('改了間隔，預覽跟著變', lines() && $('.tools').textContent.includes('40 公釐'))
      await press('各掛各的')
      await wait(200)
      ok('說明寫著橫跨', tags().every((t) => t.endsWith('，橫跨三個螢幕')) && !button('調整裁切'), tags()[0])
      await shot('65-橫跨後的桌面')
      $$('.stage .mini')[2].click()
      await wait(50)
      other(2).click()
      await toast('24 吋直立螢幕換好了')
      ok('換掉一個，另外兩個還接著', tags().filter((t) => t.endsWith('，橫跨兩個螢幕')).length === 2, tags().join('、'))

      const album = await call('album_new', { images: some.slice(40, 46).map((t) => t.id), display: '2' })
      call('plugin:event|emit', { event: 'desk', payload: null })
      $$('.stage .mini')[1].click()
      await until('換下一張', () => button('換下一張'))
      const was = await hashes()
      ok('寫著合輯和多久換一次', tags()[1].includes('合輯「') && tags()[1].endsWith('，每天早上換一張'), tags()[1])
      await shot('66-掛著合輯')
      await press('換下一張')
      await toast('換了下一張')
      on = await now()
      ok(
        '只換這個螢幕，照樣輪播',
        on[1].album === album && on[1].hash !== was[1] && on[0].hash === was[0] && on[2].hash === was[2],
      )

      await press('調整裁切')
      await until('大圖', () => $('.photo img')?.complete && $('.side h1') && $('.frame'))
      ok(
        '返回的按鈕寫著桌面',
        $('.back').textContent === '桌面' && $('.frame').textContent.startsWith('34 吋超寬螢幕'),
        $('.frame').textContent,
      )
      drag($('.frame'), 0, -4000)
      await until('桌面跟著裁', async () => (await now())[1].focus.y < 0.5)
      on = await now()
      ok('調了裁切還是繼續輪播', on[1].album === album)
      const kept = await hashes()
      key('Escape')
      await until('回到桌面頁', () => !$('.detail') && $('.desktop'))
      key('Enter')
      key('Backspace')
      key(' ')
      await wait(400)
      ok('回來之後按鍵不會動到桌布', String(await hashes()) === String(kept) && !$('.detail'))
      await call('album_delete', { album })

      await press('套用到所有空間')
      await until('選單', () => $$('.options button').length === 2)
      await shot('67-空間')
      await press('套用到目前的空間')
      await until('改好設定', async () => !(await call('settings')).follow_spaces && button('套用到目前的空間'))
      ok('選了就關起來', !$('.options'))

      await call('size', { w: 780, h: 520 })
      await wait(600)
      ok(
        '最小的視窗也放得下',
        inside() &&
          $('.tools').scrollWidth <= $('.tools').clientWidth &&
          $('.deck .line').scrollWidth <= $('.deck .line').clientWidth,
      )
      ok(
        '色帶下的字沒有超出視窗',
        $$('.deck .mark span').every((m) => box(m).left >= 0 && box(m).right <= innerWidth),
        $$('.deck .mark')
          .map((m) => m.textContent)
          .join('｜'),
      )
      await shot('68-最小')
      await press('一張橫跨')
      await until('預覽', () => $$('.spread .mini').length === 3)
      await wait(400)
      ok(
        '最小的視窗也看得到橫跨',
        lines() &&
          $('.tools').scrollWidth <= $('.tools').clientWidth &&
          $('.deck .line').scrollWidth <= $('.deck .line').clientWidth,
      )
      await shot('69-最小-橫跨')
      await call('size', { w: 1296, h: 776 })
      await call('configure', { settings: { ...(await call('settings')), gap: 16, follow_spaces: true } })
      await press('圖庫', '.nav button')
      await wait(300)
      ok('圖庫停在剛才看的地方', Math.abs(wall().scrollTop - home) < 2)
    },

    async prefs() {
      const rows = () => $$('.groups section:first-of-type > .row').map((r) => r.textContent.trim())
      const row = (name) =>
        $$('.groups section > .row').find((r) => r.querySelector('.cut').textContent.trim().endsWith(name))
      const windows = async () => Object.fromEntries(await call('windows'))
      const said = (text) => until(text, () => $('.toast')?.textContent.includes(text))
      if (me === 'settings') {
        await until('兩個資料夾', () => rows().length === 3 && row('下載').textContent.includes('5 張'))
        await until('視窗打開', async () => (await windows()).settings)
        ok(
          '資料夾、張數、三組設定',
          row('桌布').textContent.includes('6 張') && $$('.groups h2').length === 3 && $$('.switch').length === 3,
          rows().join('｜'),
        )
        ok(
          '不用捲就看得完',
          $('.prefs').scrollHeight <= $('.prefs').clientHeight + 1,
          `${$('.prefs').scrollHeight} / ${$('.prefs').clientHeight}`,
        )
        await wait(300)
        ok('打開時沒有按鈕被框住', !$('button:focus'))
        await shot('80-設定')

        row('下載').querySelector('.pick').click()
        await until('寬度的選單', () => $$('.menu button').length === 4)
        await shot('81-寬度')
        $$('.menu button')[2].click()
        await said('3 張圖從圖庫拿掉了')
        ok(
          '只收夠寬的',
          row('下載').textContent.includes('2 張，只收寬度 2,560 以上的圖'),
          row('下載').textContent.trim(),
        )
        await wait(1200)
        ok('⌘Z 按得到', await call('press', { top: '編輯', item: '復原' }))
        await until(
          '在這個視窗復原',
          () => !$('.toast') && row('下載').textContent.includes('5 張，有新圖就加進來'),
          3000,
        )
        ok('在設定視窗按 ⌘Z，復原的是設定', true)
        await wait(1200)

        row('下載').querySelector('.soft').click()
        await said('移除了「下載」，5 張圖')
        ok('移除資料夾', rows().length === 2)
        await shot('82-移除了')
        await wait(1200)
        $('.toast button').click()
        await until('放回來', () => rows().length === 3 && row('下載').textContent.includes('5 張'))
        ok('移除可以復原', true)
        await wait(1200)

        window.answer = [`${cfg.out}/設定/新的`]
        row('加入其他資料夾').querySelector('.soft').click()
        await said('加了 2 張')
        ok('從這裡加資料夾', rows().length === 4 && row('新的').textContent.includes('2 張'), rows().join('｜'))
        await wait(1200)

        const flip = async (name, look) => {
          const s = row(name).querySelector('.switch')
          const was = s.getAttribute('aria-checked')
          s.click()
          await until(
            `${name}換過去`,
            async () => s.getAttribute('aria-checked') !== was && String(await look()) !== was,
          )
        }
        const set = (k) => async () => (await call('settings'))[k]
        for (const n of [1, 2]) {
          await flip('用電池時暫停輪播', set('battery_pause'))
          await flip('切換空間時補上同一張', set('follow_spaces'))
          await wait(1500)
          if (n === 1) await shot('83-關掉了')
        }
        ok('兩個開關來回都存得住', true)
        ok('登入時啟動一開始是關的', (await call('login_on')) === false)
        await flip('登入時啟動', () => call('login_on'))
        ok('登入時啟動打得開', (await call('login_on')) === true)
        await shot('84-登入時啟動')
        return void call('plugin:window|close', { label: 'settings' })
      }
      await until('第一次的畫面', () => $('.start h1'))
      await call('add', { paths: ['桌布', '下載'].map((d) => `${cfg.out}/設定/${d}`), goal: null })
      const n = (more) =>
        until(`${cfg.total + more} 張`, () => $('.console .line .num')?.textContent === `${cfg.total + more} 張`)
      await until('圖牆', () => $('.sorter'))
      await n(0)
      ok('選單裡有設定', await call('press', { top: 'Seren', item: '設定…' }))
      call('prefs')
      await call('prefs')
      await until('設定視窗', async () => (await windows()).settings)
      ok('連開三次也只有一個', Object.keys(await windows()).length === 2)
      await n(-3)
      ok('主視窗跟著少了三張', true)
      await n(0)
      await n(-5)
      await n(0)
      ok('主視窗跟著移除和復原', true)
      await n(2)
      $$('.nav button')[2].click()
      await until('桌面頁', () => $('.tools .soft')?.textContent.includes('所有空間'))
      await until('桌面頁的選項跟著變', () => $('.tools .soft').textContent.includes('目前的空間'))
      ok('桌面頁的選項跟著變', true)
      await until('設定視窗關掉', async () => !('settings' in (await windows())))
      ok('關掉設定，主視窗還在', (await windows()).main)
    },

    async tray() {
      const windows = async () => Object.fromEntries(await call('windows'))
      const open = async () => !!(await windows()).tray
      const hung = async (n) => (await call('screens'))[n]
      const button = (text) => $$('.tray button').find((b) => b.textContent.includes(text))
      const says = (text) => $('.tray > .cut + .cut')?.textContent.includes(text)
      if (me === 'tray') {
        await until('小視窗打開', open)
        await until('畫好', () => $$('.tray .mini').length === 3)
        await wait(400)
        const r = $('.tray')
        ok(
          '剛好放得下',
          r.scrollHeight <= r.clientHeight && r.scrollWidth <= r.clientWidth,
          `${r.scrollHeight} / ${r.clientHeight}`,
        )
        ok(
          '打開時沒有按鈕被框住，鍵盤在這個視窗',
          !$('button:focus') && (await call('plugin:window|is_focused', { label: 'tray' })),
        )
        ok(
          '沒掛合輯的螢幕不能換下一張',
          button('換下一張').disabled && button('暫停').disabled && button('別再出現').disabled,
        )
        await shot('90-沒掛合輯')
        $$('.tray .mini')[1].click()
        await until('說出合輯', () => says('合輯「輪著看」，'))
        ok('掛著合輯的螢幕', $('.tray > b').textContent === '34 吋超寬螢幕' && !button('換下一張').disabled)
        await shot('91-選單列')

        const was = (await hung(1)).hash
        button('換下一張').click()
        await until('換了一張', async () => (await hung(1)).hash !== was)
        await until('名字跟著變', () => says($('.tray > .cut + .cut').title))
        ok('換下一張', (await hung(0)).hash !== (await hung(1)).hash)
        await wait(400)
        button('暫停').click()
        await until('已暫停', () => says('已暫停') && button('繼續'))
        ok('暫停', (await call('settings')).paused)
        await shot('92-暫停')
        await wait(1500)
        button('繼續').click()
        await until('繼續了', () => !says('已暫停') && button('暫停'))
        ok('繼續', !(await call('settings')).paused)

        await wait(400)
        const bad = await hung(1)
        button('別再出現').click()
        await until('復原的按鈕', () => button('復原，讓「'))
        ok(
          '以後別再出現，馬上換掉',
          (await hung(1)).image !== bad.image && (await call('detail', { image: bad.image })).banned,
        )
        await shot('93-別再出現')
        await wait(400)
        button('復原，讓「').click()
        await until('換回來', async () => (await hung(1)).image === bad.image && button('這張以後'))
        ok('馬上可以復原', !(await call('detail', { image: bad.image })).banned)
        await wait(400)
        button('別再出現').click()
        await until('又一張', () => button('復原，讓「'))
        const other = await call('album_new', { images: [bad.image], display: null })
        const now = (await hung(1)).image
        button('復原，讓「').click()
        await until('讓它再出現', () => button('這張以後'))
        const kept = (await call('album_all')).some((a) => a.id === other)
        ok(
          '之後做過別的事，復原就只讓它再出現',
          kept && (await hung(1)).image === now && !(await call('detail', { image: bad.image })).banned,
        )
        await call('album_delete', { album: other })
        await wait(400)
        button('別再出現').click()
        await until('再按一次', () => button('復原，讓「'))
        key('Escape')
        await until('Esc 收起來', async () => !(await open()))
        ok('Esc 收起來', true)

        await until('再打開', open)
        await wait(300)
        ok('再打開時，剛才的復原不見了', !button('復原') && button('這張以後'))
        await until('按圖示收起來', async () => !(await open()))
        await until('第三次打開', open)
        await wait(400)
        button('在圖庫裡看這張').click()
        await until('自己收起來', async () => !(await open()))
        ok('去看圖庫，小視窗自己收起來', true)
        await until('最後一次打開', open)
        await wait(400)
        return button('結束 Seren').click()
      }
      await until('圖牆', () => $$('.tile').length > 20)
      for (const a of await call('album_all')) await call('album_delete', { album: a.id })
      const { tiles } = await call('open')
      const some = tiles
        .filter((_, k) => k % 150 === 20)
        .slice(0, 6)
        .map((t) => t.id)
      const [first] = await call('screens')
      await call('hang', { display: first.id, image: tiles[7].id })
      const album = await call('album_new', { images: some, display: '2' })
      await call('album_name', { album, name: '輪著看' })
      call('plugin:event|emit', { event: 'desk', payload: null })

      const before = await call('stance')
      const at = await call('poke')
      ok('選單列有圖示', !!at, JSON.stringify(at))
      await until('小視窗打開', open)
      await wait(300)
      const after = await call('stance')
      ok(
        '打開小視窗，不搶走別的 app',
        after.front === before.front && after.active === before.active,
        JSON.stringify([before, after]),
      )
      const { x, y } = await call('plugin:window|outer_position', { label: 'tray' })
      const k = await call('plugin:window|scale_factor', { label: 'tray' })
      ok(
        '就在圖示下面',
        y / k >= at[1] + at[3] && y / k < at[1] + at[3] + 20 && x / k < at[0] + at[2] && x / k + 352 > at[0],
        JSON.stringify([x / k, y / k, at]),
      )

      $$('.nav button')[2].click()
      await until('桌面頁', () => $('.tools'))
      const third = () => $$('.stage .tag')[1]?.textContent ?? ''
      await until('主視窗也知道暫停了', () => third().includes('已暫停'))
      await until('主視窗也知道繼續了', () => third().includes('每天早上換一張'))
      ok('主視窗跟著暫停和繼續', true)
      await until('收起來', async () => !(await open()), 30000)
      await wait(600)
      await call('poke')
      await until('再打開', open)
      await wait(900)
      await call('poke')
      await wait(700)
      ok('再按一次圖示就收起來', !(await open()))
      const banned = []
      for (const id of some) if ((await call('detail', { image: id })).banned) banned.push(id)
      ok('只有一張不再出現', banned.length === 1)
      $$('.nav button')[0].click()
      await until('圖庫', () => $('.search input'))
      type('沒有這種東西')
      await until('篩到一張都沒有', () => !seen().length)
      await call('poke')
      await until('到圖庫看', () => $('.nav .on').textContent.includes('圖庫') && !$('.ring').hidden)
      const shown = (await hung(1)).image
      await until('捲到那張', () =>
        ((r) => r.top > 60 && r.bottom < innerHeight - 140)($('.ring').getBoundingClientRect()),
      )
      ok('選的就是桌面上那張，而且看得到', $('.sheet').getAttribute('aria-activedescendant') === `t${shown}`)
      await shot('94-在圖庫裡看')
      ok('主視窗到前面了', (await call('stance')).active)

      call('plugin:event|emit', { event: 'see', payload: banned[0] })
      await until('選到不再出現的那張', () => $('.sheet').getAttribute('aria-activedescendant') === `t${banned[0]}`)
      key(' ')
      await until('大圖說它不會出現', () => $$('.side .fact').some((f) => f.textContent.includes('不會出現')))
      await shot('95-不會出現')
      $('.side .pick').click()
      await until('恢復了', () => !$('.side .pick'))
      ok('看大圖時可以讓它再出現', !(await call('detail', { image: banned[0] })).banned)
      key('Escape')
      await until('可以復原', () => $('.toast button'))
      call('plugin:event|emit', { event: 'shelf', payload: 'tray' })
      await until('收掉復原', () => !$('.toast button'), 2000)
      ok('別的視窗動過，就不再說可以復原', true)

      const scan = (found, end) =>
        call('plugin:event|emit', {
          event: 'scan',
          payload: { asked: true, found, done: 0, fresh: [], end, filled: null },
        })
      scan(3, null)
      await until('匯入中只看新來的', () => !seen().length)
      call('plugin:event|emit', { event: 'see', payload: banned[0] })
      await until(
        '看得到那張',
        () =>
          !$('.ring').hidden && ((r) => r.top > 60 && r.bottom < innerHeight - 140)($('.ring').getBoundingClientRect()),
      )
      ok('匯入到一半，也能在圖庫裡看那張', $('.sheet').getAttribute('aria-activedescendant') === `t${banned[0]}`)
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
      await until('試看面板', async () => (await windows()).try && !(await is('visible', 'main')))
      await wait(500)
      await call('poke')
      await wait(700)
      ok('試看時點圖示，回到試看面板', !(await open()) && (await is('focused', 'try')))
      await call('plugin:window|close', { label: 'try' })
      await until('主視窗回來', () => is('visible', 'main'))
      ok('網頁沒有錯誤', !errors.length, errors.join('；'))
      await wait(600)
      await call('poke')
      await wait(8000)
      ok('按「結束 Seren」就結束', false)
    },

    async quiet() {
      const windows = async () => Object.fromEntries(await call('windows'))
      if (me === 'tray') {
        await until('小視窗打開', async () => (await windows()).tray)
        await wait(1200)
        return void $$('.tray button')
          .find((b) => b.textContent.includes('打開 Seren'))
          .click()
      }
      if (me === 'settings') {
        await until('找不到的資料夾', () => $('.groups .bad'))
        const row = $('.groups .bad').closest('.row').textContent.trim()
        ok('不見的資料夾看得出來', row.includes('下載') && row.includes('5 張，現在找不到'), row)
        ok('登入時啟動還開著', $('.switch').getAttribute('aria-checked') === 'true')
        await shot('85-找不到資料夾')
        return void call('plugin:window|close', { label: 'settings' })
      }
      await until('圖牆', () => $('.sorter'))
      await wait(1500)
      ok('登入時打開，不跳出視窗，也不在 Dock', !(await windows()).main && !(await call('stance')).dock)
      const before = await call('stance')
      await call('poke')
      await until('小視窗打開', async () => (await windows()).tray)
      await wait(300)
      const after = await call('stance')
      ok('點小視窗也不會啟動整個 app', after.still)
      ok(
        '打開小視窗，前面還是別的 app',
        !before.active && !after.active && !after.dock && after.front === before.front,
        JSON.stringify([before, after]),
      )
      await until('從選單列打開', async () => (await windows()).main)
      await wait(500)
      const s = await call('stance')
      ok('打開後才在 Dock，選單也換成我們的', s.dock && s.active && s.bar, JSON.stringify(s))
      await call('plugin:window|close', { label: 'main' })
      await until('關掉視窗', async () => !(await windows()).main)
      call('reopen')
      await until('點 Dock 圖示就出來', async () => (await windows()).main)
      ok('點 Dock 圖示就出來', true)
      await wait(500)
      await call('press', { top: 'Seren', item: '設定…' })
      await until('設定視窗', async () => (await windows()).settings)
      await until('設定視窗關掉', async () => !('settings' in (await windows())))
    },

    async page() {
      const drop = () => $$('.groups section:first-of-type .soft').find((b) => b.textContent === '移除')
      await until('圖牆', () => $('.sorter'))
      const more = async (text) => {
        $('[aria-label="更多"]').click()
        await until(text, () => $$('.more button').length === 7 && $$('.more button')[5].textContent === text)
      }
      await more('暫停所有輪播')
      await shot('86-更多')
      $$('.more button')[5].click()
      await until('暫停了', async () => (await call('settings')).paused)
      await more('繼續輪播')
      $$('.more button')[5].click()
      await until('繼續了', async () => !(await call('settings')).paused)
      ok('從「更多」暫停和繼續所有輪播', true)
      await more('暫停所有輪播')
      $$('.more button')[6].click()
      await until('設定頁', () => $$('.switch').length === 3 && $('.prefs h1'))
      ok(
        '從「更多」進設定頁，鎖定畫面在這裡',
        !$('.more') &&
          $('.groups').textContent.includes('鎖定畫面跟著螢幕 1 換') &&
          !$('.groups').textContent.includes('空間'),
      )
      await shot('87-設定頁')
      const n = $$('.groups section:first-of-type > .row').length
      for (let i = 1; i < n; i++) {
        drop().click()
        await until('少一個資料夾', () => $$('.groups section:first-of-type > .row').length === n - i)
      }
      await wait(600)
      ok('全部移除後還留在設定頁，也走得出去', $('.prefs') && !$('.start') && $$('.nav button').length === 4)
      await shot('88-沒有資料夾')
      key('z', { ctrlKey: true })
      await until('最後一個回來', () => $$('.groups section:first-of-type > .row').length === 2)
      key('Escape')
      await until('回到圖庫', () => $$('.tile').length > 0 && !$('.prefs'))
      key(',', { ctrlKey: true })
      await until('Ctrl+,', () => $('.prefs'))
      ok('Esc 回圖庫，Ctrl+, 再進來', true)
    },

    async try() {
      const hung = async (n) => (await call('screens'))[n].hash
      const visible = (label) => call('plugin:window|is_visible', { label })
      if (me === 'try') {
        const film = () => $$('.film button')
        await until('面板', () => film().length === 9)
        const screen = $('.trial b').textContent.slice(1, -2)
        const n = ['內建顯示器', '34 吋超寬螢幕', '24 吋直立螢幕'].indexOf(screen)
        await until('主視窗收起來', async () => !(await visible('main')) && (await visible('try')))
        await until('設定視窗也關掉', async () => !(await call('windows')).some((w) => w[0] === 'settings'))
        ok(`在${screen}試看，主視窗和設定都收起來了`, n >= 0)
        const acc = () => getComputedStyle(document.documentElement).getPropertyValue('--acc')
        const [first, color] = [await hung(n), acc()]
        await shot(`30-試看-${n + 1}`)
        ok('焦點不在按鈕上，↩ 才會是留下這張', document.activeElement === $('.trial'))
        for (let i = 0; i < 6; i++) key('ArrowRight')
        await wait(700)
        const last = await hung(n)
        ok(
          '連按六下，桌布換到最後那張',
          last !== first && film()[4].style.backgroundImage.includes(last),
          $('.trial .dim').textContent,
        )
        film()[1].click()
        await wait(500)
        ok('點底片也能換', film()[4].style.backgroundImage.includes(await hung(n)))
        key('ArrowRight')
        if (n === 0) {
          await wait(500)
          ok('試主螢幕時，面板的顏色跟著圖', acc() !== color)
          if (!bad) await say('　　 試到一半直接結束 app')
          return bad ? undefined : call('terminate')
        }
        return key(n === 1 ? 'Escape' : 'Enter')
      }
      await until('圖牆', () => $$('.tile').length > 20)
      const go = async (n) => {
        $$('.minis .mini')[n].click()
        const was = await hung(n)
        call('plugin:event|emit', { event: 'menu', payload: 'try' })
        await until('主視窗收起來', async () => !(await visible('main')))
        await until('主視窗回來', () => visible('main'), 40000)
        await wait(500)
        return was
      }
      wall().scrollTop = wall().scrollHeight * 0.3
      await wait(400)
      click(...middle(seen()[6]))
      const from = $('.sheet').getAttribute('aria-activedescendant')
      await call('prefs')
      await until('設定視窗', async () => (await call('windows')).some((w) => w[0] === 'settings' && w[1]))
      const was = await go(1)
      ok('按 Esc 就換回原本的', (await hung(1)) === was && !$('.toast'))
      ok('回來時選的是最後看的那張', $('.sheet').getAttribute('aria-activedescendant') !== from && !$('.ring').hidden)
      const old = await go(2)
      const kept = await hung(2)
      ok(
        '按 Enter 就留下眼前那張',
        kept !== old && $('.toast')?.textContent.includes('直立'),
        $('.toast')?.textContent.trim(),
      )
      await shot('31-留下之後')
      $('.toast button').click()
      await until('復原一次就回到試看之前', async () => (await hung(2)) === old)
      ok('復原一次就回到試看之前', true)
      await go(0)
    },

    async albums() {
      await until('圖牆', () => $$('.tile').length > 20)
      for (const a of await call('album_all')) await call('album_delete', { album: a.id })
      call('plugin:event|emit', { event: 'desk', payload: null })
      await wait(700)
      const total = (await call('open')).tiles.length.toLocaleString()
      const menu = (id) => call('plugin:event|emit', { event: 'menu', payload: id })
      const button = (text, where = 'button') =>
        $$(where).find((b) => b.offsetWidth && b.textContent.trim().startsWith(text))
      const press = async (text, where) => (
        await until(`按鈕「${text}」`, () => button(text, where)),
        button(text, where).click()
      )
      const toast = (text) => until(`說「${text}」`, () => $('.toast')?.textContent.includes(text), 5000)
      const undo = async () => (
        $('.toast button').click(),
        await until('復原完', () => !$('.toast'), 5000),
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
      await until('合輯清單', () => $('.fresh'))
      ok('還沒有合輯', !$('.belt') && line() === '還沒有合輯' && !$('.search'), line())
      await shot('40-還沒有合輯')
      await press('圖庫', '.nav button')

      wall().scrollTop = wall().scrollHeight * 0.4
      await wait(500)
      const home = wall().scrollTop
      const five = [2, 4, 5, 7, 9].map((n) => seen()[n])
      for (const t of five) cmd(t)
      await wait(100)
      ok('選了五張，都打勾', $$('.check').length === 5 && line().startsWith('已選 5 張') && $('.ring').hidden, line())
      await shot('41-選了五張')
      cmd(five[4])
      await wait(50)
      ok('再點一次就取消', $$('.check').length === 4 && line().startsWith('已選 4 張'))
      menu('all')
      await until('全選', () => line().startsWith(`已選 ${total} 張`))
      ok('全選時只畫看得到的勾', $$('.check').length === $$('.tile').length, `${$$('.check').length} 個`)
      wall().scrollTop += 900
      await wait(400)
      ok('捲到別處也有勾', $$('.check').length === $$('.tile').length)
      wall().scrollTop = home
      await wait(300)
      key('Escape')
      await wait(50)
      ok('Esc 全部取消', !$$('.check').length && $('.sorter'))

      $$('.minis .mini')[1].click()
      const was = (await call('screens'))[1]
      for (const n of [2, 4, 5, 7, 9]) cmd(seen()[n])
      const ids = [2, 4, 5, 7, 9].map((n) => +seen()[n].id.slice(1))
      await press('在34 吋超寬螢幕輪播這 5 張', '.console button')
      await toast('開始輪播這 5 張')
      let now = (await call('screens'))[1]
      ok('在選定的螢幕開始輪播', now.album !== null && ids.includes(now.image) && !$$('.check').length)
      await undo()
      now = (await call('screens'))[1]
      ok('復原後合輯不見，桌布也回來', !(await all()).length && now.album === null && now.hash === was.hash)
      for (const n of [2, 4, 5, 7, 9]) cmd(seen()[n])
      key('Enter')
      await toast('開始輪播這 5 張')
      const first = (await all())[0]
      ok('照選的順序放', String(first.images) === String(ids), first.name)

      const more = seen()[12]
      click(...middle(more))
      menu('into')
      await until('小視窗', () => $('.into'))
      ok('焦點在第一個合輯上', document.activeElement === $('.into button'))
      await shot('42-加入合輯')
      $('.into button').click()
      await toast('1 張加進「未命名 1」了')
      ok('加在最後面', (await all())[0].images.at(-1) === +more.id.slice(1))
      menu('into')
      await until('小視窗', () => $('.into'))
      $('.into button').click()
      await toast('本來就在')
      ok('已經有的不重複', (await all())[0].images.length === 6 && !$('.toast button'))
      menu('into')
      await until('小視窗', () => $('.into'))
      key('Escape')
      await until('Esc 關掉小視窗', () => !$('.into'))
      ok('Esc 只關小視窗，選取還在', !$('.ring').hidden)
      for (const n of [14, 15, 16, 17, 18, 19, 20, 21]) cmd(seen()[n])
      menu('new')
      await until('合輯頁', () => $('.title'))
      await until('等著取名字', () => document.activeElement === $('.title'))
      const typed = (v) => {
        $('.title').value = v
        $('.title').dispatchEvent(new Event('input', { bubbles: true }))
        $('.title').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
      }
      $('.title').value = '夜裡'
      $('.title').dispatchEvent(new Event('input', { bubbles: true }))
      call('plugin:event|emit', { event: 'desk', payload: null })
      await wait(700)
      ok('打字打到一半，畫面更新也不會蓋掉', $('.title').value === '夜裡' && document.activeElement === $('.title'))
      typed('  夜裡的城市  ')
      await until('改好名字', async () => (await all()).some((a) => a.name === '夜裡的城市'))
      ok(
        '選好的九張開成新合輯，名字改好了',
        (await all())[1].images.length === 9 && document.activeElement === wall(),
        $('.title').value,
      )
      await until('圖都到了', () => seen().length === 9 && seen().every((i) => i.complete))
      ok(
        '標題沒有壓到圖',
        $('.plan').getBoundingClientRect().bottom < Math.min(...seen().map((t) => t.getBoundingClientRect().top)),
      )
      ok('色帶只剩這些', line().includes('色帶只剩這個合輯的 9 張') && $('.view').hidden, line())
      await wait(200)
      await shot('43-合輯頁')

      const plan = async () => (await all())[1].plan
      ok(
        '新合輯的預設',
        $('.plan').textContent.trim() === '每天早上 換一張，不照順序，晚上只挑暗的，還沒掛到螢幕上。',
        $('.plan').textContent.trim(),
      )
      await press('不照順序', '.plan button')
      await until('照順序', async () => !(await plan()).shuffle && button('照我排的順序', '.plan button'))
      await press('晚上只挑暗的', '.plan button')
      await until('不分白天晚上', async () => !(await plan()).night_dark && button('不分白天晚上', '.plan button'))
      await press('每天早上', '.plan button')
      await until('選單', () => $$('.menu button').length === 3)
      await shot('44-多久換一次')
      await press('每小時', '.menu button')
      await until('每小時', async () => (await plan()).every === 'hour' && button('每小時', '.plan button'))
      ok('選了就關起來', !$('.menu'))
      await press('還沒掛到螢幕上', '.plan button')
      await until('螢幕選單', () => $$('.menu button').length === 3)
      await press('內建顯示器', '.menu button')
      await toast('內建顯示器開始輪播「夜裡的城市」')
      await press('34 吋超寬螢幕', '.menu button')
      await toast('34 吋超寬螢幕開始輪播')
      await press('24 吋直立螢幕', '.menu button')
      await until('每一個螢幕', () => button('每一個螢幕', '.plan button'))
      const id = (await all())[1].id
      ok(
        '三個螢幕都掛著，圖上標出來',
        (await call('screens')).every((s) => s.album === id) && $$('.use').some((u) => u.textContent === '現在這張'),
        $$('.use')
          .map((u) => u.textContent)
          .join(),
      )
      await shot('45-每一個螢幕')
      const kept = (await call('screens'))[2].hash
      await press('24 吋直立螢幕', '.menu button')
      await toast('24 吋直立螢幕停在現在這張')
      ok('拿下來的留著現在那張', (await call('screens'))[2].album === null && (await call('screens'))[2].hash === kept)
      await wait(50)
      point('pointerdown', $('.menu').previousElementSibling, 5, 5)
      await until('點外面就關', () => !$('.menu'))
      await press('暫停輪播', '.head button')
      await until('暫停', async () => (await plan()).paused && button('開始輪播', '.head button'))
      await press('開始輪播', '.head button')
      await until('繼續', async () => !(await plan()).paused && button('暫停輪播', '.head button'))

      const o0 = (await all())[1].images
      ok('畫面上照合輯的順序', String(order()) === String(o0))
      const [a, z] = [$(`#t${o0[6]}`), $(`#t${o0[1]}`)].map((e) => e.getBoundingClientRect())
      point('pointerdown', wall(), a.x + a.width / 2, a.y + a.height / 2)
      point('pointermove', wall(), a.x + a.width / 2 + 20, a.y + a.height / 2)
      point('pointermove', wall(), z.x + 10, z.y + z.height / 2)
      await wait(100)
      const s = $('.slot').getBoundingClientRect()
      ok('看得到會插在哪裡', !$('.slot').hidden && Math.abs(s.x + 2 - z.x) < 6 && Math.abs(s.height - z.height) < 1)
      await shot('46-排順序')
      point('pointerup', wall(), z.x + 10, z.y + z.height / 2)
      await toast('順序排好了')
      const o1 = (await all())[1].images
      ok(
        '第七張排到第二',
        String(o1) === String([o0[0], o0[6], o0[1], o0[2], o0[3], o0[4], o0[5], o0[7], o0[8]]) && $('.slot').hidden,
      )
      await undo()
      await until('順序回來', () => String(order()) === String(o0), 3000)

      cmd(seen()[0])
      cmd(seen()[1])
      await wait(50)
      await shot('47-在合輯裡選兩張')
      key('Backspace')
      await toast('2 張從「夜裡的城市」拿掉了')
      ok('拿掉兩張', (await all())[1].images.length === 7 && seen().length === 7 && !$$('.check').length)
      await undo()
      ok('復原後位置也一樣', String((await all())[1].images) === String(o0))

      click(...middle(seen()[0]))
      key(' ')
      await until('大圖', () => $('.side h1'))
      ok('返回的按鈕寫著合輯的名字', $('.back').textContent === '夜裡的城市')
      const names = new Set()
      for (let i = 0; i < 9; i++) {
        names.add($('.side h1').textContent)
        key('ArrowRight')
        await wait(20)
      }
      ok('翻九張就繞一圈', names.size === 9)
      menu('into')
      await until('在大圖也能加入合輯', () => $('.into.high'))
      await shot('48-大圖加入合輯')
      key('Escape')
      await wait(50)
      key('Escape')
      await until('回到合輯', () => !$('.detail') && $('.title'))

      key('Escape')
      await wait(50)
      key('Escape')
      await until('清單', () => $$('.belt').length === 2)
      await until('清單的圖', () => $$('.belt img').every((i) => i.complete && i.naturalWidth))
      const texts = $$('.about').map((b) => [...b.children].map((c) => c.textContent).join('｜'))
      ok(
        '清單寫著在哪裡輪播',
        texts[0] === '未命名 1｜6 張｜' && texts[1] === '夜裡的城市｜9 張｜正在內建顯示器和34 吋超寬螢幕輪播',
        texts.join('、'),
      )
      ok('色帶標出放進合輯的', line() === '高的線是已經放進合輯的' && !$$('.mark').length && $('.view').hidden)
      await shot('49-合輯清單')
      $$('.belt')[0].dispatchEvent(new PointerEvent('pointerenter'))
      await until('滑過去只標這個', () => line() === '「未命名 1」在圖庫裡的位置')
      $$('.belt')[0].dispatchEvent(new PointerEvent('pointerleave'))

      // Retina 上座標還是點
      const ratio = devicePixelRatio
      Object.defineProperty(window, 'devicePixelRatio', { value: 2, configurable: true })
      const drop = (type, at) =>
        call('plugin:event|emit', {
          event: `tauri://drag-${type}`,
          payload: { paths: [`${cfg.out}/桌布`], position: { x: at[0], y: at[1] } },
        })
      await drop('enter', middle($$('.belt')[0]))
      await until('說會放進哪裡', () => $('.drop')?.textContent === '放開就放進「未命名 1」')
      await drop('over', middle($('.fresh')))
      await until('空白的地方是開新的', () => $('.drop')?.textContent === '放開就開一個新合輯')
      await drop('drop', middle($$('.belt')[0]))
      await toast('加進「未命名 1」了')
      ok('拖進來的圖放進合輯', (await all())[0].images.length > 6 && !$('.drop'), $('.toast').textContent)
      await undo()
      await drop('drop', middle($('.fresh')))
      await until('打開新的合輯', () => $('.title')?.value === '未命名 2')
      Object.defineProperty(window, 'devicePixelRatio', { value: ratio, configurable: true })
      ok('開了一個新合輯裝它們', (await all())[2].images.length >= 3)
      await until('讀完', () => !line().includes('正在讀取'))

      await press('刪除合輯', '.head button')
      await toast('「未命名 2」刪掉了')
      ok('回到清單', $$('.belt').length === 2)
      await undo()
      await until('又回來了', () => $$('.belt').length === 3)
      $$('.belt')[1].click()
      await until('打開正在輪播的', () => $('.title')?.value === '夜裡的城市')
      const before = (await call('screens')).map((s) => s.hash)
      await press('刪除合輯', '.head button')
      await toast('「夜裡的城市」刪掉了')
      let after = await call('screens')
      ok(
        '刪掉正在輪播的，桌布留著',
        after.every((s) => s.album === null) && String(after.map((s) => s.hash)) === String(before),
      )
      await undo()
      after = await call('screens')
      ok(
        '復原後接著輪播',
        after[0].album === id && after[1].album === id && String(after.map((s) => s.hash)) === String(before),
      )

      await press('新增空合輯')
      await until('空的合輯頁', () => $('.none') && document.activeElement === $('.title'))
      ok('空的不能掛', button('在', '.head button.main').disabled)
      await shot('50-空合輯')
      await press('到圖庫選圖')
      await until('回到圖庫', () => $('.search'))
      await wait(300)
      ok(
        '圖庫停在剛才看的地方',
        Math.abs(wall().scrollTop - home) < 2 && !$('.view').hidden,
        `${Math.round(wall().scrollTop)}`,
      )

      const visible = () => call('plugin:window|is_visible', { label: 'main' })
      call('plugin:window|close', { label: 'main' })
      await until('視窗收起來', async () => !(await visible()))
      await wait(200)
      call('reopen')
      await until('點 Dock 圖示又回來', visible)
      ok('關視窗只是收起來，還能再打開', true)
    },

    async turn() {
      const { tiles } = await call('open')
      const was = ['1.', '2.', '3.'].map((n) => tiles.find((t) => t.name.startsWith(n)).hash)
      await until('補換一張', async () => (await call('screens'))[0].hash !== was[0], 8000)
      await wait(800)
      const s = await call('screens')
      ok('打開就補換，兩個螢幕換成同一輪的圖', s[0].album !== null && s[1].album === s[0].album && s[1].hash !== was[1])
      ok('沒掛合輯的不動', s[2].album === null && s[2].hash === was[2])
      await until('介面也跟著換', () => $$('.minis .mini')[0].style.backgroundImage.includes(s[0].hash))
      ok('介面也跟著換', true)
    },

    async stuck() {
      await until('圖牆', () => $$('.tile').length > 20)
      const shown = async () => (await call('screens')).map((s) => s.hash).join()
      click(...middle(seen()[6]))
      for (const n of [1, 2]) {
        const was = await shown()
        call('plugin:event|emit', { event: 'menu', payload: 'try' })
        await until('說出原因', () => $('.toast')?.textContent.includes('讀不到試看的資料'))
        await until('換回原本的桌布', async () => (await shown()) === was)
        await wait(500)
        ok(`面板打不開就還原（第 ${n} 次）`, await call('plugin:window|is_visible', { label: 'main' }))
        await until('訊息收起來', () => !$('.toast'), 15000)
      }
    },

    async full() {
      const is = (what, label) => call(`plugin:window|is_${what}`, { label })
      if (me === 'try') {
        await until(
          '主視窗離開全螢幕並收起來',
          async () => !(await is('visible', 'main')) && !(await is('fullscreen', 'main')),
        )
        await wait(800)
        ok('面板看得到', await is('visible', 'try'))
        key('ArrowRight')
        await wait(500)
        return void call('plugin:window|close', { label: 'try' })
      }
      await until('圖牆', () => $$('.tile').length > 20)
      await call('full', { on: true })
      await until('全螢幕', () => is('fullscreen', 'main'))
      await wait(1500)
      const was = (await call('screens')).map((s) => s.hash).join()
      click(...middle(seen()[6]))
      call('plugin:event|emit', { event: 'menu', payload: 'try' })
      await until('主視窗收起來', async () => !(await is('visible', 'main')))
      await until('關掉面板就回到全螢幕', async () => (await is('visible', 'main')) && (await is('fullscreen', 'main')))
      await wait(800)
      ok('關掉面板就回到全螢幕，桌布也換回來', (await call('screens')).map((s) => s.hash).join() === was)
      // 進全螢幕的動畫還沒走完時，macOS 會當作沒聽到，所以隔一陣子再說一次
      let n = 0
      await until('離開全螢幕', async () => {
        if (n++ % 60 === 0) await call('full', { on: false })
        return !(await is('fullscreen', 'main'))
      })
      await wait(800)
    },
  }
  if (me === 'try' && cfg.run !== 'try' && cfg.run !== 'full') return
  if (me === 'settings' && !['prefs', 'quiet'].includes(cfg.run)) return
  if (me === 'tray' && !['tray', 'quiet'].includes(cfg.run)) return
  try {
    await run[cfg.run]()
  } catch (e) {
    bad++
    await say(`壞了 ${e.message}`)
    await shot(`${cfg.run}-出錯-${me}`).catch(() => {})
  }
  ok('網頁沒有錯誤', !errors.length, errors.join('；'))
  if (me !== 'main' && !bad) return
  await wait(50)
  await call('quit', { code: bad ? 1 : 0 })
})
