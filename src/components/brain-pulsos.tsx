import { useEffect, useRef } from 'react'
import type { ForceGraphMethods } from 'react-force-graph-2d'
import type { GraphNode } from '../shared/types'
import type { Pet } from '../pets/types'
import { comAlfa, corDoNo, halo, pontoNaLigacao } from '../lib/desenho-grafo'
import { raioDoNo } from '../lib/forcas-grafo'

type No = GraphNode & { x: number; y: number }
export interface LigacaoViva {
  source: No | string
  target: No | string
}

interface Props {
  grafico: React.RefObject<ForceGraphMethods | undefined>
  ligacoes: LigacaoViva[]
  /** Nó em foco: os pulsos correm só nas ligações dele. */
  foco: string | null
  /** Nós acesos. Sem foco (um tipo da legenda), só saem pulsos deles. */
  acesos: Set<string> | null
  pets: Pet[]
  largura: number
  altura: number
}

interface Pulso {
  de: No
  para: No
  inicio: number
  dura: number
}

/** Um quadro a cada 33 ms basta para um movimento lento e poupa bateria. */
const QUADRO = 33
const RASTRO = 7
/** Em repouso, o descanso entre um pulso e outro. Nele nada é desenhado. */
const DESCANSO = 1200

/**
 * Pontos de luz que vão das notas aos centros. Fica num canvas próprio: o grafo
 * embaixo só redesenha quando muda. Em repouso há um pulso ou outro; as ligações
 * do foco e as do agente que está pensando ganham mais.
 */
export function BrainPulsos({ grafico, ligacoes, foco, acesos, pets, largura, altura }: Props): React.JSX.Element {
  const tela = useRef<HTMLCanvasElement>(null)
  // `pets` muda a cada pedaço de resposta: o laço lê daqui, sem recomeçar.
  const petsAgora = useRef(pets)
  petsAgora.current = pets

  useEffect(() => {
    const ctx = tela.current?.getContext('2d')
    if (!ctx || ligacoes.length === 0 || window.matchMedia('(prefers-reduced-motion: reduce)').matches) return
    const dpr = window.devicePixelRatio || 1
    // O force-graph troca os ids pelos nós depois que a simulação começa.
    const prontas = (l: LigacaoViva[]): { source: No; target: No }[] =>
      l.filter((x): x is { source: No; target: No } => typeof x.source === 'object' && typeof x.target === 'object')
    const idDe = (x: No | string): string => (typeof x === 'object' ? x.id : x)
    const doFoco = foco ? ligacoes.filter((l) => idDe(l.source) === foco || idDe(l.target) === foco) : acesos ? ligacoes.filter((l) => acesos.has(idDe(l.source))) : ligacoes
    const petDe = (n: No): Pet | undefined =>
      n.category === 'agent' ? petsAgora.current.find((p) => `agent:${p.id}` === n.id) : undefined

    let pulsos: Pulso[] = []
    let chegadas: { no: No; em: number }[] = []
    let ultimo = 0
    let proximo = 0
    let quadro = 0
    let espera = 0
    const centros = new Map<string, No>()

    const laco = (agora: number): void => {
      if (agora - ultimo < QUADRO) {
        quadro = requestAnimationFrame(laco)
        return
      }
      ultimo = agora
      const g = grafico.current
      if (!g) {
        quadro = requestAnimationFrame(laco)
        return
      }

      const pensando = new Set(petsAgora.current.filter((p) => p.estado === 'pensando').map((p) => `agent:${p.id}`))
      const calmo = !foco && pensando.size === 0
      if (agora >= proximo && !(calmo && pulsos.length + chegadas.length > 0)) {
        const doAgente = acesos || pensando.size === 0 ? [] : ligacoes.filter((l) => pensando.has(idDe(l.target)))
        const fonte = prontas(doAgente.length > 0 && Math.random() < 0.7 ? doAgente : doFoco)
        const l = fonte[Math.floor(Math.random() * fonte.length)]
        if (l) pulsos.push({ de: l.source, para: l.target, inicio: agora, dura: 1300 + Math.random() * 700 })
        proximo = agora + (foco ? 140 : doAgente.length > 0 ? 220 : 0)
      }

      ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
      ctx.clearRect(0, 0, largura, altura)
      const k = g.zoom()
      const c = g.centerAt()
      ctx.translate(largura / 2 - c.x * k, altura / 2 - c.y * k)
      ctx.scale(k, k)

      // Agente pensando: a luz em volta dele respira.
      if (pensando.size > 0) {
        if (centros.size === 0) for (const { target } of prontas(ligacoes)) if (target.category === 'agent') centros.set(target.id, target)
        for (const n of centros.values()) {
          if (!pensando.has(n.id)) continue
          halo(ctx, n.x, n.y, raioDoNo(n) * 2.4, corDoNo(n, petDe(n)), 0.2 + 0.14 * Math.sin(agora / 420))
        }
      }

      chegadas = chegadas.filter((x) => agora - x.em < 700)
      for (const { no, em } of chegadas) {
        const t = (agora - em) / 700
        ctx.strokeStyle = comAlfa(corDoNo(no, petDe(no)), 0.4 * (1 - t))
        ctx.lineWidth = 1 / k
        ctx.beginPath()
        ctx.arc(no.x, no.y, raioDoNo(no) * (0.8 + 0.5 * t), 0, 2 * Math.PI)
        ctx.stroke()
      }

      pulsos = pulsos.filter((p) => {
        const t = (agora - p.inicio) / p.dura
        if (t >= 1) {
          chegadas.push({ no: p.para, em: agora })
          return false
        }
        const cor = corDoNo(p.de, petDe(p.de))
        const suave = t * t * (3 - 2 * t)
        for (let i = 0; i < RASTRO; i++) {
          const s = suave - i * 0.022
          if (s < 0) break
          const { x, y } = pontoNaLigacao(p.de, p.para, s)
          ctx.fillStyle = comAlfa(cor, 0.95 * Math.sin(Math.PI * t) * (1 - i / RASTRO))
          ctx.beginPath()
          ctx.arc(x, y, (1.9 - i * 0.18) / Math.sqrt(k), 0, 2 * Math.PI)
          ctx.fill()
        }
        return true
      })

      // Nada na tela: dorme em vez de desenhar quadros vazios.
      if (calmo && pulsos.length === 0 && chegadas.length === 0) {
        proximo = agora + DESCANSO
        espera = window.setTimeout(() => (quadro = requestAnimationFrame(laco)), DESCANSO)
      } else quadro = requestAnimationFrame(laco)
    }
    quadro = requestAnimationFrame(laco)
    return () => {
      cancelAnimationFrame(quadro)
      clearTimeout(espera)
      ctx.setTransform(1, 0, 0, 1, 0, 0)
      ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height)
    }
  }, [grafico, ligacoes, foco, acesos, largura, altura])

  const dpr = window.devicePixelRatio || 1
  return (
    <canvas
      ref={tela}
      aria-hidden
      width={largura * dpr}
      height={altura * dpr}
      style={{ width: largura, height: altura }}
      className="pointer-events-none absolute inset-0"
    />
  )
}
