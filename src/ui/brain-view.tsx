import { useCallback, useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { BrainGraph } from '../components/brain-graph'
import { cn } from '../lib/utils'
import type { Pet } from '../pets/types'
import { BrainOverview } from './brain-overview'
import { ReviewQueue } from './review-queue'

/** Tela do cérebro: o grafo de notas de todos os agentes e a fila de revisão. */
export function BrainView({ pets, notaInicial }: { pets: Pet[]; notaInicial?: number }): React.JSX.Element {
  const [aba, setAba] = useState<'grafo' | 'geral' | 'revisao'>('grafo')
  const [pendentes, setPendentes] = useState(0)
  const contar = useCallback((n: number) => setPendentes(n), [])

  // O número na aba precisa aparecer mesmo com a aba de revisão fechada.
  useEffect(() => {
    invoke<unknown[]>('brain_review_queue')
      .then((l) => setPendentes(l.length))
      .catch(() => {})
  }, [])

  return (
    <section aria-label="Cérebro" className="relative h-full min-h-0">
      <div className="h-full" role="tabpanel" aria-label={aba === 'grafo' ? 'Grafo' : aba === 'geral' ? 'Visão geral' : 'Revisão'}>
        {aba === 'grafo' ? <BrainGraph pets={pets} notaInicial={notaInicial} /> : aba === 'geral' ? <BrainOverview onRevisar={() => setAba('revisao')} /> : <ReviewQueue onContagem={contar} />}
      </div>
      {/* Flutua sobre o grafo, que ocupa a tela toda; só as abas recebem clique. O espaço à direita é do botão de referências. */}
      <header className="pointer-events-none absolute inset-x-0 top-0 flex h-14 items-center gap-4 pl-6 pr-14">
        <h1 className="text-[17px] font-semibold tracking-[-0.374px]">Cérebro</h1>
        <div role="tablist" aria-label="Seções do cérebro" className="vidro pointer-events-auto flex items-center rounded-full p-0.5">
          {(
            [
              ['grafo', 'Grafo'],
              ['geral', 'Visão geral'],
              ['revisao', 'Revisão']
            ] as const
          ).map(([id, rotulo]) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={aba === id}
              onClick={() => setAba(id)}
              className={cn(
                'flex h-7 items-center gap-1.5 rounded-full px-3.5 text-[13px] tracking-[-0.2px] outline-none transition duration-200 focus-visible:ring-2 focus-visible:ring-unread/60 active:scale-95',
                aba === id ? 'bg-surface-selected' : 'text-muted-foreground hover:text-foreground'
              )}
            >
              {rotulo}
              {id === 'revisao' && pendentes > 0 && (
                <span aria-label={`${pendentes} para revisar`} className="min-w-4 rounded-full bg-surface-selected px-1 text-center text-[11px] leading-4 tabular-nums">
                  {pendentes}
                </span>
              )}
            </button>
          ))}
        </div>
      </header>
    </section>
  )
}
