import { invoke } from '@tauri-apps/api/core'

// Espelho de `brain/metricas.rs`.

export interface Total {
  gasto: number
  perdido: number
  tokens: number
  execucoes: number
  falhas: number
  semMedicao: number
  entregues: number
  encerradas: number
  boas: number
  testes: number
  testesFalhos: number
}

export interface LinhaAgente {
  id: string
  nome: string
  cor: string | null
  gasto: number
  tokens: number
  execucoes: number
  falhas: number
  semMedicao: number
  segundos: number
  entregues: number
  encerradas: number
  boas: number
  ruins: number
  devolvidas: number
  porEntrega: number | null
}

export type Nota = 'boa' | 'atencao' | 'ruim' | 'aberta'

export interface TarefaMedida {
  id: number
  titulo: string
  projeto: string
  agente: string
  nome: string
  situacao: 'entregue' | 'parada' | 'desfeita' | 'cancelada' | 'revisao' | 'andamento'
  nota: Nota
  motivos: string[]
  gasto: number | null
  execucoes: number
  segundos: number
  devolvida: number
  avaliacao: number | null
  em: string
}

/** Na ordem: entrada, gravar no cache, reler, escrever. */
export type Partes = [number, number, number, number]

/** Uma mensagem da pessoa e tudo o que ela fez rodar. `null` é o que não foi medido. */
export interface Pedido {
  id: string
  projeto: string
  agente: string
  titulo: string | null
  em: string
  segundos: number
  execucoes: number
  falhas: number
  semMedicao: number
  tarefas: number
  entregues: number
  gasto: number
  partes: Partes
  tokens: Partes
  cache5m: number
  chamadas: number | null
  resumos: number | null
  pico: number | null
  agentes: { id: string; nome: string; modelo: string | null; gasto: number; tokens: Partes; chamadas: number | null }[]
  exploracao: {
    ferramentas: Record<string, number>
    lidos: number
    /** Lidos que foram editados ou citados no que os agentes escreveram. */
    noResultado: number
    leiturasRepetidas: number
    buscasRepetidas: number
    repetidos: [string, number][]
    semUso: string[]
  } | null
  qualidade: { avaliacao: number | null; devolvidas: number; testes: number; falhando: number; naoEntregues: number }
}

export interface PainelMetricas {
  total: Total
  antes: Total | null
  dias: { dia: string; gasto: number; execucoes: number }[]
  agentes: LinhaAgente[]
  modelos: [string, number][]
  tarefas: TarefaMedida[]
  pedidos: Pedido[]
  memoria: {
    ativas: number
    novas: number
    revisar: number
    usadas: number
    nuncaUsadas: number
    uteis: number
    ruins: number
    buscas: [number, number] | null
  }
  avisos: { nivel: 'ruim' | 'atencao' | 'bom'; titulo: string; texto: string }[]
  projetos: string[]
}

export const metricas = {
  painel: (dias: number | null, projeto: string | null) => invoke<PainelMetricas>('metricas_painel', { dias, projeto }),
  avaliarPedido: (id: string, nota: 1 | -1 | null) => invoke<void>('metricas_avaliar_pedido', { id, nota }),
  avaliar: (id: number, nota: 1 | -1 | null) => invoke<void>('metricas_avaliar', { id, nota })
}

const dois = (n: number): string => String(n).padStart(2, '0')
const chave = (d: Date): string => `${d.getFullYear()}-${dois(d.getMonth() + 1)}-${dois(d.getDate())}`
const curta = new Intl.DateTimeFormat('pt-BR', { day: 'numeric', month: 'short' })
const mes = new Intl.DateTimeFormat('pt-BR', { month: 'short', year: 'numeric' })

export interface Barra {
  chave: string
  rotulo: string
  gasto: number
  execucoes: number
}

