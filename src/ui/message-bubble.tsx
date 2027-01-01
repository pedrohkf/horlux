import { formatarHora } from '../lib/datas'
import { textoSobre } from '../lib/cor'
import { cn } from '../lib/utils'
import type { Anexo, Membro, Pet } from '../pets/types'
import { Dot } from './dot'
import { IconeArquivo } from './icons'
import { Markdown } from './markdown'

interface Props {
  texto: string
  em: string
  anexos?: Anexo[]
  /** Quem fala: o usuário, o pet desta conversa, outro pet ou um membro do time (`continua`: a anterior também é dele). */
  autor: 'usuario' | 'pet' | { outro: Pet } | { membro: Membro; continua: boolean }
  /** Cor do pet da conversa: o balão do usuário usa ela. */
  corDoPet: string
}

export function MessageBubble({ texto, em, anexos, autor, corDoPet }: Props): React.JSX.Element {
  const doUsuario = autor === 'usuario'
  const outro = typeof autor === 'object' && 'outro' in autor ? autor.outro : null
  const membro = typeof autor === 'object' && 'membro' in autor && !autor.continua ? autor.membro : null
  return (
    <div className={cn('my-1 flex flex-col', doUsuario ? 'items-end' : 'items-start')}>
      {outro && (
        <span className="mb-1 ml-1 flex items-center gap-1.5 text-xs tracking-[-0.12px] text-muted-foreground">
          <Dot forma={outro.forma} cor={outro.cor} tamanho={16} />
          Mensagem de {outro.nome}
        </span>
      )}
      {membro && (
        <span className="mb-1 ml-1 mt-2 flex items-center gap-1.5 text-xs font-[525] tracking-[-0.12px] text-foreground/80">
          <Dot forma={membro.forma} cor={membro.cor} tamanho={18} />
          {membro.nome}
        </span>
      )}
      <div
        style={doUsuario ? { backgroundColor: corDoPet, color: textoSobre(corDoPet) } : undefined}
        title={formatarHora(em)}
        className={cn(
          'max-w-[min(72%,640px)] rounded-[20px] px-4 py-2 text-[17px] leading-[1.47] tracking-[-0.374px] break-words',
          !doUsuario && 'bg-surface-selected'
        )}
      >
        {anexos && anexos.length > 0 && (
          <ul className="mb-1.5 flex flex-wrap gap-2">
            {anexos.map((a) => (
              <li key={a.id}>
                {a.tipo.startsWith('image/') ? (
                  <img src={a.url} alt={a.nome} className="max-h-48 max-w-full rounded-xl object-cover" />
                ) : (
                  <span className="flex items-center gap-1.5 rounded-xl bg-black/15 px-2.5 py-1.5 text-sm tracking-[-0.224px]">
                    <IconeArquivo width={15} height={15} />
                    {a.nome}
                  </span>
                )}
              </li>
            ))}
          </ul>
        )}
        {texto && <Markdown texto={texto} />}
        <time dateTime={em} className="sr-only">{formatarHora(em)}</time>
      </div>
    </div>
  )
}
