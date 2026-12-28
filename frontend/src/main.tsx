import { createRoot } from 'react-dom/client'
import { QueryClientProvider, useQuery } from '@tanstack/react-query'
import { Button } from '@heroui/react'
import { useEffect } from 'react'
import { cache, describe, identity } from './lib/api'
import { AppShell, Brand, landing } from './layouts/AppShell'
import { AuthForm } from './features/auth/AuthForm'
import './style.css'
import './business.css'
import './clear.css'
import { BrandName, defaultBrand } from './lib/brand'
import { Daylight, Theme } from './layouts/Appearance'

function App() {
  const session = useQuery({ queryKey:['session'], queryFn:identity, refetchOnWindowFocus:'always' })
  const brand = session.data?.brand || defaultBrand
  useEffect(() => { document.title = brand + ' · 仓库管理' }, [brand])
  const mode = session.data?.mode
  const home=session.data?.mode==='signed'?landing(session.data.user):'/account'
  useEffect(()=>{
    if(!mode)return
    const destination = mode==='signed' ?
      (['/','/index.html','/setup','/login'].includes(location.pathname)?home:location.pathname) :
      '/'+mode
    if(location.pathname!==destination)history.replaceState(null,'',destination)
  },[mode,home])
  if(session.isPending)return <main className="p-6" role="status"><span className="drops" aria-hidden="true"/>正在连接本机服务…</main>
  if(session.isError)return <main className="p-6"><div role="alert">{describe(session.error)}</div>
    <Button onPress={()=>{void session.refetch()}}>重试</Button></main>
  return <BrandName.Provider value={brand}>{session.data.mode==='signed' ? <AppShell key={session.data.user.id} user={session.data.user}
    path={['/','/index.html','/setup','/login'].includes(location.pathname)?home:location.pathname}/> : <>
    <header className="flex items-center justify-between px-5"><Brand/><Theme/></header>
    <main className="entry"><AuthForm key={session.data.mode} mode={session.data.mode}/></main>
  </>}</BrandName.Provider>
}

window.addEventListener('pageshow',event=>{if(event.persisted)location.reload()})
createRoot(document.getElementById('root')!).render(<QueryClientProvider client={cache}><Daylight/><App/></QueryClientProvider>)
