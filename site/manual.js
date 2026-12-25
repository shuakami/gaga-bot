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
  const title = pre.dataset.label || names[language]?.toLowerCase() || language
  const figure = document.createElement('figure')
  const caption = document.createElement('figcaption')
  const button = document.createElement('button')
  const label = document.createElement('span')
  label.textContent = title + (language === 'template' ? '（模板）' : '')
  button.className = 'clip'
  button.type = 'button'
  button.textContent = '复制'
  button.setAttribute('aria-live', 'polite')
  button.setAttribute('aria-label', '复制' + title)
  if (language === 'text') figure.className = 'plain'
  else caption.append(label)
  caption.append(button)
  pre.before(figure)
  figure.append(caption, pre)
  attachCopy(button, code, () => value)
}

function attachCopy(button, code, getText) {
  const status = button.querySelector('[role=status]') || button
  const label = status.textContent
  const animated = button.matches('.clip,.ai-copy')
  if (animated) {
    const icon = document.createElement('i')
    icon.className = 'doc-icon glyph-copy'
    icon.setAttribute('aria-hidden', 'true')
    const viewport = document.createElement('span')
    viewport.className = 'copy-text'
    for (const text of [label, '已复制']) {
      const item = document.createElement('span')
      item.textContent = text
      viewport.append(item)
    }
    button.setAttribute('aria-label', button.getAttribute('aria-label') || label)
    button.replaceChildren(icon, viewport)
  }
  function showFeedback(success, reset = false) {
    const next = reset ? label : success ? '已复制' : '已选中，请复制'
    if (animated) {
      button.querySelector('i').className = 'doc-icon glyph-' + (success ? 'check' : 'copy')
      button.querySelector('.copy-text span').textContent = success ? label : next
    } else status.textContent = next
    button.setAttribute('aria-label', reset ? description : next)
    button.toggleAttribute('data-copied', success)
  }
  const description = button.getAttribute('aria-label') || label
  let timer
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
        if (code.matches('textarea')) {
          code.hidden = false
          code.focus()
          code.select()
        } else getSelection().selectAllChildren(code)
      }
    }
    if (getText() !== value) return
    showFeedback(success)
    clearTimeout(timer)
    timer = setTimeout(() => showFeedback(false, true), 1700)
  })
}
// 按实际行高连接各级标题。路径只在布局变化时重建，滚动只更新进度。
function makeTrack(list) {
  const links = [...list.querySelectorAll('a')]
  const svg = (tag, attrs = {}) => {
    const el = document.createElementNS('http://www.w3.org/2000/svg', tag)
    for (const [key, val] of Object.entries(attrs)) el.setAttribute(key, val)
    return el
  }
  const route = svg('svg', { class: 'route', 'aria-hidden': true })
  const trail = svg('path', { class: 'trail' })
  const progress = svg('path', { class: 'progress' })
  const dots = links.map(() => svg('circle', { r: 2.9 }))
  route.append(trail, progress, ...dots)
  const marker = document.createElement('i')
  marker.className = 'doc-icon glyph-navigation-2 pointer'
  marker.setAttribute('aria-hidden', 'true')
  list.prepend(route, marker)
  let stops = [],
    last = -1
  function layout() {
    if (list.closest('details:not([open])') || !list.offsetHeight) return
    const points = links.map((link) => ({
      x: link.classList.contains('depth-3') ? 19 : 5,
      y: link.offsetTop + link.offsetHeight / 2,
    }))
    let path = ''
    stops = points.map(({ x, y }, i) => {
      const prev = points[i - 1]
      if (!prev) path = 'M' + x + ' ' + y
      else if (prev.x === x) path += ' V' + y
      else {
        const mid = (prev.y + y) / 2
        path += ' C' + prev.x + ' ' + mid + ' ' + x + ' ' + mid + ' ' + x + ' ' + y
      }
      dots[i].setAttribute('cx', x)
      dots[i].setAttribute('cy', y)
      trail.setAttribute('d', path)
      return trail.getTotalLength()
    })
    progress.setAttribute('d', path)
    last = -1
  }
  function draw(i, fraction, direction) {
    if (list.closest('details:not([open])') || !list.offsetHeight) return
    if (!stops.length) layout()
    const start = stops[i],
      end = stops[i + 1] ?? start
    const distance = start + (end - start) * (reduced.matches ? 0 : fraction)
    if (last !== i) {
      dots.forEach((node, j) => node.classList.toggle('passed', j <= i))
      last = i
    }
    progress.style.strokeDasharray = distance + ' ' + (stops.at(-1) + 1)
    const p = trail.getPointAtLength(distance)
    const a = trail.getPointAtLength(Math.max(distance - 1, 0))
    const b = trail.getPointAtLength(distance + 1)
    const angle = (Math.atan2(b.y - a.y, b.x - a.x) * 180) / Math.PI + (direction > 0 ? 90 : -90)
    marker.style.transform = 'translate(' + p.x + 'px,' + p.y + 'px) rotate(' + angle + 'deg)'
  }
  return { links, list, layout, draw }
}

