import { invoke } from '@tauri-apps/api/core'

export type PastaDoCerebro = 'instrucoes' | 'skills' | 'memorias' | 'documentos'

/** Um arquivo do cérebro de um membro do time (`agentes/cerebro.rs`). */
export interface ArquivoDoCerebro {
  id: string
  pasta: PastaDoCerebro
  nome: string
  texto: string
  editavel: boolean
  nota: string
  /** O que a mudança alcança. */
  aviso: string
  /** O texto que veio com o app, se a pessoa trocou. */
  original: string | null
}

export const cerebroDb = {
  abrir: (time: string, papel: string) => invoke<ArquivoDoCerebro[]>('cerebro_abrir', { time, papel }),
  /** `antes`: o texto de onde a pessoa partiu. Se o arquivo mudou desde então, o Rust recusa. */
  salvar: (time: string, papel: string, arquivo: string, antes: string, depois: string) =>
    invoke<void>('cerebro_salvar', { time, papel, arquivo, antes, depois })
}

/** Edição ainda não salva de um arquivo. */
export interface Rascunho {
  antes: string
  texto: string
}

/** Por membro. Fica fora da tela: fechar o terminal ou trocar de conversa não perde o que foi escrito. */
const guardados = new Map<string, Record<string, Rascunho>>()

export const rascunhosDe = (membro: string): Record<string, Rascunho> => guardados.get(membro) ?? {}
export const guardarRascunhos = (membro: string, r: Record<string, Rascunho>): void => void guardados.set(membro, r)
export const mudou = (r: Rascunho | undefined): boolean => !!r && r.texto !== r.antes
export const temRascunho = (membro: string): boolean => Object.values(rascunhosDe(membro)).some(mudou)
