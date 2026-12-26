import { useState } from 'react'
import { num } from '../components/business'

export type Flow={id:number,unit:string,range:number,incoming:string,outgoing:string}
type Props={products:{id:number,name:string}[],flows:Flow[],units:string[]}

export function ProductFlow({products,flows,units}:Props){
  const [range,setRange]=useState(7)
  const [chosen,setChosen]=useState('')
  const [search,setSearch]=useState('')
  const period=flows.filter(f=>f.range===range)
  const unit=units.includes(chosen)?chosen:period[0]?.unit??flows[0]?.unit??units[0]??''
  const names=new Map(products.map(p=>[p.id,p.name]))
  const rows=period.filter(f=>f.unit===unit).map(f=>({
    ...f,name:names.get(f.id)??String(f.id),total:BigInt(f.incoming)+BigInt(f.outgoing)
  })).sort((a,b)=>a.total===b.total?a.name.localeCompare(b.name,'zh-CN'):a.total>b.total?-1:1)
  const peak=rows.reduce((max,r)=>Math.max(max,Number(r.incoming),Number(r.outgoing)),1)
  const visible=rows.filter(r=>r.name.toLowerCase().includes(search.trim().toLowerCase()))
  return <section className="daily-trend" aria-label="产品出入库对比">
    <div className="trend-bar">
      <h2>产品出入库对比</h2>
      <input type="search" aria-label="筛选图表产品" placeholder="搜索产品名称" value={search} onChange={e=>setSearch(e.target.value)}/>
      {units.length>0&&<select aria-label="产品统计单位" value={unit} onChange={e=>setChosen(e.target.value)}>
        {units.map(u=><option key={u}>{u}</option>)}
      </select>}
      <select aria-label="产品统计周期" value={range} onChange={e=>setRange(Number(e.target.value))}>
        <option value={7}>近 7 天</option><option value={30}>近 30 天</option>
      </select>
    </div>
    {!visible.length?<div className="empty">{rows.length?'未找到匹配的产品':'该周期和单位下暂无出入库流水'}</div>:<>
      <div className="trend-bar trend-key">
        <span className="incoming">入库</span><span className="outgoing">出库</span>
        <small>按出入库合计从高到低排列 · {visible.length} 款产品</small>
      </div>
      <div className="flow-list" tabIndex={0} role="region" aria-label="各产品入库量和出库量">
        {visible.map(row=><div className="flow-product" key={row.id}>
          <strong>{row.name}</strong>
          {(['incoming','outgoing'] as const).map(k=><div className={'flow-line '+k} key={k}>
            <span>{k==='incoming'?'入库':'出库'}</span>
            <div><i style={{width:100*Number(row[k])/peak+'%'}}/></div>
            <b>{num(row[k])} {unit}</b>
          </div>)}
        </div>)}
      </div>
    </>}
  </section>
}
