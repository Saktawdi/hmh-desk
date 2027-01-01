import { useRef, useState } from 'react'
import { KeyRound } from 'lucide-react'
import { call } from '../lib/ipc'
import { targetOrigin, useDesk, type Credential } from '../lib/model'
import { Act, Layer, Tabs } from './UI'

export default function CredentialEntry({
  path,
  field,
  close,
}: {
  path: string
  field?: Credential
  close: () => void
}) {
  const { t, notice, refresh } = useDesk()
  const [key, setKey] = useState(field?.key || '')
  const [desc, setDesc] = useState(field?.desc || '')
  const [type, setType] = useState(field?.type || 'password')
  const [origin, setOrigin] = useState(field?.origin || '')
  const [filled, fill] = useState(false)
  const [request, ask] = useState(false)
  const [clearOrigin, clear] = useState(false)
  const secretInput = useRef<HTMLInputElement>(null)
  const mismatch = field?.status === 'type_mismatch' || field?.status === 'origin_mismatch'
  const [mode, setMode] = useState(mismatch ? 'updateMetadata' : 'changeValue')
  const metadata = mode === 'updateMetadata'
  const normalized = targetOrigin(origin)
  const invalid = !!origin.trim() && !normalized
  const expected = field && { desc: field.desc, type: field.type, origin: field.origin ?? null }
  const spec = { desc: desc.trim(), type, origin: normalized || null }
  const validChange =
    !invalid &&
    (clearOrigin || !!normalized || !field?.origin) &&
    (mismatch || type !== field?.type || normalized !== (field?.origin || '') || clearOrigin)
  async function submit() {
    if (metadata) {
      await call('uat_key_update', {
        path,
        key,
        expected,
        change: { kind: type, origin: normalized || null, clear_origin: clearOrigin },
      })
    } else if (request) {
      await call('uat_request', { path, key: key.trim(), req: spec })
    } else {
      const op = call('uat_edit', {
        path,
        key: key.trim(),
        existing: !!field,
        field: expected ?? spec,
        value: secretInput.current?.value,
      })
      if (secretInput.current) secretInput.current.value = ''
      fill(false)
      await op
    }
    close()
    notice(t('done'))
    refresh()
  }
  return (
    <Layer
      title={t(!field ? 'newKey' : field.status === 'missing' ? 'enter' : 'replace')}
      close={close}
      footer={
        <>
          <button onClick={close}>{t('cancel')}</button>
          <Act
            run={submit}
            className="primary"
            disabled={
              metadata
                ? !validChange
                : !key.trim() || !desc.trim() || (!field && invalid) || (!request && !filled)
            }
          >
            <KeyRound />
            {t(metadata ? 'updateMetadata' : 'save')}
          </Act>
        </>
      }
    >
      {field ? (
        <>
          <section className="proposalMeta">
            <strong>
              <code>{field.key}</code>
            </strong>
            <dl className="authorizationMeta">
              <dt>{t('allowedOrigin')}</dt>
              <dd className={field.status === 'origin_mismatch' ? 'mismatchHint' : 'accentText'}>
                <code>{field.origin || t('noOrigin')}</code>
              </dd>
              <dt>{t(field.status === 'ready' ? 'type' : 'requestedType')}</dt>
              <dd>
                <span
                  className={`typeBadge ${field.status === 'type_mismatch' ? 'attentionBadge' : ''}`}
                >
                  {field.type}
                </span>
              </dd>
              <dt>{t('keyDesc')}</dt>
              <dd>{field.desc}</dd>
            </dl>
          </section>
          {field.status === 'missing' && <small>{t('agentProposal')}</small>}
          {mismatch && (
            <p className="mismatchHint">
              {t(field.status === 'type_mismatch' ? 'typeMismatchHint' : 'originMismatchHint')}
            </p>
          )}
          {(mismatch || field.status === 'ready') && (
            <Tabs
              values={['changeValue', 'updateMetadata']}
              current={mode}
              select={(v) => {
                setMode(v)
                fill(false)
              }}
            />
          )}
        </>
      ) : (
        <>
          <label>
            Key
            <input value={key} autoFocus onChange={(e) => setKey(e.target.value)} maxLength={64} />
          </label>
          <label>
            {t('keyDesc')}
            <input value={desc} maxLength={256} onChange={(e) => setDesc(e.target.value)} />
          </label>
        </>
      )}
      {(!field || metadata) && (
        <>
          <label>
            {t('type')}
            <select value={type} onChange={(e) => setType(e.target.value)}>
              {['password', 'text', 'token', 'cookie', 'totp'].map((v) => (
                <option key={v}>{v}</option>
              ))}
            </select>
          </label>
          <label>
            {t('allowedOrigin')}
            <input
              value={origin}
              disabled={clearOrigin}
              placeholder={t('originExample')}
              spellCheck={false}
              aria-invalid={invalid}
              onChange={(e) => setOrigin(e.target.value)}
            />
            {invalid && <small className="problem">{t('originFormat')}</small>}
          </label>
          {metadata && (
            <>
              <small>{t('keepStoredValue')}</small>
              {!!field?.origin && (
                <label className="line">
                  <input
                    type="checkbox"
                    checked={clearOrigin}
                    onChange={(e) => {
                      clear(e.target.checked)
                      setOrigin(e.target.checked ? '' : field.origin || '')
                    }}
                  />
                  {t('clearBoundOrigin')}
                </label>
              )}
            </>
          )}
        </>
      )}
      {!field && (
        <label className="line">
          <input
            type="checkbox"
            checked={request}
            onChange={() => {
              ask(!request)
              fill(false)
            }}
          />
          {t('request')}
        </label>
      )}
      {!metadata && !request && (
        <label>
          {t('value')}
          <input
            type="password"
            autoFocus={!!field}
            autoComplete="new-password"
            ref={secretInput}
            onInput={(e) => fill(!!e.currentTarget.value)}
            maxLength={65536}
          />
          <small>{t('keyHint')}</small>
        </label>
      )}
    </Layer>
  )
}
