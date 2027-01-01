import { useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { pedeAprovacao, type Documento, type Painel, type Pergunta, type Regra } from '../pets/documentos'
import type { Membro } from '../pets/types'
import { cn } from '../lib/utils'
import { Markdown } from './markdown'

interface Props {
  projeto: string
  membros: Membro[]
  painel: Painel | null
  erro: string | null
  /** O time está trabalhando: não dá para mandar outro pedido agora. */
  ocupado: boolean
  onMudou: () => void
  /** Manda um pedido ao time, como se fosse digitado. */
  onPedir: (texto: string) => void
}

type Aba = 'cliente' | 'regras' | 'time'
type Rodar = (comando: string, args: Record<string, unknown>) => Promise<unknown>

const TIPOS: [Regra['kind'], string][] = [
  ['RN', 'Regras de negócio'],
  ['RF', 'O que o sistema faz'],
  ['RNF', 'Desempenho, segurança e volume'],
  ['FORA', 'Fora do escopo']
]
const NOME_DOC: Record<string, string> = { escopo: 'Escopo e prioridade', arquitetura: 'Arquitetura e contratos', mercado: 'Pesquisa de mercado', plano: 'Plano da entrega', visual: 'Visual' }

const botao = 'h-8 shrink-0 rounded-full px-4 text-[14px] tracking-[-0.224px] outline-none transition active:scale-95 focus-visible:ring-2 focus-visible:ring-unread/60 disabled:opacity-50'
const principal = cn(botao, 'bg-foreground text-background')
const discreto = cn(botao, 'text-muted-foreground hover:bg-surface-hover hover:text-foreground')
const cartao = 'rounded-[18px] border border-hairline bg-surface p-5'
const campo = 'w-full rounded-2xl border border-hairline bg-transparent px-4 py-3 text-[14px] leading-[1.47] tracking-[-0.224px] outline-none placeholder:text-muted-foreground focus-visible:ring-2 focus-visible:ring-unread/60'

/** A papelada do time: o que o cliente disse, as regras tiradas disso e os documentos de cada etapa. */
export function DocumentsView({ projeto, membros, painel, erro, ocupado, onMudou, onPedir }: Props): React.JSX.Element {
  const [aba, setAba] = useState<Aba | null>(null)
  const [falha, setFalha] = useState<string | null>(null)
  const [aviso, setAviso] = useState<string | null>(null)

  if (erro) return <p role="alert" className="min-h-0 flex-1 px-6 pt-28 text-sm text-destructive">Erro: {erro}</p>
  if (!painel) return <p role="status" className="min-h-0 flex-1 px-6 pt-28 text-sm text-muted-foreground">Carregando…</p>

  const rodar: Rodar = async (comando, args) => {
    setFalha(null)
    setAviso(null)
    try {
      return (await invoke(comando, args)) ?? true
    } catch (e) {
      setFalha(String(e))
      return undefined
    } finally {
      onMudou()
    }
  }

  const paraCliente = painel.questions.filter((q) => q.status === 'CLIENT')
  const rascunhos = painel.rules.filter((r) => r.status === 'DRAFT').length
  const docsNovos = painel.docs.filter(pedeAprovacao).length
  const abas: [Aba, string, number][] = [
    ['cliente', 'Cliente', paraCliente.length],
    ['regras', 'Regras', rascunhos],
    ['time', 'Time', docsNovos]
  ]
  // Abre onde há algo esperando a pessoa.
  const atual = aba ?? (rascunhos > 0 ? 'regras' : paraCliente.length === 0 && docsNovos > 0 ? 'time' : 'cliente')

  return (
    <div className="min-h-0 flex-1 overflow-y-auto px-5 pb-6 pt-28">
      <div className="mx-auto max-w-2xl space-y-4">
        <div role="tablist" aria-label="Documentos" className="flex gap-1">
          {abas.map(([id, nome, n]) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={atual === id}
              onClick={() => setAba(id)}
              className={cn(botao, 'flex items-center gap-2', atual === id ? 'bg-surface-hover text-foreground' : 'text-muted-foreground hover:text-foreground')}
            >
              {nome}
              {n > 0 && (
                <span className="min-w-5 rounded-full bg-amber-500/15 px-1.5 text-center text-xs leading-5 tabular-nums text-amber-400">
                  {n}
                  <span className="sr-only"> esperando você</span>
                </span>
              )}
            </button>
          ))}
        </div>
        {falha && <p role="alert" className="text-sm text-destructive">{falha}</p>}
        {aviso && <p role="status" className="break-all text-sm text-muted-foreground">{aviso}</p>}

        {atual === 'cliente' && <Cliente projeto={projeto} painel={painel} perguntas={paraCliente} ocupado={ocupado} rodar={rodar} onPedir={onPedir} onAviso={setAviso} />}
        {atual === 'regras' && <Regras projeto={projeto} regras={painel.rules} rodar={rodar} onAviso={setAviso} />}
        {atual === 'time' && <DoTime docs={painel.docs} perguntas={painel.questions.filter((q) => q.workItemId !== null)} membros={membros} rodar={rodar} />}
      </div>
    </div>
  )
}

