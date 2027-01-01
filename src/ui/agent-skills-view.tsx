import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { Check, ChevronLeft, Plus } from 'lucide-react'
import { agentesDb } from '../pets/agentes-db'
import { agrupar, PACOTES, partesDe } from '../pets/pacotes'
import { skillsDb, type Skill } from '../pets/skills'
import type { Pet } from '../pets/types'
import { cn } from '../lib/utils'
import { Rosto } from './rosto'
import { IconButton } from './icon-button'
import { SkillIcon } from './skill-icon'

interface Props {
  pet: Pet
  onVoltar: () => void
  onAbrirMarket: () => void
  /** Gravou: hora de reler os agentes. */
  onSalvo: () => void
}

/** Altura da área em que as linhas se abrem, entre o agente e as colunas. */
const ABERTURA = 72
const RAIO = 10
const BOTAO = 'h-8 shrink-0 rounded-full px-3.5 text-[13px] outline-none transition-colors focus-visible:ring-2 focus-visible:ring-unread/60'

/** O agente em cima e as peças do marketplace embaixo, com uma linha até cada peça ligada. */
export function AgentSkillsView({ pet, onVoltar, onAbrirMarket, onSalvo }: Props): React.JSX.Element {
  const [skills, setSkills] = useState<Skill[] | null>(null)
  const [pecas, setPecas] = useState<string[] | null>(pet.skills)
  const [foco, setFoco] = useState<Skill | null>(null)
  const [erro, setErro] = useState<string | null>(null)
  const [linhas, setLinhas] = useState<{ slug: string; d: string }[]>([])
  const mapa = useRef<HTMLDivElement>(null)
  const cartao = useRef<HTMLDivElement>(null)
  /** Uma gravação por vez, na ordem dos cliques. */
  const fila = useRef(Promise.resolve())
  const gravado = useRef(pet.skills)

  useEffect(() => {
    skillsDb.listar().then(setSkills).catch((e) => setErro(String(e)))
  }, [])

  const todas = skills ?? []
  // Sem lista própria, o agente usa as instaladas.
  const ligadas = pecas ?? todas.filter((s) => s.instalada).map((s) => s.slug)

  const mudar = (novo: string[] | null): void => {
    setPecas(novo)
    fila.current = fila.current.then(async () => {
      try {
        await agentesDb.definirSkills(pet.id, novo)
        gravado.current = novo
        setErro(null)
        onSalvo()
      } catch (e) {
        setErro(String(e))
        setPecas(gravado.current)
      }
    })
  }
  const alternar = (slug: string): void => mudar(ligadas.includes(slug) ? ligadas.filter((s) => s !== slug) : [...ligadas, slug])

  const doPacote = new Set(PACOTES.flatMap((p) => partesDe(p, todas).map((s) => s.slug)))
  const avulsas = todas.filter((s) => !doPacote.has(s.slug))
  const colunas: [string, Skill[]][] = [...PACOTES.flatMap((p) => agrupar(p, partesDe(p, todas))), ...(avulsas.length > 0 ? [['Avulsas', avulsas] as [string, Skill[]]] : [])]
  const ausentes = skills ? ligadas.filter((l) => !skills.some((s) => s.slug === l)) : []

  // As linhas saem das posições reais na tela, então acompanham a quebra das colunas.
  const chave = ligadas.join()
  useLayoutEffect(() => {
    const area = mapa.current
    if (!area || !cartao.current) return
    const medir = (): void => {
      const o = area.getBoundingClientRect()
      const c = cartao.current!.getBoundingClientRect()
      const [x0, y0] = [c.left + c.width / 2 - o.left, c.bottom - o.top]
      const y1 = y0 + ABERTURA
      setLinhas(
        [...area.querySelectorAll<HTMLElement>('[data-peca][aria-pressed=true]')].map((el) => {
          const r = el.getBoundingClientRect()
          const x = r.left - o.left
          const y = r.top + r.height / 2 - o.top
          const trilho = x - 16
          const meio = (y0 + y1) / 2
          return { slug: el.dataset.peca!, d: `M${x0} ${y0}C${x0} ${meio} ${trilho} ${meio} ${trilho} ${y1}V${y - RAIO}Q${trilho} ${y} ${trilho + RAIO} ${y}H${x}` }
        })
      )
    }
    medir()
    const ro = new ResizeObserver(medir)
    ro.observe(area)
    ro.observe(cartao.current)
    return () => ro.disconnect()
  }, [chave, skills])

  return (
    <section aria-label={`Peças de ${pet.nome}`} className="flex h-full min-h-0 flex-col">
      {/* O espaço à direita é do botão de referências. */}
      <header className="flex h-14 shrink-0 items-center gap-2 pl-4 pr-14">
        <IconButton label="Voltar à conversa" onClick={onVoltar}>
          <ChevronLeft size={18} />
        </IconButton>
        <h1 className="flex-1 truncate text-[17px] font-semibold tracking-[-0.374px]">Peças do agente</h1>
        <button type="button" onClick={onAbrirMarket} className={cn(BOTAO, 'text-muted-foreground hover:bg-surface-hover hover:text-foreground')}>
          Abrir marketplace
        </button>
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto px-6 pb-10 pt-3">
        <div ref={mapa} className="relative mx-auto max-w-5xl">
          <svg aria-hidden className="pointer-events-none absolute inset-0 size-full overflow-visible" fill="none">
            {linhas.map((l) => (
              <path key={l.slug} d={l.d} pathLength={1} stroke={pet.cor} strokeWidth={foco?.slug === l.slug ? 2.5 : 1.5} strokeOpacity={foco && foco.slug !== l.slug ? 0.3 : 0.75} className="linha-peca" />
            ))}
          </svg>

          <div ref={cartao} className="relative mx-auto w-full max-w-md rounded-3xl border bg-popover p-5 text-center" style={{ borderColor: `color-mix(in oklab, ${pet.cor} 45%, transparent)` }}>
            <Rosto pet={pet} tamanho={64} className="mx-auto" />
            <h2 className="mt-2 text-[20px] font-semibold tracking-[-0.45px]">{pet.nome}</h2>
            <p className="text-[13px] text-muted-foreground">
              {pecas === null ? 'Usa todas as instaladas' : `${ligadas.length} ${ligadas.length === 1 ? 'peça ligada' : 'peças ligadas'}`} · {pet.projeto}
            </p>
            {/* Altura fixa: passar o mouse não pode empurrar as peças. */}
            <p className="mt-3 line-clamp-2 h-9 text-[13px] leading-[18px] text-muted-foreground">{foco ? foco.descricao : 'Clique numa peça para ligar ou desligar. Vale a partir da próxima mensagem.'}</p>
            <div className="mt-3 flex flex-wrap justify-center gap-1.5">
              {skills &&
                PACOTES.map((p) => {
                  const partes = partesDe(p, skills).map((s) => s.slug)
                  const completa = partes.every((s) => ligadas.includes(s))
                  const resto = ligadas.filter((s) => !partes.includes(s))
                  return (
                    <button key={p.categoria} type="button" onClick={() => mudar(completa ? resto : [...resto, ...partes])} className={cn(BOTAO, 'bg-surface-selected hover:bg-surface-hover')}>
                      {completa ? `Desligar ${p.categoria}` : `${p.categoria} completa`}
                    </button>
                  )
                })}
              {pecas !== null && (
                <button type="button" onClick={() => mudar(null)} className={cn(BOTAO, 'text-muted-foreground hover:bg-surface-hover hover:text-foreground')}>
                  Usar todas as instaladas
                </button>
              )}
            </div>
            {erro && <p role="alert" className="mt-3 text-xs text-red-500">{erro}</p>}
          </div>

          <div style={{ paddingTop: ABERTURA }} className="grid grid-cols-[repeat(auto-fit,minmax(172px,1fr))] gap-x-4 gap-y-8">
            {colunas.map(([nome, lista]) => (
              <section key={nome} aria-label={nome} className="pl-6">
                <h3 className="mb-2 text-xs text-muted-foreground">{nome}</h3>
                <ul className="space-y-2">
                  {lista.map((s) => {
                    const ligada = ligadas.includes(s.slug)
                    return (
                      <li key={s.slug}>
                        <button
                          type="button"
                          data-peca={s.slug}
                          aria-pressed={ligada}
                          aria-description={s.descricao}
                          onClick={() => alternar(s.slug)}
                          onMouseEnter={() => setFoco(s)}
                          onMouseLeave={() => setFoco(null)}
                          onFocus={() => setFoco(s)}
                          onBlur={() => setFoco(null)}
                          style={ligada ? { borderColor: `color-mix(in oklab, ${pet.cor} 60%, transparent)` } : undefined}
                          className={cn(
                            'group flex w-full items-center gap-2 rounded-xl border p-1.5 pr-2.5 text-left text-[13px] outline-none transition-colors focus-visible:ring-2 focus-visible:ring-unread/60',
                            ligada ? 'bg-surface-selected' : 'border-dashed border-hairline text-muted-foreground hover:bg-surface-hover hover:text-foreground'
                          )}
                        >
                          <SkillIcon slug={s.slug} categoria={s.categoria} tamanho="mini" />
                          <span className="min-w-0 flex-1 leading-tight">{s.nome}</span>
                          {ligada ? <Check size={14} aria-hidden style={{ color: pet.cor }} /> : <Plus size={14} aria-hidden className="opacity-50 group-hover:opacity-100" />}
                        </button>
                      </li>
                    )
                  })}
                </ul>
              </section>
            ))}
          </div>

          {ausentes.length > 0 && (
            <div role="group" aria-label="Não estão neste computador" className="mt-8 flex flex-wrap items-center gap-2 pl-6 text-[13px] text-muted-foreground">
              Não estão neste computador:
              {ausentes.map((slug) => (
                <button key={slug} type="button" onClick={() => alternar(slug)} className="rounded-xl border border-dashed border-hairline px-2.5 py-1 outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60">
                  Tirar {slug}
                </button>
              ))}
            </div>
          )}
        </div>
      </div>
    </section>
  )
}
