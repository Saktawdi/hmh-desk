import { useState } from 'react'
import { Blocks, History, Plus, RefreshCw, Trash2 } from 'lucide-react'
import { call, type Fault } from '../lib/ipc'
import { useDesk, useRead, hostName, matches, bytes, type Host } from '../lib/model'
import { Dot, Act, Confirm, Layer, Line, Tabs, Empty, Problem, Folder } from '../components/UI'
type Status = { items: Record<string, string> }
export default function Hosts() {
  const { t, query } = useDesk()
  const [add, show] = useState(false)
  const { data, error } = useRead<Record<string, Host>>('hosts')
  const sizes = useRead<Record<string, number | null>>('skills')
  const [id, select] = useState('codex')
  const { c } = useDesk()
  const status = useRead<Status>('global_status', { id, copy: c.prefs.copy?.[id] || false })
  const entries = Object.entries(data || {}).sort(
    ([a], [b]) =>
      ['codex', 'claude', 'antigravity'].indexOf(a) - ['codex', 'claude', 'antigravity'].indexOf(b),
  )
  return (
    <>
      <div className="tools">
        <button className="primary" onClick={() => show(true)}>
          <Plus />
          {t('custom')}
        </button>
      </div>
      <div className="scroll stack pb-6">
        <Problem error={error} />
        <div className="hostgrid">
          {entries
            .filter(([id, h]) => matches(query, id, hostName(id), h.rule, h.skills))
            .map(([id, h]) => (
              <HostCard key={id} id={id} host={h} />
            ))}
        </div>
        <div className="line justify-between">
          <h3>{t('skills')}</h3>
          <select value={id} onChange={(e) => select(e.target.value)}>
            {entries.map(([k]) => (
              <option key={k} value={k}>
                {hostName(k)}
              </option>
            ))}
          </select>
        </div>
        <Problem error={sizes.error || status.error} />
        <div className="groupbox">
          {Object.entries(sizes.data || {})
            .filter(([name]) => matches(query, name, hostName(id)))
            .map(([name, n]) => {
              const v = status.data?.items[name]
              return (
                <Line key={name} label={<code>{name}</code>}>
                  <code>{bytes(n)}</code>
                  <Dot state={v === 'CURRENT' && n ? 'ok' : v === 'CONFLICT' ? 'err' : 'warn'}>
                    {t(v || 'unknown')}
                  </Dot>
                </Line>
              )
            })}
        </div>
      </div>
      {add && <Mapping close={() => show(false)} />}
    </>
  )
}
function HostCard({ id, host }: { id: string; host: Host }) {
  const { c, t, refresh, save, notice } = useDesk()
  const copy = c.prefs.copy?.[id] || false
  const [conflicts, resolve] = useState<string[]>([])
  const [mode, show] = useState('')
  const [recommend, hint] = useState(false)
  const { data, error } = useRead<Status>('global_status', { id, copy })
  const states = Object.values(data?.items || {})
  const ok = states.length && states.every((v) => v === 'CURRENT')
  const conflict = states.includes('CONFLICT')
  async function sync(replace = false) {
    try {
      await call('global_sync', { id, copy, replace })
      notice(t('done'))
      refresh()
    } catch (e) {
      const f = e as Fault
      if (f.params?.reason === 'SYMLINK_PRIVILEGE') {
        hint(true)
        return
      }
      if (!replace && f.code === 'ERR_CONFLICT') {
        resolve((f.params?.items as string[]) || [])
        show('conflict')
        return
      }
      throw e
    }
  }
  return (
    <section className="card stack">
      <div className="line">
        <Blocks />
        <h3 className="flex-1 cut">{hostName(id)}</h3>
        <Dot state={ok ? 'ok' : conflict ? 'err' : 'warn'}>
          {t(ok ? 'synced' : conflict ? 'CONFLICT' : 'MISSING')}
        </Dot>
      </div>
      <div className="flex-1">
        <pre>{host.rule}</pre>
        <pre className="sub">{host.skills}</pre>
      </div>
      <Problem error={error} />
      {recommend && !copy && <p className="accentText">{t('recommend')}</p>}
      <Tabs
        values={['link', 'copy']}
        current={copy ? 'copy' : 'link'}
        select={(v) => void save({ copy: [id, v === 'copy'] }).catch(() => {})}
      />
      <div className="line">
        <Act run={() => sync()}>
          <RefreshCw />
          {t('sync')}
        </Act>
        <button className="flat" title={t('backups')} onClick={() => show('backups')}>
          <History />
          {t('backups')}
        </button>
        {c.custom_hosts[id] && (
          <button title={t('remove')} className="flat" onClick={() => show('remove')}>
            <Trash2 />
          </button>
        )}
      </div>
      {mode === 'conflict' && (
        <Layer
          title={t('conflict')}
          close={() => show('')}
          footer={
            <>
              <button onClick={() => show('')}>{t('keep')}</button>
              <Act
                className="primary"
                run={async () => {
                  await sync(true)
                  show('')
                }}
              >
                {t('overwrite')}
              </Act>
            </>
          }
        >
          <pre>{conflicts.join('\n')}</pre>
        </Layer>
      )}
      {mode === 'backups' && <Backups id={id} close={() => show('')} />}
      {mode === 'remove' && (
        <Confirm
          title={t('remove')}
          close={() => show('')}
          run={async () => {
            await call('custom_host', { id, folder: null, rule: '', skills: '', mcp: '' })
            refresh()
          }}
        >
          {t('removeHost', { name: id })}
        </Confirm>
      )}
    </section>
  )
}
function Backups({ id, close }: { id: string; close: () => void }) {
  const { t, refresh, notice } = useDesk()
  const { data, error } = useRead<string[]>('global_backups', { id })
  const [file, choose] = useState('')
  return (
    <Layer drawer title={`${hostName(id)} · ${t('backups')}`} close={close}>
      <Problem error={error} />
      {!data?.length && !error && <Empty />}
      {data?.map((f) => (
        <Line key={f} label={<code>{f}</code>}>
          <button onClick={() => choose(f)}>{t('rollback')}</button>
        </Line>
      ))}
      {file && (
        <Confirm
          title={t('rollback')}
          close={() => choose('')}
          run={async () => {
            await call('global_rollback', { id, file })
            refresh()
            notice(t('done'))
            close()
          }}
        >
          {t('rollbackAsk', { name: file })}
        </Confirm>
      )}
    </Layer>
  )
}
function Mapping({ close }: { close: () => void }) {
  const { t, refresh } = useDesk()
  const [folder, select] = useState('')
  const [values, set] = useState({ name: '', rule: 'AGENTS.md', folder: 'skills', mcp: 'mcp.json' })
  return (
    <Layer
      title={t('custom')}
      close={close}
      footer={
        <Act
          className="primary"
          disabled={!folder || !values.name.trim()}
          run={async () => {
            await call('custom_host', {
              id: values.name.trim(),
              folder,
              rule: values.rule,
              skills: values.folder,
              mcp: values.mcp,
            })
            refresh()
            close()
          }}
        >
          {t('save')}
        </Act>
      }
    >
      <Folder purpose="host" value={folder} onSelect={select} />
      {Object.entries(values).map(([k, v]) => (
        <label key={k}>
          {t(k)}
          <input value={v} onChange={(e) => set({ ...values, [k]: e.target.value })} />
        </label>
      ))}
    </Layer>
  )
}
