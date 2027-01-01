import type { Modo } from '../pets/modo'
import { cn } from '../lib/utils'

const OPCOES: { modo: Modo; nome: string; dica: string }[] = [
  { modo: 'um', nome: 'Um agente', dica: 'Faz tudo numa conversa só, como no terminal. Gasta menos.' },
  { modo: 'time', nome: 'Time', dica: 'O Maestro divide entre vários agentes. Cada um lê o projeto de novo e gasta mais.' }
]

/** Quem recebe a próxima mensagem de um time. */
export function ModeSwitch({ modo, onTrocar, ocupado }: { modo: Modo; onTrocar: (m: Modo) => void; ocupado: boolean }): React.JSX.Element {
  return (
    <div className="flex min-w-0 items-center gap-2">
      <div role="group" aria-label="Quem faz o trabalho" className="flex shrink-0 gap-0.5">
        {OPCOES.map((o) => (
          <button
            key={o.modo}
            type="button"
            aria-pressed={modo === o.modo}
            disabled={ocupado}
            title={o.dica}
            onClick={() => onTrocar(o.modo)}
            className={cn(
              'h-7 rounded-full px-3 text-xs font-medium tracking-[-0.12px] outline-none transition-colors focus-visible:ring-2 focus-visible:ring-unread/60 disabled:opacity-50',
              modo === o.modo ? 'bg-surface-selected text-foreground' : 'text-muted-foreground hover:text-foreground'
            )}
          >
            {o.nome}
          </button>
        ))}
      </div>
      <span className="truncate text-xs tracking-[-0.12px] text-muted-foreground">{OPCOES.find((o) => o.modo === modo)?.dica}</span>
    </div>
  )
}
