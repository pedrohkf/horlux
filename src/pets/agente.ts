import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { JanelaLimite } from './types'

/** O que o Rust avisa durante a resposta de um pet (evento `pet:evento`). */
/** `autor`: num time, o membro que fala. */
export type EventoPet = { petId: string; autor?: string } & (
  | { tipo: 'texto'; texto: string }
  | { tipo: 'atividade'; texto: string; chave: string | null }
  | { tipo: 'saida'; chave: string; texto: string }
  | { tipo: 'uso'; saida: number }
  | { tipo: 'limites'; cincoHoras: JanelaLimite | null; seteDias: JanelaLimite | null }
  | { tipo: 'contexto'; usados: number; janela: number | null }
  | { tipo: 'fim'; sessao: string | null; erro: string | null; bloqueios: string[] }
  | { tipo: 'erro'; mensagem: string }
)

/** Mensagem como o banco a guarda. Nas atividades, `de` só vem preenchido num time. */
export interface MensagemSalva {
  id: string
  petId: string
  tipo: 'texto' | 'atividade'
  de: string
  texto: string
  em: string
}

export interface HistoricoSalvo {
  mensagens: MensagemSalva[]
  sessoes: Record<string, string>
}

/** Pedido do agente para fazer algo além de ler (evento `pet:aprovacao`). */
export interface PedidoAprovacao {
  id: string
  petId: string
  /** Num time, o membro que pede. */
  autor?: string
  ferramenta: string
  /** Frase curta: "Rodar um comando", "Editar src/a.rs"... */
  resumo: string
  /** O comando, o conteúdo ou a troca, para conferir. */
  detalhe: string | null
  /** O modo automático não responde este. */
  soPessoa: boolean
}

/** Mensagens carregadas por agente. */
export const LIMITE_HISTORICO = 100

async function paraBase64(arquivo: File): Promise<string> {
  const bytes = new Uint8Array(await arquivo.arrayBuffer())
  let s = ''
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000))
  return btoa(s)
}

export const agente = {
  enviar: async (petId: string, pasta: string, texto: string, sessao?: string, arquivos: File[] = [], projeto?: string, timeCompleto = false) => {
    const anexos = await Promise.all(arquivos.map(async (a) => ({ nome: a.name, dados: await paraBase64(a) })))
    return invoke<void>('pet_enviar', { petId, pasta, texto, sessao: sessao ?? null, anexos, projeto: projeto ?? null, timeCompleto })
  },
  ouvirAprovacoes: (cb: (p: PedidoAprovacao) => void) => listen<PedidoAprovacao>('pet:aprovacao', (e) => cb(e.payload)),
  responderAprovacao: (id: string, permitir: boolean) => invoke<void>('aprovacao_responder', { id, permitir }),
  modoAuto: (ligado: boolean) => invoke<void>('aprovacao_modo_auto', { ligado }),
  parar: (petId: string) => invoke<void>('pet_parar', { petId }),
  ouvir: (cb: (e: EventoPet) => void) => listen<EventoPet>('pet:evento', (e) => cb(e.payload)),
  carregarHistorico: () => invoke<HistoricoSalvo>('historico_carregar', { limite: LIMITE_HISTORICO }),
  gravarHistorico: (petId: string, mensagens: MensagemSalva[], sessao?: string) =>
    invoke<void>('historico_gravar', { petId, mensagens, sessao: sessao ?? null }),
  limparHistorico: (petId: string) => invoke<void>('historico_limpar', { petId })
}
