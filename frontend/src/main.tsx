import { createRoot } from 'react-dom/client'
import { QueryClientProvider, useQuery } from '@tanstack/react-query'
import { Button } from '@heroui/react'
import { useEffect } from 'react'
import { cache, describe, identity } from './lib/api'
import { AppShell, Brand, Theme, landing } from './layouts/AppShell'
import { AuthForm } from './features/auth/AuthForm'
import './style.css'
import './business.css'

function App() {
  const session = useQuery({ queryKey:['session'], queryFn:identity, refetchOnWindowFocus:'always' })
  const mode = session.data?.mode
  const home=session.data?.mode==='signed'?landing(session.data.user):'/account'
  useEffect(()=>{
    if(!mode)return
    const destination = mode==='signed' ?
      (['/','/index.html','/setup','/login'].includes(location.pathname)?home:location.pathname) :
      '/'+mode
    if(location.pathname!==destination)history.replaceState(null,'',destination)
  },[mode,home])
  if(session.isPending)return <main className="p-6" role="status">正在连接本机服务…</main>
  if(session.isError)return <main className="p-6"><div role="alert">{describe(session.error)}</div>
    <Button onPress={()=>{void session.refetch()}}>重试</Button></main>
  if(session.data.mode==='signed')return <AppShell key={session.data.user.id} user={session.data.user}
    path={['/','/index.html','/setup','/login'].includes(location.pathname)?home:location.pathname}/>
  return <>
    <header className="flex items-center justify-between px-5"><Brand/><Theme/></header>
    <main className="entry"><AuthForm key={session.data.mode} mode={session.data.mode}/></main>
  </>
}

window.addEventListener('pageshow',event=>{if(event.persisted)location.reload()})
createRoot(document.getElementById('root')!).render(<QueryClientProvider client={cache}><App/></QueryClientProvider>)
