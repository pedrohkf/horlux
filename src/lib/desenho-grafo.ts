import type { GraphNode } from '../shared/types'
import type { Pet } from '../pets/types'
import { CORPO, DESCE_OLHOS, OLHOS, tonsDoPet } from '../ui/dot'
import { raioDoNo } from './forcas-grafo'

/** Tipos de nota, na ordem da legenda. Tons de mesma força: nenhum grita mais que o outro. */
export const TIPOS: Record<string, { nome: string; cor: string }> = {
  ARCHITECTURE: { nome: 'Arquitetura', cor: '#7cc4f5' },
  DECISION: { nome: 'Decisão', cor: '#8f9bff' },
  CONTRACT: { nome: 'Contrato', cor: '#bb9dfb' },
  IMPLEMENTATION: { nome: 'Implementação', cor: '#6fd6ae' },
  CONVENTION: { nome: 'Convenção', cor: '#eec57a' },
  BUG: { nome: 'Bug', cor: '#ff8a80' },
  TASK: { nome: 'Tarefa', cor: '#f29ac8' },
  GENERAL: { nome: 'Geral', cor: '#a9afb8' }
}
export const tipoDe = (tipo: string | null): { nome: string; cor: string } => TIPOS[tipo ?? ''] ?? TIPOS.GENERAL

export const STATUS: Record<string, string> = {
  ACTIVE: 'Ativa',
  NEEDS_VERIFICATION: 'Conferir',
  DISPUTED: 'Contestada',
  SUPERSEDED: 'Substituída',
  INVALIDATED: 'Não vale mais'
}

/** Quanto as ligações se curvam. Quem anda por cima delas usa `pontoNaLigacao`. */
export const CURVA = 0.14

interface Ponto {
  x: number
  y: number
}

/** Ponto em `t` (0 a 1) da ligação, com a mesma curva que o force-graph desenha. */
export function pontoNaLigacao(a: Ponto, b: Ponto, t: number): Ponto {
  const cx = (a.x + b.x) / 2 + CURVA * (b.y - a.y)
  const cy = (a.y + b.y) / 2 - CURVA * (b.x - a.x)
  const u = 1 - t
  return { x: u * u * a.x + 2 * u * t * cx + t * t * b.x, y: u * u * a.y + 2 * u * t * cy + t * t * b.y }
}

/** `#rrggbb` com transparência. */
export function comAlfa(hex: string, alfa: number): string {
  const n = parseInt(hex.slice(1), 16)
  return `rgba(${(n >> 16) & 255},${(n >> 8) & 255},${n & 255},${alfa})`
}

export const ehCentro = (n: GraphNode): boolean => n.category !== 'memory' && n.category !== 'source'
const BRANCO = '#f2f3f5'
const CINZA = '#8b9099'

export function corDoNo(n: GraphNode, pet?: Pet): string {
  if (n.category === 'memory') return tipoDe(n.type).cor
  if (n.category === 'agent') return /^#[0-9a-f]{6}$/i.test(pet?.cor ?? '') ? pet!.cor : CINZA
  return n.category === 'project' ? BRANCO : CINZA
}

const caminhos = new Map<string, Path2D>()
function caminhoDoPet(pet?: Pet): Path2D {
  const d = CORPO[pet?.forma ?? 'circulo'] ?? CORPO.circulo
  let c = caminhos.get(d)
  if (!c) caminhos.set(d, (c = new Path2D(d)))
  return c
}

function disco(ctx: CanvasRenderingContext2D, x: number, y: number, r: number): void {
  ctx.beginPath()
  ctx.arc(x, y, r, 0, 2 * Math.PI)
}

