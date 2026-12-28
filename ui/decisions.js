'use strict'

// Independent questions can coexist in a group. Picking resolves the tie,
// but a technical warning on a different take still needs a decision.
const pendingReview = r => (r.concern && !r.checked) || (r.close_pick && !r.confirmed)
function starsFor(r) {
  if (pendingReview(r) || r.locked || r.category === 'Uncertain') return 0
  if (r.category === 'Redundant') return 1
  if (r.category !== 'Keep') return 0
  if (r.best) return 5
  if (!r.group) return 4
  return r.category !== r.original || r.checked ? 3 : 2
}

function lastReview() {
  try {
    const saved = JSON.parse(localStorage.getItem('lastReview'))
    if (saved && localStorage.getItem(saved.key)) return saved
  } catch { return null }
}

function createDecisions(report, onError) {
  const groups = [], history = [], { rows } = report
  const key = 'review-v1:' + report.session
  const snapshot = r => ({ id: r.id, best: r.best, category: r.category, checked: r.checked, confirmed: r.confirmed })
  const changed = (r, old) => r.best !== old.best || r.category !== old.category ||
    r.checked !== old.checked || r.confirmed !== old.confirmed
  rows.forEach((r, id) => {
    Object.assign(r, { id, original: r.category, autoPick: r.best, checked: false, confirmed: false })
    if (r.group) (groups[r.group - 1] ??= []).push(r)
  })
  for (const group of groups) group.sort((a, b) => a.rank - b.rank)
  report.groups = groups
  const edits = new Map()
  try {
    const saved = JSON.parse(localStorage.getItem(key) || '[]')
    if (!Array.isArray(saved) || !saved.every(v => rows[v.id] && Object.hasOwn(labels, v.category) &&
      ['best','checked','confirmed'].every(k => typeof v[k] === 'boolean'))) throw Error()
    for (const v of saved) {
      Object.assign(rows[v.id], v)
      edits.set(v.id, v)
    }
    report.resumed = saved.length
  } catch { onError('Could not restore this review. Showing automatic decisions.') }

  function saveChanges(changes) {
    for (const { id } of changes) {
      const row = rows[id]
      if (row.checked || row.confirmed || row.best !== row.autoPick || row.category !== row.original)
        edits.set(id, snapshot(row))
      else edits.delete(id)
    }
    try {
      if (edits.size) {
        localStorage.setItem(key, JSON.stringify([...edits.values()]))
        localStorage.setItem('lastReview', JSON.stringify({ key, folder: report.root, options: report.options }))
      } else localStorage.removeItem(key)
    } catch { onError('Review could not be saved locally. Keep Prelight open.') }
  }

  function set(row, value) {
    if (row.locked && value !== 'accept') return
    const group = row.group ? groups[row.group - 1] : [row]
    const before = group.map(snapshot)
    const auto = group[0]
    if (value === 'reset') {
      for (const r of group)
        Object.assign(r, { best: r.autoPick, category: r.original, checked: false, confirmed: false })
    } else {
      if (row.concern || value === 'Keep') row.checked = true
      if (auto.close_pick && (value === 'pick' || row === auto)) auto.confirmed = true
      if (value === 'pick' && row.group) {
        if (auto.subject_question) auto.checked = true
        for (const r of group) r.best = r === row
        row.category = 'Keep'
      } else if (value !== 'accept') {
        row.category = value
        if (row.category !== 'Keep') row.best = false
        if (row.group && !group.some(r => r.best)) {
          const next = group.find(r => r.category === 'Keep')
          if (next) next.best = true
        }
      }
    }
    const changes = before.filter(v => changed(rows[v.id], v))
    if (changes.length) {
      history.push(changes)
      saveChanges(changes)
    }
  }

  return {
    set,
    get canUndo() { return history.length > 0 },
    undo() {
      const changes = history.pop() || []
      for (const v of changes) Object.assign(rows[v.id], v)
      saveChanges(changes)
      return rows[changes[0]?.id]
    },
  }
}
