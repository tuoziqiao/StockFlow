import { Button, Input } from '@heroui/react'
import { useRef, useState, type FormEvent } from 'react'
import { api, describe, replace, type Identity } from '../../lib/api'

import { useBrand } from '../../lib/brand'

type Props = { mode:'setup'|'login'|'password', user?:Identity }

export function AuthForm({mode,user}:Props) {
  const setup = mode === 'setup'
  const change = mode === 'password'
  const login = mode === 'login'
  const [shown,setShown] = useState(false)
  const [error,setError] = useState('')
  const [busy,setBusy] = useState(false)
  const pending = useRef(false)
  const brand = useBrand()
  const title = setup ? '创建管理员' : change ? '修改密码' : '登录 ' + brand
  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (pending.current) return
    const form = new FormData(event.currentTarget)
    const get = (key:string) => String(form.get(key) ?? '')
    const password = get('password')
    if (!login && (Array.from(password).length < 6 || Array.from(password).length > 128)) {
      setError('密码长度须为 6 至 128 个字符')
      return
    }
    if (!login && password !== get('confirm')) {
      setError('两次输入的密码不一致')
      return
    }
    pending.current = true
    setBusy(true)
    setError('')
    try {
      const token = user?.csrf_token ?? (await api<{csrf_token:string}>('auth/csrf')).csrf_token
      if (change) {
        await api('auth/password',{current_password:get('current'),new_password:password},token)
        replace('/account?updated=1')
      } else {
        const username = get('username').trim()
        if (setup) {
          await api('setup',{username,password,display_name:get('name').trim(),token:get('token').trim()},token)
          replace('/login#created')
        } else {
          await api('auth/login',{username,password},token)
          replace('/')
        }
      }
    } catch (e) {
      setError(describe(e))
      setBusy(false)
      pending.current = false
    }
  }
  if (setup && location.hostname !== '127.0.0.1') {
    return <section className="auth-panel">
      <h1>等待管理员初始化</h1>
      <p>请在安装「{brand}」的电脑上通过托盘打开管理系统，创建管理员后刷新此页。</p>
      <Button onPress={() => location.reload()}>刷新</Button>
    </section>
  }
  return <section className="auth-panel">
    <h1>{title}</h1>
    {setup && <p>请在 Windows 系统托盘中右键单击「{brand}」图标，选择「复制本机初始密码」，粘贴到下方输入框。</p>}
    {change && <p>{user?.must_change_password ? '首次登录须更换临时密码。' : '保存后，其他设备将退出登录。'}</p>}
    {login && location.hash === '#created' && <p role="status">管理员已创建，请登录。</p>}
    {change && location.search === '?updated=1' && <p role="status">密码已更新。</p>}
    <form onSubmit={submit}>
      <fieldset disabled={busy} className="grid gap-4">
        {setup && <label>本机初始密码<Input type="password" name="token" required autoComplete="off" maxLength={32}/></label>}
        {!change && <label>账号<Input name="username" required autoComplete="username" maxLength={64}
          pattern={setup ? '[a-zA-Z0-9_.\\-]{3,64}' : undefined} placeholder={setup ? '3–64 位字母、数字、点、下划线或短横线' : ''}/></label>}
        {setup && <label>展示名<Input name="name" required maxLength={100}/></label>}
        {change && <label>当前密码<Input name="current" type="password" required autoComplete="current-password"/></label>}
        <label>{change ? '新密码' : '密码'}<Input name="password" type={shown?'text':'password'} required
          autoComplete={login?'current-password':'new-password'} placeholder={login?'':'6–128 个字符'}/></label>
        {!login && <label>确认密码<Input name="confirm" type={shown?'text':'password'} required autoComplete="new-password"/></label>}
        <label className="reveal"><input type="checkbox" checked={shown} onChange={e=>setShown(e.target.checked)}/>显示密码</label>
        {error && <div role="alert">{error}</div>}
        <Button type="submit" isDisabled={busy}>{busy?'提交中…':login?'登录':setup?'创建管理员':'保存密码'}</Button>
      </fieldset>
    </form>
  </section>
}
