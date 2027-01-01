import { useEffect, useState } from 'react'
import type { Membro } from '../pets/types'

interface Props {
  membro: Membro
  /** Ainda não há conversa direta com ele. */
  vazio: boolean
  ocupado: boolean
  onLimpar: () => void
}

/** Embaixo da caixa de escrita, com um terminal aberto: com quem a pessoa fala e como recomeçar. */
export function TerminalBar({ membro, vazio, ocupado, onLimpar }: Props): React.JSX.Element {
  const [confirmando, setConfirmando] = useState(false)
  useEffect(() => {
    if (!confirmando) return
    const t = setTimeout(() => setConfirmando(false), 4000)
    return () => clearTimeout(t)
  }, [confirmando])

  return (
    <div className="flex h-7 min-w-0 flex-1 items-center gap-2 pl-2">
      <span className="min-w-0 flex-1 truncate text-xs tracking-[-0.12px] text-muted-foreground">Direto com {membro.nome}, sem passar pelo Maestro.</span>
      {!vazio && (
        <button
          type="button"
          disabled={ocupado}
          title="Apaga a conversa deste terminal e começa do zero. O código e os documentos ficam como estão."
          onClick={() => {
            if (!confirmando) return setConfirmando(true)
            setConfirmando(false)
            onLimpar()
          }}
          className="h-7 shrink-0 rounded-full px-3 text-xs font-medium tracking-[-0.12px] text-muted-foreground outline-none transition-colors hover:text-foreground focus-visible:ring-2 focus-visible:ring-unread/60 disabled:opacity-50"
        >
          {confirmando ? 'Apagar de vez?' : 'Limpar terminal'}
        </button>
      )}
    </div>
  )
}
