import { useQuery } from '@tanstack/react-query'
import { api } from '../lib/api'
import { TemplatePicker,type Template } from './Specifications'
import { Button } from '@heroui/react'
import { useState } from 'react'
import { Editor,Field,Grid,retry,Search,StateTag,text,useData,useFilters,type Col,type Page,type UserProps } from '../components/business'
import {Clip,type Sku} from './Warehouse'

type Product={id:number,name:string,is_active:boolean}
type Edit={type:'product',product?:Product}|{type:'sku',product:Product,sku?:Sku}
const openingTitle='设置库存初值'

function ProductEditor({edit,user,close}:UserProps&{edit:Edit,close:()=>void}){
  const [templates,setTemplates]=useState<Template[]>([])
  const common={user,close}
  if(edit.type==='product'){
    const p=edit.product
    return <Editor {...common} title={p?'编辑产品':'新增产品'} prepare={f=>({
      path:p?'products/'+p.id:'products',method:p?'PATCH':'POST',
      body:{name:text(f,'name'),templates:p?undefined:templates,is_active:p?f.has('active'):undefined},
      confirm:p?.is_active&&!f.has('active')?'确认停用该产品？':undefined
    })}>
      <Field name="name" label="产品名称" value={p?.name}/>
      {!p&&<TemplatePicker selected={templates} onSelect={setTemplates}/>}
      {p&&<><label className="check"><input type="checkbox" name="active" defaultChecked={p.is_active}/>启用产品</label>
        <p>已有流水的产品不能更名。停用前请先清空库存并停用全部规格。</p></>}
    </Editor>
  }
  const s=edit.sku
  return <Editor {...common} title={s?'编辑规格':'新增规格'} prepare={f=>({
    path:s?'skus/'+s.id:'products/'+edit.product.id+'/skus',method:s?'PATCH':'POST',
    body:{specification:s?.locked?undefined:text(f,'spec'),unit:s?.locked?undefined:text(f,'unit'),remark:text(f,'note'),
      is_active:s?f.has('active'):undefined},
    confirm:s?.is_active&&!f.has('active')?'确认停用该规格？':undefined
  })}>
    <strong>{edit.product.name}</strong>
    {s?.locked?<p>{s.specification||'无规格'} · {s.unit}（已有流水，身份字段已锁定）</p>:<>
      <Field name="spec" label="规格型号（选填）" value={s?.specification} optional/>
      <Field name="unit" label="单位" value={s?.unit} max={20}/></>}
    <Field name="note" label="备注（选填）" optional value={s?.remark} max={500}/>
    {s&&<label className="check"><input type="checkbox" name="active" defaultChecked={s.is_active}/>启用规格</label>}
  </Editor>
}


type Panel={product:Product,opening:boolean}
type OpeningSku=Pick<Sku,'id'|'specification'|'unit'|'is_active'|'locked'|'opening_stock'>
type Change=Pick<Sku,'id'|'specification'|'unit'|'is_active'>

function OpeningPanel({product,user,close}:UserProps&{product:Product,close:()=>void}){
  const path='products/'+product.id+'/opening'
  const result=useData<OpeningSku[]>(path)
  const [drafts,setDrafts]=useState<Record<number,string>>({})
  const rows=result.data??[]
  const changes=rows.flatMap(row=>{
    const draft=drafts[row.id]
    if(draft===undefined||draft===''||Number(draft)===row.opening_stock)return []
    return [{sku_id:row.id,opening_stock:Number(draft)}]
  })

  return <Editor user={user} close={close} title={openingTitle}
    disabled={!changes.length||result.isFetching||result.isError}
    prepare={()=>({
      path,method:'PUT',body:{changes},
      confirm:'确认将 '+changes.length+' 项规格的库存初值和当前库存更新为输入值？'
    })}>
    <strong>{product.name}</strong>
    {result.isError?retry(result.error,result.refetch):result.isPending?<p>正在加载规格…</p>:
      !rows.length?<p>该产品暂无规格</p>:<>
        {rows.map(row=>{
          const label=(row.specification||'无规格')+' · '+row.unit
          const status=!row.is_active?'已停用':row.locked?'已有流水 · 已锁定':null
          return <label className="opening-row" key={row.id}>
            <span>{label}{status&&<small>{status}</small>}</span>
            <input type="number" min={0} max={Number.MAX_SAFE_INTEGER} step={1} required
              disabled={status!==null}
              value={drafts[row.id]??row.opening_stock}
              onChange={event=>{
                const value=event.target.value
                setDrafts(previous=>{
                  const next={...previous}
                  if(value!==''&&Number(value)===row.opening_stock)delete next[row.id]
                  else next[row.id]=value
                  return next
                })
              }}/>
          </label>
        })}
        <p>登记第一笔流水后，库存初值将锁定。</p>
      </>}
  </Editor>
}

