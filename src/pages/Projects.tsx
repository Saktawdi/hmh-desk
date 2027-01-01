import { useRef, useState } from 'react'
import {
  ArrowUpRight,
  ChevronRight,
  Columns3,
  FolderGit2,
  List,
  LockKeyhole,
  Plus,
  RefreshCw,
  ShieldCheck,
  Trash2,
  Globe,
  Ellipsis,
  Pencil,
  Copy,
  FolderOpen,
  GripVertical,
} from 'lucide-react'
import { call } from '../lib/ipc'
import {
  basename,
  pending,
  useDesk,
  useRead,
  matches,
  type Project,
  type Status,
  type BoardView,
  type WorkflowState,
} from '../lib/model'
import { Act, Confirm, Dot, Empty, Folder, Layer, Line, Problem } from '../components/UI'
const modes = ['new', 'existing', 'local-only', 'guest']
const groups = ['attention', 'active', 'stable', 'guest']
const workflowStates: WorkflowState[] = ['todo', 'doing', 'review', 'complete']
const instructionLimitKiB = 32
const drift = (p: Project) =>
  p.status?.files.some((f) => !['UP_TO_DATE', 'DRIFT_LOCAL'].includes(f.state))
const over = (p: Project) => (p.budget?.bytes || 0) >= 6144
const group = (p: Project) =>
  p.mode === 'guest'
    ? 'guest'
    : drift(p) || over(p) || pending(p) || p.error
      ? 'attention'
      : p.stage === 'Production'
        ? 'stable'
        : 'active'
