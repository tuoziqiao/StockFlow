import { Button, Input } from '@heroui/react'
import { useState } from 'react'
import { Editor,Field,retry,StateTag,text,useData,type UserProps } from '../components/business'

export type Template={id:number,specification:string,unit:string,is_active:boolean}
function useTemplates(){
  const result=useData<Template[]>('spec-templates')
  const [query,setQuery]=useState('')
  const rows=(result.data??[]).filter(t=>[t.specification,t.unit].some(v=>v.toLowerCase().includes(query.trim().toLowerCase())))
  const search=<Input type="search" aria-label="搜索规格或单位" placeholder="搜索规格或单位" value={query} onChange={e=>setQuery(e.target.value)}/>
  const status=result.isError?retry(result.error,result.refetch):result.isPending?<p>正在加载规格…</p>:null
  return {rows,search,status}
}

export function Specifications({user}:UserProps){
  const {rows,search,status}=useTemplates()
  const [edit,open]=useState<Template>()
  return <>
    <div className="heading"><h1>规格管理</h1><Button onPress={()=>open({id:0,specification:'',unit:'',is_active:true})}>新增规格</Button></div>
    <section className="panel">
      <div className="tools">{search}</div>
      <div className="scroll"><table aria-label="常用规格">
        <thead><tr><th>规格型号</th><th>单位</th><th>状态</th><th>操作</th></tr></thead>
        <tbody>{rows.map(t=><tr key={t.id}><td>{t.specification}</td><td>{t.unit}</td>
          <td><StateTag active={t.is_active}/></td><td className="actions"><button onClick={()=>open(t)}>编辑</button></td></tr>)}</tbody>
      </table></div>
      {status??(!rows.length&&<p>暂无匹配的规格</p>)}
      <div className="tools">新增产品时可批量选择启用的规格。编辑或停用不会影响已创建的产品。</div>
    </section>
    {edit&&<Editor user={user} close={()=>open(undefined)} title={edit.id?'编辑常用规格':'新增常用规格'}
      prepare={f=>({path:edit.id?'spec-templates/'+edit.id:'spec-templates',method:edit.id?'PATCH':'POST',
        body:{specification:text(f,'spec'),unit:text(f,'unit'),is_active:f.has('active')}})}>
      <Field label="规格型号" name="spec" value={edit.specification}/>
      <Field label="单位" name="unit" value={edit.unit} max={20}/>
      <label className="check"><input type="checkbox" name="active" defaultChecked={edit.is_active}/>启用规格</label>
    </Editor>}
  </>
}

export function TemplatePicker({selected,onSelect,existing}:{existing?:Set<string>,selected:Template[],onSelect:(items:Template[])=>void}){
  const {rows,search,status}=useTemplates()
  const active=rows.filter(t=>t.is_active&&!existing?.has(t.specification))
  const chosen=new Map(selected.map(t=>[t.specification,t]))
  const duplicate=new Set(active.map(t=>t.specification)).size!==active.length
  return <>
    <strong>{existing?"添加常用规格":"常用规格（选填）"} · 已选 {selected.length} 项</strong>
    {search}
    <div className="tools">
      <Button type="button" variant="ghost" isDisabled={duplicate||!active.length} onPress={()=>{
        for(const t of active)if(!chosen.has(t.specification))chosen.set(t.specification,t)
        onSelect([...chosen.values()])
      }}>全选当前结果</Button>
      <Button type="button" variant="ghost" isDisabled={!selected.length} onPress={()=>onSelect([])}>清空已选</Button>
    </div>
    {duplicate&&<p>同名规格只能选一个单位，请逐项选择或按单位筛选。</p>}
    <div style={{maxHeight:'30vh',overflowY:'auto'}}>
      {status??(active.length?active.map(t=><label key={t.id} className="check">
        <input type="checkbox" checked={chosen.get(t.specification)?.id===t.id} onChange={e=>{
          if(e.target.checked)chosen.set(t.specification,t)
          else chosen.delete(t.specification)
          onSelect([...chosen.values()])
        }}/>{t.specification} · {t.unit}
      </label>):<p>暂无其他匹配的常用规格。</p>)}
    </div>
    <p>新增规格的期初库存为 0，可在产品列表中单独「设置期初」。</p>
  </>
}
