import { invoke } from '@tauri-apps/api/core'

/** Num time, quem recebe a skill. */
export type AreaDaSkill = 'todos' | 'front' | 'back' | 'mercado'

export const AREAS_DA_SKILL: Record<AreaDaSkill, string> = {
  todos: 'Front e Back',
  front: 'Só o Front',
  back: 'Só o Back',
  mercado: 'Só o Mercado'
}

export interface Skill {
  slug: string
  nome: string
  descricao: string
  categoria: string
  /** Instruções em Markdown. */
  conteudo: string
  instalada: boolean
  /** Veio do marketplace (dá para instalar de novo depois de remover). */
  doCatalogo: boolean
  area: AreaDaSkill
  /** Autor e licença, quando a skill veio de fora. */
  credito: string | null
}

export type SkillEntrada = Pick<Skill, 'nome' | 'descricao' | 'categoria' | 'conteudo' | 'area'> & { slug?: string }

export const skillsDb = {
  /** As instaladas e as que o marketplace oferece. */
  listar: () => invoke<Skill[]>('skills_listar'),
  instalar: (slug: string) => invoke<Skill>('skills_instalar', { slug }),
  salvar: (skill: SkillEntrada) => invoke<Skill>('skills_salvar', { skill }),
  remover: (slug: string) => invoke<void>('skills_remover', { slug })
}

/** Como a skill é chamada na conversa (o Claude Code prefixa com o nome do plugin). */
export const comandoDaSkill = (slug: string): string => `/horlux:${slug}`
