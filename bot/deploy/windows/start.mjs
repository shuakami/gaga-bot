// 便携版的入口。只在渲染服务就绪后启动机器人。
import { fork, spawn } from 'node:child_process'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { createInterface } from 'node:readline/promises'
import { Writable } from 'node:stream'
import { fileURLToPath } from 'node:url'
import { once } from 'node:events'

process.chdir(fileURLToPath(new URL('.', import.meta.url)))
const check = process.argv.includes('--check')
const port = check ? '0' : '8787'

function browserPath() {
  const paths = [process.env.CHROME]
  for (const folder of [
    process.env['ProgramFiles(x86)'],
    process.env.ProgramFiles,
    process.env.LOCALAPPDATA,
  ]) {
    if (!folder) continue
    paths.push(
      join(folder, 'Microsoft/Edge/Application/msedge.exe'),
      join(folder, 'Google/Chrome/Application/chrome.exe'),
    )
  }
  const path = paths.find((p) => p && existsSync(p))
  if (!path) throw new Error('请安装 Microsoft Edge 或 Chrome，或用 CHROME 指定浏览器的完整路径。')
  return path
}

async function ask(prompt, hidden = false) {
  const silent = new Writable({
    write(chunk, encoding, done) {
      done()
    },
  })
  const reader = createInterface({
    input: process.stdin,
    output: hidden ? silent : process.stdout,
    terminal: process.stdin.isTTY,
  })
  try {
    process.stdout.write(prompt)
    return (await reader.question('')).trim()
  } finally {
    reader.close()
    if (hidden) console.log()
  }
}

async function settings() {
  if (!existsSync('config.toml')) {
    const id = await ask('QQ 机器人 AppID  ')
    if (!/^\d+$/.test(id)) throw new Error('AppID 应为数字，请核对 QQ 开放平台的应用信息。')
    const template = readFileSync('config.example.toml', 'utf8')
    writeFileSync('config.toml', template.replace(/^app_id = ".*"$/m, 'app_id = "' + id + '"'), {
      flag: 'wx',
    })
  }
  const source = readFileSync('config.toml', 'utf8')
  const key = source.match(/^\s*client_secret_env\s*=\s*["']([\w]+)["']/m)?.[1] || 'GAGA_CLIENT_SECRET'
  const secret = process.env[key] || (await ask('ClientSecret（输入时隐藏）  ', true))
  if (!secret) throw new Error('请填写 ClientSecret。')
  return { key, secret }
}

async function start() {
  const chrome = browserPath()
  const config = check ? null : await settings()
  const env = { ...process.env, CHROME: chrome, RENDER_PORT: port, RENDER_HOST: '127.0.0.1' }
  delete env.GAGA_CLIENT_SECRET
  if (config) delete env[config.key]
  const renderer = fork('render/server.mjs', { env })
  let bot
  const stop = () => {
    if (bot && bot.exitCode === null) bot.kill()
    if (renderer.connected) renderer.disconnect()
  }
  process.once('SIGINT', stop)
  try {
    const ready = new Promise((resolve, reject) => {
      renderer.once('message', resolve)
      renderer.once('error', reject)
      renderer.once('exit', () => {
        if (bot && renderer.connected === false && bot.exitCode === null) bot.kill()
        reject(new Error('渲染服务未启动，请检查浏览器和本机端口 8787。'))
      })
    })
    const { port: actualPort } = await ready
    if (check) {
      const response = await fetch('http://127.0.0.1:' + actualPort + '/render', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({
          table: JSON.parse(readFileSync('timetable.json', 'utf8')),
          date: '2026-10-14',
          mode: 'day',
        }),
      })
      const png = Buffer.from(await response.arrayBuffer())
      if (!response.ok || png.toString('ascii', 1, 4) !== 'PNG') throw new Error('渲染检查失败。')
      console.log('示例课表渲染成功。')
      return
    }
    console.log('启动嘎嘎课表机器人，按 Ctrl+C 停止。')
    bot = spawn('./gaga-bot.exe', ['config.toml'], {
      stdio: 'inherit',
      env: { ...process.env, [config.key]: config.secret },
    })
    const [code] = await once(bot, 'exit')
    process.exitCode = code ?? 1
  } finally {
    stop()
  }
}

start().catch((error) => {
  console.error(error.message)
  process.exitCode = 1
})
