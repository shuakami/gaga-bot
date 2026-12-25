/* 常驻 Chromium：一个 browser，一个复用的 page，串行渲染。 */
import { chromium } from 'playwright'
import { pathToFileURL } from 'node:url'
import { WIDTH, FONTS_BASE } from './page.mjs'
 
export class Renderer {
  #browser = null
  #page = null
  #queue = Promise.resolve()
 
  async start() {
    this.#browser = await chromium.launch({
      executablePath: process.env.CHROME || undefined,
      args: ['--no-sandbox', '--disable-dev-shm-usage', '--font-render-hinting=none'],
    })
    this.#browser.on('disconnected', () => { this.#browser = null; this.#page = null })
    return this
  }
 
  async #page$() {
    if (!this.#browser) await this.start()
    if (!this.#page || this.#page.isClosed()) {
      this.#page = await this.#browser.newPage({ viewport: { width: WIDTH, height: 400 }, deviceScaleFactor: 2 })
      /* 先落到字体目录的 file:// URL，setContent 保留该 URL，fonts.css 里的相对路径才能解析 */
      if (FONTS_BASE) await this.#page.goto(pathToFileURL(FONTS_BASE + 'index.html').href).catch(() => {})
    }
    return this.#page
  }
 
  /** html → PNG Buffer；串行，避免并发抢同一个 page */
  render(html) {
    const job = this.#queue.then(async () => {
      const page = await this.#page$()
      await page.setContent(html, { waitUntil: 'load' })
      await page.evaluate(() => document.fonts.ready)
      return page.locator('.page').screenshot({ type: 'png' })
    })
    this.#queue = job.catch(() => {})
    return job
  }
 
  async close() {
    await this.#browser?.close()
    this.#browser = null
    this.#page = null
  }
}
