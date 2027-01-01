import { createContext, useContext, useEffect, useState } from 'react'
import zh from '../locales/zh-CN.json'
import en from '../locales/en-US.json'
import { call, type Fault } from './ipc'
export type Page = 'projects' | 'vault' | 'hosts' | 'doctor' | 'settings'
export type Lang = 'zh-CN' | 'en-US'
export type Theme = 'Light' | 'Dark' | 'System'
export type BoardView = 'health' | 'mode' | 'workflow'
export type WorkflowState = 'todo' | 'doing' | 'review' | 'complete'
export type Source = {
  id: string
  url: string
  type: 'git' | 'local'
  auth_mode: string
  ref_pin: string | null
  visibility: 'private' | 'public'
  writable: boolean
}
export type Host = { rule: string; skills: string; mcp: string | null }
export type Config = {
  sources: Source[]
  active_source: string | null
  language: Lang
  theme: Theme
  follow_language: boolean
  accent?: string
  version: string
  shortcuts: { panel?: string; tray?: string }
  prefs: {
    list?: boolean
    by_mode?: boolean
    board_view?: BoardView
    workflow?: Record<string, WorkflowState>
    collapsed?: boolean
    system_accent?: boolean
    copy?: Record<string, boolean>
  }
  custom_hosts: Record<string, Host>
  signed: boolean
  hotkey_error: boolean
}
export type Status = {
  baseline_commit: string
  latest_commit: string
  files: { path: string; state: string; diff?: string }[]
}
export type Credential = {
  key: string
  desc: string
  type: string
  origin?: string | null
  status: 'missing' | 'ready' | 'corrupt' | 'type_mismatch' | 'origin_mismatch'
}
export type Authorization = {
  id: string
  journey: string
  origin: string
  cdp: string
  requested_at: number
  approved_at?: number | null
  expires_at?: number | null
  revoked_at?: number | null
  state: 'pending' | 'approved' | 'expired' | 'revoked'
  worktree: string
}
export type PendingApproval = {
  path: string
  authorization: { state: 'pending' } & Authorization
}
export type UatSummary = {
  active_journeys: number
  pending_keys: number
  pending_authorizations: number
  state: 'unchecked' | 'error' | 'live' | 'archived' | 'ready'
  latest: number
}
export type Vault = {
  repo_id?: string
  initialized?: boolean
  keys: Credential[]
  error?: Fault
}
export type Project = {
  path: string
  mode: string
  stage?: string
  source_id?: string
  version?: string
  version_ssot?: string | null
  edit_revision?: string
  needs_sync?: boolean
  uat_summary?: UatSummary
  status?: Status
  budget?: { bytes: number; limit: number }
  error?: Fault
  vault?: Vault
  files: string[]
  exclusions: string[]
}
export type T = (k: string, params?: Record<string, unknown>) => string
export const language = (c: Pick<Config, 'follow_language' | 'language'>): Lang =>
  c.follow_language ? (navigator.language.startsWith('zh') ? 'zh-CN' : 'en-US') : c.language
export const translate = (lang: Lang): T => {
  const dict: Record<string, string> = lang === 'zh-CN' ? zh : en
  return (k, params = {}) =>
    (Object.hasOwn(dict, k) ? dict[k] : k)
      .replace(/\{(\w+)\}/g, (_, p) => String(params?.[p] ?? ''))
      .trim()
}
export const message = (t: T, e: unknown) => {
  const a = e as Fault
  if (a?.params?.reason === 'ARCHIVE_CHANGED') return t('archiveChanged')
  if (a?.params?.reason === 'DEFAULT_APP') return t('defaultAppFailed', a.params)
  return t(a?.code || 'ERR_IO', a?.params)
}
export function paint(c: Pick<Config, 'follow_language' | 'language' | 'theme'> & Partial<Config>) {
  const root = document.documentElement
  root.dataset.theme =
    c.theme === 'System'
      ? matchMedia('(prefers-color-scheme: dark)').matches
        ? 'Dark'
        : 'Light'
      : c.theme
  root.lang = language(c)
  if (c.prefs?.system_accent && c.accent) root.style.setProperty('--accent-primary', c.accent)
  else root.style.removeProperty('--accent-primary')
}
export const hostName = (id: string) =>
  (
    ({
      codex: 'Codex',
      claude: 'Claude Code',
      antigravity: 'Antigravity',
    }) as Record<string, string>
  )[id] || id
export const basename = (p: string) => p.split(/[\\/]/).pop() || p
export function targetOrigin(raw: string) {
  try {
    const u = new URL(raw.trim())
    const local = ['127.0.0.1', 'localhost', '[::1]'].includes(u.hostname)
    if (
      (u.protocol === 'https:' || (local && u.protocol === 'http:')) &&
      !u.username &&
      !u.password &&
      !u.search &&
      !u.hash &&
      u.pathname === '/'
    )
      return u.origin
  } catch {
    // Partial input is not a valid proposal.
  }
  return ''
}
export const internalSource = (url: string) =>
  /(?:^|\/)\.hello-my-harness(?:\/|$)/i.test(url.replaceAll('\\', '/'))
export const pending = (p: Project) =>
  (p.vault?.keys.filter((k) => k.status !== 'ready').length || 0) +
  (p.uat_summary?.pending_authorizations || 0)
export const bytes = (n?: number | null) =>
  n == null
    ? '—'
    : n >= 2 ** 30
      ? `${(n / 2 ** 30).toFixed(2)} GiB`
      : n >= 2 ** 20
        ? `${(n / 2 ** 20).toFixed(1)} MiB`
        : `${(n / 1024).toFixed(1)} KiB`
export const matches = (q: string, ...items: (string | undefined | null)[]) =>
  items.join(' ').toLowerCase().includes(q.toLowerCase().trim())
export const Desk = createContext<{
  c: Config
  t: T
  projects: Project[]
  query: string
  page: Page
  active?: Source
  go: (page: Page, path?: string) => void
  selected?: string
  refresh: () => void
  revision: number
  notice: (s: string) => void
  fail: (err: unknown) => void
  save: (patch: Record<string, unknown>) => Promise<void>
}>(null!)
export const useDesk = () => useContext(Desk)
export function useRead<R>(cmd: string, args: Record<string, unknown> = {}, enabled = true) {
  const { revision } = useDesk()
  const key = JSON.stringify(args)
  const [state, set] = useState<{ data?: R; error?: Fault; key: string }>({
    key: '',
  })
  useEffect(() => {
    let live = true
    set({ key })
    if (enabled)
      call<R>(cmd, JSON.parse(key)).then(
        (data) => live && set({ data, key }),
        (error) => live && set({ error, key }),
      )
    return () => {
      live = false
    }
  }, [cmd, key, enabled, revision])
  return state.key === key ? state : ({ key } as typeof state)
}
