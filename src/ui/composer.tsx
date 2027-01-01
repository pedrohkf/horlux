import { useEffect, useRef, useState } from 'react'
import { textoSobre } from '../lib/cor'
import { cn } from '../lib/utils'
import type { Anexo, Pet } from '../pets/types'
import { IconButton } from './icon-button'
import { IconeArquivo, IconeFechar, IconeMais, IconeParar, IconeSetaCima } from './icons'

interface Props {
  pet: Pet
  onEnviar: (texto: string, anexos: Anexo[]) => void
  /** O pet está respondendo: o botão vira "Parar" e o envio fica travado. */
  ocupado: boolean
  onParar: () => void
  /** Texto posto no campo de fora (sugestão, skill). `n` muda a cada pedido. */
  rascunho?: { n: number; texto: string }
  /** Não apaga o que foi escrito quando o agente muda (tela inicial). */
  manterAoTrocar?: boolean
  /** Linha extra embaixo do campo. */
  rodape?: React.ReactNode
}

const ALTURA_MAX = 160
/** O próprio CSS faz o campo crescer (`field-sizing`), sem medir a tela a cada tecla. */
const CRESCE_SOZINHO = CSS.supports('field-sizing', 'content')

export function Composer({ pet, onEnviar, ocupado, onParar, rascunho, manterAoTrocar, rodape }: Props): React.JSX.Element {
  const [texto, setTexto] = useState('')
  const [anexos, setAnexos] = useState<Anexo[]>([])
  const [arrastando, setArrastando] = useState(false)
  const campo = useRef<HTMLTextAreaElement>(null)
  const arquivos = useRef<HTMLInputElement>(null)
  const pendentes = useRef<Anexo[]>([])
  pendentes.current = anexos

  // O campo cresce com o texto até o limite, e depois rola.
  useEffect(() => {
    const el = campo.current
    if (!el || CRESCE_SOZINHO) return
    el.style.height = 'auto'
    el.style.height = `${Math.min(el.scrollHeight, ALTURA_MAX)}px`
  }, [texto])

  // Trocar de pet limpa o que ficou por enviar e devolve o foco ao campo.
  useEffect(() => {
    campo.current?.focus()
    if (manterAoTrocar) return
    setTexto('')
    setAnexos((atual) => {
      atual.forEach((a) => URL.revokeObjectURL(a.url))
      return []
    })
  }, [pet.id]) // eslint-disable-line react-hooks/exhaustive-deps

  // Depois da limpeza acima, para o texto pedido valer ao abrir a conversa.
  useEffect(() => {
    if (!rascunho?.texto) return
    setTexto(rascunho.texto)
    campo.current?.focus()
  }, [rascunho?.n]) // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => () => pendentes.current.forEach((a) => URL.revokeObjectURL(a.url)), [])

  const adicionar = (lista: FileList | File[]): void => {
    const novos = Array.from(lista).map((f) => ({
      id: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
      nome: f.name,
      tipo: f.type,
      url: URL.createObjectURL(f),
      arquivo: f
    }))
    if (novos.length) setAnexos((a) => [...a, ...novos])
  }

  const remover = (id: string): void => {
    setAnexos((atual) => {
      atual.filter((a) => a.id === id).forEach((a) => URL.revokeObjectURL(a.url))
      return atual.filter((a) => a.id !== id)
    })
  }

  const podeEnviar = !ocupado && (texto.trim().length > 0 || anexos.length > 0)

  const enviar = (): void => {
    if (!podeEnviar) return
    onEnviar(texto.trim(), anexos)
    setTexto('')
    setAnexos([]) // as URLs seguem vivas: a mensagem enviada ainda usa as miniaturas.
  }

  return (
    <div className="shrink-0 px-5 pb-5 pt-2">
      <div
        onDragOver={(e) => {
          e.preventDefault()
          setArrastando(true)
        }}
        onDragLeave={() => setArrastando(false)}
        onDrop={(e) => {
          e.preventDefault()
          setArrastando(false)
          adicionar(e.dataTransfer.files)
        }}
        className={cn(
          'rounded-[22px] border border-hairline bg-surface transition-colors duration-200 focus-within:border-foreground/25',
          arrastando && 'border-unread bg-surface-selected'
        )}
      >
        {anexos.length > 0 && (
          <ul className="flex flex-wrap gap-2 px-3 pt-3" aria-label="Anexos">
            {anexos.map((a) => (
              <li key={a.id} className="relative">
                {a.tipo.startsWith('image/') ? (
                  <img src={a.url} alt={a.nome} className="size-14 rounded-xl object-cover" />
                ) : (
                  <span className="flex h-14 max-w-40 items-center gap-1.5 rounded-xl bg-surface-selected px-3 text-xs tracking-[-0.12px]">
                    <IconeArquivo width={15} height={15} className="shrink-0" />
                    <span className="truncate">{a.nome}</span>
                  </span>
                )}
                <button
                  type="button"
                  aria-label={`Remover ${a.nome}`}
                  onClick={() => remover(a.id)}
                  className="absolute -right-1.5 -top-1.5 flex size-5 items-center justify-center rounded-full bg-foreground text-background outline-none focus-visible:ring-2 focus-visible:ring-unread/60"
                >
                  <IconeFechar width={11} height={11} strokeWidth={2.6} />
                </button>
              </li>
            ))}
          </ul>
        )}

        <div className="flex items-end gap-1.5 p-1.5">
          <IconButton label="Anexar arquivos e imagens" onClick={() => arquivos.current?.click()}>
            <IconeMais />
          </IconButton>
          <input
            ref={arquivos}
            type="file"
            multiple
            hidden
            onChange={(e) => {
              if (e.target.files) adicionar(e.target.files)
              e.target.value = ''
            }}
          />
          <textarea
            ref={campo}
            value={texto}
            rows={1}
            onChange={(e) => setTexto(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
                e.preventDefault()
                enviar()
              }
            }}
            onPaste={(e) => {
              const imagens = Array.from(e.clipboardData.files)
              if (imagens.length) {
                e.preventDefault()
                adicionar(imagens)
              }
            }}
            placeholder={`Mensagem para ${pet.nome}`}
            aria-label={`Mensagem para ${pet.nome}`}
            className="field-sizing-content max-h-40 min-h-8 min-w-0 flex-1 resize-none bg-transparent py-[5px] text-[17px] leading-[1.47] tracking-[-0.374px] outline-none placeholder:text-muted-foreground"
          />
          <button
            type="button"
            aria-label={ocupado ? 'Parar' : 'Enviar'}
            disabled={!ocupado && !podeEnviar}
            onClick={ocupado ? onParar : enviar}
            style={{ backgroundColor: pet.cor, color: textoSobre(pet.cor) }}
            className="flex size-8 shrink-0 items-center justify-center rounded-full outline-none transition-all duration-200 focus-visible:ring-2 focus-visible:ring-unread/60 active:scale-95 disabled:opacity-35"
          >
            {ocupado ? <IconeParar width={17} height={17} /> : <IconeSetaCima width={17} height={17} />}
          </button>
        </div>
        {rodape && <div className="flex border-t border-hairline px-1.5 py-1">{rodape}</div>}
      </div>
    </div>
  )
}
