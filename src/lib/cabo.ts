/** O cabo entre dois blocos: fios que ondulam, pontas em funil e a luz que corre. */

export interface Ponta {
  x: number
  y: number
  /** Para onde o cabo sai, em vetor unitário. */
  dx: number
  dy: number
  /** Quanto cabe para a ponta neste lado do bloco, em pixels. */
  espaco: number
}

const FIOS = [
  { largura: 1.3, alfa: 0.95, amplitude: 3, voltas: 0.5, fase: 0, passo: 0.9 },
  { largura: 2.6, alfa: 0.34, amplitude: 10, voltas: 1, fase: 1.4, passo: -0.7 },
  { largura: 5, alfa: 0.16, amplitude: 15, voltas: 0.75, fase: 3.1, passo: 0.55 }
]
const PASSOS = 44
const FUNIL = { altura: 21, comprimento: 36 }

const rgb = (hex: string): number[] => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16))
const tinta = (c: number[], alfa: number): string => `rgb(${c[0]} ${c[1]} ${c[2]} / ${alfa})`

/** Distância entre os blocos no sentido em que o cabo sai. */
const vao = (a: Ponta, b: Ponta): number => Math.max(24, Math.abs((b.x - a.x) * a.dx + (b.y - a.y) * a.dy))

/** Ponto da curva em `u` (0 a 1) e a direção perpendicular a ela. */
function naCurva(a: Ponta, b: Ponta, u: number): { x: number; y: number; nx: number; ny: number } {
  const folga = vao(a, b) * 0.6
  const [x1, y1, x2, y2] = [a.x + a.dx * folga, a.y + a.dy * folga, b.x + b.dx * folga, b.y + b.dy * folga]
  const v = 1 - u
  const x = v ** 3 * a.x + 3 * v * v * u * x1 + 3 * v * u * u * x2 + u ** 3 * b.x
  const y = v ** 3 * a.y + 3 * v * v * u * y1 + 3 * v * u * u * y2 + u ** 3 * b.y
  const tx = v * v * (x1 - a.x) + 2 * v * u * (x2 - x1) + u * u * (b.x - x2)
  const ty = v * v * (y1 - a.y) + 2 * v * u * (y2 - y1) + u * u * (b.y - y2)
  const n = Math.hypot(tx, ty) || 1
  return { x, y, nx: -ty / n, ny: tx / n }
}

function funil(ctx: CanvasRenderingContext2D, p: Ponta, cor: number[], forca: number, tamanho: number): void {
  for (const [escala, alfa] of [[1.5, 0.14], [1.2, 0.25], [1, 0.95]]) {
    const [alto, longo] = [Math.min(FUNIL.altura * Math.sqrt(tamanho), p.espaco * 0.42) * escala, FUNIL.comprimento * escala * tamanho]
    const luz = ctx.createLinearGradient(p.x, p.y, p.x + p.dx * longo, p.y + p.dy * longo)
    luz.addColorStop(0, tinta(cor, alfa * (0.45 + 0.55 * forca)))
    luz.addColorStop(1, tinta(cor, 0))
    ctx.fillStyle = luz
    ctx.beginPath()
    for (const lado of [1, -1]) {
      for (let i = 0; i <= 12; i++) {
        const s = (lado === 1 ? i : 12 - i) / 12
        const aberto = (alto * (1 - s) ** 4 + 0.7) * lado
        ctx.lineTo(p.x + p.dx * longo * s - p.dy * aberto, p.y + p.dy * longo * s + p.dx * aberto)
      }
    }
    ctx.fill()
  }
}

/**
 * `forca` de 0 (parado) a 1 (trabalhando). `sentido` 1 leva a luz de `a` para `b`, -1 traz de volta,
 * 0 não tem luz correndo.
 */
export function desenharCabo(ctx: CanvasRenderingContext2D, a: Ponta, b: Ponta, corHex: string, forca: number, sentido: -1 | 0 | 1, segundos: number): void {
  const cor = rgb(corHex)
  const claro = cor.map((c) => Math.round(255 + (c - 255) * 0.35 * forca))
  // Cabo curto: fios mais juntos e pontas menores, para não virar um nó.
  const tamanho = Math.min(1, vao(a, b) / 170)
  ctx.lineCap = ctx.lineJoin = 'round'
  for (const f of FIOS) {
    ctx.beginPath()
    for (let i = 0; i <= PASSOS; i++) {
      const u = i / PASSOS
      const p = naCurva(a, b, u)
      const d = Math.sin(Math.PI * u) * f.amplitude * tamanho * Math.sin(u * f.voltas * 2 * Math.PI + f.fase + segundos * f.passo * 2)
      ctx.lineTo(p.x + p.nx * d, p.y + p.ny * d)
    }
    ctx.strokeStyle = tinta(claro, f.alfa * (0.3 + 0.7 * forca))
    ctx.lineWidth = f.largura
    ctx.stroke()
  }
  funil(ctx, a, claro, forca, tamanho)
  funil(ctx, b, claro, forca, tamanho)
  if (!sentido) return

  for (const atraso of [0, 0.5]) {
    const cabeca = (segundos * 0.55 + atraso) % 1
    for (let i = 14; i >= 0; i--) {
      const s = cabeca - i * 0.012
      if (s < 0) continue
      const p = naCurva(a, b, sentido === 1 ? s : 1 - s)
      const brilho = (1 - i / 15) * forca * Math.min(1, (1 - cabeca) * 6)
      const raio = i === 0 ? 11 : 4
      const luz = ctx.createRadialGradient(p.x, p.y, 0, p.x, p.y, raio)
      luz.addColorStop(0, i === 0 ? tinta([255, 255, 255], brilho) : tinta(cor, brilho * 0.8))
      luz.addColorStop(i === 0 ? 0.3 : 0.5, tinta(cor, brilho * 0.5))
      luz.addColorStop(1, tinta(cor, 0))
      ctx.fillStyle = luz
      ctx.fillRect(p.x - raio, p.y - raio, raio * 2, raio * 2)
    }
  }
}
