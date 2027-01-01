import { useEffect, useState } from 'react'
import { FileText, Puzzle, Workflow } from 'lucide-react'
import type { PedidoAprovacao } from '../pets/agente'
import { esperandoVoce, usePainel } from '../pets/documentos'
import { useModo, type Modo } from '../pets/modo'
import { comoContato, temTerminal } from '../pets/time'
import type { Anexo, EstadoProjeto, Mensagem, Pet, Progresso, ContextoSessao } from '../pets/types'
import { ApprovalCard } from './approval-card'
import { ChatThread } from './chat-thread'
import { Composer } from './composer'
import { DocumentsView } from './documents-view'
import { IconButton } from './icon-button'
import { ModeSwitch } from './mode-switch'
import { PetHeader } from './pet-header'
import { ProgressLine } from './progress-line'
import { ProjectCard } from './project-card'
import { TeamBoard } from './team-board'
import { TerminalBar } from './terminal-bar'

interface Props {
  pet: Pet
  pets: Pet[]
  mensagens: Mensagem[]
  /** Todas as conversas: a de cada terminal fica no id do membro. */
  conversas: Record<string, Mensagem[]>
  /** `modo`: só para um time, quando a ação pede um dos dois. Sem ele, vale a escolha da pessoa. `contato`: o membro, num terminal. */
  onEnviar: (texto: string, anexos: Anexo[], modo?: Modo, contato?: Pet) => void
  onParar: (id: string) => void
  /** Texto para já deixar escrito na caixa. */
  rascunho?: { n: number; texto: string }
  onLimpar: (id: string) => void
  /** O painel de referências está aberto (o botão de pasta fica sobre ele). */
  refsAbertas: boolean
  /** Abre a tela de peças deste agente. */
  onAbrirPecas: () => void
  /** Tamanho do contexto da sessão deste agente. */
  contexto?: ContextoSessao
  /** O mesmo, por agente e por membro de time. */
  contextos: Record<string, ContextoSessao>
  /** Tempo e tokens de cada resposta em curso, por conversa. */
  progresso: Record<string, Progresso>
  /** Pedidos deste agente, e dos terminais dele, esperando resposta. */
  aprovacoes: PedidoAprovacao[]
  onResponder: (pedido: PedidoAprovacao, permitir: boolean) => void
  /** Projeto que falta baixar ou preparar neste PC. */
  projeto?: EstadoProjeto
  onBaixar: (url?: string) => void
  onInstalar: (comando: string, pasta: string) => void
  onDispensarProjeto: () => void
  /** Modo automático: o agente faz tudo sem pedir permissão. */
  auto: boolean
  onAuto: (ligado: boolean) => void
}