function Metrics({ p }: { p: Project }) {
  const { t } = useDesk()
  const b = p.budget?.bytes
  const local = p.status?.files.some((f) => f.state === 'DRIFT_LOCAL')
  const n = pending(p)
  return (
    <>
      {p.mode === 'guest' ? (
        <small>{t('guestHint')}</small>
      ) : (
        <>
          <div>
            <div className="line justify-between budget">
              <small>{t('instructions')}</small>
              <code>
                {b == null ? '—' : (b / 1024).toFixed(1)} / {instructionLimitKiB} KiB
              </code>
            </div>
            <div className="meter">
              <div
                className={b != null && b > 8192 ? 'err' : over(p) ? 'warn' : 'ok'}
                style={{
                  width: `${Math.min(100, ((b ?? 0) * 100) / (instructionLimitKiB * 1024))}%`,
                }}
              />
            </div>
          </div>
          <div className="signals">
            <Dot state={p.error ? 'err' : drift(p) ? 'warn' : local ? 'muted' : 'ok'}>
              {t(p.error ? 'error' : drift(p) ? 'drift' : local ? 'DRIFT_LOCAL' : 'clean')}
            </Dot>
            <Dot state={n ? 'warn' : p.uat_summary?.state === 'error' ? 'err' : 'muted'}>
              UAT · {t(p.uat_summary?.state || 'unchecked')}
            </Dot>
            {!!p.uat_summary?.active_journeys && (
              <span className="typeBadge">
                {t('unarchivedCount', { count: p.uat_summary.active_journeys })}
              </span>
            )}
            {!!n && (
              <span className="typeBadge attentionBadge">{t('pendingUatCount', { count: n })}</span>
            )}
          </div>
        </>
      )}
    </>
  )
}
export default function Projects() {
  const { c, t, projects, query, active, save, go, refresh, selected, notice } = useDesk()
  const [filter, setFilter] = useState('all')
  const [detail, view] = useState<string | undefined>(selected)
  const [wizard, init] = useState(false)
  const [editing, edit] = useState<string>()
  const [dragging, drag] = useState<string>()
  const [dropTarget, target] = useState<string>()
  const [moving, move] = useState(false)
  const moveLock = useRef(false)
  const p = projects.find((p) => p.path === detail)
  const boardView = c.prefs.board_view ?? (c.prefs.by_mode ? 'mode' : 'health')
  const mode = boardView === 'mode'
  const workflow = boardView === 'workflow'
  const state = (p: Project): WorkflowState => {
    const saved = c.prefs.workflow?.[p.path]
    return saved && workflowStates.includes(saved) ? saved : 'todo'
  }
  async function changeState(path: string, next: WorkflowState) {
    const project = projects.find((p) => p.path === path)
    if (!project || state(project) === next || moveLock.current) return
    moveLock.current = true
    move(true)
    try {
      await save({ workflow: { path, state: next } })
      notice(
        t('workflowMoved', {
          name: basename(path),
          state: t(`workflow_${next}`),
        }),
      )
    } catch {
      // save reports the error and preserves the last persisted configuration.
    } finally {
      moveLock.current = false
      move(false)
    }
  }
  const list = c.prefs.list
  const visible = projects.filter(
    (p) =>
      matches(
        query,
        p.path,
        p.version,
        p.source_id,
        t(p.mode),
        t(group(p)),
        workflow ? t(`workflow_${state(p)}`) : undefined,
      ) &&
      (filter === 'all' ||
        filter === p.mode ||
        (filter === 'drift' && drift(p)) ||
        (filter === 'pending' && pending(p)) ||
        (filter === 'budget' && over(p))),
  )
  const behind = projects.some(
    (p) =>
      p.source_id === active?.id && p.status && p.status.baseline_commit !== p.status.latest_commit,
  )
  return (
    <>
      <div className="tools">
        <button className="flat source" title={active?.id} onClick={() => go('settings')}>
          {active?.visibility === 'public' ? <Globe /> : <LockKeyhole />}
          <span>{active?.id}</span>
          {behind && <i className="dot err" title={t('pendingSync')} />}
        </button>
        <select aria-label={t('filter')} value={filter} onChange={(e) => setFilter(e.target.value)}>
          {['all', 'drift', 'budget', 'pending', ...modes].map((k) => (
            <option value={k} key={k}>
              {t(k)}
            </option>
          ))}
        </select>
        {!list && (
          <select
            aria-label={t('board')}
            value={boardView}
            disabled={moving || !!dragging}
            onChange={(e) =>
              void save({
                board_view: e.target.value as BoardView,
                by_mode: e.target.value === 'mode',
              }).catch(() => {})
            }
          >
            <option value="workflow">{t('byWorkflow')}</option>
            <option value="health">{t('byHealth')}</option>
            <option value="mode">{t('byMode')}</option>
          </select>
        )}
        <div className="flex-1" />
        <button className="flat" title={t('refresh')} onClick={refresh}>
          <RefreshCw />
        </button>
        <div className="tabs">
          {[Columns3, List].map((Icon, i) => (
            <button
              key={i}
              aria-pressed={!!list === !!i}
              title={t(i ? 'list' : 'board')}
              onClick={() => void save({ list: !!i }).catch(() => {})}
            >
              <Icon />
            </button>
          ))}
        </div>
        <button className="primary" onClick={() => init(true)}>
          <Plus />
          {t('addProject')}
        </button>
      </div>
      {!list && workflow && <small className="workflowHint">{t('workflowHint')}</small>}
      {!visible.length ? (
        <Empty>
          <FolderGit2 className="bigIcon" />
          {t(projects.length ? 'noMatch' : 'noProjects')}
        </Empty>
      ) : list ? (
        <section className="scroll pb-5">
          <div className="groupbox">
            {visible.map((p) => (
              <div key={p.path} className="row projectRow">
                <button className="flat" title={p.path} onClick={() => view(p.path)}>
                  <FolderGit2 />
                  <strong className="cut">{basename(p.path)}</strong>
                </button>
                <code>{p.version || '—'}</code>
                <small>{t(p.mode)}</small>
                <Metrics p={p} />
                <ProjectMenu edit={() => edit(p.path)} />
              </div>
            ))}
          </div>
        </section>
      ) : (
        <section className="board scroll">
          {(workflow ? workflowStates : mode ? modes : groups).map((g, i) => {
            const rows = visible.filter(
              (p) => (workflow ? state(p) : mode ? p.mode : group(p)) === g,
            )
            return (
              <div
                className={`lane ${workflow && dropTarget === g ? 'dropTarget' : ''}`}
                key={g}
                data-workflow={workflow ? g : undefined}
                onDragOver={(event) => {
                  if (!workflow || !dragging || moving) return
                  event.preventDefault()
                  event.dataTransfer.dropEffect = 'move'
                  target(g)
                }}
                onDragLeave={(event) => {
                  if (!event.currentTarget.contains(event.relatedTarget as Node | null))
                    target(undefined)
                }}
                onDrop={(event) => {
                  if (!workflow || !dragging) return
                  event.preventDefault()
                  void changeState(dragging, g as WorkflowState)
                  drag(undefined)
                  target(undefined)
                }}
              >
                <header className="line">
                  <i
                    className={`dot ${workflow ? ['muted', 'accent', 'warn', 'ok'][i] : mode ? 'muted' : ['warn', 'accent', 'ok', 'muted'][i]}`}
                  />
                  <strong>{t(workflow ? `workflow_${g}` : g)}</strong>
                  <code>{rows.length}</code>
                </header>
                {rows.map((p) => (
                  <article
                    className={`card project ${dragging === p.path ? 'dragging' : ''}`}
                    key={p.path}
                    title={p.path}
                    draggable={workflow && !moving}
                    onDragStart={(event) => {
                      if (!workflow || moving) {
                        event.preventDefault()
                        return
                      }
                      event.dataTransfer.effectAllowed = 'move'
                      event.dataTransfer.setData('application/x-hmh-project', 'workflow')
                      drag(p.path)
                    }}
                    onDragEnd={() => {
                      drag(undefined)
                      target(undefined)
                    }}
                  >
                    <div className="line">
                      {workflow && (
                        <GripVertical className="dragGrip" aria-label={t('dragProject')} />
                      )}
                      <button className="flat projectTitle flex-1" onClick={() => view(p.path)}>
                        <FolderGit2 />
                        <strong className="cut flex-1">{basename(p.path)}</strong>
                        <ArrowUpRight />
                      </button>
                      <ProjectMenu edit={() => edit(p.path)} />
                    </div>
                    <div className="line justify-between">
                      <code>{p.version || '—'}</code>
                      <small>{t(p.mode)}</small>
                    </div>
                    <Metrics p={p} />
                    {workflow && (
                      <select
                        className="workflowStatus"
                        aria-label={t('workflowStatusFor', {
                          name: basename(p.path),
                        })}
                        value={state(p)}
                        disabled={moving}
                        onChange={(event) =>
                          void changeState(p.path, event.target.value as WorkflowState)
                        }
                      >
                        {workflowStates.map((s) => (
                          <option key={s} value={s}>
                            {t(`workflow_${s}`)}
                          </option>
                        ))}
                      </select>
                    )}
                  </article>
                ))}
                {!rows.length && <div className="empty">—</div>}
              </div>
            )
          })}
        </section>
      )}
      {wizard && <Wizard close={() => init(false)} />}
      {p && <Details p={p} close={() => view(undefined)} />}
      {editing && projects.find((project) => project.path === editing) && (
        <EditProject
          p={projects.find((project) => project.path === editing)!}
          close={() => edit(undefined)}
        />
      )}
    </>
  )
}
interface Probe {
  restore_revision?: string
  git: boolean
  root: boolean
  remote: boolean
  agents: boolean
  ignored: boolean
  slots: Record<string, string | null>
  versions: { file: string; version: string }[]
}
function Wizard({
  close,
  initial,
}: {
  close: () => void
  initial?: { path: string; mode: string; stage: string; ssot: string }
}) {
  const { t, refresh, notice } = useDesk()
  const [step, next] = useState(0)
  const [path, choose] = useState(initial?.path || '')
  const [mode, set] = useState(initial?.mode || 'new')
  const [stage, level] = useState(initial?.stage || 'MVP')
  const [spec, withSpec] = useState(false)
  const [pub, publish] = useState(false)
  const [agree, ok] = useState(false)
  const [version, ssot] = useState(initial?.ssot || '')
  const { data: p, error } = useRead<Probe>('project_probe', { path }, !!path)
  const guest = mode === 'guest'
  const privateOnly = mode === 'local-only'
  const open = pub && !privateOnly && !guest
  const create = [
    !p?.agents && 'AGENTS.md',
    !p?.slots.architecture && stage !== 'Prototype' && 'ARCHITECTURE.md',
    !p?.slots.lessons && 'LESSONS.md',
    !p?.slots.changelog && 'CHANGELOG.md',
    spec && !p?.slots.spec && 'openspec/config.yaml',
  ].filter(Boolean) as string[]
  const exclude = open
    ? [...(create.includes('LESSONS.md') ? ['LESSONS.md'] : []), 'uat-report/', 'openspec/changes/']
    : privateOnly
      ? create.map((n) => (n.startsWith('openspec/') ? 'openspec/' : n))
      : []
  return (
    <Layer
      title={t('addProject')}
      wide
      close={close}
      footer={
        <>
          <button onClick={() => (step ? next(step - 1) : close())}>
            {t(step ? 'back' : 'cancel')}
          </button>
          <Act
            className="primary"
            disabled={
              !p || (step > 0 && ((open && (!agree || !p.root)) || (privateOnly && !p.root)))
            }
            run={async () => {
              if (step < 2 && !p?.restore_revision) {
                next(step + 1)
                return
              }
              await call('project_init', {
                path,
                opt: {
                  mode,
                  stage,
                  with_openspec: spec,
                  public: open,
                  version_ssot: version.trim() || null,
                },
                probe: p,
              })
              refresh()
              notice(t('done'))
              close()
            }}
          >
            {t(p?.restore_revision ? 'restoreProject' : step === 2 ? 'write' : 'next')}
          </Act>
        </>
      }
    >
      {!p?.restore_revision && (
        <div className="line steps">
          {['probe', 'strategy', 'preview'].map((s, i) => (
            <strong key={s} className={step === i ? 'accentText' : ''}>
              {i + 1}　{t(s)}
            </strong>
          ))}
        </div>
      )}
      <FolderHeader
        path={path}
        set={(v) => {
          choose(v)
          ok(false)
        }}
        editable={!step && !initial}
      />
      <Problem error={error} />
      {!!p?.restore_revision && <p className="configPending">{t('restoreProjectHint')}</p>}
      {p && step === 0 && (
        <>
          <div className="line flex-wrap">
            {(['git', 'root', 'remote', 'ignored'] as const).map((k) => (
              <Dot key={k} state={p[k] ? 'ok' : 'warn'}>
                {k === 'git' ? 'Git' : t(k === 'remote' ? 'origin' : k)}
              </Dot>
            ))}
          </div>
          <div className="groupbox">
            {Object.entries(p.slots).map(([k, f]) => (
              <Line key={k} label={t(k)}>
                <code>{f || '—'}</code>
              </Line>
            ))}
          </div>
        </>
      )}
      {p && step === 1 && (
        <>
          <div className="line">
            <label className="flex-1">
              {t('mode')}
              <select
                value={mode}
                onChange={(e) => {
                  set(e.target.value)
                  ok(false)
                }}
              >
                {modes.map((k) => (
                  <option key={k} value={k}>
                    {t(k)}
                  </option>
                ))}
              </select>
            </label>
            {!guest && (
              <label className="flex-1">
                {t('stage')}
                <select value={stage} onChange={(e) => level(e.target.value)}>
                  {['Prototype', 'MVP', 'Production'].map((k) => (
                    <option key={k}>{k}</option>
                  ))}
                </select>
              </label>
            )}
          </div>
          {guest ? (
            <p>{t('guestHint')}</p>
          ) : (
            <>
              <label>
                {t('ssot')}
                <input
                  maxLength={256}
                  value={version}
                  placeholder={t('ssotPlaceholder')}
                  onChange={(e) => ssot(e.target.value)}
                />
                <small>
                  {p.versions?.[0] ? t('ssotDetected', p.versions[0]) : t('ssotNotDetected')}
                </small>
              </label>
              {p.versions?.length > 1 && (
                <div className="line flex-wrap versionChoices">
                  {p.versions.map((candidate) => (
                    <button
                      key={candidate.file}
                      aria-pressed={version === candidate.file}
                      onClick={() => ssot(candidate.file)}
                    >
                      {candidate.file} <code>{candidate.version}</code>
                    </button>
                  ))}
                </div>
              )}
              {!p.slots.spec && (
                <label className="line">
                  <input type="checkbox" checked={spec} onChange={() => withSpec(!spec)} />
                  OpenSpec
                </label>
              )}
              {!privateOnly && (
                <label className="line">
                  <input
                    type="checkbox"
                    checked={pub}
                    onChange={() => {
                      publish(!pub)
                      ok(false)
                    }}
                  />
                  {t('publicRepo')}
                </label>
              )}
              {open && (
                <label className="line">
                  <input type="checkbox" checked={agree} onChange={() => ok(!agree)} />
                  {t('publicAgree')}
                </label>
              )}
              {(privateOnly || open) && !p.root && (
                <Problem error={{ code: 'ERR_NOT_REPOSITORY' }} />
              )}
            </>
          )}
        </>
      )}
      {p &&
        step === 2 &&
        (guest ? (
          <p>{t('guestHint')}</p>
        ) : (
          <div className="groupbox">
            {[
              [t('create'), create],
              [
                t('keep'),
                [...Object.values(p.slots), p.agents ? 'AGENTS.md' : null].filter(Boolean),
              ],
              [t('exclude'), exclude],
            ].map(([k, files]) => (
              <Line key={String(k)} label={String(k)}>
                <pre>{(files as string[]).join('\n') || '—'}</pre>
              </Line>
            ))}
          </div>
        ))}
    </Layer>
  )
}
function ProjectMenu({ edit }: { edit: () => void }) {
  const { t } = useDesk()
  return (
    <details
      className="projectMenu"
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) event.currentTarget.open = false
      }}
    >
      <summary aria-label={t('more')} title={t('more')}>
        <Ellipsis />
      </summary>
      <div role="menu">
        <button
          role="menuitem"
          onClick={(event) => {
            event.currentTarget.closest('details')!.open = false
            edit()
          }}
        >
          <Pencil />
          {t('editProject')}
        </button>
      </div>
    </details>
  )
}

