import { InventoryCards } from './InventoryCards'
import { ProductFlow,type Flow } from './ProductFlow'
import { DailyTrend,type TrendData } from './DailyTrend'
import { Button } from '@heroui/react'
import { useRef, useState } from 'react'
import { Editor,Field,Grid,Search,num,retry,text,useData,useFilters,type Col,type Page,type UserProps } from '../components/business'

export type Sku={id:number,product_id:number,product_name:string,specification:string,unit:string,remark:string,is_active:boolean,locked:boolean,current_stock:number,opening_stock:number,total_in:number,total_out:number}
type Tx={id:number,sku_id:number,product_name:string,specification:string,unit:string,remark:string,business_date:string,type:'IN'|'OUT',quantity:number,handler_name:string,counterparty:string,reverses_id:number|null,reversed_by:number|null,reversal_reason:string,balance_after:number,business_no:string}
type Summary=TrendData & {product_flow:Flow[],count:number,totals:{unit:string,stock:string,incoming:string,outgoing:string}[],products:{id:number,name:string,unit:string,stock:string}[],recent:{id:number,date:string,name:string,spec:string,quantity:number,type:string,unit:string}[]}
export function Clip({value}:{value:string}){return <span className="clip" title={value}>{value||'—'}</span>}
function Kind({kind}:{kind:string}){return <span className={kind==='IN'?'good':'out'}>{kind==='IN'?'入库':'出库'}</span>}
function Metrics({summary}:{summary:Summary}){
  return <div className="metrics">
    {([['stock','当前库存'],['incoming','累计入库'],['outgoing','累计出库']] as const).map(([k,label])=>
      <section key={k} className={k}><p>{label}</p>{summary.totals.length?summary.totals.map(t=><b key={JSON.stringify([t.unit,t[k]])}>{num(t[k])} <small>{t.unit}</small></b>):<b>—</b>}</section>)}
    <section><p>规格总数</p><b>{num(summary.count)} <small>SKU</small></b></section>
  </div>
}
export function Dashboard({user}:UserProps){
  const result=useData<Summary>('dashboard')
  if(result.isError)return retry(result.error,result.refetch)
  if(!result.data)return <p role="status">正在汇总库存…</p>
  const {products,recent}=result.data
  const inventory=user.permissions.includes('inventory.read')
  const records=user.permissions.includes('transaction.read')
  const maxima=new Map<string,number>()
  for(const p of products)maxima.set(p.unit,Math.max(1,Number(p.stock),maxima.get(p.unit)??0))
  return <>
    <div className="heading"><h1>工作台</h1><Button variant="secondary" className="refresh" aria-busy={result.isFetching} isDisabled={result.isFetching} onPress={()=>{void result.refetch()}}><svg aria-hidden="true" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round"><path d="M20 10a8 8 0 1 0 0 5M20 4v6h-6"/></svg>刷新</Button></div>
    {result.data.dates&&result.data.daily&&<DailyTrend dates={result.data.dates} daily={result.data.daily} units={result.data.totals.map(t=>t.unit)}/>}
    {result.data.product_flow&&<ProductFlow products={products} flows={result.data.product_flow} units={result.data.totals.map(t=>t.unit)}/>}
    <div className="overview">
      <section><h2>产品库存分布 {inventory&&<a href="/inventory">查看台账 →</a>}</h2>
        {!products.length&&<div className="empty">暂无库存记录 {user.permissions.includes('product.manage')&&<a href="/products">添加产品</a>}</div>}
        {products.map(p=><div className="distribution" key={p.id+':'+p.unit}>
          {inventory?<a href={'/inventory?product_id='+p.id}><Clip value={p.name}/></a>:<Clip value={p.name}/>}
          <progress aria-label={p.name+'库存'} value={Number(p.stock)} max={maxima.get(p.unit)}/>
          <strong>{num(p.stock)} {p.unit}</strong></div>)}
      </section>
      {records&&<section><h2>最近流水 <a href="/transactions">全部记录 →</a></h2>
        {!recent.length&&<div className="empty">暂无记录</div>}
        {recent.map(t=><a className="recent" key={t.id} href={'/transactions?detail='+t.id}><Kind kind={t.type}/><Clip value={t.name+' '+t.spec}/><time>{t.date}</time><strong>{num(t.quantity)} {t.unit}</strong></a>)}
      </section>}
    </div>
  </>
}
export function Inventory({user}:UserProps){
  const summary=useData<Summary>('dashboard',user.permissions.includes('dashboard.read'))
  return <><div className="heading"><h1>库存台账</h1>{summary.data&&<p>全仓汇总 · 按单位统计</p>}</div>
    {summary.data&&<Metrics summary={summary.data}/>}
    {summary.isError&&retry(summary.error,summary.refetch)}
    <InventoryCards user={user}/>
  </>
}

