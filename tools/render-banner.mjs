// 在仓库根目录运行 node tools/render-banner.mjs，复用 bot/render 的 Playwright。
import { createRequire } from 'node:module'
import { writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const require = createRequire(new URL('../bot/render/package.json', import.meta.url))
const { chromium } = require('playwright')
const site = new URL('../site/', import.meta.url)
// 在构建时渲染 143 张卡片，官网首屏只需加载一张 WebP。
const browser = await chromium.launch({ executablePath: process.env.CHROME || undefined })
const asset = (name) => fileURLToPath(new URL('assets/' + name, site))
try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 640 }, deviceScaleFactor: 2 })
  await page.goto(new URL('index.html', site).href)
  await page.evaluate(() => {
    document.body.style.height = '100vh'
    document.body.innerHTML = '<div class="wall"><div class="camera"><div class="plane"></div></div></div>'
  })
  await page.addStyleTag({ path: fileURLToPath(new URL('cards.css', import.meta.url)) })
  await page.addScriptTag({ path: fileURLToPath(new URL('cards.js', import.meta.url)) })
  await page.evaluate(async () => {
    await build()
    if (document.querySelectorAll('.tile').length !== 143) throw new Error('卡片数量异常')
  })
  await page.evaluate(() => setView(1.1, 18, -13, 3200))
  const png = await page.screenshot({ path: asset('gaga-banner.png') })
  const webp = await page.evaluate(async (data) => {
    const image = new Image()
    image.src = 'data:image/png;base64,' + data
    await image.decode()
    const canvas = document.createElement('canvas')
    canvas.width = image.width
    canvas.height = image.height
    canvas.getContext('2d').drawImage(image, 0, 0)
    return canvas.toDataURL('image/webp', 0.93).split(',')[1]
  }, png.toString('base64'))
  writeFileSync(asset('cards-close.webp'), Buffer.from(webp, 'base64'))
  await page.setViewportSize({ width: 800, height: 420 })
  await page.evaluate(() => setView(1.15, 18, -13, 3200))
  await page.screenshot({ path: asset('share.png') })
} finally {
  await browser.close()
}
