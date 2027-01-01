import { memo, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { Brain, X } from 'lucide-react'
import { temRascunho } from '../pets/cerebro'
import { linhasDoMembro, O_QUE_FAZ, ROTULO_ESTADO, temTerminal, type EstadoMembro, type LinhaTerminal } from '../pets/time'
import type { Membro, Mensagem, Pet } from '../pets/types'
import { cn } from '../lib/utils'
import { AgentBrain } from './agent-brain'
import { Dot } from './dot'
import { IconButton } from './icon-button'

interface Props {
  pet: Pet
  membro: Membro
  mensagens: Mensagem[]
  /** A conversa dele com a pessoa. */
  diretas?: Mensagem[]
  estados: Record<string, EstadoMembro>
  onTrocar: (id: string) => void
  onFechar: () => void
}

/** Saída longa abre aos poucos, para não esconder o resto. */
const LINHAS_FECHADO = 14

/** O terminal de um membro, por cima do quadro. As abas passam para o dos outros, e o cérebro mostra o que ele carrega. */
export function MemberTerminal({ pet, membro, mensagens, diretas, estados, onTrocar, onFechar }: Props): React.JSX.Element {
  const caixa = useRef<HTMLElement>(null)
  const area = useRef<HTMLDivElement>(null)
  const aba = useRef<HTMLButtonElement>(null)
  const noFim = useRef(true)
  const [cerebro, setCerebro] = useState(false)
  const linhas = linhasDoMembro(pet, membro, mensagens, diretas)
  const trabalhando = estados[membro.id] === 'trabalhando'

  // Com quem dá para falar, o foco é da caixa de escrita.
  useEffect(() => {
    if (!temTerminal(membro)) caixa.current?.focus()
  }, [membro.id]) // eslint-disable-line react-hooks/exhaustive-deps
  // São muitas abas: a aberta fica à vista.
  useEffect(() => {
    aba.current?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }, [membro.id, estados[membro.id]]) // eslint-disable-line react-hooks/exhaustive-deps
  useLayoutEffect(() => {
    noFim.current = true
  }, [membro.id, cerebro])
  // Acompanha o fim, a não ser que a pessoa tenha subido para ler.
  useLayoutEffect(() => {
    if (noFim.current && area.current) area.current.scrollTop = area.current.scrollHeight
  }, [membro.id, mensagens, diretas, cerebro])

  return (
    <section
      ref={caixa}
      tabIndex={-1}
      aria-label={`Terminal de ${membro.nome}`}
      onKeyDown={(e) => e.key === 'Escape' && onFechar()}
      className="time-terminal absolute inset-x-4 bottom-3 top-28 z-10 flex flex-col overflow-hidden rounded-[18px] border border-white/12 bg-[#0b0c0e] shadow-2xl outline-none @2xl:inset-x-10 @2xl:top-[76px]"
    >
      <header className="flex h-12 shrink-0 items-center gap-1 border-b border-white/8 pl-2 pr-2">
        <div className="flex min-w-0 flex-1 gap-1 overflow-x-auto [scrollbar-width:none]">
        {pet.membros?.map((m) => (
          <button
            key={m.id}
            ref={m.id === membro.id ? aba : undefined}
            type="button"
            aria-pressed={m.id === membro.id}
            onClick={() => onTrocar(m.id)}
            className={cn(
              'flex h-8 shrink-0 items-center gap-2 rounded-lg pl-2 pr-3 font-mono text-xs outline-none transition-colors focus-visible:ring-2 focus-visible:ring-unread/60',
              m.id === membro.id ? 'bg-white/10 text-white' : 'text-white/60 hover:text-white'
            )}
          >
            <Dot forma={m.forma} cor={m.cor} tamanho={18} estado={estados[m.id] === 'trabalhando' ? 'pensando' : undefined} />
            {m.nome}
          </button>
        ))}
        </div>
        <span className="hidden shrink-0 px-1 font-mono text-xs text-white/60 @3xl:block">{ROTULO_ESTADO[estados[membro.id]]}</span>
        <button
          type="button"
          aria-pressed={cerebro}
          title={cerebro ? 'Voltar ao terminal' : `Ver o que ${membro.nome} tem`}
          onClick={() => setCerebro(!cerebro)}
          className={cn(
            'relative flex h-8 shrink-0 items-center gap-1.5 rounded-lg px-2.5 text-xs outline-none transition-colors focus-visible:ring-2 focus-visible:ring-unread/60',
            cerebro ? 'bg-white text-black' : 'text-white/70 hover:bg-white/10 hover:text-white'
          )}
        >
          <Brain aria-hidden size={15} /> Cérebro
          {!cerebro && temRascunho(membro.id) && <span role="img" aria-label="Há mudanças não salvas" className="size-[7px] rounded-full bg-amber-300" />}
        </button>
        <IconButton label="Fechar o terminal" onClick={onFechar} className="shrink-0">
          <X size={16} />
        </IconButton>
      </header>
      {cerebro ? (
        <AgentBrain key={membro.id} time={pet.id} membro={membro} sinal={estados[membro.id]} />
      ) : (
        <div
          ref={area}
          role="log"
          onScroll={(e) => {
            const a = e.currentTarget
            noFim.current = a.scrollHeight - a.scrollTop - a.clientHeight < 60
          }}
          className="min-h-0 flex-1 space-y-2 overflow-y-auto px-4 py-3 font-mono text-[12.5px] leading-[1.6] text-white/80"
        >
          {linhas.length === 0 && !trabalhando && (
            <p className="text-white/55">
              {temTerminal(membro)
                ? `${O_QUE_FAZ[membro.papel] ?? membro.nome}. Já abre com as skills e as permissões desta função: escreva embaixo o que você precisa.`
                : `Nada por aqui ainda. Quando ${membro.nome} trabalhar, você vê ao vivo.`}
            </p>
          )}
          {linhas.map((l) => (
            <Linha key={l.id} linha={l} cor={membro.cor} />
          ))}
          {trabalhando && <span aria-hidden className="time-cursor inline-block h-4 w-2 align-middle" style={{ backgroundColor: membro.cor }} />}
        </div>
      )}
    </section>
  )
}

interface PropsLinha {
  linha: LinhaTerminal
  cor: string
}

/** `linhasDoMembro` refaz os objetos a cada vez: o que conta é o conteúdo. */
const mesmaLinha = (a: PropsLinha, b: PropsLinha): boolean =>
  a.cor === b.cor && a.linha.tipo === b.linha.tipo && a.linha.texto === b.linha.texto && a.linha.saida === b.linha.saida

const Linha = memo(function Linha({ linha, cor }: PropsLinha): React.JSX.Element {
  const { tipo, texto, saida } = linha
  if (tipo === 'fala') return <p className="whitespace-pre-wrap break-words text-white/90">{texto}</p>
  return (
    <div>
      <p className={cn('flex gap-2 break-words', tipo === 'nota' ? 'text-white/60' : 'text-white')}>
        <span aria-hidden className="shrink-0" style={{ color: cor }}>
          {tipo === 'pedido' ? '❯' : tipo === 'comando' ? '$' : '·'}
        </span>
        <span className={cn('min-w-0 whitespace-pre-wrap [overflow-wrap:anywhere]', tipo === 'pedido' && 'font-semibold')}>{texto}</span>
      </p>
      {saida && <Saida texto={saida} troca={/^(Editou|Escreveu) /.test(texto)} />}
    </div>
  )
}, mesmaLinha)

function Saida({ texto, troca }: { texto: string; troca: boolean }): React.JSX.Element {
  const [aberta, setAberta] = useState(false)
  const todas = texto.split('\n')
  const sobra = todas.length - LINHAS_FECHADO
  // Do comando interessa o fim; da troca, o começo.
  const linhas = aberta || sobra <= 0 ? todas : troca ? todas.slice(0, LINHAS_FECHADO) : todas.slice(-LINHAS_FECHADO)
  return (
    <div className="ml-4 mt-1 border-l border-white/10 pl-3">
      {sobra > 0 && (
        <button type="button" onClick={() => setAberta(!aberta)} className="rounded text-white/60 underline decoration-dotted underline-offset-4 outline-none hover:text-white focus-visible:ring-2 focus-visible:ring-unread/60">
          {aberta ? 'Mostrar menos' : `Mostrar mais ${sobra} linhas`}
        </button>
      )}
      <pre className="whitespace-pre-wrap font-mono [overflow-wrap:anywhere]">
        {linhas.map((l, i) => (
          <span key={i} className={cn('block min-h-[1.6em]', troca && l[0] === '+' ? 'text-emerald-300' : troca && l[0] === '-' ? 'text-red-300' : 'text-white/65')}>
            {l}
          </span>
        ))}
      </pre>
    </div>
  )
}