/** Junta os dias em barras (dia, semana ou mês, conforme o tamanho) e preenche os vazios: um buraco também é informação. */
export function emBarras(dias: PainelMetricas['dias'], periodo: number | null, hoje = new Date()): Barra[] {
  if (periodo === null && dias.length === 0) return []
  const fim = new Date(hoje.getFullYear(), hoje.getMonth(), hoje.getDate())
  // O período do banco vem de uma hora exata: o primeiro dia pode ser um antes.
  const contado = periodo === null ? fim : new Date(fim.getFullYear(), fim.getMonth(), fim.getDate() - periodo + 1)
  const [a, m, d] = (dias[0]?.dia ?? chave(contado)).split('-').map(Number)
  const primeiro = new Date(a, m - 1, d)
  const inicio = primeiro < contado ? primeiro : contado
  const total = Math.round((fim.getTime() - inicio.getTime()) / 86_400_000) + 1
  const passo = total <= 31 ? 'dia' : total <= 183 ? 'semana' : 'mes'
  const porDia = new Map(dias.map((x) => [x.dia, x]))
  const barras: Barra[] = []
  for (let i = 0; i < total; i++) {
    const dia = new Date(inicio.getFullYear(), inicio.getMonth(), inicio.getDate() + i)
    const comeca = passo === 'dia' || i === 0 || (passo === 'semana' ? dia.getDay() === 1 : dia.getDate() === 1)
    if (comeca) {
      const nome = curta.format(dia).replace('.', '')
      barras.push({ chave: chave(dia), rotulo: passo === 'dia' ? nome : passo === 'semana' ? `Semana de ${nome}` : mes.format(dia), gasto: 0, execucoes: 0 })
    }
    const x = porDia.get(chave(dia))
    const b = barras[barras.length - 1]
    b.gasto += x?.gasto ?? 0
    b.execucoes += x?.execucoes ?? 0
  }
  return barras
}

/** O topo do eixo: 1, 2 ou 5 vezes uma potência de dez. */
export function tetoRedondo(max: number): number {
  if (max <= 0) return 1
  const p = 10 ** Math.floor(Math.log10(max))
  return [1, 2, 5, 10].map((n) => n * p).find((n) => n >= max * 0.999) ?? 10 * p
}

export function dolar(v: number): string {
  if (v > 0 && v < 0.01) return '< US$ 0,01'
  return `US$ ${v.toLocaleString('pt-BR', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`
}

/** 1.517.300 vira `1,5 mi`. */
export function curto(v: number): string {
  if (v >= 999_500) return `${(v / 1e6).toLocaleString('pt-BR', { maximumFractionDigits: 1 })} mi`
  return v >= 1000 ? `${Math.round(v / 1000)} mil` : String(v)
}

/** Quanto `agora` mudou em relação a `antes`. */
export function mudanca(antes: number | null, agora: number | null): string {
  if (antes === null || agora === null) return '–'
  if (antes === agora) return 'Igual'
  if (antes === 0) return `+${agora.toLocaleString('pt-BR', { maximumFractionDigits: 2 })}`
  if (agora >= antes * 3) return `${(agora / antes).toLocaleString('pt-BR', { maximumFractionDigits: 0 })} vezes`
  const p = Math.round((agora / antes - 1) * 100)
  return p === 0 ? 'Quase igual' : `${p > 0 ? '+' : '−'}${Math.abs(p)}%`
}

export function duracao(s: number): string {
  if (s < 60) return `${s}s`
  const min = Math.round(s / 60)
  return min < 60 ? `${min}min` : `${Math.floor(min / 60)}h ${dois(min % 60)}min`
}

/** `claude-sonnet-5-5-20260101` vira `Sonnet 5.5`. */
export function nomeDoModelo(id: string): string {
  const m = /([a-z]+)-(\d)(?:-(\d{1,2}))?(?!\d)/.exec(id.replace(/^claude-/, ''))
  return m ? `${m[1][0].toUpperCase()}${m[1].slice(1)} ${m[2]}${m[3] ? `.${m[3]}` : ''}` : id
}
