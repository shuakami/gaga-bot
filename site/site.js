const reduced = matchMedia('(prefers-reduced-motion: reduce)')

// 保留浏览器对新标签页、下载链接和修饰键的处理。
function localAnchor(event) {
  if (
    event.defaultPrevented ||
    event.button ||
    event.metaKey ||
    event.ctrlKey ||
    event.altKey ||
    event.shiftKey
  )
    return
  const link = event.target.closest('a[href]:not([download])')
  if (!link || !link.hash || (link.target && link.target !== '_self')) return
  if (link.href.split('#')[0] === location.href.split('#')[0]) return link
}

function initNavigation(header) {
  const menu = header.querySelector('.menu')
  const nav = header.querySelector('nav')
  const compact = matchMedia('(max-width: 760px)')

  function setOpen(open, animate = false) {
    if (open === header.classList.contains('open')) return
    header.classList.toggle('disclose', animate && !reduced.matches)
    header.classList.toggle('open', open)
    menu.setAttribute('aria-expanded', String(open))
    menu.setAttribute('aria-label', open ? '收起导航' : '展开导航')
    nav.inert = !open && compact.matches
  }

  // 窄屏把链接放到菜单按钮之后，让 Tab 顺序与页面一致。
  function placeNav() {
    setOpen(false)
    header.classList.remove('disclose')
    if (compact.matches) menu.after(nav)
    else header.querySelector('.brand').after(nav)
    nav.inert = compact.matches
  }
  placeNav()
  compact.addEventListener('change', placeNav)
  menu.addEventListener('click', (event) => {
    setOpen(!header.classList.contains('open'), true)
  })
  nav.addEventListener('click', (event) => {
    if (!event.target.closest('a') || !header.classList.contains('open')) return
    const link = localAnchor(event)
    setOpen(false, true)
    if (!link || reduced.matches) return
    event.preventDefault()
    // 等导航收起，锚点位置稳定后再交给浏览器滚动。
    Promise.allSettled(nav.getAnimations().map((animation) => animation.finished)).then(() => {
      if (!header.classList.contains('open')) location.assign(link.href)
    })
  })
  header.addEventListener('keydown', (event) => {
    if (event.key === 'Escape' && header.classList.contains('open')) {
      setOpen(false)
      menu.focus({ preventScroll: true })
    }
  })
  document.addEventListener('focusin', (event) => {
    if (event.target.closest('.doc-search')) setOpen(false)
  })
  document.addEventListener('click', (event) => {
    if (!header.contains(event.target)) setOpen(false, event.detail > 0 && !event.target.closest('a'))
  })
  window.addEventListener('pagehide', () => setOpen(false))
}
document.querySelectorAll('header').forEach(initNavigation)

// 成功时只切换图标，避免按钮宽度变化带动旁边的文字。
function attachCopy(button, source, getText) {
  const symbol = document.createElement('i')
  symbol.className = 'copy-symbol'
  symbol.setAttribute('aria-hidden', 'true')
  button.append(symbol)
  const status = document.createElement('span')
  status.className = 'copy-status'
  status.setAttribute('role', 'status')
  button.after(status)
  let timer
  function reset() {
    clearTimeout(timer)
    button.removeAttribute('data-copied')
    button.removeAttribute('data-manual')
    status.textContent = ''
  }
  button.addEventListener('click', async (event) => {
    const value = getText()
    let success = false
    try {
      await navigator.clipboard.writeText(value)
      success = true
    } catch {
      const area = document.createElement('textarea')
      area.value = value
      area.style.cssText = 'position:fixed;inset:0 auto auto 0;opacity:0'
      document.body.append(area)
      area.select()
      try {
        success = document.execCommand('copy')
      } catch {}
      area.remove()
      button.focus({ preventScroll: true })
      if (!success) {
        if (source instanceof HTMLTextAreaElement) {
          source.hidden = false
          source.focus()
          source.select()
        } else getSelection()?.selectAllChildren(source)
      }
    }
    if (getText() !== value) return
    button.toggleAttribute('data-instant', !event.detail)
    button.toggleAttribute('data-copied', success)
    button.toggleAttribute('data-manual', !success)
    status.textContent = success ? '已复制' : '已选中，请手动复制'
    clearTimeout(timer)
    timer = setTimeout(reset, success ? 1600 : 3000)
  })
  return reset
}

