import { useEffect, useState } from 'react'
import { Check, ChevronRight } from 'lucide-react'
import { cn } from '../lib/utils'
import { PACOTES, partesDe, type Pacote } from '../pets/pacotes'
import { skillsDb, type Skill } from '../pets/skills'
import { PackDrawer } from './pack-drawer'
import { SkillIcon } from './skill-icon'

interface Props {
  /** Slugs das peças; `null` usa todas as instaladas. */
  valor: string[] | null
  onMudar: (valor: string[] | null) => void
}

const OPCAO = 'h-7 rounded-full px-3 text-xs outline-none transition-colors focus-visible:ring-2 focus-visible:ring-unread/60'

/** Monta o agente como um lego: cada skill é uma peça que liga e desliga. */
export function SkillPicker({ valor, onMudar }: Props): React.JSX.Element {
  const [skills, setSkills] = useState<Skill[] | null>(null)
  const [erro, setErro] = useState<string | null>(null)
  const [gaveta, setGaveta] = useState<Pacote | null>(null)

  useEffect(() => {
    skillsDb.listar().then(setSkills).catch((e) => setErro(String(e)))
  }, [])

  const instaladas = (skills ?? []).filter((s) => s.instalada)
  const noPacote = new Set(PACOTES.flatMap((p) => partesDe(p, skills ?? []).map((s) => s.slug)))
  const avulsas = (skills ?? []).filter((s) => !noPacote.has(s.slug))
  const categorias = [...new Set(avulsas.map((s) => s.categoria))].sort((a, b) => a.localeCompare(b, 'pt-BR'))
  // Peça criada em outro PC ou já removida: aparece para poder ser tirada.
  const ausentes = skills && valor ? valor.filter((v) => !skills.some((s) => s.slug === v)) : []
  const alternar = (slug: string): void => {
    if (valor) onMudar(valor.includes(slug) ? valor.filter((v) => v !== slug) : [...valor, slug])
  }

  return (
    <div className="space-y-3">
      <div role="radiogroup" aria-label="Quais peças o agente usa" className="inline-flex rounded-full border border-hairline p-0.5">
        <button type="button" role="radio" aria-checked={valor === null} onClick={() => onMudar(null)} className={cn(OPCAO, valor === null ? 'bg-surface-selected' : 'text-muted-foreground hover:text-foreground')}>
          Todas as instaladas
        </button>
        <button
          type="button"
          role="radio"
          aria-checked={valor !== null}
          disabled={!skills}
          onClick={() => valor === null && onMudar(instaladas.map((s) => s.slug))}
          className={cn(OPCAO, valor !== null ? 'bg-surface-selected' : 'text-muted-foreground hover:text-foreground')}
        >
          Escolher{valor && <span className="ml-1.5 tabular-nums text-muted-foreground">{valor.length}</span>}
        </button>
      </div>
      {erro && <p role="alert" className="text-xs text-red-500">{erro}</p>}
      {valor === null && skills && (
        <p className="text-xs text-muted-foreground">
          {instaladas.length === 0 ? 'Nenhuma skill instalada ainda.' : `Hoje: ${instaladas.map((s) => s.nome).join(', ')}.`}
        </p>
      )}
      {valor !== null &&
        skills &&
        PACOTES.map((p) => {
          const partes = partesDe(p, skills)
          const ligadas = partes.filter((s) => valor.includes(s.slug))
          return (
            <div key={p.categoria}>
              <button
                type="button"
                aria-haspopup="dialog"
                onClick={() => setGaveta(p)}
                className={cn(
                  'flex w-full items-center gap-3 rounded-xl border p-2.5 text-left outline-none transition-colors hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60',
                  ligadas.length > 0 ? 'border-foreground/25 bg-surface-selected' : 'border-hairline'
                )}
              >
                <SkillIcon slug={p.categoria} categoria={p.categoria} />
                <span className="min-w-0 flex-1">
                  <span className="block text-[14px] font-semibold tracking-[-0.224px]">{p.categoria}</span>
                  <span className="block truncate text-xs text-muted-foreground">
                    {ligadas.length === 0 ? 'Desligada' : ligadas.length === partes.length ? `Completa, ${partes.length} partes` : `${ligadas.length} de ${partes.length}: ${ligadas.map((s) => s.nome).join(', ')}`}
                  </span>
                </span>
                <ChevronRight size={16} aria-hidden className="shrink-0 text-muted-foreground" />
              </button>
              <PackDrawer
                pacote={p}
                skills={skills}
                aberto={gaveta === p}
                onFechar={() => setGaveta(null)}
                ligadas={ligadas.map((s) => s.slug)}
                onAplicar={(l) => onMudar([...valor.filter((v) => !partes.some((s) => s.slug === v)), ...l])}
                rotulo={(_e, _s, total) => (total === 0 ? 'Desligar' : total === partes.length ? 'Usar completa' : `Usar ${total} ${total === 1 ? 'parte' : 'partes'}`)}
              />
            </div>
          )
        })}
      {valor !== null &&
        categorias.map((c) => (
          <div key={c} role="group" aria-label={c}>
            <p className="mb-1.5 text-xs text-muted-foreground">{c}</p>
            <div className="flex flex-wrap gap-1.5">
              {avulsas
                .filter((s) => s.categoria === c)
                .map((s) => {
                  const ligada = valor.includes(s.slug)
                  return (
                    <button
                      key={s.slug}
                      type="button"
                      aria-pressed={ligada}
                      title={s.descricao}
                      onClick={() => alternar(s.slug)}
                      className={cn(
                        'inline-flex items-center gap-2 rounded-xl border py-1 pl-1 pr-2.5 text-[13px] outline-none transition-colors focus-visible:ring-2 focus-visible:ring-unread/60',
                        ligada ? 'border-foreground/25 bg-surface-selected' : 'border-hairline text-muted-foreground hover:bg-surface-hover hover:text-foreground'
                      )}
                    >
                      <SkillIcon slug={s.slug} categoria={s.categoria} tamanho="mini" />
                      {s.nome}
                      {ligada && <Check size={13} aria-hidden />}
                    </button>
                  )
                })}
            </div>
          </div>
        ))}
      {ausentes.length > 0 && (
        <div role="group" aria-label="Não estão neste computador">
          <p className="mb-1.5 text-xs text-muted-foreground">Não estão neste computador</p>
          <div className="flex flex-wrap gap-1.5">
            {ausentes.map((slug) => (
              <button key={slug} type="button" onClick={() => alternar(slug)} className="rounded-xl border border-dashed border-hairline px-2.5 py-1.5 text-[13px] text-muted-foreground outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60">
                Tirar {slug}
              </button>
            ))}
          </div>
        </div>
      )}
    </div>
  )
}
