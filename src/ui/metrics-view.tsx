import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { CircleAlert, CircleCheck, CircleDashed, OctagonAlert, RefreshCw, ThumbsDown, ThumbsUp } from 'lucide-react'
import { agente } from '../pets/agente'
import { curto, dolar, duracao, emBarras, metricas, mudanca, nomeDoModelo, tetoRedondo, type LinhaAgente, type Nota, type PainelMetricas, type Pedido, type TarefaMedida } from '../pets/metricas'
import { cn } from '../lib/utils'
import { IconButton } from './icon-button'

const PERIODOS: [string, number | null][] = [
  ['7 dias', 7],
  ['30 dias', 30],
  ['90 dias', 90],
  ['Tudo', null]
]
const LISTA = 12
const cartao = 'rounded-2xl border border-hairline bg-surface p-5'
const titulo = 'text-[15px] font-semibold tracking-[-0.3px]'
const nota = 'text-[13px] text-muted-foreground'
const foco = 'outline-none focus-visible:ring-2 focus-visible:ring-unread/60'
const n = (v: number): string => v.toLocaleString('pt-BR')
const plural = (q: number, um: string, varios: string): string => `${n(q)} ${q === 1 ? um : varios}`
const porcento = (parte: number, todo: number): string => `${Math.round((parte / todo) * 100)}%`

/** Estado nunca vai só na cor: tem ícone e palavra. */
const SINAL: Record<Nota, { nome: string; cor: string; Icone: typeof CircleCheck }> = {
  ruim: { nome: 'Ruim', cor: '#dc3c3d', Icone: OctagonAlert },
  atencao: { nome: 'Atenção', cor: '#fbb315', Icone: CircleAlert },
  boa: { nome: 'Boa', cor: '#0aac23', Icone: CircleCheck },
  aberta: { nome: 'Aberta', cor: 'var(--muted-foreground)', Icone: CircleDashed }
}
const SITUACAO: Record<TarefaMedida['situacao'], string> = {
  entregue: 'Entregue',
  parada: 'Parada',
  desfeita: 'Desfeita',
  cancelada: 'Cancelada',
  revisao: 'Esperando você',
  andamento: 'Em andamento'
}

function Botoes<T>({ rotulo, itens, valor, onMudar }: { rotulo: string; itens: [string, T][]; valor: T; onMudar: (v: T) => void }): React.JSX.Element {
  return (
    <div role="group" aria-label={rotulo} className="flex flex-wrap gap-1">
      {itens.map(([nome, v]) => (
        <button
          key={nome}
          type="button"
          aria-pressed={v === valor}
          onClick={() => onMudar(v)}
          className={cn('h-8 rounded-full px-3.5 text-[13px] transition-colors', foco, v === valor ? 'bg-surface-selected text-foreground' : 'text-muted-foreground hover:bg-surface-hover hover:text-foreground')}
        >
          {nome}
        </button>
      ))}
    </div>
  )
}

function Numero({ rotulo, valor, detalhe }: { rotulo: string; valor: string; detalhe: string }): React.JSX.Element {
  return (
    <div className="rounded-2xl border border-hairline bg-surface p-4">
      <dt className={nota}>{rotulo}</dt>
      <dd className="mt-1 text-[26px] font-semibold leading-tight tracking-[-0.6px]">{valor}</dd>
      <dd className="mt-1 text-xs text-muted-foreground">{detalhe}</dd>
    </div>
  )
}

function Avisos({ dados }: { dados: PainelMetricas }): React.JSX.Element {
  const { encerradas, execucoes, semMedicao } = dados.total
  const pouco = encerradas < 3 && execucoes < 5
  const semGasto = semMedicao === execucoes
  return (
    <section aria-label="Diagnóstico" className={cartao}>
      <h2 className={titulo}>Diagnóstico</h2>
      {dados.avisos.length === 0 ? (
        <p className={cn(nota, 'mt-1')}>
          {pouco ? 'Ainda há pouco trabalho neste período para julgar. Um agente é avaliado a partir de 3 tarefas encerradas ou 5 execuções.' : semGasto
              ? 'Nenhuma falha fora do normal. O gasto ainda não foi medido neste período: ele começa a contar na próxima resposta de um agente.'
              : 'Nada fora do normal neste período.'}
        </p>
      ) : (
        <ul className="mt-3 divide-y divide-hairline">
          {dados.avisos.map((a) => {
            const s = SINAL[a.nivel === 'bom' ? 'boa' : a.nivel]
            return (
              <li key={a.titulo} className="flex gap-3 py-3 first:pt-0 last:pb-0">
                <s.Icone size={18} style={{ color: s.cor }} className="mt-px shrink-0" aria-label={s.nome} />
                <div className="min-w-0">
                  <p className="text-[14px] font-medium tracking-[-0.224px]">{a.titulo}</p>
                  <p className={cn(nota, 'mt-0.5 break-words')}>{a.texto}</p>
                </div>
              </li>
            )
          })}
        </ul>
      )}
    </section>
  )
}

