import { useState } from 'react'
import { num } from '../components/business'

type Day={date:string,unit:string,incoming:string,outgoing:string}
export type TrendData={dates:string[],daily:Day[]}
const series=['incoming','outgoing'] as const
const compact=new Intl.NumberFormat('zh-CN',{notation:'compact',maximumSignificantDigits:3})

export function DailyTrend({dates,daily,units}:TrendData & {units:string[]}){
  const [range,setRange]=useState(7)
  const [chosen,setChosen]=useState('')
  const [focus,setFocus]=useState('')
  const unit=units.includes(chosen)?chosen:daily.at(-1)?.unit??units[0]??''
  const lookup=new Map(daily.filter(d=>d.unit===unit).map(d=>[d.date,d]))
  const days=dates.slice(-range).map(date=>lookup.get(date)??{date,unit,incoming:'0',outgoing:'0'})
  const peak=Math.max(0,...days.flatMap(d=>series.map(k=>Number(d[k]))))
  const tick=Math.max(1,Math.ceil(peak/4))
  const x=(i:number)=>100*i/(days.length-1)
  const y=(value:string)=>100-25*Number(value)/tick
  const current=days.find(d=>d.date===focus)??days.at(-1)
  return <section className="daily-trend" aria-label="每日出入库趋势">
    <div className="trend-bar">
      <h2>每日出入库趋势</h2>
      {units.length>0&&<select aria-label="统计单位" value={unit} onChange={e=>setChosen(e.target.value)}>
        {units.map(u=><option key={u}>{u}</option>)}
      </select>}
      <select aria-label="统计周期" value={range} onChange={e=>{setRange(Number(e.target.value));setFocus('')}}>
        <option value={7}>近 7 天</option><option value={30}>近 30 天</option>
      </select>
    </div>
    {!peak||!current?<div className="empty">近 {range} 天{unit?'（'+unit+'）':''}暂无出入库流水</div>:<>
      <div className="trend-bar trend-key" aria-live="polite">
        <time>{current.date}</time>
        <span className="incoming">入库 <b>{num(current.incoming)}</b> {unit}</span>
        <span className="outgoing">出库 <b>{num(current.outgoing)}</b> {unit}</span>
      </div>
      <div className="trend-plot">
        {[0,1,2,3,4].map(n=><div className="trend-grid" key={n} style={{bottom:n*25+'%'}}>
          <span>{compact.format(n*tick)}</span>
        </div>)}
        <svg key={unit+range} viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
          {series.map(k=><polyline key={k} className={k} fill="none" stroke="currentColor"
            strokeWidth="2.5" strokeLinejoin="round" vectorEffect="non-scaling-stroke"
            strokeDasharray={k==='outgoing'?'6 4':undefined}
            points={days.map((d,i)=>x(i)+','+y(d[k])).join(' ')}/>)}
        </svg>
        {days.map((d,i)=><button type="button" key={d.date}
          className={'trend-day'+(d===current?' selected':'')}
          style={{left:x(i)+'%',width:100/(days.length-1)+'%'}}
          aria-label={d.date+' 入库 '+num(d.incoming)+unit+' 出库 '+num(d.outgoing)+unit}
          onMouseEnter={()=>setFocus(d.date)} onFocus={()=>setFocus(d.date)} onClick={()=>setFocus(d.date)}>
          {series.map(k=><i key={k} className={k} style={{top:y(d[k])+'%'}}/>)}
          {(range===7||[0,6,12,18,24,29].includes(i))&&<time>{d.date.slice(5).replace('-','/')}</time>}
        </button>)}
      </div>
    </>}
  </section>
}
