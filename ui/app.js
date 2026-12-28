'use strict'
const $ = (s) => document.querySelector(s)
const $$ = (s) => [...document.querySelectorAll(s)]
const call = (name, args = {}) => window.__TAURI__.core.invoke(name, args)
const main = $('main'),
  actions = $('#actions'),
  modal = $('#modal')
const icons = {
  single: 'M3 4h18v16H3z M3 16l5-5 5 5 3-3 5 5 M15 8h.1',
  compare: 'M3 4h7v16H3z M14 4h7v16h-7z',
  expand: 'M9 3H3v6m12-6h6v6M3 15v6h6m12-6v6h-6',
  shrink: 'M3 9h6V3m6 0v6h6M3 15h6v6m6 0v-6h6',
  star: 'm12 2 3 6.5 7 .9-5.2 4.9 1.4 7-6.2-3.5-6.2 3.5 1.4-7L2 9.4l7-.9Z',
  info: 'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0 M12 11v6 M12 7v.1',
  plus: 'M5 12h14M12 5v14',
  minus: 'M5 12h14',
  pin: 'M8 3h8l-1 7 4 4v1H5v-1l4-4zM12 15v7',
  history: 'M3 11a9 9 0 1 1 2.7 7 M3 5v6h6 M12 7v5l3 2',
  help: 'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0 M9 9a3 3 0 1 1 4.5 2.6C12 12.5 12 13 12 14 M12 17v.1',
  folder:
    'M3 18V6a2 2 0 0 1 2-2h5l2 3h7a2 2 0 0 1 2 2v2 M3 19l2.5-8h17l-2.5 8a1.5 1.5 0 0 1-1.5 1H4.4A1.4 1.4 0 0 1 3 19Z',
  sliders: 'M3 6h3m4 0h11M3 12h11m4 0h3M3 18h5m4 0h9M6 4v4h4V4ZM14 10v4h4v-4ZM8 16v4h4v-4Z',
  gauge: 'M3 18a10 10 0 1 1 18 0H3Z M12 14l5-6 M6 13h.1 M9 8h.1 M13 6h.1',
  tree: 'M2 5h4l2 2h3v6H2Z M5 13v5h6 M12 15h4l1.5 1.5H22V22H12Z',
  layers: 'M12 3 2 8l10 5 10-5Z M2 12l10 5 10-5M2 16l10 5 10-5',
  shield: 'M12 2c2.5 2 5.5 3 8 3v6c0 5-4 9-8 11-4-2-8-6-8-11V5c2.5 0 5.5-1 8-3Z M8.7 12l2.3 2.3 4.5-5',
  arrow: 'M4 12h16m-7-7 7 7-7 7',
  chevron: 'm9 6 6 6-6 6',
  back: 'M20 12H4m7-7-7 7 7 7',
  close: 'm6 6 12 12M6 18 18 6',
  pause: 'M8 5v14M16 5v14',
  play: 'M6 4v16l13-8Z',
  check: 'm4 12 5 5L20 6',
  grid: 'M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z',
  undo: 'M3 11h11a6 6 0 0 1 0 12h-2M3 11l6-6m-6 6 6 6',
}
const icon = (name, size = 18) =>
  '<svg width="' +
  size +
  '" height="' +
  size +
  '" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="' +
  icons[name] +
  '"/></svg>'
$$('i[data-icon]').forEach((i) => (i.outerHTML = icon(i.dataset.icon, 19)))
$('#mark').innerHTML = ['#e0d7ff', '#cdbbff', '#ac94fa', '#9075e2', '#a58bf8', '#c0aaff']
  .map(
    (color, i) =>
      '<path fill="' +
      color +
      '" transform="rotate(' +
      60 * i +
      ' 16 16)" d="M17.9 1.12A15 15 0 0 1 29.8 10.1H12.72Z"/>',
  )
  .join('')
const esc = (v) =>
  String(v)
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;')
const clean = (p) => p.replace(/^\\\\\?\\UNC\\/, '\\\\').replace(/^\\\\\?\\/, '')
const basename = (p) => clean(p).split(/[\\/]/).filter(Boolean).pop() || p
const fmt = (x) => x.toLocaleString()
const bytes = (b) =>
  b >= 1073741824
    ? (b / 1073741824).toFixed(2) + ' GB'
    : b >= 1048576
      ? (b / 1048576).toFixed(1) + ' MB'
      : Math.ceil(b / 1024) + ' KB'
