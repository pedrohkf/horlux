import type { Skill } from './skills'

/** Conjunto de skills que se liga inteiro ou em partes. As partes são as skills da `categoria`. */
export interface Pacote {
  categoria: string
  descricao: string
  /** Ordem e agrupamento na gaveta. Parte que não estiver aqui cai em "Outras". */
  grupos: [string, string[]][]
}

export const PACOTES: Pacote[] = [
  {
    categoria: 'Impeccable',
    descricao: 'Design de telas do plano ao acabamento. Use completa ou só as partes que quiser.',
    grupos: [
      ['Planejar', ['design-planejar', 'design-documentar', 'design-extrair']],
      ['Construir', ['design-layout', 'design-cores', 'design-tipografia', 'design-textos', 'design-animacao', 'design-adaptar', 'design-boas-vindas']],
      ['Mudar o tom', ['design-ousar', 'design-suavizar', 'design-enxugar', 'design-encanto', 'design-impressionar']],
      ['Revisar e finalizar', ['design-critica', 'design-auditoria', 'design-resistencia', 'design-desempenho', 'design-acabamento']]
    ]
  }
]

export const partesDe = (p: Pacote, skills: Skill[]): Skill[] => skills.filter((s) => s.doCatalogo && s.categoria === p.categoria)

export function agrupar(p: Pacote, partes: Skill[]): [string, Skill[]][] {
  const conhecidas = new Set(p.grupos.flatMap(([, l]) => l))
  const grupos = p.grupos.map(([nome, l]) => [nome, l.flatMap((slug) => partes.find((s) => s.slug === slug) ?? [])] as [string, Skill[]])
  return [...grupos, ['Outras', partes.filter((s) => !conhecidas.has(s.slug))] as [string, Skill[]]].filter(([, l]) => l.length > 0)
}
