export interface Check {
  id: number
  time: string
  status: string
  elapsed: number
}

export function selectChecks(rows: Check[], filter: string, page: number, size: number) {
  const matches = rows.filter(row => row.status.includes(filter.trim()))
    .sort((a,b) => b.id - a.id)
  return { items: matches.slice(page * size, (page + 1) * size), total: matches.length }
}