const cats = ['Blur', 'Exposure', 'Noise', 'Other', 'Duplicates', 'Redundant', 'Uncertain', 'Manual']
const labels = {
  Keep: 'Keep',
  Blur: 'Blur & focus',
  Exposure: 'Exposure',
  Noise: 'Noise',
  Other: 'Black or unreadable',
  Duplicates: 'Duplicates',
  Redundant: 'Redundant',
  Uncertain: 'Uncertain',
  Manual: 'Manual rejects',
}
const defaults = {
  ai: true,
  prefer_smiles: false,
  mode: 0,
  grouping: 1,
  blur: 50,
  exposure: 50,
  similarity: 50,
  minimum: 1,
  enabled: cats.slice(0, 6),
  moves: [...cats.slice(0, 6), 'Manual'],
  manualConfigured: true,
  recursive: true,
  rejected: '_Rejected',
  uncertain: '_Uncertain',
  separate: true,
}
const saved = JSON.parse(localStorage.getItem('settings') || '{}')
let opt = { ...defaults, ...saved }
if (saved.moves && !saved.manualConfigured) opt.moves = [...saved.moves, 'Manual']
let folder = '',
  report = null,
  busy = false,
  paused = false,
  review,
  toastTimer
const save = () => localStorage.setItem('settings', JSON.stringify(opt))
const button = (id, label, style = '', symbol = '') =>
  '<button id="' + id + '" class="' + style + '">' + (symbol ? icon(symbol) : '') + label + '</button>'
const toggle = (id, on, title) =>
  '<label class="switch"><input type="checkbox" role="switch" aria-label="' +
  title +
  '" id="' +
  id +
  '" ' +
  (on ? 'checked' : '') +
  '></label>'
