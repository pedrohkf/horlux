import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { mesmoDia, rotuloDoDia } from '../lib/datas'
import type { Mensagem, Pet } from '../pets/types'
import { ActivityLine } from './activity-line'
import { DaySeparator } from './day-separator'
import { IconButton } from './icon-button'
import { IconeSetaBaixo } from './icons'
import { MessageBubble } from './message-bubble'
import { TypingBubble } from './typing-bubble'

interface Props {
  pet: Pet
  /** Todos os pets, para identificar quem mandou uma mensagem de outro pet. */
  pets: Pet[]
  mensagens: Mensagem[]
  /** Esperando a resposta do usuário a um pedido: não está "pensando". */
  aguardando?: boolean
}

export function ChatThread({ pet, pets, mensagens, aguardando = false }: Props): React.JSX.Element {
  const area = useRef<HTMLDivElement>(null)
  const [noFim, setNoFim] = useState(true)

  const rolarAoFim = (suave: boolean): void => {
    area.current?.scrollTo({ top: area.current.scrollHeight, behavior: suave ? 'smooth' : 'auto' })
  }

  // Ao trocar de conversa, vai direto ao fim, sem animação.
  useLayoutEffect(() => {
    rolarAoFim(false)
    setNoFim(true)
  }, [pet.id])

  // Mensagem nova: acompanha se o usuário já estava no fim, ou se foi ele quem enviou.
  const ultima = mensagens[mensagens.length - 1]
  // Pensando e ainda sem texto novo do pet: mostra o balão com os três pontos.
  const digitando = pet.estado === 'pensando' && !aguardando && !(ultima?.tipo === 'texto' && ultima.de !== 'usuario' && (!pet.ativo || ultima.de === pet.ativo))
  useEffect(() => {
    if (noFim || (ultima?.tipo === 'texto' && ultima.de === 'usuario')) rolarAoFim(true)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mensagens.length, digitando])

  const autorDe = (m: Extract<Mensagem, { tipo: 'texto' }>, anterior?: Mensagem): React.ComponentProps<typeof MessageBubble>['autor'] => {
    if (m.de === 'usuario') return 'usuario'
    const membro = pet.membros?.find((x) => x.id === m.de)
    if (membro) return { membro, continua: anterior?.tipo === 'texto' && anterior.de === m.de }
    return m.de === pet.id ? 'pet' : { outro: pets.find((p) => p.id === m.de) ?? pet }
  }

  const aoRolar = (): void => {
    const a = area.current
    if (a) setNoFim(a.scrollHeight - a.scrollTop - a.clientHeight < 80)
  }

  return (
    <div className="relative min-h-0 flex-1">
      <div ref={area} onScroll={aoRolar} role="log" aria-live="polite" aria-label={`Conversa com ${pet.nome}`} className="h-full overflow-y-auto px-6 pb-4 pt-28 @2xl:pt-[72px]">
        {mensagens.length === 0 && (
          <p className="mt-24 text-center text-sm text-muted-foreground">Nenhuma mensagem ainda. Diga olá para {pet.nome}.</p>
        )}
        {mensagens.map((m, i) => {
          const anterior = mensagens[i - 1]
          const novoDia = !anterior || !mesmoDia(anterior.em, m.em)
          return (
            <div key={m.id}>
              {novoDia && <DaySeparator rotulo={rotuloDoDia(m.em)} />}
              {m.tipo === 'atividade' ? (
                <ActivityLine texto={m.texto} em={m.em} />
              ) : (
                <MessageBubble
                  texto={m.texto}
                  em={m.em}
                  anexos={m.anexos}
                  corDoPet={pet.cor}
                  autor={autorDe(m, anterior)}
                />
              )}
            </div>
          )
        })}
        {digitando && <TypingBubble nome={pet.nome} membro={pet.membros?.find((m) => m.id === pet.ativo)} />}
      </div>
      {!noFim && (
        <IconButton
          label="Ir para o fim"
          onClick={() => rolarAoFim(true)}
          className="absolute bottom-3 left-1/2 size-9 -translate-x-1/2 border border-hairline bg-sidebar material-translucido"
        >
          <IconeSetaBaixo />
        </IconButton>
      )}
    </div>
  )
}
