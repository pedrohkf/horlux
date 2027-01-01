export type FormaDot = 'circulo' | 'gota' | 'triangulo' | 'quadrado' | 'blob'
export type IaDoPet = 'claude-code' | 'codex' | 'gemini'
/** Andamento da resposta em curso: quando começou e quantos tokens já gerou. */
export interface Progresso {
  inicio: number
  saida: number
}

/** Quanto da janela de contexto a sessão já ocupa. `janela` só é conhecida depois da primeira resposta. */
export interface ContextoSessao {
  usados: number
  janela?: number
}

/** Uso de uma janela do plano: `uso` de 0 a 1, `reiniciaEm` em segundos (epoch). */
export interface JanelaLimite {
  uso: number
  reiniciaEm: number
}

export interface LimitesPlano {
  cincoHoras?: JanelaLimite
  seteDias?: JanelaLimite
}

export type EstadoPet = 'parado' | 'pensando'

/** Uma das carinhas de um time. `id` é como ele assina as mensagens. */
export interface Membro {
  id: string
  papel: string
  nome: string
  forma: FormaDot
  cor: string
}

export interface Pet {
  id: string
  nome: string
  projeto: string
  ia: IaDoPet
  forma: FormaDot
  cor: string
  estado: EstadoPet
  /** Pasta do projeto onde o agente roda. Sem ela, o pet ainda não consegue conversar. */
  pasta?: string
  /** Skills que ele carrega; `null` usa todas as instaladas. */
  skills: string[] | null
  /** Só nos times: quem o compõe, com o orquestrador primeiro. */
  membros?: Membro[]
  /** Num time respondendo: o membro que está com a palavra. */
  ativo?: string
  /** Num time: os membros que estão respondendo no terminal deles, direto para a pessoa. */
  terminais?: string[]
  fixado: boolean
  naoLida: boolean
  ultimaMensagem: string
}

/** O que falta para o projeto do agente ser usado neste PC. Sem valor: nada a mostrar. */
export type EstadoProjeto =
  | { fase: 'ausente' | 'baixando'; repoUrl?: string; destino?: string; erro?: string }
  | { fase: 'instalar' | 'instalando'; comando: string; pasta: string; erro?: string }

export interface Anexo {
  id: string
  nome: string
  /** MIME type; imagens ganham miniatura. */
  tipo: string
  /** URL local (object URL) para pré-visualizar imagens. */
  url: string
  /** O arquivo em si, para mandar ao agente. */
  arquivo?: File
}

/** `de` é 'usuario' ou o id de quem falou: o pet, outro pet ou um membro do time. */
export type Mensagem =
  | { id: string; tipo: 'texto'; de: string; texto: string; em: string; anexos?: Anexo[] }
  | {
      id: string
      tipo: 'atividade'
      /** Num time, o membro que fez. */
      de?: string
      texto: string
      em: string
      /** Liga a atividade ao que ela devolveu. */
      chave?: string
      /** Saída do comando ou linhas trocadas. Fica só na memória: não vai para o banco. */
      saida?: string
    }

export const NOME_DA_IA: Record<IaDoPet, string> = {
  'claude-code': 'Claude Code',
  codex: 'Codex',
  gemini: 'Gemini'
}
