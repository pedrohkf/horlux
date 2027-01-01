import { useEffect, useMemo, useRef, useState } from 'react'
import { Check, ChevronLeft, ChevronRight, Plus } from 'lucide-react'
import { combina, semAcento, termosDe } from '../lib/busca'
import { cn } from '../lib/utils'
import { PACOTES, partesDe, type Pacote } from '../pets/pacotes'
import { skillsDb, type Skill } from '../pets/skills'
import type { Pet } from '../pets/types'
import { IconButton } from './icon-button'
import { IconeLupa } from './icons'
import { PackDrawer } from './pack-drawer'
import { SkillDetail } from './skill-detail'
import { SkillEditor } from './skill-editor'
import { SkillIcon } from './skill-icon'

const FILTRO = 'rounded-full border px-3 py-1 text-[13px] outline-none transition-colors focus-visible:ring-2 focus-visible:ring-unread/60'

function Cartao({ skill, ocupada, onAbrir, onInstalar }: { skill: Skill; ocupada: boolean; onAbrir: () => void; onInstalar?: () => void }): React.JSX.Element {
  return (
    <li className="relative flex gap-3 rounded-2xl border border-hairline bg-surface p-4 transition-colors duration-200 focus-within:border-foreground/25 hover:bg-surface-hover">
      <SkillIcon slug={skill.slug} categoria={skill.categoria} />
      <div className="min-w-0 flex-1">
        {/* O botão cobre o cartão inteiro; o de instalar fica por cima. */}
        <button type="button" onClick={onAbrir} className="block max-w-full truncate text-left text-[14px] font-semibold tracking-[-0.224px] outline-none after:absolute after:inset-0 after:rounded-2xl focus-visible:after:ring-2 focus-visible:after:ring-unread/60">
          {skill.nome}
        </button>
        <p className="mt-0.5 line-clamp-3 text-[13px] leading-snug text-muted-foreground">{skill.descricao}</p>
      </div>
      {onInstalar &&
        (skill.instalada ? (
          <span className="flex h-7 shrink-0 items-center gap-1 text-xs text-emerald-400">
            <Check size={14} aria-hidden /> Instalada
          </span>
        ) : (
          <button
            type="button"
            disabled={ocupada}
            aria-label={`Instalar ${skill.nome}`}
            onClick={onInstalar}
            className="relative z-10 h-7 shrink-0 rounded-full bg-surface-selected px-3 text-xs font-medium outline-none transition hover:bg-foreground hover:text-background focus-visible:ring-2 focus-visible:ring-unread/60 active:scale-95 disabled:opacity-50"
          >
            Instalar
          </button>
        ))}
    </li>
  )
}

