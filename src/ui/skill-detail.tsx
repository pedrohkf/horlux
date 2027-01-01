import { useState } from 'react'
import { DropdownMenu } from 'radix-ui'
import { ChevronDown, Download, MessageSquarePlus, Pencil, Trash2 } from 'lucide-react'
import { AREAS_DA_SKILL, comandoDaSkill, type Skill } from '../pets/skills'
import type { Pet } from '../pets/types'
import { Rosto } from './rosto'
import { Markdown } from './markdown'
import { SkillIcon } from './skill-icon'

interface Props {
  skill: Skill
  /** Agentes que carregam esta skill. */
  pets: Pet[]
  ocupada: boolean
  onInstalar: () => void
  onEditar: () => void
  onRemover: () => void
  onUsar: (petId: string) => void
}

const botao =
  'inline-flex h-9 items-center gap-2 rounded-full px-4 text-[13px] font-medium outline-none transition focus-visible:ring-2 focus-visible:ring-unread/60 active:scale-95 disabled:opacity-50'

/** Página da skill: dá para ler as instruções inteiras antes de instalar. */
export function SkillDetail({ skill, pets, ocupada, onInstalar, onEditar, onRemover, onUsar }: Props): React.JSX.Element {
  const [confirmando, setConfirmando] = useState(false)
  return (
    <article className="mx-auto max-w-3xl">
      <div className="flex flex-wrap items-start gap-4">
        <SkillIcon slug={skill.slug} categoria={skill.categoria} tamanho="grande" />
        <div className="min-w-52 flex-1">
          <h2 className="text-[22px] font-semibold tracking-[-0.5px]">{skill.nome}</h2>
          <p className="mt-1 text-[14px] leading-relaxed text-muted-foreground">{skill.descricao}</p>
        </div>
        {skill.instalada ? (
          <DropdownMenu.Root>
            <DropdownMenu.Trigger disabled={pets.length === 0} title={pets.length === 0 ? 'Nenhum agente tem esta peça' : undefined} className={`${botao} bg-foreground text-background`}>
              <MessageSquarePlus size={15} aria-hidden /> Usar com <ChevronDown size={14} aria-hidden />
            </DropdownMenu.Trigger>
            <DropdownMenu.Portal>
              <DropdownMenu.Content align="end" sideOffset={6} className="z-50 max-h-80 min-w-52 overflow-y-auto rounded-xl border border-hairline bg-popover p-1 shadow-xl">
                {pets.map((p) => (
                  <DropdownMenu.Item key={p.id} onSelect={() => onUsar(p.id)} className="flex items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-[13px] outline-none data-[highlighted]:bg-surface-hover">
                    <Rosto pet={p} tamanho={22} />
                    <span className="flex-1 truncate">{p.nome}</span>
                    <span className="max-w-32 truncate text-xs text-muted-foreground">{p.projeto}</span>
                  </DropdownMenu.Item>
                ))}
              </DropdownMenu.Content>
            </DropdownMenu.Portal>
          </DropdownMenu.Root>
        ) : (
          <button type="button" disabled={ocupada} onClick={onInstalar} className={`${botao} bg-foreground text-background`}>
            <Download size={15} aria-hidden /> Instalar
          </button>
        )}
      </div>

      <dl className="mt-6 grid grid-cols-[auto_1fr] gap-x-6 gap-y-2 rounded-2xl border border-hairline bg-surface p-4 text-[13px]">
        <dt className="text-muted-foreground">Categoria</dt>
        <dd>{skill.categoria}</dd>
        <dt className="text-muted-foreground">Origem</dt>
        <dd>{skill.credito ? skill.credito : skill.doCatalogo ? 'Marketplace do Horlux' : 'Criada por você'}</dd>
        <dt className="text-muted-foreground">Num time</dt>
        <dd>{AREAS_DA_SKILL[skill.area]}</dd>
        <dt className="text-muted-foreground">Na conversa</dt>
        <dd>
          <code className="font-mono">{comandoDaSkill(skill.slug)}</code>
          <span className="text-muted-foreground"> ou deixe o agente escolher quando a tarefa pedir</span>
        </dd>
      </dl>

      <div className="mt-6 flex items-center gap-2">
        <h3 className="flex-1 text-[15px] font-semibold tracking-[-0.3px]">Instruções</h3>
        {skill.instalada && !confirmando && (
          <>
            <button type="button" onClick={onEditar} className={`${botao} h-8 px-3 text-muted-foreground hover:bg-surface-hover hover:text-foreground`}>
              <Pencil size={14} aria-hidden /> Editar
            </button>
            <button type="button" onClick={() => setConfirmando(true)} className={`${botao} h-8 px-3 text-muted-foreground hover:bg-surface-hover hover:text-foreground`}>
              <Trash2 size={14} aria-hidden /> Remover
            </button>
          </>
        )}
        {confirmando && (
          <>
            <span className="text-[13px] text-muted-foreground">{skill.doCatalogo ? 'Suas edições se perdem.' : 'Não dá para desfazer.'}</span>
            <button type="button" onClick={() => setConfirmando(false)} className={`${botao} h-8 px-3 hover:bg-surface-hover`}>
              Cancelar
            </button>
            <button type="button" disabled={ocupada} onClick={onRemover} className={`${botao} h-8 bg-red-500/15 px-3 text-red-400 hover:bg-red-500/25`}>
              Remover
            </button>
          </>
        )}
      </div>
      <div className="mt-2 rounded-2xl border border-hairline p-5 text-[14px] leading-relaxed [&_h2]:mb-1 [&_h2]:mt-4 [&_h2]:font-semibold">
        <Markdown texto={skill.conteudo} />
      </div>
    </article>
  )
}
