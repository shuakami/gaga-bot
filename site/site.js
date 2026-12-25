const menu = document.querySelector('.menu')
const header = menu.closest('header')
function toggleMenu(open) {
  header.classList.toggle('open', open)
  menu.setAttribute('aria-expanded', String(open))
}
menu.addEventListener('click', () => toggleMenu(!header.classList.contains('open')))
document.addEventListener('click', (event) => {
  if (!menu.contains(event.target)) toggleMenu(false)
})
document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape' && header.classList.contains('open')) {
    toggleMenu(false)
    menu.focus()
  }
})

const reduced = matchMedia('(prefers-reduced-motion: reduce)')
const controls = document.querySelector('.switch')
if (controls) {
  const buttons = [...controls.querySelectorAll('button')]
  const image = document.querySelector('#shot')
  const art = image.closest('.art')
  // 先解码再换图，连续点按时只显示最后一次选择。
  let selection = 0
  async function show(index, animate) {
    selection = index
    const { key, alt } = buttons[index].dataset
    const next = new Image()
    next.src = 'assets/' + key + '.png'
    try {
      await next.decode()
    } catch {
      return
    }
    if (index !== selection) return
    controls.style.setProperty('--offset', index * 100 + '%')
    buttons.forEach((button, i) => button.setAttribute('aria-pressed', String(i === index)))
    art.classList.toggle('secondary', key !== 'day')
    art.classList.toggle('week', key === 'week')
    image.src = next.src
    image.alt = alt
    if (animate && !reduced.matches)
      image.animate(
        [
          { opacity: 0.4, transform: 'translateY(5px)' },
          { opacity: 1, transform: 'translateY(0)' },
        ],
        { duration: 180, easing: 'cubic-bezier(.2,.75,.25,1)' },
      )
  }
  buttons.forEach((button, i) => {
    button.addEventListener('click', (event) => {
      if (selection !== i) show(i, event.detail !== 0)
    })
    button.addEventListener('keydown', (event) => {
      const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key]
      if (!step) return
      event.preventDefault()
      const index = (i + step + buttons.length) % buttons.length
      buttons[index].focus()
      show(index, false)
    })
  })
  const dialog = document.querySelector('dialog')
  const large = dialog.querySelector('img')
  document.querySelectorAll('.zoom').forEach((button) =>
    button.addEventListener('click', () => {
      const original = button.querySelector('img')
      large.src = original.src
      large.alt = original.alt
      dialog.showModal()
      dialog.scrollTop = 0
      if (!reduced.matches)
        dialog.animate(
          [
            { opacity: 0, transform: 'scale(.975)' },
            { opacity: 1, transform: 'scale(1)' },
          ],
          { duration: 170, easing: 'ease-out' },
        )
    }),
  )
  dialog.addEventListener('click', (event) => {
    if (event.target === dialog || event.target.closest('button')) dialog.close()
  })
}

document.querySelectorAll('article pre code:not(.language-text)').forEach((code) => {
  const copy = document.createElement('button')
  copy.textContent = '复制'
  copy.className = 'clip'
  code.parentElement.before(copy)
  copy.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(code.textContent.trimEnd())
      copy.textContent = '已复制'
    } catch {
      const selection = getSelection()
      selection.selectAllChildren(code)
      // 离线打开时，浏览器可能只允许复制当前选区。
      if (document.execCommand?.('copy')) {
        selection.removeAllRanges()
        copy.textContent = '已复制'
      } else {
        copy.textContent = '已选中，请复制'
      }
    }
    setTimeout(() => (copy.textContent = '复制'), 1800)
  })
})
