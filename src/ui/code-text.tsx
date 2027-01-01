import { memo, useMemo } from 'react'
import { cn } from '../lib/utils'

interface Props {
  texto: string
  rotulo: string
  /** Sem valor: só leitura. */
  onMudar?: (texto: string) => void
  area?: React.Ref<HTMLTextAreaElement>
}

/** O texto e a caixa de escrita ficam um sobre o outro: a quebra das linhas precisa ser idêntica. A folga embaixo mantém o cursor à vista no fim. */
const LETRA = 'whitespace-pre-wrap font-mono text-[12.5px] leading-[1.7] tracking-normal [overflow-wrap:anywhere] [tab-size:2]'

/** Markdown com linhas numeradas e cores, para ler ou editar. */
export function CodeText({ texto, rotulo, onMudar, area }: Props): React.JSX.Element {
  const linhas = useMemo(() => texto.split('\n'), [texto])
  return (
    <div className="relative min-h-full pb-20 pt-3">
      <div aria-hidden={!!onMudar || undefined} className={cn(LETRA, 'text-white/80')}>
        {linhas.map((l, i) => (
          <div key={i} className="relative min-h-[1.7em] pl-14 pr-5">
            <span aria-hidden className="absolute left-0 w-10 select-none text-right text-white/35">
              {i + 1}
            </span>
            <Linha texto={l} />
          </div>
        ))}
      </div>
      {onMudar && (
        <textarea
          ref={area}
          aria-label={rotulo}
          value={texto}
          onChange={(e) => onMudar(e.target.value)}
          spellCheck={false}
          autoFocus
          className={cn(LETRA, 'absolute inset-0 size-full resize-none overflow-hidden bg-transparent pb-20 pl-14 pr-5 pt-3 text-transparent caret-white outline-none selection:bg-unread/35')}
        />
      )}
    </div>
  )
}

/** Só cor, sem negrito: o peso da letra não pode mudar a largura. */
const Linha = memo(function Linha({ texto }: { texto: string }): React.JSX.Element {
  if (/^#{1,6}\s/.test(texto)) return <span className="text-[#c4a7ff]">{texto}</span>
  const [, marca = '', resto = ''] = /^(\s*(?:[-*]|\d+\.)\s)?(.*)$/s.exec(texto) ?? []
  return (
    <>
      <span className="text-[#ff8fa3]">{marca}</span>
      {resto.split(/(`[^`]+`|\*\*[^*]+\*\*|"[^"]+")/).map((p, i) =>
        i % 2 === 0 ? p : (
          <span key={i} className={p[0] === '`' ? 'text-[#ffb27a]' : p[0] === '*' ? 'text-white' : 'text-[#8fd6c0]'}>
            {p}
          </span>
        )
      )}
    </>
  )
})
