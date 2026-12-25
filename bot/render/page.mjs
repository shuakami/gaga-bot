/* gaga 课程表推送图模板：数据 → HTML（无副作用）。
   buildPage({ table, oldTable, date, mode, text, time, force }) → { html, target } | null（null = 无内容不推）
   mode=next 需要 time（HH:MM，当前时刻）：上课前 / 课中推“下节课”卡片。 */
import { readFileSync, existsSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

// Windows 部署包将图标放在模块旁边，源码运行时从仓库的 public 目录读取。
const bundledIcon = new URL('./icon.png', import.meta.url)
const icon = existsSync(bundledIcon) ? bundledIcon : new URL('../../public/icon.png', import.meta.url)
const LOGO = `data:image/png;base64,${readFileSync(icon).toString('base64')}`
export const WIDTH = 780
/* 本地字体（fonts/fetch.mjs 拉取）；没有就退回 Google Fonts。文档 URL 需指向 FONTS_BASE 才能解析相对路径。 */
const fontsCss = new URL('./fonts/fonts.css', import.meta.url)
export const FONTS_BASE = existsSync(fontsCss) ? fileURLToPath(new URL('./fonts/', import.meta.url)) : null
const FONT_CSS = FONTS_BASE
  ? readFileSync(fontsCss, 'utf8')
  : `@import url('https://fonts.googleapis.com/css2?family=Inter:wght@400..800&family=Noto+Sans+SC:wght@400..800&display=block');`
export const MODES = ['day', 'evening', 'week', 'changes', 'notice', 'next']

/* 某天的课（合并后）：{ classes: [{ start, end, name, location, source }], note }，机器人据此安排「下节课」推送时机；
   source = regular | extra（一次性加课），note 是当天的特殊状态（补课 / 假期 / 事件 / 未开学），没有为空串 */
export function daySchedule({ table, date, keepCancelled = false }) {
  return buildPage({ table, date, mode: 'schedule', keepCancelled })
}

export function buildPage({ table, oldTable = null, date, mode = 'day', text = '', time = '', force = false, target: requestedTarget = '', keepCancelled = false }) {
  if (mode !== 'changes') oldTable = null
  /* ---------- 日期 ---------- */
  const HOLIDAYS = [
    ['元旦', '2026-01-01', '2026-01-03'], ['春节', '2026-02-15', '2026-02-23'], ['清明节', '2026-04-04', '2026-04-06'],
    ['劳动节', '2026-05-01', '2026-05-05'], ['端午节', '2026-06-19', '2026-06-21'], ['中秋节', '2026-09-25', '2026-09-27'],
    ['国庆节', '2026-10-01', '2026-10-07'], ['元旦', '2027-01-01', '2027-01-03'],
  ]
  const p2 = (n) => String(n).padStart(2, '0')
  const toDate = (s) => { const [y, m, d] = s.split('-').map(Number); return new Date(y, m - 1, d) }
  const fromDate = (d) => `${d.getFullYear()}-${p2(d.getMonth() + 1)}-${p2(d.getDate())}`
  const addDays = (s, n) => { const d = toDate(s); d.setDate(d.getDate() + n); return fromDate(d) }
  const diffDays = (a, b) => Math.round((toDate(a) - toDate(b)) / 86400000)
  const weekdayOf = (s) => ((toDate(s).getDay() + 6) % 7) + 1
  const weekOf = (s) => Math.floor(diffDays(s, table.startDate) / 7) + 1
  const mondayOf = (s) => addDays(s, 1 - weekdayOf(s))
  /* 大事件：{ name, start, end }（军训 / 运动会 / 考试周…），期间不排常规课 */
  const eventOf = (s, t = table) => (t.events ?? []).find((e) => s >= e.start && s <= e.end) ?? null
  /* 补课：{ date, as }，date 这天上 as 那天的课（按 as 的周次、星期），覆盖周末 / 法定假期 */
  const swapOf = (s, t = table) => (t.swaps ?? []).find((x) => x.date === s) ?? null
  /* 一次性加课：{ date, name, startNode, step, teacher?, location? }，只在 date 这天多上，与常规课并列 */
  const extrasOf = (s, t = table) => (t.extras ?? []).filter((x) => x.date === s)
  const cancelsOf = (s, t = table) => (t.cancels ?? []).filter((x) => x.date === s)
  const holidayOf = (s) => (swapOf(s) ? null : HOLIDAYS.find(([, a, b]) => s >= a && s <= b)?.[0] ?? null)
  const WD = ['', '周一', '周二', '周三', '周四', '周五', '周六', '周日']
  const WD1 = ['', '一', '二', '三', '四', '五', '六', '日']
  /* 顶栏日期：「周日（补周二课）」 */
  const wdText = (s) => { const sw = swapOf(s); return sw ? `${WD[weekdayOf(s)]}（补${WD[weekdayOf(sw.as)]}课）` : WD[weekdayOf(s)] }
  const mdText = (s) => { const d = toDate(s); return `${d.getMonth() + 1} 月 ${d.getDate()} 日` }
  const mdShort = (s) => { const d = toDate(s); return `${d.getMonth() + 1} / ${d.getDate()}` }

  const toMin = (t) => { const [h, m] = t.split(':').map(Number); return h * 60 + m }
  const fmt = (m) => `${p2(Math.floor(m / 60))}:${p2(m % 60)}`
  const slotsOf = (t) => new Map(t.timeSlots.map((s) => [s.node, { start: toMin(s.startTime), end: toMin(s.endTime) }]))
  const slots = slotsOf(table)
  const lastNode = Math.max(...table.timeSlots.map((s) => s.node))

  /* ---------- 颜色（与应用 palette.ts 一致） ---------- */
  const COLORS = ['#4A55C7', '#5482C9', '#4FA3A1', '#69A85C', '#C49B24', '#C97A4B', '#C25B5B', '#A167C4', '#8A8E97']
  const colorOf = new Map()
  for (const c of [...table.courses, ...(table.extras ?? []), ...(oldTable?.courses ?? [])]) if (!colorOf.has(c.name)) colorOf.set(c.name, COLORS[colorOf.size % COLORS.length])

  /* ---------- 展开某天的课，相邻同课合并 ---------- */
  function dayOf(date, t = table, sl = slots, ignoreEvent = false, keepCancelled = false) {
    const sw = swapOf(date, t), src = sw?.as ?? date, wk = weekOf(src), wd = weekdayOf(src)
    const regular = wk < 1 || wk > t.totalWeeks || (!sw && holidayOf(date)) || (!ignoreEvent && eventOf(date, t)) ? [] : t.courses.filter((c) => c.day === wd && c.weeks.includes(wk))
    const cancelled = new Set(keepCancelled ? [] : cancelsOf(date, t).map((c) => c.node))
    const regularNodes = regular.flatMap((c) => Array.from({ length: c.step }, (_, i) => ({
      ...c, startNode: c.startNode + i, step: 1, source: 'regular',
    }))).filter((c) => !cancelled.has(c.startNode))
    const raw = [...regularNodes, ...extrasOf(date, t).map((c) => ({ ...c, source: 'extra' }))]
      .map((c) => ({ ...c, endNode: (c.startNode ?? 0) + (c.step ?? 1) - 1 }))
      .sort((a, b) => (a.startNode ?? 0) - (b.startNode ?? 0))
    const list = []
    for (const c of raw) {
      const last = list.at(-1)
      if (last && last.name === c.name && last.location === c.location && last.endNode + 1 === c.startNode) last.endNode = c.endNode
      else list.push({ ...c })
    }
    return list.map((c) => {
      /* 没有节次的项（线上考试等）：没有具体时刻，start/end 置 NaN，由各自的渲染分支处理 */
      const hasSlot = c.startNode != null && sl.has(c.startNode) && sl.has(c.endNode)
      return {
        ...c,
        start: hasSlot ? sl.get(c.startNode).start : NaN,
        end: hasSlot ? sl.get(c.endNode).end : NaN,
        color: colorOf.get(c.name),
        periods: hasSlot ? (c.startNode === c.endNode ? `第 ${c.startNode} 节` : `第 ${c.startNode}–${c.endNode} 节`) : '',
      }
    })
  }

  /* ---------- 军训等带日程的事件：逐日直接时刻块 + 作息 + 营连 ----------
     events[i] 可扩展（老格式 {name,start,end} 不受影响）：
       unit     "四营 50连"：页眉标识；有 units 时用来选营
       routine  [{start,end?,name}]：每日作息（起床 / 三餐 / 熄灯），只在日报页显示，不进提醒
       schedule { "2026-11-18": [{start,end,name,location?,note?}] }：逐日安排；[]=休整，缺=无数据
       units    { "四营": { date: [...] } }：一份全校表按 unit 取
     返回值：null = 该日无数据（区分于 []= 休整），块按开始时间排序并合并相邻同名同地点段 */
  function blocksOf(date, ev) {
    const raw = ev?.schedule?.[date] ?? ev?.units?.[ev?.unit]?.[date]
    if (!Array.isArray(raw)) return null
    let loc = ''
    const list = []
    for (const b of raw) {
      const start = toMin(String(b.start ?? '')), end = toMin(String(b.end ?? ''))
      if (!Number.isFinite(start) || !Number.isFinite(end) || end <= start || !b.name) continue
      if (b.location != null && b.location !== '') loc = String(b.location)
      list.push({ start, end, name: String(b.name), location: loc, note: b.note ? String(b.note) : '' })
    }
    list.sort((a, b) => a.start - b.start)
    const merged = []
    for (const c of list) {
      const last = merged.at(-1)
      if (last && last.name === c.name && last.location === c.location && last.end === c.start) last.end = c.end
      else merged.push({ ...c })
    }
    return merged
  }

  const MIL_KIND = [
    [/考核/, 'exam'], [/拉练|紧急集合|战备/, 'field'],
    [/起床|早餐|早饭|午饭|午餐|午休|晚饭|晚餐|洗漱|熄灯/, 'aux'],
    [/大会|演练|军歌|教育|观影|表彰|开训|结训/, 'group'],
  ]
  const MIL_COLOR = { drill: '#6B8F4E', exam: '#C25B5B', field: '#C97A4B', group: '#5482C9', aux: '#8A8E97' }
  const milKind = (name) => MIL_KIND.find(([re]) => re.test(name))?.[1] ?? 'drill'
  /* 「队列训练（考核）」→ 基名 + 考核徽标；其它括号（校内 / 捕俘拳）→ 弱化小字 */
  function milName(raw) {
    const m = String(raw).match(/^(.*?)(?:（(.*)）)?$/)
    const inner = m[2] ?? ''
    if (/考核/.test(inner)) {
      const sub = inner.replace(/训练及考核|及考核|考核/g, '').replace(/^[训及练]+|[训及练]+$/g, '')
      return { name: m[1] || String(raw), badge: '考核', sub: sub ? `（${sub}）` : '' }
    }
    return { name: m[1] || String(raw), badge: '', sub: inner ? `（${inner}）` : '' }
  }

  /* 事件日的军训块 → 与课同形的日程项（直接时刻，startNode/endNode = 0） */
  function evItems(date, t = table) {
    const ev = eventOf(date, t)
    const raw = ev ? blocksOf(date, ev) : null
    if (!raw?.length) return []
    return raw.map((b, i) => {
      const { name, badge, sub } = milName(b.name)
      return { ...b, name, badge, sub, rawname: b.name, source: 'event', color: MIL_COLOR[milKind(b.name)], periods: `第 ${i + 1} 项`, startNode: 0, endNode: 0 }
    })
  }
  /* 考试项（extras 里）：
     线下：{ date, name, startNode, step, location, invigilators?, note? }
     线上：{ date, span, name, platform?, courseId?, online:true, note? } —— 无节次、无考场
     invigilators = 监考老师；座位号 / 任课老师一律不进群发图 */
  const isExam = (c) => !!c.exam || !!(c.platform || c.online) || Array.isArray(c.invigilators) || typeof c.invigilators === 'string' || !!c.examTeacher || Array.isArray(c.seats) || typeof c.seats === 'string'
  const EXAM_COLOR = '#C25B5B'
  const seatsOf = (c) => (Array.isArray(c.seats) ? c.seats : String(c.seats ?? '').split(/[,，、\s]+/)).map((s) => String(s).trim()).filter(Boolean)
  /* 座位号只在单聊 / 个人场景用得上，群发图不显示 */
  const asList = (v) => (Array.isArray(v) ? v : String(v ?? '').split(/[,，、]/)).map((s) => String(s).trim()).filter(Boolean)

  /* 事件日完整日程 = 军训块 + 当天 extras（班会等）；普通日 = dayOf。日报 / 晚报 / 下一项 / schedule 共用这一份 */
  function agendaOf(date, t = table, sl = slots, keepCancelled = false) {
    if (!eventOf(date, t)) return dayOf(date, t, sl, false, keepCancelled)
    return [...evItems(date, t), ...dayOf(date, t, sl, false, keepCancelled)].sort((a, b) => a.start - b.start)
  }
  const routineOf = (ev) => (Array.isArray(ev?.routine) ? ev.routine : [])
    .map((r) => ({ start: toMin(String(r.start ?? '')), end: toMin(String(r.end ?? '')), name: String(r.name ?? '') }))
    .filter((r) => Number.isFinite(r.start) && r.name)
    .map((r) => ({ ...r, end: Number.isFinite(r.end) && r.end >= r.start ? r.end : r.start }))
    .sort((a, b) => a.start - b.start)
  /* 军训晚报闹钟：作息里的最早锚点（起床）与「第一项前 30 分钟」取更早 */
  function milAlarm(items, routine) {
    const wake = Math.floor(Math.min(routine[0]?.start ?? Infinity, items[0].start - 30) / 5) * 5
    return { wake: fmt(wake), first: items[0] }
  }

  /* 建议闹钟：第一节前 30 分钟，向下取整到 5 分钟 */
  function alarmFor(list) {
    /* 线上考试这类没有固定时刻的项不参与闹钟；整天都没有定时项时，直接不给闹钟卡 */
    const timed = list.filter((c) => Number.isFinite(c.start))
    if (!timed.length) return null
    const wake = Math.floor((timed[0].start - 30) / 5) * 5
    return { wake: fmt(wake), first: timed[0] }
  }

  const esc = (s) => String(s ?? '').replace(/[&<>"]/g, (ch) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[ch])

  /* ---------- 模板 ---------- */
  const CSS = `
  ${FONT_CSS}
  :root{--bg:#F7F7F6;--surface:#fff;--surface2:#F2F2F1;--ink:#1B1C20;--head:#33353D;--ink2:#6B6F78;--ink3:#8A8E97;--ink4:#A2A6AF;--accent:#4F5BD5;--amber:#B98A2F;--amber-soft:#FBF3E4}
  *{box-sizing:border-box;margin:0;padding:0}
  html,body{background:var(--bg)}
  body{width:780px;font-family:"Inter","Noto Sans SC","PingFang SC",sans-serif;color:var(--ink);-webkit-font-smoothing:antialiased;font-feature-settings:"tnum","cv11"}
  .page{padding:48px 44px 40px}
  .top{display:flex;align-items:center;justify-content:space-between}
  .logo{width:44px;height:44px;border-radius:50%;display:block}
  .when{font-size:24px;font-weight:600;color:var(--ink3);letter-spacing:-.4px}
  .h1{margin-top:44px;font-size:58px;font-weight:600;letter-spacing:-1.6px;line-height:1.12;color:var(--head)}
  /* 考试日：标题再抬一档，让「几场考试」成为页面主角 */
  .h1.xl{font-size:68px;letter-spacing:-2.2px;margin-top:40px}
  .h1.xl b{font-weight:700;font-variant-numeric:tabular-nums}
  .h2{margin-top:8px;font-size:34px;font-weight:600;letter-spacing:-1px;line-height:1.2;color:var(--ink3)}
  .h2 em{font-style:normal;color:var(--head)}
  .card{margin-top:40px;background:var(--surface);border-radius:24px;overflow:hidden;padding:4px 0}
  .card+.card{margin-top:16px}
  .row{display:flex;align-items:center;gap:20px;padding:22px 28px}
  .row+.row{padding-top:0}
  .dot{width:12px;height:12px;border-radius:50%;flex:none}
  .t{width:172px;flex:none;font-size:22px;font-weight:600;letter-spacing:-.5px;color:var(--ink2)}
  .t b{color:var(--ink);font-weight:600}
  .n{flex:1 1 auto;min-width:0;font-size:24px;font-weight:600;letter-spacing:-.4px;line-height:1.3}
  .r{flex:0 1 auto;margin-left:auto;text-align:right;font-size:19px;font-weight:500;color:var(--ink3);letter-spacing:-.2px;white-space:nowrap}
  .n{white-space:nowrap}
  .r.sub{text-align:left;margin:4px 0 0}
  .alarm{margin-top:40px;background:var(--surface);border-radius:24px;padding:32px 36px;display:flex;align-items:center;justify-content:space-between;gap:28px}
  .alarm .lab{font-size:20px;font-weight:600;color:var(--accent);letter-spacing:-.2px}
  .alarm .big{margin-top:2px;font-size:92px;font-weight:700;letter-spacing:-4.5px;line-height:1;color:var(--accent);font-variant-numeric:tabular-nums}
  .alarm .first{flex:1;min-width:0;text-align:right;font-size:36px;font-weight:600;letter-spacing:-1px;line-height:1.25;color:var(--head)}
  .alarm .first i{display:block;font-style:normal;font-size:20px;font-weight:600;color:var(--ink3);letter-spacing:-.2px;margin-bottom:6px}
  .card.tight{margin-top:16px}
  /* 调课：蓝色 = 改动后的，灰色 = 不上的 */
  .row.chg .t,.row.chg .t b,.row.chg .r{color:var(--accent)}
  .row.gone .dot{background:var(--ink4)}
  .row.gone .t,.row.gone .t b,.row.gone .n{color:var(--ink4);text-decoration:line-through;text-decoration-thickness:2px}
  .row.gone .r{color:var(--ink);font-weight:600;font-size:21px}
  .row .was{margin-top:4px;font-size:18px;font-weight:500;color:var(--ink4);letter-spacing:-.2px;text-decoration:line-through;text-decoration-thickness:2px}
  .blank{padding:40px 28px;font-size:24px;font-weight:600;color:var(--ink3)}
  .blank.sm{padding:26px 28px;font-size:19px;letter-spacing:-.2px}
  /* 周 */
  .week{margin-top:40px;background:var(--surface);border-radius:24px;padding:20px 18px 18px}
  .whead{display:grid;grid-template-columns:52px repeat(var(--n),1fr);gap:6px;margin-bottom:12px}
  .whead div{text-align:center;font-size:17px;font-weight:600;color:var(--ink3);padding:9px 0;border-radius:12px}
  .whead div.today{background:var(--accent);color:#fff}
  .whead div.off{color:var(--ink4)}
  .grid{display:grid;grid-template-columns:52px repeat(var(--n),1fr);grid-auto-rows:60px;gap:6px}
  .pn{display:flex;flex-direction:column;align-items:center;justify-content:center;font-size:15px;font-weight:600;color:var(--ink4);line-height:1.15}
  .pn i{font-style:normal;font-size:11px;font-weight:600;color:var(--ink4);opacity:.85;font-variant-numeric:tabular-nums}
  .cell{border-radius:10px;background:var(--bg)}
  .blk{border-radius:12px;padding:9px 9px 8px;overflow:hidden;display:flex;flex-direction:column}
  .blk b{font-size:14px;font-weight:700;line-height:1.25;display:-webkit-box;-webkit-line-clamp:3;-webkit-box-orient:vertical;overflow:hidden;letter-spacing:-.1px}
  .blk span{margin-top:auto;font-size:12px;font-weight:600;opacity:.7;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .blk em{font-style:normal;font-size:11px;font-weight:600;opacity:.75;white-space:nowrap;font-variant-numeric:tabular-nums;margin-bottom:2px}
  .hol{border-radius:12px;background:var(--amber-soft);color:var(--amber);display:flex;align-items:center;justify-content:center;font-size:16px;font-weight:700;writing-mode:vertical-rl;letter-spacing:8px}
  /* 军训：营连徽标 / 进度条 / 考核徽标 / 括号小字 / 军训竖条 / 注意事项 */
  .unit{margin-left:14px;padding:5px 13px;border-radius:999px;font-size:17px;font-weight:700;letter-spacing:.5px;background:color-mix(in srgb,#6B8F4E 14%,white);color:color-mix(in srgb,#6B8F4E 82%,black);vertical-align:4px}
  .prog{margin-top:18px;height:8px;border-radius:99px;background:var(--surface2);overflow:hidden}
  .prog i{display:block;height:100%;border-radius:99px;background:var(--prog, #6B8F4E)}
  .n small{font-size:17px;font-weight:500;color:var(--ink3);letter-spacing:-.2px;margin-left:5px}
  .n .bd{display:inline-block;margin-left:9px;padding:2px 9px 3px;border-radius:9px;font-size:15px;font-weight:700;letter-spacing:.5px;vertical-align:4px}
  /* 校运会对已经过去的那天：整体压灰，今天那行才是画面里唯一的暖色 */
  .row.past .t b,.row.past .n,.row.past .r{color:var(--ink4)}
  /* 校运会日期跨度：两端对齐的大字日期，中间一条 2px 细线；今天那端用暖橙 */
  .span{margin-top:48px;position:relative;display:flex;justify-content:space-between;align-items:flex-start}
  .span>i{position:absolute;left:0;right:0;top:22px;height:2px;border-radius:2px;background:#EAE7E4}
  .span .end{position:relative;display:flex;flex-direction:column;gap:2px;background:var(--bg);padding-right:20px}
  .span .end:last-child{align-items:flex-end;padding-right:0;padding-left:20px}
  .span .end b{font-size:40px;font-weight:600;letter-spacing:-1.4px;color:var(--ink3);font-variant-numeric:tabular-nums;line-height:1.1}
  .span .end em{font-style:normal;font-size:18px;font-weight:600;color:var(--ink4);letter-spacing:-.2px}
  .span .end.on b{color:#C97A4B;font-weight:700}
  .span .end.on em{color:#C97A4B}
  .hol.mil{background:color-mix(in srgb,#6B8F4E 12%,white);color:color-mix(in srgb,#6B8F4E 78%,black)}
  .whead div i{display:block;font-style:normal;font-size:11px;font-weight:600;opacity:.72;margin-top:1px}
  .nxt .tip{margin-top:12px;font-size:20px;font-weight:600;letter-spacing:-.2px;opacity:.6}
  /* 下节课 */
  .focus{margin-top:40px;background:var(--surface);border-radius:24px;padding:10px}
  .cur{display:flex;align-items:center;gap:16px;padding:18px 22px 20px}
  .cur .tag{font-size:17px;font-weight:600;color:var(--ink4);letter-spacing:-.2px}
  .cur .nm{font-size:21px;font-weight:600;color:var(--ink3);letter-spacing:-.4px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .cur .to{margin-left:auto;font-size:19px;font-weight:600;color:var(--ink4);white-space:nowrap}
  .nxt{border-radius:18px;padding:30px 30px 32px}
  .nxt .tag{font-size:19px;font-weight:600;letter-spacing:-.2px;opacity:.75}
  .nxt .big{margin-top:6px;font-size:76px;font-weight:700;letter-spacing:-3.5px;line-height:1;font-variant-numeric:tabular-nums}
  .nxt .big small{font-size:34px;font-weight:600;letter-spacing:-1px;margin-left:8px;opacity:.65}
  .nxt .nm{margin-top:18px;font-size:38px;font-weight:600;letter-spacing:-1.1px;line-height:1.2}
  .nxt .loc{margin-top:8px;font-size:24px;font-weight:600;letter-spacing:-.4px;opacity:.75;display:flex;gap:22px}
  .clock{margin-left:18px;color:var(--head)}
  .rest{margin-top:16px;background:var(--surface);border-radius:24px;padding:4px 0}
  .rest .lab{padding:20px 28px 6px;font-size:17px;font-weight:600;color:var(--ink4)}
  /* 作息条：分格时间线，替代点号串 */
  .routine{margin-top:16px;background:var(--surface);border-radius:24px;display:flex;padding:14px 4px}
  .routine .it{flex:1;min-width:0;display:flex;flex-direction:column;align-items:center;gap:3px;padding:0 2px}
  .routine .it+.it{border-left:1px solid var(--surface2)}
  .routine .it b{font-size:15px;font-weight:700;color:var(--ink);font-variant-numeric:tabular-nums;letter-spacing:-.6px;white-space:nowrap}
  .routine .it span{font-size:15px;font-weight:600;color:var(--ink3);letter-spacing:-.2px;white-space:nowrap}
  /* 考试键值网格：严格三列（考场 / 座位 / 监考），每列定宽，标签与数值分列对齐；
     缺项留空占位，保证多场考试竖向对齐；备注独占一整行 */
  .eg{display:grid;grid-template-columns:minmax(0,1fr) minmax(0,1fr);column-gap:40px;row-gap:6px;margin-top:9px}
  .eg .kv{display:flex;align-items:baseline;gap:7px;min-width:0;font-size:18px;font-weight:600;letter-spacing:-.2px;color:var(--ink2)}
  .eg .kv i{flex:none;font-style:normal;font-weight:600;color:var(--ink4);font-size:17px;letter-spacing:0}
  .eg .kv span{min-width:0;overflow-wrap:anywhere;line-height:1.35}
  .eg .kv.v1{grid-column:1}
  .eg .kv.v2{grid-column:2}
  .eg .kv.v3{grid-column:3}
  .eg .kv.note{grid-column:1/-1;font-weight:500;color:var(--ink3)}
  .eg .kv.note i{display:none}
  `

  const tint = (c, pct = 14) => `color-mix(in srgb, ${c} ${pct}%, white)`
  const shade = (c) => `color-mix(in srgb, ${c} 82%, black)`
  const hm = (m) => `${Math.floor(m / 60)}:${p2(m % 60)}`
  /* 「西校区 3#C201」→「西校区 3 栋 C201」 */
  const room = (s) => String(s ?? '').replace(/(\d+)#\s*/g, '$1 栋 ')

  const NOON = 12 * 60 + 30, EVE = 17 * 60 + 50
  const part = (m) => (m < NOON ? 0 : m < EVE ? 1 : 2)
  /* 估算文本宽度（px）：中文按 1em，ASCII 按 0.55em */
  const textW = (s, em) => [...s].reduce((w, ch) => w + (ch.charCodeAt(0) < 0x2e80 ? 0.55 : 1) * em, 0)
  const ROW_W = 780 - 88 - 56 - 12 - 20 - 172 - 20
  /* 课名 + 地点一行放不下时，地点换到课名下方，课名不折行 */
  const row = (c) => {
    const loc = room(c.location)
    const extra = textW(c.sub ?? '', 17) + (c.badge ? textW(c.badge, 15) + 34 : 0)
    const fits = !c.from && textW(c.name, 24) + extra + 20 + textW(loc, 19) <= ROW_W
    const was = c.from ? `<div class="was">原来 ${hm(c.from.start)} – ${hm(c.from.end)}，${esc(room(c.from.location))}</div>` : ''
    const cls = c.mark === 'del' ? 'gone' : c.mark ? 'chg' : ''
    const nm = `${esc(c.name)}${c.sub ? `<small>${esc(c.sub)}</small>` : ''}${c.badge ? `<b class="bd" style="background:${tint(c.color, 18)};color:${shade(c.color)}">${esc(c.badge)}</b>` : ''}`
    if (c.mark === 'del') return `<div class="row gone"><div class="dot"></div><div class="t"><b>${hm(c.start)}</b> – ${hm(c.end)}</div><div class="n">${esc(c.name)}</div><div class="r">${c.word}不上</div></div>`
    /* 有改动的行统一用蓝色点 + 蓝色时间，一眼看出哪条是这次调课的结果 */
    return `<div class="row ${cls}"><div class="dot" style="background:${c.mark ? 'var(--accent)' : c.color}"></div><div class="t"><b>${hm(c.start)}</b> – ${hm(c.end)}</div>${
      fits
        ? `<div class="n">${nm}${was}</div><div class="r">${esc(loc)}</div>`
        : `<div class="n">${nm}<div class="r sub">${esc(loc)}</div>${was}</div>`
    }</div>`
  }
  /* 上午 / 下午 / 晚上各一张卡片 */
  const cards = (list, cls = '') => {
    const groups = [[], [], []]
    for (const c of list) groups[part(c.start)].push(c)
    return groups.filter((g) => g.length).map((g) => `<div class="card ${cls}">${g.map(row).join('')}</div>`).join('')
  }
  /* 考试行：色点 + 时间列（与课程行同宽同基线）+ 内容列。
     内容列第一行是「课名 + 考试徽标」；下面是两列键值（考场 / 监考），
     标签弱化、值左对齐，多场考试也能竖着对齐。座位号属于个人隐私，
     群里发不看这个，一律不渲染。 */
  const examRow = (c) => {
    const color = EXAM_COLOR
    const invite = asList(c.invigilators)
    const nm = `${esc(c.name)}<b class="bd" style="background:${tint(color, 18)};color:${shade(color)}">考试</b>`
    const cols = [{ k: '考场', v: c.location ? room(c.location) : '' }, { k: '监考', v: invite.join('、') }]
    const grid = cols.map((x, i) => `<div class="kv v${i + 1}"><i>${x.v ? esc(x.k) : ''}</i><span>${esc(x.v)}</span></div>`).join('')
    const note = c.note ? `<div class="kv note"><span>${esc(String(c.note))}</span></div>` : ''
    const multi = cols.some((x) => x.v) || !!note
    const dotStyle = multi ? `background:${color};align-self:flex-start;margin-top:9px` : `background:${color}`
    const tStyle = multi ? 'align-self:flex-start;padding-top:3px' : ''
    return `<div class="row"><div class="dot" style="${dotStyle}"></div><div class="t" style="${tStyle}"><b>${hm(c.start)}</b> – ${hm(c.end)}</div><div class="n">${nm}${multi ? `<div class="eg">${grid}${note}</div>` : ''}</div></div>`
  }
  /* 线上考试：没有节次、没有考场、没有监考，只有一个日期区间和平台。
     时间栏不显示假时间，改放「线上」二字；平台 + 课程号收在下面两列，
     和线下考试的两列网格同一套对齐规则。 */
  const onlineRow = (c) => {
    const color = EXAM_COLOR
    const nm = `${esc(c.name)}<b class="bd" style="background:${tint(color, 18)};color:${shade(color)}">线上考试</b>`
    const cols = [{ k: '平台', v: c.platform ? String(c.platform) : '' }, { k: '课程号', v: c.courseId ? String(c.courseId) : '' }]
    const grid = cols.map((x, i) => `<div class="kv v${i + 1}"><i>${x.v ? esc(x.k) : ''}</i><span>${esc(x.v)}</span></div>`).join('')
    const span = c.span ? `<div class="kv note"><span>${esc(String(c.span))}</span></div>` : ''
    const note = c.note ? `<div class="kv note"><span>${esc(String(c.note))}</span></div>` : ''
    return `<div class="row"><div class="dot" style="background:${color};align-self:flex-start;margin-top:9px"></div><div class="t" style="align-self:flex-start;padding-top:3px"><b>线上</b></div><div class="n">${nm}<div class="eg">${grid}${span}${note}</div></div></div>`
  }
  const isOnline = (c) => !!c.platform || !!c.online
  /* 课程与考试同一张卡里按时间混排（上午 / 下午 / 晚上各一张）；
     没有时间的线上考试单独一张卡，永远排在最上面 */
  const cardsWithExams = (list, exams, cls = '') => {
    const online = exams.filter(isOnline)
    const rest = exams.filter((c) => !isOnline(c))
    const items = [...list.map((c) => ({ ...c, _exam: false })), ...rest.map((c) => ({ ...c, _exam: true }))]
    const groups = [[], [], []]
    for (const c of items) groups[part(c.start)].push(c)
    return groups.filter((g) => g.length).map((g) => `<div class="card ${cls}">${g.sort((a, b) => a.start - b.start).map((c) => (c._exam ? examRow(c) : row(c))).join('')}</div>`).join('')
      + (online.length ? `<div class="card ${cls}">${online.map(onlineRow).join('')}</div>` : '')
  }
  /* 考试信息全部贴在各自的行内，不再另起脚注，避免看不出哪条属于哪场 */
  const top = (label, unit = '') => `<div class="top"><img class="logo" src="${LOGO}"><div class="when">${label}${unit ? `<span class="unit">${esc(unit)}</span>` : ''}</div></div>`
  const holSpan = (date) => HOLIDAYS.find(([, a, b]) => date >= a && date <= b)
  /* 假期文案：「国庆节，放到 10 / 7」 */
  const holText = (date) => { const h = holSpan(date); return h[1] === h[2] ? `${h[0]}，放 1 天` : `${h[0]}，放到 ${mdShort(h[2])}` }

  /* 假期前一天（非假期）早上提醒 */
  const holTomorrow = (date) => { const t = addDays(date, 1); return !holidayOf(date) && holidayOf(t) ? holSpan(t) : null }

  /* 校运会 / 体育类活动：不知道具体赛程，只有整段日期。
     版面只讲「今天在活动里、还剩几天」，不编造项目，
     主标题统一是活动名，副标题给日期区间与第几天，
     下面一条逐日条标出今天位置，收尾一行说明停课。配色用运动场暖橙。 */
  const SPORTS_COLOR = '#C97A4B'
  const isSports = (e) => e.kind === 'sports' || (!e.schedule && !e.units ? false : /运动会|校运会|运动|体育文化节/.test(e.name ?? ''))
  function sportsPage(date, e, day) {
    const isToday = day === date
    const total = diffDays(e.end, e.start) + 1
    const nth = diffDays(day, e.start) + 1
    const word = isToday ? '今天' : '明天'
    const items = agendaOf(day).filter((c) => c.source === 'event').map((c) => ({ ...c, color: SPORTS_COLOR }))
    const hasData = items.length > 0
    const h1 = `${word}${e.name}`
    /* 没有赛程数据时，副标题只讲「走到第几天 / 还剩几天」，不再重复下面的日期卡 */
    const h2 = hasData
      ? `<em>${hm(items[0].start)}</em> – <em>${hm(items.at(-1).end)}</em>，共 <em>${items.length}</em> 项`
      : total > 1
        ? nth === total ? `第 <em>${nth}</em> 天，最后一天` : `第 <em>${nth}</em> 天，还有 <em>${total - nth}</em> 天`
        : '就这一天'
    /* 三天以上：一天一行，日期 / 第几天 / 星期，今天那行点实心 + 标签，过去的天压灰 */
    const days = Array.from({ length: total }, (_, i) => addDays(e.start, i))
    const dayRows = total > 2
      ? `<div class="card">${days.map((d, i) => {
        const on = d === day, past = d < day
        const dot = on ? `background:${SPORTS_COLOR}` : past ? 'box-shadow:inset 0 0 0 2px #E4E1DE' : 'box-shadow:inset 0 0 0 2px #D9D6D3'
        const mark = on ? `<b class="bd" style="background:${tint(SPORTS_COLOR, 18)};color:${shade(SPORTS_COLOR)}">${word}</b>` : ''
        return `<div class="row${past ? ' past' : ''}"><div class="dot" style="${dot}"></div><div class="t"><b>${mdShort(d)}</b></div><div class="n">第 ${i + 1} 天${mark}</div><div class="r">${WD[weekdayOf(d)]}</div></div>`
      }).join('')}</div>`
      : ''
    /* 两天活动用日期跨度：首尾日期做大字号顶到两端，中间拉一条细线，今天那端暖橙。
       多于两天才退回一天一行的列表（列表超过两行才有可读性）。 */
    const spanCard = total === 2
      ? `<div class="span"><i></i>${days.map((d) => {
        const on = d === day
        const lab = `${WD[weekdayOf(d)]}${on ? ` · ${word}` : ''}`
        return `<div class="end${on ? ' on' : ''}"><b>${mdShort(d)}</b><em>${lab}</em></div>`
      }).join('')}</div>`
      : ''
    /* 主标题已经写了活动名，标签只用来补充「几年级」，不重复活动名 */
    const tag = e.unit ? `<span class="unit" style="background:${tint(SPORTS_COLOR, 14)};color:${shade(SPORTS_COLOR)}">${esc(e.unit)}</span>` : ''
    const notice = e.notice ? `<div class="card tight"><div class="blank sm">${esc(e.notice)}</div></div>` : ''
    return `<div class="page">${top(`${mdShort(day)} ${wdText(day)}`)}
      <div class="h1 xl">${esc(h1)}${tag}</div>
      <div class="h2">${h2}</div>
      ${items.length ? `<div class="prog" style="--prog:${SPORTS_COLOR}"><i style="width:${Math.max(4, Math.min(100, Math.round((nth / total) * 100)))}%"></i></div>` : ''}
      ${hasData ? cards(items) : ''}
      ${spanCard || dayRows}
      ${notice}
    </div>`
  }

  /* 事件图：无日程数据 → 原样大标题页（今天军训 / 明天开始军训）；
     带 schedule/units（军训）→ 完整日程页：第 N/14 天 + 进度条 + 分时段卡片 +（晚报）建议闹钟 +（日报）作息行 */
  function eventPage(date, e, day) {
    if (isSports(e)) return sportsPage(date, e, day)
    if (!e.schedule && !e.units) {
      const left = diffDays(e.end, day)
      const h1 = day === date ? `今天${esc(e.name)}` : `明天开始${esc(e.name)}`
      const h2 = e.start === e.end ? '' : left === 0 ? '最后一天' : day === e.start ? `到 <em>${mdShort(e.end)}</em>` : `到 <em>${mdShort(e.end)}</em>，还有 <em>${left}</em> 天`
      return `<div class="page">${top(`${mdShort(day)} ${wdText(day)}`)}
        <div class="h1">${h1}</div>${h2 ? `<div class="h2">${h2}</div>` : ''}
      </div>`
    }
    const isToday = day === date, first = day === e.start, last = day === e.end
    const nth = diffDays(day, e.start) + 1, total = diffDays(e.end, e.start) + 1
    const raw = blocksOf(day, e)
    const items = agendaOf(day)
    const routine = routineOf(e)
    const word = isToday ? '今天' : '明天'
    const h1 = first ? `${word}开始${esc(e.name)}` : last ? `${word}${esc(e.name)}最后一天` : `${word}${esc(e.name)}第 ${nth} 天`
    const special = items.find((c) => c !== items[0] && milKind(c.rawname ?? c.name) === 'field')
    const h2 = items.length
      ? `<em>${hm(items[0].start)}</em> 开训，<em>${hm(items.at(-1).end)}</em> 收操${special ? `，${esc(special.rawname ?? special.name)}` : ''}`
      : raw?.length === 0 ? `第 ${nth} 天，休整` : `第 ${nth} 天，安排以连队通知为准`
    const a = !isToday && items.length ? milAlarm(items, routine) : null
    const routineLine = routine.length ? `<div class="routine">${routine.map((r) => `<div class="it"><b>${hm(r.start)}${r.end > r.start ? `–${hm(r.end)}` : ''}</b><span>${esc(r.name)}</span></div>`).join('')}</div>` : ''
    return `<div class="page">${top(`${mdShort(day)} ${wdText(day)}`, e.unit)}
      <div class="h1">${h1}</div>${h2 ? `<div class="h2">${h2}</div>` : ''}
      ${items.length ? `<div class="prog"><i style="width:${Math.max(0, Math.min(100, Math.round((nth / total) * 100)))}%"></i></div>` : ''}
      ${a ? `<div class="alarm"><div><div class="lab">建议闹钟</div><div class="big">${a.wake}</div></div><div class="first"><i>第一项</i>${esc(a.first.name)}${esc(a.first.sub ?? '')}</div></div>` : ''}
      ${items.length ? cards(items, isToday ? '' : 'tight') : ''}
      ${isToday ? routineLine : ''}
    </div>`
  }

  /* 要不要推：早报当天有课 / 有事件 / 明天起放假；
     晚报明天有课 / 明天开始事件 / 明天军训有日程数据（含休整）；假期中不推；
     周报这周有任何日程项（含军训块）才推，无日程的裸事件周不推（兼容旧行为） */
  function shouldPush(mode, date) {
    if (mode === 'week') return weekDays(date).some((x) => agendaOf(x.d).length > 0)
    if (mode === 'day') return dayOf(date).length > 0 || !!holTomorrow(date) || !!eventOf(date) || extrasOf(date).some(isExam)
    const tmr = addDays(date, 1), evT = eventOf(tmr)
    /* 考试日是裸事件（无 schedule）也要推晚报 */
    return dayOf(tmr).length > 0 || (!!evT && !eventOf(date)) || (!!evT && blocksOf(tmr, evT) != null) || extrasOf(tmr).some(isExam)
  }

  /* 全是线上考试时，标题下就一句话交代截止日（线上考试没有固定时刻，谈不上闹钟） */
  const onlineSpan = (exs) => {
    if (!exs.length || !exs.every(isOnline)) return ''
    const m = String(exs[0].span ?? '').match(/(\d+)\s*\/\s*(\d+)\s*[–—~-]\s*(\d+)\s*\/\s*(\d+)/)
    return m ? `线上完成，${Number(m[3])} / ${Number(m[4])} 截止` : '线上完成'
  }
  function dayPage(date) {
    const ev = eventOf(date)
    if (ev && !extrasOf(date).some(isExam)) return eventPage(date, ev, date)
    const all = dayOf(date), hol = holidayOf(date), ht = holTomorrow(date)
    const exams = all.filter(isExam)
    const list = all.filter((c) => !isExam(c))
    const sw = swapOf(date)
    const h1 = hol ? '今天放假'
      : exams.length && !list.length ? `今天 ${exams.length} 场${exams.every(isOnline) ? '线上' : ''}考试`
      : list.length || exams.length ? `今天 ${list.length ? `${list.length} 节课` : ''}${list.length && exams.length ? ' + ' : ''}${exams.length ? `${exams.length} 场考试` : ''}`
      : '今天没课'
    const timed = all.filter((c) => Number.isFinite(c.start))
    const h2 = hol ? holText(date)
      : ht ? `明天起放假，放到 <em>${mdShort(ht[2])}</em>`
      : timed.length ? `${sw ? `补 ${mdShort(sw.as)} ${WD[weekdayOf(sw.as)]}的课，` : ''}<em>${hm(timed[0].start)}</em> 开始，<em>${hm(timed.at(-1).end)}</em> ${!list.length && exams.length ? '结束' : '下课'}`
      : onlineSpan(exams)
    return `<div class="page">${top(`${mdShort(date)} ${wdText(date)}`)}
      <div class="h1${exams.length ? ' xl' : ''}">${h1}</div>${h2 ? `<div class="h2">${h2}</div>` : ''}
      ${all.length ? cardsWithExams(list, exams) : ''}
    </div>`
  }

  function eveningPage(date) {
    const tmr = addDays(date, 1), ev = eventOf(tmr)
    const tmrAll = dayOf(tmr), tmrExams = tmrAll.filter(isExam)
    /* 明天开始事件，或军训期间（明天有日程数据，含休整日）→ 事件页；但明天有考试时走考试页 */
    if (ev && !tmrExams.length && (!eventOf(date) || blocksOf(tmr, ev) != null)) return eventPage(date, ev, tmr)
    const list = tmrAll.filter((c) => !isExam(c)), hol = holidayOf(tmr), a = alarmFor(tmrAll)
    const sw = swapOf(tmr)
    const h1 = hol ? '明天放假'
      : tmrExams.length && !list.length ? `明天 ${tmrExams.length} 场${tmrExams.every(isOnline) ? '线上' : ''}考试`
      : list.length || tmrExams.length ? `明天 ${list.length ? `${list.length} 节课` : ''}${list.length && tmrExams.length ? ' + ' : ''}${tmrExams.length ? `${tmrExams.length} 场考试` : ''}`
      : '明天没课'
    /* 线上考试没有固定时刻，标题下直接给截止日，替代闹钟卡那句话 */
    const onlineH2 = onlineSpan(tmrExams)
    const h2 = list.length || tmrExams.length ? (sw ? `补 ${mdShort(sw.as)} ${WD[weekdayOf(sw.as)]}的课` : onlineH2) : hol ? holText(tmr) : '睡个好觉'
    return `<div class="page">${top(`${mdShort(tmr)} ${wdText(tmr)}`)}
      <div class="h1${tmrExams.length ? ' xl' : ''}">${h1}</div>${h2 ? `<div class="h2">${h2}</div>` : ''}
      ${a ? `<div class="alarm"><div><div class="lab">建议闹钟</div><div class="big">${p2(Math.floor(toMin(a.wake) / 60))}:${p2(toMin(a.wake) % 60)}</div></div><div class="first"><i>${isExam(a.first) ? '考试' : '第一节'}</i>${esc(a.first.name)}</div></div>` : ''}
      ${tmrAll.length ? cardsWithExams(list, tmrExams, 'tight') : ''}
    </div>`
  }

  const weekDays = (date) => {
    const mon = mondayOf(date)
    return Array.from({ length: 7 }, (_, i) => {
      const d = addDays(mon, i), ev = eventOf(d)
      return { d, wd: i + 1, list: dayOf(d), agenda: agendaOf(d), hol: holidayOf(d), ev, raw: ev ? blocksOf(d, ev) : null }
    })
  }
  const weekTotal = (date) => weekDays(date).reduce((s, x) => s + x.list.length, 0)
  /* 军训块在周格里的短名：保留（捕俘拳）区分科目，「队列训练」+ 考核 →「队列考核」 */
  const wkName = (c) => (c.badge ? `${c.name.replace(/训练$/, '')}${c.badge}` : c.name) + (c.sub ?? '')
  function weekPage(date) {
    const wk = weekOf(date), days = weekDays(date)
    const n = days.some((x) => x.wd > 5 && (x.list.length || x.raw?.length)) ? 7 : 5
    const shown = days.slice(0, n)
    const total = shown.reduce((s, x) => s + x.list.length, 0)
    /* 整周都是带日程的事件（军训周）→ 按时段桶（早 / 上午 / 下午 / 晚）排块，不走节次网格 */
    const milWeek = shown.every((x) => x.ev) && shown.some((x) => x.raw?.length)
    let cells = '', gridRows = ''
    if (milWeek) {
      const BUCKETS = [[0, 8 * 60, '早'], [8 * 60, 12 * 60 + 30, '上午'], [12 * 60 + 30, 17 * 60 + 50, '下午'], [17 * 60 + 50, 24 * 60, '晚']]
      const bOf = (m) => BUCKETS.findIndex((b) => m < b[1])
      const used = new Set()
      for (const x of shown) for (const c of x.agenda) { used.add(bOf(c.start)); used.add(bOf(c.end - 1)) }
      const rows = BUCKETS.map((b, i) => i).filter((i) => used.has(i))
      const rowPos = new Map(rows.map((b, i) => [b, i + 1]))
      gridRows = `grid-auto-rows:minmax(54px,auto)`
      for (const b of rows) {
        const earliest = Math.min(...shown.flatMap((x) => x.agenda.filter((c) => bOf(c.start) === b).map((c) => c.start)))
        cells += `<div class="pn" style="grid-row:${rowPos.get(b)}">${BUCKETS[b][2]}<i>${Number.isFinite(earliest) ? fmt(earliest) : ''}</i></div>`
      }
      for (const x of shown) {
        for (const c of x.agenda) {
          const r1 = rowPos.get(bOf(c.start)), r2 = rowPos.get(bOf(c.end - 1))
          cells += `<div class="blk" style="grid-column:${x.wd + 1};grid-row:${r1} / span ${Math.max(1, r2 - r1 + 1)};background:${tint(c.color)};color:${shade(c.color)}"><em>${fmt(c.start)}–${fmt(c.end)}</em><b>${esc(wkName(c))}</b><span>${esc(room(c.location))}</span></div>`
        }
        if (!x.agenda.length) cells += `<div class="cell" style="grid-column:${x.wd + 1};grid-row:1 / span ${rows.length}"></div>`
      }
    } else {
      for (let p = 1; p <= lastNode; p++) {
        const sl = slots.get(p)
        cells += `<div class="pn" style="grid-row:${p}">${p}${sl ? `<i>${fmt(sl.start)}</i>` : ''}</div>`
        for (const x of shown) {
          const c = x.list.find((c) => c.startNode === p)
          const covered = x.list.some((c) => c.startNode < p && p <= c.endNode)
          if (x.ev) { const ev = x.ev; const mil = ev.schedule || ev.units ? ' mil' : ''; if (p === 1) cells += `<div class="hol${mil}" style="grid-column:${x.wd + 1};grid-row:1 / span ${lastNode}">${esc(ev.name)}</div>`; continue }
          if (x.hol) { if (p === 1) cells += `<div class="hol" style="grid-column:${x.wd + 1};grid-row:1 / span ${lastNode}">${x.hol}</div>`; continue }
          if (c) cells += `<div class="blk" style="grid-column:${x.wd + 1};grid-row:${c.startNode} / span ${c.endNode - c.startNode + 1};background:${tint(c.color)};color:${shade(c.color)}"><em>${fmt(c.start)}–${fmt(c.end)}</em><b>${esc(c.name)}</b><span>${esc(room(c.location))}</span></div>`
          else if (!covered) cells += `<div class="cell" style="grid-column:${x.wd + 1};grid-row:${p}"></div>`
        }
      }
    }
    const evs = [...new Set(shown.map((x) => x.ev?.name).filter(Boolean))]
    const milUnit = shown.find((x) => x.ev?.unit)?.ev?.unit ?? ''
    const busiest = [...shown].sort((a, b) => b.list.length - a.list.length)[0]
    const free = total ? shown.filter((x) => !x.list.length && !x.hol && !x.ev) : []
    let h1, h2
    if (milWeek) {
      const firstEv = shown.find((x) => x.ev), lastEv = [...shown].reverse().find((x) => x.ev)
      const a = diffDays(firstEv.d, firstEv.ev.start) + 1, b = diffDays(lastEv.d, lastEv.ev.start) + 1
      h1 = `${esc(firstEv.ev.name)}第 ${a}–${b} 天`
      const hasWknd = shown.some((x) => x.wd > 5 && x.raw?.length)
      const ends = shown.find((x) => x.d === x.ev.end)
      h2 = hasWknd ? '周六日照常训练' : ends && ends.wd < 7 ? `${WD[ends.wd]}结束` : ''
    } else {
      h1 = total ? `这周 ${total} 节课` : `这周${esc(evs.join('、'))}`
      h2 = free.length ? `${free.map((x) => WD[x.wd]).join('、')}没课` : busiest?.list.length ? `${WD[busiest.wd]}最满，${busiest.list.length} 节` : ''
    }
    return `<div class="page">
      ${top(`第 ${wk} 周`, milWeek ? milUnit : '')}
      <div class="h1">${h1}</div>${h2 ? `<div class="h2">${h2}</div>` : ''}
      <div class="week" style="--n:${n}">
        <div class="whead"><div></div>${shown.map((x) => `<div class="${x.d === date ? 'today' : x.hol ? 'off' : ''}">${WD1[x.wd]} ${toDate(x.d).getDate()}${x.ev && x.raw != null ? `<i>第 ${diffDays(x.d, x.ev.start) + 1} 天</i>` : ''}</div>`).join('')}</div>
        <div class="grid"${gridRows ? ` style="${gridRows}"` : ''}>${cells}</div>
      </div>
    </div>`
  }

  /* ---------- 调课：推那一天的完整课表，改动原地标出 ---------- */
  /* 日期口语：今天 / 明天 / 周四（跨周加日期） */
  const dayWord = (d, today) => { const n = diffDays(d, today); return n === 0 ? '今天' : n === 1 ? '明天' : n < 7 ? WD[weekdayOf(d)] : n < 14 ? `下${WD[weekdayOf(d)]}` : `${mdShort(d)} ${WD[weekdayOf(d)]}` }
  /* 某天的有效日程（事件日 = 军训块 + extras，否则常规课），用于新旧对比 */
  const agendaFull = (d, t, sl) => (eventOf(d, t) ? agendaOf(d, t, sl) : dayOf(d, t, sl))
  /* 新课表的一天 + 被取消的旧课，每行带 mark: move | add | del */
  function dayDiff(d) {
    const same = (a, b) => a.name === b.name && a.start === b.start && a.end === b.end && a.location === b.location
    const before = agendaFull(d, oldTable, slotsOf(oldTable)), after = agendaFull(d, table, slots)
    const gone = before.filter((a) => !after.some((b) => same(a, b)))
    const list = after.map((b) => ({ ...b, mark: before.some((a) => same(a, b)) ? null : 'add' }))
    for (const a of gone) {
      const m = list.find((b) => b.mark === 'add' && b.name === a.name)
      if (m) { m.mark = 'move'; m.from = a } else list.push({ ...a, mark: 'del', word: dayWord(d, date) })
    }
    /* 今天已经上完（新旧都已下课）的课改了也不算调整 */
    const now = d === date && /^\d{1,2}:\d{2}$/.test(time) ? toMin(time) : -Infinity
    const done = (c) => c.mark && c.end <= now && (!c.from || c.from.end <= now)
    const kept = list.filter((c) => !(c.mark === 'del' && done(c)))
    for (const c of kept) if (done(c)) { c.mark = null; delete c.from }
    kept.sort((a, b) => a.start - b.start)
    return { list: kept, n: kept.filter((c) => c.mark).length }
  }
  function changesPage(date, target) {
    const { list, n } = dayDiff(target)
    const w = dayWord(target, date)
    const one = n === 1 ? list.find((c) => c.mark) : null
    const h2 = one
      ? one.mark === 'del' ? `${esc(one.name)} ${w}不上` : one.mark === 'add' ? (isExam(one) ? `${esc(one.name)} 考试` : `新课 ${esc(one.name)}`) : `${esc(one.name)} 改到 <em>${hm(one.start)}</em>`
      : `<em>${n}</em> 处调整`
    const ev = eventOf(target)
    const [t1, t2] = ev ? [`${w}${esc(ev.name)}有调整`, h2] : [`${w}课表有调整`, h2]
    /* 停课后若两周内同一门课在别天补回来，把补课那行一起画在下面：一张图讲完停课与补课 */
    const makeup = (() => {
      const gone = list.filter((c) => c.mark === 'del')
      if (gone.length !== 1) return ''
      const want = gone[0].name
      for (let i = 1; i <= 14; i++) {
        const d = addDays(target, i)
        const hit = dayOf(d, table, slots).find((c) => c.name === want && c.source === 'extra' && Number.isFinite(c.start))
        if (hit) return `<div class="rest"><div class="lab">${dayWord(d, date)} ${mdShort(d)} 补课</div>${row({ ...hit, mark: 'add' })}</div>`
      }
      return ''
    })()
    return `<div class="page">${top(`${mdShort(target)} ${wdText(target)}`)}
      <div class="h1">${t1}</div>${t2 ? `<div class="h2">${t2}</div>` : ''}
      ${cardsWithExams(list.filter((c) => !isExam(c)), list.filter(isExam))}
      ${makeup}
    </div>`
  }

  /* 临时通知：管理员的一句话，直接大字 */
  function noticePage(date) {
    if (!text) throw new Error('notice 需要通知文字')
    const long = [...text].length > 14
    return `<div class="page">${top(`${mdShort(date)} ${wdText(date)}`)}
      <div class="h2" style="margin-top:44px">通知</div>
      <div class="h1" style="margin-top:8px${long ? ';font-size:46px;letter-spacing:-1.2px;line-height:1.25' : ''}">${esc(text)}</div>
    </div>`
  }

  /* ---------- 下节课：上课前几分钟 / 课中推。文案按间隔自动分：连堂 / 短间隔 / 课间 / 长空档 / 最后一节 ---------- */
  const dur = (m) => (m < 60 ? `${m} 分钟` : m % 60 === 0 ? `${m / 60} 小时` : `${Math.floor(m / 60)} 小时 ${m % 60} 分`)
  const SHORT_GAP = 10, BREAK = 30, SEGMENT = 60
  function nextPage(date) {
    if (!/^\d{1,2}:\d{2}$/.test(time)) throw new Error('next 需要 time（HH:MM）')
    const now = toMin(time), list = agendaOf(date)
    if (!list.length) return ''
    const ev = eventOf(date)
    /* 军训语境词表：上课→集合 / 下课→收操 / 连堂→连场 / 教室→场地 */
    const W = ev
      ? { soon: '集合', now: '集合了', endV: '收操', last: '今天最后一项', doing: '进行中', prevTag: '上一项', doneV: '已收操', joined: '连场', noMove: '场地不变', move: '需换场地', short: '仅休息', gapW: '休息', nextW: '下一项' }
      : { soon: '上课', now: '上课了', endV: '下课', last: '最后一节', doing: '正在上', prevTag: '上节', doneV: '已下课', joined: '连堂', noMove: '无需更换教室', move: '下节需要更换教室', short: '仅间隔', gapW: '课间', nextW: '下节' }
    /* 正在上的课（下课那一分钟仍算）；没有就看刚下课不久（≤ BREAK 分钟）的上一节，课间推送时文案才能接上 */
    const cur = list.find((c) => c.start <= now && now <= c.end)
    const next = list.find((c) => c !== cur && c.start >= now && (!cur || c.start >= cur.end))
    if (!cur && !next) return ''
    const prev = cur ? null : [...list].reverse().find((c) => c.end <= now && now - c.end <= BREAK)
    const ref = cur ?? prev
    const idx = (c) => list.indexOf(c)
    const after = next ? list.slice(idx(next) + 1) : []
    const same = ref && next && room(next.location) === room(ref.location)
    const move = ref && next && !same
    let h1, h2, tag
    if (!ref) {
      const wait = next.start - now
      const before = list[idx(next) - 1]
      const session = ev
        ? next.start < 8 * 60 ? '早训' : next.start < 12 * 60 ? '上午场' : next.start < 18 * 60 + 30 ? '下午场' : '晚训'
        : next.start < 12 * 60 ? '上午' : next.start < 17 * 60 ? '下午' : '晚上'
      const restart = before && next.start - before.end >= SEGMENT
      h1 = wait <= 0 ? W.now : `${dur(wait)}后${W.soon}`
      h2 = `<em>${hm(next.start)}</em> 开始`
      const lead = { 下午: '午休结束', 下午场: '午休结束', 晚上: '晚饭后', 晚训: '晚饭后' }[session]
      if (restart && lead) h2 = `${lead}，${h2}`
      tag = idx(next) === 0 || restart ? `${session}${ev ? '' : '第一节'}` : next.periods
    } else if (!next) {
      h1 = W.last
      h2 = `<em>${hm(cur.end)}</em> ${W.endV}`
      tag = W.doing
    } else {
      const gap = next.start - ref.end
      h1 = `${W.nextW} ${esc(next.name)}`
      tag = W.nextW
      const where = same ? W.noMove : W.move
      if (gap <= 0) { h2 = `${W.joined}，<em>${hm(next.start)}</em> ${ev ? '集合' : '开始'}，${where}`; tag = W.joined }
      else if (gap <= SHORT_GAP) h2 = `${W.short} <em>${gap}</em> 分钟，${move ? `${W.move}，请尽快前往` : where}`
      else if (gap <= BREAK) h2 = `${W.gapW} <em>${gap}</em> 分钟，<em>${hm(next.start)}</em> ${ev ? '集合' : '开始'}，${where}`
      else if (ev && ref.end <= 13 * 60 && next.start >= 13 * 60 + 30) h2 = `<em>${hm(ref.end)}</em> 收操，午休至 <em>${hm(next.start)}</em>`
      else if (ev && ref.end <= 19 * 60 && next.start >= 18 * 60 + 30) h2 = `<em>${hm(ref.end)}</em> 收操，晚饭后 <em>${hm(next.start)}</em> 集合`
      else h2 = `<em>${hm(ref.end)}</em> ${W.endV}，休息 <em>${dur(gap)}</em>`
    }
    const c = next ?? cur
    const bg = tint(c.color, 12), fg = shade(c.color)
    const curLine = cur && next
      ? `<div class="cur"><span class="tag">${W.doing}</span><span class="nm">${esc(cur.name)}</span><span class="to">${hm(cur.end)} ${W.endV}</span></div>`
      : prev && next
        ? `<div class="cur"><span class="tag">${W.prevTag}</span><span class="nm">${esc(prev.name)}</span><span class="to">${hm(prev.end)} ${W.doneV}</span></div>`
        : ''
    const focus = `<div class="focus">
      ${curLine}
      <div class="nxt" style="background:${bg};color:${fg}">
        <div class="tag">${tag}${tag === c.periods ? '' : `，${c.periods}`}</div>
        <div class="big">${hm(c.start)}<small>– ${hm(c.end)}</small></div>
        <div class="nm">${esc(c.name)}${esc(c.sub ?? '')}</div>
        <div class="loc"><span>${esc(room(c.location))}</span>${c.teacher ? `<span>${esc(c.teacher)}</span>` : ''}</div>
        ${c.note ? `<div class="tip">${esc(c.note)}</div>` : ''}
      </div>
    </div>`
    const rest = after.length ? `<div class="rest"><div class="lab">之后</div>${after.map(row).join('')}</div>` : ''
    return `<div class="page">${top(`${mdShort(date)} ${wdText(date)}<span class="clock">${fmt(now)}</span>`, ev?.unit)}
      <div class="h1">${h1}</div>${h2 ? `<div class="h2">${h2}</div>` : ''}
      ${focus}${rest}
    </div>`
  }

  if (mode === 'schedule') {
    const wk = weekOf(date), sw = swapOf(date), hol = holidayOf(date), ev = eventOf(date)
    const note = sw
      ? `补 ${sw.as} ${WD[weekdayOf(sw.as)]}的课（第 ${weekOf(sw.as)} 周）`
      : ev
        ? ev.schedule || ev.units
          ? `事件「${ev.name}」第 ${diffDays(date, ev.start) + 1}/${diffDays(ev.end, ev.start) + 1} 天${ev.unit ? `（${ev.unit}）` : ''}，常规课不推`
          : `事件「${ev.name}」${ev.start}~${ev.end}，常规课不推`
        : hol ? `假期「${hol}」，常规课不推` : wk < 1 ? '未开学' : wk > table.totalWeeks ? '学期已结束' : ''
    /* push：早报 / 晚报 / 周报在这天到点时会不会真的发（与 /render 的 204 判定同一函数；周报看下周） */
    const push = { morning: shouldPush('day', date), evening: shouldPush('evening', date), week: shouldPush('week', addDays(mondayOf(date), 7)) }
    return {
      note,
      push,
      /* 事件日返回军训块 + extras（source=event 的项 startNode/endNode=0，periods=「第 N 项」），驱动「下一项」推送 */
      classes: agendaOf(date, table, slots, keepCancelled).map((c) => ({
        start: Number.isFinite(c.start) ? fmt(c.start) : '', end: Number.isFinite(c.end) ? fmt(c.end) : '', name: c.rawname ?? c.name, location: c.location ?? '', source: c.source,
        periods: c.periods, startNode: c.startNode, endNode: c.endNode, teacher: c.teacher ?? '', note: c.note ?? '',
        span: c.span ?? '', platform: c.platform ?? '', online: isExam(c) && isOnline(c),
      })),
    }
  }

  /* changes 模式：从 date 起 8 天内（含下周同一天）第一个有改动的日子（其余日子由机器人逐天调用） */
  const PAGES = { day: dayPage, evening: eveningPage, week: weekPage, changes: changesPage, notice: noticePage, next: nextPage }
  let target = date
  if (mode === 'changes') {
    if (!oldTable) throw new Error('changes 需要旧课表 JSON')
    target = requestedTarget || Array.from({ length: 8 }, (_, i) => addDays(date, i)).find((d) => dayDiff(d).n > 0)
    if (!target) return null
    if (dayDiff(target).n === 0) return null
  }
  if (!force && mode !== 'changes' && mode !== 'notice' && mode !== 'next' && !shouldPush(mode, date)) return null
  const body = PAGES[mode](date, target)
  if (!body) return null
  return { html: `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><style>${CSS}</style></head><body>${body}</body></html>`, target }
}
