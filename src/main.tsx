import { Component, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { createRoot } from 'react-dom/client'
import { createPortal } from 'react-dom'
import {
  Columns3,
  KeyRound,
  Blocks,
  Activity,
  Settings,
  PanelLeft,
  Search,
  Minus,
  Square,
  X,
  ArrowUpRight,
} from 'lucide-react'
import {
  Desk,
  language,
  translate,
  paint,
  message,
  hostName,
  matches,
  type Config,
  type Project,
  type Page,
  type PendingApproval,
  pending,
} from './lib/model'
import { call, on, startupRead, win, type Fault } from './lib/ipc'
import { useUpdates } from './lib/updates'
import SourceForm from './components/SourceForm'
import { ApprovalCard } from './components/Authorizations'
import { Dot, Empty, ProductIcon } from './components/UI'
import Projects from './pages/Projects'
import Hosts from './pages/Hosts'
import Doctor from './pages/Doctor'
import VaultView from './pages/Vault'
import SettingsPage from './pages/Settings'

import './theme/base.css'
import './theme/views.css'
import { isMac, chord } from './lib/shortcut'

const isTray = location.hash === '#tray'
const reload = () => location.reload()
function report(phase: 'mounted' | 'ready' | 'projects-ready' | 'render-error' | 'read-error') {
  if (!isTray) void win(phase).catch(() => {})
}

function StartupError({ problem }: { problem: string }) {
  const t = translate(navigator.language.startsWith('zh') ? 'zh-CN' : 'en-US')
  useLayoutEffect(() => {
    if (!isTray) void win('show').catch(() => {})
  }, [])
  return (
    <div className="frame" role="alert">
      <div className="titlebar">
        {problem}
        <button onClick={reload}>{t('reload')}</button>
        {!isTray && (
          <button onClick={() => void win('quit').catch(() => window.close())}>{t('quit')}</button>
        )}
      </div>
    </div>
  )
}

class WindowBoundary extends Component<{ children: ReactNode }> {
  state = { failed: false }
  static getDerivedStateFromError() {
    return { failed: true }
  }
  componentDidCatch() {
    report('render-error')
  }
  render() {
    const t = translate(navigator.language.startsWith('zh') ? 'zh-CN' : 'en-US')
    return this.state.failed ? <StartupError problem={t('renderFailed')} /> : this.props.children
  }
}

function useEventFailure() {
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    const fail = () => setFailed(true)
    window.addEventListener('hmh:events-failed', fail)
    return () => window.removeEventListener('hmh:events-failed', fail)
  }, [])
  return failed
}

// Report after the browser has had a frame to paint the committed UI.
function usePaint(ready: boolean, phase: 'ready' | 'projects-ready') {
  useEffect(() => {
    if (!ready) return
    let id = requestAnimationFrame(() => {
      id = requestAnimationFrame(() => report(phase))
    })
    return () => cancelAnimationFrame(id)
  }, [ready, phase])
}

