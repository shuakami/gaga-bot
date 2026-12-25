// 复用 bot/render 的 Playwright。先安装渲染服务依赖，再从仓库根目录运行 node tools/render-banner.mjs。
import { createRequire } from 'node:module'
import { fileURLToPath } from 'node:url'

const require = createRequire(new URL('../bot/render/package.json', import.meta.url))
const { chromium } = require('playwright')
const site = new URL('../site/', import.meta.url)
const browser = await chromium.launch({ executablePath: process.env.CHROME || undefined })

// 两个尺寸共用官网群聊示例，避免课程、日期及样式与首页分叉。
try {
  for (const [name, width, height, scale] of [
    ['gaga-banner', 1280, 640, 2],
    ['share', 1600, 840, 1],
  ]) {
    const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: scale })
    await page.goto(new URL('index.html', site).href)
    await page.evaluate(async () => {
      const stage = document.querySelector('.stage')
      const paper = document.querySelector('.paper')
      if (!stage || !paper) throw new Error('找不到官网群聊预览')
      document.body.className = 'cover'
      document.body.replaceChildren(paper, stage)
      await Promise.all([...document.images].map((image) => image.decode()))
      await document.fonts.ready
    })
    const path = fileURLToPath(new URL('assets/' + name + '.png', site))
    await page.screenshot({ path, omitBackground: true })
    await page.close()
    console.log(path)
  }
} finally {
  await browser.close()
}
