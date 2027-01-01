import { memo, useState } from 'react'
import { openUrl } from '@tauri-apps/plugin-opener'
import ReactMarkdown from 'react-markdown'
import type { Components } from 'react-markdown'

function textoDe(no: React.ReactNode): string {
  if (typeof no === 'string') return no
  if (Array.isArray(no)) return no.map(textoDe).join('')
  if (no && typeof no === 'object' && 'props' in no) return textoDe((no as React.ReactElement<{ children?: React.ReactNode }>).props.children)
  return ''
}

function Bloco({ children }: { children?: React.ReactNode }): React.JSX.Element {
  const [copiado, setCopiado] = useState(false)
  const copiar = (): void => {
    void navigator.clipboard.writeText(textoDe(children).replace(/\n$/, '')).then(() => {
      setCopiado(true)
      setTimeout(() => setCopiado(false), 1500)
    })
  }
  return (
    <div className="group/codigo relative my-2">
      <pre className="overflow-x-auto rounded-xl bg-black/30 p-3 text-[13px] leading-relaxed tracking-normal">{children}</pre>
      <button
        type="button"
        onClick={copiar}
        className="absolute right-2 top-2 rounded-full bg-surface-selected px-2.5 py-0.5 text-xs text-muted-foreground opacity-0 outline-none transition-opacity hover:text-foreground focus-visible:opacity-100 focus-visible:ring-2 focus-visible:ring-unread/60 group-hover/codigo:opacity-100"
      >
        {copiado ? 'Copiado' : 'Copiar'}
      </button>
    </div>
  )
}

const componentes: Components = {
  p: ({ children }) => <p className="my-1 first:mt-0 last:mb-0">{children}</p>,
  ul: ({ children }) => <ul className="my-1 list-disc pl-5">{children}</ul>,
  ol: ({ children }) => <ol className="my-1 list-decimal pl-5">{children}</ol>,
  strong: ({ children }) => <strong className="font-semibold">{children}</strong>,
  pre: ({ children }) => <Bloco>{children}</Bloco>,
  code: ({ children, className }) =>
    className ? (
      <code className={className}>{children}</code>
    ) : (
      <code className="rounded-md bg-black/25 px-1 py-0.5 text-[0.9em]">{children}</code>
    ),
  a: ({ href, children }) => (
    <a
      href={href}
      onClick={(e) => {
        e.preventDefault()
        if (href) void openUrl(href)
      }}
      className="text-unread underline-offset-2 hover:underline"
    >
      {children}
    </a>
  )
}

/** Com `memo`: enquanto uma resposta chega, só a mensagem que cresce é processada de novo. */
export const Markdown = memo(function Markdown({ texto }: { texto: string }): React.JSX.Element {
  return <ReactMarkdown components={componentes}>{texto}</ReactMarkdown>
})
