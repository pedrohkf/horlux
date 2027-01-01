import type { Mensagem, Membro, Pet } from './types'

export type EstadoMembro = 'trabalhando' | 'esperando-voce' | 'esperando-time' | 'esperando-resposta' | 'terminou' | 'parou' | 'devolveu' | 'revisao' | 'livre'

export const ROTULO_ESTADO: Record<EstadoMembro, string> = {
  trabalhando: 'Trabalhando',
  'esperando-voce': 'Esperando você',
  'esperando-time': 'Acompanhando',
  'esperando-resposta': 'Esperando resposta',
  terminou: 'Terminou',
  parou: 'Parou',
  devolveu: 'Pediu correção',
  revisao: 'Em revisão',
  livre: 'Livre'
}

/** O que cada papel faz, para quem ainda não recebeu tarefa. */
export const O_QUE_FAZ: Record<string, string> = {
  orquestrador: 'Planeja e passa o trabalho',
  analista: 'Entrevista e grava o plano',
  leitor: 'Lê o código para os outros',
  po: 'Escopo e critérios',
  tl: 'Arquitetura e divisão',
  mercado: 'Vale a pena construir?',
  dados: 'Números do banco',
  designer: 'Referências e visual',
  back: 'API, banco e regras',
  front: 'Telas e componentes',
  qa: 'Confere antes de entregar'
}

/** O time dono de um terminal (`time--front`), ou o próprio agente. */
export const donoDe = (id: string): string => id.split('--')[0]

/** Com quem dá para falar direto. O Maestro é a conversa do time (`tem_terminal`, em terminal.rs). */
export const temTerminal = (m: Membro): boolean => m.papel !== 'orquestrador'

/** O membro como contato: a conversa, a sessão e o botão de parar são só dele. */
export function comoContato(pet: Pet, m: Membro): Pet {
  const estado = pet.terminais?.includes(m.id) ? 'pensando' : 'parado'
  return { ...pet, id: m.id, nome: m.nome, forma: m.forma, cor: m.cor, estado, membros: undefined, ativo: undefined, terminais: undefined }
}

/** Quem pensa antes de construir fica de um lado do quadro; quem constrói e confere, do outro. O Designer fica junto do Front. */
export const ANTES_DE_CONSTRUIR = ['analista', 'leitor', 'po', 'tl', 'mercado', 'dados']

export interface TarefaDoMembro {
  id: string
  titulo: string
  fim?: 'terminou' | 'parou' | 'devolveu' | 'revisao'
}

// Avisos que o motor escreve na conversa (`avisar`, em agentes/time.rs). Ficam no histórico,
// então a tela se refaz ao reabrir o app.
const PASSOU = /^Passou a T(\d+) para (.+?): (.*)$/s
const FIM: [RegExp, NonNullable<TarefaDoMembro['fim']>][] = [
  [/^Terminou a T(\d+)/, 'terminou'],
  [/^Parou na T(\d+)/, 'parou'],
  [/^Reprovou na T(\d+)/, 'devolveu'],
  [/^A T(\d+) ficou em revisão/, 'revisao']
]

const PERGUNTOU = /^Perguntou na T\d+ a /

/** Quem parou no meio da tarefa e espera a resposta de um colega. */
export function quemPergunta(pet: Pet, mensagens: Mensagem[]): string | undefined {
  if (pet.estado !== 'pensando') return undefined
  for (let i = mensagens.length - 1; i >= 0; i--) {
    const m = mensagens[i]
    // Uma conversa nova ou uma tarefa nova encerra a dúvida anterior.
    if (m.de === 'usuario' || (m.tipo === 'atividade' && PASSOU.test(m.texto))) return undefined
    if (m.tipo === 'atividade' && PERGUNTOU.test(m.texto)) return pet.ativo === m.de ? undefined : m.de
  }
  return undefined
}