/** Skills instaladas e o marketplace. */
export function SkillsView({ pets, onUsar }: { pets: Pet[]; onUsar: (petId: string, slug: string) => void }): React.JSX.Element {
  const [skills, setSkills] = useState<Skill[] | null>(null)
  const [aba, setAba] = useState<'minhas' | 'marketplace'>('marketplace')
  const [categoria, setCategoria] = useState<string | null>(null)
  const [busca, setBusca] = useState('')
  const [abertaSlug, setAberta] = useState<string | null>(null)
  const [editor, setEditor] = useState<{ aberto: boolean; skill?: Skill }>({ aberto: false })
  const [gaveta, setGaveta] = useState<Pacote | null>(null)
  const [ocupada, setOcupada] = useState(false)
  const [erro, setErro] = useState<string | null>(null)
  const campoBusca = useRef<HTMLInputElement>(null)

  useEffect(() => {
    skillsDb
      .listar()
      .then((l) => {
        setSkills(l)
        if (l.some((s) => s.instalada)) setAba('minhas')
      })
      .catch((e) => setErro(String(e)))
  }, [])

  // "/" leva à busca, menos quando a pessoa já está escrevendo.
  useEffect(() => {
    const aoTeclar = (e: KeyboardEvent): void => {
      if (e.key !== '/' || (e.target as HTMLElement).closest('input, textarea, [role=dialog]') || !campoBusca.current) return
      e.preventDefault()
      campoBusca.current.focus()
    }
    window.addEventListener('keydown', aoTeclar)
    return () => window.removeEventListener('keydown', aoTeclar)
  }, [])

  const rodar = async (acao: () => Promise<unknown>): Promise<void> => {
    setOcupada(true)
    setErro(null)
    try {
      await acao()
    } catch (e) {
      setErro(String(e))
    } finally {
      // Também depois de uma falha: num pacote, parte pode já ter sido instalada.
      await skillsDb.listar().then(setSkills, (e) => setErro(String(e)))
      setOcupada(false)
    }
  }

  const daAba = useMemo(() => (skills ?? []).filter((s) => (aba === 'minhas' ? s.instalada : s.doCatalogo)), [skills, aba])
  const categorias = useMemo(() => [...new Set(daAba.map((s) => s.categoria))].sort((a, b) => a.localeCompare(b, 'pt-BR')), [daAba])
  const todasCategorias = useMemo(() => [...new Set((skills ?? []).map((s) => s.categoria))], [skills])
  const categoriaValida = categoria && categorias.includes(categoria) ? categoria : null
  const termos = termosDe(busca)
  const visiveis = daAba.filter((s) => (!categoriaValida || s.categoria === categoriaValida) && combina(semAcento(`${s.nome} ${s.descricao} ${s.categoria}`), termos))
  const vitrine = aba === 'marketplace' && termos.length === 0 && !categoriaValida
  // Na vitrine, um pacote é um cartão só; buscando ou filtrando, aparecem as partes.
  const avulsas = vitrine ? visiveis.filter((s) => !PACOTES.some((p) => p.categoria === s.categoria)) : visiveis
  const grupos = categorias.map((c) => [c, avulsas.filter((s) => s.categoria === c)] as [string, Skill[]]).filter(([, l]) => l.length > 0)
  const aberta = skills?.find((s) => s.slug === abertaSlug)
  const nInstaladas = (skills ?? []).filter((s) => s.instalada).length

  return (
    <section aria-label="Skills" className="flex h-full min-h-0 flex-col">
      {/* O espaço à direita é do botão de referências. */}
      <header className="flex h-14 shrink-0 items-center gap-2 pl-6 pr-14">
        {aberta && (
          <IconButton label="Voltar às skills" onClick={() => setAberta(null)} className="-ml-2">
            <ChevronLeft size={18} />
          </IconButton>
        )}
        <h1 className="flex-1 text-[17px] font-semibold tracking-[-0.374px]">Skills</h1>
        <button type="button" onClick={() => setEditor({ aberto: true })} className="inline-flex h-8 items-center gap-1.5 rounded-full bg-foreground px-3.5 text-[13px] font-medium text-background outline-none transition focus-visible:ring-2 focus-visible:ring-unread/60 active:scale-95">
          <Plus size={15} aria-hidden /> Criar skill
        </button>
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto px-6 pb-10 pt-2">
        {erro && <p role="alert" className="mx-auto mb-3 max-w-5xl text-[13px] text-red-500">{erro}</p>}
        {aberta ? (
          <SkillDetail
            key={aberta.slug}
            skill={aberta}
            pets={pets.filter((p) => p.skills === null || p.skills.includes(aberta.slug))}
            ocupada={ocupada}
            onInstalar={() => void rodar(() => skillsDb.instalar(aberta.slug))}
            onEditar={() => setEditor({ aberto: true, skill: aberta })}
            onRemover={() => void rodar(() => skillsDb.remover(aberta.slug)).then(() => setAberta(null))}
            onUsar={(petId) => onUsar(petId, aberta.slug)}
          />
        ) : (
          <div className="mx-auto max-w-5xl">
            <p className="max-w-xl text-[14px] leading-relaxed text-muted-foreground">Instruções prontas que os agentes seguem quando a tarefa pede. Instale para todos ou monte cada agente com as peças dele.</p>
            <div className="mt-5 flex flex-wrap items-center gap-3">
              <div role="tablist" aria-label="Seções de skills" className="flex rounded-full border border-hairline bg-surface p-0.5">
                {(
                  [
                    ['minhas', 'Minhas', nInstaladas],
                    ['marketplace', 'Marketplace', null]
                  ] as const
                ).map(([id, rotulo, n]) => (
                  <button
                    key={id}
                    type="button"
                    role="tab"
                    aria-selected={aba === id}
                    onClick={() => setAba(id)}
                    className={cn('h-8 rounded-full px-4 text-[13px] outline-none transition-colors focus-visible:ring-2 focus-visible:ring-unread/60', aba === id ? 'bg-surface-selected' : 'text-muted-foreground hover:text-foreground')}
                  >
                    {rotulo}
                    {n !== null && <span className="ml-1.5 tabular-nums text-muted-foreground">{n}</span>}
                  </button>
                ))}
              </div>
              <label className="ml-auto flex h-9 w-64 max-w-full items-center gap-2 rounded-full border border-hairline bg-surface px-3 text-muted-foreground focus-within:border-foreground/25">
                <IconeLupa width={15} height={15} />
                <input ref={campoBusca} value={busca} onChange={(e) => setBusca(e.target.value)} placeholder="Buscar skills" aria-label="Buscar skills" className="min-w-0 flex-1 bg-transparent text-[13px] text-foreground outline-none placeholder:text-muted-foreground" />
                <kbd className="font-sans text-xs">/</kbd>
              </label>
            </div>

            {categorias.length > 1 && (
              <div className="mt-4 flex flex-wrap gap-1.5" role="group" aria-label="Categorias">
                {[null, ...categorias].map((c) => (
                  <button
                    key={c ?? 'todas'}
                    type="button"
                    aria-pressed={categoriaValida === c}
                    onClick={() => setCategoria(c)}
                    className={cn(FILTRO, categoriaValida === c ? 'border-foreground/25 bg-surface-selected' : 'border-hairline text-muted-foreground hover:text-foreground')}
                  >
                    {c ?? 'Todas'} <span className="tabular-nums opacity-60">{c ? daAba.filter((s) => s.categoria === c).length : daAba.length}</span>
                  </button>
                ))}
              </div>
            )}

            {vitrine &&
              skills &&
              PACOTES.map((p) => {
                const partes = partesDe(p, skills)
                const n = partes.filter((s) => s.instalada).length
                return (
                  <button
                    key={p.categoria}
                    type="button"
                    aria-haspopup="dialog"
                    disabled={ocupada}
                    onClick={() => setGaveta(p)}
                    className="mt-7 flex w-full items-center gap-4 rounded-2xl border border-hairline bg-surface p-4 text-left outline-none transition-colors hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60 disabled:opacity-50"
                  >
                    <SkillIcon slug={p.categoria} categoria={p.categoria} tamanho="grande" />
                    <span className="min-w-0 flex-1">
                      <span className="block text-[15px] font-semibold tracking-[-0.3px]">{p.categoria}</span>
                      <span className="mt-0.5 block text-[13px] leading-snug text-muted-foreground">{p.descricao}</span>
                    </span>
                    <span className={cn('shrink-0 text-xs tabular-nums', n > 0 ? 'text-emerald-400' : 'text-muted-foreground')}>
                      {n === 0 ? `${partes.length} partes` : n === partes.length ? 'Completa' : `${n} de ${partes.length}`}
                    </span>
                    <ChevronRight size={18} aria-hidden className="shrink-0 text-muted-foreground" />
                  </button>
                )
              })}

            {grupos.map(([nome, lista]) => (
              <section key={nome} aria-label={nome} className="mt-7">
                <h2 className="mb-2.5 text-[15px] font-semibold tracking-[-0.3px]">{nome}</h2>
                <ul className="grid grid-cols-[repeat(auto-fill,minmax(min(300px,100%),1fr))] gap-3">
                  {lista.map((s) => (
                    <Cartao key={s.slug} skill={s} ocupada={ocupada} onAbrir={() => setAberta(s.slug)} onInstalar={aba === 'marketplace' ? () => void rodar(() => skillsDb.instalar(s.slug)) : undefined} />
                  ))}
                </ul>
              </section>
            ))}

            {skills && grupos.length === 0 && !vitrine && (
              <div className="mt-8 rounded-2xl border border-dashed border-hairline px-6 py-14 text-center">
                <p className="text-[14px] font-medium">{daAba.length === 0 ? 'Nenhuma skill instalada' : 'Nada encontrado'}</p>
                <p className="mt-1 text-[13px] text-muted-foreground">{daAba.length === 0 ? 'Escolha uma no marketplace ou crie a sua.' : 'Tente outra palavra ou categoria.'}</p>
                <button
                  type="button"
                  onClick={() => (daAba.length === 0 ? setAba('marketplace') : (setBusca(''), setCategoria(null)))}
                  className="mt-4 h-8 rounded-full bg-surface-selected px-4 text-[13px] outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60"
                >
                  {daAba.length === 0 ? 'Abrir marketplace' : 'Limpar filtros'}
                </button>
              </div>
            )}
          </div>
        )}
      </div>

      {PACOTES.map((p) => {
        const instaladas = partesDe(p, skills ?? []).filter((s) => s.instalada).map((s) => s.slug)
        return (
          <PackDrawer
            key={p.categoria}
            pacote={p}
            skills={skills ?? []}
            aberto={gaveta === p}
            onFechar={() => setGaveta(null)}
            ligadas={instaladas}
            onAplicar={(l) =>
              void rodar(async () => {
                for (const s of l.filter((x) => !instaladas.includes(x))) await skillsDb.instalar(s)
                for (const s of instaladas.filter((x) => !l.includes(x))) await skillsDb.remover(s)
              })
            }
            rotulo={(entram, saem) => (entram && saem ? `Instalar ${entram} e remover ${saem}` : saem ? `Remover ${saem}` : entram ? `Instalar ${entram}` : 'Nada mudou')}
            avisoAoTirar="Se você editou alguma parte que vai sair, a edição se perde."
            onLer={(slug) => {
              setGaveta(null)
              setAberta(slug)
            }}
          />
        )
      })}

      <SkillEditor
        aberto={editor.aberto}
        skill={editor.skill}
        categorias={todasCategorias}
        onFechar={() => setEditor((e) => ({ ...e, aberto: false }))}
        onSalva={(s) => {
          setAba('minhas')
          setAberta(s.slug)
          void rodar(async () => {})
        }}
      />
    </section>
  )
}