interface PropsCliente {
  projeto: string
  painel: Painel
  perguntas: Pergunta[]
  ocupado: boolean
  rodar: Rodar
  onPedir: (texto: string) => void
  onAviso: (t: string) => void
}

function Cliente({ projeto, painel, perguntas, ocupado, rodar, onPedir, onAviso }: PropsCliente): React.JSX.Element {
  const [titulo, setTitulo] = useState('')
  const [texto, setTexto] = useState('')
  const [salvando, setSalvando] = useState(false)
  const porLevantar = painel.raw.filter((c) => !c.readAt).length

  const guardar = async (): Promise<void> => {
    setSalvando(true)
    // Só limpa o que a pessoa colou depois de estar guardado.
    if ((await rodar('docs_guardar_texto', { project: projeto, title: titulo, body: texto })) !== undefined) {
      setTitulo('')
      setTexto('')
    }
    setSalvando(false)
  }
  const copiar = (): void => {
    navigator.clipboard
      .writeText(perguntas.map((q, i) => `${i + 1}. ${q.text}`).join('\n'))
      .then(() => onAviso('Perguntas copiadas.'))
      .catch(() => onAviso('Não consegui copiar.'))
  }

  return (
    <>
      <section className={cn(cartao, 'space-y-3')}>
        <h2 className="text-[14px] font-semibold tracking-[-0.224px]">O que o cliente disse</h2>
        <p className="text-xs leading-[1.5] text-muted-foreground">Cole as respostas ou a transcrição do jeito que vieram. O texto fica só neste PC, e no time só o Analista e o Leitor o recebem.</p>
        <input value={titulo} onChange={(e) => setTitulo(e.target.value)} maxLength={200} placeholder="Título (opcional)" aria-label="Título" className={cn(campo, 'h-10 py-0')} />
        <textarea value={texto} onChange={(e) => setTexto(e.target.value)} rows={5} placeholder="Respostas do cliente" aria-label="Respostas do cliente" className={cn(campo, 'max-h-72 resize-y')} />
        <div className="flex justify-end">
          <button type="button" disabled={salvando || !texto.trim()} onClick={() => void guardar()} className={principal}>Guardar</button>
        </div>
      </section>

      {painel.raw.length > 0 && (
        <section className={cartao}>
          <ul className="divide-y divide-hairline" aria-label="Textos guardados">
            {painel.raw.map((c) => (
              <li key={c.id} className="flex items-center gap-3 py-2.5 first:pt-0">
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-[14px] tracking-[-0.224px]">{c.title}</span>
                  <span className="block text-xs text-muted-foreground">
                    C{c.id} · {c.chars.toLocaleString('pt-BR')} caracteres{c.facts > 0 && ` · ${c.facts} fatos`} · {c.readAt ? 'levantado' : 'por levantar'}
                  </span>
                </span>
                <Confirmar rotulo="Apagar" onSim={() => void rodar('docs_apagar_texto', { id: c.id })} />
              </li>
            ))}
          </ul>
          {porLevantar > 0 && (
            <div className="flex flex-wrap items-center justify-end gap-3 border-t border-hairline pt-4">
              {ocupado && <span className="text-xs text-muted-foreground">O time está trabalhando.</span>}
              <button type="button" disabled={ocupado} onClick={() => onPedir('Levante as regras dos textos do cliente que guardei em Documentos.')} className={principal}>Passar para o Analista</button>
            </div>
          )}
        </section>
      )}

      {perguntas.length > 0 && (
        <section className="space-y-3">
          <div className="flex items-center justify-between pt-2">
            <h2 className="text-[14px] font-semibold tracking-[-0.224px]">Perguntas para levar ao cliente</h2>
            <button type="button" onClick={copiar} className={discreto}>Copiar todas</button>
          </div>
          {perguntas.map((q) => <PerguntaAberta key={q.id} pergunta={q} rodar={rodar} />)}
        </section>
      )}
    </>
  )
}

