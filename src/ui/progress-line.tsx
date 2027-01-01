import { useEffect, useState } from 'react'
import type { Progresso } from '../pets/types'

/** 75 → "1m 15s", como o contador do CLI. */
export function formatarTempo(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000))
  return s < 60 ? `${s}s` : `${Math.floor(s / 60)}m ${String(s % 60).padStart(2, '0')}s`
}

/** 1234 → "1,2k". */
export function formatarTokens(n: number): string {
  if (n < 1000) return String(n)
  const k = n / 1000
  return `${k < 10 ? k.toFixed(1).replace('.', ',') : Math.round(k)}k`
}

/** "12s · ↓ 1,2k tokens" enquanto o agente trabalha. O relógio anda por conta própria. */
export function ProgressLine({ progresso }: { progresso: Progresso }): React.JSX.Element {
  const [agora, setAgora] = useState(() => Date.now())
  useEffect(() => {
    const t = setInterval(() => setAgora(Date.now()), 1000)
    return () => clearInterval(t)
  }, [])

  return (
    <p
      role="status"
      aria-label={`Trabalhando há ${formatarTempo(agora - progresso.inicio)}, ${progresso.saida} tokens gerados`}
      className="shrink-0 px-6 pb-1 pt-1 text-xs tabular-nums tracking-[-0.12px] text-muted-foreground"
    >
      <span aria-hidden>
        {formatarTempo(agora - progresso.inicio)} · ↓ {formatarTokens(progresso.saida)} tokens
      </span>
    </p>
  )
}