// 仅在示例区进入视口时加载选中的推送原图。
function initGallery() {
  const picker = document.querySelector('.picker')
  const trigger = picker.querySelector('.trigger')
  const list = picker.querySelector('[role=listbox]')
  const options = [...list.children]
  const compact = matchMedia('(max-width: 760px)')
  const daily = 4
  const available = () => (compact.matches ? options : options.slice(daily))
  const slides = document.querySelector('.slides')
  const steps = document.querySelector('.steps')
  const copy = document.querySelector('.copy-command')
  const code = copy.querySelector('code')
  const resetCopy = attachCopy(copy, code, () => code.textContent)
  list.onmousedown = (e) => e.preventDefault()
  const wrap = (i) => (i + options.length) % options.length
  let active = 0
  let inRange = false
  const asset = (key) =>
    'assets/' + key + (document.documentElement.dataset.reader === 'dark' ? '-dark.png' : '.png')
  const cards = options.map((option, i) => {
    const name = option.firstElementChild.textContent
    const key = option.dataset.key
    const img = i ? new Image() : slides.firstElementChild
    img.draggable = false
    img.alt = name + '，' + option.dataset.description
    img.dataset.card = key
    img.fetchPriority = 'low'
    img.decoding = 'async'
    img.loading = 'lazy'
    if (i) {
      img.hidden = true
      slides.append(img)
    }
    const tab = document.createElement('button')
    tab.append(option.firstElementChild.cloneNode(true), option.lastElementChild.cloneNode(true))
    if (i < daily) steps.append(tab)
    tab.onclick = () => show(i)
    option.onclick = () => {
      close(true)
      show(i)
    }
    return { name, tab, img, option }
  })
  const original = document.querySelector('.original')
  document.querySelector('.previous').onclick = () => show(active - 1)
  document.querySelector('.following').onclick = () => show(active + 1)
  function loadPreview() {
    const { option, img } = cards[active]
    const url = asset(option.dataset.key)
    original.href = url
    if (inRange && img.getAttribute('src') !== url) img.src = url
  }
  function show(index) {
    const before = active
    active = wrap(index)
    const { name, option, img } = cards[active]
    loadPreview()
    original.setAttribute('aria-label', '查看' + name + '原图（新标签页）')
    document.querySelector('.count').textContent = active + 1 + ' / ' + cards.length
    for (const [i, card] of cards.entries()) {
      card.img.hidden = i !== active
      card.tab.setAttribute('aria-pressed', String(i === active))
      card.tab.tabIndex = i === (active < daily ? active : 0) ? 0 : -1
      card.option.hidden = !compact.matches && i < daily
      card.option.setAttribute('aria-selected', String(i === active))
    }
    const more = active >= daily
    trigger.toggleAttribute('data-selected', more)
    trigger.firstElementChild.textContent = compact.matches || more ? name : '更多推送'
    trigger.setAttribute('aria-label', '选择推送类型，' + name)
    if (!reduced.matches && active !== before) {
      img.getAnimations().forEach((animation) => animation.cancel())
      img.animate(
        [
          { opacity: 0.5, transform: 'translateY(4px)' },
          { opacity: 1, transform: 'none' },
        ],
        { duration: 190, easing: 'cubic-bezier(.23,1,.32,1)' },
      )
    }
    document.querySelector('.caption p').textContent = option.dataset.description
    resetCopy()
    code.textContent = option.dataset.command
    copy.setAttribute('aria-label', '复制单聊指令 ' + code.textContent)
  }
  function close(restore = false) {
    list.hidden = true
    trigger.setAttribute('aria-expanded', 'false')
    if (restore) trigger.focus({ preventScroll: true })
  }
  function open() {
    list.hidden = false
    trigger.setAttribute('aria-expanded', 'true')
    const rect = trigger.getBoundingClientRect()
    const above = rect.top - 16,
      below = innerHeight - rect.bottom - 16
    const up = below < Math.min(list.scrollHeight, 390) && above > below
    list.classList.toggle('above', up)
    list.style.maxHeight = Math.max(100, up ? above : below) + 'px'
    const selected = options[active].hidden ? available()[0] : options[active]
    selected.focus({ preventScroll: true })
    list.scrollTop = selected.offsetTop - list.clientHeight / 2 + 20
    if (!reduced.matches)
      list.animate(
        [
          { opacity: 0, transform: 'scale(.97)' },
          { opacity: 1, transform: 'scale(1)' },
        ],
        { duration: 165, easing: 'cubic-bezier(.23,1,.32,1)' },
      )
  }
  trigger.onclick = () => (list.hidden ? open() : close(true))
  document.addEventListener('pointerdown', (event) => {
    if (!picker.contains(event.target)) close()
  })
  picker.addEventListener('focusout', (event) => {
    if (!picker.contains(event.relatedTarget)) close()
  })
  picker.onkeydown = (event) => {
    if (event.key === 'Escape') return close(true)
    const items = available()
    const index = items.indexOf(document.activeElement)
    const next = {
      ArrowDown: (index + 1) % items.length,
      ArrowUp: (index + items.length - 1) % items.length,
      Home: 0,
      End: items.length - 1,
    }[event.key]
    if (next === undefined) return
    event.preventDefault()
    if (list.hidden) open()
    else items[next].focus()
  }
  for (const el of [slides, steps]) {
    el.onkeydown = (event) => {
      const total = el === steps ? daily : cards.length
      const current = el === steps ? [...steps.children].indexOf(event.target) : active
      const next = {
        ArrowDown: el === steps ? (current + 1) % total : undefined,
        ArrowUp: el === steps ? (current + total - 1) % total : undefined,
        ArrowRight: (current + 1) % total,
        ArrowLeft: (current + total - 1) % total,
        Home: 0,
        End: total - 1,
      }[event.key]
      if (next === undefined) return
      event.preventDefault()
      show(next)
      const target = el === slides ? slides : cards[active].tab
      target.focus({ preventScroll: true })
    }
  }
  let start = null
  slides.addEventListener('pointerdown', (e) => {
    if (!e.isPrimary || e.button !== 0) return
    start = e.clientX
  })
  slides.addEventListener('pointermove', (e) => {
    if (start === null || !e.isPrimary) return
    const distance = e.clientX - start
    if (Math.abs(distance) > 7) {
      slides.setPointerCapture(e.pointerId)
      slides.style.setProperty('--drag', distance + 'px')
      slides.classList.add('dragging')
    }
  })
  slides.addEventListener('pointerup', (e) => {
    if (start === null || !e.isPrimary) return
    resetDrag()
    const delta = start - e.clientX
    if (Math.abs(delta) > 32) show(active + Math.sign(delta))
    start = null
  })
  function resetDrag() {
    slides.classList.remove('dragging')
    slides.style.removeProperty('--drag')
  }
  slides.onpointercancel = slides.onpointerleave = () => {
    start = null
    resetDrag()
  }
  compact.addEventListener('change', () => {
    close()
    show(active)
  })
  const previewObserver = new IntersectionObserver(
    ([entry]) => {
      inRange = entry.isIntersecting
      if (inRange) loadPreview()
    },
    { rootMargin: '80px' },
  )
  previewObserver.observe(slides)
  window.addEventListener('themechange', loadPreview)
  show(0)
}