const luzes = new Map<string, HTMLCanvasElement>()
/** O halo de cada cor, pintado uma vez: criar o gradiente a cada quadro custa caro. */
function luzDe(cor: string): HTMLCanvasElement {
  let c = luzes.get(cor)
  if (c) return c
  c = document.createElement('canvas')
  c.width = c.height = 128
  const ctx = c.getContext('2d')
  if (ctx) {
    const g = ctx.createRadialGradient(64, 64, 64 * 0.2, 64, 64, 64)
    g.addColorStop(0, cor)
    g.addColorStop(1, comAlfa(cor, 0))
    ctx.fillStyle = g
    ctx.fillRect(0, 0, 128, 128)
  }
  luzes.set(cor, c)
  return c
}

/** Luz suave em volta de um centro. */
export function halo(ctx: CanvasRenderingContext2D, x: number, y: number, r: number, cor: string, alfa: number): void {
  const antes = ctx.globalAlpha
  ctx.globalAlpha = antes * alfa
  ctx.drawImage(luzDe(cor), x - r, y - r, 2 * r, 2 * r)
  ctx.globalAlpha = antes
}

/**
 * Projeto é um ponto de luz, agente é o próprio pet, escopo é um anel, nota é um
 * ponto da cor do tipo e arquivo é um grão cinza. `alfa` apaga quem está fora do foco.
 */
export function desenharNo(ctx: CanvasRenderingContext2D, n: GraphNode & Ponto, escala: number, alfa: number, fundo: string, pet?: Pet): void {
  const { x, y } = n
  const r = raioDoNo(n)
  const cor = corDoNo(n, pet)
  ctx.save()
  if (ehCentro(n)) {
    // Tampa as ligações que chegam por baixo, senão elas aparecem no centro apagado.
    ctx.fillStyle = fundo
    disco(ctx, x, y, r * (n.category === 'project' ? 0.5 : 0.6))
    ctx.fill()
  }
  ctx.globalAlpha = alfa
  if (n.category === 'project') {
    halo(ctx, x, y, r * 1.5, cor, 0.26)
    ctx.fillStyle = cor
    disco(ctx, x, y, r * 0.5)
    ctx.fill()
  } else if (n.category === 'agent') {
    halo(ctx, x, y, r * 1.7, cor, 0.24)
    ctx.translate(x - r * 0.85, y - r * 0.85)
    ctx.scale((r * 1.7) / 100, (r * 1.7) / 100)
    const luz = ctx.createLinearGradient(35, 7, 65, 93)
    for (const [em, tom] of tonsDoPet(cor)) luz.addColorStop(em, tom)
    ctx.fillStyle = luz
    ctx.fill(caminhoDoPet(pet))
    ctx.fillStyle = OLHOS.cor
    for (const ox of OLHOS.xs) {
      ctx.beginPath()
      ctx.roundRect(ox, OLHOS.y + (DESCE_OLHOS[pet?.forma ?? 'circulo'] ?? 0), OLHOS.largura, OLHOS.altura, OLHOS.largura / 2)
      ctx.fill()
    }
  } else if (n.category === 'scope') {
    ctx.strokeStyle = cor
    ctx.lineWidth = Math.max(1.5, 1.2 / escala)
    ctx.fillStyle = comAlfa(cor, 0.12)
    disco(ctx, x, y, r * 0.6)
    ctx.fill()
    ctx.stroke()
  } else {
    const apagada = n.status === 'SUPERSEDED' || n.status === 'INVALIDATED'
    ctx.globalAlpha = alfa * (apagada ? 0.3 : 1)
    ctx.fillStyle = n.category === 'source' ? comAlfa(cor, 0.55) : cor
    disco(ctx, x, y, r * (n.category === 'source' ? 0.4 : 0.62))
    ctx.fill()
    if (n.status === 'NEEDS_VERIFICATION' || n.status === 'DISPUTED') {
      // Anel em volta: esta nota espera revisão.
      ctx.strokeStyle = cor
      ctx.lineWidth = 1
      disco(ctx, x, y, r * 0.95)
      ctx.stroke()
    }
  }
  ctx.restore()
}
