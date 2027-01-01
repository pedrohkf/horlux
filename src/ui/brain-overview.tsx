import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { tipoDe } from '../lib/desenho-grafo'
import type { BrainOverviewData } from '../shared/types'

const SEMANAS = 26
const MAX_PROJETOS = 8
const dataLonga = new Intl.DateTimeFormat('pt-BR', { day: 'numeric', month: 'long', year: 'numeric' })
const mesCurto = new Intl.DateTimeFormat('pt-BR', { month: 'short' })
const notas = (n: number): string => (n === 1 ? '1 nota' : `${n} notas`)
const chaveDoDia = (d: Date): string => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`

/** Colunas de domingo a sábado; a última é a semana de hoje. */
function semanas(hoje = new Date()): Date[][] {
  return Array.from({ length: SEMANAS }, (_, s) =>
    Array.from({ length: 7 }, (_, d) => new Date(hoje.getFullYear(), hoje.getMonth(), hoje.getDate() - hoje.getDay() - (SEMANAS - 1 - s) * 7 + d))
  )
}

function Numero({ rotulo, valor, nota, onClick }: { rotulo: string; valor: string; nota: string; onClick?: () => void }): React.JSX.Element {
  const Tag = onClick ? 'button' : 'div'
  return (
    <Tag onClick={onClick} className={`rounded-2xl border border-hairline bg-surface p-4 text-left outline-none ${onClick ? 'transition-colors hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60' : ''}`}>
      <span className="block text-[13px] text-muted-foreground">{rotulo}</span>
      <span className="mt-1 block text-[26px] font-semibold leading-tight tracking-[-0.6px]">{valor}</span>
      <span className="mt-1 block text-xs text-muted-foreground">{nota}</span>
    </Tag>
  )
}

function Barras({ itens }: { itens: { nome: string; n: number; cor?: string }[] }): React.JSX.Element {
  const max = Math.max(...itens.map((i) => i.n), 1)
  return (
    <ul className="mt-4 space-y-2.5">
      {itens.map((i) => (
        <li key={i.nome} className="grid grid-cols-[minmax(0,9rem)_1fr_2.5rem] items-center gap-3 text-[13px]">
          <span className="truncate" title={i.nome}>{i.nome}</span>
          <span aria-hidden className="h-2">
            <span className="block h-full min-w-1 rounded-r-[4px]" style={{ width: `${(i.n / max) * 100}%`, backgroundColor: i.cor ?? 'var(--unread)' }} />
          </span>
          <span className="text-right tabular-nums text-muted-foreground">{i.n}</span>
        </li>
      ))}
    </ul>
  )
}

/** Aba "Visão geral" do cérebro: quanto há, de que tipo e quando cresceu. */
export function BrainOverview({ onRevisar }: { onRevisar: () => void }): React.JSX.Element {
  const [dados, setDados] = useState<BrainOverviewData | null>(null)
  const [erro, setErro] = useState<string | null>(null)
  const [dia, setDia] = useState<Date | null>(null)

  useEffect(() => {
    invoke<BrainOverviewData>('brain_overview')
      .then(setDados)
      .catch((e) => setErro(String(e)))
  }, [])

  if (erro) return <p role="alert" className="px-6 pt-16 text-sm text-destructive">Erro: {erro}</p>
  if (!dados) return <p role="status" className="px-6 pt-16 text-sm text-muted-foreground">Carregando…</p>

  const porDia = new Map(dados.days)
  const colunas = semanas()
  const hoje = new Date()
  const contagens = colunas.flat().map((d) => porDia.get(chaveDoDia(d)) ?? 0)
  const max = Math.max(...contagens, 1)
  const total = contagens.reduce((a, b) => a + b, 0)
  const nivel = (n: number): string => (n === 0 ? 'var(--surface-hover)' : `color-mix(in oklab, var(--unread) ${[35, 55, 78, 100][Math.min(3, Math.ceil((n / max) * 4) - 1)]}%, var(--background))`)
  const projetos = dados.projects.slice(0, MAX_PROJETOS)
  const resto = dados.projects.slice(MAX_PROJETOS).reduce((a, [, n]) => a + n, 0)
  // O banco guarda em UTC, sem o fuso.
  const ultima = dados.lastUpdate ? new Date(`${dados.lastUpdate.replace(' ', 'T')}Z`) : null

  return (
    // O respiro no topo é do cabeçalho, que flutua por cima.
    <div className="h-full overflow-y-auto px-6 pb-10 pt-16">
      <div className="mx-auto max-w-5xl space-y-4">
        <div className="grid grid-cols-[repeat(auto-fit,minmax(170px,1fr))] gap-3">
          <Numero rotulo="Notas ativas" valor={dados.active.toLocaleString('pt-BR')} nota="Valem para os agentes" />
          <Numero rotulo="Para revisar" valor={String(dados.pending)} nota={dados.pending ? 'Abrir a revisão' : 'Nada esperando você'} onClick={dados.pending ? onRevisar : undefined} />
          <Numero rotulo="Projetos" valor={String(dados.projects.length)} nota="Com notas ativas" />
          <Numero rotulo="Última mudança" valor={ultima ? ultima.toLocaleDateString('pt-BR', { day: 'numeric', month: 'short' }) : 'Nenhuma'} nota={ultima ? ultima.toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit' }) : 'O cérebro está vazio'} />
        </div>

        <section aria-label="Quando o cérebro cresceu" className="rounded-2xl border border-hairline bg-surface p-5">
          <h2 className="text-[15px] font-semibold tracking-[-0.3px]">Quando o cérebro cresceu</h2>
          <p className="mt-0.5 text-[13px] text-muted-foreground" aria-live="polite">
            {dia ? `${dataLonga.format(dia)}: ${notas(porDia.get(chaveDoDia(dia)) ?? 0)}` : `${notas(total)} nas últimas ${SEMANAS} semanas`}
          </p>
          <div role="img" aria-label={`${notas(total)} criadas nas últimas ${SEMANAS} semanas`} onMouseLeave={() => setDia(null)} className="mt-4 grid max-w-3xl" style={{ gridTemplateColumns: `repeat(${SEMANAS}, minmax(0, 1fr))` }}>
            {colunas.map((c, i) => (
              <div key={chaveDoDia(c[0])} className="min-w-0">
                <span className="block h-5 whitespace-nowrap text-xs text-muted-foreground">
                  {i < SEMANAS - 1 && i > 0 && c[0].getMonth() !== colunas[i - 1][0].getMonth() ? mesCurto.format(c[0]).replace('.', '') : ''}
                </span>
                {c.map((d) => (
                  // O espaço entre os quadrados também responde ao mouse.
                  <div key={chaveDoDia(d)} className="p-[1.5px]" onMouseEnter={() => setDia(d <= hoje ? d : null)}>
                    <div className="aspect-square rounded-[4px]" style={{ backgroundColor: d <= hoje ? nivel(porDia.get(chaveDoDia(d)) ?? 0) : 'transparent' }} />
                  </div>
                ))}
              </div>
            ))}
          </div>
          <div aria-hidden className="mt-3 flex max-w-3xl items-center justify-end gap-1 text-xs text-muted-foreground">
            Menos
            {[0, 0.25, 0.5, 0.75, 1].map((f) => (
              <span key={f} className="size-3 rounded-[3px]" style={{ backgroundColor: nivel(f * max) }} />
            ))}
            Mais
          </div>
        </section>

        {dados.active > 0 && (
          <div className="grid grid-cols-[repeat(auto-fit,minmax(min(320px,100%),1fr))] gap-4">
            <section aria-label="Notas por tipo" className="rounded-2xl border border-hairline bg-surface p-5">
              <h2 className="text-[15px] font-semibold tracking-[-0.3px]">Do que ele é feito</h2>
              <Barras itens={dados.types.map(([t, n]) => ({ nome: tipoDe(t).nome, n, cor: tipoDe(t).cor }))} />
            </section>
            <section aria-label="Notas por projeto" className="rounded-2xl border border-hairline bg-surface p-5">
              <h2 className="text-[15px] font-semibold tracking-[-0.3px]">Onde ele sabe mais</h2>
              <Barras itens={[...projetos.map(([nome, n]) => ({ nome, n })), ...(resto ? [{ nome: 'Outros projetos', n: resto }] : [])]} />
            </section>
          </div>
        )}
      </div>
    </div>
  )
}
