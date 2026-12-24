import { expect, test } from 'vitest'
import { selectChecks } from '../src/checks'

test('按完整检查历史筛选、倒序，再分页', () => {
  const rows = ['正常','失败','正常'].map((status,id) => ({id, status, elapsed: 0, time: ''}))
  expect(selectChecks(rows,'',0,2).items.map(r => r.id)).toEqual([2,1])
  expect(selectChecks(rows,' 正常 ',1,1)).toEqual({items:[rows[0]],total:2})
  expect(selectChecks(rows,'没有',0,20)).toEqual({items:[],total:0})
})
