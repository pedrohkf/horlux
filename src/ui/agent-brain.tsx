import { useCallback, useEffect, useRef, useState } from 'react'
import { BookOpen, Brain, ChevronRight, Pencil, Puzzle, ScrollText, X, type LucideIcon } from 'lucide-react'
import { cerebroDb, guardarRascunhos, mudou, rascunhosDe, type ArquivoDoCerebro, type PastaDoCerebro, type Rascunho } from '../pets/cerebro'
import type { Membro } from '../pets/types'
import { cn } from '../lib/utils'
import { CodeText } from './code-text'
import { ConfirmDialog, type Confirmacao } from './confirm-dialog'

interface Props {
  /** Id do time. */
  time: string
  membro: Membro
  /** Quando muda, relê: o agente pode ter guardado algo novo. */
  sinal: string
}

const PASTAS: { id: PastaDoCerebro; nome: string; vazia: string; cor: string; Icone: LucideIcon }[] = [
  { id: 'instrucoes', nome: 'Instruções', vazia: '', cor: '#8b5cf6', Icone: ScrollText },
  { id: 'skills', nome: 'Skills', vazia: 'Não usa skills', cor: '#0a84ff', Icone: Puzzle },
  { id: 'memorias', nome: 'Memórias', vazia: 'Ainda não guardou nada', cor: '#e0457b', Icone: Brain },
  { id: 'documentos', nome: 'Documentos', vazia: 'Nenhum para ele ler', cor: '#c77700', Icone: BookOpen }
]
const ROLAGEM = 'overflow-y-auto [scrollbar-color:rgb(255_255_255/0.22)_transparent] [scrollbar-width:thin]'
const FOCO = 'outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-unread/60'
const BOTAO = 'h-7 shrink-0 rounded-md px-2.5 outline-none transition-colors focus-visible:ring-2 focus-visible:ring-unread/60 disabled:opacity-50'

function IconeDaPasta({ pasta }: { pasta: PastaDoCerebro }): React.JSX.Element {
  const { cor, Icone } = PASTAS.find((p) => p.id === pasta)!
  return (
    <span aria-hidden className="grid size-[18px] shrink-0 place-items-center rounded-[5px] text-white" style={{ backgroundColor: cor }}>
      <Icone size={11} strokeWidth={2.25} />
    </span>
  )
}

