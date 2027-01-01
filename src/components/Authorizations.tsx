import { useEffect, useRef, useState } from 'react'
import { ShieldCheck, Clock3 } from 'lucide-react'
import { call, type Fault } from '../lib/ipc'
import {
  basename,
  message,
  targetOrigin,
  useDesk,
  type Authorization,
  type PendingApproval,
  type T,
} from '../lib/model'
import { Act, Dot, Layer, Problem } from './UI'

function Scope({ item, t }: { item: Authorization; t: T }) {
  return (
    <dl className="authorizationMeta">
      <dt>{t('journey')}</dt>
      <dd>
        <strong>{item.journey}</strong>
      </dd>
      <dt>{t('targetOrigin')}</dt>
      <dd>
        <code className="accentText">{item.origin}</code>
      </dd>
      <dt>CDP</dt>
      <dd>
        <code>{item.cdp}</code>
      </dd>
    </dl>
  )
}

export function ApprovalCard({
  path,
  authorization,
  t,
  done,
  compact,
}: PendingApproval & {
  t: T
  done: (notice: string) => void
  compact?: boolean
}) {
  const lock = useRef(false)
  const [busy, setBusy] = useState(false)
  const [error, fail] = useState('')
  async function decide(allow: boolean) {
    if (lock.current) return
    lock.current = true
    setBusy(true)
    fail('')
    try {
      if (allow) await call('uat_authorization_approve', { path, expected: authorization })
      else await call('uat_authorization_reject', { path, id: authorization.id })
      done(t(allow ? 'authorizationAllowed' : 'authorizationRejected'))
    } catch (e) {
      fail(message(t, e))
      lock.current = false
      setBusy(false)
    }
  }
  return (
    <section className="card authorizationCard">
      <div className="line flex-wrap justify-between">
        <Dot state="warn">
          {compact ? <strong title={path}>{basename(path)}</strong> : t('awaitingDecision')}
        </Dot>
        <small className="line">
          <Clock3 />
          {t('authorizationDuration')}
        </small>
      </div>
      <Scope item={authorization} t={t} />
      {error && (
        <small role="alert" className="problem">
          {error}
        </small>
      )}
      <div className="line justify-end">
        <button disabled={busy} onClick={() => void decide(false)}>
          {t('reject')}
        </button>
        <button className="primary" disabled={busy} onClick={() => void decide(true)}>
          <ShieldCheck />
          {t('approveSiteGrant')}
        </button>
      </div>
    </section>
  )
}

function ManualAuthorization({ path }: { path: string }) {
  const { t, notice, refresh } = useDesk()
  const [journey, setJourney] = useState('')
  const [cdp, setCdp] = useState('')
  const [start, setStart] = useState('')
  const site = targetOrigin(start)
  return (
    <details className="manualAuthorization">
      <summary>{t('manualAuthorizationFallback')}</summary>
      <div className="stack">
        <p className="sub">{t('manualAuthorizationHint')}</p>
        <label>
          {t('journey')}
          <input value={journey} onChange={(e) => setJourney(e.target.value)} />
        </label>
        <label>
          {t('allowedOrigin')}
          <input
            placeholder={t('originExample')}
            spellCheck={false}
            value={start}
            onChange={(e) => setStart(e.target.value)}
          />
          {start && !site && <small className="problem">{t('originFormat')}</small>}
        </label>
        <label>
          {t('cdp')}
          <input value={cdp} spellCheck={false} onChange={(e) => setCdp(e.target.value)} />
        </label>
        <small>
          {t('authorizationDuration')} · <code>{site || '—'}</code>
        </small>
        <Act
          className="primary"
          disabled={!site || !journey.trim() || !cdp.trim()}
          run={async () => {
            await call('uat_authorize', {
              path,
              journey: journey.trim(),
              cdp: cdp.trim(),
              start: site,
            })
            setJourney('')
            setCdp('')
            setStart('')
            refresh()
            notice(t('authorizationAllowed'))
          }}
        >
          <ShieldCheck />
          {t('approveSiteGrant')}
        </Act>
      </div>
    </details>
  )
}

const timestamp = (time: number) =>
  new Date(time * 1000).toLocaleString(document.documentElement.lang)
const remaining = (seconds: number) =>
  `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`

export function AuthorizationRecords({
  path,
  close,
  items,
  error,
}: {
  path: string
  close: () => void
  items?: Authorization[]
  error?: Fault
}) {
  const { t, notice } = useDesk()
  const [now, tick] = useState(() => Math.floor(Date.now() / 1000))
  useEffect(() => {
    const timer = window.setInterval(() => tick(Math.floor(Date.now() / 1000)), 1000)
    return () => window.clearInterval(timer)
  }, [])
  const live = (item: Authorization) => item.state === 'approved' && (item.expires_at ?? 0) > now
  const active = items?.filter(live) || []
  const history = items?.filter((item) => item.state !== 'pending' && !live(item)).reverse() || []
  return (
    <Layer drawer title={t('authorizationRecords')} close={close}>
      <Problem error={error} />
      {!items && !error && <progress />}
      {items && (
        <h3>
          {t('activeAuthorizations')} · {active.length}
        </h3>
      )}
      {items && !active.length && <small>{t('noActiveAuthorizations')}</small>}
      {active.map((item) => (
        <section key={item.id} className="card authorizationCard">
          <div className="line justify-between">
            <Dot state="ok">{t('remainingTime', { time: remaining(item.expires_at! - now) })}</Dot>
            <Act
              className="danger"
              run={async () => {
                await call('uat_authorization_revoke', { path, id: item.id })
                notice(t('authorizationRevoked'))
              }}
            >
              {t('revokeSiteGrant')}
            </Act>
          </div>
          <Scope item={item} t={t} />
          <small>{t('expiresAt', { time: timestamp(item.expires_at!) })}</small>
        </section>
      ))}
      {items && (
        <h3>
          {t('authorizationHistory')} · {history.length}
        </h3>
      )}
      {items && !history.length && <small>{t('empty')}</small>}
      {history.map((item) => (
        <section key={item.id} className="card authorizationCard">
          <div className="line justify-between">
            <Dot state="muted">
              {t(
                item.state === 'revoked'
                  ? item.approved_at
                    ? 'revoked'
                    : 'closedRequest'
                  : 'expired',
              )}
            </Dot>
            <small>{timestamp(item.revoked_at || item.expires_at || item.requested_at)}</small>
          </div>
          <Scope item={item} t={t} />
          <small>
            {t('requestedAt', { time: timestamp(item.requested_at) })}
            {item.approved_at && ` · ${t('approvedAt', { time: timestamp(item.approved_at) })}`}
          </small>
        </section>
      ))}
      <ManualAuthorization path={path} />
    </Layer>
  )
}
