import { useCallback, useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { tipoDe } from '../lib/desenho-grafo'
import { cn } from '../lib/utils'
import { Markdown } from './markdown'
import type { Evidence, ReviewItem } from '../shared/types'

const ROTULO_STATUS: Record<ReviewItem['status'], string> = {
  NEEDS_VERIFICATION: 'Conferir',
  DISPUTED: 'Contestada'
}

const ROTULO_EVIDENCIA: Record<Evidence['result'], string> = {
  SUPPORTS: 'sustenta',
  CONTRADICTS: 'contradiz',
  INCONCLUSIVE: 'inconclusiva'
}

function alvoDaEvidencia(e: Evidence): string {
  if (e.sourcePath) return e.sourcePath + (e.sourceRef ? `:${e.sourceRef}` : '')
  if (e.verificationId) return `execução #${e.verificationId}`
  if (e.commitHash) return `commit ${e.commitHash.slice(0, 7)}`
  return e.type
}

interface Props {
  /** Avisa quantas memórias há na fila, para a aba mostrar o número. */
  onContagem: (n: number) => void
}

export function ReviewQueue({ onContagem }: Props): React.JSX.Element {
  const [itens, setItens] = useState<ReviewItem[] | null>(null)
  const [erro, setErro] = useState<string | null>(null)
  const [aberto, setAberto] = useState<number | null>(null)
  const [nota, setNota] = useState('')
  const [ocupado, setOcupado] = useState(false)

  const carregar = useCallback(() => {
    invoke<ReviewItem[]>('brain_review_queue')
      .then((l) => {
        setItens(l)
        onContagem(l.length)
        setErro(null)
      })
      .catch((e) => setErro(String(e)))
  }, [onContagem])

  useEffect(carregar, [carregar])

  const decidir = async (item: ReviewItem, decisao: 'CONFIRM' | 'INVALIDATE'): Promise<void> => {
    setOcupado(true)
    try {
      await invoke('brain_review_resolve', { id: item.id, decision: decisao, note: nota.trim() || null })
      setNota('')
      setAberto(null)
      carregar()
    } catch (e) {
      setErro(String(e))
    } finally {
      setOcupado(false)
    }
  }

  if (erro) return <p role="alert" className="px-6 pt-16 text-sm text-destructive">Erro: {erro}</p>
  if (itens === null) return <p role="status" className="px-6 pt-16 text-sm text-muted-foreground">Carregando…</p>
  if (itens.length === 0)
    return (
      <p className="flex h-full items-center justify-center p-6 text-center text-sm text-muted-foreground">
        Nada para revisar. Quando um arquivo citado como evidência mudar, a memória aparece aqui.
      </p>
    )

  return (
    // O respiro no topo é do cabeçalho, que flutua por cima.
    <div className="h-full overflow-y-auto px-6 pb-8 pt-16">
      <ul className="mx-auto max-w-2xl space-y-3" aria-label="Memórias para revisar">
        {itens.map((m) => {
          const expandido = aberto === m.id
          return (
            <li key={m.id} className="rounded-[18px] border border-hairline bg-surface p-5">
              <button
                type="button"
                onClick={() => {
                  setAberto(expandido ? null : m.id)
                  setNota('')
                }}
                aria-expanded={expandido}
                className="flex w-full items-start gap-3 rounded-lg text-left outline-none focus-visible:ring-2 focus-visible:ring-unread/60"
              >
                <span
                  className={cn(
                    'order-last shrink-0 rounded-full px-2.5 py-0.5 text-xs tracking-[-0.12px]',
                    m.status === 'DISPUTED' ? 'bg-red-500/15 text-red-400' : 'bg-amber-500/15 text-amber-400'
                  )}
                >
                  {ROTULO_STATUS[m.status]}
                </span>
                <span className="min-w-0 flex-1">
                  <span className="block text-[14px] font-semibold tracking-[-0.224px]">{m.title}</span>
                  <span className="block text-xs tracking-[-0.12px] text-muted-foreground">
                    {tipoDe(m.type).nome} · {m.project} · prioridade {m.priority} · #{m.id}
                  </span>
                </span>
              </button>

              {m.reason && <p className="mt-2 text-xs tracking-[-0.12px] text-muted-foreground">Motivo: {m.reason}</p>}

              {expandido && (
                <div className="mt-4 space-y-4 border-t border-hairline pt-4">
                  <div className="break-words text-[14px] leading-[1.47] tracking-[-0.224px] [&_p]:whitespace-pre-wrap"><Markdown texto={m.content} /></div>
                  <div>
                    <p className="mb-1 text-xs font-semibold text-muted-foreground">Evidências</p>
                    <ul className="space-y-0.5 text-xs tracking-[-0.12px]">
                      {m.evidence.map((e) => (
                        <li key={e.id}>
                          <span className="font-mono">{alvoDaEvidencia(e)}</span>{' '}
                          <span className="text-muted-foreground">
                            · {ROTULO_EVIDENCIA[e.result]} · {e.verifiedAt ? 'verificada' : 'só declarada'}
                          </span>
                        </li>
                      ))}
                      {m.evidence.length === 0 && <li className="text-muted-foreground">Nenhuma.</li>}
                    </ul>
                  </div>
                  <input
                    value={nota}
                    onChange={(e) => setNota(e.target.value)}
                    placeholder="Nota da revisão (opcional)"
                    aria-label="Nota da revisão"
                    className="h-9 w-full rounded-full border border-hairline bg-transparent px-4 text-[14px] tracking-[-0.224px] outline-none focus-visible:ring-2 focus-visible:ring-unread/60"
                  />
                  <div className="flex justify-end gap-2">
                    <button
                      type="button"
                      disabled={ocupado}
                      onClick={() => void decidir(m, 'INVALIDATE')}
                      className="h-8 rounded-full px-4 text-[14px] tracking-[-0.224px] text-red-400 outline-none transition active:scale-95 hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60 disabled:opacity-50"
                    >
                      Não vale mais
                    </button>
                    <button
                      type="button"
                      disabled={ocupado}
                      onClick={() => void decidir(m, 'CONFIRM')}
                      className="h-8 rounded-full bg-foreground px-4 text-[14px] tracking-[-0.224px] text-background outline-none transition active:scale-95 focus-visible:ring-2 focus-visible:ring-unread/60 disabled:opacity-50"
                    >
                      Ainda vale
                    </button>
                  </div>
                </div>
              )}
            </li>
          )
        })}
      </ul>
    </div>
  )
}
