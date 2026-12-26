import { QueryClient } from '@tanstack/react-query'

export type Identity = {
  id: number
  username: string
  display_name: string
  csrf_token: string
  must_change_password: boolean
  permissions: string[]
  is_admin: boolean
}
export class ApiError extends Error {
  constructor(readonly status: number, message: string, readonly code: string) { super(message) }
}
export const cache = new QueryClient({
  defaultOptions: { queries: { retry: false, gcTime: 0 }, mutations: { retry: false } },
})
export function describe(error: unknown) {
  return error instanceof ApiError ? error.message : '无法连接本机服务，请检查服务状态后重试'
}
export async function api<T>(path: string, body?: object, csrf?: string, method = body ? 'POST' : 'GET', key?:string): Promise<T> {
  const response = await fetch('/api/v1/' + path, {
    method,
    credentials: 'same-origin', cache: 'no-store',
    headers: body ? { 'Content-Type': 'application/json', 'X-CSRF-Token': csrf ?? '', ...(key ? {'Idempotency-Key':key} : {}) } : {},
    body: body ? JSON.stringify(body) : undefined,
    signal: AbortSignal.timeout(15000),
  })
  const envelope = await response.json()
  if (!response.ok) {
    if (response.status === 401 && path !== 'auth/login' && path !== 'auth/me') {
      cache.clear()
      location.replace('/login')
    }
    const available=envelope.error?.details?.available
    throw new ApiError(response.status, typeof available==='number' ? '库存不足，当前可用量为 '+available : envelope.error?.message ?? '请求失败', envelope.error?.code ?? '')
  }
  return envelope.data as T
}
export async function identity() {
  const { initialized, brand } = await api<{initialized:boolean,brand?:string}>('setup/status')
  if (!initialized) return { brand, mode: 'setup' as const }
  try {
    return { brand, mode: 'signed' as const, user: await api<Identity>('auth/me') }
  } catch (error) {
    if (error instanceof ApiError && error.status === 401) {
      cache.removeQueries({ queryKey: ['private'] })
      return { brand, mode: 'login' as const }
    }
    throw error
  }
}
export function replace(path:string) {
  cache.clear()
  location.replace(path)
}