/** A tarefa mais recente de cada membro, pelo id dele. */
export function tarefasDoTime(membros: Membro[], mensagens: Mensagem[]): Record<string, TarefaDoMembro> {
  const tarefas: Record<string, TarefaDoMembro> = {}
  for (const m of mensagens) {
    if (m.tipo !== 'atividade') continue
    const passou = PASSOU.exec(m.texto)
    if (passou) {
      const dono = membros.find((x) => x.nome === passou[2])
      if (dono) tarefas[dono.id] = { id: passou[1], titulo: passou[3] }
      continue
    }
    for (const [regra, fim] of FIM) {
      const id = regra.exec(m.texto)?.[1]
      const dono = id && Object.keys(tarefas).find((k) => tarefas[k].id === id)
      if (dono) tarefas[dono] = { ...tarefas[dono], fim }
    }
  }
  return tarefas
}

export function estadoDoMembro(pet: Pet, membro: Membro, tarefa: TarefaDoMembro | undefined, esperando: ReadonlySet<string>, pergunta?: string): EstadoMembro {
  const orquestrador = pet.membros?.[0].id
  if (esperando.has(membro.id)) return 'esperando-voce'
  if (pet.terminais?.includes(membro.id)) return 'trabalhando'
  if (pergunta === membro.id) return 'esperando-resposta'
  if (pet.estado === 'pensando') {
    if ((pet.ativo ?? orquestrador) === membro.id) return 'trabalhando'
    if (membro.id === orquestrador) return 'esperando-time'
  }
  return tarefa?.fim ?? 'livre'
}

export type LinhaTerminal = {
  id: string
  tipo: 'pedido' | 'comando' | 'nota' | 'fala'
  texto: string
  saida?: string
}

function linhaDaAtividade(m: Extract<Mensagem, { tipo: 'atividade' }>): LinhaTerminal {
  const comando = /^Rodou `(.*)`$/s.exec(m.texto)?.[1]
  return { id: m.id, tipo: comando ? 'comando' : 'nota', texto: comando ?? m.texto, saida: m.saida }
}

/** O que passou pelo terminal de um membro: o que ele fez no time e, em `diretas`, a conversa dele com a pessoa. */
export function linhasDoMembro(pet: Pet, membro: Membro, mensagens: Mensagem[], diretas: Mensagem[] = []): LinhaTerminal[] {
  const noTime = linhasNoTime(pet, membro, mensagens)
  if (diretas.length === 0) return noTime
  const quando = new Map([...mensagens, ...diretas].map((m) => [m.id, m.em]))
  const aqui = diretas.map((m): LinhaTerminal => (m.tipo === 'atividade' ? linhaDaAtividade(m) : { id: m.id, tipo: m.de === 'usuario' ? 'pedido' : 'fala', texto: m.texto || (m.anexos ?? []).map((a) => a.nome).join(', ') }))
  return [...noTime, ...aqui].sort((a, b) => (quando.get(a.id) ?? '').localeCompare(quando.get(b.id) ?? ''))
}

function linhasNoTime(pet: Pet, membro: Membro, mensagens: Mensagem[]): LinhaTerminal[] {
  const orquestrador = pet.membros?.[0].id === membro.id
  const linhas: LinhaTerminal[] = []
  for (const m of mensagens) {
    if (m.tipo === 'texto') {
      if (m.de === membro.id || (orquestrador && m.de === pet.id)) linhas.push({ id: m.id, tipo: 'fala', texto: m.texto })
      else if (m.de === 'usuario' && orquestrador) linhas.push({ id: m.id, tipo: 'pedido', texto: m.texto })
      continue
    }
    const passou = PASSOU.exec(m.texto)
    if (passou && passou[2] === membro.nome) linhas.push({ id: m.id, tipo: 'pedido', texto: `T${passou[1]} ${passou[3]}` })
    // No modo de um agente quem fala é o próprio contato: aparece no bloco do Maestro.
    if (m.de !== membro.id && !(orquestrador && !m.de)) continue
    linhas.push(linhaDaAtividade(m))
  }
  return linhas
}
