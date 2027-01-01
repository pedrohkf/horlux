import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { openUrl } from '@tauri-apps/plugin-opener'
import { ExternalLink, FileText, Waypoints, X } from 'lucide-react'
import { STATUS, tipoDe } from '../lib/desenho-grafo'
import type { GraphNode, Memory, Pointer } from '../shared/types'
import type { Pet } from '../pets/types'
import { Dot } from '../ui/dot'
import { IconButton } from '../ui/icon-button'
import { Markdown } from '../ui/markdown'

const RESULTADO = { SUPPORTS: 'sustenta', CONTRADICTS: 'contradiz', INCONCLUSIVE: 'inconclusiva' } as const
const ESTADO = { igual: 'igual ao dia do relatório', mudou: 'mudou depois do relatório', sumiu: 'não existe mais' } as const
const dia = new Intl.DateTimeFormat('pt-BR', { day: 'numeric', month: 'short', year: 'numeric' })

/** O banco grava em UTC, como "2026-12-20 10:00:00". */
function data(texto: string): string {
  const d = new Date(/^\d{4}-\d\d-\d\d \d\d:\d\d:\d\d$/.test(texto) ? `${texto.replace(' ', 'T')}Z` : texto)
  return Number.isNaN(d.getTime()) ? texto : dia.format(d)
}

function Dado({ nome, children }: { nome: string; children: React.ReactNode }): React.JSX.Element {
  return (
    <div className="flex items-baseline justify-between gap-4 py-1.5">
      <dt className="shrink-0 text-muted-foreground">{nome}</dt>
      <dd className="min-w-0 truncate text-right">{children}</dd>
    </div>
  )
}

const Titulo = ({ children }: { children: string }): React.JSX.Element => (
  <h3 className="mb-1.5 mt-5 text-xs font-semibold text-muted-foreground">{children}</h3>
)

interface Props {
  nota: Memory
  pet?: Pet
  /** Notas ligadas a esta: por substituição ou por citarem o mesmo arquivo. */
  relacionadas: GraphNode[]
  onAbrir: (id: string) => void
  /** Realça no grafo a nota sob o mouse na lista. */
  onRealcar: (id: string | null) => void
  /** Deixa no grafo só esta nota e as ligadas a ela. Sem valor: já está assim. */
  onIsolar?: () => void
  onFechar: () => void
}

