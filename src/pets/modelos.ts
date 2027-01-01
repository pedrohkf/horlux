import { invoke } from '@tauri-apps/api/core'
import type { MembroSalvo } from './agentes-db'

/** Modelo pronto de agente (vem do Rust, a mesma lista que a ferramenta MCP usa). */
export interface ModeloAgente {
  id: string
  label: string
  descricao: string
  forma: string
  cor: string
  instrucoes: string
  /** Skills com que o agente nasce; `null` usa todas as instaladas. */
  skills: string[] | null
  /** Cria um time no lugar de um agente só. */
  time: MembroSalvo[] | null
}

export const listarModelos = () => invoke<ModeloAgente[]>('agents_templates')