type Medida = 'gasto' | 'execucoes'

function PorDia({ dados, periodo }: { dados: PainelMetricas; periodo: number | null }): React.JSX.Element {
  const [escolha, setEscolha] = useState<Medida | null>(null)
  const [sobre, setSobre] = useState<number | null>(null)
  // Sem gasto medido, a barra vazia não diria nada.
  const medida = escolha ?? (dados.total.gasto > 0 ? 'gasto' : 'execucoes')
  const barras = useMemo(() => emBarras(dados.dias, periodo), [dados.dias, periodo])
  const escrever = (v: number): string => (medida === 'gasto' ? dolar(v) : plural(v, 'execução', 'execuções'))
  const maior = Math.max(...barras.map((b) => b[medida]), 0)
  const teto = medida === 'execucoes' ? Math.max(2, tetoRedondo(maior)) : tetoRedondo(maior)
  const b = sobre === null ? undefined : barras[sobre]
  const eixo = (v: number): string => (medida === 'gasto' ? v.toLocaleString('pt-BR', { maximumFractionDigits: 3 }) : n(v))

  return (
    <section aria-label="Ao longo do tempo" className={cartao}>
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 className={titulo}>Ao longo do tempo</h2>
          <p className={cn(nota, 'mt-0.5')} aria-live="polite">
            {b ? `${b.rotulo}: ${dolar(b.gasto)}, ${plural(b.execucoes, 'execução', 'execuções')}` : `${escrever(medida === 'gasto' ? dados.total.gasto : dados.total.execucoes)} no período`}
          </p>
        </div>
        <Botoes<Medida> rotulo="O que mostrar" valor={medida} onMudar={setEscolha} itens={[['Gasto (US$)', 'gasto'], ['Execuções', 'execucoes']]} />
      </div>
      {maior === 0 ? (
        <p className={cn(nota, 'mt-6')}>{medida === 'gasto' ? 'Nenhum gasto medido neste período.' : 'Nenhuma execução neste período.'}</p>
      ) : (
        <>
          <div className="mt-5 grid grid-cols-[auto_1fr] gap-x-3">
            <div aria-hidden className="relative h-40 w-10 text-right text-xs tabular-nums text-muted-foreground">
              {[1, 0.5, 0].map((f) => (
                <span key={f} className="absolute right-0 -translate-y-1/2" style={{ top: `${(1 - f) * 100}%` }}>{eixo(teto * f)}</span>
              ))}
            </div>
            <div className="relative h-40" onMouseLeave={() => setSobre(null)}>
              {[0, 0.5, 1].map((f) => (
                <span key={f} aria-hidden className="absolute inset-x-0 border-t border-hairline" style={{ top: `${f * 100}%` }} />
              ))}
              <div className="absolute inset-0 flex">
                {barras.map((x, i) => (
                  <button
                    key={x.chave}
                    type="button"
                    aria-label={`${x.rotulo}: ${escrever(x[medida])}`}
                    onMouseEnter={() => setSobre(i)}
                    onFocus={() => setSobre(i)}
                    onBlur={() => setSobre(null)}
                    className={cn('flex h-full min-w-0 flex-1 cursor-default items-end justify-center rounded-md px-px', foco, sobre === i && 'bg-surface-hover')}
                  >
                    <span className="w-full max-w-6 rounded-t-[4px] bg-unread" style={{ height: `${(x[medida] / teto) * 100}%`, minHeight: x[medida] > 0 ? 2 : 0 }} />
                  </button>
                ))}
              </div>
            </div>
            <span />
            <div aria-hidden className="mt-2 flex justify-between text-xs text-muted-foreground">
              <span>{barras[0].rotulo}</span>
              {barras.length > 1 && <span>{barras[barras.length - 1].rotulo}</span>}
            </div>
          </div>
          <details className="mt-3 text-[13px]">
            <summary className={cn('w-fit rounded-md text-muted-foreground hover:text-foreground', foco)}>Ver em tabela</summary>
            <table className="mt-2 w-full max-w-md tabular-nums">
              <thead>
                <tr className="text-left text-xs text-muted-foreground">
                  <th className="py-1 font-normal">Quando</th>
                  <th className="py-1 text-right font-normal">Gasto</th>
                  <th className="py-1 text-right font-normal">Execuções</th>
                </tr>
              </thead>
              <tbody>
                {barras.filter((x) => x.execucoes > 0).map((x) => (
                  <tr key={x.chave} className="border-t border-hairline">
                    <td className="py-1">{x.rotulo}</td>
                    <td className="py-1 text-right">{dolar(x.gasto)}</td>
                    <td className="py-1 text-right">{n(x.execucoes)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </details>
        </>
      )}
    </section>
  )
}

/** O gasto que o app conhece. Sem nenhuma medição, zero seria mentira. */
const gastoDe = (a: Pick<LinhaAgente, 'gasto' | 'execucoes' | 'semMedicao'>): string => (a.execucoes > 0 && a.semMedicao === a.execucoes ? 'Sem medição' : dolar(a.gasto))

function Agentes({ agentes }: { agentes: LinhaAgente[] }): React.JSX.Element {
  const max = Math.max(...agentes.map((a) => a.gasto), 0)
  const celula = 'whitespace-nowrap py-2.5 pl-4 text-right tabular-nums'
  return (
    <section aria-label="Agentes" className={cartao}>
      <h2 className={titulo}>Agentes lado a lado</h2>
      <p className={cn(nota, 'mt-0.5')}>Do que mais gasta para o que menos gasta. “Boas” são as tarefas encerradas sem devolução, aviso ou parada.</p>
      <div className="mt-3 overflow-x-auto">
        <table className="w-full min-w-[720px] text-[13px]">
          <thead>
            <tr className="text-xs text-muted-foreground">
              <th className="py-2 text-left font-normal">Agente</th>
              <th className="w-[22%] py-2 pl-4 text-left font-normal">Gasto</th>
              {['Por entrega', 'Entregues', 'Boas', 'Devolvidas', 'Falhas', 'Tempo'].map((c) => (
                <th key={c} className="py-2 pl-4 text-right font-normal">{c}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {agentes.map((a) => (
              <tr key={a.id} className="border-t border-hairline">
                <th scope="row" className="max-w-52 py-2.5 text-left font-medium">
                  <span className="flex items-center gap-2">
                    <span aria-hidden className="size-2.5 shrink-0 rounded-full" style={{ backgroundColor: a.cor ?? 'var(--muted-foreground)' }} />
                    <span className="truncate" title={a.nome}>{a.nome}</span>
                  </span>
                </th>
                <td className="py-2.5 pl-4" title={`${n(a.tokens)} tokens em ${plural(a.execucoes, 'execução', 'execuções')}${a.semMedicao ? `, ${n(a.semMedicao)} sem medição` : ''}`}>
                  <span className="block tabular-nums">{gastoDe(a)}</span>
                  {a.gasto > 0 && <span aria-hidden className="mt-1 block h-1.5 min-w-0.5 rounded-r-[4px] bg-unread" style={{ width: `${(a.gasto / max) * 100}%` }} />}
                </td>
                <td className={celula}>{a.porEntrega === null ? '–' : dolar(a.porEntrega)}</td>
                <td className={celula}>{a.encerradas ? `${n(a.entregues)} de ${n(a.encerradas)}` : '–'}</td>
                <td className={celula}>{a.encerradas ? porcento(a.boas, a.encerradas) : '–'}</td>
                <td className={celula}>{a.encerradas ? n(a.devolvidas) : '–'}</td>
                <td className={celula}>{`${n(a.falhas)} de ${n(a.execucoes)}`}</td>
                <td className={celula}>{duracao(a.segundos)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  )
}

const PARTES = ['Entrada nova', 'Gravar no cache', 'Reler a conversa', 'Escrever']
const soma = (v: number[]): number => v.reduce((a, b) => a + b, 0)
const quando = new Intl.DateTimeFormat('pt-BR', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })
const hora = (p: Pedido): string => quando.format(new Date(p.em.replace(' ', 'T')))
const nomeDoPedido = (p: Pedido): string => p.titulo ?? `Conversa com ${p.agente}`
const ouTraco = (v: number | null, escrever: (v: number) => string = n): string => (v === null ? '–' : escrever(v))

const chamadasDeFerramenta = (p: Pedido): number | null => p.exploracao && soma(Object.values(p.exploracao.ferramentas))
const repeticoes = (p: Pedido): number | null => p.exploracao && p.exploracao.leiturasRepetidas + p.exploracao.buscasRepetidas

/** O que se sabe do resultado. A opinião da pessoa vem primeiro; os sinais do app não provam que ficou bom. */
function qualidade(p: Pedido): { nota: Nota; texto: string } {
  const q = p.qualidade
  const sinais = [
    q.naoEntregues > 0 && `${plural(q.naoEntregues, 'tarefa não entregue', 'tarefas não entregues')}`,
    q.falhando > 0 && `${n(q.falhando)} de ${plural(q.testes, 'teste falhando', 'testes falhando')}`,
    q.devolvidas > 0 && `QA devolveu ${plural(q.devolvidas, 'vez', 'vezes')}`,
    p.falhas > 0 && plural(p.falhas, 'execução com erro', 'execuções com erro')
  ].filter(Boolean)
  const resto = sinais.length ? `. ${sinais.join(', ')}` : ''
  if (q.avaliacao === 1) return { nota: 'boa', texto: `Você aprovou${resto}` }
  if (q.avaliacao === -1) return { nota: 'ruim', texto: `Você achou ruim${resto}` }
  if (sinais.length) return { nota: 'atencao', texto: sinais.join(', ') }
  return { nota: 'aberta', texto: q.testes > 0 ? `Testes passando, falta a sua nota` : 'Falta a sua nota' }
}

function Qualidade({ p }: { p: Pedido }): React.JSX.Element {
  const q = qualidade(p)
  const s = SINAL[q.nota]
  return (
    <span className="inline-flex items-start gap-1.5">
      <s.Icone size={15} style={{ color: s.cor }} className="mt-0.5 shrink-0" aria-hidden />
      {q.texto}
    </span>
  )
}

/** As que mais importam na comparação. O resto fica logo abaixo. */
const PRINCIPAIS = 5
/** Cada linha: o nome, o valor de um pedido e como escrever. */
const MEDIDAS: [string, (p: Pedido) => number | null, (v: number) => string][] = [
  ['Gasto total', (p) => p.gasto, dolar],
  ['Arquivos lidos', (p) => p.exploracao && p.exploracao.lidos, n],
  ['Lidos que aparecem no resultado', (p) => p.exploracao && p.exploracao.noResultado, n],
  ['Chamadas de ferramentas', chamadasDeFerramenta, n],
  ['Repetições', repeticoes, n],
  ...PARTES.map((nome, i): [string, (p: Pedido) => number, (v: number) => string] => [`${nome} (US$)`, (p) => p.partes[i], dolar]),
  ['Tokens escritos', (p) => p.tokens[3], n],
  ['Tokens lidos pela 1ª vez', (p) => p.tokens[0] + p.tokens[1], n],
  ['Tokens relidos', (p) => p.tokens[2], n],
  ['Chamadas ao modelo', (p) => p.chamadas, n],
  ['Vezes que resumiu a conversa', (p) => p.resumos, n],
  ['Maior conversa (tokens)', (p) => p.pico, n],
  ['Agentes', (p) => p.agentes.length, n],
  ['Tarefas entregues', (p) => p.entregues, n],
  ['Tempo', (p) => p.segundos, duracao]
]

function Lista({ nome, itens }: { nome: string; itens: string[] }): React.JSX.Element {
  return (
    <details>
      <summary className={cn('w-fit cursor-pointer rounded-md hover:text-foreground', foco)}>{nome}</summary>
      <ul className="mt-1 max-h-60 space-y-0.5 overflow-y-auto pl-4 text-xs">
        {itens.map((i) => <li key={i} className="break-all">{i}</li>)}
      </ul>
    </details>
  )
}

function Detalhe({ p }: { p: Pedido }): React.JSX.Element {
  const x = p.exploracao
  const usos = Object.entries(x?.ferramentas ?? {}).sort((a, b) => b[1] - a[1])
  return (
    <div className="pb-4 pl-7 text-[13px]">
      <dl className="mb-5 grid grid-cols-2 gap-x-6 gap-y-3 md:grid-cols-3">
        {(
          [
            ['Gasto total', dolar(p.gasto)],
            ['Arquivos lidos', ouTraco(x && x.lidos)],
            ['Aparecem no resultado', x ? `${n(x.noResultado)}${x.lidos ? ` (${porcento(x.noResultado, x.lidos)})` : ''}` : '–'],
            ['Chamadas de ferramentas', ouTraco(chamadasDeFerramenta(p))],
            ['Repetições', ouTraco(repeticoes(p))]
          ] as [string, string][]
        ).map(([nome, valor]) => (
          <div key={nome}>
            <dt className="text-xs text-muted-foreground">{nome}</dt>
            <dd className="text-[17px] font-semibold tracking-[-0.3px]">{valor}</dd>
          </div>
        ))}
        <div>
          <dt className="text-xs text-muted-foreground">Qualidade</dt>
          <dd className="mt-0.5"><Qualidade p={p} /></dd>
        </div>
      </dl>
      {x && (
        <div className="mb-5 max-w-xl space-y-1.5 text-muted-foreground">
          <p>{usos.map(([f, q]) => `${f.replace('mcp__horlux__', 'cérebro: ')} ${n(q)}`).join(' · ')}</p>
          {x.repetidos.length > 0 && <Lista nome={`Lidos mais de uma vez (${n(x.repetidos.length)})`} itens={x.repetidos.map(([f, q]) => `${f} (+${n(q)})`)} />}
          {x.semUso.length > 0 && <Lista nome={`Lidos que não aparecem no resultado (${n(x.semUso.length)})`} itens={x.semUso} />}
          <p className="text-xs">Contagem mínima: arquivo aberto por um script não aparece. Não ser citado também não prova que a leitura foi à toa.</p>
        </div>
      )}
      <ul className="max-w-xl space-y-2">
        {PARTES.map((nome, i) => (
          <li key={nome} className="grid grid-cols-[8.5rem_1fr_9.5rem] items-center gap-3">
            <span className="text-muted-foreground">{nome}</span>
            <span aria-hidden className="h-2">
              <span className="block h-full min-w-0.5 rounded-r-[4px] bg-unread" style={{ width: `${p.gasto ? (p.partes[i] / p.gasto) * 100 : 0}%` }} />
            </span>
            <span className="text-right tabular-nums">{dolar(p.partes[i])} · {curto(p.tokens[i])}</span>
          </li>
        ))}
      </ul>
      <p className="mt-3 text-muted-foreground">
        {p.tokens[1] > 0 && `${porcento(p.cache5m, p.tokens[1])} do cache gravado no preço de 5 minutos, o resto no de 1 hora. `}
        {p.resumos !== null && (p.resumos === 0 ? 'Não precisou resumir a conversa. ' : `Resumiu a conversa ${plural(p.resumos, 'vez', 'vezes')}. `)}
        {p.pico !== null && `A maior conversa chegou a ${curto(p.pico)} tokens. `}
        {p.semMedicao > 0 && `${plural(p.semMedicao, 'execução ficou', 'execuções ficaram')} sem medição.`}
      </p>
      <table className="mt-3 w-full max-w-xl tabular-nums">
        <thead>
          <tr className="text-xs text-muted-foreground">
            <th className="py-1 text-left font-normal">Agente</th>
            {['Gasto', 'Escreveu', 'Leu', 'Releu', 'Chamadas'].map((c) => (
              <th key={c} className="py-1 pl-4 text-right font-normal">{c}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {p.agentes.map((a) => (
            <tr key={a.id} className="border-t border-hairline">
              <th scope="row" className="py-1.5 text-left font-normal">{a.nome}{a.modelo && <span className="text-muted-foreground"> · {nomeDoModelo(a.modelo)}</span>}</th>
              {[dolar(a.gasto), curto(a.tokens[3]), curto(a.tokens[0] + a.tokens[1]), curto(a.tokens[2]), ouTraco(a.chamadas)].map((v, i) => (
                <td key={i} className="whitespace-nowrap py-1.5 pl-4 text-right">{v}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

/** Um pedido ao lado do outro: é assim que se sabe se uma mudança valeu. */
function Pedidos({ pedidos, onAvaliar }: { pedidos: Pedido[]; onAvaliar: (id: string, nota: 1 | -1 | null) => void }): React.JSX.Element {
  const [marcados, setMarcados] = useState<string[]>([])
  const [todos, setTodos] = useState(false)
  // Do mais velho para o mais novo, seja qual for a ordem em que marcou.
  const [a, b] = pedidos.filter((p) => marcados.includes(p.id)).reverse()
  const marcar = (id: string): void => setMarcados((m) => (m.includes(id) ? m.filter((x) => x !== id) : [...m, id].slice(-2)))
  return (
    <section aria-label="Pedidos" className={cartao}>
      <h2 className={titulo}>Pedido por pedido</h2>
      <p className={cn(nota, 'mt-0.5')}>Tudo o que uma mensagem sua fez rodar. Marque dois para comparar e diga se o resultado ficou bom: isso só você sabe.</p>
      {a && b && (
        <div className="mt-4 overflow-x-auto rounded-xl border border-hairline p-4">
          <table className="w-full min-w-[520px] text-[13px] tabular-nums">
            <thead>
              <tr className="align-top">
                <th className="pb-2 text-left text-xs font-normal text-muted-foreground">Comparação</th>
                {[a, b].map((p) => (
                  <th key={p.id} className="max-w-48 pb-2 pl-4 text-right font-medium">
                    <span className="line-clamp-2">{nomeDoPedido(p)}</span>
                    <span className="block text-xs font-normal text-muted-foreground">{hora(p)}</span>
                  </th>
                ))}
                <th className="pb-2 pl-4 text-right text-xs font-normal text-muted-foreground">Mudou</th>
              </tr>
            </thead>
            <tbody>
              {[...MEDIDAS.slice(0, PRINCIPAIS), null, ...MEDIDAS.slice(PRINCIPAIS)].map((m) => {
                if (!m) {
                  return (
                    <tr key="qualidade" className="border-t border-hairline align-top">
                      <th scope="row" className="py-1.5 text-left font-normal text-muted-foreground">Qualidade</th>
                      {[a, b].map((p) => <td key={p.id} className="py-1.5 pl-4 text-right"><Qualidade p={p} /></td>)}
                      <td />
                    </tr>
                  )
                }
                const [nome, valor, escrever] = m
                return (
                <tr key={nome} className="border-t border-hairline">
                  <th scope="row" className="py-1.5 text-left font-normal text-muted-foreground">{nome}</th>
                  <td className="py-1.5 pl-4 text-right">{ouTraco(valor(a), escrever)}</td>
                  <td className="py-1.5 pl-4 text-right">{ouTraco(valor(b), escrever)}</td>
                  <td className="whitespace-nowrap py-1.5 pl-4 text-right font-medium">{mudanca(valor(a), valor(b))}</td>
                </tr>
                )
              })}
            </tbody>
          </table>
          <p className="mt-2 text-xs text-muted-foreground">A comparação só é justa com o mesmo pedido, no mesmo ponto do projeto. O resultado de cada um ainda precisa do seu olho.</p>
        </div>
      )}
      {pedidos.length === 0 ? (
        <p className={cn(nota, 'mt-4')}>Nenhum pedido medido neste período.</p>
      ) : (
        <ul className="mt-3 divide-y divide-hairline">
          {(todos ? pedidos : pedidos.slice(0, LISTA)).map((p) => (
            <li key={p.id} className="flex items-start gap-3">
              <input type="checkbox" aria-label={`Comparar: ${nomeDoPedido(p)}, ${hora(p)}`} checked={marcados.includes(p.id)} onChange={() => marcar(p.id)} className={cn('mt-4 size-4 shrink-0 accent-unread', foco)} />
              <details className="min-w-0 flex-1">
                <summary className={cn('flex cursor-pointer items-start gap-3 rounded-md py-3', foco)}>
                  <span className="min-w-0 flex-1">
                    <span className="block break-words text-[14px] tracking-[-0.224px]">{nomeDoPedido(p)}</span>
                    <span className="mt-0.5 block text-xs text-muted-foreground">
                      {[hora(p), p.projeto, plural(p.agentes.length, 'agente', 'agentes'), p.tarefas > 0 && `${n(p.entregues)} de ${plural(p.tarefas, 'tarefa', 'tarefas')}`, duracao(p.segundos)].filter(Boolean).join(' · ')}
                    </span>
                  </span>
                  <span className="shrink-0 text-right text-[13px] tabular-nums">
                    {dolar(p.gasto)}
                    <span className="block text-xs text-muted-foreground">escreveu {curto(p.tokens[3])} de {curto(soma(p.tokens))}</span>
                  </span>
                </summary>
                <Detalhe p={p} />
              </details>
              {/* Os antigos não têm como guardar a nota. */}
              <span className="flex w-[72px] shrink-0 justify-end pt-2.5">
                {!p.id.startsWith('antigo-') &&
                  ([[1, 'ficou bom', ThumbsUp], [-1, 'ficou ruim', ThumbsDown]] as const).map(([v, nome, Icone]) => (
                    <IconButton key={v} label={`O resultado ${nome}`} aria-pressed={p.qualidade.avaliacao === v} onClick={() => onAvaliar(p.id, p.qualidade.avaliacao === v ? null : v)} className={cn(p.qualidade.avaliacao === v && 'bg-surface-selected text-foreground')}>
                      <Icone size={15} fill={p.qualidade.avaliacao === v ? 'currentColor' : 'none'} />
                    </IconButton>
                  ))}
              </span>
            </li>
          ))}
        </ul>
      )}
      {pedidos.length > LISTA && (
        <button type="button" onClick={() => setTodos(!todos)} className={cn('mt-2 h-8 rounded-full px-4 text-[13px] text-muted-foreground hover:bg-surface-hover hover:text-foreground', foco)}>
          {todos ? 'Mostrar menos' : `Mostrar os ${n(pedidos.length)}`}
        </button>
      )}
    </section>
  )
}

function Tarefas({ tarefas, onAvaliar }: { tarefas: TarefaMedida[]; onAvaliar: (id: number, nota: 1 | -1 | null) => void }): React.JSX.Element {
  const [filtro, setFiltro] = useState<Nota | null>(null)
  const [todas, setTodas] = useState(false)
  const quantas = (x: Nota): number => tarefas.filter((t) => t.nota === x).length
  const vistas = filtro ? tarefas.filter((t) => t.nota === filtro) : tarefas
  const voto = (t: TarefaMedida, v: 1 | -1, nome: string, Icone: typeof ThumbsUp): React.JSX.Element => (
    <IconButton label={nome} aria-pressed={t.avaliacao === v} onClick={() => onAvaliar(t.id, t.avaliacao === v ? null : v)} className={cn(t.avaliacao === v && 'bg-surface-selected text-foreground')}>
      <Icone size={15} fill={t.avaliacao === v ? 'currentColor' : 'none'} />
    </IconButton>
  )
  return (
    <section aria-label="Tarefas" className={cartao}>
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 className={titulo}>Tarefa por tarefa</h2>
          <p className={cn(nota, 'mt-0.5')}>A nota sai do que o app viu. A sua opinião vale mais.</p>
        </div>
        {tarefas.length > 0 && (
          <Botoes<Nota | null>
            rotulo="Filtrar pela nota"
            valor={filtro}
            onMudar={setFiltro}
            itens={[['Todas', null], [`Ruins ${quantas('ruim')}`, 'ruim'], [`Atenção ${quantas('atencao')}`, 'atencao'], [`Boas ${quantas('boa')}`, 'boa']]}
          />
        )}
      </div>
      {vistas.length === 0 ? (
        <p className={cn(nota, 'mt-4')}>{tarefas.length ? 'Nenhuma tarefa com esta nota.' : 'Nenhuma tarefa neste período. Elas aparecem aqui quando um time recebe um pedido ou um agente assume uma tarefa.'}</p>
      ) : (
        <ul className="mt-3 divide-y divide-hairline">
          {(todas ? vistas : vistas.slice(0, LISTA)).map((t) => {
            const s = SINAL[t.nota]
            return (
              <li key={t.id} className="flex items-start gap-3 py-3">
                <span className="flex w-20 shrink-0 items-center gap-1.5 pt-px text-xs text-muted-foreground">
                  <s.Icone size={15} style={{ color: s.cor }} aria-hidden />
                  {s.nome}
                </span>
                <div className="min-w-0 flex-1">
                  <p className="break-words text-[14px] tracking-[-0.224px]">
                    <span className="text-muted-foreground">T{t.id}</span> {t.titulo}
                  </p>
                  <p className="mt-0.5 text-xs text-muted-foreground">
                    {[SITUACAO[t.situacao], t.nome, t.projeto, plural(t.execucoes, 'execução', 'execuções'), duracao(t.segundos)].filter(Boolean).join(' · ')}
                  </p>
                  {t.motivos.length > 0 && <p className="mt-1 break-words text-[13px]">{t.motivos.join('. ')}.</p>}
                </div>
                <span className="shrink-0 pt-px text-[13px] tabular-nums">{t.gasto === null ? 'Sem medição' : dolar(t.gasto)}</span>
                <span className="flex w-[72px] shrink-0 justify-end">
                  {t.situacao === 'entregue' && (
                    <>
                      {voto(t, 1, `T${t.id}: ficou bom`, ThumbsUp)}
                      {voto(t, -1, `T${t.id}: ficou ruim`, ThumbsDown)}
                    </>
                  )}
                </span>
              </li>
            )
          })}
        </ul>
      )}
      {vistas.length > LISTA && (
        <button type="button" onClick={() => setTodas(!todas)} className={cn('mt-2 h-8 rounded-full px-4 text-[13px] text-muted-foreground hover:bg-surface-hover hover:text-foreground', foco)}>
          {todas ? 'Mostrar menos' : `Mostrar as ${n(vistas.length)}`}
        </button>
      )}
    </section>
  )
}

function Memoria({ m }: { m: PainelMetricas['memoria'] }): React.JSX.Element {
  const linhas: [string, string][] = [
    ['Notas que valem hoje', n(m.ativas)],
    ['Criadas no período', n(m.novas)],
    ['Entregues a um agente no período', n(m.usadas)],
    ['Nunca abertas por um agente', m.ativas ? `${n(m.nuncaUsadas)} (${porcento(m.nuncaUsadas, m.ativas)})` : '0'],
    ['Esperando a sua revisão', n(m.revisar)],
    ['Opinião dos agentes', m.uteis + m.ruins ? `${n(m.uteis)} úteis, ${n(m.ruins)} não` : 'Nenhuma ainda']
  ]
  if (m.buscas) linhas.push(['Buscas que não acharam nada', m.buscas[0] ? `${n(m.buscas[1])} de ${n(m.buscas[0])}` : 'Nenhuma busca'])
  return (
    <section aria-label="Memória" className={cartao}>
      <h2 className={titulo}>Memória do cérebro</h2>
      <dl className="mt-3 divide-y divide-hairline text-[13px]">
        {linhas.map(([nome, valor]) => (
          <div key={nome} className="flex justify-between gap-4 py-2">
            <dt className="text-muted-foreground">{nome}</dt>
            <dd className="text-right tabular-nums">{valor}</dd>
          </div>
        ))}
      </dl>
    </section>
  )
}

function Modelos({ modelos }: { modelos: [string, number][] }): React.JSX.Element {
  const max = Math.max(...modelos.map((m) => m[1]), 0)
  return (
    <section aria-label="Gasto por modelo" className={cartao}>
      <h2 className={titulo}>Gasto por modelo</h2>
      {modelos.length === 0 ? (
        <p className={cn(nota, 'mt-1')}>Aparece depois da próxima resposta de um agente.</p>
      ) : (
        <ul className="mt-4 space-y-2.5 text-[13px]">
          {modelos.map(([id, v]) => (
            <li key={id} className="grid grid-cols-[6.5rem_1fr_5.5rem] items-center gap-3">
              <span className="truncate" title={id}>{nomeDoModelo(id)}</span>
              <span aria-hidden className="h-2">
                <span className="block h-full min-w-0.5 rounded-r-[4px] bg-unread" style={{ width: `${max ? (v / max) * 100 : 0}%` }} />
              </span>
              <span className="text-right tabular-nums text-muted-foreground">{dolar(v)}</span>
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}

/** Quanto os agentes gastam, o que entregam e com que qualidade. */
export function MetricsView(): React.JSX.Element {
  const [periodo, setPeriodo] = useState<number | null>(30)
  const [projeto, setProjeto] = useState<string | null>(null)
  const [dados, setDados] = useState<PainelMetricas | null>(null)
  const [erro, setErro] = useState<string | null>(null)
  const [carregando, setCarregando] = useState(true)
  const pedido = useRef(0)

  const carregar = useCallback(() => {
    const este = ++pedido.current
    setCarregando(true)
    metricas
      .painel(periodo, projeto)
      .then((d) => {
        if (este !== pedido.current) return
        setDados(d)
        setErro(null)
      })
      .catch((e) => este === pedido.current && setErro(String(e)))
      .finally(() => este === pedido.current && setCarregando(false))
  }, [periodo, projeto])

  useEffect(carregar, [carregar])

  // Uma resposta acabou de terminar: os números mudaram.
  useEffect(() => {
    const un = agente.ouvir((e) => {
      if (e.tipo === 'fim') carregar()
    })
    return () => {
      void un.then((f) => f())
    }
  }, [carregar])

  const avaliar = (id: number, v: 1 | -1 | null): void => {
    metricas
      .avaliar(id, v)
      .then(carregar)
      .catch((e) => setErro(String(e)))
  }

  const avaliarPedido = (id: string, v: 1 | -1 | null): void => {
    metricas
      .avaliarPedido(id, v)
      .then(carregar)
      .catch((e) => setErro(String(e)))
  }

  const t = dados?.total
  const antes = dados?.antes
  const comparar = (agora: number, era: number | undefined, escrever: (v: number) => string): string | null => {
    if (era === undefined || (agora === 0 && era === 0)) return null
    return `${escrever(era)} no período anterior`
  }

  return (
    <div className="h-full overflow-y-auto px-6 pb-10 pt-4">
      <div className="mx-auto max-w-5xl space-y-4">
        <header className="pr-10">
          <h1 className="text-[21px] font-semibold tracking-[-0.4px]">Métricas</h1>
          <p className={cn(nota, 'mt-0.5')}>Quanto os agentes gastam, o que entregam e com que qualidade.</p>
        </header>
        <div className="flex flex-wrap items-center gap-2">
          <Botoes rotulo="Período" itens={PERIODOS} valor={periodo} onMudar={setPeriodo} />
          <select
            aria-label="Projeto"
            value={projeto ?? ''}
            onChange={(e) => setProjeto(e.target.value || null)}
            className={cn('h-8 max-w-56 rounded-full border border-hairline bg-popover px-3 text-[13px]', foco)}
          >
            <option value="">Todos os projetos</option>
            {(dados?.projetos ?? []).map((p) => (
              <option key={p} value={p}>{p}</option>
            ))}
          </select>
          <IconButton label="Atualizar" onClick={carregar}>
            <RefreshCw size={15} />
          </IconButton>
        </div>

        {erro && <p role="alert" className="text-sm text-destructive">Erro: {erro}</p>}
        {!dados && !erro && <p role="status" className="text-sm text-muted-foreground">Carregando…</p>}
        {dados && t && (
          <div aria-busy={carregando} className={cn('space-y-4 transition-opacity duration-200', carregando && 'opacity-60')}>
            <Avisos dados={dados} />
            <dl className="grid grid-cols-2 gap-3 md:grid-cols-3">
              <Numero
                rotulo="Gasto estimado"
                valor={t.execucoes > 0 && t.semMedicao === t.execucoes ? '–' : dolar(t.gasto)}
                detalhe={comparar(t.gasto, antes?.gasto, dolar) ?? (t.semMedicao ? 'Sem medição ainda' : 'Preço de tabela da API')}
              />
              <Numero
                rotulo="Tarefas entregues"
                valor={n(t.entregues)}
                detalhe={comparar(t.entregues, antes?.entregues, n) ?? 'Nenhuma ainda'}
              />
              <Numero rotulo="Saíram boas" valor={t.encerradas ? porcento(t.boas, t.encerradas) : '–'} detalhe={t.encerradas ? `${n(t.boas)} de ${n(t.encerradas)} encerradas` : 'Nenhuma tarefa encerrada'} />
              <Numero rotulo="Gasto sem entrega" valor={t.gasto > 0 ? porcento(t.perdido, t.gasto) : '–'} detalhe={t.gasto > 0 ? `${dolar(t.perdido)} em falha ou tarefa parada` : 'Sem medição ainda'} />
              <Numero rotulo="Execuções com falha" valor={n(t.falhas)} detalhe={`De ${plural(t.execucoes, 'execução', 'execuções')}`} />
              <Numero rotulo="Testes que falharam" valor={n(t.testesFalhos)} detalhe={`De ${plural(t.testes, 'visto pelo app', 'vistos pelo app')}`} />
            </dl>
            <Pedidos pedidos={dados.pedidos} onAvaliar={avaliarPedido} />
            <PorDia dados={dados} periodo={periodo} />
            {dados.agentes.length > 0 && <Agentes agentes={dados.agentes} />}
            <Tarefas tarefas={dados.tarefas} onAvaliar={avaliar} />
            <div className="grid grid-cols-[repeat(auto-fit,minmax(min(320px,100%),1fr))] items-start gap-4">
              <Memoria m={dados.memoria} />
              <Modelos modelos={dados.modelos} />
            </div>
            <p className="text-xs leading-relaxed text-muted-foreground">
              O gasto é uma estimativa pelo preço de tabela da API. No plano mensal você não paga esse valor: use para comparar agentes e tarefas.
              {t.semMedicao > 0 && ` ${plural(t.semMedicao, 'execução ficou', 'execuções ficaram')} fora da conta, por não ter tokens guardados ou por usar um modelo sem preço conhecido.`}
            </p>
          </div>
        )}
      </div>
    </div>
  )
}
