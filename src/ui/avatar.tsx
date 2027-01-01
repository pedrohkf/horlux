import { useState } from 'react'
import { cn } from '../lib/utils'

interface Props {
  nome: string
  src?: string | null
  tamanho?: number
  className?: string
}

function iniciais(nome: string): string {
  const partes = nome.trim().split(/\s+/).filter(Boolean)
  return (partes[0]?.[0] ?? '?').concat(partes.length > 1 ? (partes[partes.length - 1][0] ?? '') : '').toUpperCase()
}

export function Avatar({ nome, src, tamanho = 32, className }: Props): React.JSX.Element {
  const [falhou, setFalhou] = useState(false)
  const estilo = { width: tamanho, height: tamanho, fontSize: tamanho * 0.38 }
  if (src && !falhou) {
    return (
      <img
        src={src}
        alt={nome}
        style={estilo}
        onError={() => setFalhou(true)}
        className={cn('shrink-0 rounded-full object-cover', className)}
      />
    )
  }
  return (
    <span
      role="img"
      aria-label={nome}
      style={estilo}
      className={cn('inline-flex shrink-0 items-center justify-center rounded-full bg-surface-selected font-semibold', className)}
    >
      {iniciais(nome)}
    </span>
  )
}
