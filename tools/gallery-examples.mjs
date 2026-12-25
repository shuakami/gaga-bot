import { readFileSync } from 'node:fs'

const root = new URL('../', import.meta.url)
export const table = JSON.parse(readFileSync(new URL('demo/timetable.json', root), 'utf8'))
export const date = '2026-10-14'

// 调课前后使用同一份课表，周三的程序设计课提前，体育课停课。
const updated = structuredClone(table)
const course = updated.courses.find((c) => c.day === 3 && c.startNode === 6)
course.startNode = 3
course.location = '东校区 2#A203'
updated.cancels = [8, 9].map((node) => ({ date, node }))
export const examples = {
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
