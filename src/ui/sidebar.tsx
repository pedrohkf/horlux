import { useMemo, useRef, useState } from 'react'
import { Brain, ChartColumn, Folders, House, PanelLeftClose, PanelLeftOpen, Zap } from 'lucide-react'
import { version } from '../../package.json'
import { cn } from '../lib/utils'
import { Rosto } from './rosto'
import { Avatar } from './avatar'
import type { LimitesPlano, Pet } from '../pets/types'
import type { GithubUser } from '../shared/types'
import { AccountBadge } from './account-badge'
import { ChatCard } from './chat-card'
import { IconButton } from './icon-button'
import { IconeLupa, IconeMais } from './icons'
import { NuvemIndicador } from './nuvem-indicador'
import { PinnedPets } from './pinned-pets'
import { UsageCard } from './usage-card'

/** O que ocupa a área principal. */
export type Tela = 'inicio' | 'conversa' | 'pecas' | 'projetos' | 'skills' | 'cerebro' | 'metricas'

interface Props {
  pets: Pet[]
  usuario: GithubUser
  limites: LimitesPlano
  selecionadoId: string | null
  onSelecionar: (id: string) => void
  tela: Tela
  onAbrirTela: (tela: Tela) => void
  onPesquisar: () => void
  onNovoAgente: () => void
  onAbrirConfig: () => void
  onSair: () => void
}

/** Linha do menu do topo: ícone e nome, na largura toda. */
function ItemMenu({ rotulo, icone, atalho, ativo, onClick }: { rotulo: string; icone: React.JSX.Element; atalho?: string; ativo?: boolean; onClick: () => void }): React.JSX.Element {
  return (
    <button
      type="button"
      aria-current={ativo ? 'page' : undefined}
      onClick={onClick}
      className={cn(
        'group flex h-9 w-full items-center gap-3 rounded-xl px-3 text-left text-[14px] tracking-[-0.224px] outline-none transition-colors duration-200 hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60',
        ativo && 'bg-surface-hover'
      )}
    >
      {icone}
      <span className="flex-1 truncate">{rotulo}</span>
      {atalho && <kbd className="font-sans text-xs text-muted-foreground opacity-0 transition-opacity group-hover:opacity-100 group-focus-visible:opacity-100">{atalho}</kbd>}
    </button>
  )
}

