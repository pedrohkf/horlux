/** Cor de texto legível (escura ou branca) sobre um fundo `#rrggbb`. */
export function textoSobre(hex: string): string {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex)
  if (!m) return '#ffffff'
  const n = parseInt(m[1], 16)
  const canal = (v: number): number => {
    const c = v / 255
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4
  }
  const luz = 0.2126 * canal((n >> 16) & 255) + 0.7152 * canal((n >> 8) & 255) + 0.0722 * canal(n & 255)
  return luz > 0.4 ? '#16181d' : '#ffffff'
}

/** Leva `cor` na direção de `outra`; `quanto` de 0 a 1. Cor inválida volta como veio. */
export function misturar(cor: string, outra: string, quanto: number): string {
  const [a, b] = [cor, outra].map((h) => /^#([0-9a-f]{6})$/i.exec(h)?.[1])
  if (!a || !b) return cor
  const canal = (i: number): string => {
    const [x, y] = [parseInt(a.slice(i, i + 2), 16), parseInt(b.slice(i, i + 2), 16)]
    return Math.round(x + (y - x) * quanto).toString(16).padStart(2, '0')
  }
  return `#${canal(0)}${canal(2)}${canal(4)}`
}
