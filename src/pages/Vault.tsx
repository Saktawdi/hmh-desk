import { useEffect, useRef, useState } from 'react'
import {
  Plus,
  ShieldCheck,
  Trash2,
  FileText,
  Images,
  ChevronLeft,
  ChevronRight,
  FolderOpen,
  RefreshCw,
  Archive,
  File,
} from 'lucide-react'
import { call } from '../lib/ipc'
import { ApprovalCard, AuthorizationRecords } from '../components/Authorizations'
import {
  useDesk,
  useRead,
  matches,
  basename,
  pending,
  type Vault,
  type Credential,
  type Authorization,
  type PendingApproval,
  bytes,
} from '../lib/model'
import { Dot, Act, Confirm, Layer, Line, Tabs, Empty, Problem } from '../components/UI'
import CredentialEntry from '../components/CredentialEntry'
export default function VaultView() {
  const { t, projects, query, selected } = useDesk()
  const [tab, set] = useState('keys')
  const rows = projects.filter((p) => p.mode !== 'guest').sort((a, b) => pending(b) - pending(a))
  const [choice, select] = useState(selected || rows[0]?.path)
  const filtered = rows.filter((p) =>
    matches(
      query,
      p.path,
      ...(p.vault?.keys.flatMap((k) => [k.key, k.desc, k.type, k.origin]) || []),
    ),
  )
  const item =
    filtered.find((p) => p.path === choice) ||
    filtered[0] ||
    rows.find((p) => p.path === choice) ||
    rows[0]
  return (
    <>
      <div className="tools">
        <Tabs values={['keys', 'archives']} current={tab} select={set} />
      </div>
      {!item ? (
        <Empty>{t('noProjects')}</Empty>
      ) : (
        <div className="split">
          <aside className="scroll">
            {filtered.map((p) => (
              <button
                key={p.path}
                title={p.path}
                className="flat vaultProject"
                aria-pressed={p === item}
                onClick={() => select(p.path)}
              >
                <span className="line vaultProjectName">
                  <i className={`dot ${pending(p) ? 'err' : 'muted'}`} />
                  <strong className="cut flex-1">{basename(p.path)}</strong>
                </span>
                <span className="line vaultProjectStatus">
                  <span className="typeBadge">
                    {t('unarchivedCount', { count: p.uat_summary?.active_journeys || 0 })}
                  </span>
                  {!!p.uat_summary?.pending_keys && (
                    <span className="typeBadge attentionBadge">
                      {t('pendingKeysShort', { count: p.uat_summary.pending_keys })}
                    </span>
                  )}
                  {!!p.uat_summary?.pending_authorizations && (
                    <span className="typeBadge attentionBadge">
                      {t('pendingApprovalsShort', { count: p.uat_summary.pending_authorizations })}
                    </span>
                  )}
                  <small
                    title={p.uat_summary?.latest ? reportTime(p.uat_summary.latest) : undefined}
                  >
                    UAT · {t(p.uat_summary?.state || 'unchecked')}
                  </small>
                </span>
              </button>
            ))}
          </aside>
          <section className="scroll stack pb-6" key={item.path}>
            <code className="sub">{item.path}</code>
            {tab === 'keys' ? <Keys path={item.path} /> : <Reports path={item.path} />}
          </section>
        </div>
      )}
    </>
  )
}
function Keys({ path }: { path: string }) {
  const { t, query, refresh, notice, projects } = useDesk()
  const { data: v, error } = useRead<Vault>('uat_status', { path })
  const { data: authorizations, error: approvalError } = useRead<Authorization[]>(
    'uat_authorizations',
    { path },
    !error,
  )
  const [editing, edit] = useState<Credential | 'add'>()
  const [del, remove] = useState('')
  const [records, showRecords] = useState(false)
  const keys =
    v?.keys
      .filter((k) => matches(query, k.key, k.desc, k.type, k.origin, path))
      .sort((a, b) => Number(a.status === 'ready') - Number(b.status === 'ready')) || []
  const issue = error || v?.error
  const repairable = issue?.code === 'ERR_UAT_NOT_GITIGNORED' || (!issue && v && !v.initialized)
  const local = projects.find((project) => project.path === path)?.mode === 'local-only'
  const requests = authorizations?.filter(
    (item): item is PendingApproval['authorization'] => item.state === 'pending',
  )
  return (
    <>
      <div className="line flex-wrap">
        <Dot state={issue ? 'err' : v?.keys.some((k) => k.status === 'ready') ? 'ok' : 'muted'}>
          {t('keychain')} ·{' '}
          {t(issue ? 'error' : v?.keys.some((k) => k.status === 'ready') ? 'ready' : 'unchecked')}
        </Dot>
        <code title={v?.repo_id}>
          {t('shared')} · {v?.repo_id?.slice(0, 10) || '—'}
        </code>
      </div>
      <div className="stack repairBox">
        <Problem error={issue} />
        {repairable && (
          <>
            {!issue && <p className="sub">{t('uatNotInitialized')}</p>}
            <p className="sub">{t(local ? 'ignoreLocalHint' : 'ignoreTeamHint')}</p>
            <Act
              className="primary"
              run={async () => {
                const result = await call<{ target: string; fallback: boolean }>('uat_repair', {
                  path,
                })
                refresh()
                notice(
                  t(result.fallback ? 'uatIgnoreFallback' : 'uatRepaired', { file: result.target }),
                )
              }}
            >
              {t('repairUat')}
            </Act>
          </>
        )}
      </div>
      <div className="line">
        <button
          className="primary"
          disabled={!v?.initialized || !!issue}
          onClick={() => edit('add')}
        >
          <Plus />
          {t('newKey')}
        </button>
        <button disabled={!!error && !authorizations} onClick={() => showRecords(true)}>
          <ShieldCheck />
          {t('authorizationRecords')}
        </button>
      </div>
      <Problem error={approvalError} />
      {!!requests?.length && (
        <section className="stack">
          <h3>{t('pendingAuthorizations')}</h3>
          {requests.map((item) => (
            <ApprovalCard key={item.id} t={t} path={path} authorization={item} done={notice} />
          ))}
        </section>
      )}
      {editing && (
        <CredentialEntry
          path={path}
          field={editing === 'add' ? undefined : editing}
          close={() => edit(undefined)}
        />
      )}
      <div className="groupbox">
        {keys.map((k) => (
          <div
            key={k.key}
            className={`keyRow ${k.status === 'ready' ? '' : 'request'} ${
              k.status === 'type_mismatch' || k.status === 'origin_mismatch' ? 'mismatch' : ''
            }`}
          >
            <Line label={<code>{k.key}</code>} sub={k.desc}>
              <Dot
                state={
                  k.status === 'ready'
                    ? 'ok'
                    : k.status === 'type_mismatch' || k.status === 'origin_mismatch'
                      ? 'warn'
                      : 'err'
                }
              >
                {t(k.status)}
              </Dot>
              <button disabled={!!issue} onClick={() => edit(k)}>
                {t(k.status === 'missing' || k.status === 'corrupt' ? 'enter' : 'replace')}
              </button>
              <button
                className="flat"
                disabled={!!issue}
                title={t('delete')}
                onClick={() => remove(k.key)}
              >
                <Trash2 />
              </button>
            </Line>
            <div className="keyOrigin">
              <span className={`typeBadge ${k.status === 'type_mismatch' ? 'attentionBadge' : ''}`}>
                {k.status !== 'ready' && `${t('requestedType')} · `}
                {k.type}
              </span>
              <small>{t(k.status === 'ready' && k.origin ? 'boundOrigin' : 'targetOrigin')}</small>
              <code
                className={k.status === 'origin_mismatch' ? 'mismatchHint' : undefined}
                title={k.origin || ''}
              >
                {k.origin || t('noOrigin')}
              </code>
            </div>
            {(k.status === 'type_mismatch' || k.status === 'origin_mismatch') && (
              <small className="mismatchHint">
                {t(k.status === 'type_mismatch' ? 'typeMismatchHint' : 'originMismatchHint')}
              </small>
            )}
          </div>
        ))}
        {!issue && !keys.length && <Empty>{v ? t('empty') : t('busy')}</Empty>}
      </div>
      <small>{t('keyHint')}</small>
      {del && (
        <Confirm
          title={t('delete')}
          destructive
          close={() => remove('')}
          run={async () => {
            await call('uat_remove', { path, key: del })
            refresh()
            notice(t('done'))
          }}
        >
          {t('keyDelete', { name: del })}
        </Confirm>
      )}
      {records && (
        <AuthorizationRecords
          path={path}
          items={authorizations}
          error={approvalError}
          close={() => showRecords(false)}
        />
      )}
    </>
  )
}
type Report = { path: string; kind: string; bytes: number; time: number }
type JourneyBucket = {
  path: string
  name: string
  area: 'active' | 'archive'
  bytes: number
  time: number
  reports: number
  screenshots: number
  other: number
}
type ReportIndex = { files: Report[]; buckets: JourneyBucket[]; archive_revision: string | null }
const reportKind = (file: Report) =>
  file.kind === 'text'
    ? 'reportKind'
    : file.kind.startsWith('image/')
      ? 'screenshotKind'
      : 'otherKind'
