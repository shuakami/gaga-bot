const reduced = matchMedia('(prefers-reduced-motion: reduce)')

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
    setOpen(!header.classList.contains('open'), event.detail > 0)
  })
  nav.addEventListener('click', (event) => {
    if (event.target.closest('a')) setOpen(false)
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

// 示例和画布共用图片，交互各自独立。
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
  const asset = (key) =>
    'assets/' + key + (document.documentElement.dataset.reader === 'dark' ? '-dark.png' : '.png')
  const cards = options.map((option, i) => {
    const name = option.firstElementChild.textContent
    const key = option.dataset.key
    const img = i ? new Image() : slides.firstElementChild
    img.draggable = false
    img.alt = name + '，' + option.dataset.description
    img.dataset.card = key
    img.src = asset(key)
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
  function show(index) {
    const before = active
    active = wrap(index)
    const { name, option, img } = cards[active]
    original.href = img.src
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
  // 直接替换画布中已有的卡片，保留当前偏移量、滚动速度和选中项。
  window.addEventListener('themechange', () => {
    for (const image of document.querySelectorAll('img[data-card]')) image.src = asset(image.dataset.card)
    show(active)
  })
  show(0)
  return cards.map((card) => card.img)
}

// 坐标在斜面内循环，跨列或跨行时才替换离开视野的节点。
async function initWall(images) {
  const field = document.querySelector('.field')
  const plane = field.querySelector('.plane')
  const camera = plane.parentElement
  const pause = document.querySelector('.motion')
  try {
    await Promise.all(
      images.map(async (image) => {
        const url = image.src
        try {
          await image.decode()
        } catch (error) {
          if (image.src === url) throw error
          await image.decode()
        }
      }),
    )
  } catch {
    return
  }
  const width = 420,
    gap = 18,
    step = width + gap
  const mod = (n, m) => ((n % m) + m) % m
  const sequence = [1, 5, 6, 0, 8, 4, 2, 7, 3]
  const heights = images.map((im) => (width * im.naturalHeight) / im.naturalWidth)
  const period = heights.reduce((acc, h) => acc + h + gap, 0)
  const columns = sequence.map((_, col) => {
    const order = sequence.map((_, i) => sequence[mod(i + col * 3, 9)])
    order.splice(order.indexOf(col), 1)
    order.unshift(col)
    let top = [-67, 0, 49, -65, 28, 90, -41, 63, -42][col] - heights[col] / 2
    return order.map((key) => {
      const item = { key, top, h: heights[key] }
      top += heights[key] + gap
      return item
    })
  })
  const tiles = new Map()
  let x = 0,
    y = 0,
    scale = 1,
    cell = '',
    frame = 0,
    prev = 0,
    visible = false
  let drag = null,
    vx = 0,
    vy = 0,
    paused = reduced.matches,
    holdUntil = 0
  function fill() {
    const nextCell = Math.floor(x / step) + ',' + Math.floor(y / 160)
    if (cell === nextCell) return
    cell = nextCell
    const wanted = new Set()
    for (let col = -Math.floor(x / step) - 3; col <= -Math.floor(x / step) + 2; col++) {
      for (const item of columns[mod(col + 1, columns.length)]) {
        const top = mod(item.top + y + 800 + item.h, period) - 800 - item.h - y
        if (top + y > 800) continue
        const id = col + ',' + item.key + ',' + Math.round(top)
        wanted.add(id)
        if (tiles.has(id)) continue
        const tile = images[item.key].cloneNode()
        tile.hidden = false
        tile.alt = ''
        tile.style.cssText =
          'left:' +
          (col * step - width / 2) +
          'px;top:' +
          top +
          'px;width:' +
          width +
          'px;height:' +
          item.h +
          'px'

        plane.append(tile)
        tiles.set(id, tile)
      }
    }
    for (const [id, tile] of tiles)
      if (!wanted.has(id)) {
        tile.remove()
        tiles.delete(id)
      }
  }
  function paint() {
    if (Math.abs(x) > step * 9) x %= step * 9
    if (Math.abs(y) > period) y %= period
    fill()
    plane.style.transform = 'translate3d(' + x + 'px,' + y + 'px,0)'
  }
  function resize() {
    scale = Math.max(field.clientWidth / 1170, field.clientHeight / 590)
    camera.style.transform = 'scale(' + scale + ') perspective(3200px) rotateX(18deg) rotateZ(-13deg)'
    paint()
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
    x += dt * (vx - (now >= holdUntil ? 0.018 : 0))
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
    const tilt = Math.PI / 10,
      roll = (13 * Math.PI) / 180
    const b = v / (Math.cos(tilt) + (v * Math.sin(tilt)) / 3200)
    const a = u * (1 - (b * Math.sin(tilt)) / 3200)
    return {
      x: a * Math.cos(roll) - b * Math.sin(roll),
      y: b * Math.cos(roll) + a * Math.sin(roll),
      t: event.timeStamp,
    }
  }
  field.onpointerdown = (e) => {
    if (!e.isPrimary || e.button || !scale) return
    field.setPointerCapture(e.pointerId)
    cancelAnimationFrame(frame)
    frame = 0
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
    const delta = { ArrowLeft: [90, 0], ArrowRight: [-90, 0], ArrowUp: [0, 90], ArrowDown: [0, -90] }[e.key]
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
  new ResizeObserver(resize).observe(field)
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting
    run()
  }).observe(field)
  document.addEventListener('visibilitychange', run)

  reduced.addEventListener('change', () => toggle(reduced.matches))
  pause.onclick = () => toggle(!paused)
  resize()
  toggle(paused)
  field.classList.add('ready')
  pause.hidden = false
}
if (document.querySelector('.library')) {
  initWall(initGallery())
}