function EditProject({ p, close }: { p: Project; close: () => void }) {
  const { t, refresh, notice } = useDesk()
  const [expected] = useState(p.edit_revision)
  const [mode, setMode] = useState(p.mode)
  const [stage, setStage] = useState(p.stage || 'MVP')
  const [ssot, setSsot] = useState(p.version_ssot || '')
  const [forget, setForget] = useState(false)
  const [reconnect, setReconnect] = useState(false)
  const plainGuest = p.edit_revision?.startsWith('guest-')
  if (reconnect) return <Wizard close={close} initial={{ path: p.path, mode, stage, ssot }} />
  return (
    <Layer
      title={t('editProject')}
      close={close}
      footer={
        <>
          <button className="danger mr-auto" onClick={() => setForget(true)}>
            <Trash2 />
            {t(plainGuest ? 'forget' : 'removeFromDesk')}
          </button>
          <button onClick={close}>{t('cancel')}</button>
          <Act
            className="primary"
            run={async () => {
              if (plainGuest && mode !== 'guest') {
                setReconnect(true)
                return
              }
              const result = await call<{ needs_sync: boolean }>('project_edit', {
                path: p.path,
                expected,
                patch: { mode, stage, version_ssot: ssot.trim() || null },
              })
              refresh()
              notice(t(result.needs_sync ? 'projectSavedSync' : 'done'))
              close()
            }}
          >
            {t(plainGuest && mode !== 'guest' ? 'next' : 'save')}
          </Act>
        </>
      }
    >
      <code>{p.path}</code>
      <label>
        {t('stage')}
        <select value={stage} onChange={(event) => setStage(event.target.value)}>
          {['Prototype', 'MVP', 'Production'].map((value) => (
            <option key={value}>{value}</option>
          ))}
        </select>
        <small>{t('stageGroupHint')}</small>
      </label>
      <label>
        {t('mode')}
        <select value={mode} onChange={(event) => setMode(event.target.value)}>
          {modes.map((value) => (
            <option key={value} value={value}>
              {t(value)}
            </option>
          ))}
        </select>
      </label>
      <label>
        {t('ssot')}
        <input
          value={ssot}
          maxLength={256}
          placeholder={t('ssotPlaceholder')}
          onChange={(event) => setSsot(event.target.value)}
        />
      </label>
      <p className="sub">
        {t(plainGuest && mode !== 'guest' ? 'guestReconnectHint' : 'projectConfigHint')}
      </p>
      {forget && (
        <Confirm
          title={t(plainGuest ? 'forget' : 'removeFromDesk')}
          destructive
          close={() => setForget(false)}
          run={async () => {
            await call(plainGuest ? 'forget_guest' : 'project_forget', {
              path: p.path,
              expected,
            })
            refresh()
            notice(t('done'))
            close()
          }}
        >
          <code>{p.path}</code>
          {!plainGuest && <p>{t('removeDeskHint')}</p>}
        </Confirm>
      )}
    </Layer>
  )
}

