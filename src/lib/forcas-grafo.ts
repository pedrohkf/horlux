import { forceCenter, forceLink, forceManyBody, forceSimulation } from 'd3-force-3d'

/** Nó durante a simulação, que acrescenta posição e velocidade. */
interface NoFisico {
  degree: number
  x?: number
  y?: number
  vx?: number
  vy?: number
}
interface Forca {
  (alpha: number): void
  initialize?: (nos: NoFisico[]) => void
}

/** Mesma conta do desenho: `nodeRelSize` 4 e valor 1 + ligações. */
export const raioDoNo = (n: { degree: number }): number => 4 * Math.sqrt(1 + n.degree)

/**
 * Puxa cada nó de leve para o centro. Sem isto, grupos que não têm ligação
 * entre si se repelem para sempre e saem da tela.
 */
function gravidade(forca: number): Forca {
  let nos: NoFisico[] = []
  const f: Forca = (alpha) => {
    for (const n of nos) {
      n.vx = (n.vx ?? 0) - (n.x ?? 0) * forca * alpha
      n.vy = (n.vy ?? 0) - (n.y ?? 0) * forca * alpha
    }
  }
  f.initialize = (l) => {
    nos = l
  }
  return f
}

/** Afasta nós que se encostam. */
function semSobrepor(folga: number): Forca {
  let nos: { no: NoFisico; raio: number }[] = []
  const f: Forca = () => {
    // Em ordem de x: cada nó só olha os próximos até onde ainda poderia encostar.
    nos.sort((a, b) => (a.no.x ?? 0) - (b.no.x ?? 0))
    const maior = nos.reduce((m, n) => Math.max(m, n.raio), 0)
    for (let i = 0; i < nos.length; i++) {
      const { no: a, raio: ra } = nos[i]
      for (let j = i + 1; j < nos.length; j++) {
        const { no: b, raio: rb } = nos[j]
        const dx = (b.x ?? 0) - (a.x ?? 0)
        if (dx > ra + maior + folga) break
        const minimo = ra + rb + folga
        const dy = (b.y ?? 0) - (a.y ?? 0)
        if (dx >= minimo || dy >= minimo || dy <= -minimo) continue
        const d = Math.sqrt(dx * dx + dy * dy) || 0.01
        if (d >= minimo) continue
        const empurrao = ((minimo - d) / d) * 0.35
        // O menor cede mais.
        const parteB = (ra * ra) / (ra * ra + rb * rb)
        b.vx = (b.vx ?? 0) + dx * empurrao * parteB
        b.vy = (b.vy ?? 0) + dy * empurrao * parteB
        a.vx = (a.vx ?? 0) - dx * empurrao * (1 - parteB)
        a.vy = (a.vy ?? 0) - dy * empurrao * (1 - parteB)
      }
    }
  }
  f.initialize = (l) => {
    nos = l.map((no) => ({ no, raio: raioDoNo(no) }))
  }
  return f
}

/** Nó da tela: `casa` é o lugar dele no desenho pronto. */
export interface NoNaTela {
  casa: [number, number]
  x?: number
  y?: number
  vx?: number
  vy?: number
}

/**
 * Mola que prende cada nó à sua casa. Não enfraquece com o tempo da simulação, para
 * a bolinha solta sempre conseguir voltar: o desenho nunca se deforma de vez.
 */
export function voltarPraCasa(forca: number): Forca {
  let nos: NoNaTela[] = []
  const f = (): void => {
    for (const n of nos) {
      n.vx = (n.vx ?? 0) + (n.casa[0] - (n.x ?? 0)) * forca
      n.vy = (n.vy ?? 0) + (n.casa[1] - (n.y ?? 0)) * forca
    }
  }
  f.initialize = (lista: unknown[]): void => {
    nos = lista as NoNaTela[]
  }
  return f as unknown as Forca
}

/** Comprimento da ligação no desenho pronto: parado, ela não puxa ninguém. */
export const distanciaEmCasa = (l: { source: NoNaTela; target: NoNaTela }): number =>
  Math.hypot(l.source.casa[0] - l.target.casa[0], l.source.casa[1] - l.target.casa[1])

/** O que o arranjo precisa saber do grafo. */
export interface EntradaArranjo {
  nos: { id: string; degree: number }[]
  ligacoes: { source: string; target: string }[]
  /** Lugares já conhecidos, na ordem dos nós. Os novos entram perto das ligações deles. */
  inicio?: ([number, number] | null)[]
}
/** `[x, y]` de cada nó, na ordem da entrada. */
export type Posicoes = [number, number][]

/** Dá um lugar de partida a quem não tem: no meio dos vizinhos já colocados. */
function semear(fisicos: (NoFisico & { id: string })[], { ligacoes, inicio }: EntradaArranjo): void {
  if (!inicio) return
  const porId = new Map(fisicos.map((n) => [n.id, n]))
  const vizinhos = new Map<string, [number, number][]>()
  fisicos.forEach((n, i) => {
    const p = inicio[i]
    if (p) [n.x, n.y] = p
  })
  for (const { source, target } of ligacoes)
    for (const [a, b] of [[source, target], [target, source]]) {
      const v = porId.get(b)
      if (v?.x !== undefined && v.y !== undefined) (vizinhos.get(a) ?? vizinhos.set(a, []).get(a)!).push([v.x, v.y])
    }
  fisicos.forEach((n, i) => {
    if (inicio[i]) return
    const v = vizinhos.get(n.id) ?? [[0, 0]]
    // Um desvio pequeno e diferente para cada um: no mesmo ponto eles não se separam.
    n.x = v.reduce((s, p) => s + p[0], 0) / v.length + 30 * Math.cos(i * 2.4)
    n.y = v.reduce((s, p) => s + p[1], 0) / v.length + 30 * Math.sin(i * 2.4)
  })
}

/**
 * Calcula o lugar de cada nó, do começo ao fim. Leva de um a poucos segundos com
 * centenas de notas: roda em `arranjo.worker.ts`, para não travar a tela. `aoAndar`
 * recebe o desenho enquanto ele se forma.
 */
export function arranjar(entrada: EntradaArranjo, aoAndar?: (p: () => Posicoes) => void): Posicoes {
  const { nos, ligacoes, inicio } = entrada
  const fisicos: (NoFisico & { id: string })[] = nos.map((n) => ({ ...n }))
  semear(fisicos, entrada)
  const posicoes = (): Posicoes => fisicos.map((n) => [n.x ?? 0, n.y ?? 0])
  const s = forceSimulation(fisicos, 2)
    .stop()
    // Com quase tudo no lugar, basta acomodar os novos.
    .alpha(inicio ? 0.3 : 1)
    .alphaDecay(0.04)
    .force('carga', forceManyBody().strength(-90).distanceMax(420).theta(1.1))
    .force(
      'ligacao',
      forceLink<NoFisico & { id: string }>(ligacoes.map((l) => ({ ...l })))
        .id((n) => n.id)
        // Quem tem muitas ligações precisa de mais espaço em volta para elas caberem.
        .distance((l) => 24 + 7 * Math.sqrt(Math.max(l.source.degree, l.target.degree)))
    )
    .force('centro', forceCenter())
    .force('gravidade', gravidade(0.07))
    .force('semSobrepor', semSobrepor(3))
  while (s.alpha() >= s.alphaMin()) {
    s.tick()
    aoAndar?.(posicoes)
  }
  return posicoes()
}