function initChapters(main) {
  const headings = [...main.querySelectorAll('article :is(h2,h3)[id]')]
  const tracks = [...main.querySelectorAll('.toc')].map(makeTrack)
  const menu = main.querySelector('.chapters')
  const rail = main.querySelector('.doc-rail')
  let current = -1,
    frame = 0,
    priorY = scrollY,
    direction = 1,
    positions = [],
    range = 0
  function update() {
    frame = 0
    if (!main.getClientRects().length || !positions.length) return
    const y = scrollY
    if (y !== priorY) direction = y > priorY ? 1 : -1
    priorY = y
    let i = 0
    while (i + 1 < headings.length && y >= positions[i + 1] - 1) i++
    if (range > 0 && y >= range - 1) i = headings.length - 1
    const start = i === 0 ? 0 : positions[i]
    const progress = (y - start) / Math.max(1, (positions[i + 1] ?? range) - start)
    for (const track of tracks) {
      if (i !== current) {
        track.links[current]?.removeAttribute('aria-current')
        track.links[i].setAttribute('aria-current', 'location')
      }
      track.draw(i, Math.max(0, Math.min(progress, 1)), direction)
    }
    if (current !== i && rail.offsetHeight && !rail.contains(document.activeElement)) {
      const active = rail.querySelector('[aria-current]')
      const box = active.getBoundingClientRect(),
        r = rail.getBoundingClientRect()
      if (box.top < r.top || box.bottom > r.bottom) rail.scrollTop += box.top - r.top - rail.clientHeight / 2
    }
    current = i
  }
  function schedule() {
    if (!frame) frame = requestAnimationFrame(update)
  }
  function layout() {
    if (!main.getClientRects().length) return
    const offset = matchMedia('(max-width:599px)').matches ? 18 : 80
    range = document.documentElement.scrollHeight - innerHeight
    positions = headings.map((h) => h.getBoundingClientRect().top + scrollY - offset)
    tracks.forEach((t) => t.layout())
    schedule()
  }
  const observer = new ResizeObserver(layout)
  observer.observe(main.querySelector('article'))
  tracks.forEach((t) => observer.observe(t.list))
  addEventListener('scroll', schedule, { passive: true })
  addEventListener('resize', layout)
  addEventListener('pageshow', layout)
  menu.addEventListener('toggle', layout)
  menu.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && menu.open) {
      menu.open = false
      menu.querySelector('summary').focus()
    }
  })
  menu.addEventListener('click', (event) => {
    const link = event.target.closest('a')
    if (!link) return
    const target = headings[tracks.find((t) => t.list.contains(link)).links.indexOf(link)]
    menu.open = false
    target.tabIndex = -1
    target.focus({ preventScroll: true })
    requestAnimationFrame(() =>
      Promise.allSettled(menu.getAnimations({ subtree: true }).map((a) => a.finished)).then(() =>
        target.scrollIntoView(),
      ),
    )
  })
  layout()
}

