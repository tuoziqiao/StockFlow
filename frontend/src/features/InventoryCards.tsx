import { Button } from '@heroui/react'
import { Search,StateTag,num,retry,useData,useFilters,type Page,type UserProps } from '../components/business'
import type { Sku } from './Warehouse'

const fields=[
  ['opening_stock','库存初值'],['total_in','累计入库'],['total_out','累计出库'],['current_stock','当前库存']
] as const
type Amounts=Record<typeof fields[number][0],bigint|number>
const format=(value:number|bigint)=>num(value.toString())

function Figures({values}:{values:Amounts}){
  return <dl className="stock-figures">{fields.slice(0,3).map(([key,label])=>
    <div key={key}><dt>{label}</dt><dd>{format(values[key])}</dd></div>
  )}</dl>
}

function ProductCard({rows,records}:{rows:Sku[],records:boolean}){
  const product=rows[0]
  const totals=new Map<string,Record<keyof Amounts,bigint>>()
  for(const row of rows){
    const sums=totals.get(row.unit)??{opening_stock:0n,total_in:0n,total_out:0n,current_stock:0n}
    for(const [k] of fields)sums[k]+=BigInt(row[k])
    totals.set(row.unit,sums)
  }
  const disabled=rows.filter(r=>!r.is_active).length
  return <article className="stock-card">
    <header><h2>{product.product_name}</h2><small>{rows.length} 个规格{disabled>0&&' · '+disabled+' 停用'}</small></header>
    {[...totals].map(([unit,sums])=><div className="stock-unit" key={unit}>
      <div className="stock-now"><span>当前库存</span><strong>{format(sums.current_stock)}</strong>{unit}</div>
      <Figures values={sums}/>
    </div>)}
    <details>
      <summary>规格明细 · {rows.length}</summary>
      {rows.map(r=><div key={r.id} className="stock-detail">
        <div><b>{r.specification||'无规格'}</b><StateTag active={r.is_active}/>
          {records&&<a href={'/transactions?sku_id='+r.id}>查看流水 →</a>}</div>
        <p>当前库存 <b>{num(r.current_stock)} {r.unit}</b></p>
        <Figures values={r}/>
        {r.remark&&<p className="muted">备注 · {r.remark}</p>}
      </div>)}
    </details>
  </article>
}

export function InventoryCards({user}:UserProps){
  const filters=useFilters()
  const {params,update,clear}=filters
  const query=new URLSearchParams(params)
  query.set('by_product','true')
  if(!query.has('page_size'))query.set('page_size','12')
  const result=useData<Page<Sku>>('inventory?'+query)
  const {items=[],page=1,total=0,page_size:size=12}=result.data??{}
  const groups=new Map<number,Sku[]>()
  for(const row of items){
    const group=groups.get(row.product_id)
    if(group)group.push(row)
    else groups.set(row.product_id,[row])
  }
  const sort=params.get('sort')??'product_name'
  const desc=params.get('order')==='desc'
  const filtered=['q','specification','is_active','sku_id','product_id'].some(k=>params.has(k))
  return <div role="region" aria-label="库存台账" aria-busy={result.isFetching}>
    <section className="panel tools">
      <Search filters={filters}/>
      <input placeholder="精确规格" aria-label="规格型号" value={params.get('specification')??''} onChange={e=>update({specification:e.target.value})}/>
      <select aria-label="状态" value={params.get('is_active')??''} onChange={e=>update({is_active:e.target.value})}>
        <option value="">全部状态</option><option value="true">启用</option><option value="false">停用</option>
      </select>
      <select aria-label="排序字段" value={sort} onChange={e=>update({sort:e.target.value})}>
        <option value="product_name">产品名称</option><option value="specification">明细 · 规格型号</option>
        {fields.map(([key,label])=><option key={key} value={key}>明细 · {label}</option>)}
      </select>
      <Button variant="ghost" onPress={()=>update({order:desc?'asc':'desc'})}>{desc?'降序 ↓':'升序 ↑'}</Button>
      {params.has('product_id')&&<span>产品 #{params.get('product_id')}</span>}
      <Button variant="ghost" onPress={clear}>重置</Button>
    </section>
    {result.isError?retry(result.error,result.refetch):result.isPending?<p role="status" className="empty">正在加载库存…</p>:<>
      <div className="stock-count" aria-live="polite">共 {total} 款产品 · {filtered?'卡片仅汇总符合筛选条件的规格':'按单位分别汇总'}</div>
      {!items.length?<div className="empty">暂无记录 {filtered?<Button variant="ghost" onPress={clear}>清除筛选</Button>:
        user.permissions.includes('product.manage')&&<a href="/products">添加产品</a>}</div>:
        <div className="stock-cards">{[...groups].map(([id,rows])=>
          <ProductCard key={id} rows={rows} records={user.permissions.includes('transaction.read')}/>
        )}</div>}
      <footer className="tools">
        <select className="mr-auto" aria-label="每页产品数" value={size} onChange={e=>update({page_size:e.target.value})}>
          {[...new Set([12,24,48,size])].map(n=><option key={n} value={n}>{n} 款 / 页</option>)}
        </select>
        <Button variant="ghost" isDisabled={page<=1} onPress={()=>update({page:String(page-1)})}>上一页</Button>
        {page} / {Math.max(1,Math.ceil(total/size))}
        <Button variant="ghost" isDisabled={page*size>=total} onPress={()=>update({page:String(page+1)})}>下一页</Button>
      </footer>
    </>}
  </div>
}
