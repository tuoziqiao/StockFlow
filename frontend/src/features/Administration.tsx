import { Button } from '@heroui/react'
import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { api } from '../lib/api'
import { Editor,Field,Grid,StateTag,retry,text,useData,useFilters,type Col,type Page,type UserProps } from '../components/business'
import { Clip } from './Warehouse'

type Role={id:number,name:string,code:string,is_builtin:boolean,permissions:string[]}
type Account={id:number,username:string,display_name:string,role_ids:number[],is_active:boolean,last_login_at:string|null}
type Permission=[string,string]
function useRoles(){
  return useQuery({queryKey:['private','role-options'],queryFn:async()=>{
    const roles:Role[]=[]
    for(let page=1;;page++){
      const r=await api<Page<Role>>('roles?page_size=100&page='+page)
      roles.push(...r.items)
      if(roles.length>=r.total||!r.items.length)return roles
    }
  }})
}
const labels={create:'新增账号',edit:'编辑账号',assign:'分配角色',reset:'重置密码',revoke:'强制注销'}
type Action={kind:'create'}|{kind:Exclude<keyof typeof labels,'create'>,row:Account}
function UserForm({user,action,close,roles}:UserProps&{action:Action,close:()=>void,roles:Role[]}){
  const {kind}=action
  const row=action.kind==='create'?undefined:action.row
  const base='users/'+row?.id
  const title=labels[kind]
  return <Editor title={title} user={user} close={close} danger={kind==='reset'||kind==='revoke'}
    submit={kind==='revoke'?'确认注销':title} prepare={f=>{
      const role_ids=f.getAll('role').map(Number)
      const elevated=roles.some(r=>role_ids.includes(r.id)&&r.permissions.includes('role.manage'))
      const warning=elevated?'所选角色有角色管理权限，请确认授权对象可信。':''
      const password=String(f.get('password')??'')
      const display_name=text(f,'display_name')
      switch(kind){
        case 'create':return {path:'users',body:{username:text(f,'username'),display_name,password,role_ids},confirm:warning+'确认创建账号？'}
        case 'edit':return {path:base,method:'PATCH',body:{display_name,is_active:f.has('active')},confirm:'保存将注销该账号的现有会话。确认继续？'}
        case 'assign':return {path:base+'/roles',method:'PUT',body:{role_ids},confirm:warning+'确认替换该账号的全部角色并注销现有会话？'}
        case 'reset':return {path:base+'/reset-password',body:{password},confirm:'确认重置密码并注销该账号的全部会话？'}
        case 'revoke':return {path:base+'/revoke-sessions',body:{},confirm:'确认强制注销 '+row?.username+'？'}
      }
    }}>
    {row&&<strong>{row.display_name} · {row.username}</strong>}
    {kind==='create'&&<label>登录账号<input name="username" required pattern="[a-zA-Z0-9_.\-]{3,64}" placeholder="3–64 位字母、数字、点、短横线或下划线"/></label>}
    {(kind==='edit'||kind==='create')&&<Field label="展示名" name="display_name" value={row?.display_name}/>}
    {kind==='edit'&&<label className="check"><input type="checkbox" name="active" defaultChecked={row?.is_active}/>启用账号</label>}
    {(kind==='reset'||kind==='create')&&<label>临时密码<input type="password" autoComplete="new-password" required minLength={6} maxLength={128} name="password"/><p>至少 6 个字符，登录后须立即修改。</p></label>}
    {(kind==='assign'||kind==='create')&&<><p>可选多个角色，权限取并集。未分配角色时仅能维护个人账号。</p>
      {roles.map(r=><label key={r.id} className="check"><input type="checkbox" name="role" value={r.id} defaultChecked={row?.role_ids.includes(r.id)}
        disabled={!user.is_admin&&(r.code==='ADMIN'||r.permissions.some(p=>!user.permissions.includes(p)))}/>{r.name}</label>)}</>}
    {kind==='revoke'&&<p>该账号在所有设备上的登录状态都会立即失效。</p>}
  </Editor>
}

