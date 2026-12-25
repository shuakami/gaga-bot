#!/usr/bin/env node
/* 命令行渲染（调试 / 出图用），业务逻辑在 render/page.mjs，机器人走 render/server.mjs。
   node bot/render.mjs <table.json> <YYYY-MM-DD> <day|evening|week> <out.png>
   node bot/render.mjs <new.json> <YYYY-MM-DD> changes <out.png> <old.json>
   node bot/render.mjs <table.json> <YYYY-MM-DD> notice <out.png> "<通知文字>"
   node bot/render.mjs <table.json> <YYYY-MM-DD> next <out.png> HH:MM
   FORCE=1 忽略「无内容不推」；CHROME=... 指定浏览器；退出码 3 = 无内容。 */
import { readFileSync, writeFileSync } from 'node:fs'
import { buildPage } from './render/page.mjs'
import { Renderer } from './render/browser.mjs'

const [, , jsonPath, date, mode = 'day', out = `${mode}.png`, extra] = process.argv
if (!jsonPath || !date) { console.error('用法见文件头'); process.exit(2) }

const table = JSON.parse(readFileSync(jsonPath, 'utf8'))
const oldTable = mode === 'changes' && extra ? JSON.parse(readFileSync(extra, 'utf8')) : null
const text = mode === 'notice' ? extra ?? '' : ''
const time = mode === 'next' ? extra ?? '' : ''

const built = buildPage({ table, oldTable, date, mode, text, time, force: !!process.env.FORCE })
if (!built) { console.error('skip'); process.exit(3) }

const r = await new Renderer().start()
try {
  writeFileSync(out, await r.render(built.html))
  console.log(out)
} finally {
  await r.close()
}