type Mode='IN'|'OUT'
type Options={today:string,items:Pick<Sku,'id'|'product_id'|'product_name'|'specification'|'unit'|'current_stock'>[],parties:string[]}
function Registration({user,kind,close}:UserProps&{kind:Mode,close:()=>void}){
  const options=useData<Options>('transactions/options')
  const [date,setDate]=useState<string>()
  const [name,setName]=useState('')
  const [sku,setSku]=useState('')
  const [qty,setQty]=useState('')
  const items=options.data?.items??[]
  const products=[...new Set(items.map(s=>s.product_name))]
  function chooseProduct(value:string){
    setName(value)
    setSku('')
  }
  const matches=items.filter(s=>s.product_name===name)
  const selected=matches.find(s=>String(s.id)===sku)??(matches.length===1?matches[0]:undefined)
  const inbound=kind==='IN'
  const quantity=Number(qty)
  const valid=Number.isInteger(quantity)&&quantity>=1&&quantity<=1000000000
  const balance=selected&&valid?selected.current_stock+(inbound?quantity:-quantity):undefined
  const invalid=balance!==undefined&&(balance<0||!Number.isSafeInteger(balance))
  return <Editor user={user} title={inbound?'新增入库':'新增出库'} close={close} submit={inbound?'确认入库':'确认出库'}
    disabled={!selected||!valid||invalid||options.isError}
    prepare={f=>({path:'transactions',idempotent:true,body:{business_date:text(f,'date'),type:kind,sku_id:selected?.id,quantity,
      counterparty:text(f,'party'),handler_name:inbound?undefined:text(f,'handler'),remark:text(f,'remark')}})}>
    {options.isError?retry(options.error,options.refetch):!options.data?<p>正在加载规格…</p>:!items.length?<p>暂无启用的规格，请先在产品管理中添加并启用规格。</p>:<>
      {inbound?<input type="hidden" name="date" value={options.data.today}/>:
        <label>业务日期<input type="date" required name="date" max={options.data.today} value={date??options.data.today} onChange={e=>setDate(e.target.value)}/></label>}
      {inbound?<label>产品名称<select required value={name} onChange={e=>chooseProduct(e.target.value)}>
        <option value="">请选择产品</option>
        {products.map(v=><option key={v} value={v}>{v}</option>)}
      </select></label>:<>
        <label>产品名称<input required list="products" placeholder="搜索并选择产品" value={name} onChange={e=>chooseProduct(e.target.value)}/></label>
        <datalist id="products">{products.map(v=><option key={v} value={v}/>)}</datalist>
      </>}
      <label>规格型号<select required disabled={!matches.length} value={selected?.id??''} onChange={e=>setSku(e.target.value)}>
        <option value="">请选择规格</option>{matches.map(s=><option value={s.id} key={s.id}>{s.specification||'无规格'}</option>)}</select></label>
      <label>数量 {selected&&'（'+selected.unit+'）'}<input required type="number" min="1" max="1000000000" step="1" value={qty} onChange={e=>setQty(e.target.value)}/></label>
      {selected&&<div className="preview">当前库存 <b>{num(selected.current_stock)}</b> → 预计 <b key={balance}>{balance??'—'}</b> {selected.unit}<p>以提交时的库存为准</p></div>}
      {invalid&&<div role="alert">{inbound?'超出库存上限':'库存不足，可用 '+selected?.current_stock}</div>}
      <label>往来单位（选填）<input list="parties" name="party" autoComplete="off" placeholder="选择或手填，新单位自动建档" maxLength={200}/></label>
      <datalist id="parties">{options.data.parties.map(p=><option key={p} value={p}/>)}</datalist>
      {!inbound&&<Field label="经办人" name="handler" value={user.display_name}/>}
      <label>备注（选填）<textarea name="remark" maxLength={500}/></label>
    </>}
  </Editor>
}
type PartyChange={id:number,old_name:string,new_name:string,reason:string,actor_id:number,actor_name:string,created_at:string}
type TxDetail=Tx&{counterparty_changes:PartyChange[]}

