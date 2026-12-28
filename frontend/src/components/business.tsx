import { Button, Input } from '@heroui/react'
import { useQuery } from '@tanstack/react-query'
import { flexRender, getCoreRowModel, useReactTable, type ColumnDef } from '@tanstack/react-table'
import { useEffect,useRef,useState,type ReactNode,type FormEvent } from 'react'
import { api,cache,describe,type Identity } from '../lib/api'

// LAN HTTP pages may lack randomUUID, but getRandomValues works on HTTP.
function requestId() {
  const bytes = crypto.getRandomValues(new Uint8Array(16))
  bytes[6] = (bytes[6] & 0x0f) | 0x40
  bytes[8] = (bytes[8] & 0x3f) | 0x80
  const hex = Array.from(bytes, byte => byte.toString(16).padStart(2, '0')).join('')
  return [hex.slice(0,8), hex.slice(8,12), hex.slice(12,16), hex.slice(16,20), hex.slice(20)].join('-')
}

export type Page<T>={items:T[],page:number,page_size:number,total:number}
export type UserProps={user:Identity}
export const num=(n:number|string)=>BigInt(n).toLocaleString('zh-CN')
export const text=(f:FormData,k:string)=>String(f.get(k)??'').trim()
export function useData<T>(path:string,enabled=true){
  return useQuery({queryKey:['private',path],queryFn:()=>api<T>(path),enabled})
}
export function retry(error:unknown,run:()=>unknown){
  return <div role="alert">{describe(error)} <Button variant="ghost" onPress={()=>{void run()}}>重试</Button></div>
}
export function useFilters(){
  const [search,setSearch]=useState(location.search)
  useEffect(()=>{
    const sync=()=>setSearch(location.search)
    addEventListener('popstate',sync)
    return ()=>removeEventListener('popstate',sync)
  },[])
  const params=new URLSearchParams(search)
  function update(changes:Record<string,string>,reset=false){
    const next=new URLSearchParams(reset?'':location.search)
    if(!('page' in changes))next.delete('page')
    for(const [k,v] of Object.entries(changes))if(v)next.set(k,v);else next.delete(k)
    history.replaceState(null,'',location.pathname+(next.size?'?'+next:''))
    setSearch(location.search)
  }
  return {params,update,clear:()=>update({},true)}
}
type Filters=ReturnType<typeof useFilters>
export function Search({filters,placeholder='搜索产品或规格'}:{filters:Filters,placeholder?:string}){
  const value=filters.params.get('q')??''
  const [q,set]=useState(value)
  const timer=useRef<number|undefined>(undefined)
  useEffect(()=>{set(value);return ()=>clearTimeout(timer.current)},[value])
  return <Input aria-label={placeholder} placeholder={placeholder} value={q} onChange={e=>{
    const v=e.target.value
    set(v);clearTimeout(timer.current)
    timer.current=window.setTimeout(()=>filters.update({q:v.trim()}),300)
  }}/>
}
export type Col<T>={key:string,title:string,render:(row:T,i:number)=>ReactNode,numeric?:boolean,sort?:boolean}
export function Grid<T extends {id:number}>({cols,result,filters,label,tools,toolbarEnd,empty}:{cols:Col<T>[],result:ReturnType<typeof useData<Page<T>>>,filters:Filters,label:string,tools?:ReactNode,toolbarEnd?:ReactNode,empty?:ReactNode}){
  const {params,update,clear}=filters
  const page=result.data?.page??1,size=result.data?.page_size??20,total=result.data?.total??0
  const columns:ColumnDef<T>[]=cols.map(c=>({id:c.key,header:c.title,cell:ctx=>c.render(ctx.row.original,(page-1)*size+ctx.row.index+1)}))
  const table=useReactTable({data:result.data?.items??[],columns,getCoreRowModel:getCoreRowModel(),getRowId:r=>String(r.id),
    manualSorting:true,manualFiltering:true,manualPagination:true,rowCount:total,state:{pagination:{pageIndex:page-1,pageSize:size}}})
  const sort=params.get('sort')
  const desc=params.get('order')==='desc'
  return <section className="panel">
    {tools&&<div className="tools">{tools}<Button variant="ghost" onPress={clear}>重置</Button>{toolbarEnd}</div>}
    <div className="scroll" tabIndex={0} role="region" aria-label={label}>
    <table aria-label={label} aria-busy={result.isFetching}>
      <thead><tr>{cols.map(c=><th key={c.key} scope="col" className={c.numeric?'number':c.key}
        aria-sort={sort===c.key?(desc?'descending':'ascending'):undefined}>
        {c.sort?<button type="button" onClick={()=>update({sort:c.key,order:sort===c.key&&!desc?'desc':'asc'})}>
          {c.title} {sort===c.key?(desc?'↓':'↑'):'↕'}</button>:c.title}</th>)}</tr></thead>
      <tbody>{result.isPending?Array.from({length:4},(_,i)=><tr key={i}>{cols.map(c=><td key={c.key}><div className="skeleton"/></td>)}</tr>):
        !result.isError&&table.getRowModel().rows.map(r=><tr key={r.id}>{r.getVisibleCells().map((c,i)=>
        <td key={c.id} className={cols[i].numeric?'number':c.column.id}>{flexRender(c.column.columnDef.cell,c.getContext())}</td>)}</tr>)}</tbody>
    </table></div>
    {result.isError?retry(result.error,result.refetch):!result.isPending&&!total&&<div className="empty">暂无记录 {params.size?<Button variant="ghost" onPress={clear}>清除筛选</Button>:empty}</div>}
    <footer className="tools"><span className="mr-auto" aria-live="polite">共 {total} 条</span>
      <select aria-label="每页条数" value={size} onChange={e=>update({page_size:e.target.value})}>{[20,50,100].map(n=><option key={n} value={n}>{n} 条 / 页</option>)}</select>
      <Button variant="ghost" isDisabled={page<=1} onPress={()=>update({page:String(page-1)})}>上一页</Button>
      {page} / {Math.max(1,Math.ceil(total/size))}
      <Button variant="ghost" isDisabled={page*size>=total} onPress={()=>update({page:String(page+1)})}>下一页</Button>
    </footer>
  </section>
}
export function Notice(){
  const [msg,set]=useState('')
  useEffect(()=>{
    let timer:number
    const show=(e:Event)=>{set((e as CustomEvent<string>).detail);clearTimeout(timer);timer=window.setTimeout(()=>set(''),3000)}
    addEventListener('stock-saved',show)
    return ()=>{clearTimeout(timer);removeEventListener('stock-saved',show)}
  },[])
  return <div role="status" className="toast" hidden={!msg}>{msg}</div>
}
export type Write={path:string,body:object,method?:string,idempotent?:boolean,confirm?:string}
type EditorProps=UserProps & {title:string,close:()=>void,children:ReactNode,submit?:string,disabled?:boolean,danger?:boolean,
  prepare?:(f:FormData)=>Write,after?:(id:number)=>void}