/** O lado direito do app: cabeçalho do pet, mensagens e caixa de escrita. */
export function ChatView({ pet, pets, mensagens, conversas, onEnviar, onParar, onLimpar, onAbrirPecas, refsAbertas, contexto, contextos, progresso, aprovacoes, onResponder, projeto, onBaixar, onInstalar, onDispensarProjeto, auto, onAuto, rascunho }: Props): React.JSX.Element {
  const [visao, setVisao] = useState<'conversa' | 'vivo' | 'documentos'>('conversa')
  /** O membro com o terminal aberto. */
  const [terminal, setTerminal] = useState<string | null>(null)
  const [modo, trocarModo] = useModo(pet.id)
  const { membros } = pet
  const aoVivo = visao === 'vivo'
  const documentos = visao === 'documentos'
  const membro = aoVivo ? membros?.find((m) => m.id === terminal) : undefined
  // Com um terminal aberto, a caixa de escrita fala com aquele membro.
  const contato = membro && temTerminal(membro) ? comoContato(pet, membro) : pet
  const direto = contato !== pet
  const ocupado = contato.estado === 'pensando'
  useEffect(() => setTerminal(null), [pet.id])
  // Cada aviso do time pode ter mexido nos documentos.
  const { painel, erro, recarregar } = usePainel(membros ? pet.projeto : null, `${mensagens.length} ${pet.estado} ${aprovacoes.length}`)
  const pendentes = esperandoVoce(painel)
  return (
    <div className="@container relative flex h-full min-h-0 flex-col">
      <button
        type="button"
        role="switch"
        aria-checked={auto}
        onClick={() => onAuto(!auto)}
        title="Modo automático: o agente edita arquivos e roda comandos sem pedir permissão."
        className={`absolute left-4 top-3 z-20 flex h-8 items-center gap-1.5 rounded-full px-3 text-xs font-medium tracking-[-0.12px] outline-none transition-colors ${auto ? 'bg-amber-400 text-black' : 'bg-surface-hover text-muted-foreground hover:text-foreground'}`}
      >
        <span aria-hidden className={`h-1.5 w-1.5 rounded-full ${auto ? 'bg-black' : 'bg-muted-foreground'}`} />
        Auto {auto ? 'ligado' : 'desligado'}
      </button>
      {membros && (
        <button
          type="button"
          aria-pressed={aoVivo}
          onClick={() => {
            setTerminal(null)
            setVisao(aoVivo ? 'conversa' : 'vivo')
          }}
          title={aoVivo ? 'Voltar para a conversa' : 'Falar direto com o Back, o Front, o Analista... e ver o time trabalhando'}
          className={`absolute left-[146px] top-3 z-20 flex h-8 items-center gap-1.5 rounded-full px-3 text-xs font-medium tracking-[-0.12px] outline-none transition-colors focus-visible:ring-2 focus-visible:ring-unread/60 ${aoVivo ? 'bg-foreground text-background' : 'bg-surface-hover text-muted-foreground hover:text-foreground'}`}
        >
          <Workflow aria-hidden size={14} />
          Terminais
        </button>
      )}
      {membros && (
        <button
          type="button"
          aria-pressed={documentos}
          aria-label={pendentes > 0 ? `Documentos, ${pendentes} esperando você` : 'Documentos'}
          onClick={() => setVisao(documentos ? 'conversa' : 'documentos')}
          title={documentos ? 'Voltar para a conversa' : 'O que o cliente disse, regras e documentos do time'}
          className={`absolute left-[254px] top-3 z-20 flex h-8 items-center gap-1.5 rounded-full px-3 text-xs font-medium tracking-[-0.12px] outline-none transition-colors focus-visible:ring-2 focus-visible:ring-unread/60 ${documentos ? 'bg-foreground text-background' : 'bg-surface-hover text-muted-foreground hover:text-foreground'}`}
        >
          <FileText aria-hidden size={14} />
          <span className="hidden @4xl:inline">Documentos</span>
          {pendentes > 0 && <span aria-hidden className={`tabular-nums ${documentos ? 'text-amber-700' : 'text-amber-400'}`}>{pendentes}</span>}
        </button>
      )}
      {/* Ao lado do botão de pasta, que é do App e fica no canto da janela. */}
      <IconButton
        label={pet.skills ? `Peças do agente: ${pet.skills.length}` : 'Peças do agente: todas as instaladas'}
        onClick={onAbrirPecas}
        className={`absolute top-2 z-20 ${refsAbertas ? 'right-2' : 'right-11'}`}
      >
        <Puzzle size={18} />
        {pet.skills && (
          <span aria-hidden className="absolute -right-0.5 -top-0.5 flex h-4 min-w-4 items-center justify-center rounded-full bg-foreground px-1 text-[10px] font-semibold tabular-nums text-background">
            {pet.skills.length}
          </span>
        )}
      </IconButton>
      <PetHeader pet={pet} onLimpar={() => onLimpar(pet.id)} contexto={contexto} />
      {documentos && membros ? (
        <DocumentsView key={pet.id} projeto={pet.projeto} membros={membros} painel={painel} erro={erro} ocupado={pet.estado === 'pensando'} onMudou={recarregar} onPedir={(t) => onEnviar(t, [], 'time')} />
      ) : aoVivo && membros ? (
        <TeamBoard key={pet.id} pet={{ ...pet, membros }} mensagens={mensagens} aprovacoes={aprovacoes} contextos={contextos} conversas={conversas} aberto={terminal} onAbrir={setTerminal} />
      ) : (
        <ChatThread pet={pet} pets={pets} mensagens={mensagens} aguardando={aprovacoes.some((a) => a.petId === pet.id)} />
      )}
      {progresso[contato.id] && ocupado && !aprovacoes.some((a) => a.petId === contato.id) && <ProgressLine progresso={progresso[contato.id]} />}
      {aprovacoes.length > 0 && (
        // Em janelas baixas o bloco rola por dentro, sem empurrar a caixa de escrita para fora.
        <div className="max-h-[45%] shrink-0 space-y-2 overflow-y-auto px-5 pt-2">
          {aprovacoes.map((p) => (
            <ApprovalCard key={p.id} pet={pet} pedido={p} onResponder={(ok) => onResponder(p, ok)} />
          ))}
        </div>
      )}
      {projeto && (
        <div className="max-h-[45%] shrink-0 overflow-y-auto px-5 pt-2">
          <ProjectCard key={pet.id} pet={pet} estado={projeto} onBaixar={onBaixar} onInstalar={onInstalar} onDispensar={onDispensarProjeto} />
        </div>
      )}
      <Composer
        pet={contato}
        onEnviar={(texto, anexos) => onEnviar(texto, anexos, undefined, contato)}
        ocupado={ocupado}
        onParar={() => onParar(contato.id)}
        rascunho={rascunho}
        rodape={
          direto && membro ? (
            <TerminalBar key={membro.id} membro={membro} vazio={!conversas[membro.id]?.length} ocupado={ocupado} onLimpar={() => onLimpar(membro.id)} />
          ) : (
            membros && <ModeSwitch modo={modo} onTrocar={trocarModo} ocupado={ocupado} />
          )
        }
      />
    </div>
  )
}
