// 在样式表加载前确定配色，首页和文档共用同一个偏好。
;(() => {
  const key = 'gaga-doc-theme'
  const system = matchMedia('(prefers-color-scheme: dark)')
  const root = document.documentElement
  let preference
  let buttons = []

  function apply() {
    const theme = preference || (system.matches ? 'dark' : 'light')
    const changed = root.dataset.reader !== theme
    root.dataset.reader = theme
    for (const button of buttons) {
      button.hidden = false
      button.setAttribute('aria-pressed', String(theme === 'dark'))
      button.title = theme === 'dark' ? '切换到浅色模式' : '切换到深色模式'
    }
    if (changed) window.dispatchEvent(new Event('themechange'))
  }

  function restore() {
    try {
      const value = localStorage.getItem(key)
      preference = value === 'light' || value === 'dark' ? value : null
    } catch {}
    apply()
  }

  restore()
  system.addEventListener('change', apply)
  window.addEventListener('storage', (event) => {
    if (!event.key || event.key === key) restore()
  })
  window.addEventListener('pageshow', (event) => {
    if (event.persisted) restore()
  })
  document.addEventListener('DOMContentLoaded', () => {
    buttons = document.querySelectorAll('header .theme')
    for (const button of buttons) {
      button.addEventListener('click', () => {
        preference = root.dataset.reader === 'dark' ? 'light' : 'dark'
        apply()
        try {
          localStorage.setItem(key, preference)
        } catch {}
      })
    }
    apply()
  })
})()
