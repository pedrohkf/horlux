import { useEffect, useMemo, useRef, useState } from 'react'
import { SquareTerminal } from 'lucide-react'
import type { PedidoAprovacao } from '../pets/agente'
import { ANTES_DE_CONSTRUIR, estadoDoMembro, linhasDoMembro, O_QUE_FAZ, quemPergunta, ROTULO_ESTADO, tarefasDoTime, type EstadoMembro, type LinhaTerminal } from '../pets/time'
import type { ContextoSessao, Membro, Mensagem, Pet } from '../pets/types'
import { cn } from '../lib/utils'
import { Dot } from './dot'
import { MemberTerminal } from './member-terminal'
import { formatarTokens } from './progress-line'
import { TeamCables } from './team-cables'

interface Props {
  pet: Pet & { membros: Membro[] }
  mensagens: Mensagem[]
  aprovacoes: PedidoAprovacao[]
  contextos: Record<string, ContextoSessao>
  /** A conversa direta com cada membro, pelo id dele. */
  conversas: Record<string, Mensagem[]>
  /** O membro com o terminal aberto. */
  aberto: string | null
  onAbrir: (id: string | null) => void
}

/** Até esta altura (px) o quadro mostra os blocos resumidos. */
const ALTURA_BAIXA = 470

/** Um terminal por membro, ligado ao orquestrador por um cabo. Clicar abre, e ali a pessoa fala direto com ele. */
export function TeamBoard({ pet, mensagens, aprovacoes, contextos, conversas, aberto, onAbrir }: Props): React.JSX.Element {
  const blocos = useRef<Record<string, HTMLElement | null>>({})
  const quadro = useRef<HTMLDivElement>(null)
  const [baixo, setBaixo] = useState(false)
  useEffect(() => {
    const el = quadro.current
    if (!el) return
    const olho = new ResizeObserver(([e]) => setBaixo(e.contentRect.height <= ALTURA_BAIXA))
    olho.observe(el)
    return () => olho.disconnect()
  }, [])
  const { membros } = pet
  const [chefe, ...outros] = membros
  const antes = ANTES_DE_CONSTRUIR.flatMap((p) => outros.filter((m) => m.papel === p))
  const depois = outros.filter((m) => !antes.includes(m)).sort((a, b) => Number(b.papel === 'designer') - Number(a.papel === 'designer'))

  const tarefas = useMemo(() => tarefasDoTime(membros, mensagens), [membros, mensagens])
  const esperando = new Set(aprovacoes.map((a) => a.autor ?? chefe.id))
  const pergunta = quemPergunta(pet, mensagens)
  const estados = Object.fromEntries(membros.map((m) => [m.id, estadoDoMembro(pet, m, tarefas[m.id], esperando, pergunta)]))
  // Tantos blocos podem não caber na altura: quem está em ação fica à vista.
  const emAcao = aprovacoes[0]?.autor ?? (pet.estado === 'pensando' ? pet.ativo : undefined)
  useEffect(() => {
    if (!emAcao) return
    // Espera o quadro mudar de tamanho por causa do cartão de permissão.
    const t = setTimeout(() => blocos.current[emAcao]?.scrollIntoView({ block: 'center', behavior: 'smooth' }), 80)
    return () => clearTimeout(t)
  }, [emAcao, aprovacoes.length])
  const noTerminal = membros.find((m) => m.id === aberto)

  const fechar = (): void => {
    if (aberto) blocos.current[aberto]?.focus()
    onAbrir(null)
  }
  const bloco = (m: Membro): React.JSX.Element => (
    <Bloco
      key={m.id}
      membro={m}
      estado={estados[m.id]}
      tarefa={tarefas[m.id] && `T${tarefas[m.id].id} · ${tarefas[m.id].titulo}`}
      previa={m.id === chefe.id || antes.length === 0}
      linhas={linhasDoMembro(pet, m, mensagens, conversas[m.id]).slice(-3)}
      contexto={contextos[m.id]}
      onAbrir={() => onAbrir(m.id)}
      guardar={(el) => {
        blocos.current[m.id] = el
      }}
    />
  )

  return (
    <div ref={quadro} data-baixo={baixo || undefined} className="time-quadro relative min-h-0 flex-1 overflow-hidden">
      <div className="h-full overflow-y-auto" inert={!!noTerminal}>
        <div
          className={cn(
            'relative flex min-h-full flex-col justify-center gap-14 px-5 pb-6 pt-28 @2xl:pt-[84px]',
            '@3xl:grid @3xl:content-center @3xl:items-center @3xl:justify-center',
            antes.length > 0 ? '@3xl:grid-cols-[repeat(3,minmax(0,15.5rem))] @3xl:gap-x-[clamp(3.5rem,9cqw,10rem)]' : '@3xl:grid-cols-[repeat(2,minmax(0,17.5rem))] @3xl:gap-x-[clamp(4rem,21cqw,16rem)]'
          )}
        >
          <TeamCables membros={membros} blocos={blocos} ativo={pet.estado === 'pensando' ? pet.ativo : undefined} pergunta={pergunta} esperando={esperando.size > 0} />
          <div className="grid @3xl:order-2">{bloco(chefe)}</div>
          {/* Na janela estreita as duas colunas viram uma grade só. */}
          <div className="grid grid-cols-2 items-start gap-5 @3xl:contents">
            {antes.length > 0 && <div className="time-coluna contents @3xl:order-1 @3xl:grid @3xl:gap-3.5">{antes.map(bloco)}</div>}
            <div className="time-coluna contents @3xl:order-3 @3xl:grid @3xl:gap-8">{depois.map(bloco)}</div>
          </div>
        </div>
      </div>
      {noTerminal && <MemberTerminal pet={pet} membro={noTerminal} mensagens={mensagens} diretas={conversas[noTerminal.id]} estados={estados} onTrocar={onAbrir} onFechar={fechar} />}
    </div>
  )
}