const pages = {
  projects: Columns3,
  vault: KeyRound,
  hosts: Blocks,
  doctor: Activity,
  settings: Settings,
}
const order = Object.keys(pages) as Page[]
function useTheme(c?: Pick<Config, 'theme' | 'language' | 'follow_language'> & Partial<Config>) {
  const [, tick] = useState(0)
  useLayoutEffect(() => {
    if (!c) return
    paint(c)
    const m = matchMedia('(prefers-color-scheme: dark)')
    const change = () => {
      paint(c)
      tick((n) => n + 1)
    }
    m.addEventListener('change', change)
    window.addEventListener('languagechange', change)
    return () => {
      m.removeEventListener('change', change)
      window.removeEventListener('languagechange', change)
    }
  }, [c])
  return translate(c ? language(c) : navigator.language.startsWith('zh') ? 'zh-CN' : 'en-US')
}
function Tray() {
  const element = useRef<HTMLDivElement>(null)
  const [s, set] = useState<
    Pick<Config, 'theme' | 'language' | 'follow_language'> & {
      update?: string
      pending: number
      authorizations: PendingApproval[]
      hosts: Record<string, boolean | null>
    }
  >()
  const t = useTheme(s)
  const eventFailure = useEventFailure()
  const [readError, failed] = useState(false)
  const [result, notify] = useState('')
  useEffect(() => {
    if (!result) return
    const id = setTimeout(() => notify(''), 3200)
    return () => clearTimeout(id)
  }, [result])
  useLayoutEffect(() => {
    document.documentElement.dataset.window = 'tray'
    const observer = new ResizeObserver(() => {
      if (element.current)
        void call('tray_resize', {
          height: element.current.getBoundingClientRect().height,
        }).catch(() => {})
    })
    if (element.current) observer.observe(element.current)
    return () => observer.disconnect()
  }, [])
  useEffect(() => {
    let version = 0
    function read() {
      const current = ++version
      startupRead<NonNullable<typeof s>>('tray_summary')
        .then((data) => {
          if (current === version) {
            failed(false)
            set(data)
          }
        })
        .catch(() => {
          if (current === version) {
            failed(true)
            set(undefined)
          }
        })
    }
    read()
    return on('desk-changed', read)
  }, [])
  const go = (page: string) => call('navigate', { page }).catch(() => notify(t('ipcFailed')))
  return (
    <div ref={element} className="tray stack">
      <div className="line">
        <button className="flat trayBrand flex-1" onClick={() => go('main')} title={t('showMain')}>
          <ProductIcon />
          <strong>HMH Desk</strong>
        </button>
        <button
          className="flat"
          onClick={() => go('main')}
          title={t('showMain')}
          aria-label={t('showMain')}
        >
          <ArrowUpRight />
        </button>
      </div>
      {result && <small role="status">{result}</small>}
      {(readError || eventFailure) && (
        <div className="line" role="alert">
          <small>{t(eventFailure ? 'eventsFailed' : 'trayReadFailed')}</small>
          <button onClick={reload}>{t('retry')}</button>
        </div>
      )}
      {!!s?.authorizations?.length && (
        <section className="trayRequests scroll">
          <h3>
            {t('pendingAuthorizations')} · {s.authorizations.length}
          </h3>
          {s.authorizations.map(({ path, authorization }) => (
            <ApprovalCard
              key={authorization.id}
              path={path}
              t={t}
              compact
              authorization={authorization}
              done={notify}
            />
          ))}
        </section>
      )}
      {s?.update && (
        <button onClick={() => go('about')}>
          <Dot state="accent" />
          {t('available', { version: s.update })}
          <ArrowUpRight />
        </button>
      )}
      <button onClick={() => go('vault')}>
        <Dot state={s?.pending ? 'err' : 'ok'} />
        {s ? t('pendingCount', { count: s.pending }) : t(readError ? 'unknown' : 'busy')}
      </button>
      <div className="groupbox">
        {Object.entries(s?.hosts || {}).map(([id, v]) => (
          <div className="row" key={id}>
            <span className="flex-1">{hostName(id)}</span>
            <Dot state={v ? 'ok' : v == null ? 'muted' : 'warn'}>
              {t(v ? 'synced' : v == null ? 'unknown' : 'pendingSync')}
            </Dot>
          </div>
        ))}
      </div>
      <div className="line">
        {['projects', 'hosts', 'doctor'].map((page) => (
          <button className="flat flex-1" key={page} onClick={() => go(page)}>
            {t(page)}
          </button>
        ))}
      </div>
    </div>
  )
}
function Main() {
  const eventFailure = useEventFailure()
  const [cfg, config] = useState<Config>()
  const [list, projects] = useState<Project[]>()
  const [readError, readFailed] = useState<Fault>()
  const [revision, bump] = useState(0)
  const [page, setPage] = useState<Page>('projects')
  const [selected, select] = useState<string>()
  const [query, Q] = useState('')
  const [palette, open] = useState(false)
  const [cursor, index] = useState(0)
  const [toast, notice] = useState('')
  const [topLayer, setTopLayer] = useState<HTMLDialogElement | null>(null)
  const [error, fault] = useState<Fault>()
  const input = useRef<HTMLInputElement>(null)
  const t = useTheme(cfg)
  const updates = useUpdates(!!cfg?.signed)
  const fail = (e: unknown) => notice(message(t, e))
  const refresh = () => bump((n) => n + 1)
  useEffect(() => {
    const update = () =>
      setTopLayer(
        Array.from(document.querySelectorAll<HTMLDialogElement>('dialog[open]')).at(-1) || null,
      )
    window.addEventListener('hmh:layers-changed', update)
    return () => window.removeEventListener('hmh:layers-changed', update)
  }, [])
  function go(p: Page, path?: string) {
    setPage(p)
    select(path)
    open(false)
    Q('')
    input.current?.blur()
  }
  useEffect(() => {
    let live = true
    startupRead<Config>('config')
      .then((data) => {
        if (live) {
          config(data)
          fault(undefined)
        }
      })
      .catch((e) => {
        if (live) {
          report('read-error')
          fault(e)
        }
      })
    startupRead<Project[]>('projects')
      .then((ps) => {
        if (live) {
          projects(ps)
          readFailed(undefined)
        }
      })
      .catch((e) => {
        if (live) {
          readFailed(e)
          projects(undefined)
        }
      })
    return () => {
      live = false
    }
  }, [revision])
  useLayoutEffect(() => {
    if (cfg) void win('show').catch(() => {})
  }, [!!cfg])
  usePaint(!!cfg, 'ready')
  usePaint(!!cfg && !!list, 'projects-ready')
  useEffect(() => {
    const off = on('desk-changed', refresh)
    const nav = on<string>('navigate', (p) =>
      p === 'about' ? go('settings', 'about') : go(p as Page),
    )
    const sync = on<boolean>('tray-sync-result', (ok) => notice(t(ok ? 'done' : 'syncNeedsReview')))
    return () => {
      off()
      nav()
      sync()
    }
  }, [])
  useEffect(() => {
    if (!toast) return
    const id = setTimeout(() => notice(''), 4500)
    return () => clearTimeout(id)
  }, [toast])
  const hotkey = cfg?.shortcuts.panel || 'CommandOrControl+K'
  useEffect(() => {
    const press = (e: KeyboardEvent) => {
      if (e.defaultPrevented || document.querySelector('dialog[open]')) return
      if (chord(e) === hotkey) {
        e.preventDefault()
        index(0)
        Q('')
        open(true)
        input.current?.focus()
      }
    }
    window.addEventListener('keydown', press)
    return () => window.removeEventListener('keydown', press)
  }, [hotkey])
  if (!cfg) return error ? <StartupError problem={message(t, error)} /> : null
  const c = cfg
  const active = c.sources.find((s) => s.id === c.active_source)
  const compact = c.prefs.collapsed
  const save = async (patch: Record<string, unknown>) => {
    try {
      const next = await call<Config>('update_config', { patch })
      config({ ...next, signed: c.signed })
    } catch (e) {
      fail(e)
      throw e
    }
  }
  const actions = [
    ...order.map((p) => ({ name: t(p), run: () => go(p) })),
    { name: t('about'), run: () => go('settings', 'about') },
    {
      name: t('refresh'),
      run: () => {
        refresh()
        go(page)
      },
    },
    { name: t('quit'), run: () => win('quit') },
  ].filter((a) => matches(query, a.name))
  const toastNode = toast ? (
    <div className="toast line" role="status">
      {toast}
      <button className="flat" onClick={() => notice('')}>
        <X />
      </button>
    </div>
  ) : null
  return (
    <Desk.Provider
      value={{
        c,
        t,
        projects: list ?? [],
        query: palette ? '' : query,
        page,
        active,
        selected,
        go,
        refresh,
        revision,
        notice,
        fail,
        save,
      }}
    >
      <div className={`frame ${compact ? 'compact' : ''}`}>
        <header
          className="titlebar"
          onMouseDown={(e) => {
            if (e.target === e.currentTarget && e.button === 0)
              void win(e.detail === 2 ? 'max' : 'drag')
          }}
        >
          <button
            className="flat"
            aria-label={t(compact ? 'expand' : 'collapse')}
            onClick={() => void save({ collapsed: !compact }).catch(() => {})}
          >
            <PanelLeft />
          </button>
          <ProductIcon />
          <strong>HMH Desk</strong>
          <div className="search">
            <Search />
            <input
              ref={input}
              type="search"
              placeholder={t('search')}
              aria-label={t('search')}
              value={query}
              onChange={(e) => {
                Q(e.target.value)
                index(0)
              }}
              onBlur={() => {
                if (palette) {
                  open(false)
                  Q('')
                }
              }}
              onKeyDown={(e) => {
                if (e.key === 'Escape') {
                  Q('')
                  open(false)
                  input.current?.blur()
                }
                if (!palette) return
                if (e.key === 'Enter') actions[cursor]?.run()
                if (e.key.startsWith('Arrow')) {
                  e.preventDefault()
                  index(
                    (cursor + (e.key === 'ArrowUp' ? -1 : 1) + actions.length) %
                      (actions.length || 1),
                  )
                }
              }}
            />
            <kbd>{hotkey.replace('CommandOrControl', isMac ? '⌘' : 'Ctrl')}</kbd>
            {palette && (
              <div className="palette">
                {actions.map(({ name, run }, i) => (
                  <button
                    aria-selected={i === cursor}
                    className="flat"
                    key={name}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={run}
                  >
                    {name}
                  </button>
                ))}
                {!actions.length && <Empty>{t('noMatch')}</Empty>}
              </div>
            )}
          </div>
          <div className="caption">
            {(['min', 'max', 'close'] as const).map((a, i) => (
              <button
                className={'flat ' + (i === 2 ? 'exit' : '')}
                aria-label={t(a)}
                key={a}
                onClick={() => win(a)}
              >
                {[<Minus />, <Square />, <X />][i]}
              </button>
            ))}
          </div>
        </header>
        <nav>
          {order.map((p) => {
            const Icon = pages[p]
            return (
              <button
                key={p}
                className={'flat ' + (p === 'settings' ? 'bottom' : '')}
                title={t(p)}
                aria-label={t(p)}
                aria-current={page === p ? 'page' : undefined}
                onClick={() => go(p)}
              >
                <Icon />
                {!compact && t(p)}
                {p === 'settings' && updates.update && <i className="dot accent" />}
                {p === 'vault' && list?.some((p) => pending(p) > 0) && <i className="dot warn" />}
              </button>
            )
          })}
        </nav>
        <main>
          {!c.sources.length && page !== 'settings' ? (
            <section className="setup card stack scroll">
              <ProductIcon />
              <h2>{t('start')}</h2>
              <p className="sub">{t('setupHint')}</p>
              <SourceForm />
            </section>
          ) : !list && (page === 'projects' || page === 'vault') ? (
            <Empty>
              {readError ? (
                <>
                  <p role="alert">{message(t, readError)}</p>
                  <button
                    onClick={() => {
                      readFailed(undefined)
                      refresh()
                    }}
                  >
                    {t('retry')}
                  </button>
                </>
              ) : (
                t('busy')
              )}
            </Empty>
          ) : page === 'projects' ? (
            <Projects />
          ) : page === 'hosts' ? (
            <Hosts />
          ) : page === 'vault' ? (
            <VaultView />
          ) : page === 'doctor' ? (
            <Doctor />
          ) : (
            <SettingsPage updates={updates} />
          )}
        </main>
        {(eventFailure || error) && (
          <div className="toast line" role="alert">
            {eventFailure ? t('eventsFailed') : message(t, error)}
            <button onClick={reload}>{t('reload')}</button>
          </div>
        )}
        {topLayer && toastNode ? createPortal(toastNode, topLayer) : toastNode}
      </div>
    </Desk.Provider>
  )
}
report('mounted')
createRoot(document.getElementById('root')!).render(
  <WindowBoundary>{isTray ? <Tray /> : <Main />}</WindowBoundary>,
)
