// An SSE adapter for the kit's mount / teardown model. Keep only the newest
// desired state while loading renderers. Each digest is fetched once.
const host = document.querySelector('#host')
const connection = document.querySelector('#connection')
const slots = new Map(), mounted = new Map(), scripts = new Map()
function h(tag, cls, ...kids) {
  const el = document.createElement(tag)
  if (cls) el.className = cls
  for (const child of kids) if (child != null && child !== false) el.append(child)
  return el
}
function button(label, cls, click) {
  const el = h('button', cls, label)
  el.onclick = click
  return el
}
function link(s, label = 'Slot JSON') {
  const el = h('a', 'json', label)
  el.href = '/api/slot/' + encodeURIComponent(s.id)
  el.target = '_blank'
  el.rel = 'noopener'
  return el
}
function status(text, live = false) {
  connection.textContent = text
  connection.classList.toggle('online', live)
}

async function verified({file, sha256}) {
  if (file !== '_c/' + sha256 + '.js' || !/^[a-f0-9]{64}$/.test(sha256)) throw Error('Unknown bundle')
  const response = await fetch('/' + file)
  if (!response.ok) throw Error('Bundle unavailable')
  const bytes = await response.arrayBuffer()
  const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))
  if (Array.from(digest, x => x.toString(16).padStart(2, '0')).join('') !== sha256)
    throw Error('Bundle integrity check failed')
  const url = URL.createObjectURL(new Blob([bytes], {type:'text/javascript'}))
  try { return (await import(url)).default } finally { URL.revokeObjectURL(url) }
}
function renderer(mod) {
  if (!scripts.has(mod.sha256)) scripts.set(mod.sha256, verified(mod).catch(error => {
    scripts.delete(mod.sha256)
    throw error
  }))
  return scripts.get(mod.sha256)
}

const kit = {h, button, link, slots, mounted}
let generation = 0
async function draw() {
  const token = ++generation
  for (const [id, prev] of mounted) {
    if (prev.failed || !prev.el.isConnected || prev.slot.module.sha256 !== slots.get(id)?.module.sha256) {
      prev.view.stop?.()
      prev.el.remove()
      mounted.delete(id)
    }
  }
  if (!slots.has('root')) {
    host.replaceChildren(h('p','empty','This viewer has no dashboard grant.'))
    return
  }
  if (!mounted.has('root')) host.replaceChildren()
  const ordered = [...slots.values()].sort((a,b) => a.module.slot.localeCompare(b.module.slot))
  const changed = ordered.filter(s => mounted.get(s.id)?.slot !== s)
  const loaded = await Promise.allSettled(changed.map(s => renderer(s.module)))
  if (generation !== token) return
  for (const [i, slot] of changed.entries()) {
    const prev = mounted.get(slot.id)
    const el = prev?.el ?? h('section')
    el.dataset.slot = slot.id
    const path = slot.module.slot
    const parent = path.includes('/') ? path.split('/')[0] : 'root'
    const owner = mounted.get(parent)?.view
    const target = path ? owner?.outlet?.(slot.region) ?? owner?.children : host
    if (!target) continue
    if (el.parentElement !== target) target.append(el)
    try {
      if (loaded[i].status === 'rejected') throw loaded[i].reason
      const view = prev?.view ?? loaded[i].value(el, kit, slot)
      view.update?.(slot)
      mounted.set(slot.id, {el, slot, view})
    } catch (e) {
      prev?.view.stop?.()
      mounted.set(slot.id,{el,slot,view:{},failed:true})
      el.replaceChildren(h('p','empty',slot.title + ' — ' + e.message))
      console.error(e)
    }
  }
  for (const {view} of mounted.values()) view.compose?.()
}
function apply(data, reset) {
  if (reset) slots.clear()
  for (const id of data.left ?? []) slots.delete(id)
  for (const s of (reset ? data.slots : data.put)) slots.set(s.id,s)
  draw().catch(() => status('Render error'))
}

function navigate() {
  for (const a of document.querySelectorAll('nav a'))
    a.classList.toggle('current', a.hash === (location.hash || '#overview'))
}
window.addEventListener('hashchange', navigate)
navigate()
const time = new Intl.DateTimeFormat('en-GB',{timeZone:'Africa/Nairobi',timeStyle:'medium'})
function tick() { document.querySelector('#clock').textContent = time.format(new Date()) + ' EAT' }
tick()
setInterval(tick, 1000)
try {
  const res = await fetch('/api/manifest')
  if (res.ok) apply(await res.json(), true)
} catch { status('Reconnecting') }
const stream = new EventSource('/api/stream')
stream.addEventListener('snapshot', e => { status('Live',true); apply(JSON.parse(e.data),true) })
stream.addEventListener('delta', e => apply(JSON.parse(e.data),false))
stream.onerror = () => status('Reconnecting')
