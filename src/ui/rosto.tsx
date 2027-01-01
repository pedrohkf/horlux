import type { EstadoPet, FormaDot, Membro } from '../pets/types'
import { cn } from '../lib/utils'
import { Dot } from './dot'

interface Props {
  /** Um agente ou um time. Time tem `membros`; `ativo` é quem está com a palavra. */
  pet: { forma: FormaDot; cor: string; membros?: Membro[] | null; ativo?: string }
  tamanho?: number
  estado?: EstadoPet
  className?: string
}

/** Canto de cada carinha, em fração do espaço: uma em cima e duas embaixo, encostadas. */
const LUGARES = [
  { left: 0.24, top: 0 },
  { left: 0, top: 0.46 },
  { left: 0.48, top: 0.46 }
]
const LADO = 0.52

/** As três carinhas que cabem. Quem trabalha sempre aparece, no lugar da última. */
function naFrente(membros: Membro[], ativo?: string): Membro[] {
  const tres = membros.slice(0, LUGARES.length)
  const fora = membros.slice(LUGARES.length).find((m) => m.id === ativo)
  return fora ? [...tres.slice(0, -1), fora] : tres
}

/** O rosto de quem conversa. Um time põe as três carinhas no espaço de uma; só quem trabalha se mexe. */
export function Rosto({ pet, tamanho = 40, estado, className }: Props): React.JSX.Element {
  if (!pet.membros) return <Dot forma={pet.forma} cor={pet.cor} estado={estado} tamanho={tamanho} className={className} />
  return (
    <span aria-hidden className={cn('relative block shrink-0', className)} style={{ width: tamanho, height: tamanho }}>
      {naFrente(pet.membros, pet.ativo).map((m, i) => {
        const comEle = estado === 'pensando' && (!pet.ativo || pet.ativo === m.id)
        return (
          <span
            key={m.id}
            className={cn('absolute transition-opacity duration-300', estado === 'pensando' && !comEle && 'opacity-45')}
            style={{ left: LUGARES[i].left * tamanho, top: LUGARES[i].top * tamanho }}
          >
            <Dot forma={m.forma} cor={m.cor} estado={comEle ? estado : undefined} tamanho={tamanho * LADO} />
          </span>
        )
      })}
    </span>
  )
}