const reportTime = (time: number) =>
  time ? new Date(time * 1000).toLocaleString(document.documentElement.lang) : '—'

function Reports({ path }: { path: string }) {
  const { t, refresh, query, notice } = useDesk()
  const { data, error } = useRead<ReportIndex>('reports', { path })
  const [creating, create] = useState(false)
  const [journey, setJourney] = useState('')
  const [area, setArea] = useState('live')
  const [selected, select] = useState<string>()
  const [filter, setFilter] = useState('all')
  const [archiving, archive] = useState<{
    bucket: JourneyBucket
    files: Report[]
    revision: string | null
  }>()
  const [keyword, setKeyword] = useState('')
  const current = data?.buckets.find((bucket) => bucket.path === selected)
  const files =
    data?.files.filter((file) => current && file.path.startsWith(`${current.path}/`)) || []
  const shown = files.filter(
    (file) =>
      (filter === 'all' || filter === reportKind(file)) && matches(query, basename(file.path)),
  )
  const buckets = data?.buckets.filter(
    (bucket) =>
      bucket.area === (area === 'live' ? 'active' : 'archive') &&
      (matches(query, bucket.name) ||
        data.files.some(
          (file) => file.path.startsWith(`${bucket.path}/`) && matches(query, basename(file.path)),
        )),
  )
  async function open(file: Report) {
    await call('open_uat_file', { path, file: file.path })
    refresh()
    notice(
      t(
        file.kind === 'text' && file.path.startsWith('active/')
          ? 'redactedAndOpened'
          : 'openedNative',
      ),
    )
  }
  function enter(bucket: JourneyBucket) {
    select(bucket.path)
    setFilter('all')
  }
  function prepareArchive(bucket: JourneyBucket) {
    if (!data) return
    archive({
      bucket,
      files: data.files.filter((file) => file.path.startsWith(`${bucket.path}/`)),
      revision: data.archive_revision,
    })
    setKeyword(bucket.name.replace(/[^\p{L}\p{N}-]/gu, '-').slice(0, 32))
  }
  const active = data?.buckets.filter((b) => b.area === 'active') || []
  const validKeyword = /^[\p{L}\p{N}-]{1,32}$/u.test(keyword.trim())
  const validTarget = active.length === 1 && active[0].path === archiving?.bucket.path
  const previewFiles = archiving?.files || []
  const stillCurrent = !!archiving?.revision && archiving.revision === data?.archive_revision
  return (
    <>
      <div className="line justify-between">
        <h3>{t('archives')}</h3>
        <button
          className="primary"
          disabled={!data}
          onClick={() => {
            setJourney('')
            create(true)
          }}
        >
          <Plus />
          {t('newJourney')}
        </button>
      </div>
      {creating && (
        <Layer
          title={t('newJourney')}
          close={() => create(false)}
          footer={
            <>
              <button onClick={() => create(false)}>{t('cancel')}</button>
              <Act
                className="primary"
                disabled={
                  !/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(journey.trim()) ||
                  active.some((b) => b.name !== journey.trim())
                }
                run={async () => {
                  await call('uat_init', { path, journey: journey.trim() })
                  refresh()
                  select(`active/${journey.trim()}`)
                  setArea('live')
                  setFilter('all')
                  create(false)
                  notice(t('done'))
                }}
              >
                {t('createJourney')}
              </Act>
            </>
          }
        >
          <label>
            {t('journey')}
            <input
              autoFocus
              maxLength={80}
              value={journey}
              onChange={(e) => setJourney(e.target.value)}
              placeholder="checkout-flow"
            />
          </label>
          <small>{t('journeyFormat')}</small>
          {!!active.length && (
            <p className="sub">
              {t('archiveFirst', { name: active.map((b) => b.name).join(', ') })}
            </p>
          )}
        </Layer>
      )}
      <div className="line reportFilters">
        <small>{t('journeyFilter')}</small>
        <Tabs
          values={['live', 'archived']}
          current={area}
          select={(value) => {
            setArea(value)
            select(undefined)
          }}
        />
        <button className="flat" title={t('refresh')} aria-label={t('refresh')} onClick={refresh}>
          <RefreshCw />
        </button>
        {current?.area === 'active' && (
          <button className="ml-auto" onClick={() => prepareArchive(current)}>
            <Archive />
            {t('archive')}
          </button>
        )}
      </div>
      <Problem error={error} />
      {current ? (
        <>
          <div className="line bucketBreadcrumb">
            <button className="flat" onClick={() => select(undefined)}>
              <ChevronLeft />
              {t('archives')}
            </button>
            <ChevronRight />
            <strong className="cut">{current.name}</strong>
            <Act
              className="flat ml-auto"
              run={() => call('reveal_uat_path', { path, file: current.path })}
            >
              <FolderOpen />
              {t('openFolder')}
            </Act>
          </div>
          <Tabs
            values={[
              'all',
              'reportKind',
              'screenshotKind',
              ...(files.some((file) => reportKind(file) === 'otherKind') ? ['otherKind'] : []),
            ]}
            current={filter}
            select={setFilter}
          />
          <div className="groupbox journeyFiles">
            {shown.map((file) => (
              <div key={file.path} className="row journeyFile">
                {file.kind.startsWith('image/') ? (
                  <Act
                    className="fileThumb"
                    aria-label={t('openFileNative', { file: basename(file.path) })}
                    run={() => open(file)}
                  >
                    <FileThumbnail path={path} file={file} />
                  </Act>
                ) : (
                  <span className="fileTypeIcon">
                    {file.kind === 'text' ? <FileText /> : <File />}
                  </span>
                )}
                <div className="flex-1 min-w-0">
                  <div className="line">
                    <span className={`typeBadge ${reportKind(file)}`}>{t(reportKind(file))}</span>
                    {file.kind === 'other' ? (
                      <strong className="cut" title={file.path}>
                        {basename(file.path)}
                      </strong>
                    ) : (
                      <Act className="flat fileName" title={file.path} run={() => open(file)}>
                        {basename(file.path)}
                      </Act>
                    )}
                  </div>
                  <small>
                    {reportTime(file.time)} · {bytes(file.bytes)}
                  </small>
                </div>
                {file.kind !== 'other' && (
                  <Act run={() => open(file)}>
                    {t(
                      file.kind === 'text' && file.path.startsWith('active/')
                        ? 'redactAndOpen'
                        : 'openNative',
                    )}
                  </Act>
                )}
                <Act
                  className="flat"
                  aria-label={t('revealFile', { file: basename(file.path) })}
                  title={t('showInFolder')}
                  run={() => call('reveal_uat_path', { path, file: file.path })}
                >
                  <FolderOpen />
                </Act>
              </div>
            ))}
            {!shown.length && <Empty>{t(files.length ? 'noMatch' : 'emptyJourney')}</Empty>}
          </div>
        </>
      ) : (
        <div className="journeyBuckets stack">
          {buckets?.map((bucket) => {
            const reports = data!.files.filter(
              (file) => file.kind === 'text' && file.path.startsWith(`${bucket.path}/`),
            )
            const report =
              reports.find((file) => file.path === `${bucket.path}/report.md`) ||
              reports.find((file) => basename(file.path).toLowerCase() === 'report.md') ||
              reports[0]
            return (
              <section className="card journeyBucket" key={bucket.path}>
                <div className="line bucketHeading">
                  <button className="flat flex-1 bucketTitle" onClick={() => enter(bucket)}>
                    <FolderOpen />
                    <strong className="cut">{bucket.name}</strong>
                    <ChevronRight />
                  </button>
                  <div className="line bucketActions">
                    <Act disabled={!report} run={() => open(report!)}>
                      <FileText />
                      {t(bucket.area === 'active' ? 'redactOpenReport' : 'openArchivedReport')}
                    </Act>
                    <Act run={() => call('reveal_uat_path', { path, file: bucket.path })}>
                      <FolderOpen />
                      {t('openFolder')}
                    </Act>
                    {bucket.area === 'active' && (
                      <button className="flat" onClick={() => prepareArchive(bucket)}>
                        <Archive />
                        {t('archive')}
                      </button>
                    )}
                  </div>
                </div>
                <div className="line flex-wrap bucketSummary">
                  <small>
                    {reportTime(bucket.time)} · {bytes(bucket.bytes)}
                  </small>
                  {bucket.reports > 0 && (
                    <span className="typeBadge reportKind">
                      {t('reportCount', { count: bucket.reports })}
                    </span>
                  )}
                  {bucket.screenshots > 0 && (
                    <span className="typeBadge screenshotKind">
                      {t('screenshotCount', { count: bucket.screenshots })}
                    </span>
                  )}
                  {bucket.other > 0 && (
                    <span className="typeBadge otherKind">
                      {t('otherCount', { count: bucket.other })}
                    </span>
                  )}
                  {!bucket.reports && !bucket.screenshots && !bucket.other && (
                    <small>{t('emptyJourney')}</small>
                  )}
                </div>
              </section>
            )
          })}
          {!buckets?.length && !error && <Empty>{t(data ? 'empty' : 'busy')}</Empty>}
        </div>
      )}
      <p className="sub">{t('nativeUatHint')}</p>
      {archiving && (
        <Layer
          title={t('archivePreview')}
          close={() => archive(undefined)}
          footer={
            <>
              <button onClick={() => archive(undefined)}>{t('cancel')}</button>
              <Act
                className="primary"
                disabled={!validKeyword || !validTarget || !stillCurrent}
                run={async () => {
                  await call('uat_archive', {
                    path,
                    journey: archiving.bucket.name,
                    keyword: keyword.trim(),
                    expected: archiving.revision,
                  })
                  refresh()
                  select(undefined)
                  archive(undefined)
                  setArea('archived')
                  notice(t('done'))
                }}
              >
                {t('confirmArchive')}
              </Act>
            </>
          }
        >
          <strong>{archiving.bucket.path}/</strong>
          <p>
            {t('archiveScope', {
              count: previewFiles.length,
              size: bytes(previewFiles.reduce((sum, file) => sum + file.bytes, 0)),
            })}
          </p>
          {!!previewFiles.length && (
            <ul className="archivePreview scroll">
              {previewFiles.map((file) => (
                <li key={file.path}>
                  <code>{file.path.slice(archiving.bucket.path.length + 1)}</code>
                </li>
              ))}
            </ul>
          )}
          {data && (!validTarget || !stillCurrent) && (
            <p className="problem">
              {t(
                !validTarget
                  ? 'singleJourney'
                  : !archiving.revision
                    ? 'archiveIncomplete'
                    : 'archiveChanged',
              )}
            </p>
          )}
          <label>
            {t('keyword')}
            <input
              autoFocus
              maxLength={32}
              value={keyword}
              onChange={(event) => setKeyword(event.target.value)}
            />
          </label>
          {validKeyword ? (
            <code className="path">{t('archiveTarget', { keyword: keyword.trim() })}</code>
          ) : (
            <p className="problem">{t('keywordRule')}</p>
          )}
          <p className="sub">{t('archivePreviewHint')}</p>
        </Layer>
      )}
    </>
  )
}

function FileThumbnail({ path, file }: { path: string; file: Report }) {
  const ref = useRef<HTMLSpanElement>(null)
  const [visible, setVisible] = useState(false)
  const { data } = useRead<string>('uat_thumbnail', { path, file: file.path }, visible)
  useEffect(() => {
    const observer = new IntersectionObserver(([entry]) => setVisible(entry.isIntersecting), {
      rootMargin: '100px',
    })
    if (ref.current) observer.observe(ref.current)
    return () => observer.disconnect()
  }, [])
  return <span ref={ref}>{data ? <img src={data} alt={basename(file.path)} /> : <Images />}</span>
}