type Finding = { file?: string; code: string; candidate_lines?: number[] }
function agentPrompt(
  path: string,
  issues: Finding[],
  t: (key: string, params?: Record<string, unknown>) => string,
) {
  const findings = issues.map((issue) => ({
    file: issue.file || '[REDACTED]',
    rule: issue.code,
    candidate_lines: issue.candidate_lines || [],
  }))
  return `${t('agentPromptInstructions')}\n\n${JSON.stringify({ project: path, findings }, null, 2)}`
}
function FolderHeader({
  path,
  set,
  editable,
}: {
  path: string
  set: (p: string) => void
  editable: boolean
}) {
  return editable ? <Folder purpose="project" value={path} onSelect={set} /> : <code>{path}</code>
}
function Details({ p, close }: { p: Project; close: () => void }) {
  const { t, go, refresh, notice } = useDesk()
  const [mode, set] = useState('details')
  const [keys, erase] = useState(false)
  const [archives, clear] = useState(false)
  const [editing, edit] = useState(false)
  const [checkRevision, rerun] = useState(0)
  const path = p.path
  const guest = p.mode === 'guest'
  const diff = useRead<Status>('project_status', { path, diff: true }, mode === 'compare')
  const check = useRead<{
    scanned: number
    issues: Finding[]
  }>('preflight', { path, revision: checkRevision }, mode === 'preflight')
  const plainGuest = p.edit_revision?.startsWith('guest-')
  const remove = plainGuest ? 'forget' : 'eject'
  const status = mode === 'compare' ? diff.data : p.status
  return (
    <Layer
      drawer
      title={basename(path)}
      close={close}
      footer={
        mode === 'details' ? (
          <>
            {(!guest || plainGuest) && (
              <button className="danger mr-auto" onClick={() => set(remove)}>
                <Trash2 />
                {t(remove)}
              </button>
            )}
            <button onClick={() => edit(true)}>
              <Pencil />
              {t('editProject')}
            </button>
            {!guest && (
              <>
                <button onClick={() => set('preflight')}>
                  <ShieldCheck />
                  {t('preflight')}
                </button>
                <button className="primary" onClick={() => set('compare')}>
                  {t('compare')}
                </button>
              </>
            )}
          </>
        ) : (
          <>
            <button onClick={() => set('details')}>{t('back')}</button>
            {mode === 'preflight' && (
              <button onClick={() => rerun((value) => value + 1)}>
                <RefreshCw />
                {t('rerunPreflight')}
              </button>
            )}
            {mode === 'compare' && (
              <Act
                className="primary"
                disabled={
                  !status ||
                  !status.files.some((f) => ['DRIFT_MISSING', 'DRIFT_BEHIND'].includes(f.state)) ||
                  status.files.some((f) => f.state === 'DRIFT_CONFLICT')
                }
                run={async () => {
                  await call('project_upgrade', { path, preview: status })
                  refresh()
                  notice(t('done'))
                  close()
                }}
              >
                {t('upgrade')}
              </Act>
            )}
          </>
        )
      }
    >
      <code>{path}</code>
      <Problem error={p.error} />
      {mode === 'details' && (
        <>
          <div className="line">
            <code>
              {p.version}　{p.stage}　{p.source_id}
            </code>
            <small>{t(p.mode)}</small>
          </div>
          <Metrics p={p} />
          {guest && !plainGuest && <p className="sub">{t('guestManagedHint')}</p>}
          {p.needs_sync && (
            <div className="configPending">
              <p>{t('projectSavedSync')}</p>
              <p className="sub">{t('projectModeWarning')}</p>
              {!guest && <button onClick={() => set('compare')}>{t('reviewConfigSync')}</button>}
            </div>
          )}
          {!guest && (
            <button onClick={() => go('vault', path)}>
              {t('vault')}
              <ChevronRight />
            </button>
          )}
        </>
      )}
      {mode === 'preflight' ? (
        <>
          <div className="line flex-wrap justify-between">
            <h3>{t(mode)}</h3>
            <Act
              disabled={!check.data?.issues.length}
              run={async () => {
                await navigator.clipboard.writeText(
                  agentPrompt(
                    path,
                    check.data!.issues.filter((item) => item.code !== 'ABSOLUTE_PATH'),
                    t,
                  ),
                )
                notice(t('copied'))
              }}
            >
              <Copy />
              {t('copyAgentPrompt')}
            </Act>
          </div>
          <Problem error={check.error} />
          {check.data ? (
            <>
              <small>{t('scanned', { count: check.data.scanned })}</small>
              {!check.data.scanned ? (
                <Dot state="warn">{t('noIndex')}</Dot>
              ) : (
                !check.data.issues.length && <Dot state="ok">{t('noIssues')}</Dot>
              )}
              {check.data.issues
                .slice()
                .sort(
                  (a, b) => Number(a.code === 'ABSOLUTE_PATH') - Number(b.code === 'ABSOLUTE_PATH'),
                )
                .map((x, i) => (
                  <div key={i} className="card">
                    <Dot state={x.code === 'ABSOLUTE_PATH' ? 'warn' : 'err'}>
                      {t(x.code === 'ABSOLUTE_PATH' ? 'warn' : 'high')} · {t(x.code)}
                    </Dot>
                    <pre>{x.file}</pre>
                    {!!x.candidate_lines?.length && (
                      <small>
                        {t('candidate')} {x.candidate_lines.join(', ')}
                      </small>
                    )}
                    <div className="line flex-wrap findingActions">
                      {x.code === 'ERR_UAT_NOT_GITIGNORED' && (
                        <Act
                          run={async () => {
                            const result = await call<{
                              target: string
                              fallback: boolean
                            }>('ignore_uat', { path })
                            refresh()
                            rerun((value) => value + 1)
                            notice(
                              t(result.fallback ? 'ignoreFallback' : 'ignoreWritten', {
                                file: result.target,
                              }),
                            )
                          }}
                        >
                          {t('fixIgnore')}
                        </Act>
                      )}
                      <Act
                        run={async () => {
                          await navigator.clipboard.writeText(agentPrompt(path, [x], t))
                          notice(t('copied'))
                        }}
                      >
                        <Copy />
                        {t('copySinglePrompt')}
                      </Act>
                      <Act
                        disabled={!x.file || x.file === '[REDACTED]'}
                        run={() => call('reveal_issue', { path, file: x.file })}
                      >
                        <FolderOpen />
                        {t('revealInFolder')}
                      </Act>
                    </div>
                  </div>
                ))}
            </>
          ) : (
            !check.error && t('busy')
          )}
        </>
      ) : (
        <>
          <Problem error={diff.error} />
          {status?.files.map((f) => (
            <section key={f.path} className="card">
              <div className="line justify-between">
                <code>{f.path}</code>
                <Dot
                  state={
                    f.state === 'UP_TO_DATE' ? 'ok' : f.state === 'DRIFT_CONFLICT' ? 'err' : 'warn'
                  }
                >
                  {t(f.state)}
                </Dot>
              </div>
              {f.diff && <Diff text={f.diff} />}
            </section>
          ))}
        </>
      )}
      {mode === remove && (
        <Confirm
          title={t(remove)}
          destructive
          close={() => set('details')}
          run={async () => {
            const r = await call<{ cleanup_errors: string[] } | null>(
              plainGuest ? 'forget_guest' : 'project_eject',
              { path, keys, archives },
            )
            notice(t(r?.cleanup_errors.length ? 'cleanupError' : 'done'))
            refresh()
            close()
          }}
        >
          <code>{path}</code>
          {!guest && (
            <>
              <p>{t('ejectWarn')}</p>
              <pre>{[...p.files, ...p.exclusions.map((v) => `− ${v}`)].join('\n')}</pre>
              <label className="line">
                <input type="checkbox" checked={keys} onChange={() => erase(!keys)} />
                {t('clearKeys')}
              </label>
              <label className="line">
                <input type="checkbox" checked={archives} onChange={() => clear(!archives)} />
                {t('clearArchives')}
              </label>
            </>
          )}
        </Confirm>
      )}
      {editing && <EditProject p={p} close={() => edit(false)} />}
    </Layer>
  )
}
function Diff({ text }: { text: string }) {
  const { t } = useDesk()
  const lines = text.split('\n').slice(2)
  const rows: [string, string][] = []
  for (let i = 0; i < lines.length;) {
    const a = lines[i]
    if (!/^[+-]/.test(a)) {
      rows.push([a, a])
      i++
      continue
    }
    const left = [],
      right = []
    while (lines[i]?.startsWith('-')) left.push(lines[i++])
    while (lines[i]?.startsWith('+')) right.push(lines[i++])
    for (let j = 0; j < Math.max(left.length, right.length); j++)
      rows.push([left[j] || '', right[j] || ''])
  }
  return (
    <div className="diff">
      <strong>{t('before')}</strong>
      <strong>{t('after')}</strong>
      {rows.flatMap((r, i) =>
        r.map((l, j) => (
          <pre
            key={`${i}-${j}`}
            className={l.startsWith('+') ? 'add' : l.startsWith('-') ? 'minus' : ''}
          >
            {l}
          </pre>
        )),
      )}
    </div>
  )
}