// 画布始终使用推送模板的 780px 坐标系，让文字和 SVG 由浏览器直接栅格化。
function initWall() {
  const field = document.querySelector('.field')
  const plane = field.querySelector('.plane')
  const camera = plane.parentElement
  const pause = document.querySelector('.motion')
  const root = plane.shadowRoot
  if (!root) return

  const stack = document.createElement('div')
  stack.className = 'stack'
  root.append(stack)
  let fading
  const entrance = []
  // 只淡出旧配色这一层。两层共用同一套相机坐标，过渡期间仍可滚动。
  function syncPalette() {
    fading?.remove()
    fading = null
    if (visible && !reduced.matches && !entrance.length) {
      const old = stack.cloneNode(true)
      root.append(old)
      fading = old
      const fade = old.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 220, easing: 'ease-out' })
      fade.onfinish = () => {
        old.remove()
        if (fading === old) fading = null
      }
    }
    stack.toggleAttribute('data-dark', document.documentElement.dataset.reader === 'dark')
  }

  const samples = root.querySelector('.samples')
  const names = ['day', 'next', 'evening', 'week', 'changes', 'notice', 'exam', 'sports', 'military']
  const cards = names.map((name) => samples.querySelector('[data-card="' + name + '"]'))
  const width = cards[0].offsetWidth
  const gap = 32
  const step = width + gap
  const perspective = 6000
  const tilt = 18
  const roll = 13
  const radians = Math.PI / 180
  const cosTilt = Math.cos(tilt * radians)
  const sinTilt = Math.sin(tilt * radians)
  const cosRoll = Math.cos(roll * radians)
  const sinRoll = Math.sin(roll * radians)
  const mod = (n, m) => ((n % m) + m) % m
  const sequence = [1, 5, 6, 0, 8, 4, 2, 7, 3]
  const offsets = [-96, 0, 78, -118, 52, 165, -76, 116, -78]
  // 在倾斜平面中为视口四周各留一格余量，防止快速拖动露出空白。
  const grid = 160
  const reachX = width / 2 + 1300
  const reachY = 1020
  const tiles = new Map()
  let columns, period, heights
  let x = 0,
    y = 0,
    scale = 1,
    cellX,
    cellY,
    frame = 0,
    prev = 0,
    visible = false
  let drag = null,
    vx = 0,
    vy = 0,
    paused = reduced.matches,
    holdUntil = 0

  // 字体替换时只更新坐标，不重建正在拖动的卡片。
  function layout() {
    const sizes = cards.map((card) => card.offsetHeight)
    if (heights && sizes.every((h, i) => h === heights[i])) return
    heights = sizes
    period = heights.reduce((sum, h) => sum + h + gap, 0)
    columns = sequence.map((_, col) => {
      const order = sequence.map((_, i) => sequence[mod(i + col * 3, sequence.length)])
      order.splice(order.indexOf(col), 1)
      order.unshift(col)
      let top = offsets[col] - heights[col] / 2
      return order.map((key) => {
        const item = { key, top, h: heights[key] }
        top += item.h + gap
        return item
      })
    })
    cellX = undefined
    paint()
  }

  // 仅保留视口和一圈缓冲区。越过网格边界才增删节点。
  function fill() {
    const gridX = Math.round(x / grid) * grid
    const gridY = Math.floor(y / grid)
    if (cellX === gridX && cellY === gridY) return
    cellX = gridX
    cellY = gridY
    const wanted = new Set()
    const first = Math.ceil((-reachX - gridX) / step)
    const last = Math.floor((reachX - gridX) / step)
    for (let col = first; col <= last; col++) {
      for (const item of columns[mod(col + 1, columns.length)]) {
        const top = mod(item.top + y + reachY + item.h, period) - reachY - item.h - y
        if (top + y > reachY) continue
        const id = col + ',' + item.key
        wanted.add(id)
        let tile = tiles.get(id)
        if (!tile) {
          tile = cards[item.key].cloneNode(true)
          tile.style.left = col * step - width / 2 + 'px'
          stack.append(tile)
          tiles.set(id, tile)
        }
        tile.style.top = Math.round(top) + 'px'
      }
    }
    for (const [id, tile] of tiles) {
      if (wanted.has(id)) continue
      tile.remove()
      tiles.delete(id)
    }
  }

  function enter() {
    if (reduced.matches || window.scrollY > field.offsetHeight) return
    for (const tile of tiles.values()) {
      const distance = Math.abs(parseFloat(tile.style.left) + width / 2)
      const row = Math.abs(parseFloat(tile.style.top) + heights[names.indexOf(tile.dataset.card)] / 2)
      if (distance > step || row > 1120) continue
      entrance.push(
        tile.animate(
          [
            { opacity: 0, transform: 'translate3d(0, 48px, 0)' },
            { opacity: 1, transform: 'none' },
          ],
          {
            duration: 640,
            delay: 70 + Math.min(140, distance * 0.07 + row * 0.09),
            easing: 'cubic-bezier(.2,.85,.25,1)',
            fill: 'backwards',
          },
        ),
      )
    }
    Promise.allSettled(entrance.map((animation) => animation.finished)).then(() => {
      entrance.length = 0
    })
  }

  function paint() {
    if (Math.abs(x) > step * columns.length) x %= step * columns.length
    if (Math.abs(y) > period) y %= period
    fill()
    plane.style.transform = 'translate3d(' + x + 'px,' + y + 'px,0)'
  }
  function resize() {
    scale = Math.max(field.clientWidth / 2070, field.clientHeight / 1060)
    camera.style.transform = `scale(${scale}) perspective(${perspective}px) rotateX(${tilt}deg) rotateZ(-${roll}deg)`
  }

  function run() {
    if (!frame && visible && !document.hidden && !drag && !paused) frame = requestAnimationFrame(tick)
  }
  function tick(now) {
    frame = 0
    const dt = Math.min(48, now - (prev || now))
    prev = now
    const decay = Math.exp(-dt / 240)
    vx *= decay
    vy *= decay
    x += dt * (vx - (now >= holdUntil ? 0.032 : 0))
    y += dt * vy
    paint()
    run()
  }
  function toggle(value) {
    paused = value
    pause.textContent = paused ? '继续滚动' : '暂停滚动'
    if (paused) {
      cancelAnimationFrame(frame)
      frame = 0
      vx = vy = 0
    } else {
      holdUntil = 0
      run()
    }
  }
  // 反投影指针，让鼠标和手指始终贴着按下的那张卡片。
  function point(event) {
    const { left, top, width: w, height: h } = field.getBoundingClientRect()
    const u = (event.clientX - left - w / 2) / scale,
      v = (event.clientY - top - h / 2) / scale
    const b = v / (cosTilt + (v * sinTilt) / perspective)
    const a = u * (1 - (b * sinTilt) / perspective)
    return {
      x: a * cosRoll - b * sinRoll,
      y: b * cosRoll + a * sinRoll,
      t: event.timeStamp,
    }
  }
  field.onpointerdown = (e) => {
    if (!e.isPrimary || e.button || !scale) return
    field.setPointerCapture(e.pointerId)
    cancelAnimationFrame(frame)
    frame = 0
    for (const animation of entrance) animation.finish()
    drag = { last: point(e), x: e.clientX, y: e.clientY }
    vx = vy = 0
  }
  field.onpointermove = (e) => {
    if (!drag || !e.isPrimary) return
    const p = point(e)
    const dx = p.x - drag.last.x,
      dy = p.y - drag.last.y
    const dt = Math.max(5, p.t - drag.last.t)
    x += dx
    y += dy
    vx = 0.6 * vx + (0.4 * dx) / dt
    vy = 0.6 * vy + (0.4 * dy) / dt
    drag.last = p
    paint()
  }
  function release(e) {
    if (!drag || !e.isPrimary) return
    const tap = Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 6
    if (tap || paused || reduced.matches || e.timeStamp - drag.last.t > 80) vx = vy = 0
    drag = null
    holdUntil = performance.now() + 1300
    run()
  }
  field.onlostpointercapture = field.onpointercancel = field.onpointerup = release
  field.onkeydown = (e) => {
    const delta = { ArrowLeft: [160, 0], ArrowRight: [-160, 0], ArrowUp: [0, 160], ArrowDown: [0, -160] }[
      e.key
    ]
    if (delta) {
      e.preventDefault()
      x += delta[0]
      y += delta[1]
      paint()
      holdUntil = performance.now() + 1600
    } else if (e.key === ' ') {
      e.preventDefault()
      toggle(!paused)
    }
  }
  const observeCards = new ResizeObserver(layout)
  cards.forEach((card) => observeCards.observe(card))
  new ResizeObserver(resize).observe(field)
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting
    prev = 0
    run()
  }).observe(field)
  document.addEventListener('visibilitychange', () => {
    prev = 0
    run()
  })

  reduced.addEventListener('change', () => {
    if (reduced.matches) for (const animation of entrance) animation.finish()
    toggle(reduced.matches)
  })
  pause.onclick = () => toggle(!paused)
  syncPalette()
  window.addEventListener('themechange', syncPalette)
  resize()
  layout()
  enter()
  toggle(paused)
  pause.hidden = false
}
if (document.querySelector('.library')) {
  initWall()
  initGallery()
}
