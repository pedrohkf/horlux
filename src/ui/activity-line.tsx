import { useState } from 'react'
import { formatarHora } from '../lib/datas'
import { cn } from '../lib/utils'
import { IconeGostei, IconeNaoGostei } from './icons'

interface Props {
  texto: string
  em: string
}

export function ActivityLine({ texto, em }: Props): React.JSX.Element {
  const [voto, setVoto] = useState<'gostei' | 'nao' | null>(null)
  const botao = (ativo: boolean): string =>
    cn('rounded-full p-1 outline-none transition-colors hover:text-foreground focus-visible:ring-2 focus-visible:ring-unread/60', ativo && 'text-foreground')
  return (
    <div className="my-1.5 flex items-center justify-center gap-2 text-xs tracking-[-0.12px] text-muted-foreground">
      <span className="size-1.5 shrink-0 rounded-full bg-muted-foreground/60" aria-hidden />
      <span className="min-w-0 truncate">{texto}</span>
      <time dateTime={em} className="shrink-0">{formatarHora(em)}</time>
      <button type="button" aria-label="Gostei" aria-pressed={voto === 'gostei'} onClick={() => setVoto(voto === 'gostei' ? null : 'gostei')} className={botao(voto === 'gostei')}>
        <IconeGostei width={13} height={13} />
      </button>
      <button type="button" aria-label="Não gostei" aria-pressed={voto === 'nao'} onClick={() => setVoto(voto === 'nao' ? null : 'nao')} className={botao(voto === 'nao')}>
        <IconeNaoGostei width={13} height={13} />
      </button>
    </div>
  )
}
