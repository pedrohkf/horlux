import { arranjar, type EntradaArranjo } from './forcas-grafo'

/** Intervalo entre os desenhos parciais mandados para a tela. */
const PASSO = 60

self.onmessage = (e: MessageEvent<EntradaArranjo>): void => {
  let ultimo = 0
  const pos = arranjar(e.data, (agora) => {
    if (performance.now() - ultimo < PASSO) return
    ultimo = performance.now()
    self.postMessage({ pos: agora(), fim: false })
  })
  self.postMessage({ pos, fim: true })
}
