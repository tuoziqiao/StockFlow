import { useEffect, useState } from 'react'

import { Button, Input, Modal } from '@heroui/react'
import { flexRender, getCoreRowModel, useReactTable, type ColumnDef } from '@tanstack/react-table'
import { selectChecks, type Check } from './checks'


const columns: ColumnDef<Check>[] = [
  { header: '检查时间', accessorKey: 'time' },
  { header: '检查项', id: 'name', cell: () => '本机服务与数据库' },
  { header: '结果', accessorKey: 'status', cell: ({row}) =>
    <span className={row.original.status === '正常' ? 'good' : 'bad'}>{row.original.status}</span> },
  { header: '往返耗时', accessorKey: 'elapsed', cell: ({row}) => row.original.elapsed + ' ms' },
]

export function Health() {
  const [rows, setRows] = useState<Check[]>([])
  const [busy, setBusy] = useState(false)
  const [filter, setFilter] = useState('')
  const [page, setPage] = useState(0)
  async function check() {
    setBusy(true)
    const start = performance.now()
    let status = '失败'
    try {
      const response = await fetch('/api/v1/health', { cache: 'no-store', signal: AbortSignal.timeout(8000) })
      if (response.ok && (await response.json()).status === 'ok') status = '正常'
    } catch {
      status = '连接失败'
    }
    const elapsed = Math.round(performance.now() - start)
    const time = new Date().toLocaleTimeString('zh-CN', {hour12:false})
    setRows(old => [{id: (old[0]?.id ?? 0) + 1, time, status, elapsed}, ...old].slice(0,100))
    setPage(0)
    setFilter('')
    setBusy(false)
  }
  useEffect(() => { void check() }, [])
  const {items, total} = selectChecks(rows,filter,page,20)
  const table = useReactTable({
    columns, data: items, getRowId: row => String(row.id), getCoreRowModel: getCoreRowModel(),
    manualPagination: true, manualFiltering: true, manualSorting: true,
    rowCount: total, state: {pagination:{pageIndex:page,pageSize:20}},
  })
  return (
    <main className="p-4 sm:p-6">
      <div className="flex items-center justify-between mb-5">
        <h1 className="text-2xl font-semibold">服务检查</h1>
        <Button onPress={check} isDisabled={busy}>{busy ? '检查中…' : rows[0]?.status === '正常' ? '重新检查' : '重试'}</Button>
      </div>
      <section>
        <div className="flex items-center gap-3 p-4">
          <h2 className="font-semibold text-base">检查记录</h2>
          <Modal>
            <Button variant="ghost">检查说明</Button>
            <Modal.Backdrop><Modal.Container><Modal.Dialog>
              <Modal.Header><Modal.Heading>检查说明</Modal.Heading></Modal.Header>
              <Modal.Body>每次检查都会请求本机服务并读取 SQLite 数据库结构。耗时包含浏览器往返时间。本页仅保留最近 100 次结果，刷新后清空。</Modal.Body>
              <Modal.Footer><Button slot="close">知道了</Button></Modal.Footer>
            </Modal.Dialog></Modal.Container></Modal.Backdrop>
          </Modal>
          <Input className="ml-auto w-48 min-w-0" aria-label="筛选结果" placeholder="筛选结果" value={filter}
            onChange={e=>{setFilter(e.target.value);setPage(0)}}/>
        </div>
        <div className="overflow-x-auto" aria-live="polite">
          <table aria-label="检查记录" className="w-full min-w-[560px] tabular-nums">
            <thead>{table.getHeaderGroups().map(group=><tr key={group.id}>{group.headers.map(h=>
              <th scope="col" key={h.id}>{flexRender(h.column.columnDef.header,h.getContext())}</th>)}</tr>)}</thead>
            <tbody>{table.getRowModel().rows.map(row=><tr key={row.id}>{row.getVisibleCells().map(c=>
              <td key={c.id}>{flexRender(c.column.columnDef.cell,c.getContext())}</td>)}</tr>)}</tbody>
          </table>
          {!total && <p className="p-6 text-center">{busy ? '正在检查…' : '暂无记录'}
            {filter && <Button variant="ghost" onPress={()=>setFilter('')}>清除筛选</Button>}</p>}
        </div>
        <footer className="flex items-center gap-3 px-4 py-3">共 {total} 条
          {total>20 && <><Button isDisabled={!page} onPress={()=>setPage(page-1)}>上一页</Button>
            {page+1}<Button isDisabled={!table.getCanNextPage()} onPress={()=>setPage(page+1)}>下一页</Button></>}
        </footer>
      </section>
    </main>
  )
}
