import { useEffect, useState } from 'react'
import { agentesDb, type Catalogo } from '../pets/agentes-db'
import { cn } from '../lib/utils'

interface Props {
  /** Ordena pela semelhança com o projeto deste agente. */
  agenteId?: string
  /** Endereço escolhido ou digitado. */
  valor: string
  onMudar: (url: string) => void
}

const MAX_VISIVEIS = 30
const urlDe = (nome: string): string => `https://github.com/${nome}`

/** Escolhe um repositório do GitHub pelo nome; também aceita um endereço colado. */
export function RepoPicker({ agenteId, valor, onMudar }: Props): React.JSX.Element {
  const [catalogo, setCatalogo] = useState<Catalogo | null>(null)
  const [erro, setErro] = useState<string | null>(null)
  const [busca, setBusca] = useState('')

  useEffect(() => {
    let vivo = true
    agentesDb
      .repositorios(agenteId)
      .then((c) => {
        if (!vivo) return
        setCatalogo(c)
        if (c.sugerido) onMudar(urlDe(c.sugerido))
      })
      .catch((e) => vivo && setErro(String(e)))
    return () => {
      vivo = false
    }
    // Só ao abrir: refazer a cada tecla apagaria a escolha.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [agenteId])

  const endereco = /^(https:\/\/|ssh:\/\/|git@)/.test(busca.trim())
  const termos = busca.toLowerCase().split(/\s+/).filter(Boolean)
  const achados = endereco ? [] : (catalogo?.repos ?? []).filter((r) => termos.every((t) => r.nome.toLowerCase().includes(t)))

  return (
    <div className="min-w-0 space-y-2">
      <input
        value={busca}
        onChange={(e) => {
          setBusca(e.target.value)
          const t = e.target.value.trim()
          onMudar(/^(https:\/\/|ssh:\/\/|git@)/.test(t) ? t : '')
        }}
        aria-label="Buscar repositório"
        placeholder="Buscar nos seus repositórios ou colar um endereço"
        spellCheck={false}
        className="w-full rounded-lg border border-hairline bg-transparent px-3 py-2 text-[14px] tracking-[-0.224px] outline-none focus-visible:ring-2 focus-visible:ring-unread/60"
      />
      {!catalogo && !erro && <p role="status" className="text-xs text-muted-foreground">Buscando os seus repositórios no GitHub…</p>}
      {erro && <p role="alert" className="text-xs text-red-500">{erro}</p>}
      {catalogo && !endereco && (
        <div role="listbox" aria-label="Repositórios" className="max-h-40 overflow-y-auto rounded-lg border border-hairline p-1">
          {achados.slice(0, MAX_VISIVEIS).map((r) => (
            <button
              key={r.nome}
              type="button"
              role="option"
              aria-selected={valor === urlDe(r.nome)}
              onClick={() => onMudar(urlDe(r.nome))}
              className={cn(
                'flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-[13px] outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60',
                valor === urlDe(r.nome) && 'bg-surface-hover font-semibold'
              )}
            >
              <span className="min-w-0 flex-1 truncate">{r.nome}</span>
              {r.privado && <span className="shrink-0 text-xs font-normal text-muted-foreground">privado</span>}
            </button>
          ))}
          {achados.length === 0 && <p className="px-2 py-1.5 text-xs text-muted-foreground">Nenhum repositório com esse nome.</p>}
          {achados.length > MAX_VISIVEIS && (
            <p className="px-2 py-1.5 text-xs text-muted-foreground">Mais {achados.length - MAX_VISIVEIS}. Digite parte do nome para filtrar.</p>
          )}
        </div>
      )}
    </div>
  )
}
