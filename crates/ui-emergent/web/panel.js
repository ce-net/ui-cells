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
  // Keep the input elements mounted while signed counters arrive via SSE.
  function earnings(d) {
    el.id = 'ops'
    const amount = value => (value/100).toLocaleString('en-US',{minimumFractionDigits:2,maximumFractionDigits:2})
    const currency = m => 'KES '+amount(m.kes_cents)+' · USD '+amount(m.usd_cents)
    const metric = (label, m) => h('div','income',
      muted(label),
      h('strong','',m ? 'KES '+amount(m.kes_cents) : '—'),
      h('span','',m ? 'USD '+amount(m.usd_cents) : 'No signed reports'))
    const laptop = h('div','basis')
    const current = h('div','current')
    const count = h('input','quantity')
    Object.assign(count,{type:'number',min:0,max:5000,step:1,value:50})
    count.setAttribute('aria-label','Number of laptops')
    const range = h('input','scale')
    Object.assign(range,{type:'range',min:0,max:13500,step:1})
    range.setAttribute('aria-label','Laptop revenue slider')
    const result = h('div','amounts')
    result.setAttribute('aria-live','polite')
    const stops = h('div','stops')
    const footnote = muted(d.assumptions)
    const scenario = h('div','scenario',
      row(h('h3','','Monthly projection'),h('label','right',count,'laptops')),range,stops,result)
    content.append(h('div','business',h('div','actual',laptop,current),scenario),footnote)
    const mark = n => n.toLocaleString('en-US')
    function set(n) {
      n=Math.max(0,Math.min(5000,Math.round(n)))
      count.value=n
      const i = n<=50 ? 0 : n<=500 ? 1 : 2
      range.value=4500*(i+(n-d.stops[i])/(d.stops[i+1]-d.stops[i]))
      range.setAttribute('aria-valuetext',mark(n)+' laptops')
      for (const [j,b] of [...stops.children].entries()) b.setAttribute('aria-pressed',d.stops[j]===n)
      // Multiply the unrounded Rust model before converting either currency.
      const money = micros => ({usd_cents:Math.round(n*micros/10000),kes_cents:Math.round(n*micros*d.kes_per_usd/10000)})
      result.replaceChildren(metric('Gross revenue',money(d.usd_micros.gross)),metric('Owner pool',money(d.usd_micros.owner)))
    }
    range.oninput=()=>{
      const x=Number(range.value)/4500, i=Math.min(2,Math.floor(x))
      set(d.stops[i]+(x-i)*(d.stops[i+1]-d.stops[i]))
    }
    range.onkeydown=e=>{
      const step={ArrowRight:1,ArrowUp:1,ArrowLeft:-1,ArrowDown:-1}[e.key]
      if (step) {e.preventDefault();set(Number(count.value)+step)}
    }
    count.oninput=()=>{if (count.value!=='') set(Number(count.value))}
    count.onchange=()=>set(Number(count.value))
    for (const n of d.stops) stops.append(button(mark(n),'',()=>set(n)))
    set(50)
    return data=>{
      d=data
      const t=d.totals, nodes=Object.entries(d.fleet.nodes), n=nodes.length
      const open = current.querySelector('details')?.open
      meta.replaceChildren(badge(n>0,n ? n+' reporting' : 'Awaiting reports'))
      const goal=h('progress')
      goal.max=d.goal
      goal.value=n
      goal.setAttribute('aria-label','Laptops reporting toward next milestone')
      const scope=h('div','scope',row(h('b','',mark(n)+' / '+mark(d.goal)+' laptops'),goal))
      const one=d.per_laptop
      laptop.replaceChildren(metric('Per laptop · owner / mo',one.owner),
        metric('Organization · owners / mo',d.projection?.owner))
      const details=h('details','breakdown',h('summary','','Laptop balances'))
      details.open=!!open
      for (const [name,{ledger,work}] of nodes) {
        const balance=v=>currency({kes_cents:Math.round(v/100),usd_cents:Math.round(v/(100*d.kes_per_usd))})
        details.append(h('div','account',h('b','',name),h('p','',ledger?'Payable '+balance(ledger.payable)+' • Paid '+balance(ledger.paid):'Ledger unavailable'),
          muted(work?work.active+' active · '+work.queued+' queued · '+work.done+' recent completions':'Work log unavailable')))
      }
      current.replaceChildren(...[
        muted('Gross / mo   '+currency(one.gross)+' per laptop'),
        scope,
        n ? h('p','', 'Organization gross / mo   '+currency(d.projection.gross)) :
          muted('Waiting for CE-Net earnings reports · '+d.health_responders+' worker health replies'),
        n ? h('p','', t.jobs ? t.work.active+' active · '+t.work.queued+' queued · '+t.work.done+' recent completions · '+t.jobs+'/'+n+' work logs' : 'Work logs unavailable') : null,
        n ? h('p','',t.ledgers ? 'Payable   '+currency(t.payable)+' · '+t.ledgers+'/'+n+' ledgers' : 'Ledgers unavailable') : null,
        t.ledgers ? muted('Paid   '+currency(t.paid)+' · '+t.paid_jobs+' paid jobs · '+t.internal_jobs+' internal jobs') : null,
        n ? details : null
      ].filter(Boolean))
      footnote.textContent='Estimate only · '+d.assumptions
    }
  }
  let updateEarnings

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
        h('div','spec',h('b','',l.cores == null?'—':l.cores+' threads'),h('small','',l.memory_gb_inventory==null?'RAM unknown':l.memory_gb_inventory+' GiB RAM')),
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
    if (s.id==='business.earnings') {
      updateEarnings ??= earnings(d)
      updateEarnings(d)
      return
    }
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
