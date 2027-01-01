import { DropdownMenu } from 'radix-ui'
import { Avatar } from './avatar'
import { IconeReticencias } from './icons'

interface Props {
  nome: string
  login: string
  avatarUrl?: string | null
  onAbrirConfig: () => void
  onSair: () => void
}

const item =
  'flex cursor-pointer select-none items-center rounded-lg px-3 py-1.5 text-[14px] tracking-[-0.224px] outline-none data-[highlighted]:bg-surface-selected'

export function AccountBadge({ nome, login, avatarUrl, onAbrirConfig, onSair }: Props): React.JSX.Element {
  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger asChild>
        <button
          type="button"
          aria-label={`Conta de ${nome}`}
          className="flex w-full items-center gap-2.5 rounded-xl px-3 py-2 text-left outline-none transition-colors duration-200 hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60 data-[state=open]:bg-surface-hover"
        >
          <Avatar nome={nome} src={avatarUrl} tamanho={32} />
          <span className="min-w-0 flex-1">
            <span className="block truncate text-[14px] font-semibold tracking-[-0.224px]">{nome}</span>
            <span className="block truncate text-xs tracking-[-0.12px] text-muted-foreground">@{login}</span>
          </span>
          <IconeReticencias className="text-muted-foreground" />
        </button>
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          side="top"
          align="start"
          sideOffset={6}
          className="z-50 min-w-48 rounded-xl border border-hairline bg-popover/80 p-1 material-translucido"
        >
          <DropdownMenu.Item className={item} onSelect={onAbrirConfig}>
            Configurações
          </DropdownMenu.Item>
          <DropdownMenu.Separator className="my-1 h-px bg-hairline" />
          <DropdownMenu.Item className={item} onSelect={onSair}>
            Sair
          </DropdownMenu.Item>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  )
}
