import { useRef, useState } from 'react'
import { GitBranch, LockKeyhole } from 'lucide-react'
import { internalSource, useDesk, type Source } from '../lib/model'
import { call } from '../lib/ipc'
import { Act, Folder, Tabs } from './UI'
export default function SourceForm({
  source,
  close,
  localOnly,
  addLocal,
}: {
  source?: Source
  close?: () => void
  localOnly?: boolean
  addLocal?: () => void
}) {
  const { t, refresh, notice } = useDesk()
  const [kind, setKind] = useState(localOnly || source?.type === 'local' ? 'local' : 'remote')
  const [name, setName] = useState(source?.id || (localOnly ? 'local-harness' : 'hello-my-harness'))
  const [url, setUrl] = useState(source?.url || 'https://github.com/Saktawdi/hello-my-harness.git')
  const [folder, setFolder] = useState('')
  const [pin, setPin] = useState(source?.ref_pin ?? '')
  const [auth, setAuth] = useState('none')
  const [writable, setWritable] = useState(source?.writable ?? !!localOnly)
  const input = useRef<HTMLInputElement>(null)
  const local = kind === 'local'
  const tokenMode = !local && auth === 'pat'
  const address = local ? folder : url.trim()
  const cached = local && internalSource(source?.url || folder)
  const publicSource = source ? source.visibility === 'public' : !local && auth === 'none'
  const blocked = cached || publicSource
  const [filled, setFilled] = useState(false)
  async function submit() {
    const id = name.trim()
    const args = { pin: pin.trim() || null, writable: !blocked && writable }
    if (source) await call('source_edit', { id, ...args })
    else {
      const op = call('source_add', {
        input: { id, url: address, auth: local ? 'none' : auth, ...args },
        credential: tokenMode ? input.current?.value || null : null,
      })
      if (input.current) input.current.value = ''
      setFilled(false)
      await op
    }
    refresh()
    close?.()
    notice(t('done'))
  }
  return (
    <div className="stack">
      {!source && (
        <Tabs
          values={['remote', 'local']}
          current={kind}
          select={(v) => {
            setKind(v)
            setFilled(false)
            setWritable(v === 'local')
          }}
        />
      )}
      <label>
        {t('name')}
        <input
          value={name}
          disabled={!!source}
          onChange={(e) => setName(e.target.value)}
          maxLength={64}
        />
      </label>
      {source ? (
        <label className="lockedSource">
          <span className="line">
            <LockKeyhole />
            {t('repositoryUrl')}
            <small>{t('readOnly')}</small>
          </span>
          <textarea rows={2} value={source.url} readOnly title={source.url} spellCheck={false} />
          <small>{t('sourceUrlLocked')}</small>
        </label>
      ) : local ? (
        <Folder purpose="source" value={folder} onSelect={setFolder} />
      ) : (
        <>
          <label>
            {t('repositoryUrl')}
            <input value={url} spellCheck={false} onChange={(e) => setUrl(e.target.value)} />
          </label>
          <label>
            {t('auth')}
            <select
              value={auth}
              onChange={(e) => {
                setAuth(e.target.value)
                setWritable(false)
                setFilled(false)
              }}
            >
              <option value="none">{t('public')}</option>
              <option value="pat">{t('private')} · PAT</option>
              <option value="ssh">SSH</option>
              <option value="git">Git</option>
            </select>
          </label>
          {tokenMode && (
            <label>
              {t('patLabel')}
              <input
                type="password"
                autoComplete="new-password"
                ref={input}
                onInput={(e) => setFilled(!!e.currentTarget.value)}
              />
              <small>{t('keyHint')}</small>
            </label>
          )}
        </>
      )}
      <label>
        {t('ref')}
        <input
          value={pin}
          placeholder={t('refPlaceholder')}
          onChange={(e) => setPin(e.target.value)}
        />
      </label>
      <div className="sourcePolicy">
        <label className="line">
          <input
            type="checkbox"
            disabled={blocked}
            checked={!blocked && writable}
            onChange={() => setWritable(!writable)}
          />
          {t('writable')}
        </label>
        <small>
          {t(
            cached
              ? 'writableCacheRisk'
              : publicSource
                ? 'writablePublicHint'
                : local
                  ? 'writableLocalRisk'
                  : 'writableCheckoutHint',
          )}
        </small>
        {source && addLocal && (blocked || !local) && (
          <button type="button" className="flat accentText" onClick={addLocal}>
            {t('addLocalSource')}
          </button>
        )}
      </div>
      <Act
        className="primary"
        disabled={
          !source &&
          (!/^[a-zA-Z0-9_-][a-zA-Z0-9_.-]*$/.test(name.trim()) ||
            !address ||
            (tokenMode && !filled))
        }
        run={submit}
      >
        <GitBranch />
        {source ? t('save') : t('testAdd')}
      </Act>
    </div>
  )
}