function PerguntaAberta({ pergunta: q, rodar }: { pergunta: Pergunta; rodar: Rodar }): React.JSX.Element {
  const [resposta, setResposta] = useState('')
  return (
    <div className={cn(cartao, 'space-y-3')}>
      <p className="whitespace-pre-wrap text-[14px] leading-[1.47] tracking-[-0.224px]">{q.text}</p>
      {q.workItemId && <p className="text-xs text-amber-400">A tarefa T{q.workItemId} parou esperando esta resposta.</p>}
      <textarea value={resposta} onChange={(e) => setResposta(e.target.value)} rows={2} placeholder="O que o cliente respondeu" aria-label={`Resposta: ${q.text.slice(0, 80)}`} className={cn(campo, 'resize-y')} />
      <div className="flex justify-end gap-2">
        <Confirmar rotulo="Dispensar" onSim={() => void rodar('docs_dispensar_pergunta', { id: q.id })} />
        <button type="button" disabled={!resposta.trim()} onClick={() => void rodar('docs_responder', { id: q.id, answer: resposta })} className={principal}>Guardar resposta</button>
      </div>
    </div>
  )
}

function Regras({ projeto, regras, rodar, onAviso }: { projeto: string; regras: Regra[]; rodar: Rodar; onAviso: (t: string) => void }): React.JSX.Element {
  const rascunhos = regras.filter((r) => r.status === 'DRAFT').length
  if (regras.length === 0)
    return <p className="py-10 text-center text-sm leading-[1.6] text-muted-foreground">Ainda não há regras. Guarde o que o cliente disse em Cliente e passe para o Analista.</p>
  return (
    <>
      <div className="flex flex-wrap items-center justify-end gap-2">
        <button
          type="button"
          disabled={rascunhos === regras.length}
          title={rascunhos === regras.length ? 'Aprove ao menos uma regra antes' : 'Grava as regras aprovadas em um arquivo na pasta Downloads'}
          onClick={() => void rodar('docs_exportar', { project: projeto }).then((c) => typeof c === 'string' && onAviso(`Salvo em ${c}`))}
          className={discreto}
        >
          Exportar
        </button>
        {rascunhos > 1 && <Confirmar rotulo={`Aprovar as ${rascunhos}`} classe={principal} onSim={() => void rodar('docs_aprovar_regras', { project: projeto })} />}
      </div>
      {TIPOS.map(([tipo, titulo]) => {
        const lista = regras.filter((r) => r.kind === tipo)
        if (lista.length === 0) return null
        return (
          <section key={tipo} className="space-y-2.5">
            <h2 className="pt-2 text-[14px] font-semibold tracking-[-0.224px]">{titulo}</h2>
            {/* A versão na chave: um rascunho novo recomeça com o texto dele. */}
            {lista.map((r) => <CartaoRegra key={`${r.id}-${r.text}`} regra={r} rodar={rodar} />)}
          </section>
        )
      })}
    </>
  )
}

function CartaoRegra({ regra: r, rodar }: { regra: Regra; rodar: Rodar }): React.JSX.Element {
  const [texto, setTexto] = useState(r.text)
  const rascunho = r.status === 'DRAFT'
  const refazer = r.tasks.filter((t) => t.outdated)
  return (
    <article className={cn(cartao, 'space-y-2.5 p-4', rascunho && 'border-amber-500/30')} aria-label={r.code}>
      <div className="flex items-center gap-2 text-xs">
        <span className="font-mono font-semibold">{r.code}</span>
        <span className={cn('rounded-full px-2 py-0.5', rascunho ? 'bg-amber-500/15 text-amber-400' : 'bg-emerald-500/15 text-emerald-400')}>{rascunho ? (r.before ? 'Mudou' : 'Rascunho') : 'Aprovada'}</span>
        {r.assumed && <span className="text-muted-foreground" title="Nenhum trecho do cliente sustenta esta regra">Suposição</span>}
      </div>
      {rascunho ? (
        <textarea value={texto} onChange={(e) => setTexto(e.target.value)} maxLength={600} rows={2} aria-label={`Texto da ${r.code}`} className={cn(campo, 'field-sizing-content resize-none rounded-xl px-3 py-2')} />
      ) : (
        <p className="text-[14px] leading-[1.47] tracking-[-0.224px]">{r.text}</p>
      )}
      {r.before && <p className="text-xs leading-[1.5] text-muted-foreground">Antes: <s>{r.before}</s></p>}
      {r.quotes.map((q, i) => <blockquote key={i} className="border-l-2 border-hairline pl-3 text-xs italic leading-[1.5] text-muted-foreground">{q}</blockquote>)}
      {r.tasks.length > 0 && <p className="text-xs leading-[1.5] text-muted-foreground">Usada em {r.tasks.map((t) => `T${t.id} ${t.title}`).join(', ')}</p>}
      {refazer.length > 0 && <p className="text-xs text-amber-400">Feitas antes de a regra mudar: {refazer.map((t) => `T${t.id}`).join(', ')}. Confira se ainda servem.</p>}
      <div className="flex justify-end gap-2">
        <Confirmar rotulo={rascunho ? 'Descartar' : 'Remover'} onSim={() => void rodar('docs_remover_regra', { id: r.id })} />
        {rascunho && (
          <button type="button" disabled={!texto.trim()} onClick={() => void rodar('docs_aprovar_regra', { id: r.id, text: texto === r.text ? null : texto })} className={principal}>Aprovar</button>
        )}
      </div>
    </article>
  )
}

