import { readFileSync } from 'node:fs'

const { targets } = JSON.parse(readFileSync(0, 'utf8'))
const budget = 100000
const results = targets.map(({ id, usage }) => {
  if (usage?.total_tokens == null) return { id, items: [] }
  const percent = Math.floor(usage.total_tokens * 100 / budget)
  const text = (usage.complete ? '已用 ' : '已记录 ') + percent + '%'
  return { id, items: [{
    key: 'budget', label: '用量预算', text,
    tone: percent >= 100 ? 'warning' : 'neutral',
    detail: usage.total_tokens + ' / ' + budget + ' tokens'
  }] }
})
console.log(JSON.stringify({ results }))