/** A nota aberta, num cartão de vidro por cima do grafo. */
export function BrainNote({ nota, pet, relacionadas, onAbrir, onRealcar, onIsolar, onFechar }: Props): React.JSX.Element {
  const tipo = tipoDe(nota.type)
  const [ponteiros, setPonteiros] = useState<Pointer[]>([])
  const ferramenta = nota.scope === 'ferramenta'
  const relatorio = nota.scope === 'entrega' || ferramenta
  const [esquecer, setEsquecer] = useState<'nao' | 'confirmar' | string>('nao')
  useEffect(() => {
    let vale = true
    setPonteiros([])
    setEsquecer('nao')
    if (relatorio) {
      invoke<Pointer[]>('brain_pointers', { id: nota.id })
        .then((p) => vale && setPonteiros(p))
        .catch(() => {})
    }
    return () => {
      vale = false
    }
  }, [nota.id, relatorio])
  // Com os ponteiros lidos agora, a lista de arquivos crua seria repetição.
  const evidencias = ponteiros.length > 0 ? nota.evidence.filter((e) => !e.sourcePath) : nota.evidence
  return (
    <aside
      aria-label={`Nota: ${nota.title}`}
      className="vidro pointer-events-auto flex min-h-0 w-full flex-col overflow-hidden rounded-[18px] animate-in fade-in slide-in-from-right-4 duration-300 ease-[var(--ease-spring)] motion-reduce:animate-none"
    >
      <div className="flex shrink-0 items-center gap-2 pl-5 pr-2 pt-2 text-xs tracking-[-0.12px]">
        <span aria-hidden className="size-2 rounded-full" style={{ background: tipo.cor }} />
        <span>{tipo.nome}</span>
        {nota.status !== 'ACTIVE' && <span className="rounded-full bg-surface-selected px-2 py-0.5">{STATUS[nota.status] ?? nota.status}</span>}
        {onIsolar && (
          <IconButton label="Ver só as vizinhas" onClick={onIsolar} className="ml-auto">
            <Waypoints size={16} />
          </IconButton>
        )}
        <IconButton label="Fechar nota" onClick={onFechar} className={onIsolar ? undefined : 'ml-auto'}>
          <X size={16} />
        </IconButton>
      </div>

      <div key={nota.id} className="min-h-0 flex-1 overflow-y-auto px-5 pb-5 [scrollbar-color:var(--surface-selected)_transparent] [scrollbar-width:thin]">
        <h2 className="mt-1 break-words text-[17px] font-semibold leading-[1.24] tracking-[-0.374px]">{nota.title}</h2>
        <div className="mt-3 break-words text-[14px] [&_p]:whitespace-pre-wrap leading-[1.47] tracking-[-0.224px]">
          <Markdown texto={nota.content} />
        </div>

        {relacionadas.length > 0 && (
          <>
            <Titulo>Notas ligadas</Titulo>
            <ul className="-mx-2">
              {relacionadas.map((n) => (
                <li key={n.id}>
                  <button
                    type="button"
                    onClick={() => onAbrir(n.id)}
                    onMouseEnter={() => onRealcar(n.id)}
                    onMouseLeave={() => onRealcar(null)}
                    onFocus={() => onRealcar(n.id)}
                    onBlur={() => onRealcar(null)}
                    className="flex h-8 w-full items-center gap-2.5 rounded-lg px-2 text-left text-[14px] tracking-[-0.224px] outline-none transition-colors hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60"
                  >
                    <span aria-hidden className="size-2 shrink-0 rounded-full" style={{ background: tipoDe(n.type).cor }} />
                    <span className="truncate">{n.label}</span>
                  </button>
                </li>
              ))}
            </ul>
          </>
        )}

        {ponteiros.length > 0 && (
          <>
            <Titulo>Onde está</Titulo>
            <ul className="space-y-2 text-xs tracking-[-0.12px]">
              {ponteiros.map((p, i) => (
                <li key={i} className="flex gap-2">
                  <FileText size={14} aria-hidden className="mt-px shrink-0 text-muted-foreground" />
                  <span className="min-w-0 flex-1">
                    <span className="block break-all">
                      {p.path}
                      {p.line ? `:${p.line}` : ''}
                    </span>
                    <span className="text-muted-foreground">{[p.symbol, ESTADO[p.state], p.note].filter(Boolean).join(' · ')}</span>
                  </span>
                  {p.url && (
                    <IconButton label={`Abrir ${p.path} no GitHub`} onClick={() => void openUrl(p.url as string)} className="-mt-1.5 shrink-0">
                      <ExternalLink size={14} />
                    </IconButton>
                  )}
                </li>
              ))}
            </ul>
          </>
        )}

        {evidencias.length > 0 && (
          <>
            <Titulo>Evidências</Titulo>
            <ul className="space-y-2 text-xs tracking-[-0.12px]">
              {evidencias.map((e) => (
                <li key={e.id} className="flex gap-2">
                  <FileText size={14} aria-hidden className="mt-px shrink-0 text-muted-foreground" />
                  <span className="min-w-0">
                    <span className="block break-all">
                      {e.sourcePath ?? (relatorio ? e.description : e.type)}
                      {e.commitHash ? ` @${e.commitHash.slice(0, 7)}` : ''}
                    </span>
                    <span className="text-muted-foreground">
                      {RESULTADO[e.result]} · {e.verifiedAt ? 'verificada' : 'só declarada'}
                    </span>
                  </span>
                </li>
              ))}
            </ul>
          </>
        )}

        <dl className="mt-5 divide-y divide-hairline border-t border-hairline pt-1 text-xs tracking-[-0.12px]">
          <Dado nome="Projeto">{nota.project}</Dado>
          {nota.agent && (
            <Dado nome="Escrita por">
              <span className="inline-flex items-center gap-1.5">
                {pet && <Dot forma={pet.forma} cor={pet.cor} tamanho={14} />}
                {pet?.nome ?? nota.agent}
              </span>
            </Dado>
          )}
          <Dado nome="Prioridade">{nota.priority}</Dado>
          {nota.confidence !== null && <Dado nome="Confiança">{Math.round(nota.confidence * 100)}%</Dado>}
          <Dado nome="Consultada">{nota.accessCount === 1 ? '1 vez' : `${nota.accessCount} vezes`}</Dado>
          <Dado nome="Verificada">{nota.lastVerifiedAt ? data(nota.lastVerifiedAt) : 'nunca'}</Dado>
          <Dado nome="Criada">{data(nota.createdAt)}</Dado>
          {ferramenta && <Dado nome="Deu certo">{`${nota.successfulUseCount} de ${nota.useCount}`}</Dado>}
          <Dado nome="Número">#{nota.id}</Dado>
        </dl>

        {ferramenta && nota.status !== 'INVALIDATED' && nota.status !== 'SUPERSEDED' && (
          <div className="mt-4 text-xs tracking-[-0.12px]">
            <button
              type="button"
              onClick={() => {
                if (esquecer !== 'confirmar') return setEsquecer('confirmar')
                invoke('brain_tool_forget', { id: nota.id }).then(onFechar, (e) => setEsquecer(String(e)))
              }}
              className="h-8 rounded-full bg-surface-selected px-3 outline-none transition-colors hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60"
            >
              {esquecer === 'confirmar' ? 'Confirmar: os agentes param de usar' : 'Esquecer ferramenta'}
            </button>
            {esquecer !== 'nao' && esquecer !== 'confirmar' && <p role="alert" className="mt-2 text-muted-foreground">{esquecer}</p>}
          </div>
        )}
      </div>
    </aside>
  )
}
