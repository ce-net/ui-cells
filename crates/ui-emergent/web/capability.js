export default function mount(el, {h,link}) {
  el.className = 'capability'
  const summary = h('summary')
  const body = h('div','detail')
  const item = h('details', '', summary,body)
  el.append(item)
  return {update(s) {
    const d = s.data
    el.dataset.region = s.region
    summary.replaceChildren(h('span','name',h('i','dot '+s.status),s.title),
      h('span','mono',s.node),h('span','mono',s.region),h('span',s.status,s.status))
    body.replaceChildren(h('div','row', h('code','',s.cell + (d.version ? ' @ ' + d.version : '')),link(s)),
      h('p','',d.source, d.repo && ' / ' + d.repo, d.runtime && ' / ' + d.runtime),
      s.hole && h('p','offline',s.hole) || '',
      h('p','mono',d.provides.length ? d.provides.join('   ') : s.capability))
    if (d.ops.length) body.append(h('p','', 'Operations • ' + d.ops.join(', ')))
    if (d.uri) body.append(h('code','',d.uri))
    if (d.value != null) body.append(h('pre','',JSON.stringify(d.value,null,2)))
  }}
}
