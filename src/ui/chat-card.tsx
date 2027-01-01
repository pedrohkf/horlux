import type { Pet } from '../pets/types'
import { cn } from '../lib/utils'
import { Rosto } from './rosto'

interface Props {
  pet: Pet
  selecionado: boolean
  onSelecionar: () => void
}

/** Uma conversa na lista. Só o que pede atenção ganha destaque: não lida em branco, trabalhando com brilho. */
export function ChatCard({ pet, selecionado, onSelecionar }: Props): React.JSX.Element {
  const trabalhando = pet.estado === 'pensando'
  return (
    <button
      type="button"
      data-chat-card
      aria-current={selecionado ? 'true' : undefined}
      onClick={onSelecionar}
      className={cn(
        'flex w-full items-center gap-3 rounded-2xl px-3 py-2.5 text-left outline-none transition-colors duration-200',
        'hover:bg-surface focus-visible:ring-2 focus-visible:ring-unread/60',
        selecionado && 'bg-surface-hover hover:bg-surface-hover'
      )}
    >
      <Rosto pet={pet} estado={pet.estado} tamanho={34} />
      <span className="min-w-0 flex-1">
        <span className={cn('block truncate text-[14px] leading-5 tracking-[-0.2px]', pet.naoLida ? 'font-semibold' : 'font-[525]', !pet.naoLida && !selecionado && 'text-foreground/85')}>{pet.nome}</span>
        <span className={cn('block truncate text-[12.5px] leading-[18px] tracking-[-0.1px]', trabalhando ? 'horlux-brilho' : pet.naoLida ? 'text-foreground/75' : 'text-muted-foreground/80')}>
          {trabalhando ? 'Trabalhando…' : pet.ultimaMensagem}
        </span>
      </span>
      {pet.naoLida && <span className="size-2 shrink-0 rounded-full bg-unread" role="img" aria-label="Mensagem não lida" />}
    </button>
  )
}
