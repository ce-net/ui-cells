export default function mount(el,{h,link,button}) {
  el.className = 'panel'
  const row = (...kids) => h('div','row',...kids)
  const muted = s => h('span','muted',s)
  const badge = (live, text) => h('span',live?'live':'offline',h('i','dot'),text)
  const dataLink = link({id:el.dataset.slot},'↗')
  dataLink.title = 'Inspect slot data'
  dataLink.setAttribute('aria-label','Inspect '+el.dataset.slot+' data')
  const title = h('h2')
  const meta = h('span','meta')
  const content = h('div','content')
  el.append(row(title, h('div','right',meta,dataLink)), content)
  let tab = 'focus'
  function plan(d) {
    const done = d.tasks.filter(t=>t.done).length
    meta.textContent = d.updated || ''
    const tabs = h('div','tabs')
    for (const [key,text] of [['focus','Daily plan'],['model','Economics']]) {
      const control = button(text, tab===key?'selected':'',()=>{tab=key;plan(d)})
      control.setAttribute('aria-pressed',String(tab===key))
      tabs.append(control)
    }
    content.replaceChildren(tabs)
    if (tab==='focus') {
      if (!d.tasks.length) {content.append(muted('No checklist in this plan.'));return}
      const progress = h('progress')
      progress.max = d.tasks.length
      progress.value = done
      progress.setAttribute('aria-label','Completed tasks')
      content.append(row(progress,h('span','mono',done+' / '+d.tasks.length+' done')))
      for (const t of d.tasks) {
        content.append(h('details','task',h('summary','',h('i',t.done?'checked':'',t.done?'✓':''),t.title),
          h('p','',t.description)))
      }
    } else {
      for (const [name,body] of [['US to Nairobi',d.vision],['Free spare capacity',d.free],
        ['Paid priority',d.paid],['Qwen4 police pool',d.police],['Stripe and M-Pesa',d.payments]]) {
        if (body) content.append(h('details','task',h('summary','',name),h('p','',body)))
      }
      if (d.projections.length) {
        const table = h('table','',h('thead','',h('tr','',...['Fleet','Monthly gross','Owner payout pool'].map(s=>h('th','',s)))))
        for (const a of d.projections) table.append(h('tr','',...[a[0],a[3],a[4]].map(v=>h('td','',v || '—'))))
        content.append(h('details','task',h('summary','','Projected revenue'),table))
      }
    }
  }
  function workers(d) {
    meta.textContent = d.laptops.filter(l=>l.online).length+' / '+d.laptops.length+' online'
    for (const l of d.laptops) {
      const machine = h('div','machine',h('div','laptop'),
        h('div','spec',h('b','',l.cpu_inventory),h('small','mono',l.ip)),
        h('div','spec',h('b','',l.cores == null?'—':l.cores+' threads'),h('small','',l.memory_gb_inventory+' GiB RAM')),
        h('div','spec',badge(l.online,l.online?'Online':'Offline'),h('small','',l.qwen?'Qwen4 ready':'Qwen4 silent')))
      machine.title = 'CPU and RAM from inventory. Threads and services from worker health.'
      content.append(machine)
    }
    const mounts = h('details','mounts',h('summary','', 'CE OS nodes',muted(d.mounts.length+' mounts')))
    mounts.append(h('p','mono',d.mounts.join(', ') || 'No mounts'))
    for (const m of d.machines) mounts.append(row(m.node,m.os || '',badge(m.online,m.online?'Reporting':'No reply')))
    content.append(mounts)
  }
  function loops(d) {
    el.id='activity'
    const visible = d.sessions.filter(s=>!s.name.startsWith('svc-'))
    meta.textContent = visible.length+' tmux'
    const list = h('div','lanes')
    for (const s of visible) {
      const name = s.name.replace('emberwild-astra-','Emberwild / ').replace('nairobi-us-buyer-astra','Nairobi US buyer')
      const lane = row(h('span','lane',h('i','branch'),name),muted(s.name.includes('astra')?'Astra':'tmux'))
      lane.title = s.name+' • Last tmux activity '+new Date(s.activity*1000).toLocaleString()
      list.append(lane)
    }
    for (const a of d.foreman) list.append(row(h('span','lane',h('i','branch'),a.name),muted(a.state || a.model)))
    const extra = h('details','mounts',h('summary','','Emberwild worktrees',muted(d.worktrees.length)))
    for(const name of d.worktrees) extra.append(h('p','mono',name))
    for(const s of d.sessions.filter(s=>s.name.startsWith('svc-'))) extra.append(h('p','mono',s.name+' (service)'))
    content.append(list,extra)
  }
  function benchmark(d) {
    const data = d.results
    const read = keys => keys.map(k=>data[k]).find(x=>x!=null)
    const rate = v=>typeof v==='number'?v:v?.tokens_per_second ?? v?.tokens_per_s ?? v?.tok_s ?? v?.tps ?? v?.predicted_per_second
    // Compare the same prefill workload. A timed out decode has no measured rate.
    const runs = Object.entries(data.results ?? {})
    const solo = runs.find(([k])=>k.startsWith('laptop1_solo_'))?.[1]
    const split = runs.find(([k])=>k.startsWith('2laptop_'))?.[1]
    const prefill = Number.isFinite(solo?.pp64_tok_s) && Number.isFinite(split?.pp64_tok_s)
    const single = prefill ? solo.pp64_tok_s : rate(read(['single','single_laptop','single_tps','one_laptop','baseline']))
    const pair = prefill ? split.pp64_tok_s : rate(read(['dual','two_laptop','two_laptops','dual_tps','distributed','cluster']))
    if (prefill) meta.textContent = '64-token prefill'
    if (Number.isFinite(single) && Number.isFinite(pair)) {
      for (const [label,n] of [['1 laptop',single],['2 laptops',pair]]) {
        const bar = h('progress')
        bar.max = Math.max(1,single,pair)
        bar.value = Math.max(0,n)
        bar.setAttribute('aria-label',label)
        content.append(row(label,bar,h('code','',n.toFixed(2)+' tok/s')))
      }
    }
    if (prefill && split.tg16_status?.startsWith('timeout')) content.append(h('div','hole',h('i','dot offline'),'Two-laptop decode timed out'))
    const details = h('details','mounts', h('summary','','Benchmark results'),h('pre','',JSON.stringify(data,null,2)))
    details.open = !content.children.length
    content.append(details)
  }
  return {update(s) {
    const d=s.data
    const open = [...content.querySelectorAll('details')].map(x=>x.open)
    title.textContent = s.title
    content.replaceChildren()
    meta.textContent = ''
    switch(s.id) {
      case 'business.plans': if (!s.hole) plan(d); break
      case 'fleet.workers': workers(d); break
      case 'agents.loops': loops(d); break
      case 'fleet.qwen4.bench':
        if (s.hole) meta.textContent = '1 vs 2 laptops'
        else benchmark(d)
        break
      case 'work.queue':
        for (const item of d.local ?? []) content.append(row('Foreman / '+item.status,h('b','mono',item.count)))
        if (d.local?.length===0) content.append(muted('Local queue empty'))
        if (!s.hole) content.append(row('Mesh',d.queued+' queued',d.taken+' taken',d.done+' done'))
        break
      case 'market.compute':
        if (!s.hole) content.append(row(d.providers+' online providers',d.units+' bookable units'))
        break
      default: content.append(h('pre','',JSON.stringify(d,null,2)))
    }
    if (s.hole) content.append(h('div','hole',h('i','dot offline'),s.hole))
    content.querySelectorAll('details').forEach((x,i)=>{if(i<open.length)x.open=open[i]})
  }}
}
