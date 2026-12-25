/* 渲染服务：POST /render {table, oldTable?, date, mode, text?, time?, force?, target?} → image/png
   204 = 该日无内容不推。POST /schedule {table, date, keepCancelled?} → {classes:[{start,end,name,location,source,periods,startNode,endNode,teacher}], note}。GET /health。默认 127.0.0.1:8787，环境变量 RENDER_HOST / RENDER_PORT。 */
import { createServer } from 'node:http'
import { buildPage, daySchedule, MODES } from './page.mjs'
import { Renderer } from './browser.mjs'

const host = process.env.RENDER_HOST ?? '127.0.0.1'
const port = Number(process.env.RENDER_PORT ?? 8787)
const MAX_BODY = 4 * 1024 * 1024
const renderer = await new Renderer().start()

const readJson = (req) => new Promise((ok, fail) => {
  const chunks = []
  let size = 0
  req.on('data', (c) => { size += c.length; if (size > MAX_BODY) fail(Object.assign(new Error('body too large'), { status: 413 })); else chunks.push(c) })
  req.on('end', () => { try { ok(JSON.parse(Buffer.concat(chunks).toString('utf8'))) } catch { fail(Object.assign(new Error('invalid json'), { status: 400 })) } })
  req.on('error', fail)
})

const send = (res, status, body, type = 'application/json') => {
  const buf = typeof body === 'string' ? Buffer.from(body) : body
  res.writeHead(status, { 'content-type': type, 'content-length': buf.length })
  res.end(buf)
}

const server = createServer(async (req, res) => {
  try {
    if (req.method === 'GET' && req.url === '/health') return send(res, 200, '{"ok":true}')
    if (req.method !== 'POST' || !['/render', '/schedule'].includes(req.url)) return send(res, 404, '{"error":"not found"}')
    const body = await readJson(req)
    if (req.url === '/schedule') {
      if (!body.table || !/^\d{4}-\d{2}-\d{2}$/.test(body.date ?? '')) return send(res, 400, '{"error":"need table, date (YYYY-MM-DD)"}')
      return send(res, 200, JSON.stringify(daySchedule(body)))
    }
    if (!body.table || !/^\d{4}-\d{2}-\d{2}$/.test(body.date ?? '') || !MODES.includes(body.mode)) {
      return send(res, 400, '{"error":"need table, date (YYYY-MM-DD), mode"}')
    }
    if (body.mode === 'next' && !/^\d{1,2}:\d{2}$/.test(body.time ?? '')) return send(res, 400, '{"error":"next needs time (HH:MM)"}')
    const built = buildPage(body)
    if (!built) { res.writeHead(204); return res.end() }
    const png = await renderer.render(built.html)
    res.setHeader('x-target-date', built.target)
    send(res, 200, png, 'image/png')
  } catch (e) {
    console.error(e)
    send(res, e.status ?? 500, JSON.stringify({ error: String(e.message ?? e) }))
  }
})

server.listen(port, host, () => {
  const address = server.address()
  console.log(`render service on http://${host}:${address.port}`)
  process.send?.({ port: address.port })
})

for (const sig of ['SIGINT', 'SIGTERM', 'disconnect']) {
  process.on(sig, async () => { server.close(); await renderer.close(); process.exit(0) })
}
