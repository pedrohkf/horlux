import { useEffect, useState } from 'react'
import { NOME_DA_IA, type ContextoSessao, type Pet } from '../pets/types'
import { cn } from '../lib/utils'
import { Rosto } from './rosto'
import { formatarTokens } from './progress-line'

/**
 * Pílula preta flutuante no topo da conversa, no estilo da Dynamic Island.
 * Fechada mostra só o Dot e o nome; ao clicar, abre e mostra a IA, o projeto,
 * o estado e a ação de limpar a conversa (com confirmação no mesmo botão).
 * Em conversa estreita desce uma linha, para não cobrir os botões dos cantos.
 * Fica sobre as mensagens (posição absoluta), então a conversa precisa de respiro no topo.
 */
export function PetHeader({ pet, onLimpar, contexto }: { pet: Pet; onLimpar: () => void; contexto?: ContextoSessao }): React.JSX.Element {
  const [aberto, setAberto] = useState(false)
  const [confirmando, setConfirmando] = useState(false)
  const ocupado = pet.estado === 'pensando'

  // Fechar a pílula (ou trocar de pet) cancela a confirmação.
  useEffect(() => setConfirmando(false), [aberto, pet.id])
  useEffect(() => {
    if (!confirmando) return
    const t = setTimeout(() => setConfirmando(false), 4000)
    return () => clearTimeout(t)
  }, [confirmando])

  return (
    <div className="pointer-events-none absolute inset-x-0 top-13 z-10 flex justify-center @2xl:top-3">
      <div
        className={cn(
          'pointer-events-auto flex h-11 items-center rounded-full bg-black text-white ring-1 ring-white/10',
          'transition-transform duration-300 ease-[var(--ease-spring)]'
        )}
      >
        <button
          type="button"
          aria-expanded={aberto}
          aria-label={`${pet.nome}, detalhes do agente`}
          onClick={() => setAberto((v) => !v)}
          className="flex h-11 items-center gap-2.5 rounded-full pl-1.5 pr-4 outline-none transition-transform duration-300 ease-[var(--ease-spring)] focus-visible:ring-2 focus-visible:ring-unread/70 active:scale-95"
        >
          <Rosto pet={pet} estado={pet.estado} tamanho={32} />
          <span className="text-[14px] font-semibold tracking-[-0.224px]">{pet.nome}</span>
          {contexto && <MedidorContexto contexto={contexto} />}
          <span
            className={cn(
              'overflow-hidden whitespace-nowrap text-left text-xs tracking-[-0.12px] text-white/60 transition-[max-width,opacity] duration-500 ease-[var(--ease-spring)]',
              aberto ? 'max-w-72 opacity-100' : 'max-w-0 opacity-0'
            )}
          >
            <span className="pl-1">
              {pet.membros ? `${pet.membros.length} agentes` : ocupado ? 'pensando…' : NOME_DA_IA[pet.ia]} · {pet.projeto}
            </span>
          </span>
        </button>
        <div
          className={cn(
            'overflow-hidden transition-[max-width,opacity] duration-500 ease-[var(--ease-spring)]',
            aberto ? 'max-w-48 opacity-100' : 'pointer-events-none max-w-0 opacity-0'
          )}
        >
          <button
            type="button"
            disabled={ocupado || !aberto}
            tabIndex={aberto ? 0 : -1}
            title="Apaga as mensagens e o contexto deste agente. As notas do cérebro não são afetadas."
            onClick={() => {
              if (!confirmando) return setConfirmando(true)
              setConfirmando(false)
              setAberto(false)
              onLimpar()
            }}
            className={cn(
              'mr-1.5 h-8 whitespace-nowrap rounded-full px-3 text-xs tracking-[-0.12px] outline-none transition-transform active:scale-95 disabled:opacity-40',
              confirmando ? 'bg-white text-black' : 'bg-white/10 text-white/80 hover:bg-white/15'
            )}
          >
            {confirmando ? 'Apagar de vez?' : 'Limpar conversa'}
          </button>
        </div>
      </div>
    </div>
  )
}

/**
 * "20k / 1M" com uma barrinha: quanto da janela de contexto a sessão já usa.
 * Passa para âmbar em 70% e vermelho em 90%, quando o Claude Code está perto de compactar.
 */
function MedidorContexto({ contexto }: { contexto: ContextoSessao }): React.JSX.Element {
  const { usados, janela } = contexto
  const fracao = janela ? Math.min(1, usados / janela) : null
  const cor = fracao === null ? 'bg-white/50' : fracao >= 0.9 ? 'bg-red-400' : fracao >= 0.7 ? 'bg-amber-400' : 'bg-white/70'
  const texto = janela ? `${formatarTokens(usados)} / ${formatarTokens(janela)}` : formatarTokens(usados)
  return (
    <span
      className="flex items-center gap-1.5 text-xs tabular-nums tracking-[-0.12px] text-white/60"
      title={janela ? `Contexto da sessão: ${usados.toLocaleString('pt-BR')} de ${janela.toLocaleString('pt-BR')} tokens (${Math.round((fracao ?? 0) * 100)}%)` : `Contexto da sessão: ${usados.toLocaleString('pt-BR')} tokens`}
    >
      {fracao !== null && (
        <span aria-hidden className="h-1 w-8 overflow-hidden rounded-full bg-white/15">
          <span className={cn('block h-full rounded-full', cor)} style={{ width: `${Math.max(2, fracao * 100)}%` }} />
        </span>
      )}
      <span>{texto}</span>
    </span>
  )
}
