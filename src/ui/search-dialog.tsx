import { useEffect, useMemo, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { Brain, CornerDownLeft, Folder, Folders, MessageCircle, Plus, Settings, StickyNote, X } from 'lucide-react'
import { Dialog } from 'radix-ui'
import { combina, semAcento, termosDe, trecho } from '../lib/busca'
import { rotuloDoDia } from '../lib/datas'
import { cn } from '../lib/utils'
import { listarProjetosLocais, type ProjetoLocal } from '../pets/projetos'
import type { Mensagem, Pet } from '../pets/types'
import { Rosto } from './rosto'
import { IconButton } from './icon-button'

interface Props {
  /** Agentes como estão no banco: servem para achar os projetos. */
  agentes: Pet[]
  pets: Pet[]
  conversas: Record<string, Mensagem[]>
  onFechar: () => void
  onAbrirConversa: (id: string) => void
  onAbrirProjeto: (chave?: string) => void
  onAbrirCerebro: (nota?: number) => void
  onNovoAgente: () => void
  onAbrirConfig: () => void
}

const ABAS = [
  ['todos', 'Todos'],
  ['conversas', 'Conversas'],
  ['mensagens', 'Mensagens'],
  ['projetos', 'Projetos'],
  ['notas', 'Notas']
] as const
type Aba = (typeof ABAS)[number][0]

interface Item {
  id: string
  titulo: string
  detalhe?: string
  /** Texto pequeno à direita. */
  lado?: string
  icone: React.JSX.Element
  abrir: () => void
}
interface Grupo {
  titulo: string
  itens: Item[]
}

/** Quantos de cada tipo aparecem juntos em "Todos" e na aba própria. */
const NO_TODOS = 5
const NA_ABA = 40

const Tecla = ({ children }: { children: React.ReactNode }): React.JSX.Element => (
  <kbd className="inline-flex h-5 min-w-5 items-center justify-center rounded border border-hairline px-1 font-sans text-[11px]">{children}</kbd>
)

/** Janela de pesquisa (Ctrl+K): conversas, mensagens, projetos, notas do cérebro e ações. */
export function SearchDialog({ aberto, ...props }: Props & { aberto: boolean }): React.JSX.Element {
  return (
    <Dialog.Root open={aberto} onOpenChange={(o) => !o && props.onFechar()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-black/55" />
        <Dialog.Content
          aria-describedby={undefined}
          // Sem isto o Esc também fecharia o painel de referências, atrás.
          onEscapeKeyDown={(e) => e.stopPropagation()}
          className="fixed left-1/2 top-[11vh] z-50 flex h-[min(620px,78vh)] w-[min(720px,92vw)] -translate-x-1/2 flex-col overflow-hidden rounded-3xl border border-hairline bg-popover shadow-2xl outline-none"
        >
          <Dialog.Title className="sr-only">Pesquisar</Dialog.Title>
          <Conteudo {...props} />
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

/** Só existe com a janela aberta: cada abertura começa limpa e com dados novos. */
function Conteudo({ agentes, pets, conversas, onFechar, onAbrirConversa, onAbrirProjeto, onAbrirCerebro, onNovoAgente, onAbrirConfig }: Props): React.JSX.Element {
  const [busca, setBusca] = useState('')
  const [aba, setAba] = useState<Aba>('todos')
  const [indice, setIndice] = useState(0)
  const [projetos, setProjetos] = useState<ProjetoLocal[]>([])
  const [notas, setNotas] = useState<{ id: number; titulo: string; norma: string }[]>([])
  const [erros, setErros] = useState<string[]>([])
  const lista = useRef<HTMLDivElement>(null)

  useEffect(() => {
    let vivo = true
    const falhou = (o: string) => () => vivo && setErros((l) => [...l.filter((x) => x !== o), o])
    listarProjetosLocais(agentes)
      .then((l) => vivo && setProjetos(l))
      .catch(falhou('os projetos'))
    invoke<[number, string][]>('brain_titles')
      .then((l) => vivo && setNotas(l.map(([id, titulo]) => ({ id, titulo, norma: semAcento(titulo) }))))
      .catch(falhou('as notas'))
    return () => {
      vivo = false
    }
  }, [agentes])

  /** Mensagens de texto, da mais nova para a mais antiga, já prontas para comparar. */
  const mensagens = useMemo(
    () =>
      pets
        .flatMap((pet) => (conversas[pet.id] ?? []).flatMap((m) => (m.tipo === 'texto' && m.texto ? [{ pet, m, norma: semAcento(m.texto) }] : [])))
        .sort((a, b) => (a.m.em < b.m.em ? 1 : a.m.em > b.m.em ? -1 : 0)),
    [pets, conversas]
  )

  const grupos = useMemo((): Grupo[] => {
    const termos = termosDe(busca)
    const max = aba === 'todos' ? NO_TODOS : NA_ABA
    const quando = (id: string): string => conversas[id]?.at(-1)?.em ?? ''

    const deConversas = [...pets]
      .filter((p) => combina(semAcento(`${p.nome} ${p.projeto}`), termos))
      .sort((a, b) => quando(b.id).localeCompare(quando(a.id)))
      .map((p): Item => ({
        id: `conversa-${p.id}`,
        titulo: p.nome,
        detalhe: trecho(p.ultimaMensagem, []),
        lado: quando(p.id) ? rotuloDoDia(quando(p.id)) : undefined,
        icone: <Rosto pet={p} tamanho={20} />,
        abrir: () => onAbrirConversa(p.id)
      }))
    const deMensagens = mensagens
      .filter((x) => combina(x.norma, termos))
      .slice(0, max)
      .map(({ pet, m }): Item => ({
        id: `mensagem-${pet.id}-${m.id}`,
        titulo: trecho(m.texto, termos),
        detalhe: pet.nome,
        lado: rotuloDoDia(m.em),
        icone: <MessageCircle size={18} strokeWidth={1.8} />,
        abrir: () => onAbrirConversa(pet.id)
      }))
    const deProjetos = projetos
      .filter((p) => combina(semAcento(p.nome), termos))
      .map((p): Item => ({
        id: `projeto-${p.chave}`,
        titulo: p.nome,
        lado: p.agentes.length === 1 ? '1 agente' : `${p.agentes.length} agentes`,
        icone: <Folder size={18} strokeWidth={1.8} />,
        abrir: () => onAbrirProjeto(p.chave)
      }))
    const deNotas = notas
      .filter((n) => combina(n.norma, termos))
      .slice(0, max)
      .map((n): Item => ({
        id: `nota-${n.id}`,
        titulo: n.titulo,
        icone: <StickyNote size={18} strokeWidth={1.8} />,
        abrir: () => onAbrirCerebro(n.id)
      }))
    const acoes = (
      [
        ['novo', 'Novo agente', <Plus size={18} strokeWidth={1.8} />, onNovoAgente],
        ['projetos', 'Ver projetos', <Folders size={18} strokeWidth={1.8} />, () => onAbrirProjeto()],
        ['cerebro', 'Abrir o cérebro', <Brain size={18} strokeWidth={1.8} />, () => onAbrirCerebro()],
        ['config', 'Configurações', <Settings size={18} strokeWidth={1.8} />, onAbrirConfig]
      ] as const
    )
      .filter(([, titulo]) => combina(semAcento(titulo), termos))
      .map(([id, titulo, icone, abrir]): Item => ({ id: `acao-${id}`, titulo, icone, abrir }))

    const g = (titulo: string, itens: Item[]): Grupo => ({ titulo, itens: itens.slice(0, max) })
    const todos: Record<Aba, Grupo[]> = {
      // Sem nada digitado, só o essencial: as conversas recentes, os projetos e as ações.
      todos: termos.length
        ? [g('Conversas', deConversas), g('Projetos', deProjetos), g('Mensagens', deMensagens), g('Notas', deNotas), g('Ações', acoes)]
        : [g('Recentes', deConversas), g('Projetos', deProjetos), g('Ações', acoes)],
      conversas: [g('Conversas', deConversas)],
      mensagens: [g(termos.length ? 'Mensagens' : 'Mensagens recentes', deMensagens)],
      projetos: [g('Projetos neste computador', deProjetos)],
      notas: [g('Notas do cérebro', deNotas)]
    }
    return todos[aba].filter((x) => x.itens.length > 0)
  }, [busca, aba, pets, conversas, mensagens, projetos, notas, onAbrirConversa, onAbrirProjeto, onAbrirCerebro, onNovoAgente, onAbrirConfig])

  const itens = grupos.flatMap((g) => g.itens)
  const atual = Math.min(indice, Math.max(itens.length - 1, 0))

  const escolher = (item?: Item): void => {
    if (!item) return
    onFechar()
    item.abrir()
  }
  const mudarAba = (nova: Aba): void => {
    setAba(nova)
    setIndice(0)
  }
  const mover = (para: number): void => {
    setIndice(para)
    lista.current?.querySelectorAll('[role=option]')[para]?.scrollIntoView({ block: 'nearest' })
  }

  const aoTeclar = (e: React.KeyboardEvent): void => {
    if (e.nativeEvent.isComposing) return
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault()
      if (itens.length) mover((atual + (e.key === 'ArrowDown' ? 1 : -1) + itens.length) % itens.length)
    } else if ((e.key === 'ArrowLeft' || e.key === 'ArrowRight') && !busca) {
      // Com texto digitado, as setas laterais continuam movendo o cursor.
      e.preventDefault()
      const i = ABAS.findIndex(([id]) => id === aba)
      mudarAba(ABAS[(i + (e.key === 'ArrowRight' ? 1 : -1) + ABAS.length) % ABAS.length][0])
    } else if (e.key === 'Enter') {
      e.preventDefault()
      escolher(itens[atual])
    }
  }

  let n = -1
  return (
    <>
      <div className="shrink-0 border-b border-hairline px-6 pb-3.5 pt-4">
        <div className="flex items-center gap-2">
          <input
            autoFocus
            value={busca}
            onChange={(e) => {
              setBusca(e.target.value)
              setIndice(0)
            }}
            onKeyDown={aoTeclar}
            role="combobox"
            aria-expanded
            aria-controls="pesquisa-lista"
            aria-activedescendant={itens[atual] ? `pesquisa-${atual}` : undefined}
            aria-label="Pesquisar no Horlux"
            placeholder="Pesquisar"
            spellCheck={false}
            className="h-9 min-w-0 flex-1 bg-transparent text-[16px] tracking-[-0.3px] outline-none placeholder:text-muted-foreground"
          />
          <IconButton label="Fechar (Esc)" onClick={onFechar} className="-mr-2">
            <X size={18} />
          </IconButton>
        </div>
        <div role="tablist" aria-label="Tipo" className="-mx-1 mt-1.5 flex flex-wrap gap-1">
          {ABAS.map(([id, rotulo]) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={aba === id}
              // O foco fica no campo, para as setas e o Enter seguirem valendo.
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => mudarAba(id)}
              className={cn(
                'h-8 rounded-lg px-3 text-[14px] tracking-[-0.224px] outline-none transition-colors focus-visible:ring-2 focus-visible:ring-unread/60',
                aba === id ? 'bg-surface-selected' : 'text-foreground/80 hover:bg-surface-hover'
              )}
            >
              {rotulo}
            </button>
          ))}
        </div>
      </div>

      <div ref={lista} id="pesquisa-lista" role="listbox" aria-label="Resultados" className="min-h-0 flex-1 overflow-y-auto px-3 pb-3">
        {grupos.map((g) => (
          <div key={g.titulo} role="group" aria-label={g.titulo}>
            <p className="px-3 pb-1.5 pt-4 text-[13px] text-muted-foreground" aria-hidden>{g.titulo}</p>
            {g.itens.map((item) => {
              const i = ++n
              const marcado = i === atual
              return (
                <div
                  key={item.id}
                  id={`pesquisa-${i}`}
                  role="option"
                  aria-selected={marcado}
                  // `move`, e não `enter`: rolar a lista com o teclado não troca a seleção.
                  onMouseMove={() => !marcado && setIndice(i)}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => escolher(item)}
                  className={cn('flex h-10 cursor-pointer items-center gap-3 rounded-xl px-3 text-[14px] tracking-[-0.224px]', marcado && 'bg-surface-selected')}
                >
                  <span className="flex size-5 shrink-0 items-center justify-center" aria-hidden>{item.icone}</span>
                  <span className="min-w-0 flex-1 truncate">
                    {item.titulo}
                    {item.detalhe && <span className="text-muted-foreground"> · {item.detalhe}</span>}
                  </span>
                  {marcado ? (
                    <span className="flex size-6 shrink-0 items-center justify-center rounded-md bg-primary text-primary-foreground" aria-hidden>
                      <CornerDownLeft size={14} />
                    </span>
                  ) : (
                    item.lado && <span className="shrink-0 text-xs text-muted-foreground">{item.lado}</span>
                  )}
                </div>
              )
            })}
          </div>
        ))}
        {itens.length === 0 && <p role="status" className="py-14 text-center text-[13px] text-muted-foreground">Nada encontrado.</p>}
        {erros.length > 0 && <p role="alert" className="px-3 pt-3 text-xs text-red-500">Não consegui carregar {erros.join(' e ')}.</p>}
      </div>

      <footer className="flex h-11 shrink-0 items-center gap-5 border-t border-hairline px-6 text-xs text-muted-foreground" aria-hidden>
        <span className="flex items-center gap-1.5">Fechar <Tecla>Esc</Tecla></span>
        <span className="flex items-center gap-1.5">Navegar <Tecla>↑</Tecla><Tecla>↓</Tecla></span>
        {!busca && <span className="flex items-center gap-1.5">Alterar tipo <Tecla>←</Tecla><Tecla>→</Tecla></span>}
        <span className="ml-auto flex items-center gap-1.5">Abrir <Tecla>↵</Tecla></span>
      </footer>
    </>
  )
}
