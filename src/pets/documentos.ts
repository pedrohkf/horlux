import { useCallback, useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'

/** O que o cliente disse. O texto fica no Rust, só neste PC. */
export interface Cru {
  id: number
  title: string
  chars: number
  createdAt: string
  /** O Analista já tirou as regras dele. */
  readAt: string | null
  facts: number
}

export interface Regra {
  id: number
  code: string
  kind: 'RN' | 'RF' | 'RNF' | 'FORA'
  text: string
  version: number
  status: 'DRAFT' | 'APPROVED'
  /** Nenhum trecho do cliente a sustenta. */
  assumed: boolean
  /** O texto aprovado que este rascunho quer trocar. */
  before: string | null
  quotes: string[]
  tasks: { id: number; title: string; status: string; outdated: boolean }[]
}

export interface Pergunta {
  id: number
  workItemId: number | null
  asker: string
  text: string
  status: 'OPEN' | 'CLIENT' | 'ANSWERED'
  answer: string
  answeredBy: string | null
}

export interface Documento {
  id: number
  kind: string
  body: string
  version: number
  status: 'DRAFT' | 'APPROVED'
}

export interface Painel {
  raw: Cru[]
  rules: Regra[]
  questions: Pergunta[]
  docs: Documento[]
}

/** O plano e o visual valem assim que são gravados (`SEM_APROVACAO`, em brain/documentos.rs). */
export const pedeAprovacao = (d: Documento): boolean => d.status === 'DRAFT' && d.kind !== 'plano' && d.kind !== 'visual'

/** Quantas coisas esperam a pessoa. */
export function esperandoVoce(p: Painel | null): number {
  if (!p) return 0
  return p.rules.filter((r) => r.status === 'DRAFT').length + p.questions.filter((q) => q.status === 'CLIENT').length + p.docs.filter(pedeAprovacao).length
}

/** Os documentos do projeto, relidos sempre que `sinal` muda. */
export function usePainel(projeto: string | null, sinal: string): { painel: Painel | null; erro: string | null; recarregar: () => void } {
  const [painel, setPainel] = useState<Painel | null>(null)
  const [erro, setErro] = useState<string | null>(null)
  const [vez, setVez] = useState(0)
  useEffect(() => {
    if (!projeto) return
    let vale = true
    invoke<Painel>('docs_painel', { project: projeto })
      .then((p) => {
        if (!vale) return
        setPainel(p)
        setErro(null)
      })
      .catch((e) => vale && setErro(String(e)))
    return () => {
      vale = false
    }
  }, [projeto, sinal, vez])
  return { painel, erro, recarregar: useCallback(() => setVez((v) => v + 1), []) }
}
