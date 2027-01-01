import { arranjar, type EntradaArranjo, type Posicoes } from './forcas-grafo'

/** Lugares de uma vista (tudo, um projeto...), guardados entre uma abertura e outra. */
interface Vista {
  vista: string
  /** Resumo dos nós e ligações: igual quer dizer que não há o que recalcular. */
  marca: string
  lugares: Record<string, [number, number]>
}
const CHAVE = 'horlux:grafo-lugares'
const MAX_VISTAS = 8
/** Com menos nós conhecidos que isto, sai melhor organizar do zero. */
const MINIMO_CONHECIDOS = 0.5

function ler(): Vista[] {
  try {
    const l: unknown = JSON.parse(localStorage.getItem(CHAVE) ?? '[]')
    return Array.isArray(l) ? (l as Vista[]) : []
  } catch {
    return []
  }
}

function guardar(v: Vista): void {
  try {
    localStorage.setItem(CHAVE, JSON.stringify([v, ...ler().filter((x) => x.vista !== v.vista)].slice(0, MAX_VISTAS)))
  } catch {
    // sem espaço: só recalcula da próxima vez
  }
}

/** Resumo curto (FNV-1a) do que o arranjo leva em conta. */
function marcaDe(e: EntradaArranjo): string {
  const s = JSON.stringify([e.nos.map((n) => [n.id, n.degree]), e.ligacoes.map((l) => [l.source, l.target])])
  let h = 0x811c9dc5
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 0x01000193)
  return `${s.length}:${h >>> 0}`
}

/**
 * Arranja o grafo fora da tela. `aoMudar` recebe o desenho enquanto ele se forma e,
 * com `fim`, o definitivo. Se nada mudou desde a última vez, vem pronto na hora; se
 * entraram notas novas, as antigas partem de onde estavam. Devolve uma função que cancela.
 */
export function pedirArranjo(vista: string, entrada: EntradaArranjo, aoMudar: (p: Posicoes, fim: boolean) => void): () => void {
  const marca = marcaDe(entrada)
  const salva = ler().find((v) => v.vista === vista)
  const inicio = entrada.nos.map((n) => salva?.lugares[n.id] ?? null)
  const conhecidos = inicio.filter((p) => p !== null).length
  if (salva?.marca === marca && conhecidos === entrada.nos.length) {
    aoMudar(inicio as Posicoes, true)
    return () => {}
  }
  const pedido: EntradaArranjo = conhecidos >= entrada.nos.length * MINIMO_CONHECIDOS ? { ...entrada, inicio } : entrada
  const terminar = (p: Posicoes): void => {
    const lugares = Object.fromEntries(entrada.nos.map((n, i) => [n.id, [Math.round(p[i][0]), Math.round(p[i][1])] as [number, number]]))
    guardar({ vista, marca, lugares })
    aoMudar(p, true)
  }
  const w = new Worker(new URL('./arranjo.worker.ts', import.meta.url), { type: 'module' })
  w.onmessage = (e: MessageEvent<{ pos: Posicoes; fim: boolean }>) => {
    if (!e.data.fim) return aoMudar(e.data.pos, false)
    w.terminate()
    terminar(e.data.pos)
  }
  // Sem worker neste WebView: calcula aqui mesmo. Trava um pouco, mas o grafo aparece.
  w.onerror = (e) => {
    console.error('Arranjo do grafo fora do worker:', e.message)
    w.terminate()
    terminar(arranjar(pedido))
  }
  w.postMessage(pedido)
  return () => w.terminate()
}