function DoTime({ docs, perguntas, membros, rodar }: { docs: Documento[]; perguntas: Pergunta[]; membros: Membro[]; rodar: Rodar }): React.JSX.Element {
  const nome = (papel: string | null): string => membros.find((m) => m.papel === papel)?.nome ?? (papel === 'cliente' ? 'Cliente' : 'Time')
  if (docs.length === 0 && perguntas.length === 0)
    return <p className="py-10 text-center text-sm leading-[1.6] text-muted-foreground">Aqui ficam o escopo do PO, a arquitetura do TL, a pesquisa de mercado e as dúvidas que os agentes tiram entre si.</p>
  return (
    <>
      {docs.map((d) => (
        <details key={d.id} className={cartao}>
          <summary className="cursor-pointer rounded-lg text-[14px] font-semibold tracking-[-0.224px] outline-none focus-visible:ring-2 focus-visible:ring-unread/60">
            {NOME_DOC[d.kind] ?? d.kind}
            <span className="ml-2 text-xs font-normal text-muted-foreground">versão {d.version} · {d.status === 'APPROVED' ? 'aprovado' : 'rascunho'}</span>
          </summary>
          <div className="mt-4 break-words border-t border-hairline pt-4 text-[14px] leading-[1.47] tracking-[-0.224px]"><Markdown texto={d.body} /></div>
          {pedeAprovacao(d) && (
            <div className="mt-4 flex justify-end">
              <button type="button" onClick={() => void rodar('docs_aprovar', { id: d.id })} className={principal}>Aprovar</button>
            </div>
          )}
        </details>
      ))}
      {perguntas.length > 0 && (
        <section className="space-y-2.5">
          <h2 className="pt-2 text-[14px] font-semibold tracking-[-0.224px]">Dúvidas entre os agentes</h2>
          {perguntas.map((q) => (
            <div key={q.id} className={cn(cartao, 'space-y-2 p-4 text-[14px] leading-[1.47] tracking-[-0.224px]')}>
              <p className="whitespace-pre-wrap"><b className="font-semibold">{nome(q.asker)}:</b> {q.text}</p>
              <p className="whitespace-pre-wrap text-muted-foreground">
                {q.answer && <><b className="font-semibold">{nome(q.answeredBy === 'leitor' ? 'leitor' : 'analista')}:</b> {q.answer}</>}
                {q.status === 'CLIENT' ? ' Esperando o cliente.' : q.status === 'OPEN' ? 'Sem resposta ainda.' : q.answeredBy === 'cliente' && ' O cliente respondeu, e o Analista transforma em regra.'}
              </p>
            </div>
          ))}
        </section>
      )}
    </>
  )
}

/** Botão que pede um segundo clique antes de fazer o que não tem volta. */
function Confirmar({ rotulo, classe = discreto, onSim }: { rotulo: string; classe?: string; onSim: () => void }): React.JSX.Element {
  const [certeza, setCerteza] = useState(false)
  return (
    <button
      type="button"
      onBlur={() => setCerteza(false)}
      onClick={() => {
        if (certeza) onSim()
        setCerteza(!certeza)
      }}
      className={classe}
    >
      {certeza ? 'Clique para confirmar' : rotulo}
    </button>
  )
}