function PartyEditor({user,entry,close}:UserProps&{entry:TxDetail,close:()=>void}){
  const options=useData<Options>('transactions/options')
  const [name,setName]=useState(entry.counterparty)
  return <Editor title="修改往来单位" user={user} close={close} disabled={name.trim()===entry.counterparty}
    prepare={f=>({path:'transactions/'+entry.id+'/counterparty',method:'PATCH',
      body:{counterparty:name.trim(),change_id:entry.counterparty_changes[0]?.id??0,reason:text(f,'reason')}})}>
    <strong>{entry.business_no} · {entry.product_name} / {entry.specification||'无规格'}</strong>
    <p>原往来单位　{entry.counterparty||'未填写'}</p>
    <label>新往来单位（选填）<input list="correction-parties" autoComplete="off" maxLength={200}
      placeholder="选择或手填，留空可清除" value={name} onChange={e=>setName(e.target.value)}/></label>
    <datalist id="correction-parties">{options.data?.parties.map(p=><option key={p} value={p}/>)}</datalist>
    {options.isError&&retry(options.error,options.refetch)}
    <Field label="修改原因（选填）" name="reason" optional max={500}/>
    <p>保存后会记录本次修改，新单位自动建档。库存数量保持不变。</p>
  </Editor>
}

function PartyHistory({changes}:{changes:PartyChange[]}){
  if(!changes.length)return null
  return <section aria-label="往来单位修改记录">
    <h3>往来单位修改记录（{changes.length}）</h3>
    <ol>{changes.map(c=><li key={c.id} className="mt-2 rounded-lg bg-[var(--subtle)] p-3">
      <p className="text-sm text-[var(--muted)]">{c.actor_name}（账号 ID {c.actor_id}） · <time dateTime={c.created_at}>{new Date(c.created_at).toLocaleString('zh-CN')}</time></p>
      <p>{c.old_name||'（未填写）'} → {c.new_name||'（未填写）'}</p>
      {c.reason&&<p>原因：{c.reason}</p>}
    </li>)}</ol>
  </section>
}