// 在代码高亮和表单初始化之前读取正文，保留折叠章节，跳过用户填写的内容。
function initAICopy(article) {
  const button = article.querySelector('.ai-copy')
  const title = article.querySelector('h1').textContent
  button.hidden = false
  const source = article.cloneNode(true)
  source.querySelectorAll('.page-title, form, button, svg, .chapters').forEach((el) => el.remove())
  const clean = (el) => el.textContent.trim().replace(/\s+/g, ' ')
  const blocks = []
  for (const el of source.querySelectorAll('h2,h3,summary,p,li,pre,tr')) {
    if (el.closest('li') !== null && !el.matches('li')) continue
    if (el.matches('pre')) {
      if (el.dataset.label) blocks.push(el.dataset.label)
      blocks.push(
        '```' +
          (el.firstElementChild?.className.replace('language-', '') || '') +
          '\n' +
          el.textContent.trimEnd() +
          '\n```',
      )
    } else if (el.matches('tr')) {
      blocks.push([...el.cells].map(clean).join(' | '))
    } else if (el.matches('li')) {
      blocks.push('- ' + clean(el))
    } else {
      const prefix = el.matches('h2') ? '## ' : el.matches('h3,summary') ? '### ' : ''
      blocks.push(prefix + clean(el))
    }
  }
  const prompt = [button.dataset.prompt, '# GaGa Bot ' + title, ...blocks, '我的问题：'].join('\n\n')
  const fallback = document.createElement('textarea')
  fallback.className = 'prompt-fallback'
  fallback.setAttribute('aria-label', 'AI 提示词和文档正文')
  fallback.value = prompt
  fallback.readOnly = true
  fallback.hidden = true
  article.querySelector('.page-title').after(fallback)
  fallback.onblur = () => {
    fallback.hidden = true
  }
  attachCopy(button, fallback, () => prompt)
}
document.querySelectorAll('.manual article').forEach(initAICopy)

document.querySelectorAll('.manual pre code').forEach(initSnippet)
document.querySelectorAll('.manual').forEach(initChapters)

const chapters = [
  [
    'guide',
    '使用指南',
    [
      ['绑定班级群', '绑定班级群', '/bind /状态 验证码 管理员 群序号'],
      ['导入课表', '导入课表', '课表地址 set_timetable JSON 链接'],
      ['单聊指令', '单聊指令', '/预览 /调整 /停课 /调课 /撤销 /补课 /加课 /通知 /军训 /确认'],
      [
        '推送时间',
        '推送时间',
        '推送设置 早报 晚报 周报 课前提醒 上课提醒 lead morning evening weekly settings',
      ],
      ['常见问题', '常见问题', '推送计划 收不到 排查 debug'],
    ],
  ],
  [
    'deploy',
    '部署指南',
    [
      [
        'portable',
        'Windows 便携版',
        '下载 Windows 安装 便携包 启动 start.cmd AppID ClientSecret 校验 升级 更新 备份',
      ],
      ['获取源码', '从源码部署', 'Rust Node.js Git'],
      ['启动渲染服务', '启动渲染服务', 'Chromium npm 字体'],
      ['启动机器人', '启动机器人'],
      ['windows', 'Windows 开机自启', 'Windows 开机自启 系统服务 定时任务 PowerShell'],
      ['排查推送', '排查推送'],
      ['工作方式', '工作方式'],
      ['配置', '配置'],
      ['开发', '开发'],
    ],
  ],
  [
    'timetable',
    '课表格式',
    [
      ['学期与节次', '学期与节次', 'startDate timeSlots totalWeeks'],
      ['课表示例', '课表示例'],
      ['课程与特殊安排', '课程与特殊安排', 'courses cancels'],
    ],
  ],
  [
    'commands',
    'JSON 指令',
    [
      ['群组与课表', '群组与课表', 'set_timetable groups'],
      ['预览与调课', '预览与调课'],
      ['活动与补课', '活动与补课'],
      ['通知与确认', '通知与确认', 'confirm cancel'],
      ['推送与状态', '推送与状态', 'debug settings status'],
      ['军训与权限', '军训与权限'],
    ],
  ],
]
// 常用指令和字段也可定位到对应章节。
function bindSearch(library) {
  const input = library.querySelector('input')
  const opener = library.querySelector('.open-search')
  const pane = library.querySelector('.search-pane')
  opener.hidden = false
  function openSearch(open) {
    opener.setAttribute('aria-expanded', String(open))
    pane.hidden = !open
    if (open) {
      input.focus()
      input.select()
      filter()
    }
  }
  opener.onclick = () => openSearch(pane.hidden)
  document.addEventListener('pointerdown', (e) => {
    if (!library.contains(e.target)) openSearch(false)
  })
  library.addEventListener('focusout', (e) => {
    if (e.relatedTarget && !library.contains(e.relatedTarget)) openSearch(false)
  })
  library.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      openSearch(false)
      opener.focus()
    }
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault()
      const items = [input, ...library.querySelectorAll('.matches a')]
      const index = items.indexOf(document.activeElement)
      items[(index + items.length + (e.key === 'ArrowUp' ? -1 : 1)) % items.length].focus()
    }
  })
  const results = library.querySelector('.matches')
  function filter() {
    const term = input.value.trim().toLowerCase()

    results.replaceChildren()

    for (const [page, title, sections] of chapters) {
      const matches = !term
        ? sections.slice(0, 1)
        : sections.filter(([id, name, keywords = '']) =>
            (title + name + id + ' ' + keywords).toLowerCase().includes(term),
          )
      if (!matches.length) continue
      const heading = document.createElement('p')
      heading.textContent = title
      results.append(heading)
      for (const [id, name] of matches) {
        const link = document.createElement('a')
        link.href = page + '.html#' + id
        link.textContent = name
        results.append(link)
      }
    }
    if (!results.childElementCount) {
      const empty = document.createElement('p')
      empty.textContent = '没有匹配的章节'
      results.append(empty)
    }
  }
  results.addEventListener('click', (event) => {
    if (event.target.closest('a')) {
      input.value = ''
      openSearch(false)
    }
  })
  input.addEventListener('input', filter)
  input.addEventListener('keydown', (event) => {
    if (event.isComposing) return
    if (event.key === 'Enter') results.querySelector('a')?.click()
  })
  document.addEventListener('keydown', (event) => {
    if (
      event.key !== '/' ||
      event.metaKey ||
      event.altKey ||
      event.ctrlKey ||
      event.target.closest('input,textarea,[contenteditable]') ||
      !library.getClientRects().length
    )
      return
    event.preventDefault()
    openSearch(true)
  })
}
document.querySelectorAll('.doc-search').forEach(bindSearch)