async function loadSkus(id:number){
  const rows:Sku[]=[]
  for(let page=1;;page++){
    const result=await api<Page<Sku>>('products/'+id+'/skus?page_size=100&page='+page)
    rows.push(...result.items)
    if(!result.items.length||rows.length>=result.total)return rows
  }
}

function ProductPanel({product,user,close}:UserProps&{product:Product,close:()=>void}){
  const [edit,open]=useState<Edit>()
  const [templates,select]=useState<Template[]>([])
  const [changes,update]=useState<Change[]>([])
  const result=useQuery({queryKey:['private','product-skus',product.id],queryFn:()=>loadSkus(product.id)})
  const rows=result.data??[]
  const manage=user.permissions.includes('product.manage')
  const dirty=changes.length>0||templates.length>0
  const disabled=changes.filter(c=>!c.is_active).length
  const existing=new Set(rows.map(s=>s.specification))
  return <>
    <Editor user={user} close={close} title={manage?'管理规格':'查看规格'}
      disabled={!dirty||result.isError||result.isFetching||templates.some(t=>existing.has(t.specification))}
      prepare={manage?()=>({
        path:'products/'+product.id+'/skus',method:'PATCH',body:{templates,changes},
        confirm:disabled?'确认停用 '+disabled+' 项规格？已有流水将保留。':undefined
      }):undefined}>
      <strong>{product.name}</strong>
      {result.isError?retry(result.error,result.refetch):result.isPending?<p>正在加载规格…</p>:<>
        {manage&&<p>勾选启用，取消勾选停用。库存不为零的规格无法停用。</p>}
        <div style={{maxHeight:'24vh',overflowY:'auto'}}>
          {!rows.length&&<p>该产品暂无规格</p>}
          {rows.map(s=>{
            const checked=changes.find(c=>c.id===s.id)?.is_active??s.is_active
            const label=(s.specification||'无规格')+' · '+s.unit
            return <div className="tools" key={s.id}>
              {manage?<label className="check"><input type="checkbox" checked={checked} disabled={!product.is_active}
                onChange={e=>{
                  const next=changes.filter(c=>c.id!==s.id)
                  if(e.target.checked!==s.is_active)next.push({id:s.id,specification:s.specification,unit:s.unit,is_active:e.target.checked})
                  update(next)
                }}/>{label}</label>:<span>{label}</span>}
              {manage?<Button type="button" variant="ghost" isDisabled={dirty} onPress={()=>open({type:'sku',product,sku:s})}>编辑</Button>:<StateTag active={s.is_active}/>}
              {s.remark&&<small>{s.remark}</small>}
            </div>
          })}
        </div>
        {manage&&product.is_active&&<>
          {dirty?<small>请先保存勾选变更，再单独编辑或手动新增规格。</small>:
            <Button type="button" variant="ghost" onPress={()=>open({type:'sku',product})}>手动新增规格</Button>}
          <TemplatePicker existing={existing} selected={templates} onSelect={select}/>
          {templates.some(t=>existing.has(t.specification))&&<p role="alert">所选规格已存在，请清空已选后重新选择。</p>}
        </>}
      </>}
    </Editor>
    {edit&&<ProductEditor edit={edit} user={user} close={()=>open(undefined)}/>}
  </>
}

export function Products({user}:UserProps){
  const filters=useFilters()
  const [edit,open]=useState<Edit>()
  const [panel,show]=useState<Panel>()
  const result=useData<Page<Product>>('products?'+filters.params)
  const manage=user.permissions.includes('product.manage')
  const opening=user.permissions.includes('inventory.opening')
  const cols:Col<Product>[]=[
    {key:'name',title:'产品名称',sort:true,render:p=><button onClick={()=>show({product:p,opening:false})}><Clip value={p.name}/></button>},
    {key:'is_active',title:'状态',render:p=><StateTag active={p.is_active}/>},
    {key:'actions',title:'操作',render:p=><>
      <button onClick={()=>show({product:p,opening:false})}>{manage?'管理规格':'查看规格'}</button>
      {opening&&p.is_active&&<button onClick={()=>show({product:p,opening:true})}>{openingTitle}</button>}
      {manage&&<button onClick={()=>open({type:'product',product:p})}>编辑</button>}</>}
  ]
  return <>
    <div className="heading"><h1>产品管理</h1>{manage&&<Button onPress={()=>open({type:'product'})}>新增产品</Button>}</div>
    <Grid label="产品管理" cols={cols} result={result} filters={filters} tools={<Search filters={filters} placeholder="搜索产品名称"/>}/>
    {panel&&(panel.opening?
      <OpeningPanel product={panel.product} user={user} close={()=>show(undefined)}/>:
      <ProductPanel product={panel.product} user={user} close={()=>show(undefined)}/>)}
    {edit&&<ProductEditor edit={edit} user={user} close={()=>open(undefined)}/>}
  </>
}
