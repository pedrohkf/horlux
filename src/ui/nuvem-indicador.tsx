import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { cn } from '../lib/utils'

/** Espelha `nuvem::Status` do Rust. */
export interface StatusNuvem {
  modo: 'desligado' | 'sincronizando' | 'ok' | 'offline' | 'atualizar' | 'erro'
  pcNome: string
  ultimaSync: number | null
  pendentes: number
  aviso: string | null
}

/** O que chegou de outro PC (evento `nuvem:mudou`). */
export interface MudouNuvem {
  brain: boolean
  conversas: boolean
  imagens: boolean
}

export const MODO_NUVEM: Record<StatusNuvem['modo'], { texto: string; cor: string }> = {
  desligado: { texto: 'Desligada: os dados ficam só neste PC.', cor: 'bg-muted-foreground' },
  sincronizando: { texto: 'Conectando…', cor: 'bg-amber-500' },
  ok: { texto: 'Conectada e sincronizando.', cor: 'bg-green-500' },
  offline: { texto: 'Sem conexão agora. As mudanças ficam guardadas e sobem quando ela voltar.', cor: 'bg-amber-500' },
  atualizar: { texto: 'Este PC precisa da versão nova do Horlux.', cor: 'bg-amber-500' },
  erro: { texto: 'Com erro.', cor: 'bg-red-500' }
}

export function useNuvem(): StatusNuvem | null {
  const [status, setStatus] = useState<StatusNuvem | null>(null)
  useEffect(() => {
    invoke<StatusNuvem>('nuvem_status')
      .then(setStatus)
      .catch(() => {})
    const un = listen<StatusNuvem>('nuvem:status', (e) => setStatus(e.payload))
    return () => {
      void un.then((f) => f())
    }
  }, [])
  return status
}

function haQuanto(seg: number): string {
  const s = Math.max(0, Math.round(Date.now() / 1000 - seg))
  if (s < 60) return 'agora'
  if (s < 3600) return `há ${Math.floor(s / 60)} min`
  if (s < 86400) return `há ${Math.floor(s / 3600)} h`
  return `há ${Math.floor(s / 86400)} d`
}

function frase(st: StatusNuvem): string {
  const ultima = st.ultimaSync ? haQuanto(st.ultimaSync) : null
  switch (st.modo) {
    case 'desligado':
      return 'Nuvem desligada'
    case 'sincronizando':
      return 'Conectando à nuvem…'
    case 'ok':
      return `Sincronizado ${ultima ?? 'agora'}`
    case 'offline':
      return st.pendentes > 0 ? `Sem conexão · ${st.pendentes} para enviar` : 'Sem conexão com a nuvem'
    case 'atualizar':
      return 'Atualize o Horlux neste PC'
    case 'erro':
      return 'Erro na sincronização'
  }
}

/** Linha fixa na barra lateral com o estado da sincronização. Abre as configurações. */
export function NuvemIndicador({ onAbrir }: { onAbrir: () => void }): React.JSX.Element | null {
  const status = useNuvem()
  const [, relogio] = useState(0)
  useEffect(() => {
    const t = setInterval(() => relogio((n) => n + 1), 30_000)
    return () => clearInterval(t)
  }, [])
  if (!status) return null
  return (
    <button
      type="button"
      onClick={onAbrir}
      title={status.aviso ?? MODO_NUVEM[status.modo].texto}
      className="flex w-full items-center gap-2 rounded-lg px-3 py-1.5 text-left text-xs tracking-[-0.12px] text-muted-foreground outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60"
    >
      <span aria-hidden className={cn('size-2 shrink-0 rounded-full', MODO_NUVEM[status.modo].cor)} />
      <span className="truncate">{frase(status)}</span>
    </button>
  )
}