// 只输出所选推送的字段，保留该群的其他设置。
function initComposer(form) {
  const fields = form.elements
  const output = form.querySelector('output')
  const copy = form.querySelector('.send-copy')
  const schedule = form.dataset.cmd === 'settings'
  const summary = form.querySelector('.summary')
  const lead = form.querySelector('.lead-time')
  const hm = form.querySelector('.hm')
  const week = form.querySelector('.weekdays')
  const times = { morning: ['07', '00'], evening: ['21', '30'], weekly: ['20', '00'] }
  const pad = (n) => String(n).padStart(2, '0')
  const kind = () => fields.kind.value
  function showKind() {
    const reminders = kind() === 'lead'
    lead.hidden = !reminders
    hm.hidden = reminders
    week.hidden = kind() !== 'weekly'
    fields.minutes.disabled = !reminders
    fields.hour.disabled = fields.minute.disabled = reminders
    if (!reminders) [fields.hour.value, fields.minute.value] = times[kind()]
    reveal(form.querySelector('.dial'), { detail: 1 })
  }
  function render() {
    const group = Number(fields.group.value)
    const command = { cmd: form.dataset.cmd, group }
    const valid = form.matches(':valid')
    if (schedule) {
      const key = kind()
      if (key === 'lead') {
        const amount = Number(fields.minutes.value)
        command.lead = amount
        summary.textContent = fields.minutes.validity.valid
          ? amount
            ? '每节课开始前 ' + amount + ' 分钟提醒'
            : '关闭常规课前提醒，保留额外提醒'
          : '请输入 0 到 120 之间的整数'
      } else {
        const time = pad(fields.hour.value) + ':' + pad(fields.minute.value)
        if (fields.hour.validity.valid && fields.minute.validity.valid)
          times[key] = [pad(fields.hour.value), pad(fields.minute.value)]
        command[key] = key === 'weekly' ? fields.day.value + ' ' + time : time
        const day = week.querySelector(':checked').parentElement.textContent.trim()
        summary.textContent =
          fields.hour.validity.valid && fields.minute.validity.valid
            ? {
                morning: '每天发送当天课表',
                evening: '每天发送次日课表和建议闹钟',
                weekly: '每周' + day + '发送下周课表',
              }[key]
            : '请输入有效的 24 小时时间'
      }
    } else command.url = fields.url.value.trim()
    copy.disabled = !valid
    copy.textContent = '复制指令'
    copy.removeAttribute('data-copied')
    copy.removeAttribute('aria-label')
    output.classList.toggle('empty', !valid)
    if (valid) {
      highlightJSON(output, JSON.stringify(command))
      for (const key of output.querySelectorAll('.key:not(:first-of-type)'))
        key.before(document.createElement('wbr'))
    } else if (!fields.group.validity.valid) output.textContent = '请输入从 1 开始的群序号'
    else if (schedule) output.textContent = '请检查推送时间'
    else output.textContent = command.url ? '请填写完整的 HTTP 或 HTTPS 地址' : '填入课表地址后生成指令'
  }
  form.addEventListener('submit', (e) => e.preventDefault())
  form.addEventListener('input', (e) => {
    if (e.target.name === 'kind') showKind()
    render()
  })
  form.addEventListener('focusin', (e) => {
    if (e.target.matches('input[inputmode=numeric]')) e.target.select()
  })
  form.addEventListener('focusout', (e) => {
    if (e.target.closest('.hm') && e.target.validity.valid) {
      e.target.value = pad(e.target.value)
      render()
    }
  })
  form.querySelectorAll('[data-step]').forEach((button) =>
    button.addEventListener('click', () => {
      const delta = Number(button.dataset.step) * 5
      if (kind() === 'lead')
        fields.minutes.value = Math.max(0, Math.min(120, (Number(fields.minutes.value) || 0) + delta))
      else {
        const [h, m] = times[kind()].map(Number)
        const total = (h * 60 + m + delta + 1440) % 1440
        fields.hour.value = pad(Math.floor(total / 60))
        fields.minute.value = pad(total % 60)
      }
      render()
    }),
  )
  attachCopy(copy, output, () => output.textContent)
  form.hidden = false
  if (schedule && kind() !== 'morning') showKind()
  render()
}
document.querySelectorAll('.compose').forEach(initComposer)