export function Editor({title,close,children,user,submit='保存',disabled,danger,prepare,after}:EditorProps){
  const dialog=useRef<HTMLDialogElement>(null)
  const dirty=useRef(false)
  const last=useRef({payload:'',key:''})
  const posting=useRef(false)
  const [busy,setBusy]=useState(false)
  const [error,setError]=useState('')
  const [valid,setValid]=useState(false)
  const form=useRef<HTMLFormElement>(null)
  const message=useRef<HTMLDivElement>(null)
  function check(){setValid(form.current?.matches(':valid')??false)}
  useEffect(()=>{
    const d=dialog.current!
    d.showModal();check()
    const warn=(event:BeforeUnloadEvent)=>{if(dirty.current){event.preventDefault();event.returnValue=true}}
    addEventListener('beforeunload',warn)
    return ()=>{d.close();removeEventListener('beforeunload',warn)}
  },[])
  useEffect(()=>{check()},[children])
  function cancel(){
    const sheet=dialog.current
    if(!sheet || posting.current || sheet.inert)return
    if(dirty.current && !confirm('放弃尚未保存的内容？'))return
    if(matchMedia('(prefers-reduced-motion: reduce)').matches || !sheet.animate){
      close()
      return
    }
    sheet.inert=true
    const exit=sheet.animate([
      {opacity:1,transform:'scale(1)'},
      {opacity:0,transform:'scale(.96)'}
    ],{duration:160,easing:'ease-in',fill:'forwards'})
    const finish=()=>{if(sheet.isConnected && sheet.open)close()}
    exit.onfinish=finish
    exit.oncancel=finish
  }
  async function save(e:FormEvent<HTMLFormElement>){
    e.preventDefault()
    if(!prepare||posting.current||dialog.current?.inert||disabled||!valid)return
    const request=prepare(new FormData(e.currentTarget))
    if(request.confirm&&!confirm(request.confirm))return
    posting.current=true;setBusy(true);setError('')
    try{
      const payload=JSON.stringify([request.path,request.body])
      if(request.idempotent&&payload!==last.current.payload)last.current={payload,key:requestId()}
      const saved=await api<{id:number}>(request.path,request.body,user.csrf_token,request.method,request.idempotent?last.current.key:undefined)
      dirty.current=false
      close()
      dispatchEvent(new CustomEvent('stock-saved',{detail:title+'已完成'}))
      void cache.invalidateQueries({queryKey:['private']})
      void cache.invalidateQueries({queryKey:['session']})
      after?.(saved.id)
    }catch(err){
      setError(request.idempotent&&err instanceof DOMException&&err.name==='TimeoutError'
        ?'请求超时，登记结果未知。保持内容不变并重试，将复用同一请求编号。':describe(err));requestAnimationFrame(()=>message.current?.focus())
    }finally{posting.current=false;setBusy(false)}
  }
  return <dialog className="editor" ref={dialog} aria-label={title} onCancel={e=>{e.preventDefault();cancel()}}>
    <form ref={form} onSubmit={save} onChange={()=>{dirty.current=true;check()}}>
      <h2>{title}</h2>
      <div className="fields"><fieldset disabled={busy}>{children}</fieldset>
      {error&&<div role="alert" ref={message} tabIndex={-1}>{error}</div>}</div>
      <footer><Button type="button" variant="ghost" isDisabled={busy} onPress={cancel}>{prepare?'取消':'关闭'}</Button>
        {prepare&&<Button type="submit" variant={danger?'danger':'primary'} isDisabled={busy||disabled||!valid}>{busy?'提交中…':error?'重试 · '+submit:submit}</Button>}</footer>
    </form>
  </dialog>
}
export function StateTag({active}:{active:boolean}){return <span className={active?'good':'muted'}>{active?'启用':'停用'}</span>}
export function Field({label,name,value='',max=100,optional=false}:{label:string,name:string,value?:string,max?:number,optional?:boolean}){
 return <label>{label}<Input name={name} required={!optional} maxLength={max} defaultValue={value} pattern={optional?undefined:'.*\\S.*'}/></label>
}
