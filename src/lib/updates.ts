import { useCallback, useEffect, useRef, useState } from 'react'
import { check, type Update } from '@tauri-apps/plugin-updater'
import { relaunch } from '@tauri-apps/plugin-process'
import { call } from './ipc'
export function useUpdates(enabled: boolean) {
  const [update, set] = useState<Update | null>(null)
  const [status, setStatus] = useState('unchecked')
  const [progress, setProgress] = useState<number | null>(null)
  const lock = useRef(false)
  const active = useRef<Update | null>(null)
  const inspect = useCallback(
    async (silent = false) => {
      if (!enabled || lock.current) return
      lock.current = true
      if (!silent) setStatus('busy')
      try {
        const next = await check({ timeout: 15000 })
        const previous = active.current
        active.current = next
        set(next)
        setStatus(next ? 'available' : 'current')
        await call('update_hint', { version: next?.version ?? null })
        await previous?.close()
      } catch {
        if (!silent) setStatus('offline')
      } finally {
        lock.current = false
      }
    },
    [enabled],
  )
  useEffect(() => {
    if (!enabled) return
    const id = setTimeout(() => void inspect(true), 5000)
    return () => clearTimeout(id)
  }, [enabled, inspect])
  async function install() {
    if (!update || lock.current) return
    lock.current = true
    let total = 0,
      got = 0
    setProgress(0)
    try {
      await update.downloadAndInstall((ev) => {
        if (ev.event === 'Started') total = ev.data.contentLength || 0
        if (ev.event === 'Progress') {
          got += ev.data.chunkLength
          setProgress(total ? Math.min(1, got / total) : -1)
        }
        if (ev.event === 'Finished') setProgress(1)
      })
      await relaunch()
    } catch {
      setStatus('error')
      throw { code: 'ERR_IO' }
    } finally {
      lock.current = false
      setProgress(null)
    }
  }
  return { update, status: enabled ? status : 'unsigned', progress, inspect, install }
}
export type Updates = ReturnType<typeof useUpdates>
