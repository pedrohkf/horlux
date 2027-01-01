import { textoSobre } from '../lib/cor'
import type { PedidoAprovacao } from '../pets/agente'
import type { Pet } from '../pets/types'
import { Dot } from './dot'

interface Props {
  pet: Pet
  pedido: PedidoAprovacao
  onResponder: (permitir: boolean) => void
}

/**
 * Pedido do agente para fazer algo além de ler (escrever, editar, rodar um comando).
 * Fica acima da caixa de escrita e o agente espera a resposta. Nada é permitido por padrão.
 */
export function ApprovalCard({ pet, pedido, onResponder }: Props): React.JSX.Element {
  // Num time, quem pede é o membro.
  const quem = pet.membros?.find((m) => m.id === pedido.autor) ?? pet
  return (
    <section
      role="group"
      aria-label={`${quem.nome} pede permissão`}
      className="rounded-[18px] border border-hairline bg-surface-selected p-4"
    >
      <div className="flex items-center gap-2.5">
        <Dot forma={quem.forma} cor={quem.cor} tamanho={24} />
        <div className="min-w-0 flex-1">
          <p className="truncate text-[14px] font-semibold tracking-[-0.224px]">{pedido.resumo}</p>
          <p className="text-xs tracking-[-0.12px] text-muted-foreground">{quem.nome} está esperando a sua resposta</p>
        </div>
      </div>
      {pedido.detalhe && (
        <pre className="mt-3 max-h-40 overflow-auto whitespace-pre-wrap break-words rounded-xl bg-black/30 p-3 font-mono text-xs leading-[1.5] text-foreground/90">
          {pedido.detalhe}
        </pre>
      )}
      <div className="mt-3 flex justify-end gap-2">
        <button
          type="button"
          onClick={() => onResponder(false)}
          className="h-8 rounded-full border border-hairline px-4 text-[14px] tracking-[-0.224px] outline-none transition-transform hover:bg-white/5 focus-visible:ring-2 focus-visible:ring-unread/60 active:scale-95"
        >
          Negar
        </button>
        <button
          type="button"
          onClick={() => onResponder(true)}
          style={{ backgroundColor: pet.cor, color: textoSobre(pet.cor) }}
          className="h-8 rounded-full px-4 text-[14px] font-semibold tracking-[-0.224px] outline-none transition-transform focus-visible:ring-2 focus-visible:ring-unread/60 active:scale-95"
        >
          Permitir
        </button>
      </div>
    </section>
  )
}
