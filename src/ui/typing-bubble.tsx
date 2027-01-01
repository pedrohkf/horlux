import type { Membro } from '../pets/types'
import { Dot } from './dot'

/** Balão de "pensando…": três pontos que sobem e descem, como no iMessage. */
export function TypingBubble({ nome, membro }: { nome: string; membro?: Membro }): React.JSX.Element {
  return (
    <div className="my-1 flex flex-col items-start" role="status" aria-label={`${membro?.nome ?? nome} está pensando`}>
      {membro && (
        <span className="mb-1 ml-1 mt-2 flex items-center gap-1.5 text-xs font-[525] tracking-[-0.12px] text-foreground/80">
          <Dot forma={membro.forma} cor={membro.cor} estado="pensando" tamanho={18} />
          {membro.nome}
        </span>
      )}
      <div className="flex h-[38px] items-center gap-1.5 rounded-[20px] bg-surface-selected px-4">
        {[0, 1, 2].map((i) => (
          <span
            key={i}
            style={{ animationDelay: `${i * 160}ms` }}
            className="horlux-typing size-2 rounded-full bg-muted-foreground"
          />
        ))}
      </div>
    </div>
  )
}