const note = (txt) => '<span class="note">' + icon('shield', 17) + txt + '</span>'
function toast(e) {
  if (e === 'Cancelled') return
  const t = $('#toast')
  t.textContent = String(e)
  t.hidden = false
  t.onclick = () => (t.hidden = true)
  clearTimeout(toastTimer)
  toastTimer = setTimeout(() => (t.hidden = true), 11000)
}
function popup(title, body, foot = '') {
  modal.innerHTML =
    '<div class="top split"><h2 class="truncate">' +
    esc(title) +
    '</h2>' +
    button('close', '', 'plain square', 'close') +
    '</div><div class="inside">' +
    body +
    '</div>' +
    (foot ? '<div class="bottom split">' + foot + '</div>' : '')
  $('#close').ariaLabel = 'Close'
  $('#close').onclick = () => modal.close()
  modal.showModal()
  modal.scrollTop = 0
}
function choices(key, names, first = 0) {
  return '<div class="segment">' + names.map((name, i) =>
    `<button data-setting="${key}" value="${first + i}" aria-pressed="${first + i === opt[key]}">${name}</button>`
  ).join('') + '</div>'
}
function home() {
  const resume = lastReview()
  report = null
  review?.dispose()
  review = null
  main.innerHTML =
    '<div class="hero"><h1 class="truncate">' +
    (folder ? esc(basename(folder)) : 'New analysis') +
    '</h1>' +
    (folder
      ? '<p class="path" title="' + esc(folder) + '">' + esc(clean(folder)) + '</p>'
      : '<p>Choose a folder to pre-sort your photos for Lightroom.</p>') +
    '<div class="row">' +
    button('choose', folder ? 'Change folder' : 'Select folder', 'primary', 'folder') +
    '<span class="draghint">' +
    (folder ? 'or drop another folder' : 'or drag and drop a folder here') +
    '</span></div>' +
    (resume ? button('resumeReview', 'Resume review · ' + esc(basename(resume.folder)), 'link', 'history') : '') +
    '</div>' +
    '<div class="heading"><h2>Analysis settings</h2>' +
    button('advanced', 'Advanced', 'plain', 'sliders') +
    '</div><div class="panel">' +
    setting(
      'gauge',
      'Sorting strength',
      'How selective Prelight should be.',
      choices('mode', ['Conservative', 'Balanced', 'Aggressive'], -1),
    ) +
    setting(
      'compare',
      'Group similar shots',
      opt.enabled.includes('Redundant')
        ? 'Wider groups allow more changes in framing and pose.'
        : 'Enable Similar shots in Advanced to group takes.',
      choices('grouping', ['Tight', 'Broader', 'Widest']),
    ) +
    setting(
      'single',
      'Local AI',
      'Check subjects, eye focus, blinks and expressions on this PC.',
      toggle('ai', opt.ai, 'Local AI'),
    ) +
    setting(
      'tree',
      'Include subfolders',
      'Analyze photos in nested folders.',
      toggle('recursive', opt.recursive, 'Include subfolders'),
    ) +
    setting(
      'layers',
      'Folder organization',
      'Choose which photos move and where they go.',
      button('organize', 'Customize ' + icon('chevron', 16), 'link right'),
    ) +
    '</div>'
  actions.innerHTML =
    note('RAW + JPEG pairs stay together. Nothing is deleted.') +
    button('start', 'Start analysis ' + icon('arrow'), 'primary start')
  $('#start').disabled = !folder
  $('#choose').onclick = async () => {
    try {
      const choice = await call('choose')
      if (choice) {
        folder = choice
        home()
      }
    } catch (e) {
      toast(e)
    }
  }
  $('#start').onclick = () => analyze()
  if (resume) $('#resumeReview').onclick = () => {
    folder = clean(resume.folder)
    opt = { ...defaults, ai: false, ...resume.options }
    analyze(true)
  }
  $$('[data-setting]').forEach((b) => {
    const key = b.dataset.setting
    b.disabled = key === 'grouping' && !opt.enabled.includes('Redundant')
    b.onclick = () => {
      opt[key] = +b.value
      save()
      for (const x of b.parentElement.children) x.ariaPressed = String(x === b)
    }
  })
  $('#ai').onchange = (e) => {
    opt.ai = e.target.checked
    save()
  }
  $('#recursive').onchange = (e) => {
    opt.recursive = e.target.checked
    save()
  }
  $('#advanced').onclick = () => settings(false)
  $('#organize').onclick = () => settings(true)
  window.scrollTo(0, 0)
}
function setting(symbol, title, description, control) {
  return (
    '<div class="setting"><span class="iconbox">' +
    icon(symbol, 21) +
    '</span><div><h3>' +
    title +
    '</h3><p>' +
    description +
    '</p></div>' +
    control +
    '</div>'
  )
}
function settings(org, reset = false) {
  const v = reset ? defaults : opt
  const checks = org ? 'moves' : 'enabled'
  const field = (title, item) => '<div class="field">' + title + item + '</div>'
  const slider = (key, title) =>
    field(
      '<label for="' + key + '">' + title + '</label>',
      '<div class="row"><input type="range" id="' +
        key +
        '" value="' +
        v[key] +
        '"><output>' +
        v[key] +
        '</output></div>',
    )
  const text = (key, title) =>
    field(
      '<label for="' + key + '">' + title + '</label>',
      '<input id="' + key + '" type="text" maxlength="80" value="' + esc(v[key]) + '">',
    )
  const body = org
    ? '<div class="label">Destination folders</div>' +
      text('rejected', 'Rejected photos') +
      text('uncertain', 'Uncertain photos') +
      field(
        'Separate rejections by reason',
        toggle('separate', v.separate, 'Separate rejections by reason'),
      ) +
      '<p>Folders are created inside the source. Subfolder paths are preserved. Use new names for custom destinations.</p><div class="label">Move these categories</div>'
    : '<div class="label">Local AI</div>' +
      field('Favor smiles in close picks', toggle('smiles', v.prefer_smiles, 'Favor smiles in close picks')) +
      '<p>With Local AI on, eye detail and possible blinks influence picks. Expressions never trigger a rejection.</p>' +
      '<div class="label">Sensitivity</div>' +
      slider('blur', 'Blur & focus') +
      slider('exposure', 'Exposure') +
      slider('similarity', 'Similarity') +
      field(
        '<label for="minimum">Minimum kept per group</label>',
        '<input type="number" id="minimum" min="1" max="100" value="' + v.minimum + '">',
      ) +
      '<p>Higher sensitivity flags more photos. Close ties and likely intentional sequences are retained.</p><div class="label">Analysis checks</div>'
  popup(
    org ? 'Folder organization' : 'Advanced settings',
    body +
      '<div class="checks">' +
      cats
        .slice(0, org ? cats.length : 6)
        .map(
          (c) =>
            '<label><input type="checkbox" value="' +
            c +
            '" ' +
            (v[checks].includes(c) ? 'checked' : '') +
            '>' +
            (c === 'Redundant' && !org ? 'Similar shots' : labels[c]) +
            '</label>',
        )
        .join('') +
      '</div>' +
      (org ? '<p>Unchecked categories stay in place.</p>' : '') +
      '<p id="validation" role="alert"></p>',
    button('reset', 'Reset defaults', 'plain') + button('save', 'Save settings', 'primary'),
  )
  $$('input[type=range]').forEach((i) => (i.oninput = () => (i.nextElementSibling.value = i.value)))
  $('#reset').onclick = () => settings(org, true)
  $('#save').onclick = () => {
    const draft = { ...opt, [checks]: $$('.checks input:checked').map((i) => i.value) }
    if (org) {
      draft.rejected = $('#rejected').value.trim()
      draft.uncertain = $('#uncertain').value.trim()
      if (
        [draft.rejected, draft.uncertain].some((s) => !s || /[<>:"/\\|?*~]|^\.|\.$/.test(s)) ||
        draft.rejected.toLowerCase() === draft.uncertain.toLowerCase()
      ) {
        $('#validation').textContent =
          'Use two different folder names without paths or special characters.'
        return
      }
      draft.separate = $('#separate').checked
    } else {
      draft.prefer_smiles = $('#smiles').checked
      if (!$('#minimum').reportValidity() || !$('#minimum').value) return
      for (const key of ['minimum', 'blur', 'exposure', 'similarity']) draft[key] = +$('#' + key).value
    }
    opt = draft
    save()
    modal.close()
    home()
  }
}
function duration(n) {
  return n < 60 ? n + 's' : Math.floor(n / 60) + 'm ' + (n % 60) + 's'
}
async function operation(title, cmd, args, ok, fail) {
  if (busy) return
  busy = true
  paused = false
  $('#toast').hidden = true
  const running = cmd === 'analyze'
  modal.close()
  window.scrollTo(0, 0)
  $('#history').disabled = true
  main.innerHTML =
    '<section class="busy"><div class="hero"><h1>' +
    title +
    '</h1><p class="path">' +
    esc(clean(folder)) +
    '</p></div><div class="panel"><div class="split"><h3 id="stage">Preparing…</h3><b id="percent"></b></div><progress></progress><div class="split muted"><span id="counts"></span><span id="eta"></span></div></div></section>'
  actions.innerHTML = running
    ? note('Analysis is read-only. You’ll see a summary before files move.') +
      '<div class="row">' +
      button('cancel', 'Cancel', 'plain') +
      button('pause', 'Pause', '', 'pause') +
      '</div>'
    : note('Keep Prelight open and the drive connected until this finishes.')
  if (running) {
    $('#pause').onclick = async () => {
      await call('control', { action: paused ? 'resume' : 'pause' })
      paused = !paused
      if ($('#pause'))
        $('#pause').innerHTML = paused ? icon('play') + 'Resume' : icon('pause') + 'Pause'
    }
    $('#cancel').onclick = () => {
      call('control', { action: 'cancel' })
      $('#cancel').disabled = true
      $('#pause').disabled = true
      $('#stage').textContent = 'Cancelling…'
    }
  }
  const timer = setInterval(async () => {
    const p = await call('progress')
    if (!p || !$('#stage') || $('#cancel')?.disabled) return
    $('#stage').textContent = paused ? 'Paused' : p.stage
    const bar = $('progress')
    if (p.total) {
      bar.max = p.total
      bar.value = p.done
    } else bar.removeAttribute('value')
    $('#percent').textContent = p.total ? Math.floor((100 * p.done) / p.total) + '%' : ''
    $('#counts').textContent = fmt(p.done) + (p.total ? ' of ' + fmt(p.total) : ' found')
    $('#eta').textContent = !paused && p.eta ? 'About ' + duration(p.eta) + ' left' : ''
  }, 240)
  try {
    const response = await call(cmd, args)
    ok(response)
  } catch (e) {
    fail()
    toast(e)
  } finally {
    clearInterval(timer)
    busy = false
    $('#history').disabled = false
  }
}
function analyze(resuming = false) {
  operation(
    'Analyzing photos',
    'analyze',
    { folder, options: opt },
    (r) => {
      report = r
      review = createReview(r, { call, labels, moving, results, icon, esc, basename, bytes, fmt, toast })
      results()
      if (resuming && !r.resumed) toast('The scan changed. Prelight started a fresh review.')
      else if (resuming && r.rows.some(pendingReview)) review.open('pending')
    },
    home,
  )
}

const moving = (r) => !r.locked && report.options.moves.includes(r.category)
function results() {
  const { rows, errors, cached } = report
  const pending = rows.filter(pendingReview).length
  const proposed = rows.filter(moving)
  const amount = proposed.reduce((a, r) => a + r.bytes, 0)
  const counts = Object.fromEntries(
    Object.keys(labels).map((k) => [k, rows.filter((r) => r.category === k).length]),
  )
  const failures = cats.slice(0, 4).reduce((a, c) => a + counts[c], 0)
  const groups = report.groups.length
  const picks = rows.filter((r) => r.best).length
  const grouped = rows.filter((r) => r.group).length
  const stat = (v, k, c) =>
    '<div class="stat" style="--color:' + c + '"><strong>' + fmt(v) + '</strong>' + k + '</div>'
  main.innerHTML =
    '<div class="result"><div class="split"><h1>Analysis summary</h1>' +
    button('new', 'New analysis', 'plain', 'back') +
    '</div><p class="truncate">' +
    esc(clean(folder)) +
    ' · ' +
    fmt(cached) +
    ' reused from cache' +
    (report.options.ai ? ' · Local AI · ' + fmt(rows.filter(r => r.measurements?.subject?.faces).length) + ' photos with faces' : '') + (report.resumed ? ' · Saved review restored' : '') + '</p></div>' +
    '<section class="panel stats">' +
    stat(rows.length, 'Photos analyzed', '#9ca1b3') +
    stat(groups, 'Similar groups', '#ac93f3') +
    stat(picks, 'Best shots', '#84cba8') +
    stat(grouped - picks, 'Other takes', '#ac93f3') +
    stat(failures, 'Technical issues', '#e69e90') +
    stat(counts.Uncertain, 'Uncertain', '#dfbc84') +
    stat(counts.Duplicates, 'Exact duplicates', '#ac93f3') +
    stat(bytes(amount), 'Potential recovery', '#9ca1b3') +
    '</section>' +
    '<section class="panel burstSummary"><div><h3>' +
    (pending ? fmt(pending) + ' to review' : 'Review complete') +
    '</h3><p>' +
    (picks < groups
      ? fmt(groups - picks) + ' without a pick. Choose a keeper in each group to export.'
      : pending ? 'Close picks and technical warnings. Decisions save automatically.' : 'No outstanding decisions. You can still check any photo.') +
    '</p></div><div class="row">' +
    button('review', 'All photos', '', 'grid') +
    (groups ? button('groups', 'View groups', '', 'layers') : '') +
    button('export', 'Lightroom Classic', pending ? '' : 'primary') +
    (pending ? button('queue', 'Review ' + fmt(pending), 'primary', 'arrow') : '') +
    '</div></section><div class="heading"><h2>Proposed organization</h2>' +
    button('kept', fmt(counts.Keep) + ' kept', 'link', 'check') +
    '</div><div class="panel">' +
    cats.filter((c) => c !== 'Manual' || counts.Manual)
      .map((c) => {
        const dest =
          c === 'Uncertain'
            ? opt.uncertain
            : opt.rejected + (opt.separate ? ' / ' + (c === 'Blur' ? 'Blurry' : c) : '')
        const moved = proposed.filter((r) => r.category === c).length
        return (
          '<div class="field"><button class="plain" data-filter="' +
          c +
          '">' +
          labels[c] +
          ' · ' +
          counts[c] +
          '</button><span class="muted truncate">' +
          (moved ? moved + ' → ' + esc(dest) : 'Stay in place') +
          '</span></div>'
        )
      })
      .join('') +
    '</div>' +
    (errors.length
      ? '<details><summary>' +
        errors.length +
        ' analysis warnings and errors</summary><p>' +
        errors.map(esc).join('<br>') +
        '</p></details>'
      : '')
  actions.innerHTML =
    '<div><h3>' +
    fmt(proposed.length) +
    ' to move · ' +
    fmt(rows.length - proposed.length) +
    ' staying in place</h3>' +
    note('Moves are reversible. No space is freed by sorting.') +
    '</div>' +
    button('apply', 'Apply organization ' + icon('arrow'), 'primary start')
  $('#apply').disabled = !proposed.length
  $('#new').onclick = home
  if (pending) $('#queue').onclick = () => review.open('pending')
  $('#export').onclick = lightroom
  if (groups) {
    $('#groups').onclick = () => review.open('groups')
    $('#export').onclick = picks === groups ? lightroom : () => review.open('missing')
    if (picks < groups) $('#export').textContent = 'Find missing picks'
  }
  $('#apply').onclick = () =>
    operation(
      'Organizing photos',
      'apply',
      { categories: rows.map((r) => r.category) },
      (id) => complete(proposed.length, rows.length, id),
      results,
    )
  $('#review').onclick = () => review.open('all')
  $('#kept').onclick = () => review.open('Keep')
  $$('[data-filter]').forEach((b) => (b.onclick = () => review.open(b.dataset.filter)))
}
function lightroom() {
  popup(
    'Lightroom Classic groups',
    '<p>Export ' +
      fmt(report.groups.length) +
      ' groups and all singles. Includes Edit first, Keepers, Alternatives and Needs review.</p>' +
      '<div class="field"><label for="stars">Add stars to unrated photos in Lightroom</label>' +
      toggle('stars', false, 'Add stars to unrated photos') + '</div>' +
      '<p>5★ group picks · 4★ singles · 3★ confirmed alternatives · 2★ other keepers · 1★ redundant takes. Pending decisions and rejects get no stars. Existing ratings stay unchanged.</p>' +
      '<div class="help"><h3>1. Keep photos in place</h3><p>Use Add in Lightroom Classic if the photos aren’t already in your catalog. Skip Apply organization for this workflow.</p>' +
      '<h3>2. Add the plug-in once</h3><p>In File → Plug-in Manager, add or reload the supplied Prelight.lrplugin (0.3).</p>' +
      '<h3>3. Open the groups</h3><p>Use Library → Plug-in Extras → Import Prelight groups. Choose the exported file to create Best shots, Other takes and a collection per group.</p></div>',
    '<span class="muted">Uses the current file paths</span>' +
      button('saveGroups', 'Export groups', 'primary'),
  )
  $('#saveGroups').onclick = async () => {
    const b = $('#saveGroups')
    b.disabled = true
    try {
      const path = await call('export_groups', {
        selection: { stars: $('#stars').checked, ratings: report.rows.map(r => pendingReview(r) ? null : starsFor(r)) },
        picks: report.rows.filter((r) => r.best).map((r) => r.id),
      })
      if (path)
        popup(
          'Groups exported',
          '<p class="wrap">' +
            esc(clean(path)) +
            '</p><p>In Lightroom Classic, choose Library → Plug-in Extras → Import Prelight groups. Keep the photos in their current locations.</p>',
        )
    } catch (e) {
      modal.close()
      toast(e)
    } finally {
      b.disabled = false
    }
  }
}
function complete(n, total, id) {
  review.dispose()
  review = null
  report = null
  main.innerHTML =
    '<div class="busy"><div class="hero"><h1>Folder organized</h1><p>' +
    fmt(n) +
    (n === 1 ? ' photo moved · ' : ' photos moved · ') +
    fmt(total - n) +
    ' left in place</p>' +
    button('again', 'New analysis', 'primary', 'folder') +
    '</div><div class="panel"><div class="setting"><span class="iconbox">' +
    icon('check') +
    '</span><div><h3>Ready for Lightroom</h3><p>Import the source folder and uncheck the sorting folders in Lightroom’s import dialog.</p></div></div></div></div>'
  actions.innerHTML =
    note('Your originals and sidecars are unchanged.') + button('undoNow', 'Undo sorting', '', 'undo')
  $('#again').onclick = home
  $('#undoNow').onclick = () => restore({ id, root: folder, count: n })
}
function restore(row) {
  folder = clean(row.root)
  operation(
    'Restoring originals',
    'undo',
    { id: row.id },
    () => {
      home()
      popup(
        'Original locations restored',
        row.count === 1
          ? '<p>One photo is back in its original folder.</p>'
          : '<p>' + fmt(row.count) + ' photos are back in their original folders.</p>',
      )
    },
    home,
  )
}
async function showHistory(automatic = false) {
  try {
    const rows = await call('history')
    const pending = (r) => ['moving', 'undoing'].includes(r.state)
    if (automatic && !rows.some(pending)) return
    popup(
      'Sorting history',
      (rows.some(pending)
        ? '<p>Sorting was interrupted. Reconnect the original drive, then recover to restore the previous file locations.</p>'
        : '') +
        (rows.length
          ? rows
              .map(
                (r, i) =>
                  '<div class="history-row"><div class="split"><h3>' +
                  fmt(r.count) +
                  ' photos · ' +
                  new Date(Number(r.id.split('.')[0])).toLocaleString() +
                  '</h3>' +
                  (r.state === 'restored'
                    ? '<span class="muted">Restored</span>'
                    : '<button data-undo="' +
                      i +
                      '">' +
                      (pending(r) ? 'Recover' : 'Undo') +
                      '</button>') +
                  '</div><p>' +
                  esc(clean(r.root)) +
                  '</p></div>',
              )
              .join('')
          : '<p>Completed sorting operations will appear here. You can undo them as long as their files remain unchanged.</p>'),
    )
    $$('[data-undo]').forEach((b) => (b.onclick = () => restore(rows[+b.dataset.undo])))
  } catch (e) {
    toast(e)
  }
}
$('#history').onclick = () => showHistory()
$('#help').onclick = () =>
  popup(
    'How Prelight works',
    '<div class="help"><h3>1. Choose a folder</h3><p>Sony ARW and JPEG files with matching names count as one photo. Sidecars travel with them. Everything runs locally.</p><h3>2. Analyze and review</h3><p>Prelight estimates focus from detailed regions and compares similar frames. Low light, blur and noise are estimates. RAW-only analysis relies on embedded previews. Review opens close picks and uncertain shots. Press A to accept or S to skip. Resume review rescans the folder and restores matching decisions. Keep leaves a photo in place. Reject uses the Manual category. A group pick is also kept. Local AI checks the largest face for eye detail and expression and looks for blinks across faces. Small or hidden eyes can be missed.</p><h3>3. Apply organization</h3><p>Selected categories move inside your folder. Uncertain shots stay by default. Import the remaining photos in Lightroom, excluding the sorting folders. Moves never free disk space.</p><h3>Undo and recovery</h3><p>Keep files and folders unchanged until you’re happy with the result. Use History to undo. If interrupted, reconnect the same drive and choose Recover. Keep an independent backup of your photos.</p></div>',
  )
home()
if (window.__TAURI__) {
  showHistory(true)
  const events = window.__TAURI__.event
  events.listen('tauri://drag-enter', () => {
    if (!busy && !modal.open && !report) $('#drop').hidden = false
  })
  events.listen('tauri://drag-leave', () => ($('#drop').hidden = true))
  events.listen('tauri://drag-drop', ({ payload }) => {
    $('#drop').hidden = true
    if (!busy && !modal.open && !report) {
      if (payload.paths.length === 1) {
        folder = payload.paths[0]
        home()
      } else toast('Drop one folder at a time.')
    }
  })
}
