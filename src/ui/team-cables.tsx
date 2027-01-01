import { useEffect, useRef } from 'react'
import { desenharCabo, type Ponta } from '../lib/cabo'
import type { Membro } from '../pets/types'

interface Props {
  /** O orquestrador primeiro: é dele que saem os cabos. */
  membros: Membro[]
  blocos: React.RefObject<Record<string, HTMLElement | null>>
  /** Quem está trabalhando agora. */
  ativo?: string
  /** Quem fez uma pergunta: a luz vem dele e segue até quem responde. */
  pergunta?: string
  /** O trabalho parou para esperar a pessoa: o cabo fica aceso, sem luz correndo. */
  esperando: boolean
}

/** 30 quadros por segundo bastam para um movimento lento e poupam bateria. */
const QUADRO = 33
/** Por quanto tempo a luz volta ao orquestrador quando um membro termina. */
const VOLTA = 1800

type Lado = 'direita' | 'esquerda' | 'baixo'

const ladoDe = (a: DOMRect, b: DOMRect): Lado => (b.left > a.right ? 'direita' : b.right < a.left ? 'esquerda' : 'baixo')

/** `i` de `total`: a vez deste cabo entre os que saem do mesmo lado. */
function pontas(quadro: DOMRect, a: DOMRect, b: DOMRect, lado: Lado, i: number, total: number): [Ponta, Ponta] {
  const meio = (i + 1) / (total + 1)
  if (lado === 'baixo') {
    // Janela estreita: os blocos ficam embaixo e o cabo desce.
    return [
      { x: a.left - quadro.left + a.width * meio, y: a.bottom - quadro.top, dx: 0, dy: 1, espaco: a.width / (total + 1) },
      { x: b.left - quadro.left + b.width / 2, y: b.top - quadro.top, dx: 0, dy: -1, espaco: b.width }
    ]
  }
  const s = lado === 'direita' ? 1 : -1
  return [
    { x: (s > 0 ? a.right : a.left) - quadro.left, y: a.top - quadro.top + a.height * meio, dx: s, dy: 0, espaco: a.height / (total + 1) },
    { x: (s > 0 ? b.left : b.right) - quadro.left, y: b.top - quadro.top + b.height / 2, dx: -s, dy: 0, espaco: b.height }
  ]
}

/** Os cabos do time. Só se mexem enquanto alguém trabalha; parados, ficam desenhados e nada roda. */
export function TeamCables({ membros, blocos, ativo, pergunta, esperando }: Props): React.JSX.Element {
  const tela = useRef<HTMLCanvasElement>(null)
  const forcas = useRef<Record<string, number>>({})
  const volta = useRef<{ id: string; ate: number } | null>(null)
  const anterior = useRef<string | undefined>(undefined)

  useEffect(() => {
    const cv = tela.current
    const ctx = cv?.getContext('2d')
    if (!cv || !ctx) return
    const [chefe, ...outros] = membros
    const parado = window.matchMedia('(prefers-reduced-motion: reduce)').matches
    if (anterior.current && anterior.current !== ativo && anterior.current !== chefe.id) {
      volta.current = { id: anterior.current, ate: performance.now() + VOLTA }
    }
    anterior.current = ativo

    let pedido = 0
    let ultimo = 0
    const desenhar = (agora: number): boolean => {
      const quadro = cv.getBoundingClientRect()
      const dpr = window.devicePixelRatio || 1
      const [l, h] = [Math.round(quadro.width * dpr), Math.round(quadro.height * dpr)]
      if (cv.width !== l || cv.height !== h) Object.assign(cv, { width: l, height: h })
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
      ctx.clearRect(0, 0, quadro.width, quadro.height)
      const origem = blocos.current?.[chefe.id]?.getBoundingClientRect()
      if (!origem) return false
      let vivo = false
      const destinos = outros.flatMap((m) => {
        const r = blocos.current?.[m.id]?.getBoundingClientRect()
        return r ? [{ m, r, lado: ladoDe(origem, r) }] : []
      })
      destinos.forEach(({ m, r, lado }) => {
        // Os cabos saem na ordem em que os blocos aparecem na tela, não na da lista: senão se cruzam.
        const irmaos = destinos.filter((d) => d.lado === lado).sort((x, y) => (lado === 'baixo' ? x.r.left - y.r.left : x.r.top - y.r.top))
        const voltando = volta.current?.id === m.id && agora < volta.current.ate
        const alvo = ativo === m.id || pergunta === m.id || voltando ? 1 : 0
        const f = forcas.current[m.id] ?? 0
        const forca = parado || Math.abs(alvo - f) < 0.02 ? alvo : f + (alvo - f) * 0.14
        forcas.current[m.id] = forca
        const corre = !parado && (voltando || ((ativo === m.id || pergunta === m.id) && !esperando))
        vivo ||= forca !== alvo || corre
        // Empilhados em várias fileiras, só o cabo em uso: os outros virariam um novelo.
        if (lado === 'baixo' && irmaos.length > 2 && forca === 0) return
        const [a, b] = pontas(quadro, origem, r, lado, irmaos.findIndex((d) => d.m === m), irmaos.length)
        desenharCabo(ctx, a, b, m.cor, forca, corre ? (voltando || pergunta === m.id ? -1 : 1) : 0, parado ? 0 : agora / 1000)
      })
      return vivo
    }
    const laco = (agora: number): void => {
      if (agora - ultimo >= QUADRO) {
        ultimo = agora
        if (!desenhar(agora)) {
          pedido = 0
          return
        }
      }
      pedido = requestAnimationFrame(laco)
    }
    const acordar = (): void => {
      ultimo = 0
      if (!pedido) pedido = requestAnimationFrame(laco)
    }
    acordar()
    // Um bloco cresce com o texto e a janela muda de tamanho: os cabos acompanham.
    const olho = new ResizeObserver(acordar)
    olho.observe(cv)
    for (const m of membros) {
      const el = blocos.current?.[m.id]
      if (el) olho.observe(el)
    }
    return () => {
      cancelAnimationFrame(pedido)
      olho.disconnect()
    }
  }, [membros, blocos, ativo, pergunta, esperando])

  return <canvas ref={tela} aria-hidden className="pointer-events-none absolute inset-0 size-full" />
}
