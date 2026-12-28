'use strict'

function createReview(report, { call, labels, moving, results, icon, esc, basename, bytes, fmt, toast }) {
  const decisions = createDecisions(report, toast)
  const { rows, groups } = report
  const root = document.querySelector('#reviewer')
  const find = (s) => root.querySelector(s)
  const previews = createPreviews(root, call)
  const loupe = createLoupe(root)
  const pageSize = 60
  const filters = {
    pending: 'Needs review',
    all: 'All photos',
    ...(groups.length ? { groups: 'Similar groups', picks: 'Group picks' } : {}),
    ...(report.options.ai ? { faces: 'Faces', blinks: 'Possible blinks', smiles: 'Smiles', softEyes: 'Soft eyes' } : {}),
    flagged: 'All flagged',
    changes: 'My changes',
    ...labels,
  }
  const changed = (r) => r.best !== r.autoPick || r.category !== r.original
  let filter, mode, list, selected, pinned, gridOrigin
  let groupIndex = 0, scroll = 0, full = false, size = 310
  let question
  const byGroup = () => filter === 'groups' || !!question?.group
  function nextQuestion(focus) {
    const pending = rows.filter(pendingReview)
    question = pending.includes(focus) ? focus : pending[0]
    filter = 'pending'
    gridOrigin = pinned = null
    scroll = 0
    selected = question
    list = question?.group ? groupOf(question) : question ? [question] : []
    mode = !question ? 'grid' : question.group ? 'compare' : 'single'
    loupe.reset()
    render(true)
  }
  const comparingGroup = () => mode === 'compare' && byGroup() && !pinned
  const canCompare = () => !!selected?.group || list.length > 1
  const groupOf = (r) => groups[r.group - 1]
  let stacked = false, stackScroll = 0
  const showingStacks = () => filter === 'all' && stacked
  const cover = (group) => group.find((r) => r.best) || group[0]

  // Keep the position of the first file in each group when its pick changes.
  function stackedRows() {
    const seen = new Set()
    const visible = []
    for (const row of rows) {
      if (!row.group) visible.push(row)
      else if (!seen.has(row.group)) {
        seen.add(row.group)
        visible.push(cover(groupOf(row)))
      }
    }
    return visible
  }
  // Keep the group list across renders, even for shoots with thousands of bursts.
  const chooser = document.createElement('select')
  chooser.id = 'chooseGroup'
  chooser.ariaLabel = 'Similar group'
  function groupLabel(set, i) {
    return 'Group ' + (i + 1) + ' · ' + set.length + ' photos' +
      (set.some((r) => r.best) ? '' : ' · No pick')
  }
  function filtered() {
    switch (filter) {
      case 'pending': return rows.filter(pendingReview)
      case 'groups': return groups[groupIndex]
      case 'all': return stacked ? stackedRows() : rows
      case 'changes': return rows.filter(changed)
      case 'picks': return rows.filter((r) => r.best)
      case 'faces': return rows.filter(r => r.measurements?.subject?.faces)
      case 'blinks': return rows.filter(r => {
        const s = r.measurements?.subject
        return s && (s.blinks || s.partial)
      })
      case 'smiles': return rows.filter(r => r.measurements?.subject?.smile)
      case 'softEyes': return rows.filter(r => {
        const score = r.measurements?.subject?.eye_focus
        return score != null && score < 0.435
      })
      case 'flagged': return rows.filter((r) => r.category !== 'Keep')
      default: return rows.filter((r) => r.category === filter)
    }
  }

  function browse(nextFilter, nextGroup = groupIndex, nextMode = 'grid', focus) {
    if (nextFilter === 'pending') return nextQuestion(focus)
    question = null
    gridOrigin = null
    if (showingStacks()) stackScroll = find('.sheet')?.scrollTop ?? scroll
    filter = nextFilter
    groupIndex = nextGroup
    mode = nextMode
    scroll = showingStacks() && focus ? stackScroll : 0
    list = filtered()
    if (showingStacks() && focus?.group) focus = cover(groupOf(focus))
    selected = focus || (byGroup() && list.find((r) => r.best)) || list[0]
    pinned = null
    loupe.reset()
    render(true)
  }

  function alternative(r) {
    const i = list.indexOf(r)
    const sameGroup = r.group && groupOf(r).find((other) => other !== r && list.includes(other))
    return sameGroup || list[i + 1] || list[i - 1]
  }

  function view(nextMode, row = selected) {
    if (filter === 'pending' && nextMode !== 'grid' && mode === 'grid') return nextQuestion(row)
    if (nextMode === 'grid') question = null
    if (!row || (nextMode === 'compare' && !row.group && list.length < 2)) return
    if (mode === 'grid') scroll = find('.sheet').scrollTop
    selected = row
    pinned = null
    if (nextMode === 'grid') {
      const index = gridOrigin?.index ?? list.indexOf(row)
      if (gridOrigin) {
        filter = gridOrigin.filter
        gridOrigin = null
      }
      list = filtered()
      if (showingStacks() && row.group) selected = cover(groupOf(row))
      if (!list.includes(selected)) selected = list[Math.min(index, list.length - 1)]
    } else if (row.group && !byGroup()) {
      // The detail views share a group-local list, independent of which
      // takes the originating grid currently shows.
      gridOrigin = { filter, index: list.indexOf(row) }
      if (showingStacks()) stackScroll = scroll
      filter = 'groups'
      groupIndex = row.group - 1
      list = groupOf(row)
    } else if (nextMode === 'compare' && !row.group) {
      pinned = row
      selected = alternative(row)
    }
    mode = nextMode
    loupe.reset()
    render(true)
  }

  function neighbor(delta) {
    const i = list.indexOf(selected) + delta
    return list[i] === pinned ? list[i + delta] : list[i]
  }
  function advance(delta) {
    const next = neighbor(delta)
    if (!next) return
    if (comparingGroup()) return selectTake(next)
    if (mode === 'single' && !byGroup() && next.group) return view('single', next)
    selected = next
    if (mode === 'grid' && find('[data-card="' + next.id + '"]')) {
      root.focus({ preventScroll: true })
      find('.current')?.classList.remove('current')
      const card = find('[data-card="' + next.id + '"]')
      card.classList.add('current')
      card.scrollIntoView({ block: 'nearest' })
      updatePosition()
    } else render(true)
  }

  const btn = (action, symbol, label, title, extra = '') =>
    `<button type="button" data-do="${action}" title="${esc(title)}" aria-label="${esc(title)}" ${extra}>
      ${symbol ? icon(symbol, 17) : ''}${label}</button>`
  const option = (value, label, active) =>
    `<option value="${value}" ${value === active ? 'selected' : ''}>${esc(label)}</option>`
  const image = (r, large = false) =>
    `<span class="placeholder">Loading…</span><img draggable="false" alt="${esc(r.name)}" data-id="${r.id}" data-size="${large ? 'large' : 'small'}">`
  const disabled = (v) => v ? 'disabled' : ''
  const titleOf = (r) => esc(basename(r.name))
  const badge = (r) => r.best
    ? `<span class="pick-tag">${icon('star', 14)}${r.autoPick ? 'Prelight pick' : 'Your pick'}</span>`
    : r.autoPick ? '<span class="original-tag">Auto pick</span>' : ''

  function controls(r) {
    if (r.locked) return '<span class="locked">Locked in place</span>'
    const keep = r.category === 'Keep', reject = r.category === 'Manual'
    return `<div class="decisions">
      ${btn('keep', 'check', 'Keep', 'Keep in place (K)', `aria-pressed="${keep}"`)}
      ${btn('reject', 'close', 'Reject', 'Mark as a manual reject (X)', `aria-pressed="${reject}"`)}
      ${r.group ? btn('pick', 'star', 'Pick', 'Keep and make group pick (P)', `aria-pressed="${r.best}"`) : ''}
    </div>`
  }

  function subjectNote(r) {
    const s = r.measurements?.subject
    if (!s?.subject) return ''
    const parts = []
    if (s.blinks) parts.push('Possible closed eyes × ' + s.blinks)
    if (s.partial) parts.push('Blink or squint × ' + s.partial)
    if (s.faces) {
      parts.push(s.faces === 1 ? '1 face' : s.faces + ' faces')
      parts.push(s.eye_focus == null ? 'Eye detail unavailable' : s.eye_focus < 0.435 ? 'Soft eyes' : 'Eye detail ' + Math.round(100 * s.eye_focus) + '/100')
      parts.push(s.expression)
    } else parts.push(s.subject)
    if (s.subject_focus != null) parts.push('Subject detail ' + Math.round(100 * s.subject_focus) + '/100')
    return parts.join(' · ')
  }

  function caption(r) {
    const status = r.locked ? 'Locked' : moving(r) ? 'Move' : 'Stay'
    return `<div class="caption">
      <strong class="truncate" title="${esc(r.name)}">${titleOf(r)}${starsFor(r) ? ' · ' + starsFor(r) + '★' : ''}</strong>
      <span class="outcome ${moving(r) ? 'move' : ''}">${status}</span>
      ${btn('info', 'info', '', 'Photo details and category (I)')}
    </div>`
  }

  function card(r) {
    const stack = showingStacks() && r.group
    return `<article class="photo ${selected === r ? 'current' : ''}" data-card="${r.id}">
      <div class="frame">
        <button data-do="enlarge" title="Open larger preview" class="shot">${image(r)}</button>
        <div class="badges">${stack && !r.best ? '<span>No pick</span>' : badge(r)}
          ${!stack && !byGroup() && r.group ? btn('group', 'layers', 'Group ' + r.group, 'See all takes in group ' + r.group) : ''}
        </div>
        ${stack ? btn('group', 'layers', 'Group ' + r.group + ' · ' + fmt(groupOf(r).length) + ' photos',
          'Show all photos in group ' + r.group, 'class="stack-count"') : ''}
        ${list.length > 1 ? btn('pin', 'pin', '', 'Pin this photo for comparison') : ''}
        ${!stack && r.category !== 'Keep' ? `<span class="flag">${labels[r.category]}</span>` : ''}
      </div>
      ${caption(r)}${controls(r)}
    </article>`
  }

  function explanation() {
    if (question) {
      const why = [question.concern && !question.checked ? question.concern : '',
        question.close_pick && !question.confirmed ? 'Close pick. Choose a favorite or accept the suggested pick.' : ''].filter(Boolean).join(' ')
      return `<div class="why"><b>${rows.filter(pendingReview).length} left</b>
        <span class="why-text"><span>${titleOf(question)} · ${esc(why)}</span></span>
        ${btn('accept', 'check', 'Accept', 'Accept this recommendation (A)')}
        ${btn('skip', 'arrow', 'Skip', 'Leave for later (S)')}</div>`
    }
    if (!byGroup()) return ''
    const [auto, second] = list, best = list.find((r) => r.best)
    const other = mode === 'grid' ? second : selected === auto ? pinned || second : selected
    return `<div class="why">
      ${btn('stacks', 'layers', 'All stacks', 'Return to one photo per group')}
      <span class="why-text">${icon('star', 16)}
        <span><b>Prelight picked ${titleOf(auto)}</b> over ${titleOf(other)}. ${esc(other.comparison)}</span>
      </span>
      ${!best ? '<strong class="missing">Pick needed for export</strong>' :
        best !== auto ? `<strong class="truncate">Your pick · ${titleOf(best)}</strong>` : ''}
      ${list.some(changed) ? btn('reset', '', 'Reset group', 'Restore the original pick and all automatic categories in this group') : ''}
    </div>`
  }

  function pane(r) {
    return `<article class="detail-photo ${r === selected ? 'active' : ''}" data-card="${r.id}">
      <div class="frame">
        <div class="lens" title="Click or scroll to zoom · Drag to pan">${image(r, true)}</div>
        <div class="badges">${r === pinned ? btn('swap', 'pin', 'Pinned', 'Swap comparison sides') : ''}${badge(r)}
          ${!byGroup() && r.group ? btn('group', 'layers', 'Group ' + r.group, 'Compare this group') : ''}
        </div>
      </div>
      <div class="detail-caption">
        <div>${caption(r)}
          <p class="truncate" title="${esc(subjectNote(r) || r.reason)}">${labels[r.category]} · ${esc(subjectNote(r) || r.reason)}</p>
        </div>
        ${controls(r)}
      </div>
    </article>`
  }

  function filmstrip() {
    const start = Math.max(0, Math.min(list.indexOf(selected) - 8, list.length - 17))
    const frames = byGroup() ? list : list.slice(start, start + 17)
    return `<div class="strip">${frames.map((r) =>
      `<button data-card="${r.id}" data-do="jump" title="${esc(r.name)}" class="${r === selected ? 'active' : r === pinned ? 'pinned' : ''}">
        ${image(r)}${r.best ? icon('star', 13) : moving(r) ? icon('close', 13) : ''}
      </button>`).join('')}</div>`
  }

  function stage() {
    if (!comparingGroup()) {
      return `<div class="stage ${pinned ? 'paired' : ''}">${pinned ? pane(pinned) : ''}${pane(selected)}</div>`
    }
    // Bound the number of simultaneous high-resolution decodes for long bursts.
    const start = Math.floor(list.indexOf(selected) / 8) * 8
    const takes = list.slice(start, start + 8)
    const columns = takes.length <= 4 ? takes.length : Math.ceil(takes.length / 2)
    return `<div class="stage group-stage ${takes.length > 4 ? 'two-rows' : ''}"
      style="--columns:${columns}">${takes.map(pane).join('')}</div>`
  }

  // Keep the images and pointer capture intact when changing the active take.
  function selectTake(row) {
    if (row === selected) return
    selected = row
    const pane = find('.stage [data-card="' + row.id + '"]')
    if (!pane) return render()
    find('.stage .active').classList.remove('active')
    pane.classList.add('active')
    find('.strip .active').classList.remove('active')
    const thumb = find('.strip [data-card="' + row.id + '"]')
    thumb.classList.add('active')
    thumb.scrollIntoView({ block: 'nearest', inline: 'nearest' })
    find('.why').outerHTML = explanation()
    updatePosition()
  }

  function toolbar() {
    const groupNav = filter === 'groups' ? `<div class="group-nav">
      ${btn('beforeGroup', 'back', '', 'Previous group ([)', disabled(!groupIndex))}
      <span id="chooseSlot"></span>
      ${btn('afterGroup', 'arrow', '', 'Next group (])', disabled(groupIndex === groups.length - 1))}
    </div>` : ''
    return `<div class="review-bar">
      ${btn('done', 'back', 'Summary', 'Return to summary')}
      <span class="divider"></span>
      <select aria-label="Review filter" id="filter">
        ${Object.entries(filters).map(([v, label]) => option(v, label, filter)).join('')}
      </select>
      ${groupNav}
      ${groups.length && filter === 'all' && mode === 'grid'
        ? btn('stack', 'layers', 'Stack groups', 'Show one pick per group and all ungrouped photos', `aria-pressed="${stacked}"`)
        : ''}
      <span class="right"></span>
      ${btn('undo', 'undo', 'Undo', 'Undo last review change (Ctrl+Z)', disabled(!decisions.canUndo))}
      ${btn('fullscreen', full ? 'shrink' : 'expand', '', full ? 'Exit full screen (F)' : 'Full screen (F)')}
    </div>
    <div class="view-bar">
      <div class="segment">
        ${['grid', 'single', 'compare'].map((m, i) =>
          btn(m, m, ['Grid', 'Single', 'Compare'][i], ['Grid (G)', 'Single (Enter)', 'Compare (C)'][i],
            `aria-pressed="${mode === m}" ${disabled(m === 'compare' ? !canCompare() : !list.length)}`)).join('')}
      </div>
      ${mode === 'grid'
        ? `<label class="density">Size <input aria-label="Thumbnail size" type="range" min="245" max="540" step="5" value="${size}"></label>`
        : `<div class="zoom-controls">${mode === 'compare' ? '<span>Linked zoom</span>' : ''}
          ${btn('out','minus','','Zoom out (−)') + btn('fit','','Fit','Fit photo (0)') + btn('in','plus','','Zoom in (+)')}</div>`}
      <div class="steps">
        ${btn('prev','back','','Previous photo (←)')}<span id="position"></span>${btn('next','arrow','','Next photo (→)')}
      </div>
    </div>`
  }

  function updatePosition() {
    find('#position').textContent = list.length ? fmt(list.indexOf(selected) + 1) + ' / ' + fmt(list.length) : '0 photos'
    find('[data-do="prev"]').disabled = !neighbor(-1)
    find('[data-do="next"]').disabled = !neighbor(1)
  }

  function sheet() {
    if (!selected) return `<div class="empty">${filter === 'pending' ? 'Review complete.' : 'No photos in this view.'} ${btn('all', 'grid', 'Show all photos', 'Show all photos')}</div>`
    const start = Math.floor(list.indexOf(selected) / pageSize) * pageSize
    const page = list.slice(start, start + pageSize)
    return `<div class="sheet">
      <div class="contact" style="--size:${size}px;--count:${page.length}">${page.map(card).join('')}</div>
      ${list.length > pageSize ? `<div class="pages">
        ${btn('earlier','back','Previous page','Previous page',disabled(!start))}
        ${fmt(start + 1)}–${fmt(start + page.length)} of ${fmt(list.length)}
        ${btn('later','arrow','Next page','Next page',disabled(start + pageSize >= list.length))}
      </div>` : ''}
    </div>`
  }

  function render(reveal = false) {
    const focus = document.activeElement
    const action = focus?.dataset.do
    const parent = focus?.closest('[data-card]')?.dataset.card
    const grid = mode === 'grid'
    const content = grid ? sheet() : stage() + filmstrip()
    root.innerHTML = toolbar() + explanation() + content + `<div class="review-foot">
      <span><b>${fmt(rows.filter((r) => r.category === 'Keep').length)}</b> kept
        <span class="muted"> · </span><b>${fmt(rows.filter(moving).length)}</b> to move</span>
      <span class="keys">${question ? '<kbd>A</kbd> Accept <kbd>S</kbd> Skip ' : ''}<kbd>←</kbd><kbd>→</kbd> Browse <kbd>K</kbd> Keep <kbd>X</kbd> Reject
        ${groups.length ? '<kbd>P</kbd> Pick' : ''} <kbd>I</kbd> Details</span>
      <span>${grid ? 'Click a photo to enlarge' : 'Scroll to zoom · Drag to pan'}</span>
    </div>`
    if (filter === 'groups') {
      if (!chooser.length) {
        chooser.innerHTML = groups.map((set, i) => option(i, groupLabel(set, i), groupIndex)).join('')
      }
      chooser.value = groupIndex
      find('#chooseSlot').replaceWith(chooser)
    }
    updatePosition()
    const area = find('.sheet')
    if (area) area.scrollTop = scroll
    const target = action && find((parent ? '[data-card="' + parent + '"] ' : '') + '[data-do="' + action + '"]')
    if (target && !target.disabled) target.focus({preventScroll: true})
    else root.focus({preventScroll: true})
    if (reveal || !grid) find(grid ? '.current' : '.strip .active')?.scrollIntoView({ block: 'nearest', inline: 'center' })
    loupe.bind()
    previews.load()
  }

  function edit(r, value) {
    const grid = mode === 'grid'
    if (comparingGroup() && r) selected = r
    if (grid) {
      scroll = find('.sheet')?.scrollTop || 0
      if (r) selected = r
    }
    if (value === 'undo') r = decisions.undo()
    else decisions.set(r, value)
    if (r?.group && chooser.length) {
      chooser.options[r.group - 1].text = groupLabel(groupOf(r), r.group - 1)
    }
    if (filter === 'pending' && (value === 'undo' || (question && !pendingReview(question))))
      return nextQuestion(value === 'undo' ? r : rows.find(v => v.id > question.id && pendingReview(v)))
    // Keep an open comparison stable while marking photos. Reapply the
    // filter on return to the grid, or immediately when editing in the grid.
    if (grid) {
      const index = list.indexOf(selected)
      list = filtered()
      if (!list.includes(selected)) selected = list[Math.max(0, Math.min(index, list.length - 1))]
    }
    render()
  }

  function info(r) {
    const m = r.measurements
    const notes = [bytes(r.bytes)]
    if (m) {
      if (m.iso) notes.push('ISO ' + m.iso)
      if (m.shutter) notes.push((m.shutter < 0.5 ? '1/' + Math.round(1 / m.shutter) : +m.shutter.toFixed(2)) + ' s')
      if (m.zone !== null) {
        const region = (v) => v < 3 ? 0 : v < 5 ? 1 : 2
        const positions = ['upper left', 'top center', 'upper right', 'middle left', 'center', 'middle right', 'lower left', 'bottom center', 'lower right']
        notes.push('Strongest detail in the ' + positions[region(m.zone >> 3) * 3 + region(m.zone % 8)])
      }
      notes.push((100 * m.shadow).toFixed(1) + '% near black', (100 * m.highlight).toFixed(1) + '% near white', 'Estimated noise ' + m.noise.toFixed(1) + ' levels')
    }
    const dialog = document.createElement('dialog')
    dialog.innerHTML = `<div class="top split"><h2 class="truncate">${titleOf(r)}</h2>
      <button aria-label="Close details" class="plain square">${icon('close')}</button></div>
      <div class="inside">
        <p class="wrap">${esc(r.name)}<br>${r.files.map(esc).join(' · ')}</p>
        <h3>Prelight · ${labels[r.original]}${r.group ? ' · Rank ' + r.rank + ' in group ' + r.group : ''}</h3>
        <p>${esc(r.reason)}</p>
        ${r.group ? `<p>${r.autoPick ? 'Compared with the runner-up' : 'Why Prelight preferred the first take'} — ${esc(r.comparison)}</p>` : ''}
        ${m?.subject ? `<h3>Local AI</h3><p>${esc(subjectNote(r) || 'No confident subject detection.')}</p>
          <p>Detail scores estimate sharpness in the preview. Eyes and expression refer to the largest face. Blink checks include other visible faces.</p>` : ''}
        <p>${notes.join(' · ')}</p>
        <div class="field"><label for="category">Category</label>
        <select id="category" data-row="${r.id}" ${disabled(r.locked)}>
        ${Object.entries(labels).map(([v, label]) => option(v, label + (v === r.original ? ' · Auto' : ''), r.category)).join('')}
        </select></div>
        <p>${r.locked ? 'Locked in place' : moving(r) ? 'Will move when you apply organization.' : 'Will stay in place.'}</p>
      </div>`
    document.body.append(dialog)
    dialog.onclose = () => dialog.remove()
    dialog.querySelector('button').onclick = () => dialog.close()
    dialog.querySelector('select').onchange = (e) => {
      dialog.close()
      edit(r, e.target.value)
    }
    dialog.showModal()
  }

  async function fullscreen(next) {
    try {
      await window.__TAURI__.window.getCurrentWindow().setFullscreen(next)
      full = next
      const button = find('[data-do="fullscreen"]')
      button.innerHTML = icon(full ? 'shrink' : 'expand', 17)
      button.ariaLabel = button.title = full ? 'Exit full screen (F)' : 'Full screen (F)'
    } catch (e) {
      find('.review-foot').textContent = String(e)
    }
  }

  async function done() {
    if (full) await fullscreen(false)
    previews.stop()
    loupe.stop()
    root.close()
    root.replaceChildren()
    results()
  }

  function run(action, r = selected) {
    switch (action) {
      case 'accept': if (question) edit(question, 'accept'); return
      case 'skip': if (question) nextQuestion(rows.find(v => v.id > question.id && pendingReview(v))); return
      case 'done': return done()
      case 'fullscreen': return fullscreen(!full)
      case 'undo': return edit(null, 'undo')
      case 'all': return browse('all')
      case 'stack':
        stacked = !stacked
        stackScroll = 0
        return browse('all', groupIndex, 'grid', selected)
      case 'stacks':
        stacked = true
        return browse('all', groupIndex, 'grid', selected)
      case 'beforeGroup':
      case 'afterGroup': {
        const i = groupIndex + (action === 'beforeGroup' ? -1 : 1)
        if (filter === 'groups' && groups[i]) browse('groups', i, mode)
        return
      }
    }
    if (!r) return
    switch (action) {
      case 'group': return browse('groups', r.group - 1, mode === 'grid' ? 'grid' : 'compare', r)
      case 'grid':
      case 'single':
      case 'compare': if (mode !== action || (pinned && r.group)) view(action); break
      case 'enlarge': view('single', r); break
      case 'pin':
        selected = alternative(r)
        pinned = r
        scroll = find('.sheet').scrollTop
        mode = 'compare'
        render()
        break
      case 'swap':
      case 'jump':
        if (comparingGroup()) return selectTake(r)
        if (mode === 'single' && !byGroup() && r.group) return view('single', r)
        if (r === pinned) pinned = selected
        selected = r
        render()
        break
      case 'next': advance(1); break
      case 'prev': advance(-1); break
      case 'earlier':
      case 'later': {
        const page = Math.floor(list.indexOf(selected) / pageSize)
        selected = list[(page + (action === 'later' ? 1 : -1)) * pageSize]
        scroll = 0
        render()
        break
      }
      case 'in': loupe.step(1.5); break
      case 'out': loupe.step(1 / 1.5); break
      case 'fit': loupe.reset(); break
      case 'keep': edit(r, 'Keep'); break
      case 'reject': edit(r, 'Manual'); break
      case 'pick': if (r.group) edit(r, 'pick'); break
      case 'reset': edit(r, 'reset'); break
      case 'info': info(r); break
    }
  }

  root.onpointerdown = (event) => {
    if (event.button !== 0 || !comparingGroup()) return
    const panel = event.target.closest('.detail-photo')
    if (panel) selectTake(rows[panel.dataset.card])
  }
  root.onclick = (event) => {
    const button = event.target.closest('button[data-do]')
    if (!button) return
    const id = button.closest('[data-card]')?.dataset.card
    run(button.dataset.do, rows[id])
  }
  root.onchange = (e) => {
    if (e.target.id === 'filter') browse(e.target.value)
    if (e.target.id === 'chooseGroup') browse('groups', +e.target.value, mode)
  }
  root.oninput = (e) => {
    if (e.target.type !== 'range') return
    size = +e.target.value
    find('.contact')?.style.setProperty('--size', size + 'px')
  }
  root.oncancel = (e) => {
    e.preventDefault()
    if (loupe.zoomed) loupe.reset()
    else if (mode !== 'grid') view('grid')
    else done()
  }
  // Mouse Back skips the intermediate zoom reset. WebView2 can also receive
  // the button as a browser navigation key via mouse driver bindings.
  root.onmousedown = root.onmouseup = root.onauxclick = (e) => {
    if (e.button !== 3) return
    e.preventDefault()
    if (mode === 'single') view('grid')
  }
  root.onkeydown = (e) => {
    if (mode === 'single' && (e.key === 'BrowserBack' || (e.altKey && e.key === 'ArrowLeft'))) {
      e.preventDefault()
      view('grid')
      return
    }
    if (e.altKey || e.metaKey || e.target.matches('select, input')) return
    if (e.key === 'Enter' && e.target.matches('button')) return
    const key = e.key.toLowerCase()
    const action = e.ctrlKey ? (key === 'z' && 'undo') : ({
      arrowleft: 'prev', arrowright: 'next', enter: 'single',
      a: 'accept', s: 'skip', k: 'keep', x: 'reject', p: 'pick', i: 'info',
      c: 'compare', g: 'grid', f: 'fullscreen', f11: 'fullscreen',
      '[': 'beforeGroup', ']': 'afterGroup', '+': 'in', '=': 'in', '-': 'out', '0': 'fit',
    })[key]
    if (!action || (mode === 'grid' && ['in','out','fit'].includes(action))) return
    e.preventDefault()
    if (e.repeat && !key.startsWith('arrow')) return
    run(action)
  }
  return {
    open(initial) {
      if (initial === 'missing') {
        groupIndex = groups.findIndex((g) => !g.some((r) => r.best))
        initial = 'groups'
      }
      root.showModal()
      browse(initial)
    },
    dispose() {
      previews.stop()
      loupe.stop()
      root.onclick = root.onchange = root.oninput = root.oncancel = root.onkeydown = null
      root.onpointerdown = root.onmousedown = root.onmouseup = root.onauxclick = null
    },
  }
}
