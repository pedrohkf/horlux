import { useEffect, useState } from 'react'

import { cn } from '../lib/utils'
import { Button } from './ui/button'
import { FieldDescription } from './ui/field'
import { Dot } from '../ui/dot'
import type { DeviceCodeInfo } from '../shared/types'

type LoginFormProps = React.ComponentProps<'div'> & {
  onGithubLogin: () => void
  onCancel: () => void
  deviceCode: DeviceCodeInfo | null
  loading?: boolean
  error?: string | null
}

export function LoginForm({
  className,
  onGithubLogin,
  onCancel,
  deviceCode,
  loading,
  error,
  ...props
}: LoginFormProps): React.JSX.Element {
  const [copied, setCopied] = useState(false)

  // O backend já copia o código antes de abrir o navegador.
  useEffect(() => {
    if (!deviceCode?.copied) return
    setCopied(true)
    const t = setTimeout(() => setCopied(false), 2500)
    return () => clearTimeout(t)
  }, [deviceCode])

  const copy = async (): Promise<void> => {
    if (!deviceCode) return
    try {
      await navigator.clipboard.writeText(deviceCode.userCode)
    } catch {
      return
    }
    setCopied(true)
    setTimeout(() => setCopied(false), 2500)
  }

  return (
    <div className={cn('flex flex-col gap-6', className)} {...props}>
      <div>
        <div className="mb-8 flex items-center gap-2.5 text-[17px] font-semibold tracking-[-0.374px]">
          <Dot forma="blob" cor="#6366f1" tamanho={34} /> Horlux
        </div>
        <h1 className="text-[28px] font-semibold tracking-[-0.7px]">{deviceCode ? 'Confirme no navegador' : 'Entrar no Horlux'}</h1>
        <p className="mb-6 mt-1.5 text-[14px] leading-relaxed text-muted-foreground">
          {deviceCode ? `Cole este código na página do GitHub que abriu.${deviceCode.copied ? ' Ele já foi copiado.' : ''}` : 'Use sua conta do GitHub para continuar.'}
        </p>
        <div className="flex flex-col gap-4">
          {deviceCode ? (
            <>
              <button
                type="button"
                onClick={copy}
                className={cn(
                  'rounded-2xl border py-4 text-center font-mono text-2xl tracking-widest transition-colors',
                  copied
                    ? 'border-green-600 bg-green-600/15 text-green-600 dark:border-green-500 dark:text-green-400'
                    : 'bg-muted'
                )}
                title="Copiar código"
              >
                {deviceCode.userCode}
              </button>
              <p
                className={cn(
                  'text-center text-sm transition-colors',
                  copied
                    ? 'font-semibold text-green-600 dark:text-green-400'
                    : 'text-muted-foreground'
                )}
              >
                {copied ? '✓ Código copiado! ' : 'Clique no código para copiar. '}
                <a
                  className="underline underline-offset-4"
                  href={deviceCode.verificationUri}
                  target="_blank"
                  rel="noreferrer"
                >
                  Abrir página do GitHub
                </a>
              </p>
              <Button variant="outline" size="lg" className="w-full rounded-full" onClick={onCancel}>
                Cancelar
              </Button>
            </>
          ) : (
            <Button size="lg" className="w-full rounded-full" onClick={onGithubLogin} disabled={loading}>
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path
                  fill="currentColor"
                  d="M12 .5C5.65.5.5 5.65.5 12c0 5.08 3.29 9.39 7.86 10.91.58.1.79-.25.79-.56v-2c-3.2.7-3.87-1.37-3.87-1.37-.52-1.33-1.28-1.69-1.28-1.69-1.04-.71.08-.7.08-.7 1.15.08 1.76 1.18 1.76 1.18 1.03 1.76 2.69 1.25 3.35.96.1-.74.4-1.25.73-1.54-2.55-.29-5.24-1.28-5.24-5.69 0-1.26.45-2.28 1.18-3.09-.12-.29-.51-1.46.11-3.05 0 0 .97-.31 3.17 1.18a11 11 0 0 1 5.78 0c2.2-1.49 3.17-1.18 3.17-1.18.62 1.59.23 2.76.11 3.05.74.81 1.18 1.83 1.18 3.09 0 4.42-2.69 5.39-5.25 5.68.41.36.78 1.06.78 2.14v3.17c0 .31.21.67.8.56A11.5 11.5 0 0 0 23.5 12C23.5 5.65 18.35.5 12 .5Z"
                />
              </svg>
              Entrar com GitHub
            </Button>
          )}
          {error && <p role="alert" className="text-center text-sm text-destructive">{error}</p>}
        </div>
      </div>
      <FieldDescription>
        Usamos o login do GitHub para listar e clonar seus repositórios.
      </FieldDescription>
    </div>
  )
}