/** Tudo o que um membro do time carrega, como uma pasta de arquivos que dá para ler e editar. */
export function AgentBrain({ time, membro, sinal }: Props): React.JSX.Element {
  const [arquivos, setArquivos] = useState<ArquivoDoCerebro[] | null>(null)
  const [rascunhos, setRascunhos] = useState(() => rascunhosDe(membro.id))
  const [abas, setAbas] = useState(() => [...new Set(['papel', ...Object.keys(rascunhosDe(membro.id))])])
  const [ativa, setAtiva] = useState('papel')
  const [fechadas, setFechadas] = useState<PastaDoCerebro[]>([])
  const [pedido, setPedido] = useState<Confirmacao | null>(null)
  const [erro, setErro] = useState<string | null>(null)
  const [salvando, setSalvando] = useState(false)
  const caixa = useRef<HTMLDivElement>(null)
  const area = useRef<HTMLTextAreaElement>(null)

  const reler = useCallback(
    () =>
      cerebroDb
        .abrir(time, membro.papel)
        .then(setArquivos)
        .catch((e) => setErro(String(e))),
    [time, membro.papel]
  )
  useEffect(() => void reler(), [reler, sinal])

  const arquivo = arquivos?.find((a) => a.id === ativa)
  const rascunho = rascunhos[ativa] as Rascunho | undefined
  const abertas = abas.flatMap((id) => arquivos?.find((a) => a.id === id) ?? [])

  const rascunhar = (id: string, r: Rascunho | null): void => {
    const novo = { ...rascunhosDe(membro.id) }
    if (r) novo[id] = r
    else delete novo[id]
    guardarRascunhos(membro.id, novo)
    setRascunhos(novo)
  }

  const abrir = (id: string): void => {
    setErro(null)
    setAtiva(id)
    setAbas((l) => (l.includes(id) ? l : [...l, id]))
  }
  const tirarAba = (id: string): void => {
    rascunhar(id, null)
    const i = abas.indexOf(id)
    const resto = abas.filter((a) => a !== id)
    setAbas(resto)
    if (id === ativa) setAtiva(resto[Math.max(0, i - 1)] ?? '')
    setErro(null)
  }

  const descartar = (a: ArquivoDoCerebro, depois: () => void): void => {
    if (!mudou(rascunhos[a.id])) return depois()
    setPedido({ titulo: `Descartar as mudanças em ${a.nome}?`, texto: 'O que você escreveu e não salvou será perdido.', acao: 'Descartar', perigo: true, onSim: depois })
  }

  const editar = (a: ArquivoDoCerebro, texto = a.texto): void =>
    setPedido({ titulo: `Tem certeza que quer editar ${a.nome}?`, texto: `${a.aviso} Nada muda até você salvar.`, acao: 'Editar', onSim: () => rascunhar(a.id, { antes: a.texto, texto }) })

  const salvar = (): void => {
    if (!arquivo || !rascunho || salvando) return
    if (!mudou(rascunho)) return rascunhar(arquivo.id, null)
    const { id, nome, aviso } = arquivo
    const gravar = async (): Promise<void> => {
      setSalvando(true)
      setErro(null)
      try {
        await cerebroDb.salvar(time, membro.papel, id, rascunho.antes, rascunho.texto)
        await reler()
        rascunhar(id, null)
      } catch (e) {
        setErro(String(e))
      } finally {
        setSalvando(false)
      }
    }
    setPedido({ titulo: `Tem certeza que quer salvar ${nome}?`, texto: `${aviso} Começa a valer na próxima vez que ele trabalhar.`, acao: 'Salvar', onSim: () => void gravar() })
  }

  return (
    <div
      ref={caixa}
      tabIndex={-1}
      onKeyDown={(e) => {
        if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
          e.preventDefault()
          salvar()
        } else if (e.key === 'Escape' && e.target === area.current) {
          // O primeiro Esc só sai da escrita; o segundo fecha o terminal.
          e.stopPropagation()
          caixa.current?.focus()
        }
      }}
      className="flex min-h-0 flex-1 flex-col text-[13px] outline-none @2xl:flex-row"
    >
      <nav aria-label={`Cérebro de ${membro.nome}`} className={cn(ROLAGEM, 'max-h-[38%] shrink-0 border-b border-white/8 py-2 @2xl:max-h-none @2xl:w-60 @2xl:border-b-0 @2xl:border-r')}>
        {arquivos &&
          PASTAS.map((p) => {
            const dentro = arquivos.filter((a) => a.pasta === p.id)
            const aberta = !fechadas.includes(p.id)
            return (
              <section key={p.id} aria-label={p.nome}>
                <button
                  type="button"
                  aria-expanded={aberta}
                  onClick={() => setFechadas((f) => (aberta ? [...f, p.id] : f.filter((x) => x !== p.id)))}
                  className={cn('flex h-8 w-full items-center gap-1.5 px-3 text-left text-white/75 transition-colors hover:text-white', FOCO)}
                >
                  <ChevronRight aria-hidden size={14} className={cn('shrink-0 text-white/50 transition-transform motion-reduce:transition-none', aberta && 'rotate-90')} />
                  <span className="flex-1">{p.nome}</span>
                  <span className="text-xs tabular-nums text-white/50">{dentro.length}</span>
                </button>
                {aberta && dentro.length === 0 && <p className="pb-1.5 pl-[33px] pr-3 text-xs text-white/50">{p.vazia}</p>}
                {aberta &&
                  dentro.map((a) => (
                    <button
                      key={a.id}
                      type="button"
                      title={a.nome}
                      aria-current={a.id === ativa || undefined}
                      onClick={() => abrir(a.id)}
                      className={cn('flex h-[30px] w-full items-center gap-2 pl-[33px] pr-3 text-left transition-colors', FOCO, a.id === ativa ? 'bg-white/10 text-white' : 'text-white/70 hover:bg-white/5 hover:text-white')}
                    >
                      <IconeDaPasta pasta={p.id} />
                      <span className="min-w-0 flex-1 truncate">{a.nome}</span>
                      {mudou(rascunhos[a.id]) && <Ponto />}
                    </button>
                  ))}
              </section>
            )
          })}
      </nav>

      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        {abertas.length > 0 && (
          <div className="flex h-10 shrink-0 overflow-x-auto border-b border-white/8 [scrollbar-width:none]">
            {abertas.map((a) => (
              <div key={a.id} className={cn('group flex max-w-56 shrink-0 items-center border-r border-white/8 pr-1.5', a.id === ativa ? 'bg-white/[0.07] text-white' : 'text-white/60 hover:text-white')}>
                <button type="button" title={a.nome} aria-current={a.id === ativa || undefined} onClick={() => abrir(a.id)} className={cn('flex h-full min-w-0 items-center gap-2 pl-3 pr-1.5', FOCO)}>
                  <IconeDaPasta pasta={a.pasta} />
                  <span className="truncate">{a.nome}</span>
                  {mudou(rascunhos[a.id]) && <Ponto />}
                </button>
                <button type="button" aria-label={`Fechar ${a.nome}`} onClick={() => descartar(a, () => tirarAba(a.id))} className={cn('grid size-6 shrink-0 place-items-center rounded-md text-white/50 hover:bg-white/10 hover:text-white', FOCO)}>
                  <X size={13} />
                </button>
              </div>
            ))}
          </div>
        )}

        <div key={ativa} className={cn(ROLAGEM, 'min-h-0 flex-1')}>
          {arquivo ? (
            rascunho || arquivo.texto ? (
              <CodeText texto={rascunho?.texto ?? arquivo.texto} rotulo={`Editar ${arquivo.nome}`} area={area} onMudar={rascunho && !salvando ? (texto) => rascunhar(arquivo.id, { ...rascunho, texto }) : undefined} />
            ) : (
              <p className="p-5 text-white/55">Vazio. Clique em Editar para escrever algo que o time inteiro deve seguir.</p>
            )
          ) : (
            arquivos && <p className="p-5 text-white/55">Escolha um arquivo para ver o que {membro.nome} tem.</p>
          )}
        </div>

        {erro && (
          <p role="alert" className="shrink-0 border-t border-white/8 px-4 py-2 text-red-300">
            {erro}
          </p>
        )}
        {arquivo && (
          <footer className="flex min-h-11 shrink-0 items-center gap-1.5 border-t border-white/8 py-1.5 pl-4 pr-2 text-xs">
            <p title={arquivo.nota} className="min-w-0 flex-1 truncate text-white/60">
              {rascunho ? (mudou(rascunho) ? 'Não salvo' : 'Editando') : arquivo.nota}
            </p>
            {rascunho ? (
              <>
                <button type="button" disabled={salvando} onClick={() => descartar(arquivo, () => { rascunhar(arquivo.id, null); setErro(null) })} className={cn(BOTAO, 'text-white/70 hover:bg-white/10 hover:text-white')}>
                  {mudou(rascunho) ? 'Descartar' : 'Cancelar'}
                </button>
                <button type="button" disabled={salvando || !mudou(rascunho)} onClick={salvar} className={cn(BOTAO, 'bg-white font-medium text-black')}>
                  {salvando ? 'Salvando' : 'Salvar'} <kbd className="ml-1 font-sans font-normal text-black/60">Ctrl S</kbd>
                </button>
              </>
            ) : arquivo.editavel ? (
              <>
                {arquivo.original !== null && (
                  <button type="button" onClick={() => editar(arquivo, arquivo.original!)} className={cn(BOTAO, 'text-white/70 hover:bg-white/10 hover:text-white')}>
                    Trazer o original
                  </button>
                )}
                <button type="button" onClick={() => editar(arquivo)} className={cn(BOTAO, 'flex items-center gap-1.5 bg-white/10 text-white hover:bg-white/15')}>
                  <Pencil aria-hidden size={12} /> Editar
                </button>
              </>
            ) : (
              <span className="shrink-0 px-2 text-white/50">Só leitura</span>
            )}
          </footer>
        )}
      </div>
      <ConfirmDialog pedido={pedido} onFechar={() => setPedido(null)} onFocar={() => (area.current ?? caixa.current)?.focus({ preventScroll: true })} />
    </div>
  )
}

function Ponto(): React.JSX.Element {
  return <span role="img" aria-label="Não salvo" title="Não salvo" className="size-[7px] shrink-0 rounded-full bg-amber-300" />
}
