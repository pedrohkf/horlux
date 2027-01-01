import { useEffect, useState } from 'react'
import { revealItemInDir } from '@tauri-apps/plugin-opener'
import { ChevronLeft, FolderOpen } from 'lucide-react'
import { listarProjetosLocais, type ProjetoLocal } from '../pets/projetos'
import type { EstadoProjeto, Pet } from '../pets/types'
import { ChatCard } from './chat-card'
import { IconButton } from './icon-button'
import { RefsFolder } from './refs-folder'

interface Props {
  /** Agentes como estão no banco: mudar esta lista refaz a busca. */
  agentes: Pet[]
  /** Os mesmos agentes com o estado da conversa, para mostrar. */
  pets: Pet[]
  /** Downloads em curso: quando um termina, a pasta nova aparece. */
  estados: Record<string, EstadoProjeto>
  onAbrirConversa: (id: string) => void
  /** Projeto já aberto ao entrar, vindo da pesquisa. */
  chaveInicial?: string
}

/** Uma pasta da grade. Abre um pouco quando o mouse ou o foco está nela. */
function Pasta({ projeto, onAbrir }: { projeto: ProjetoLocal; onAbrir: () => void }): React.JSX.Element {
  const [aberta, setAberta] = useState(false)
  const n = projeto.agentes.length
  return (
    <button
      type="button"
      title={projeto.pasta}
      onClick={onAbrir}
      onMouseEnter={() => setAberta(true)}
      onMouseLeave={() => setAberta(false)}
      onFocus={() => setAberta(true)}
      onBlur={() => setAberta(false)}
      className="flex w-full flex-col items-center rounded-2xl p-3 outline-none transition-colors duration-200 hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60"
    >
      <RefsFolder aberta={aberta} />
      <span className="mt-1 line-clamp-2 w-full break-words text-center text-[14px] font-medium tracking-[-0.224px]">{projeto.nome}</span>
      <span className="text-xs tracking-[-0.12px] text-muted-foreground">{n === 1 ? '1 agente' : `${n} agentes`}</span>
    </button>
  )
}

/** Tela de projetos: uma pasta para cada projeto que está neste computador. */
export function ProjectsView({ agentes, pets, estados, onAbrirConversa, chaveInicial }: Props): React.JSX.Element {
  const [projetos, setProjetos] = useState<ProjetoLocal[] | null>(null)
  const [chave, setChave] = useState<string | null>(chaveInicial ?? null)
  const [erro, setErro] = useState<string | null>(null)

  useEffect(() => {
    let vivo = true
    listarProjetosLocais(agentes)
      .then((l) => {
        if (!vivo) return
        setProjetos(l)
        setErro(null)
      })
      .catch((e) => vivo && setErro(`Não consegui listar os projetos: ${String(e)}`))
    return () => {
      vivo = false
    }
  }, [agentes, estados])

  const aberto = projetos?.find((p) => p.chave === chave)

  return (
    <section aria-label="Projetos" className="flex h-full min-h-0 flex-col">
      {/* O espaço à direita é do botão de referências. */}
      <header className="flex h-14 shrink-0 items-center gap-2 pl-6 pr-14">
        {aberto && (
          <IconButton label="Voltar aos projetos" onClick={() => setChave(null)} className="-ml-2">
            <ChevronLeft size={18} />
          </IconButton>
        )}
        <h1 className="min-w-0 truncate text-[17px] font-semibold tracking-[-0.374px]">{aberto?.nome ?? 'Projetos'}</h1>
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto px-6 pb-6">
        {erro && <p role="alert" className="mb-3 text-[13px] text-red-500">{erro}</p>}

        {aberto ? (
          <div className="max-w-xl">
            <div className="mb-5 flex items-center gap-3">
              <p className="min-w-0 flex-1 truncate text-[13px] text-muted-foreground" title={aberto.pasta}>{aberto.pasta}</p>
              <button
                type="button"
                onClick={() => {
                  setErro(null)
                  revealItemInDir(aberto.pasta).catch((e) => setErro(`Não consegui abrir a pasta: ${String(e)}`))
                }}
                className="inline-flex h-8 shrink-0 items-center gap-1.5 rounded-full bg-surface-selected px-3.5 text-[13px] outline-none transition-colors hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60"
              >
                <FolderOpen size={14} aria-hidden /> Mostrar nos arquivos
              </button>
            </div>
            <ul className="-mx-3 space-y-0.5" aria-label={`Agentes de ${aberto.nome}`}>
              {pets
                .filter((p) => aberto.agentes.includes(p.id))
                .map((p) => (
                  <li key={p.id}>
                    <ChatCard pet={p} selecionado={false} onSelecionar={() => onAbrirConversa(p.id)} />
                  </li>
                ))}
            </ul>
          </div>
        ) : projetos && projetos.length > 0 ? (
          <ul className="-mx-3 grid grid-cols-[repeat(auto-fill,minmax(136px,1fr))] gap-2">
            {projetos.map((p) => (
              <li key={p.chave}>
                <Pasta projeto={p} onAbrir={() => setChave(p.chave)} />
              </li>
            ))}
          </ul>
        ) : projetos ? (
          <p className="pt-16 text-center text-[13px] leading-5 text-muted-foreground">
            Nenhum projeto neste computador ainda. Abra a conversa de um agente e baixe o projeto dele por lá.
          </p>
        ) : (
          !erro && <p role="status" className="text-[13px] text-muted-foreground">Procurando os projetos…</p>
        )}
      </div>
    </section>
  )
}