interface PropsBloco {
  membro: Membro
  estado: EstadoMembro
  tarefa?: string
  /** Mostra as últimas linhas mesmo parado. */
  previa: boolean
  linhas: LinhaTerminal[]
  contexto?: ContextoSessao
  onAbrir: () => void
  guardar: (el: HTMLElement | null) => void
}

function Bloco({ membro, estado, tarefa, previa, linhas, contexto, onAbrir, guardar }: PropsBloco): React.JSX.Element {
  const trabalhando = estado === 'trabalhando'
  const aceso = trabalhando || estado === 'esperando-voce'
  return (
    <button
      ref={guardar}
      type="button"
      onClick={onAbrir}
      aria-label={`${membro.nome}: ${ROTULO_ESTADO[estado]}. Abrir o terminal`}
      data-aceso={aceso || undefined}
      style={{ '--cor': membro.cor } as React.CSSProperties}
      className="time-bloco group relative min-w-0 rounded-[22px] p-[7px] text-left font-mono outline-none focus-visible:ring-2 focus-visible:ring-unread/70"
    >
      <span className="flex h-full flex-col overflow-hidden rounded-2xl border border-white/8 bg-[#161719]">
        <span className="flex items-center gap-2.5 px-3 pb-2.5 pt-3">
          <Dot forma={membro.forma} cor={membro.cor} tamanho={30} estado={trabalhando ? 'pensando' : undefined} />
          <span className="min-w-0 flex-1">
            <span className="block truncate text-[13px] font-semibold text-white">{membro.nome}</span>
            <span className={cn('block truncate text-[11.5px]', estado === 'esperando-voce' ? 'text-amber-300' : trabalhando ? 'horlux-brilho' : 'text-white/60')}>{ROTULO_ESTADO[estado]}{trabalhando && contexto && contexto.usados > 0 && ` · ${formatarTokens(contexto.usados)}`}</span>
          </span>
          <SquareTerminal aria-hidden size={16} className="hidden shrink-0 text-white/50 transition-colors group-hover:text-white @lg:block" />
        </span>
        <span className={cn('time-tarefa px-3 pb-2.5 text-xs leading-[1.5]', previa || aceso ? 'line-clamp-2' : 'truncate', tarefa ? 'text-white/85' : 'text-white/60')}>{tarefa ?? O_QUE_FAZ[membro.papel]}</span>
        {(previa || aceso) && (
          <span className="time-previa flex h-[4.9rem] flex-col justify-end overflow-hidden border-t border-white/8 bg-black/35 px-3 py-2 text-[11.5px] leading-[1.7]">
          {linhas.length === 0 && <span className="text-white/50">Terminal vazio</span>}
          {linhas.map((l) => (
            <span key={l.id} className="block shrink-0 truncate text-white/65">
              <span style={{ color: membro.cor }}>{l.tipo === 'pedido' ? '❯ ' : l.tipo === 'comando' ? '$ ' : l.tipo === 'nota' ? '· ' : ''}</span>
              {l.tipo === 'fala' ? l.texto.trim().split('\n').at(-1) : l.texto.replace(/\s+/g, ' ')}
            </span>
          ))}
          </span>
        )}
      </span>
    </button>
  )
}
