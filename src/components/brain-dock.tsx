import { DropdownMenu } from 'radix-ui'
import { Check, ChevronDown, Maximize, Minus, Plus, SlidersHorizontal } from 'lucide-react'
import { cn } from '../lib/utils'
import { IconButton } from '../ui/icon-button'

const menu =
  'vidro z-50 max-h-80 min-w-52 overflow-y-auto rounded-[18px] p-1.5 data-[state=open]:animate-in data-[state=open]:fade-in data-[state=open]:zoom-in-95 motion-reduce:animate-none'
const item =
  'flex h-8 cursor-pointer select-none items-center gap-2 rounded-xl px-3 text-[14px] tracking-[-0.224px] outline-none data-[highlighted]:bg-surface-selected'

interface Opcao {
  id: string
  nome: string
  icone?: React.JSX.Element
}

/** Filtro em pílula: mostra o que está escolhido e abre a lista para cima. */
function Filtro({ rotulo, todos, opcoes, valor, onMudar }: { rotulo: string; todos: string; opcoes: Opcao[]; valor: string; onMudar: (v: string) => void }): React.JSX.Element {
  const atual = opcoes.find((o) => o.id === valor)
  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger asChild>
        <button
          type="button"
          aria-label={`${rotulo}: ${atual?.nome ?? todos}`}
          className={cn(
            'flex h-8 min-w-0 items-center gap-1.5 rounded-full px-3 text-[14px] tracking-[-0.224px] outline-none transition duration-200 hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60 active:scale-95 data-[state=open]:bg-surface-selected',
            atual ? 'bg-surface-selected' : 'text-muted-foreground hover:text-foreground'
          )}
        >
          {atual?.icone}
          <span className="max-w-32 truncate">{atual?.nome ?? rotulo}</span>
          <ChevronDown size={14} aria-hidden className="shrink-0 opacity-60" />
        </button>
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content side="top" align="start" sideOffset={14} className={menu}>
          <DropdownMenu.RadioGroup value={valor} onValueChange={onMudar}>
            {[{ id: 'todos', nome: todos } as Opcao, ...opcoes].map((o) => (
              <DropdownMenu.RadioItem key={o.id} value={o.id} className={item}>
                {o.icone}
                <span className="max-w-56 flex-1 truncate">{o.nome}</span>
                <DropdownMenu.ItemIndicator>
                  <Check size={14} aria-hidden />
                </DropdownMenu.ItemIndicator>
              </DropdownMenu.RadioItem>
            ))}
          </DropdownMenu.RadioGroup>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  )
}

function Marcavel({ marcado, onMudar, children }: { marcado: boolean; onMudar: (v: boolean) => void; children: string }): React.JSX.Element {
  return (
    <DropdownMenu.CheckboxItem checked={marcado} onCheckedChange={onMudar} onSelect={(e) => e.preventDefault()} className={item}>
      <span className="flex-1">{children}</span>
      <DropdownMenu.ItemIndicator>
        <Check size={14} aria-hidden />
      </DropdownMenu.ItemIndicator>
    </DropdownMenu.CheckboxItem>
  )
}

interface Props {
  projetos: Opcao[]
  projeto: string
  onProjeto: (v: string) => void
  agentes: Opcao[]
  agente: string
  onAgente: (v: string) => void
  nomes: boolean
  onNomes: (v: boolean) => void
  substituidas: boolean
  onSubstituidas: (v: boolean) => void
  onRecarregar: () => void
  onZoom: (fator: number) => void
  onEnquadrar: () => void
}

/** Todos os controles do grafo numa barra só, flutuando embaixo. */
export function BrainDock(p: Props): React.JSX.Element {
  return (
    <div role="toolbar" aria-label="Controles do grafo" className="vidro pointer-events-auto flex h-12 max-w-full items-center gap-1 rounded-full px-2">
      <Filtro rotulo="Projeto" todos="Todos os projetos" opcoes={p.projetos} valor={p.projeto} onMudar={p.onProjeto} />
      <Filtro rotulo="Agente" todos="Todos os agentes" opcoes={p.agentes} valor={p.agente} onMudar={p.onAgente} />
      <DropdownMenu.Root>
        <DropdownMenu.Trigger asChild>
          <IconButton label="Exibição" className="shrink-0 data-[state=open]:bg-surface-selected">
            <SlidersHorizontal size={16} />
          </IconButton>
        </DropdownMenu.Trigger>
        <DropdownMenu.Portal>
          <DropdownMenu.Content side="top" sideOffset={14} className={menu}>
            <Marcavel marcado={p.nomes} onMudar={p.onNomes}>Mostrar nomes</Marcavel>
            <Marcavel marcado={p.substituidas} onMudar={p.onSubstituidas}>Mostrar substituídas</Marcavel>
            <DropdownMenu.Separator className="mx-3 my-1 h-px bg-hairline" />
            <DropdownMenu.Item onSelect={p.onRecarregar} className={item}>Recarregar notas</DropdownMenu.Item>
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>
      <span aria-hidden className="mx-1 h-5 w-px shrink-0 bg-hairline" />
      <IconButton label="Afastar" onClick={() => p.onZoom(1 / 1.5)} className="shrink-0">
        <Minus size={16} />
      </IconButton>
      <IconButton label="Ver tudo" onClick={p.onEnquadrar} className="shrink-0">
        <Maximize size={15} />
      </IconButton>
      <IconButton label="Aproximar" onClick={() => p.onZoom(1.5)} className="shrink-0">
        <Plus size={16} />
      </IconButton>
    </div>
  )
}
