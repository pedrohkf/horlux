export function semAcento(s: string): string {
  return s.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase()
}

export const termosDe = (busca: string): string[] => semAcento(busca).split(/\s+/).filter(Boolean)

/** Todos os termos aparecem no texto, em qualquer ordem. `texto` já vem de `semAcento`. */
export const combina = (texto: string, termos: string[]): boolean => termos.every((t) => texto.includes(t))

/** Pedaço do texto em volta do primeiro termo, em uma linha só. */
export function trecho(texto: string, termos: string[], tamanho = 90): string {
  const limpo = texto.replace(/[`*#>]/g, '').replace(/\s+/g, ' ').trim()
  const i = termos.length ? semAcento(limpo).indexOf(termos[0]) : 0
  const inicio = i > 30 ? i - 30 : 0
  return `${inicio > 0 ? '…' : ''}${limpo.slice(inicio, inicio + tamanho)}${limpo.length > inicio + tamanho ? '…' : ''}`
}
