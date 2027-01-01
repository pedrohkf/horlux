import { useId } from 'react'
import { misturar } from '../lib/cor'
import type { EstadoPet, FormaDot } from '../pets/types'
import { cn } from '../lib/utils'

/** Contorno fechado e sem quinas, a partir da distância do centro em cada ângulo. */
function suave(raio: (angulo: number) => number, pontos = 48): string {
  const p = Array.from({ length: pontos }, (_, i) => {
    const a = (i / pontos) * 2 * Math.PI
    return [50 + raio(a) * Math.cos(a), 50 + raio(a) * Math.sin(a)]
  })
  const em = (i: number): number[] => p[(i + pontos) % pontos]
  const n = (v: number): string => v.toFixed(2)
  const curvas = p.map((_, i) => {
    const [a, b, c, d] = [em(i - 1), em(i), em(i + 1), em(i + 2)]
    return `C${n(b[0] + (c[0] - a[0]) / 6)} ${n(b[1] + (c[1] - a[1]) / 6)} ${n(c[0] - (d[0] - b[0]) / 6)} ${n(c[1] - (d[1] - b[1]) / 6)} ${n(c[0])} ${n(c[1])}`
  })
  return `M${n(p[0][0])} ${n(p[0][1])}${curvas.join('')}Z`
}

// Em texto de caminho (e não em elementos) para o grafo do cérebro desenhar o mesmo pet em canvas.
export const CORPO: Record<FormaDot, string> = {
  circulo: 'M50 7a43 43 0 1 1 0 86a43 43 0 1 1 0-86Z',
  quadrado: suave((a) => 42 / (Math.abs(Math.cos(a)) ** 4 + Math.abs(Math.sin(a)) ** 4) ** 0.25),
  gota: 'M50 6C57 6 61 11 66 17C77 30 88 41 88 56A38 38 0 0 1 12 56C12 41 23 30 34 17C39 11 43 6 50 6Z',
  triangulo: 'M31.8 19A21 21 0 0 1 68.2 19L92.4 61A21 21 0 0 1 74.2 92.5L25.8 92.5A21 21 0 0 1 7.6 61Z',
  blob: suave((a) => 41 * (1 + 0.07 * Math.cos(4 * a)))
}

/** Olhos em cápsula: canto de cada um, tamanho e quanto descem em cada forma. */
export const OLHOS = { xs: [35.5, 56.5], y: 40, largura: 8, altura: 19, cor: '#0d0f13' }
export const DESCE_OLHOS: Record<FormaDot, number> = { circulo: 0, quadrado: 0, blob: 0, gota: 6, triangulo: 11 }

/** A luz vem de cima: claro no topo, a cor do agente no meio e mais fundo embaixo. */
export const tonsDoPet = (cor: string): [number, string][] => [
  [0, misturar(cor, '#ffffff', 0.34)],
  [0.5, cor],
  [1, misturar(cor, '#08090d', 0.3)]
]

interface Props {
  forma: FormaDot
  cor: string
  tamanho?: number
  /** Pensando: os olhos passeiam de um lado para o outro. */
  estado?: EstadoPet
  /** Texto para leitor de tela. Sem ele, o Dot é decorativo. */
  titulo?: string
  className?: string
}

/** O rosto do agente. Parado, só pisca quando é grande: numa lista cheia, nada se mexe à toa. */
export function Dot({ forma, cor, tamanho = 40, estado, titulo, className }: Props): React.JSX.Element {
  const id = useId()
  const movimento = estado === 'pensando' ? 'horlux-olhando' : tamanho >= 48 ? 'horlux-blink animate-[horlux-blink_5.5s_step-end_infinite]' : undefined
  const y = OLHOS.y + (DESCE_OLHOS[forma] ?? 0)
  return (
    <svg
      width={tamanho}
      height={tamanho}
      viewBox="0 0 100 100"
      role={titulo ? 'img' : undefined}
      aria-label={titulo}
      aria-hidden={titulo ? undefined : true}
      className={cn('shrink-0', className)}
    >
      <defs>
        <linearGradient id={`${id}corpo`} x1="0.35" y1="0" x2="0.65" y2="1">
          {tonsDoPet(cor).map(([em, tom]) => (
            <stop key={em} offset={em} stopColor={tom} />
          ))}
        </linearGradient>
        <linearGradient id={`${id}borda`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#fff" stopOpacity="0.6" />
          <stop offset="0.45" stopColor="#fff" stopOpacity="0" />
        </linearGradient>
      </defs>
      <path d={CORPO[forma] ?? CORPO.circulo} fill={`url(#${id}corpo)`} stroke={`url(#${id}borda)`} strokeWidth={2} />
      <g fill={OLHOS.cor} className={movimento} style={{ transformOrigin: `50px ${y + OLHOS.altura / 2}px` }}>
        {OLHOS.xs.map((x) => (
          <rect key={x} x={x} y={y} width={OLHOS.largura} height={OLHOS.altura} rx={OLHOS.largura / 2} />
        ))}
      </g>
    </svg>
  )
}
