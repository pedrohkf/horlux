import { useCallback, useState } from 'react'

/** Num time: um agente faz a entrega inteira numa conversa, ou o Maestro divide entre vários. */
export type Modo = 'um' | 'time'

const CHAVE = 'horlux:modo-do-time'

function ler(): Record<string, Modo> {
  try {
    return JSON.parse(localStorage.getItem(CHAVE) ?? '{}')
  } catch {
    return {}
  }
}

/** Sem escolha: um agente, que gasta menos. */
export const modoDo = (petId: string): Modo => (ler()[petId] === 'time' ? 'time' : 'um')

export function useModo(petId: string): [Modo, (m: Modo) => void] {
  const [, redesenhar] = useState(0)
  const trocar = useCallback(
    (m: Modo) => {
      try {
        localStorage.setItem(CHAVE, JSON.stringify({ ...ler(), [petId]: m }))
      } catch {
        /* sem armazenamento: segue com um agente */
      }
      redesenhar((n) => n + 1)
    },
    [petId]
  )
  return [modoDo(petId), trocar]
}
