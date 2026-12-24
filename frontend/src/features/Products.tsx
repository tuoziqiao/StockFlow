import { Button } from '@heroui/react'
import { useState } from 'react'
import { Editor,Field,Grid,retry,Search,StateTag,text,useData,useFilters,type Col,type Page,type UserProps } from '../components/business'
import {Clip,type Sku} from './Warehouse'

type Product={id:number,name:string,is_active:boolean}
type Edit={type:'product',product?:Product}|{type:'sku',product:Product,sku?:Sku}|{type:'opening',sku:Sku}

function ProductEditor({edit,user,close}:UserProps&{edit:Edit,close:()=>void}){
  const balance=useData<Sku>('inventory/'+(edit.type==='opening'?edit.sku.id:''),edit.type==='opening'&&user.permissions.includes('inventory.read'))
  const common={user,close}
  if(edit.type==='product'){
    const p=edit.product
    return <Editor {...common} title={p?'编辑产品':'新增产品'} prepare={f=>({
      path:p?'products/'+p.id:'products',method:p?'PATCH':'POST',
      body:{name:text(f,'name'),is_active:p?f.has('active'):undefined},
      confirm:p?.is_active&&!f.has('active')?'确认停用该产品？':undefined
    })}>
      <Field name="name" label="产品名称" value={p?.name}/>
      {p&&<><label className="check"><input type="checkbox" name="active" defaultChecked={p.is_active}/>启用产品</label>
        <p>已有流水的产品不能更名。停用前请先清空库存并停用全部规格。</p></>}
    </Editor>
  }
  const s=edit.sku
  if(edit.type==='opening')return <Editor {...common} title="设置期初" disabled={balance.isFetching||balance.isError} prepare={f=>({
    path:'skus/'+edit.sku.id+'/opening',method:'PUT',body:{opening_stock:Number(text(f,'qty'))},confirm:'确认将期初和当前库存设置为 '+text(f,'qty')+'？'
  })}><strong>{edit.sku.product_name} · {edit.sku.specification||'无规格'}</strong>
    {balance.isError&&retry(balance.error,balance.refetch)}
    <label>期初库存（{edit.sku.unit}）<input name="qty" type="number" required min={0} max={Number.MAX_SAFE_INTEGER} key={balance.data?.id??0} disabled={balance.isFetching} defaultValue={balance.data?.opening_stock}/></label>
    <p>登记第一笔流水后将锁定期初。</p>
  </Editor>
  return <Editor {...common} title={s?'编辑规格':'新增规格'} prepare={f=>({
    path:s?'skus/'+s.id:'products/'+edit.product.id+'/skus',method:s?'PATCH':'POST',
    body:{specification:s?.locked?undefined:text(f,'spec'),unit:s?.locked?undefined:text(f,'unit'),remark:text(f,'note'),
      opening_stock:f.has('opening')?Number(text(f,'opening')):undefined,is_active:s?f.has('active'):undefined},
    confirm:s?.is_active&&!f.has('active')?'确认停用该规格？':undefined
  })}>
    <strong>{edit.product.name}</strong>
    {s?.locked?<p>{s.specification||'无规格'} · {s.unit}（已有流水，身份字段已锁定）</p>:<>
      <Field name="spec" label="规格型号（选填）" value={s?.specification} optional/>
      <Field name="unit" label="单位" value={s?.unit} max={20}/></>}
    {!s&&user.permissions.includes('inventory.opening')&&<label>期初库存<input type="number" name="opening" defaultValue={0} min={0} max={Number.MAX_SAFE_INTEGER}/></label>}
    <Field name="note" label="备注（选填）" optional value={s?.remark} max={500}/>
    {s&&<label className="check"><input type="checkbox" name="active" defaultChecked={s.is_active}/>启用规格</label>}
  </Editor>
}

function Specifications({product,user,open,filters}:UserProps&{filters:ReturnType<typeof useFilters>,product:Product,open:(edit:Edit)=>void}){
  const result=useData<Page<Sku>>('products/'+product.id+'/skus?'+filters.params)
  const manage=user.permissions.includes('product.manage')
  const opening=user.permissions.includes('inventory.opening')
  const cols:Col<Sku>[]=[
    {key:'specification',title:'规格型号',sort:true,render:s=><Clip value={s.specification}/>},
    {key:'unit',title:'单位',render:s=>s.unit},
    {key:'remark',title:'备注',render:s=><Clip value={s.remark}/>},
    {key:'is_active',title:'状态',render:s=><StateTag active={s.is_active}/>},
    {key:'locked',title:'期初',render:s=>s.locked?'已有流水 · 已锁定':!s.is_active?'停用中':opening?<button onClick={()=>open({type:'opening',sku:s})}>设置期初</button>:'未锁定'},
  ]
  if(manage)cols.push({key:'actions',title:'操作',render:s=><button onClick={()=>open({type:'sku',sku:s,product})}>编辑</button>})
  return <><div className="heading"><h1>{product.name} · 规格管理</h1><a href="/products">返回产品</a>
    {manage&&product.is_active&&<Button onPress={()=>open({type:'sku',product})}>新增规格</Button>}</div>
    <Grid label="规格列表" result={result} filters={filters} cols={cols}/>
  </>
}

export function Products({user}:UserProps){
  const filters=useFilters()
  const [edit,open]=useState<Edit>()
  const productId=filters.params.get('product_id')
  const result=useData<Page<Product>>('products?'+(productId?'product_id='+encodeURIComponent(productId):filters.params))
  const manage=user.permissions.includes('product.manage')
  const cols:Col<Product>[]=[
    {key:'name',title:'产品名称',sort:true,render:p=><a href={'/products?product_id='+p.id}><Clip value={p.name}/></a>},
    {key:'is_active',title:'状态',render:p=><StateTag active={p.is_active}/>},
    {key:'actions',title:'操作',render:p=><><a href={'/products?product_id='+p.id}>管理规格</a>
      {manage&&<button onClick={()=>open({type:'product',product:p})}>编辑</button>}</>}
  ]
  const current=result.data?.items[0]
  return <>
    {productId&&current?<Specifications filters={{...filters,clear:()=>filters.update({product_id:current.id.toString()},true)}} user={user} product={current} open={open}/>:<>
      <div className="heading"><h1>产品管理</h1>{manage&&<Button onPress={()=>open({type:'product'})}>新增产品</Button>}</div>
      <Grid label="产品管理" cols={cols} result={result} filters={filters} tools={<Search filters={filters} placeholder="搜索产品名称"/>}/>
    </>}
    {edit&&<ProductEditor edit={edit} user={user} close={()=>open(undefined)}/>}
  </>
}
