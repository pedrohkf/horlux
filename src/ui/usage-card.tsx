import { useEffect, useState } from 'react'
import type { JanelaLimite, LimitesPlano } from '../pets/types'
import { cn } from '../lib/utils'
import { Clawd, COR_CLAUDE } from './clawd'

/** "2h 10min", "35min" ou "3d 4h": quanto falta para a janela zerar. */
export function formatarRestante(reiniciaEm: number, agoraMs: number): string {
  const min = Math.max(0, Math.round((reiniciaEm * 1000 - agoraMs) / 60000))
  if (min < 60) return `${min}min`
  const h = Math.floor(min / 60)
  if (h < 24) return `${h}h ${String(min % 60).padStart(2, '0')}min`
  return `${Math.floor(h / 24)}d ${h % 24}h`
}

interface Leitura {
  rotulo: string
  /** De 0 a 1; `null` enquanto nenhum agente respondeu. */
  uso: number | null
  detalhe: string
  cor: string
}

function ler(rotulo: string, janela: JanelaLimite | undefined, cor: string, agora: number): Leitura {
  if (!janela) return { rotulo, uso: null, detalhe: 'Sem leitura ainda', cor }
  // Janela já vencida: o uso zerou desde a última resposta.
  if (janela.reiniciaEm * 1000 <= agora) return { rotulo, uso: 0, detalhe: 'Reiniciou', cor }
  const uso = Math.min(1, Math.max(0, janela.uso))
  return { rotulo, uso, detalhe: `Zera em ${formatarRestante(janela.reiniciaEm, agora)}`, cor: uso >= 0.9 ? '#ff5f57' : uso >= 0.7 ? '#ffc53d' : cor }
}

const porcento = (uso: number | null): string => (uso === null ? '–' : `${Math.round(uso * 100)}%`)

function Anel({ raio, espessura, leitura }: { raio: number; espessura: number; leitura: Leitura }): React.JSX.Element {
  const volta = 2 * Math.PI * raio
  const uso = leitura.uso ?? 0
  return (
    <g fill="none" stroke={leitura.cor} strokeWidth={espessura}>
      <circle cx="50" cy="50" r={raio} strokeOpacity={leitura.uso === null ? 0.1 : 0.18} />
      {uso > 0 && (
        <circle
          cx="50"
          cy="50"
          r={raio}
          strokeLinecap="round"
          strokeDasharray={volta}
          strokeDashoffset={volta * (1 - Math.max(0.015, uso))}
          transform="rotate(-90 50 50)"
          className="transition-[stroke-dashoffset,stroke] duration-700 ease-[var(--ease-spring)] motion-reduce:transition-none"
        />
      )}
    </g>
  )
}

interface Props {
  limites: LimitesPlano
  /** Algum agente está respondendo agora. */
  trabalhando: boolean
  /** Só os anéis, para a barra recolhida. */
  compacto?: boolean
}

/** Uso do plano do Claude: o anel de fora é a janela de 5 horas, o de dentro a de 7 dias. */
export function UsageCard({ limites, trabalhando, compacto }: Props): React.JSX.Element {
  const [agora, setAgora] = useState(Date.now)
  useEffect(() => {
    setAgora(Date.now())
    const t = setInterval(() => setAgora(Date.now()), 30_000)
    return () => clearInterval(t)
  }, [limites])

  const leituras = [ler('5 horas', limites.cincoHoras, COR_CLAUDE, agora), ler('7 dias', limites.seteDias, '#f3d9c8', agora)]
  const cansado = leituras.some((l) => l.uso !== null && l.uso >= 0.9)
  const lado = compacto ? 44 : 76
  const resumo = leituras.map((l) => `${l.rotulo}: ${porcento(l.uso)}. ${l.detalhe}`).join('\n')

  const aneis = (
    <span className="relative flex shrink-0 items-center justify-center" style={{ width: lado, height: lado }}>
      <svg viewBox="0 0 100 100" aria-hidden className="absolute inset-0 size-full">
        <Anel raio={46} espessura={6.5} leitura={leituras[0]} />
        <Anel raio={36.5} espessura={6.5} leitura={leituras[1]} />
      </svg>
      <Clawd tamanho={lado * 0.43} humor={trabalhando ? 'trabalhando' : cansado ? 'cansado' : 'calmo'} />
    </span>
  )

  if (compacto)
    return (
      <div role="img" aria-label={`Uso do Claude. ${resumo}`} title={resumo}>
        {aneis}
      </div>
    )

  return (
    <section aria-label="Uso do Claude" className="flex items-center gap-4 px-3 py-2">
      {aneis}
      <dl className="min-w-0 flex-1 space-y-2">
        {leituras.map((l) => (
          <div key={l.rotulo}>
            <div className="flex items-center gap-2 text-[13px] leading-[18px] tracking-[-0.15px]">
              <span aria-hidden className="size-1.5 rounded-full" style={{ backgroundColor: l.cor, opacity: l.uso === null ? 0.4 : 1 }} />
              <dt className="flex-1 text-foreground/85">{l.rotulo}</dt>
              <dd className={cn('font-[525] tabular-nums', l.uso === null && 'text-muted-foreground')}>{porcento(l.uso)}</dd>
            </div>
            <p className="truncate pl-3.5 text-[11.5px] leading-4 tabular-nums text-muted-foreground">{l.detalhe}</p>
          </div>
        ))}
      </dl>
    </section>
  )
}
