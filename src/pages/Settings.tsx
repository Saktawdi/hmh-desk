import { useState, useEffect, useRef } from 'react'
import {
  Plus,
  RefreshCw,
  Trash2,
  LockKeyhole,
  Globe,
  Terminal,
  GitBranch,
  Settings2,
  Download,
} from 'lucide-react'
import { useDesk, matches, type Source } from '../lib/model'
import { call, type Fault } from '../lib/ipc'
import type { Updates } from '../lib/updates'
import { Act, Dot, Line, Confirm, Layer, Tabs, Empty, ProductIcon, Problem } from '../components/UI'
import SourceForm from '../components/SourceForm'
import { chord } from '../lib/shortcut'
type Cli = {
  current: string | null
  latest: string | null
  asset: string
  available: boolean
}
function About({
  updates,
  sync,
  synced,
}: {
  updates: Updates
  sync: (id: string) => Promise<void>
  synced: string
}) {
  const { t, c, active } = useDesk()
  const [cli, set] = useState<Cli>()
  const [working, busy] = useState(false)
  const [cliError, setCliError] = useState<Fault>()
  const { status, progress, update, inspect, install } = updates
  const lock = useRef(false)
  async function check(upgrade = false) {
    if (lock.current) return
    lock.current = true
    busy(true)
    setCliError(undefined)
    try {
      set(
        await call<Cli>(
          upgrade ? 'update_cli_binary' : 'check_cli_update',
          upgrade ? { expected: cli?.latest } : {},
        ),
      )
    } catch (e) {
      setCliError(e as Fault)
    } finally {
      busy(false)
      lock.current = false
    }
  }
  useEffect(() => {
    void check()
  }, [])
  return (
    <>
      <h3>{t('about')}</h3>
      <section className="groupbox about" id="about">
        <Line
          label={
            <span className="line">
              <ProductIcon />
              hmh-desk · {t('desktop')}
            </span>
          }
          sub={
            <span className="line">
              <code>v{c.version}</code>
              <Dot
                state={
                  status === 'error'
                    ? 'err'
                    : update
                      ? 'accent'
                      : status === 'current'
                        ? 'ok'
                        : 'muted'
                }
              >
                {t(status, { version: update?.version })}
              </Dot>
            </span>
          }
        >
          <Act
            className={update ? 'primary' : ''}
            disabled={!c.signed || progress != null || status === 'busy'}
            run={() => (update ? install() : inspect())}
          >
            {update ? <Download /> : <RefreshCw />}
            {t(update ? 'download' : 'check')}
          </Act>
          {progress != null && <progress max={1} value={progress < 0 ? undefined : progress} />}
        </Line>
        <Line
          label={
            <span className="line">
              <Terminal />
              {t('cli')}
            </span>
          }
          sub={
            <span className="line" title={cli?.asset}>
              <code>
                {cli?.current ? `v${cli.current}` : t(cli ? 'notInstalled' : 'unchecked')}
              </code>
              <Dot state={cli?.available ? 'accent' : cli?.latest ? 'ok' : 'muted'}>
                {cli?.latest
                  ? `v${cli.latest} · ${t(cli.available ? 'pendingSync' : 'current')}`
                  : t(working ? 'busy' : cliError ? 'error' : 'unchecked')}
              </Dot>
            </span>
          }
        >
          <Act disabled={working} run={() => check(!!cli?.available)}>
            {cli?.available ? <Download /> : <RefreshCw />}
            {t(cli?.available ? (cli.current ? 'updateCli' : 'install') : 'check')}
          </Act>
          {working && <progress />}
        </Line>
        {cliError && (
          <div className="cliProblem">
            <Problem error={cliError} />
          </div>
        )}
        <Line
          label={
            <span className="line">
              <GitBranch />
              {t('activeSource')}
            </span>
          }
          sub={
            <span className="line">
              <code>
                {active?.id || '—'} · {active?.ref_pin || t('defaultRef')}
              </code>
              <Dot state={synced === 'synced' ? 'ok' : 'muted'}>{t(synced)}</Dot>
            </span>
          }
        >
          <Act disabled={!active} run={() => sync(active!.id)}>
            <RefreshCw />
            {t('sync')}
          </Act>
        </Line>
      </section>
    </>
  )
}
function Shortcuts() {
  const { c, t, save } = useDesk()
  const def = 'CommandOrControl+K'
  const [panel, p] = useState(c.shortcuts.panel || def)
  const [tray, g] = useState(c.shortcuts.tray || '')
  const [state, set] = useState(c.hotkey_error ? 'collision' : '')
  const dirty = panel !== (c.shortcuts.panel || def) || tray !== (c.shortcuts.tray || '')
  useEffect(() => {
    if (!dirty) {
      set(c.hotkey_error ? 'collision' : 'ready')
      return
    }
    let live = true
    set('busy')
    const id = setTimeout(
      () =>
        call('shortcut_check', { panel, tray }).then(
          () => live && set('ready'),
          () => live && set('collision'),
        ),
      180,
    )
    return () => {
      clearTimeout(id)
      live = false
    }
  }, [panel, tray, dirty, c.hotkey_error])
  return (
    <>
      <h3>{t('shortcuts')}</h3>
      <div className="groupbox">
        {['panel', 'tray'].map((k, i) => (
          <Line key={k} label={t(k)} sub={t('record')}>
            <input
              readOnly
              aria-label={t(k)}
              className="mono"
              value={
                (i ? tray : panel).replace(
                  'CommandOrControl',
                  /Mac/.test(navigator.platform) ? '⌘' : 'Ctrl',
                ) || t('unbound')
              }
              onKeyDown={(e) => {
                if (e.key === 'Tab') return
                e.preventDefault()
                e.stopPropagation()
                if (e.key === 'Backspace') {
                  if (i) g('')
                  else p(def)
                } else if (!['Shift', 'Meta', 'Control', 'Alt'].includes(e.key)) {
                  ;(i ? g : p)(chord(e.nativeEvent))
                }
              }}
            />
          </Line>
        ))}
        <Line
          label={
            <Dot state={state === 'collision' ? 'err' : state === 'busy' ? 'warn' : 'ok'}>
              {t(state || 'ready')}
            </Dot>
          }
        >
          <Act
            run={async () => {
              await save({ panel: def, tray: '' })
              p(def)
              g('')
              set('ready')
            }}
          >
            {t('reset')}
          </Act>
          <Act disabled={!dirty || state !== 'ready'} run={() => save({ panel, tray })}>
            {t('save')}
          </Act>
        </Line>
      </div>
    </>
  )
}
export default function SettingsPage({ updates }: { updates: Updates }) {
  const { c, t, query, active, save, refresh, notice, selected } = useDesk()
  const [edit, open] = useState<Source | 'add' | 'local'>()
  const [remove, ask] = useState('')
  const [states, set] = useState<Record<string, string>>({})
  const top = useRef<HTMLDivElement>(null)
  const sourceList = useRef<HTMLHeadingElement>(null)
  const rows = c.sources.filter((s) => matches(query, t('sources'), s.id, s.url, s.ref_pin))
  const settings = matches(query, t('appearance'), t('language'), t('theme'), t('accent'))
  const about = matches(query, t('about'), t('desktop'), 'hmh CLI', t('check'), active?.id)
  const keys = matches(query, t('shortcuts'), t('panel'), t('tray'))
  useEffect(() => {
    if (selected === 'about') top.current?.scrollTo(0, 0)
    if (selected === 'sources') sourceList.current?.scrollIntoView({ block: 'start' })
  }, [selected])
  async function sync(id: string) {
    await call('source_sync', { id })
    set((s) => ({ ...s, [id]: 'synced' }))
    notice(t('synced'))
    refresh()
  }
  return (
    <>
      <div className="tools justify-end">
        <button onClick={() => open('add')} className="primary">
          <Plus />
          {t('addSource')}
        </button>
      </div>
      <div className="stack scroll pb-8 settings" ref={top}>
        {about && (
          <About updates={updates} sync={sync} synced={states[active?.id || ''] || 'unchecked'} />
        )}
        {(rows.length > 0 || !query) && (
          <>
            <h3 ref={sourceList}>{t('sources')}</h3>
            <div className="groupbox">
              {rows.map((s) => (
                <Line
                  key={s.id}
                  label={
                    <span className="line">
                      {s.visibility === 'public' ? <Globe /> : <LockKeyhole />}
                      <span className="cut">{s.id}</span>
                      {active?.id === s.id && <Dot state="accent">{t('default')}</Dot>}
                    </span>
                  }
                  sub={
                    <code>
                      {s.url} · {s.ref_pin || t('defaultRef')}
                    </code>
                  }
                >
                  {active?.id !== s.id && (
                    <Act
                      run={async () => {
                        await call('source_use', { id: s.id })
                        refresh()
                      }}
                    >
                      {t('use')}
                    </Act>
                  )}
                  <Act
                    run={async () => {
                      await call('source_test', { id: s.id })
                      notice(t('done'))
                    }}
                  >
                    {t('test')}
                  </Act>
                  <Act run={() => sync(s.id)}>{t('sync')}</Act>
                  <button title={t('edit')} className="flat" onClick={() => open(s)}>
                    <Settings2 />
                  </button>
                  <button title={t('remove')} className="flat" onClick={() => ask(s.id)}>
                    <Trash2 />
                  </button>
                </Line>
              ))}
              {!rows.length && <Empty />}
            </div>
          </>
        )}
        {settings && (
          <>
            <h3>{t('appearance')}</h3>
            <div className="groupbox">
              <Line label={t('theme')}>
                <Tabs
                  values={['Light', 'Dark', 'System']}
                  current={c.theme}
                  select={(theme) => void save({ theme }).catch(() => {})}
                />
              </Line>
              <Line label={t('language')}>
                <select
                  aria-label={t('language')}
                  value={c.follow_language ? 'System' : c.language}
                  onChange={(e) => {
                    const lang = e.target.value
                    void save({
                      language:
                        lang === 'System'
                          ? navigator.language.startsWith('zh')
                            ? 'zh-CN'
                            : 'en-US'
                          : lang,
                      follow_language: lang === 'System',
                    }).catch(() => {})
                  }}
                >
                  <option value="System">{t('System')}</option>
                  <option value="zh-CN">简体中文</option>
                  <option value="en-US">English</option>
                </select>
              </Line>
              {c.accent && (
                <Line label={t('accent')}>
                  <input
                    aria-label={t('accent')}
                    type="checkbox"
                    checked={!!c.prefs.system_accent}
                    onChange={() =>
                      void save({
                        system_accent: !c.prefs.system_accent,
                      }).catch(() => {})
                    }
                  />
                </Line>
              )}
            </div>
          </>
        )}
        {keys && <Shortcuts />}
        {!keys && !settings && !about && !rows.length && <Empty>{t('noMatch')}</Empty>}
        <div>
          <button className="flat" onClick={() => call('window_action', { action: 'quit' })}>
            {t('quit')}
          </button>
        </div>
      </div>
      {edit && (
        <Layer
          title={t(typeof edit === 'string' ? 'addSource' : 'edit')}
          close={() => open(undefined)}
        >
          <SourceForm
            key={typeof edit === 'string' ? edit : `edit-${edit.id}`}
            source={typeof edit === 'string' ? undefined : edit}
            localOnly={edit === 'local'}
            addLocal={() => open('local')}
            close={() => {
              set({})
              open(undefined)
            }}
          />
        </Layer>
      )}
      {remove && (
        <Confirm
          title={t('remove')}
          destructive
          close={() => ask('')}
          run={async () => {
            await call('source_remove', { id: remove })
            refresh()
          }}
        >
          {t('removeSource', { name: remove })}
        </Confirm>
      )}
    </>
  )
}
