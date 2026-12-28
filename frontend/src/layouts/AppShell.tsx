import { Counterparties } from '../features/Counterparties'
import { Specifications } from '../features/Specifications'
import { Button } from '@heroui/react'
import { Dashboard, Inventory, Transactions } from '../features/Warehouse'
import { Products } from '../features/Products'
import { Users, Roles } from '../features/Administration'
import { Notice, useData, retry } from '../components/business'
import { useRef, useState } from 'react'
import { api, describe, replace, type Identity } from '../lib/api'
import { AuthForm } from '../features/auth/AuthForm'
import { Health } from '../Health'

import { useBrand } from '../lib/brand'
import { Theme } from './Appearance'

export function Brand() {
  const name = useBrand()
  return <strong className="brand" title={name}><img src="/jht-logo.png" width="48" height="29" className="shrink-0" alt="JHT"/><span className="truncate">{name}</span></strong>
}

const business=[
  {path:'/dashboard',title:'工作台',permission:'dashboard.read',icon:'M3 3h7v9H3zM14 3h7v5h-7zM3 16h7v5H3zM14 12h7v9h-7z',Page:Dashboard},
  {path:'/inventory',title:'库存台账',permission:'inventory.read',icon:'M3 7l9-5 9 5v10l-9 5-9-5zM3 7l9 5 9-5M12 12v10M8 5l9 5',Page:Inventory},
  {path:'/transactions',title:'出入库登记',permission:'transaction.read',icon:'M3 7h17l-4-4M21 17H4l4 4',Page:Transactions},
  {path:'/products',title:'产品管理',permission:'product.read',icon:'M3 3h9l10 10-9 9L3 12zM7 7h2v2H7z',Page:Products},
  {path:'/counterparties',title:'往来单位',permission:'counterparty.manage',icon:'M3 21h18M5 21V3h10v18M15 9h4v12M8 7h4M8 11h4M8 15h4',Page:Counterparties},
  {path:'/specifications',title:'规格管理',permission:'product.manage',icon:'M4 5h16v5H4zM4 14h16v5H4z',Page:Specifications}
]
export function landing(user:Identity){
  if(user.must_change_password)return '/account'
  const first=business.find(l=>user.permissions.includes(l.permission))
  return first?.path??(user.permissions.includes('user.manage')?'/users':user.permissions.includes('role.manage')?'/roles':user.permissions.includes('settings.read')?'/settings':'/account')
}
function Settings(){
  const result=useData<{timezone:string}>('settings')
  if(result.isError)return retry(result.error,result.refetch)
  return result.data?<Health/>:<p>正在读取服务状态…</p>
}
export function AppShell({user,path:requested}:{user:Identity,path:string}) {
  const [error,setError]=useState('')
  const [busy,setBusy]=useState(false)
  const [collapsed,setCollapsed]=useState(()=>matchMedia('(min-width:768px) and (max-width:1199px)').matches)
  const drawer=useRef<HTMLDialogElement>(null)
  const links=[
    ...business.map(l=>({...l,allowed:user.permissions.includes(l.permission)})),
    {path:'/account',title:'个人账号',icon:'M16 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0M4 21a8 7 0 0 1 16 0',allowed:true},
    {path:'/users',title:'账号管理',icon:'M12 8a3.5 3.5 0 1 1-7 0 3.5 3.5 0 1 1 7 0M2 20a6.5 6 0 0 1 13 0M16 5a3 3 0 0 1 0 6m1 3q5 1 5 6',allowed:user.permissions.includes('user.manage')},
    {path:'/roles',title:'角色权限',icon:'M12 2 3 6v6q0 6 9 10 9-4 9-10V6ZM8 12l3 3 5-6',allowed:user.permissions.includes('role.manage')},
    {path:'/settings',title:'服务检查',icon:'M2 12h5l3-8 4 16 3-8h5',allowed:user.permissions.includes('settings.read')},
  ].filter(link=>link.allowed)
  const path=user.must_change_password?'/account':requested
  const current=links.find(link=>link.path===path)
  const Page=business.find(b=>b.path===path)?.Page
  const nav=<nav aria-label="系统导航">{[true,false].map(group=>{
    const items=links.filter(l=>business.some(b=>b.path===l.path)===group)
    return items.length>0&&<div key={String(group)}><small>{group?'仓库业务':'系统管理'}</small>{items.map(link=>
    <a key={link.path} href={link.path} title={link.title} aria-label={link.title} aria-current={link===current?'page':undefined}>
      <svg aria-hidden="true" viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round"><path d={link.icon}/></svg><span>{link.title}</span>
    </a>)}</div>})}</nav>
  async function logout() {
    if(busy)return
    setBusy(true)
    try {await api('auth/logout',{},user.csrf_token);replace('/login')}
    catch(e){setError(describe(e));setBusy(false)}
  }
  return <div className={collapsed?'workspace compact':'workspace'}>
    <aside><Brand/>{nav}<a href="/account" className="profile" title={user.display_name}><b>{Array.from(user.display_name)[0]}</b><span>{user.display_name}</span></a></aside><Notice/>
    <dialog ref={drawer}><Button variant="ghost" onPress={()=>drawer.current?.close()}>关闭导航</Button>{nav}</dialog>
    <div className="min-w-0">
      <header className="flex items-center gap-2 px-3">
        <Button variant="ghost" aria-label="切换导航" onPress={()=>{
          if(matchMedia('(max-width:767px)').matches)drawer.current?.showModal()
          else setCollapsed(!collapsed)
        }}><svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6" aria-hidden="true"><rect x="3" y="4" width="18" height="16" rx="3"/><path d="M9 4v16"/></svg></Button>
        <span className="truncate text-sm"><span className="hidden sm:inline">仓库管理　/　</span>{current?.title??'无权访问'}</span>
        <div className="ml-auto"><Theme/></div>
        <a href="/account" className="hidden sm:block truncate max-w-40 text-sm">{user.display_name}</a>
        <Button variant="ghost" isDisabled={busy} onPress={logout}>退出</Button>
      </header>
      {error && <div role="alert">{error}</div>}
      {!current?<main className="p-6"><h1>403 · 无权访问</h1><a href="/account">返回个人账号</a></main>:
        path==='/account'?<main className="p-4 sm:p-6">
          <h1>{user.display_name}</h1><p className="mb-5">登录账号 · {user.username}</p>
          <AuthForm mode="password" user={user}/>
        </main>:Page?<div className="business"><Page user={user}/></div>:path==='/users'?<div className="business"><Users user={user}/></div>:path==='/roles'?<div className="business"><Roles user={user}/></div>:<Settings/>}
    </div>
  </div>
}
