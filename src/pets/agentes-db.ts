import { invoke } from '@tauri-apps/api/core'
import type { FormaDot, IaDoPet, Membro, Pet } from './types'

/** Membro de um time como o Rust o guarda. */
export interface MembroSalvo {
  role: string
  name: string
  shape: FormaDot
  color: string
}

/** O mesmo id que o Rust usa (`id_do_membro` em brain/time.rs). */
export const paraMembros = (time: string, membros: MembroSalvo[]): Membro[] =>
  membros.map((m) => ({ id: `${time}--${m.role}`, papel: m.role, nome: m.name, forma: m.shape, cor: m.color }))

/** Agente como o banco o guarda (`agents_list`). */
export interface AgenteSalvo {
  id: string
  name: string
  project: string
  engine: IaDoPet
  shape: FormaDot
  color: string
  folder: string | null
  repoUrl: string | null
  instructions: string
  autoMode: boolean
  pinned: boolean
  createdAt: string
  skills: string[] | null
  team: MembroSalvo[] | null
}

export interface NovoAgente {
  name: string
  project: string
  engine: IaDoPet
  shape?: FormaDot
  color?: string
  folder?: string
  repoUrl?: string
  instructions?: string
  autoMode?: boolean
  pinned?: boolean
  /** Sem valor: as do modelo. */
  skills?: string[]
}

export const agentesDb = {
  listar: () => invoke<AgenteSalvo[]>('agents_list'),
  criar: (agent: NovoAgente, template?: string) => invoke<AgenteSalvo>('agents_create', { agent, template: template ?? null }),
  /** `null`: volta a usar todas as instaladas. */
  definirSkills: (id: string, skills: string[] | null) => invoke<void>('agents_set_skills', { id, skills }),
  arquivar: (id: string) => invoke<void>('agents_archive', { id }),
  /** Onde o projeto do agente está neste PC (ou onde ficaria, na raiz do Horlux). */
  projeto: (id: string) => invoke<ResolucaoProjeto>('projeto_resolver', { id }),
  /** Baixa o repositório para a raiz do Horlux; com `url`, guarda o endereço no agente. */
  baixarProjeto: (id: string, url?: string) => invoke<ResolucaoProjeto>('projeto_baixar', { id, url: url ?? null }),
  /** Repositórios do GitHub da pessoa; com `id`, os parecidos com o projeto do agente primeiro. */
  repositorios: (id?: string) => invoke<Catalogo>('repositorios_listar', { id: id ?? null }),
  /** O que falta no projeto baixado: dependências e `.env`. */
  preparo: (id: string) => invoke<PreparoProjeto>('projeto_preparo', { id }),
  /** Roda scripts do projeto: só com o `comando` que a pessoa viu e aprovou. */
  instalar: (id: string, comando: string) => invoke<void>('projeto_instalar', { id, comando }),
}

export interface Catalogo {
  repos: { nome: string; privado: boolean }[]
  sugerido: string | null
}

export interface PreparoProjeto {
  pasta: string
  instalar: string | null
  faltaEnv: boolean
}

export interface ResolucaoProjeto {
  pasta: string | null
  origem: 'banco' | 'raiz' | null
  destino: string | null
  repoUrl: string | null
}

/** O banco guarda o agente; o resto do Pet (estado, não lida, última mensagem) é da tela. */
export function paraPet(a: AgenteSalvo): Pet {
  return {
    id: a.id,
    nome: a.name,
    projeto: a.project,
    ia: a.engine,
    forma: a.shape,
    cor: a.color,
    estado: 'parado',
    pasta: a.folder ?? undefined,
    skills: a.skills,
    membros: a.team ? paraMembros(a.id, a.team) : undefined,
    fixado: a.pinned,
    naoLida: false,
    ultimaMensagem: 'Nenhuma mensagem ainda',
  }
}

/** No cérebro cada membro de um time assina as próprias notas: entram na lista como se fossem agentes. */
export const comMembros = (pets: Pet[]): Pet[] =>
  pets.flatMap((p) => [
    p,
    ...(p.membros ?? []).map((m): Pet => ({
      ...p,
      id: m.id,
      nome: `${m.nome} (${p.nome})`,
      forma: m.forma,
      cor: m.cor,
      estado: p.estado === 'pensando' && p.ativo === m.id ? 'pensando' : 'parado',
      membros: undefined
    }))
  ])
