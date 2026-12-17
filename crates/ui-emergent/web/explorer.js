export default function mount(el,{h, button, mounted, slots}) {
  el.id = 'capabilities'
  el.className = 'panel explorer'
  const search = h('input')
  search.type = 'search'
  search.placeholder = 'Find a cell, capability or operation'
  search.setAttribute('aria-label', 'Search capabilities')
  function filter(label) {
    const select = h('select')
    select.setAttribute('aria-label',label)
    select.onchange = apply
    select.fill = items => {
      const prev = select.value
      select.replaceChildren(new Option(label,''), ...[...new Set(items)].sort().map(x => new Option(x,x)))
      select.value = items.includes(prev) ? prev : ''
    }
    return select
  }
  const node = filter('All nodes'), region = filter('All slots')
  const count = h('span', 'metric')
  const children = h('div','catalog')
  const empty = h('p','empty','No matching capabilities.')
  el.append(h('div','row',h('h2','', 'Capability explorer'),count),
    h('div','filters',search,node,region,button('Reset','reset',()=>{search.value = node.value = region.value = '';apply()})),
    h('div','columns',...['Cell or view','Node','Slot','Status'].map(v=>h('span','',v))), children,empty)
  const groups = new Map()
  let cells = [], initialized = false
  function apply() {
    let visible = 0
    const q = search.value.trim().toLowerCase()
    for (const s of cells) {
      const item = mounted.get(s.id)?.el
      if (!item) continue
      const match = (!node.value || node.value === s.node) && (!region.value || region.value === s.region)
        && (!q || [s.title,s.cell,s.node,s.region,s.capability,s.data.provides,s.data.ops].join(' ').toLowerCase().includes(q))
      item.hidden = !match
      if (match) visible++
    }
    count.textContent = visible === cells.length ? String(visible) : visible + ' / ' + cells.length
    for (const [name,group] of groups) {
      if (!group.childElementCount) {
        group.remove()
        groups.delete(name)
      } else {
        group.hidden = !group.querySelector('.capability:not([hidden])')
      }
    }
    empty.hidden = visible > 0
    children.scrollTop = 0
  }
  search.oninput = apply
  return {
    outlet(name) {
      if (!groups.has(name)) {
        const group = h('div','region')
        group.setAttribute('role','group')
        group.setAttribute('aria-label',name)
        group.dataset.outlet = name
        groups.set(name,group)
        children.append(group)
      }
      return groups.get(name)
    },
    select(name) {
      node.value = name
      region.value = search.value = ''
      apply()
      location.hash = 'capabilities'
      el.scrollIntoView()
      search.focus({preventScroll:true})
    },
    compose() {
      const next = [...slots.values()].filter(s=>s.module.view==='Capability')
      if (initialized && cells.length === next.length && next.every((s,i)=>s===cells[i])) return
      initialized = true
      cells = next
      const scroll = children.scrollTop
      node.fill(cells.map(s=>s.node))
      region.fill(cells.map(s=>s.region))
      apply()
      children.scrollTop = scroll
    }
  }
}
