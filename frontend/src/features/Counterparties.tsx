import { Button, Input } from '@heroui/react'
import { useState } from 'react'
import { Editor,Field,retry,StateTag,text,useData,type UserProps } from '../components/business'
import { Clip } from './Warehouse'

type Counterparty={id:number,name:string,is_active:boolean}

export function Counterparties({user}:UserProps){
  const result=useData<Counterparty[]>('counterparties')
  const [query,setQuery]=useState('')
  const [edit,open]=useState<Counterparty>()
  const keyword=query.trim().toLowerCase()
  const rows=(result.data??[]).filter(row=>row.name.toLowerCase().includes(keyword))
  return <>
    <div className="heading">
      <h1>往来单位</h1>
      <Button onPress={()=>open({id:0,name:'',is_active:true})}>新增往来单位</Button>
    </div>
    <section className="panel">
      <div className="tools">
        <Input type="search" aria-label="搜索往来单位" placeholder="搜索往来单位" value={query} onChange={e=>setQuery(e.target.value)}/>
      </div>
      <div className="scroll"><table aria-label="往来单位">
        <thead><tr><th>单位名称</th><th>状态</th><th>操作</th></tr></thead>
        <tbody>{rows.map(row=><tr key={row.id}>
          <td><Clip value={row.name}/></td>
          <td><StateTag active={row.is_active}/></td>
          <td className="actions"><button onClick={()=>open(row)}>编辑</button></td>
        </tr>)}</tbody>
      </table></div>
      {result.isError?retry(result.error,result.refetch):result.isPending?<p>正在加载往来单位…</p>:
        !rows.length&&<p>{keyword?'没有匹配的往来单位':'暂无往来单位，可新增常用供应商或客户。'}</p>}
      <div className="tools">出入库登记时可选择启用的单位，也可手动填写。登记成功后，新单位将自动加入列表。</div>
    </section>
    {edit&&<Editor user={user} close={()=>open(undefined)} title={edit.id?'编辑往来单位':'新增往来单位'}
      prepare={f=>({path:edit.id?'counterparties/'+edit.id:'counterparties',method:edit.id?'PATCH':'POST',
        body:{name:text(f,'name'),is_active:f.has('active')}})}>
      <Field label="单位名称" name="name" value={edit.name} max={200}/>
      <label className="check"><input type="checkbox" name="active" defaultChecked={edit.is_active}/>启用单位</label>
      {!!edit.id&&<p>改名或停用后，原名称将不再推荐，历史流水保持不变。</p>}
    </Editor>}
  </>
}
