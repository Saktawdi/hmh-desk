import { useEffect, useRef, useState, type ButtonHTMLAttributes, type ReactNode } from 'react'
import { X, LoaderCircle, FolderOpen } from 'lucide-react'
import { message, useDesk } from '../lib/model'
import { pick, win, type Fault } from '../lib/ipc'
import productIcon from '../../src-tauri/icons/128x128.png'

export function ProductIcon() {
  return <img className="brand" alt="" src={productIcon} />
}

export function Dot({ state = 'muted', children }: { state?: string; children?: ReactNode }) {
  return (
    <span className="status">
      <i className={`dot ${state}`} />
      {children}
    </span>
  )
}
export function Problem({ error }: { error?: Fault }) {
  const { t } = useDesk()
  return error ? (
    <div className="problemBlock" role="alert">
      <div className="problem">
        <Dot state="err" />
        {message(t, error)}
      </div>
      {typeof error.params?.stage === 'string' && (
        <details className="diagnostic">
          <summary>{t('diagnostics')}</summary>
          <dl>
            <dt>{t('failureStage')}</dt>
            <dd>{t(`cliStage_${error.params.stage}`)}</dd>
            {typeof error.params.status === 'number' && (
              <>
                <dt>HTTP</dt>
                <dd>{error.params.status}</dd>
              </>
            )}
            <dt>{t('reason')}</dt>
            <dd>{t(`cliReason_${String(error.params.kind || error.code)}`)}</dd>
            <dt>{t('errorCode')}</dt>
            <dd>
              <code>{error.code}</code>
            </dd>
          </dl>
        </details>
      )}
    </div>
  ) : null
}
export function Empty({ children }: { children?: ReactNode }) {
  const { t } = useDesk()
  return <div className="empty">{children ?? t('empty')}</div>
}
export function Act({
  run,
  children,
  disabled,
  ...props
}: Omit<ButtonHTMLAttributes<HTMLButtonElement>, 'onClick'> & {
  run: () => Promise<unknown>
}) {
  const { fail } = useDesk()
  const [busy, set] = useState(false)
  const lock = useRef(false)
  return (
    <button
      type="button"
      {...props}
      disabled={disabled || busy}
      onClick={async () => {
        if (lock.current) return
        lock.current = true
        set(true)
        try {
          await run()
        } catch (err) {
          fail(err)
        } finally {
          set(false)
          lock.current = false
        }
      }}
    >
      {busy && <LoaderCircle className="spin" />}
      {children}
    </button>
  )
}
export function Folder({
  purpose,
  onSelect,
  value,
}: {
  purpose: Parameters<typeof pick>[0]
  onSelect: (p: string) => void
  value: string
}) {
  const { t } = useDesk()
  return (
    <div className="line">
      <code className="path flex-1">{value || '—'}</code>
      <Act
        run={async () => {
          const p = await pick(purpose)
          if (p) onSelect(p)
        }}
      >
        <FolderOpen />
        {t('choose')}
      </Act>
    </div>
  )
}
let layers = 0
export function Layer({
  title,
  close,
  children,
  drawer = false,
  wide = false,
  footer,
}: {
  title: string
  close: () => void
  children: ReactNode
  drawer?: boolean
  wide?: boolean
  footer?: ReactNode
}) {
  const ref = useRef<HTMLDialogElement>(null)
  const { t } = useDesk()
  useEffect(() => {
    const d = ref.current!
    d.showModal()
    window.dispatchEvent(new Event('hmh:layers-changed'))
    if (++layers === 1) void win('overlay')
    return () => {
      d.close()
      window.dispatchEvent(new Event('hmh:layers-changed'))
      if (--layers === 0) void win('base')
    }
  }, [])
  return (
    <dialog
      aria-label={title}
      className={`${drawer ? 'drawer' : ''} ${wide ? 'wide' : ''}`}
      ref={ref}
      onCancel={(e) => {
        e.preventDefault()
        close()
      }}
    >
      <header className="line">
        <h2 className="flex-1">{title}</h2>
        <button className="flat" aria-label={t('close')} onClick={close}>
          <X />
        </button>
      </header>
      <section className="stack scroll">{children}</section>
      {footer && <footer className="line">{footer}</footer>}
    </dialog>
  )
}
export function Confirm({
  title,
  close,
  run,
  children,
  label,
  destructive = false,
}: {
  title: string
  close: () => void
  run: () => Promise<unknown>
  children: ReactNode
  label?: string
  destructive?: boolean
}) {
  const { t } = useDesk()
  return (
    <Layer
      title={title}
      close={close}
      footer={
        <>
          <button onClick={close}>{t('cancel')}</button>
          <Act
            className={destructive ? 'danger' : 'primary'}
            run={async () => {
              await run()
              close()
            }}
          >
            {label || t('confirm')}
          </Act>
        </>
      }
    >
      {children}
    </Layer>
  )
}
export function Tabs({
  values,
  current,
  select,
}: {
  values: string[]
  current: string
  select: (v: string) => void
}) {
  const { t } = useDesk()
  return (
    <div className="tabs">
      {values.map((k) => (
        <button key={k} aria-pressed={k === current} onClick={() => select(k)}>
          {t(k)}
        </button>
      ))}
    </div>
  )
}
export function Line({
  label,
  sub,
  children,
}: {
  label: ReactNode
  sub?: ReactNode
  children?: ReactNode
}) {
  return (
    <div className="row line">
      <div className="flex-1 min-w-0">
        <div className="label">{label}</div>
        {sub && <div className="sub">{sub}</div>}
      </div>
      {children}
    </div>
  )
}