function Details({user,id,close}:UserProps&{id:number,close:()=>void}){
  const result=useData<TxDetail>('transactions/'+id)
  const [editing,edit]=useState<TxDetail>()
  const t=result.data
  const [reverse,set]=useState(false)
  if(editing)return <PartyEditor user={user} entry={editing} close={close}/>
  const active=t&&!t.reversed_by&&!t.reverses_id
  const canEdit=active&&user.permissions.includes(t.type==='IN'?'transaction.in':'transaction.out')
  const can=active&&user.permissions.includes('transaction.reverse')
  const effect=t?(t.type==='IN'?'减少':'增加')+num(t.quantity)+t.unit:''
  return <Editor title={reverse?'冲销登记':'流水详情'} user={user} close={close} danger submit="确认冲销"
    prepare={reverse&&can?f=>({path:'transactions/'+id+'/reverse',body:{reason:text(f,'reason')},idempotent:true,confirm:'冲销 '+t?.business_no+' 后库存将'+effect+'，确认继续？'}):undefined}>
    {result.isError?retry(result.error,result.refetch):!t?<p>正在读取流水…</p>:<>
      <h3>{t.business_no} · {t.business_date} <Kind kind={t.type}/></h3>
      <strong>{t.product_name} / {t.specification||'无规格'} · {num(t.quantity)} {t.unit}</strong>
      <p>登记后库存 {num(t.balance_after)} {t.unit}</p>
      <div className="flex flex-wrap items-center gap-2">
        <span>往来单位　{t.counterparty||'—'}</span>
        {canEdit&&!reverse&&<Button type="button" variant="secondary" onPress={()=>edit(t)}>修改往来单位</Button>}
      </div>
      <p>经办人　{t.handler_name||'—'}</p><p>备注　{t.remark||'—'}</p>
      {t.reverses_id&&<><p>冲销原因　{t.reversal_reason}</p><a href={'/transactions?detail='+t.reverses_id}>查看原流水 TX-{t.reverses_id}</a></>}
      {t.reversed_by&&<a href={'/transactions?detail='+t.reversed_by}>已冲销 · 查看 TX-{t.reversed_by}</a>}
      {!reverse&&<PartyHistory changes={t.counterparty_changes}/>}
      {can&&!reverse&&<Button type="button" variant="danger-soft" onPress={()=>set(true)}>冲销此笔</Button>}
      {reverse&&can&&<><p>冲销将追加今天的反向流水，库存将{effect}。</p><Field label="冲销原因" name="reason" max={500}/></>}
    </>}
  </Editor>
}
function SpecificationFilter({value,onChange}:{value:string,onChange:(id:string)=>void}){
  const options=useData<{items:Pick<Sku,'id'|'product_name'|'specification'>[]}>('transactions/specifications')
  const items=options.data?.items??[]
  const missing=value&&!items.some(s=>String(s.id)===value)
  return <>
    <select aria-label="按产品和规格筛选" style={{maxWidth:'min(100%, 20rem)'}}
      value={value} onChange={e=>onChange(e.target.value)}>
      <option value="">全部产品和规格</option>
      {missing&&<option value={value}>{options.isPending?'正在加载规格…':options.isError?'当前所选规格':'所选规格暂无流水'}</option>}
      {items.map(s=><option key={s.id} value={s.id}>{s.product_name} / {s.specification||'无规格'}</option>)}
    </select>
    {options.isError&&retry(options.error,options.refetch)}
  </>
}
const fixedColumns=new Set(['type','quantity','actions'])

function readHiddenColumns(key:string):string[]{
  try{
    const saved:unknown=JSON.parse(localStorage.getItem(key)??'[]')
    return Array.isArray(saved)?saved.filter((v):v is string=>typeof v==='string'&&!fixedColumns.has(v)):[]
  }catch{
    return []
  }
}

export function Transactions({user}:UserProps){
  return <TransactionList key={user.id} user={user}/>
}

