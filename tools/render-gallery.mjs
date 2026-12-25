// 先在 bot/render 安装依赖并下载字体，再运行 node tools/render-gallery.mjs。
import { darkPreview } from './gallery-theme.mjs'
import { createRequire } from 'node:module'
import { readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { buildPage } from '../bot/render/page.mjs'
import { Renderer } from '../bot/render/browser.mjs'

const root = new URL('../', import.meta.url)
const { chromium } = createRequire(new URL('bot/render/package.json', root))('playwright')
const table = JSON.parse(readFileSync(new URL('demo/timetable.json', root), 'utf8'))
const date = '2026-10-14'

// 调课前后使用同一份课表，周三的程序设计课提前，体育课停课。
const updated = structuredClone(table)
const course = updated.courses.find((c) => c.day === 3 && c.startNode === 6)
course.startNode = 3
course.location = '东校区 2#A203'
updated.cancels = [8, 9].map((node) => ({ date, node }))
const examples = {
  day: {},
  evening: {},
  next: { time: '14:20' },
  week: {},
  changes: { table: updated, oldTable: table, date: '2026-10-13' },
  exam: { mode: 'day', date: '2026-12-30' },
  military: { mode: 'day', date: '2026-09-22' },
  sports: { mode: 'day', date: '2026-12-10' },
  notice: { text: '今晚 19:00 在东校区 A101 召开班会，请提前 10 分钟到场。' },
}
const renderer = await new Renderer().start()
try {
  for (const [name, config] of Object.entries(examples)) {
    const result = buildPage({ table, date, mode: name, ...config })
    if (!result) throw new Error('示例课表缺少对应内容 ' + name)
    const data = await renderer.render(result.html)
    const dark = await renderer.render(darkPreview(result.html))
    writeFileSync(new URL('site/assets/' + name + '-dark.png', root), dark)
    for (const dir of ['docs/screenshots', 'site/assets'])
      writeFileSync(new URL(dir + '/' + name + '.png', root), data)
  }
} finally {
  await renderer.close()
}

// 直接拼排机器人导出的原图，避免重复标题或压缩长课表。
const browser = await chromium.launch({ executablePath: process.env.CHROME || undefined })
try {
  const page = await browser.newPage({ viewport: { width: 1800, height: 2000 }, deviceScaleFactor: 1.5 })
  await page.goto(new URL('bot/render/fonts/index.html', root).href)
  async function spread(file, columns, width, gap) {
    const markup = columns
      .map(
        (column) =>
          '<section>' +
          column
            .map((name) => '<img src="' + new URL('docs/screenshots/', root).href + name + '.png">')
            .join('') +
          '</section>',
      )
      .join('')
    await page.setContent(`<!doctype html><style>
     body{margin:0}main,section{display:flex;gap:${gap}px}main{width:fit-content;align-items:flex-start}
     section{width:${width}px;flex-direction:column}img{width:100%;border-radius:${width * 0.05}px}
   </style><main>${markup}</main>`)
    await page.evaluate(() => Promise.all([...document.images].map((img) => img.decode())))
    await page
      .locator('main')
      .screenshot({ path: fileURLToPath(new URL('docs/' + file + '.png', root)), omitBackground: true })
  }
  await spread('screenshots/course-preview', [['evening'], ['next']], 780, 28)
  await spread('screenshots/course-mobile', [['evening', 'next']], 780, 30)
  await spread(
    'showcase',
    [
      ['day', 'next', 'changes'],
      ['week', 'sports', 'notice'],
      ['evening', 'exam', 'military'],
    ],
    540,
    20,
  )
} finally {
  await browser.close()
}