export function Users({user}:UserProps){
  const filters=useFilters()
  const result=useData<Page<Account>>('users?'+filters.params)
  const roles=useRoles()
  const [action,set]=useState<Action>()
  if(roles.isError)return retry(roles.error,roles.refetch)
  if(!roles.data)return <p role="status">正在加载角色…</p>
  const choices=roles.data
  const cols:Col<Account>[]=[
    {key:'username',title:'账号',render:r=><Clip value={r.username}/>},
    {key:'display_name',title:'展示名',render:r=><Clip value={r.display_name}/>},
    {key:'roles',title:'角色',render:r=><Clip value={choices.filter(c=>r.role_ids.includes(c.id)).map(c=>c.name).join('、')}/>},
    {key:'active',title:'状态',render:r=><StateTag active={r.is_active}/>},
    {key:'last',title:'最近登录',render:r=>r.last_login_at?new Date(r.last_login_at).toLocaleString('zh-CN',{timeZone:'Asia/Shanghai'}):'从未登录'},
    {key:'actions',title:'操作',render:row=>!user.is_admin&&(user.id===row.id||choices.some(c=>row.role_ids.includes(c.id)&&(c.code==='ADMIN'||c.permissions.some(p=>!user.permissions.includes(p)))))?'只读':<>
      <button onClick={()=>set({kind:'edit',row})}>编辑</button>
      <button onClick={()=>set({kind:'assign',row})}>分配角色</button>
      {row.id!==user.id&&<button onClick={()=>set({kind:'reset',row})}>重置密码</button>}
      <button className="danger" onClick={()=>set({kind:'revoke',row})}>强制注销</button>
    </>}
  ]
  return <><div className="heading"><h1>账号管理</h1><Button onPress={()=>set({kind:'create'})}>新增账号</Button></div>
    <Grid label="账号管理" cols={cols} filters={filters} result={result}/>
    {action&&<UserForm user={user} action={action} roles={choices} close={()=>set(undefined)}/>}
  </>
}
function Matrix({permissions,role,readonly=false}:{permissions:Permission[],role?:Role,readonly?:boolean}){
  const groups=[['仓库业务','dashboard inventory transaction product counterparty import'],['系统管理','user role audit backup settings']]
  return <div className="matrix">{groups.map(([title,domains])=><fieldset key={title}><legend>{title}</legend>
    {permissions.filter(([code])=>domains.split(' ').includes(code.split('.')[0])).map(([code,name])=>
      <label className="check" key={code}><input type="checkbox" name="permission" value={code} disabled={readonly||(role?.code==='ADMIN'&&code==='role.manage')} defaultChecked={role?.permissions.includes(code)}/>{code==='inventory.opening'?'设置库存初值':name}<small>{code}</small></label>)}
  </fieldset>)}</div>
}
export function Roles({user}:UserProps){
  const roles=useRoles()
  const permissions=useData<Permission[]>('permissions')
  const [id,select]=useState<number>()
  const [mode,set]=useState<'create'|'edit'|'remove'>()
  if(roles.isError)return retry(roles.error,roles.refetch)
  if(permissions.isError)return retry(permissions.error,permissions.refetch)
  if(!roles.data||!permissions.data)return <p role="status">正在读取权限…</p>
  const r=roles.data.find(r=>r.id===id)??roles.data[0]
  if(!r)return <p>暂无角色</p>
  const editingPreset=mode==='edit'&&r.is_builtin
  return <><div className="heading"><h1>角色权限</h1>{user.is_admin&&<Button onPress={()=>set('create')}>新增角色</Button>}</div>
    <section className="role-layout"><div className="role-list">{roles.data.map(role=>
      <button key={role.id} aria-pressed={role.id===r.id} onClick={()=>select(role.id)}>{role.name}</button>)}</div>
      <div className="p-5"><div className="heading"><h2>{r.name}</h2>{user.is_admin&&<>
        <Button variant="secondary" onPress={()=>set('edit')}>编辑权限</Button>
        {!r.is_builtin&&<Button variant="danger-soft" onPress={()=>set('remove')}>删除角色</Button>}</>}</div>
        <p>{r.is_builtin&&'系统预置角色，不可改名或删除。'}修改权限后，关联账号需要重新登录。</p>
        <Matrix key={JSON.stringify(r)} role={r} permissions={permissions.data} readonly/>
      </div>
    </section>
    {mode&&<Editor user={user} close={()=>set(undefined)} title={mode==='create'?'新增角色':mode==='edit'?'编辑权限':'删除角色'}
      danger={mode==='remove'} submit={mode==='remove'?'确认删除':'保存角色'}
      after={value=>select(mode==='remove'?undefined:value)}
      prepare={f=>{
        const codes=f.getAll('permission').map(String)
        if(editingPreset&&r.code==='ADMIN')codes.push('role.manage')
        if(mode==='remove')return {method:'DELETE',path:'roles/'+r.id,body:{},confirm:'确认删除角色“'+r.name+'”？'}
        return {path:mode==='create'?'roles':'roles/'+r.id,method:mode==='create'?'POST':'PATCH',
          body:{name:editingPreset?r.name:text(f,'name'),permissions:codes},confirm:editingPreset&&r.code==='ADMIN'?'修改管理员权限将使所有管理员重新登录，包括当前账号。确认保存？':(codes.includes('role.manage')?'包含角色管理权限，仅授予可信账号。':'')+'确认保存角色和权限？'}
      }}>
      {mode==='remove'?<p>将删除“{r.name}”。仍有关联账号的角色无法删除。</p>:<>
        {editingPreset?<p>角色名称 · {r.name}{r.code==='ADMIN'&&'（必须保留管理角色权限）'}</p>:
          <Field name="name" label="角色名称" value={mode==='edit'?r.name:''}/>}
        <Matrix permissions={permissions.data} role={mode==='edit'?r:undefined}/>
      </>}
    </Editor>}
  </>
}
