;(async () => {
  const waitFor = async (test, label) => {
    for (let attempt = 0; attempt < 125; attempt++) {
      if (test()) return
      if (!document.querySelector('#toast').hidden)
        throw Error(document.querySelector('#toast').textContent)
      await new Promise((resolve) => setTimeout(resolve, 80))
    }
    throw Error('Timed out waiting for ' + label)
  }
  let outcome = 'ok'
  try {
    opt = structuredClone(defaults)
    folder = TEST_PATH
    home()
    $('#advanced').click()
    if (!$('#minimum') || !modal.open) throw Error('Advanced settings missing')
    $('#save').click()
    $('#organize').click()
    if ($('#uncertain').value !== '_Uncertain') throw Error('Destination missing')
    $('#save').click()
    $('#start').click()
    await waitFor(() => $('#apply'), 'summary')
    if (report.rows.length !== 3 || report.rows.filter(moving).length !== 2)
      throw Error('Incorrect summary')
    $('#groups').click()
    await waitFor(
      () => $$('.take img').filter((i) => i.naturalWidth > 0).length === 2,
      'group previews',
    )
    if ($$('.winner').length !== 1) throw Error('Missing best shot')
    const original = report.rows.find((r) => r.best).id
    $('[data-pick]').click()
    if (report.rows[original].best || report.rows.filter((r) => r.best).length !== 1)
      throw Error('Pick override failed')
    $('#export').click()
    if (!modal.open || !$('#saveGroups')) throw Error('Missing Lightroom export')
    $('#close').click()
    $('#new').click()
    $('#start').click()
    await waitFor(() => $('#apply'), 'second summary')
    $('#review').click()
    await waitFor(() => $$('.card img').filter((i) => i.naturalWidth > 0).length === 2, 'two previews')
    $('[data-preview]').click()
    await waitFor(() => $('dialog img')?.naturalWidth > 0, 'full preview')
    $('#close').click()
    const index = report.rows.findIndex((r) => r.category === 'Other')
    const select = $('[data-row="' + index + '"]')
    select.value = 'Keep'
    select.dispatchEvent(new Event('change'))
    if (report.rows.filter(moving).length !== 1) throw Error('Override did not apply')
    $('#apply').click()
    await waitFor(() => $('#undoNow'), 'completed sorting')
    const sorted = await call('history')
    if (sorted.length !== 1 || sorted[0].count !== 1 || sorted[0].state !== 'sorted')
      throw Error('Unexpected sorting history')
    $('#undoNow').click()
    await waitFor(() => $('#start') && modal.open, 'restoration')
    if ((await call('history'))[0].state !== 'restored') throw Error('Undo incomplete')
  } catch (e) {
    outcome = String(e)
  }
  await window.__TAURI__.core.invoke('smoke_finished', { result: outcome })
})()