export function Sidebar({ pets, usuario, limites, selecionadoId, onSelecionar, tela, onAbrirTela, onPesquisar, onAbrirConfig, onNovoAgente, onSair }: Props): React.JSX.Element {
  const [recolhida, setRecolhida] = useState<boolean>(() => {
    try {
      return localStorage.getItem('horlux:sidebar-recolhida') === '1'
    } catch {
      return false
    }
  })
  const alternar = (): void => {
    const v = !recolhida
    setRecolhida(v)
    try {
      localStorage.setItem('horlux:sidebar-recolhida', v ? '1' : '0')
    } catch {
      // sem armazenamento: só não lembra
    }
  }
  const trabalhando = pets.some((p) => p.estado === 'pensando')
  const lista = useRef<HTMLUListElement>(null)

  // Cada agente aparece uma vez: ou na fileira de fixados, ou na lista.
  const fixados = useMemo(() => pets.filter((p) => p.fixado), [pets])
  const soltos = useMemo(() => pets.filter((p) => !p.fixado), [pets])

  // Setas ↑/↓ movem o foco entre as conversas.
  const aoTeclarNaLista = (e: React.KeyboardEvent): void => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return
    const itens = Array.from(lista.current?.querySelectorAll<HTMLButtonElement>('[data-chat-card]') ?? [])
    const i = itens.indexOf(document.activeElement as HTMLButtonElement)
    if (i === -1) return
    e.preventDefault()
    itens[Math.min(Math.max(i + (e.key === 'ArrowDown' ? 1 : -1), 0), itens.length - 1)]?.focus()
  }

  return (
    <aside
      className={cn(
        'relative h-full shrink-0 overflow-hidden border-r border-hairline bg-sidebar transition-[width] duration-300 ease-[var(--ease-spring)]',
        recolhida ? 'w-[68px]' : 'w-[300px]'
      )}
    >
      <div
        inert={recolhida}
        className={cn('absolute inset-y-0 left-0 flex w-[300px] flex-col transition-opacity duration-200', recolhida ? 'opacity-0' : 'opacity-100 delay-100')}
      >
        <header className="flex h-14 items-center gap-2 px-4">
          <span className="flex flex-1 items-baseline gap-1.5">
            <span className="text-[17px] font-semibold tracking-[-0.374px]">Horlux</span>
            <span className="text-xs tabular-nums text-muted-foreground" title={`Versão ${version}`}>v{version}</span>
          </span>
          <IconButton label="Recolher barra lateral" onClick={alternar}>
            <PanelLeftClose size={18} />
          </IconButton>
        </header>

        <nav aria-label="Menu" className="space-y-0.5 px-2 pb-4">
          <ItemMenu rotulo="Início" icone={<House size={18} strokeWidth={1.8} aria-hidden />} ativo={tela === 'inicio'} onClick={() => onAbrirTela('inicio')} />
          <ItemMenu rotulo="Pesquisar" atalho="Ctrl K" icone={<IconeLupa />} onClick={onPesquisar} />
          <ItemMenu rotulo="Projetos" icone={<Folders size={18} strokeWidth={1.8} aria-hidden />} ativo={tela === 'projetos'} onClick={() => onAbrirTela('projetos')} />
          <ItemMenu rotulo="Skills" icone={<Zap size={18} strokeWidth={1.8} aria-hidden />} ativo={tela === 'skills'} onClick={() => onAbrirTela('skills')} />
          <ItemMenu rotulo="Cérebro" icone={<Brain size={18} strokeWidth={1.8} aria-hidden />} ativo={tela === 'cerebro'} onClick={() => onAbrirTela('cerebro')} />
          <ItemMenu rotulo="Métricas" icone={<ChartColumn size={18} strokeWidth={1.8} aria-hidden />} ativo={tela === 'metricas'} onClick={() => onAbrirTela('metricas')} />
        </nav>

        <div className="flex h-8 shrink-0 items-center pl-5 pr-3">
          <h2 className="flex-1 text-[13px] text-muted-foreground">Agentes</h2>
          <IconButton label="Novo agente" onClick={onNovoAgente}>
            <IconeMais width={16} height={16} />
          </IconButton>
        </div>

        <PinnedPets pets={fixados} selecionadoId={selecionadoId} onSelecionar={onSelecionar} />

        <ul ref={lista} onKeyDown={aoTeclarNaLista} className="min-h-0 flex-1 space-y-0.5 overflow-y-auto px-2" aria-label="Conversas">
          {soltos.map((p) => (
            <li key={p.id}>
              <ChatCard pet={p} selecionado={p.id === selecionadoId} onSelecionar={() => onSelecionar(p.id)} />
            </li>
          ))}
          {pets.length === 0 && <li className="px-3 py-6 text-center text-xs tracking-[-0.12px] text-muted-foreground">Nenhum agente ainda.</li>}
        </ul>

        <footer className="space-y-2 border-t border-hairline p-2">
          <NuvemIndicador onAbrir={onAbrirConfig} />
          <UsageCard limites={limites} trabalhando={trabalhando} />
          <AccountBadge nome={usuario.name ?? usuario.login} login={usuario.login} avatarUrl={usuario.avatarUrl} onAbrirConfig={onAbrirConfig} onSair={onSair} />
        </footer>
      </div>
      <div
        inert={!recolhida}
        className={cn('absolute inset-y-0 left-0 flex w-[68px] flex-col items-center transition-opacity duration-200', recolhida ? 'opacity-100 delay-100' : 'opacity-0')}
      >
          <header className="flex h-14 items-center justify-center">
            <IconButton label="Expandir barra lateral" onClick={alternar}>
              <PanelLeftOpen size={18} />
            </IconButton>
          </header>
          <nav aria-label="Menu" className="flex flex-col items-center gap-1 pb-3">
            <IconButton label="Início" aria-current={tela === 'inicio' ? 'page' : undefined} onClick={() => onAbrirTela('inicio')} className={cn(tela === 'inicio' && 'bg-surface-selected text-foreground')}>
              <House size={18} strokeWidth={1.8} />
            </IconButton>
            <IconButton label="Pesquisar (Ctrl+K)" onClick={onPesquisar}>
              <IconeLupa />
            </IconButton>
            <IconButton label="Projetos" aria-current={tela === 'projetos' ? 'page' : undefined} onClick={() => onAbrirTela('projetos')} className={cn(tela === 'projetos' && 'bg-surface-selected text-foreground')}>
              <Folders size={18} strokeWidth={1.8} />
            </IconButton>
            <IconButton label="Skills" aria-current={tela === 'skills' ? 'page' : undefined} onClick={() => onAbrirTela('skills')} className={cn(tela === 'skills' && 'bg-surface-selected text-foreground')}>
              <Zap size={18} strokeWidth={1.8} />
            </IconButton>
            <IconButton label="Cérebro" aria-current={tela === 'cerebro' ? 'page' : undefined} onClick={() => onAbrirTela('cerebro')} className={cn(tela === 'cerebro' && 'bg-surface-selected text-foreground')}>
              <Brain size={18} strokeWidth={1.8} />
            </IconButton>
            <IconButton label="Métricas" aria-current={tela === 'metricas' ? 'page' : undefined} onClick={() => onAbrirTela('metricas')} className={cn(tela === 'metricas' && 'bg-surface-selected text-foreground')}>
              <ChartColumn size={18} strokeWidth={1.8} />
            </IconButton>
          </nav>
          <ul className="flex min-h-0 flex-1 flex-col items-center gap-1 overflow-y-auto px-2 py-1" aria-label="Conversas">
            {pets.map((p) => (
              <li key={p.id}>
                <button
                  type="button"
                  title={p.nome}
                  aria-label={p.nome}
                  aria-current={p.id === selecionadoId ? 'true' : undefined}
                  onClick={() => onSelecionar(p.id)}
                  className={cn(
                    'relative rounded-2xl p-2 outline-none transition-colors duration-200 hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60',
                    p.id === selecionadoId && 'bg-surface-hover'
                  )}
                >
                  <Rosto pet={p} estado={p.estado} tamanho={34} />
                  {p.naoLida && <span className="absolute right-1 top-1 size-2.5 rounded-full bg-unread ring-2 ring-background" />}
                </button>
              </li>
            ))}
          </ul>
          <footer className="flex flex-col items-center gap-2 border-t border-hairline p-2 pt-3">
            <UsageCard limites={limites} trabalhando={trabalhando} compacto />
            <button type="button" title={usuario.name ?? usuario.login} aria-label="Expandir para abrir a conta" onClick={alternar} className="rounded-xl p-1 outline-none hover:bg-surface-hover">
              <Avatar nome={usuario.name ?? usuario.login} src={usuario.avatarUrl} tamanho={32} />
            </button>
          </footer>
      </div>
    </aside>
  )
}
