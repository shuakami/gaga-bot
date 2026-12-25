import test from 'node:test'
import assert from 'node:assert/strict'
import { buildPage, daySchedule } from './page.mjs'

const table = (overrides = {}) => ({
  startDate: '2026-10-12',
  totalWeeks: 4,
  timeSlots: [
    { node: 1, startTime: '08:00', endTime: '08:40' },
    { node: 2, startTime: '08:50', endTime: '09:30' },
    { node: 3, startTime: '09:50', endTime: '10:30' },
  ],
  courses: [
    { day: 3, name: '英语', startNode: 1, step: 2, weeks: [1], location: 'A101', teacher: '老师' },
  ],
  ...overrides,
})

test('取消连堂中的一节后只剩另一节，且整门课可被取消', () => {
  const t = table({ cancels: [{ date: '2026-10-14', node: 2 }] })
  const classes = daySchedule({ table: t, date: '2026-10-14' }).classes
  assert.equal(classes.length, 1)
  assert.equal(classes[0].startNode, 1)
  assert.equal(classes[0].endNode, 1)
  assert.equal(classes[0].teacher, '老师')

  t.cancels.push({ date: '2026-10-14', node: 1 })
  assert.equal(daySchedule({ table: t, date: '2026-10-14' }).classes.length, 0)
})

test('cancels 使用实际日期，swap 日期生效而 as 日期不生效', () => {
  const t = table({
    courses: [
      { day: 3, name: '周三课', startNode: 1, step: 1, weeks: [1] },
      { day: 4, name: '周四课', startNode: 1, step: 2, weeks: [1] },
    ],
    swaps: [{ date: '2026-10-14', as: '2026-10-15' }],
    cancels: [{ date: '2026-10-14', node: 1 }, { date: '2026-10-15', node: 2 }],
  })
  const actual = daySchedule({ table: t, date: '2026-10-14' }).classes
  assert.equal(actual.length, 1)
  assert.equal(actual[0].name, '周四课')
  assert.equal(actual[0].startNode, 2)
  assert.equal(daySchedule({ table: t, date: '2026-10-15' }).classes[0].endNode, 1)
})

test('keepCancelled 保留已停的常规课', () => {
  const t = table({ cancels: [{ date: '2026-10-14', node: 1 }] })
  assert.equal(daySchedule({ table: t, date: '2026-10-14' }).classes[0].startNode, 2)
  assert.equal(daySchedule({ table: t, date: '2026-10-14', keepCancelled: true }).classes[0].startNode, 1)
})

test('changes target 指定日，取消的课显示不上；目标日无差异返回 null', () => {
  const oldTable = table()
  const newTable = table({ cancels: [{ date: '2026-10-14', node: 1 }, { date: '2026-10-14', node: 2 }] })
  const built = buildPage({ table: newTable, oldTable, date: '2026-10-13', mode: 'changes', target: '2026-10-14' })
  assert.ok(built.html.includes('不上'))
  assert.equal(buildPage({ table: newTable, oldTable, date: '2026-10-13', mode: 'changes', target: '2026-10-15' }), null)
})

test('旧课表格式中的 cancels 仍生效', () => {
  const legacy = table({ startDate: '2026-09-21', cancels: [{ date: '2026-09-23', node: 3 }, { date: '2026-09-23', node: 4 }] })
  legacy.courses = [{ day: 3, name: '旧课', startNode: 3, step: 2, weeks: [1] }]
  assert.equal(daySchedule({ table: legacy, date: '2026-09-23' }).classes.length, 0)
})
