import { useRef } from 'react'
import { AlertDialog } from 'radix-ui'

export interface Confirmacao {
  titulo: string
  texto: string
  acao: string
  /** Perde algo: o foco começa em Cancelar. */
  perigo?: boolean
  onSim: () => void
}

interface Props {
  pedido: Confirmacao | null
  onFechar: () => void
  /** Para onde o foco vai depois. */
  onFocar: () => void
}

const BOTAO = 'rounded-lg px-3 py-1.5 text-[14px] outline-none focus-visible:ring-2 focus-visible:ring-unread/60'

export function ConfirmDialog({ pedido, onFechar, onFocar }: Props): React.JSX.Element {
  const sim = useRef<HTMLButtonElement>(null)
  return (
    <AlertDialog.Root open={!!pedido} onOpenChange={(o) => !o && onFechar()}>
      <AlertDialog.Portal>
        <AlertDialog.Overlay className="fixed inset-0 z-50 bg-black/50" />
        <AlertDialog.Content
          // O React leva a tecla até quem abriu a janela, e o Esc fecharia o terminal junto.
          onKeyDown={(e) => e.stopPropagation()}
          onOpenAutoFocus={(e) => {
            if (pedido?.perigo) return
            e.preventDefault()
            sim.current?.focus()
          }}
          onCloseAutoFocus={(e) => {
            e.preventDefault()
            onFocar()
          }}
          className="fixed left-1/2 top-1/2 z-50 w-[min(420px,92vw)] -translate-x-1/2 -translate-y-1/2 rounded-2xl border border-hairline bg-popover p-5 shadow-xl outline-none"
        >
          <AlertDialog.Title className="text-[17px] font-semibold tracking-[-0.374px] [overflow-wrap:anywhere]">{pedido?.titulo}</AlertDialog.Title>
          <AlertDialog.Description className="mt-2 text-[14px] leading-relaxed text-muted-foreground">{pedido?.texto}</AlertDialog.Description>
          <div className="mt-5 flex justify-end gap-2">
            <AlertDialog.Cancel className={`${BOTAO} hover:bg-surface-hover`}>Cancelar</AlertDialog.Cancel>
            <AlertDialog.Action ref={sim} onClick={() => pedido?.onSim()} className={`${BOTAO} font-medium ${pedido?.perigo ? 'bg-red-600 text-white' : 'bg-foreground text-background'}`}>
              {pedido?.acao}
            </AlertDialog.Action>
          </div>
        </AlertDialog.Content>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  )
}
