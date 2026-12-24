import { Button } from '@heroui/react'
import { useQuery } from '@tanstack/react-query'
import { useEffect, useRef, useState } from 'react'
import { api, describe, replace, type Identity } from '../lib/api'
import { AuthForm } from '../features/auth/AuthForm'
import { Health } from '../Health'

export function Theme() {
  const [theme,setTheme] = useState(localStorage.getItem('theme') ?? 'system')
  useEffect(()=>{
    const media = matchMedia('(prefers-color-scheme: dark)')
    const apply = () => document.documentElement.className =
      (theme==='system'?media.matches:theme==='dark') ? 'dark' : 'light'
    apply()
    localStorage.setItem('theme',theme)
    media.addEventListener('change',apply)
    return ()=>media.removeEventListener('change',apply)
  },[theme])
  return <select aria-label="外观" value={theme} onChange={e=>setTheme(e.target.value)}>
    <option value="system">跟随系统</option><option value="light">浅色</option><option value="dark">深色</option>
  </select>
}

export function Brand() {
  return <strong className="brand"><img src="/icon.svg" width="24" alt=""/>StockFlow</strong>
}

function Directory({page,user}:{page:string,user:Identity}) {
  const params=new URLSearchParams(location.search)
  const number=Number(params.get('page')??1)
  const size=Number(params.get('page_size')??20)
  const navigate=(next:number,limit=size)=>location.assign(page+'?page='+next+'&page_size='+limit)
  const result=useQuery({
    queryKey:['private',user.id,page,number,size],
    queryFn:async()=> {
      if(page==='/settings'){
        await api<{lan_enabled:boolean,timezone:string}>('settings')
        return {items:[],total:0}
      }
      return api<{total:number,items:{id:number,name?:string,username?:string,display_name?:string,is_active?:boolean}[]}>(page.slice(1)+'?page='+number+'&page_size='+size)
    },
  })
  if(result.isPending)return <p role="status">加载中…</p>
  if(result.isError)return <div role="alert">{describe(result.error)} <Button onPress={()=>{void result.refetch()}}>重试</Button></div>
  if(page==='/settings')return <Health/>
  const roles=page==='/roles'
  return <main className="p-4 sm:p-6">
    <h1>{roles?'角色列表':'账号列表'}</h1>
    <section className="overflow-x-auto">
      <table className="w-full">
        <thead><tr>{roles?<th className="text-left">角色名称</th>:<><th>账号</th><th>展示名</th><th>状态</th></>}</tr></thead>
        <tbody>{result.data.items.map(item=><tr key={item.id}>
          {roles?<td>{item.name}</td>:<><td>{item.username}</td><td>{item.display_name}</td><td>{item.is_active?'启用':'停用'}</td></>}
        </tr>)}</tbody>
      </table>
      {!result.data.items.length && <p className="p-4">暂无记录</p>}
      <footer className="flex items-center gap-2 p-3 flex-wrap">
        共 {result.data.total} 条
        <select aria-label="每页条数" value={size} onChange={e=>navigate(1,Number(e.target.value))}>
          {[20,50,100].map(n=><option key={n} value={n}>{n} 条</option>)}
        </select>
        <Button variant="ghost" isDisabled={number<=1} onPress={()=>navigate(number-1)}>上一页</Button>
        {number}
        <Button variant="ghost" isDisabled={number*size>=result.data.total} onPress={()=>navigate(number+1)}>下一页</Button>
      </footer>
    </section>
  </main>
}

export function AppShell({user,path:requested}:{user:Identity,path:string}) {
  const [error,setError]=useState('')
  const [busy,setBusy]=useState(false)
  const [collapsed,setCollapsed]=useState(false)
  const drawer=useRef<HTMLDialogElement>(null)
  const links=[
    {path:'/account',title:'个人账号',icon:'M16 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0M4 21a8 7 0 0 1 16 0',allowed:true},
    {path:'/users',title:'账号列表',icon:'M12 8a3.5 3.5 0 1 1-7 0 3.5 3.5 0 1 1 7 0M2 20a6.5 6 0 0 1 13 0M16 5a3 3 0 0 1 0 6m1 3q5 1 5 6',allowed:user.permissions.includes('user.manage')},
    {path:'/roles',title:'角色列表',icon:'M12 2 3 6v6q0 6 9 10 9-4 9-10V6ZM8 12l3 3 5-6',allowed:user.permissions.includes('role.manage')},
    {path:'/settings',title:'服务检查',icon:'M2 12h5l3-8 4 16 3-8h5',allowed:user.permissions.includes('settings.read')},
  ].filter(link=>link.allowed)
  const path=user.must_change_password?'/account':requested
  const current=links.find(link=>link.path===path)
  const nav=<nav aria-label="系统导航">{links.map(link=>
    <a key={link.path} href={link.path} title={link.title} aria-label={link.title} aria-current={link===current?'page':undefined}>
      <svg aria-hidden="true" viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round"><path d={link.icon}/></svg><span>{link.title}</span>
    </a>)}</nav>
  async function logout() {
    if(busy)return
    setBusy(true)
    try {await api('auth/logout',{},user.csrf_token);replace('/login')}
    catch(e){setError(describe(e));setBusy(false)}
  }
  return <div className={collapsed?'workspace compact':'workspace'}>
    <aside><Brand/>{nav}</aside>
    <dialog ref={drawer}><Button variant="ghost" onPress={()=>drawer.current?.close()}>关闭导航</Button>{nav}</dialog>
    <div className="min-w-0">
      <header className="flex items-center gap-2 px-3">
        <Button variant="ghost" aria-label="切换导航" onPress={()=>{
          if(matchMedia('(max-width:767px)').matches)drawer.current?.showModal()
          else setCollapsed(!collapsed)
        }}>☰</Button>
        <span className="truncate text-sm">{current?.title??'无权访问'}</span>
        <div className="ml-auto"><Theme/></div>
        <a href="/account" className="hidden sm:block truncate max-w-40 text-sm">{user.display_name}</a>
        <Button variant="ghost" isDisabled={busy} onPress={logout}>退出</Button>
      </header>
      {error && <div role="alert">{error}</div>}
      {!current?<main className="p-6"><h1>403 · 无权访问</h1><a href="/account">返回个人账号</a></main>:
        path==='/account'?<main className="p-4 sm:p-6">
          <h1>{user.display_name}</h1><p className="mb-5">登录账号 · {user.username}</p>
          <AuthForm mode="password" user={user}/>
        </main>:<Directory page={path} user={user}/>}
    </div>
  </div>
}