function TransactionList({user}:UserProps){
  const storageKey='stockflow.transactions.hidden.'+user.id
  const [hidden,setHidden]=useState(()=>readHiddenColumns(storageKey))
  const columnDialog=useRef<HTMLDialogElement>(null)
  const [saveFailed,setSaveFailed]=useState(false)
  function changeColumns(next:string[]){
    setHidden(next)
    try{
      localStorage.setItem(storageKey,JSON.stringify(next))
      setSaveFailed(false)
    }catch{
      setSaveFailed(true)
    }
  }
  const filters=useFilters()
  const {params,update}=filters
  const query=new URLSearchParams(params)
  query.delete('detail')
  const result=useData<Page<Tx>>('transactions?'+query)
  const [kind,set]=useState<Mode>()
  const cols:Col<Tx>[]=[
    {key:'seq',title:'序号',numeric:true,render:(_,i)=>i},
    {key:'business_date',title:'日期',sort:true,render:t=>t.business_date},
    {key:'type',title:'业务类型',render:t=><><Kind kind={t.type}/> {t.reverses_id?'冲销':t.reversed_by?'已冲销':''}</>},
    {key:'product_name',title:'产品名称',sort:true,render:t=><Clip value={t.product_name}/>},
    {key:'specification',title:'规格型号',render:t=><Clip value={t.specification}/>},
    {key:'unit',title:'单位',render:t=>t.unit},
    {key:'quantity',title:'数量',numeric:true,sort:true,render:t=><strong>{num(t.quantity)}</strong>},
    {key:'counterparty',title:'往来单位',render:t=><Clip value={t.counterparty}/>},
    {key:'handler_name',title:'经办人',render:t=><Clip value={t.handler_name}/>},
    {key:'remark',title:'备注',render:t=><Clip value={t.remark}/>},
    {key:'actions',title:'操作',render:t=><button onClick={()=>update({detail:String(t.id),page:String(result.data?.page??1)})}>详情</button>}
  ]
  const visible=cols.filter(c=>!hidden.includes(c.key))
  return <><div className="heading"><h1>出入库登记</h1>
    {user.permissions.includes('transaction.out')&&<Button variant="secondary" onPress={()=>set('OUT')}>新增出库</Button>}
    {user.permissions.includes('transaction.in')&&<Button onPress={()=>set('IN')}>新增入库</Button>}</div>
    <dialog id="transaction-columns" className="editor" ref={columnDialog} aria-labelledby="column-title">
      <form method="dialog">
        <h2 id="column-title">显示字段</h2>
        <div className="fields">
          <p>勾选后立即生效。业务类型、数量和操作始终显示。</p>
          <div className="mt-3 grid grid-cols-2 gap-x-3">
            {cols.filter(c=>!fixedColumns.has(c.key)).map(c=><label className="check" key={c.key}>
              <input type="checkbox" checked={!hidden.includes(c.key)} onChange={e=>changeColumns(
                e.target.checked?hidden.filter(k=>k!==c.key):[...hidden,c.key]
              )}/>{c.title}
            </label>)}
          </div>
          {saveFailed&&<p role="status">浏览器未能保存字段设置，本次更改仅在当前页面有效。</p>}
        </div>
        <footer>
          <Button type="button" variant="ghost" isDisabled={!hidden.length&&!saveFailed} onPress={()=>changeColumns([])}>恢复默认</Button>
          <Button type="submit">完成</Button>
        </footer>
      </form>
    </dialog>
    <Grid label="出入库登记" result={result} cols={visible} filters={filters} toolbarEnd={
      <button type="button" title="显示字段" aria-label="显示字段" aria-haspopup="dialog"
        aria-controls="transaction-columns" onClick={()=>columnDialog.current?.showModal()}
        className="ml-auto inline-flex size-11 shrink-0 cursor-pointer items-center justify-center rounded-lg text-[var(--muted)] hover:bg-[var(--subtle)] md:size-9">
        <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinejoin="round">
          <path d="M10 2h4l.6 2.6 2.1 1.2 2.6-.8 2 3.5-2 1.8v3.4l2 1.8-2 3.5-2.6-.8-2.1 1.2L14 22h-4l-.6-2.6-2.1-1.2-2.6.8-2-3.5 2-1.8v-3.4l-2-1.8 2-3.5 2.6.8 2.1-1.2Z"/>
          <circle cx="12" cy="12" r="3.5"/>
        </svg>
      </button>
    } tools={<>
      <Search filters={filters}/>
      <SpecificationFilter value={params.get('sku_id')??''} onChange={sku_id=>update({sku_id})}/>
      {(['from','to'] as const).map((k,i)=><label key={k}>{i?'至':'从'} <input type="date" value={params.get(k)??''} onChange={e=>update({[k]:e.target.value})}/></label>)}
      <select aria-label="业务类型" value={params.get('type')??''} onChange={e=>update({type:e.target.value})}><option value="">全部类型</option><option value="IN">入库</option><option value="OUT">出库</option></select>
      <select aria-label="冲销状态" value={params.get('reversal_status')??''} onChange={e=>update({reversal_status:e.target.value})}>
        <option value="">全部冲销状态</option>
        <option value="unreversed">未冲销</option>
        <option value="reversed">已冲销原单</option>
        <option value="reversal">冲销流水</option>
      </select>
      {Object.entries({counterparty:'往来单位',handler_name:'经办人',quantity:'数量'}).map(([k,label])=><input key={k} aria-label={label} placeholder={label} type={k==='quantity'?'number':'text'} value={params.get(k)??''} onChange={e=>update({[k]:e.target.value})}/>)}
    </>}/>
    {kind&&<Registration kind={kind} user={user} close={()=>set(undefined)}/>}
    {params.has('detail')&&<Details key={params.get('detail')} user={user} id={Number(params.get('detail'))} close={()=>update({detail:'',page:params.get('page')??'1'})}/>}
  </>
}