const root = document.documentElement
const scheme = matchMedia('(prefers-color-scheme: dark)')
const toggles = document.querySelectorAll('.doc-head .theme')
function setScheme(name) {
  root.dataset.reader = name
  for (const toggle of toggles) {
    toggle.hidden = false
    toggle.setAttribute('aria-pressed', String(name === 'dark'))
    toggle.title = name === 'dark' ? '切换到浅色模式' : '切换到深色模式'
  }
}
let preference = root.dataset.reader
setScheme(preference || (scheme.matches ? 'dark' : 'light'))
scheme.addEventListener('change', () => {
  if (!preference) setScheme(scheme.matches ? 'dark' : 'light')
})
toggles.forEach((toggle) =>
  toggle.addEventListener('click', () => {
    preference = root.dataset.reader === 'dark' ? 'light' : 'dark'
    setScheme(preference)
    try {
      localStorage.setItem('gaga-doc-theme', preference)
    } catch {}
  }),
)

// 确定文档之间的前进或后退方向，同页锚点沿用浏览器滚动行为。
function pageDirection(event) {
  const from = event.activation?.from,
    to = event.activation?.entry
  if (!from || !to || !event.viewTransition) return
  const index = (entry) =>
    chapters.findIndex(([key]) => new URL(entry.url).pathname.endsWith('/' + key + '.html'))
  const a = index(from),
    b = index(to)
  if (a < 0 || b < 0 || a === b) return
  root.dataset.flow = b > a ? 'forward' : 'backward'
  event.viewTransition.finished.finally(() => delete root.dataset.flow)
}
addEventListener('pageswap', pageDirection)
addEventListener('pagereveal', (e) =>
  pageDirection({ activation: window.navigation?.activation, viewTransition: e.viewTransition }),
)
