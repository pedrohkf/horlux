// O pacote não traz tipos. Só o que `src/lib/forcas-grafo.ts` usa.
declare module 'd3-force-3d' {
  interface Simulacao {
    force(nome: string, forca: unknown): Simulacao
    alphaDecay(v: number): Simulacao
    alphaMin(): number
    alpha(): number
    alpha(v: number): this
    stop(): Simulacao
    tick(): Simulacao
  }
  interface Carga {
    strength(v: number): Carga
    distanceMax(v: number): Carga
    theta(v: number): Carga
  }
  interface Ligacao<N> {
    id(f: (n: N) => string): Ligacao<N>
    distance(f: (l: { source: N; target: N }) => number): Ligacao<N>
  }
  export function forceSimulation<N>(nos: N[], dimensoes?: number): Simulacao
  export function forceManyBody(): Carga
  export function forceLink<N>(ligacoes: { source: string; target: string }[]): Ligacao<N>
  export function forceCenter(): unknown
}
