'use strict'

// Limit simultaneous RAW reads. Cache only the current analysis, with a byte budget
// for compressed previews. Visible detail views take priority over the grid.
function createPreviews(root, call) {
  const cache = new Map()
  const pending = new Map()
  let size = 0
  let queue = []
  const key = (img) => img.dataset.size + img.dataset.id

  function show(img, src) {
    if (!img.isConnected) return
    if (src) {
      img.src = src
      img.previousElementSibling.hidden = true
    } else {
      img.previousElementSibling.textContent = img.src ? 'Only thumbnail available' : 'Preview unavailable'
    }
  }

  function pump() {
    while (pending.size < 3 && queue.length) {
      const img = queue.shift()
      if (!img.isConnected) continue
      const id = key(img)
      if (pending.has(id) || cache.has(id)) {
        request(img)
        continue
      }
      const job = call('thumbnail', { index: +img.dataset.id, large: img.dataset.size === 'large' })
        .then((src) => {
          cache.set(id, src)
          size += src.length
          while (size > 32 * 1024 * 1024) {
            const first = cache.keys().next().value
            size -= cache.get(first).length
            cache.delete(first)
          }
          return src
        })
        .catch(() => null)
        .finally(() => {
          pending.delete(id)
          pump()
        })
      pending.set(id, job)
      job.then((src) => show(img, src))
    }
  }

  function request(img) {
    const id = key(img)
    if (cache.has(id)) {
      const src = cache.get(id)
      cache.delete(id)
      cache.set(id, src)
      show(img, src)
    } else if (pending.has(id)) {
      pending.get(id).then((src) => show(img, src))
    } else {
      queue.push(img)
      pump()
    }
  }

  const observer = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue
      observer.unobserve(entry.target)
      request(entry.target)
    }
  }, { rootMargin: '350px' })

  function stop() {
    observer.disconnect()
    queue = []
  }
  function load() {
    stop()
    for (const img of root.querySelectorAll('img[data-size]')) {
      if (img.dataset.size === 'large') {
        const thumb = cache.get('small' + img.dataset.id)
        if (thumb) img.src = thumb
        request(img)
      } else if (cache.has(key(img))) request(img)
      else observer.observe(img)
    }
  }
  return { load, stop }
}

// Store the center in photo coordinates so different aspect ratios share a focal point.
function createLoupe(root) {
  let scale = 1, x = 0.5, y = 0.5
  const clamp = (v, max) => Math.min(max, Math.max(-max, v))
  function geometry(img) {
    const box = img.parentElement.getBoundingClientRect()
    const fit = Math.min(box.width / img.naturalWidth, box.height / img.naturalHeight)
    const w = fit * img.naturalWidth * scale, h = fit * img.naturalHeight * scale
    return {
      box, w, h,
      dx: clamp((0.5 - x) * w, Math.max(0, (w - box.width) / 2)),
      dy: clamp((0.5 - y) * h, Math.max(0, (h - box.height) / 2)),
    }
  }

  function paint() {
    const fit = root.querySelector('[data-do="fit"]')
    if (!fit) return
    fit.textContent = scale === 1 ? 'Fit' : +scale.toFixed(1) + '×'
    root.classList.toggle('zoomed', scale > 1)
    for (const img of root.querySelectorAll('.lens img')) {
      if (!img.naturalWidth) continue
      const { dx, dy } = geometry(img)
      img.style.transform = 'translate(' + dx + 'px,' + dy + 'px) scale(' + scale + ')'
    }
  }
  function zoom(value, img, event) {
    const next = Math.min(8, Math.max(1, value))
    if (next === 1) x = y = 0.5
    else if (img?.naturalWidth && next !== scale) {
      const { box, w, h, dx, dy } = geometry(img)
      const offset = (v) => event.type === 'wheel' ? v * (1 - scale / next) : v
      x = 0.5 + (offset(event.clientX - box.x - box.width / 2) - dx) / w
      y = 0.5 + (offset(event.clientY - box.y - box.height / 2) - dy) / h
    }
    scale = next
    x = 0.5 + clamp(x - 0.5, (scale - 1) / (2 * scale))
    y = 0.5 + clamp(y - 0.5, (scale - 1) / (2 * scale))
    paint()
  }
  const resize = new ResizeObserver(paint)
  function bind() {
    resize.disconnect()
    for (const lens of root.querySelectorAll('.lens')) {
      const img = lens.querySelector('img')
      resize.observe(lens)
      img.onload = paint
      lens.onwheel = (e) => {
        e.preventDefault()
        zoom(scale * (e.deltaY < 0 ? 1.25 : 0.8), img, e)
      }
      lens.onpointerdown = (down) => {
        if (down.button || !img.naturalWidth) return
        lens.setPointerCapture(down.pointerId)
        const { dx, dy, w, h } = geometry(img)
        let dragged = false
        lens.onpointermove = (e) => {
          const a = e.clientX - down.clientX, b = e.clientY - down.clientY
          if (!dragged && Math.hypot(a, b) < 4) return
          dragged = true
          if (scale === 1) return
          x = 0.5 - (dx + a) / w
          y = 0.5 - (dy + b) / h
          paint()
        }
        lens.onpointerup = (e) => {
          if (!dragged) zoom(scale > 1 ? 1 : 2, img, e)
        }
        lens.onlostpointercapture = () => {
          lens.onpointermove = lens.onpointerup = null
        }
      }
    }
    paint()
  }
  return {
    bind,
    reset: () => zoom(1),
    step: (factor) => zoom(scale * factor),
    get zoomed() { return scale > 1 },
    stop: () => resize.disconnect(),
  }
}
