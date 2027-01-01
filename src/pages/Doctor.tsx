import { useState } from 'react'
import { ArrowRightLeft, ArrowRight, Download, RefreshCw, Settings2 } from 'lucide-react'
import { call, pick } from '../lib/ipc'
import { useDesk, useRead, hostName, basename, matches, bytes, internalSource } from '../lib/model'
import { Dot, Act, Confirm, Layer, Line, Tabs, Empty, Problem, Folder } from '../components/UI'
type Report = {
  caches: { tool: string; exists: boolean; system_disk: boolean; bytes?: number; path: string }[]
  mcp: { host: string; status: string }[]
  error?: string
}
export default function Doctor() {
  const { t, refresh, projects, active } = useDesk()
  const [tab, set] = useState('infra')
  const [path, select] = useState('')
  return (
    <>
      <div className="tools">
        <Tabs values={['infra', 'flywheel']} current={tab} select={set} />
        <div className="flex-1" />
        {tab === 'infra' && (
          <select value={path} onChange={(e) => select(e.target.value)}>
            <option value="">{t('System')}</option>
            {projects
              .filter((p) => p.mode !== 'guest')
              .map((p) => (
                <option value={p.path} key={p.path}>
                  {basename(p.path)}
                </option>
              ))}
          </select>
        )}
        <button title={t('refresh')} onClick={refresh}>
          <RefreshCw />
        </button>
      </div>
      <section className="stack scroll pb-6">
        <ol className="flywheelSteps" aria-label={t('flywheel')}>
          <li>{t('flywheelStep1')}</li>
          <li>
            <ArrowRight />
            {t('flywheelStep2')}
          </li>
          <li>
            <ArrowRight />
            <span>
              {t('flywheelStep3Export')} / {t('flywheelStep3Apply')}
            </span>
          </li>
        </ol>
        {tab === 'infra' ? <Infra path={path} /> : <Flywheel key={active?.id} />}
      </section>
    </>
  )
}
function commands(root: string, tools: string[]) {
  const windows = /Win/.test(navigator.platform)
  const variables: Record<string, string> = {
    playwright: 'PLAYWRIGHT_BROWSERS_PATH',
    uv: 'UV_CACHE_DIR',
    npm: 'NPM_CONFIG_CACHE',
    pnpm: 'PNPM_STORE_DIR',
    cargo: 'CARGO_HOME',
    pip: 'PIP_CACHE_DIR',
  }
  if (/[\r\n]/.test(root)) throw { code: 'ERR_UNSAFE_PATH' }
  return Array.from(new Set(tools.map((s) => (s === 'cargo-git' ? 'cargo' : s))))
    .filter((k) => variables[k])
    .map((k) => {
      const v = variables[k]
      const dest = root + (windows ? '\\' : '/') + k
      return windows
        ? `[Environment]::SetEnvironmentVariable('${v}', '${dest.replaceAll("'", "''")}', 'User')`
        : `export ${v}='${dest.replaceAll("'", `'"'"'`)}'`
    })
    .join('\n')
}
function Infra({ path }: { path: string }) {
  const { query, t } = useDesk()
  const { data, error } = useRead<Report>('doctor', { path: path || null })
  const [script, show] = useState('')
  const caches = (data?.caches || [])
    .filter((c) => c.exists && c.system_disk && matches(query, c.tool, c.path))
    .sort((a, b) => (b.bytes || 0) - (a.bytes || 0))
  return (
    <>
      <Problem error={error || (data?.error ? { code: data.error } : undefined)} />
      {!data && !error && <progress />}
      <div className="line justify-between">
        <h3>{t('cache')}</h3>
        <Act
          disabled={!caches.length}
          run={async () => {
            const dir = await pick('cache')
            if (dir)
              show(
                commands(
                  dir,
                  caches.map((c) => c.tool),
                ),
              )
          }}
        >
          <ArrowRightLeft />
          {t('migrate')}
        </Act>
      </div>
      <div className="groupbox">
        {caches.map((c) => (
          <Line key={c.tool} label={c.tool} sub={<code>{c.path}</code>}>
            <code>{bytes(c.bytes)}</code>
          </Line>
        ))}
        {data && !caches.length && <Empty />}
      </div>
      <h3>{t('mcp')}</h3>
      {data?.mcp.map((m) => (
        <Mcp key={m.host} id={m.host} status={m.status} />
      ))}
      {script && (
        <Layer drawer title={t('migrate')} close={() => show('')}>
          <p>{t('manual')}</p>
          <pre className="card select-all">{script}</pre>
        </Layer>
      )}
    </>
  )
}
function Mcp({ id, status }: { id: string; status: string }) {
  const { t, query, refresh, notice } = useDesk()
  const valid = status === 'VALID'
  const { data, error } = useRead<{
    servers: { name: string; enabled: boolean }[]
    revision: string
  }>('validate_mcp', { id }, valid)
  const [change, select] = useState<{ name: string; enabled: boolean; revision: string }>()
  const servers = data?.servers.filter((s) => matches(query, s.name, id, hostName(id)))
  if (query && !servers?.length && !matches(query, id, hostName(id))) return null
  return (
    <div className="groupbox">
      <Line label={hostName(id)}>
        <Dot state={valid ? 'ok' : status === 'MISSING' ? 'muted' : 'err'}>{t(status)}</Dot>
      </Line>
      <Problem error={error} />
      {servers?.map((s) => (
        <Line key={s.name} label={<code>{s.name}</code>}>
          <input
            type="checkbox"
            role="switch"
            aria-label={s.name}
            checked={s.enabled}
            onChange={() => select({ ...s, enabled: !s.enabled, revision: data!.revision })}
          />
        </Line>
      ))}
      {change && (
        <Confirm
          title={t('mcp')}
          close={() => select(undefined)}
          run={async () => {
            await call('write_mcp', { id, ...change, replace: true })
            refresh()
            notice(t('done'))
          }}
        >
          {t('mcpConfirm', { name: change.name })}
        </Confirm>
      )}
    </div>
  )
}
type Batch = {
  entries: number
  skipped: number
  diff: string
  preview: string
  writable: boolean
  candidates: { id: string }[]
}
function Flywheel() {
  const { t, active, refresh, notice, query, go } = useDesk()
  const [checkout, choose] = useState('')
  const [reviewed, review] = useState('')
  const cached = active?.type === 'local' && internalSource(active.url)
  const writable = active?.visibility === 'private' && active.writable && !cached
  const directory = writable && active.type === 'git' ? checkout || null : null
  const { data: batch, error } = useRead<Batch>('flywheel_preview', { checkout: directory })
  const apply = writable && batch?.writable
  async function run(batch: Batch) {
    const result = await call<Batch | null>('flywheel', {
      checkout: directory,
      apply: apply ? batch.preview : null,
      export: !apply,
      selected: batch.candidates.map((item) => item.id),
    })
    if (!result) return
    review('')
    notice(t('done'))
    refresh()
  }
  return (
    <>
      <div className="card stack flywheelActions">
        <div className="line flex-wrap">
          <h3 className="flex-1 cut">LESSONS.md · {active?.id}</h3>
          <button onClick={() => go('settings', 'sources')}>
            <Settings2 />
            {t('openSourceSettings')}
          </button>
          <Act
            className="primary"
            disabled={!batch?.entries || reviewed !== batch.preview || !!query}
            run={() => run(batch!)}
          >
            {!apply && <Download />}
            {t(apply ? 'applyAll' : 'export')}
          </Act>
        </div>
        {!writable && <p className="sub">{t(cached ? 'writableCacheRisk' : 'readOnlyExport')}</p>}
        {active?.type === 'git' && writable && (
          <>
            <strong>{t('checkout')}</strong>
            <Folder
              purpose="checkout"
              value={checkout}
              onSelect={(p) => {
                choose(p)
                review('')
              }}
            />
          </>
        )}
      </div>
      <Problem error={error} />
      {!batch && !error && <progress />}
      {batch && !batch.entries && (
        <div className="card flywheelEmpty">
          <h3>{t('noLessons')}</h3>
          <p className="sub">{t('emptyFlywheel')}</p>
          {!!batch.skipped && <small>{t('entries', { count: 0, skipped: batch.skipped })}</small>}
          <button onClick={refresh}>
            <RefreshCw />
            {t('refresh')}
          </button>
        </div>
      )}
      {batch && !!batch.entries && (
        <section className="stack">
          <h3>{t('entries', { count: batch.entries, skipped: batch.skipped })}</h3>
          <pre className="card">
            {batch.diff
              .split('\n')
              .filter((l) => matches(query, l))
              .map((l, i) => (
                <div className={l.startsWith('+') ? 'add' : ''} key={i}>
                  {l}
                </div>
              ))}
          </pre>
          <label className="line">
            <input
              type="checkbox"
              disabled={!!query}
              checked={reviewed === batch.preview}
              onChange={(e) => review(e.target.checked ? batch.preview : '')}
            />
            {t(query ? 'reviewAll' : 'batch')}
          </label>
        </section>
      )}
    </>
  )
}
