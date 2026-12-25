// JSON 在页面内缩进，复制时仍发送一条单聊消息。
function highlightJSON(code, source) {
  const token = /"(?:\\.|[^"\\])*"(?=\s*:)|"(?:\\.|[^"\\])*"|\b(?:true|false|null|\d+)\b/g
  const parts = document.createDocumentFragment()
  let cursor = 0
  for (const match of source.matchAll(token)) {
    const end = match.index + match[0].length
    const span = document.createElement('span')
    span.className = match[0].startsWith('"') ? (source[end] === ':' ? 'key' : 'str') : 'value'
    span.textContent = match[0]
    parts.append(source.slice(cursor, match.index), span)
    cursor = end
  }
  parts.append(source.slice(cursor))
  code.replaceChildren(parts)
}
function initSnippet(code) {
  const pre = code.parentElement
  const language = code.className.replace('language-', '')
  if (language === 'text') return
  let value = code.textContent.trimEnd()
  if (language === 'json') {
    const object = JSON.parse(value)
    highlightJSON(code, JSON.stringify(object, null, 2))
    value = JSON.stringify(object)
  } else if (language === 'template') {
    highlightJSON(code, value)
    value = value.replace(/"(?:\\.|[^"\\])*"|\s+/g, (token) => token.trim())
  }
  const names = { bash: 'Bash', powershell: 'PowerShell', json: 'JSON', template: 'JSON 模板' }
  const title = pre.dataset.label || names[language] || language
  const figure = document.createElement('figure')
  const caption = document.createElement('figcaption')
  const button = document.createElement('button')
  const label = document.createElement('span')
  label.textContent = title + (language === 'template' ? ' · 模板' : '')
  button.className = 'clip'
  button.type = 'button'
  button.textContent = '复制'
  button.setAttribute('aria-live', 'polite')
  button.setAttribute('aria-label', '复制' + title)
  caption.append(label, button)
  pre.before(figure)
  figure.append(caption, pre)
  let timer
  button.addEventListener('click', async (event) => {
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
      if (!success) getSelection().selectAllChildren(code)
    }
    button.textContent = success ? '已复制' : '已选中，请复制'
    button.setAttribute('aria-label', button.textContent)
    button.toggleAttribute('data-copied', success)
    if (event.detail && !reduced.matches)
      button.animate([{ transform: 'scale(.96)' }, { transform: 'scale(1)' }], {
        duration: 150,
        easing: 'cubic-bezier(.23,1,.32,1)',
      })
    clearTimeout(timer)
    timer = setTimeout(() => {
      button.textContent = '复制'
      button.setAttribute('aria-label', '复制' + title)
      button.removeAttribute('data-copied')
    }, 1700)
  })
}
function initChapters(main) {
  const headings = [...main.querySelectorAll('article h2[id]')]
  const lists = [main.querySelector('aside div'), main.querySelector('.chapters div')]
  const menu = main.querySelector('.chapters')
  menu.addEventListener('click', (event) => {
    const link = event.target.closest('a')
    if (link) {
      const target = headings[[...lists[1].children].indexOf(link)]
      menu.open = false
      target.tabIndex = -1
      target.focus({ preventScroll: true })
    }
  })
  let previous = -1,
    queued = false
  function update() {
    queued = false
    if (!main.getClientRects().length) return
    let current = -1
    for (const [index, h] of headings.entries()) {
      if (h.getBoundingClientRect().top > Math.min(180, innerHeight * 0.29)) break
      current = index
    }
    if (innerHeight + scrollY >= document.documentElement.scrollHeight - 2)
      current = headings.length - 1
    if (previous === current) return
    for (const list of lists) {
      const links = list.querySelectorAll('a')
      links[previous]?.removeAttribute('aria-current')
      links[current]?.setAttribute('aria-current', 'location')
    }
    previous = current
  }
  function schedule() {
    if (!queued) {
      queued = true
      requestAnimationFrame(update)
    }
  }
  addEventListener('scroll', schedule, { passive: true })
  addEventListener('resize', schedule)
  addEventListener('hashchange', schedule)
  update()
}
document.querySelectorAll('.manual pre code').forEach(initSnippet)
document.querySelectorAll('.manual').forEach(initChapters)
