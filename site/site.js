// Both the cover and the website use the same example conversation.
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
document.querySelectorAll('article pre code:not(.language-text)').forEach((code) => {
  const copy = document.createElement('button')
  copy.textContent = '复制'
  copy.className = 'clip'
  code.parentElement.before(copy)
  bindCopy(copy, copy, code)
})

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
  const expand = stage.querySelector('.expand')
  let restore
  function openDialog(event, trigger) {
    restore = trigger
    modal.showModal()
    modal.scrollTop = 0
    reveal(modal, event)
  }
  expand.addEventListener('click', (event) => {
    full.hidden = true
    modal.append(stage)
    modal.setAttribute('aria-label', '群聊预览')
    openDialog(event, expand)
  })
  function returnStage() {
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
  document.querySelectorAll('.zoom').forEach((trigger) => {
    trigger.addEventListener('click', (event) => {
      const image = trigger.querySelector('img')
      full.src = image.src
      full.alt = image.alt
      if (modal.open) {
        returnStage()
        modal.scrollTop = 0
        reveal(full, event)
      } else openDialog(event, trigger)
    })
  })
}
function initGallery(bar) {
  const buttons = [...bar.querySelectorAll('button')]
  const activeLine = bar.querySelector('i')
  const details = document.querySelector('#detail')
  const image = details.querySelector('img')
  const command = details.querySelector('.copy-command')
  const code = command.querySelector('code')
  const status = document.createElement('span')
  status.setAttribute('role', 'status')
  command.after(status)
  bindCopy(command, status, code)
  let active = buttons[0]
  function mark(animate = false) {
    activeLine.style.transition =
      animate && !reduced.matches ? 'transform 220ms cubic-bezier(.23,1,.32,1)' : 'none'
    activeLine.style.transform = 'translateX(' + active.offsetLeft + 'px) scaleX(' + active.offsetWidth + ')'
  }
  new ResizeObserver(() => mark()).observe(bar)
  document.fonts.ready.then(() => mark())
  chooseWithArrows(bar, buttons, { ArrowLeft: -1, ArrowRight: 1 })
  for (const button of buttons) {
    button.addEventListener('click', (event) => {
      if (active === button) return
      active = button
      select(button, buttons)
      mark(Boolean(event.detail))
      const { key, time, description, command: example } = button.dataset
      const x = button.offsetLeft - (bar.clientWidth - button.offsetWidth) / 2
      bar.scrollTo({ left: x, behavior: reduced.matches || !event.detail ? 'instant' : 'smooth' })
      image.src = 'assets/' + key + '.png'
      image.alt = button.textContent.trim() + '，' + description
      details.querySelector('time').textContent = time
      details.querySelector('h3').textContent = button.textContent.trim()
      details.querySelector('p').textContent = description
      code.textContent = example
      status.textContent = ''
      reveal(image, event)
    })
  }
}
const stage = document.querySelector('.stage')
if (stage) {
  renderChat(stage)
  initPreview(stage)
  initGallery(document.querySelector('.switch'))
}
