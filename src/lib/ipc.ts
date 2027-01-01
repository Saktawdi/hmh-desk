import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
export interface Fault {
  code: string
  params?: Record<string, unknown>
}
export const call = <T = void>(command: string, args: Record<string, unknown> = {}) =>
  invoke<T>(command, args).catch((error: unknown) => {
    throw typeof error === 'object' && error && 'code' in error ? error : { code: 'ipcFailed' }
  })
// Time out reads only. Never retry a write whose result might still be pending.
export function startupRead<T>(command: 'config' | 'projects' | 'tray_summary') {
  const timeout = command === 'config' ? 2500 : 30000
  return new Promise<T>((resolve, reject) => {
    const id = setTimeout(() => reject({ code: 'ERR_TIMEOUT' }), timeout)
    call<T>(command)
      .then(resolve, reject)
      .finally(() => clearTimeout(id))
  })
}
export const win = (action: string) => call('window_action', { action })
export const pick = (purpose: 'project' | 'checkout' | 'cache' | 'source' | 'host') =>
  call<string | null>('pick_folder', { purpose })
export const on = <T>(name: string, fn: (event: T) => void) => {
  // An untargeted listener also receives events addressed to the other window.
  const target = location.hash === '#tray' ? 'tray' : 'main'
  const off = listen<T>(name, ({ payload }) => fn(payload), { target }).catch(() => {
    window.dispatchEvent(new Event('hmh:events-failed'))
  })
  return () => {
    void off.then((f) => f?.()).catch(() => {})
  }
}
