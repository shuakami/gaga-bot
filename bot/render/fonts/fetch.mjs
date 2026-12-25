/* 把 Inter + Noto Sans SC 的 woff2 子集拉到本地（npm install 时执行一次），渲染不再依赖外网。 */
import { mkdirSync, writeFileSync, existsSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
 
const dir = dirname(fileURLToPath(import.meta.url))
const cssPath = join(dir, 'fonts.css')
if (existsSync(cssPath) && !process.env.FORCE) process.exit(0)
 
const UA = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0 Safari/537.36'
const src = 'https://fonts.googleapis.com/css2?family=Inter:wght@400..800&family=Noto+Sans+SC:wght@400..800&display=block'
let css
try {
  css = await (await fetch(src, { headers: { 'user-agent': UA } })).text()
} catch (e) {
  console.warn(`fonts: 下载失败（${e.message}），渲染时退回 Google Fonts；有网后执行 npm run fonts`)
  process.exit(0)
}
 
let i = 0
const files = new Map()
const local = css.replace(/url\((https:[^)]+\.woff2)\)/g, (_, u) => {
  if (!files.has(u)) files.set(u, `f${i++}.woff2`)
  return `url(./${files.get(u)})`
})
 
mkdirSync(dir, { recursive: true })
await Promise.all([...files].map(async ([u, name]) => {
  const buf = Buffer.from(await (await fetch(u)).arrayBuffer())
  writeFileSync(join(dir, name), buf)
}))
writeFileSync(cssPath, local)
console.log(`fonts: ${files.size} files`)
