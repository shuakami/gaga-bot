const header = document.querySelector('header')
const menu = header.querySelector('.menu')
const reduced = matchMedia('(prefers-reduced-motion: reduce)')
function reveal(el, event) {
  if (!event?.detail || reduced.matches) return
  el.animate(
    [
      { opacity: 0.45, transform: 'translateY(3px)' },
      { opacity: 1, transform: 'none' },
    ],
    {
      duration: 180,
      easing: 'cubic-bezier(.23,1,.32,1)',
    },
  )
}
function setMenu(open) {
  header.classList.toggle('open', open)
  menu.setAttribute('aria-expanded', String(open))
}
menu.addEventListener('click', (event) => {
  const open = !header.classList.contains('open')
  setMenu(open)
  if (open) reveal(header.querySelector('nav'), event)
})
document.addEventListener('click', (event) => {
  if (!menu.contains(event.target)) setMenu(false)
})
document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape' && header.classList.contains('open')) {
    setMenu(false)
    menu.focus()
  }
})

function bindCopy(button, label, node) {
  const title = label.textContent
  let timer
  button.addEventListener('click', async () => {
    let result = '已复制'
    try {
      await navigator.clipboard.writeText(node.textContent.trimEnd())
    } catch {
      const selection = getSelection()
      selection.selectAllChildren(node)
      if (document.execCommand?.('copy')) selection.removeAllRanges()
      else result = '已选中，请复制'
    }
    label.textContent = result
    clearTimeout(timer)
    timer = setTimeout(() => (label.textContent = title), 1600)
  })
}
// Arrow keys move directly. Only a pointer interaction gets the short transition.
function chooseWithArrows(group, buttons, axis) {
  group.addEventListener('keydown', (event) => {
    const step = axis[event.key]
    if (!step) return
    const list = buttons.filter((b) => !b.hidden)
    const i = list.indexOf(event.target)
    if (i < 0) return
    event.preventDefault()
    const next = list[(i + step + list.length) % list.length]
    next.focus({ preventScroll: true })
    next.click()
  })
}
function select(button, buttons) {
  for (const item of buttons) item.setAttribute('aria-pressed', String(item === button))
}
function renderChat(stage) {
  const threads = [...stage.querySelectorAll('.thread')]
  const filter = stage.querySelector('input')
  const channel = stage.querySelector('#channel')
  const stamp = stage.querySelector('#stamp')
  const img = stage.querySelector('#group-image')
  const conversation = stage.querySelector('.conversation')
  function search() {
    for (const thread of threads)
      thread.hidden = !thread.textContent.toLowerCase().includes(filter.value.toLowerCase().trim())
    stage.querySelector('.empty').hidden = threads.some((item) => !item.hidden)
  }
  filter.addEventListener('input', search)
  filter.addEventListener('keydown', (event) => {
    const first = threads.find((item) => !item.hidden)
    if (event.key === 'Enter') first?.click()
    if (event.key === 'ArrowDown') {
      event.preventDefault()
      first?.focus()
    }
  })
  chooseWithArrows(stage.querySelector('.rooms'), threads, { ArrowDown: 1, ArrowUp: -1 })
  for (const thread of threads) {
    thread.addEventListener('click', (event) => {
      select(thread, threads)
      const { room, alt } = thread.dataset
      channel.textContent = thread.querySelector('b').textContent
      stamp.textContent = thread.querySelector('.stamp').textContent
      img.src = 'assets/' + room + '.png'
      img.alt = alt
      stage.dataset.room = room
      conversation.scrollTop = 0
      reveal(conversation, event)
    })
  }
}
// Move the live preview, preserving the selected chat, search text and keyboard focus.
function initPreview(stage) {
  const modal = document.querySelector('dialog')
  const full = modal.querySelector('img')
  const location = document.createComment('group preview')
  stage.before(location)
  const expand = document.querySelector('.open-chat')
  let restore
  function openDialog(event, trigger) {
    restore = trigger
    modal.showModal()
    modal.scrollTop = 0
    reveal(modal, event)
  }
  expand.addEventListener('click', (event) => {
    full.hidden = true
    stage.hidden = false
    modal.append(stage)
    modal.setAttribute('aria-label', '群聊预览')
    openDialog(event, expand)
  })
  function returnStage() {
    stage.hidden = true
    location.after(stage)
    full.hidden = false
    modal.setAttribute('aria-label', '放大预览')
  }
  modal.addEventListener('close', () => {
    if (modal.contains(stage)) returnStage()
    full.removeAttribute('src')
    restore?.focus({ preventScroll: true })
  })
  modal.querySelector('button').addEventListener('click', () => modal.close())
  modal.addEventListener('click', (event) => {
    if (event.target === modal) modal.close()
  })
  document
    .querySelector('.post')
    .addEventListener('click', (event) =>
      zoom(stage.querySelector('#group-image'), event.currentTarget, event),
    )
  function zoom(image, trigger, event) {
    full.src = image.src
    full.alt = image.alt
    if (modal.open) {
      returnStage()
      reveal(full, event)
    } else openDialog(event, trigger)
  }
  return zoom
}
// 目录、轮播与画布共用同一组卡片。
function initGallery(zoom) {
  const picker = document.querySelector('.picker')
  const trigger = picker.querySelector('.trigger')
  const list = picker.querySelector('[role=listbox]')
  const options = [...list.children]
  const slides = document.querySelector('.slides')
  const steps = document.querySelector('.steps')
  const copy = document.querySelector('.copy-command')
  const code = copy.querySelector('code')
  const label = copy.querySelector('span')
  bindCopy(copy, label, code)
  list.onmousedown = (e) => e.preventDefault()
  const wrap = (i) => (i + options.length) % options.length
  let active = 0
  const cards = options.map((option, i) => {
    const name = option.firstElementChild.textContent
    const key = option.dataset.key
    const slide = i ? document.createElement('button') : slides.firstElementChild
    const img = i ? new Image() : slide.firstElementChild
    img.draggable = false
    img.alt = name + '，' + option.dataset.description
    if (i) {
      slide.className = 'slide'
      img.src = 'assets/' + key + '.png'
      slide.append(img)
      slides.append(slide)
    }
    const dot = document.createElement('button')
    dot.setAttribute('aria-label', name)
    steps.append(dot)
    dot.onclick = () => show(i)
    slide.onclick = (event) => {
      if (i === active) zoom(img, slide, event)
      else show(i)
    }
    option.onclick = () => {
      close(true)
      show(i)
    }
    return { name, slide, dot, img, option }
  })
  function show(index) {
    active = wrap(index)
    const { name, option } = cards[active]
    for (const [i, card] of cards.entries()) {
      const half = Math.floor(cards.length / 2)
      const pos = wrap(i - active + half) - half
      card.slide.dataset.position = pos
      card.slide.tabIndex = pos === 0 ? 0 : -1
      card.slide.setAttribute('aria-label', (pos ? '查看' : '放大') + card.name)
      card.slide.setAttribute('aria-hidden', String(Math.abs(pos) > 1))
      card.dot.setAttribute('aria-pressed', String(!pos))
      card.dot.tabIndex = pos ? -1 : 0
      card.option.setAttribute('aria-selected', String(!pos))
    }
    trigger.firstElementChild.textContent = name
    trigger.setAttribute('aria-label', '选择推送类型，' + name)
    document.querySelector('.caption h3').textContent = option.lastElementChild.textContent
    document.querySelector('.caption p').textContent = option.dataset.description
    label.textContent = '复制指令'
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
    options[active].focus({ preventScroll: true })
    list.scrollTop = options[active].offsetTop - list.clientHeight / 2 + 20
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
    const index = options.indexOf(document.activeElement)
    const next = { ArrowDown: wrap(index + 1), ArrowUp: wrap(index - 1), Home: 0, End: cards.length - 1 }[
      event.key
    ]
    if (next === undefined) return
    event.preventDefault()
    if (list.hidden) open()
    else options[next].focus()
  }
  for (const el of [slides, steps]) {
    el.onkeydown = (event) => {
      const next = { ArrowRight: active + 1, ArrowLeft: active - 1, Home: 0, End: cards.length - 1 }[
        event.key
      ]
      if (next === undefined) return
      event.preventDefault()
      show(next)
      const target = el === slides ? cards[active].slide : cards[active].dot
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
  show(0)
  return cards.map((card) => card.img)
}

// 坐标在斜面内循环，跨列或跨行时才替换离开视野的节点。
async function initWall(images, zoom) {
  const field = document.querySelector('.field')
  const plane = field.querySelector('.plane')
  const camera = plane.parentElement
  const pause = document.querySelector('.motion')
  try {
    await Promise.all(images.map((im) => im.decode()))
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
        tile.dataset.card = item.key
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
    if (
      !frame &&
      visible &&
      !document.hidden &&
      !document.querySelector('dialog[open]') &&
      !drag &&
      !paused
    )
      frame = requestAnimationFrame(tick)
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
    drag = { last: point(e), x: e.clientX, y: e.clientY, key: e.target.dataset.card }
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
    if (tap && drag.key !== undefined && e.type === 'pointerup') zoom(images[drag.key], field, e)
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
    } else if (e.key === 'Enter') {
      e.preventDefault()
      const r = field.getBoundingClientRect()
      let best = Infinity,
        nearest
      for (const tile of tiles.values()) {
        const box = tile.getBoundingClientRect()
        const distance = Math.hypot(
          box.left + box.width / 2 - r.left - r.width / 2,
          box.top + box.height / 2 - r.top - r.height / 2,
        )
        if (distance < best) {
          best = distance
          nearest = tile.dataset.card
        }
      }
      if (nearest !== undefined) zoom(images[nearest], field, e)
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
  document.querySelector('dialog').addEventListener('close', run)
  reduced.addEventListener('change', () => toggle(reduced.matches))
  pause.onclick = () => toggle(!paused)
  resize()
  toggle(paused)
  field.classList.add('ready')
  pause.hidden = false
}
const stage = document.querySelector('.stage')
if (stage) {
  renderChat(stage)
  const zoom = initPreview(stage)
  const images = initGallery(zoom)
  initWall(images, zoom)
}
