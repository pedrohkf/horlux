import type { Pet } from '../pets/types'
import { cn } from '../lib/utils'
import { Rosto } from './rosto'

interface Props {
  pets: Pet[]
  selecionadoId: string | null
  onSelecionar: (id: string) => void
}

export function PinnedPets({ pets, selecionadoId, onSelecionar }: Props): React.JSX.Element | null {
  if (pets.length === 0) return null
  return (
    <ul className="grid shrink-0 grid-cols-3 gap-1 px-2 pb-4" aria-label="Agentes fixados">
      {pets.map((p) => (
        <li key={p.id}>
          <button
            type="button"
            onClick={() => onSelecionar(p.id)}
            aria-current={p.id === selecionadoId ? 'true' : undefined}
            title={p.ultimaMensagem}
            className={cn(
              'group flex w-full flex-col items-center gap-2 rounded-2xl px-1 pb-2 pt-3 outline-none transition-colors duration-200 hover:bg-surface focus-visible:ring-2 focus-visible:ring-unread/60',
              p.id === selecionadoId && 'bg-surface-hover hover:bg-surface-hover'
            )}
          >
            <span className="relative">
              <Rosto pet={p} estado={p.estado} tamanho={52} className="transition-transform duration-300 ease-[var(--ease-spring)] group-hover:scale-105 group-active:scale-95" />
              {p.naoLida && <span role="img" aria-label="Mensagem não lida" className="absolute right-0 top-0 size-2.5 rounded-full bg-unread ring-2 ring-background" />}
            </span>
            <span className={cn('w-full truncate text-center text-xs tracking-[-0.12px]', p.estado === 'pensando' ? 'horlux-brilho' : p.id === selecionadoId || p.naoLida ? 'font-[525]' : 'text-muted-foreground')}>
              {p.nome}
              {p.estado === 'pensando' && <span className="sr-only">, trabalhando</span>}
            </span>
          </button>
        </li>
      ))}
    </ul>
  )
}
