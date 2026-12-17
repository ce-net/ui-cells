// Every satellite is one resolved capability view. A spoke denotes the
// publishing machine, never a measured network hop.
export default function mount(el,{h,button,slots,mounted}) {
  const children = h('div','instruments')
  const canvas = h('canvas')
  canvas.setAttribute('aria-hidden','true')
  const labels = h('div','nodes')
  const plot = h('div','plot',canvas,labels)
  const legend = h('div','legend')
  const total = h('strong')
  const publishers = h('strong')
  const stats = h('div','stats',h('div','',total,'Capability views'),h('div','',publishers,'Sources'))
  const sky = h('section','panel sky', stats,plot,legend)
  children.append(sky)
  el.append(children)
  let groups = [], signature
  const colors = {live:'#68def2',declared:'#b09bff',offline:'#ffc078'}
  function paint() {
    const w = plot.clientWidth, h = plot.clientHeight
    if (!w || !h) return
    const scale = Math.min(2,window.devicePixelRatio || 1)
    canvas.width = w*scale
    canvas.height = h*scale
    const ctx = canvas.getContext('2d')
    ctx.scale(scale,scale)
    const tau = Math.PI * 2
    const circle = (x,y,r,fill,stroke) => {
      ctx.beginPath()
      ctx.arc(x,y,r,0,tau)
      if (fill) {ctx.fillStyle = fill;ctx.fill()}
      if (stroke) {ctx.strokeStyle = stroke;ctx.stroke()}
    }
    const halo = (x,y,r,color) => {
      const gradient = ctx.createRadialGradient(x,y,0,x,y,r)
      gradient.addColorStop(0,color)
      gradient.addColorStop(1,'transparent')
      circle(x,y,r,gradient)
    }
    const compact = w < 540
    const cx = w*.5, cy = h*.46
    const points = groups.map((g,i)=>{
      if (i===0) return [cx,cy]
      const angle = (i-1) * tau/(groups.length-1) + .25
      return [cx + Math.cos(angle)*(w*.5-(compact?50:76)),cy + Math.sin(angle)*(h*.5-47)]
    })
    ctx.lineWidth = .7
    points.forEach(([x,y],i)=>{
      if (!i) return
      ctx.beginPath()
      ctx.moveTo(cx,cy)
      ctx.quadraticCurveTo((cx+x)*.5+(cy-y)*.35,(cy+y)*.5+(x-cx)*.35,x,y)
      ctx.strokeStyle='#5d9be583'
      ctx.stroke()
    })
    groups.forEach(({rows,label},i)=>{
      const [x,y] = points[i]
      label.style.left = x+'px'
      label.style.top = y+'px'
      const color = colors[rows[0].status]
      const r = Math.min(compact?36:i===0?90:62, 20+Math.sqrt(rows.length)*4)
      halo(x,y,r*1.65,color+'35')
      ctx.setLineDash([2,5])
      circle(x,y,r+7,null,color+'60')
      ctx.setLineDash([])
      circle(x,y,r*.68,null,color+'40')
      rows.forEach((row,n)=>{
        const a = n*2.39996 + i
        const rad = 13+(r-13)*Math.sqrt((n+.5)/rows.length)
        const xx=x+rad*Math.cos(a), yy=y+rad*Math.sin(a)
        const col=colors[row.status]
        ctx.beginPath()
        ctx.moveTo(x,y)
        ctx.lineTo(xx,yy)
        ctx.strokeStyle = col+'28'
        ctx.stroke()
        circle(xx,yy,rows.length>150?1.4:2,col)
      })
      circle(x,y,11,'#0f1c33',color)
      halo(x,y,18,color+'ae')
      circle(x,y,4,'#edfaff')
    })
  }
  const observer = new ResizeObserver(paint)
  observer.observe(plot)
  return {
    children,
    stop:()=>observer.disconnect(),
    compose() {
      const cells = [...slots.values()].filter(s=>s.module.view === 'Capability')
      const key = cells.map(s=>s.id+s.status).join('|')
      if (signature === key) return
      signature = key
      const byNode = new Map()
      for (const s of cells) {
        if (!byNode.has(s.node)) byNode.set(s.node,[])
        byNode.get(s.node).push(s)
      }
      total.textContent = cells.length
      publishers.textContent = byNode.size
      legend.replaceChildren(...Object.keys(colors).map(status=>h('span','',h('i','dot '+status),
        cells.filter(s=>s.status===status).length+' '+status)))
      const ordered = [...byNode].sort((a,b)=>b[1].length-a[1].length)
      if (ordered.length>9) ordered.splice(8,Infinity,['',ordered.slice(8).flatMap(([,rows])=>rows)])
      groups = ordered.map(([name,rows])=>{
        const label = button(name || 'Other sources','node',()=>mounted.get('mesh.capabilities')?.view.select(name))
        label.title = 'Explore '+rows.length+' views from '+(name||'all sources')
        return {label,rows}
      })
      labels.replaceChildren(...groups.map(g=>g.label))
      paint()
    }
  }
}
