// node tools/render-wall.mjs 生成首页卡片。直接复用推送模板，浏览器只需排版，无需渲染服务。
import { readFileSync, writeFileSync } from 'node:fs'
import { buildPage } from '../bot/render/page.mjs'
import { table, date, examples } from './gallery-examples.mjs'

const read = (path) => readFileSync(new URL(path, import.meta.url), 'utf8')
const base = read('../bot/render/cards.css').replace(/^(:root|body) {/gm, '.page {')
const dark = read('gallery-dark.css').replace(':root {', '.page {').replace('html,\nbody {', '.page {')
const styles = [base, '.stack[data-dark] {', dark, '}', read('wall.css')].join('\n')

const cards = Object.entries(examples).map(([name, config]) => {
  const result = buildPage({ table, date, mode: name, ...config })
  if (!result) throw new Error('示例课表缺少对应内容 ' + name)
  const html = result.html
    .split('<body>')[1]
    .split('</body>')[0]
    .replace('class="page"', `class="page" data-card="${name}"`)
    .replace(/src="data:image\/png;base64,[^"]+"/g, 'src="assets/favicon.png" alt="" draggable="false"')
    .replaceAll('%, white)', '%, var(--paper, white))')
    .replace(/ (\d+%), (black|#14202b)\)/g, ' var(--tone, $1), var(--shade, $2))')
  return html
})

// 独立的延迟脚本允许浏览器并行获取模板与首页逻辑。样式仅在画布的 Shadow DOM 生效。
const markup = ['<style>', ...styles.split('\n'), '</style><div class="samples">', ...cards, '</div>']
writeFileSync(
  new URL('../site/wall.js', import.meta.url),
  '// 由 tools/render-wall.mjs 生成。请修改推送模板或 tools/wall.css。\n' +
    "document.querySelector('.plane').attachShadow({ mode: 'open' }).innerHTML = [\n" +
    markup.map((part) => '  ' + JSON.stringify(part) + ',').join('\n') +
    "\n].join('\\n')\n",
)
