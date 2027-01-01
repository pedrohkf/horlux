import { useCallback, useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { ChevronDown, FileText, ImageIcon, ImagePlus, Plus, Trash2, Upload, X } from 'lucide-react'
import { cn } from '../lib/utils'
import type { Pet } from '../pets/types'
import { IconButton } from './icon-button'
import { Markdown } from './markdown'
import { RefsFolder } from './refs-folder'

interface DesignRef {
  id: number
  nome: string
  escopo: string
  /** Projeto dono; `null` vale para todos. */
  projeto: string | null
  resumo: string
  conteudo: string
  atualizadaEm: string
  acessos: number
  /** Caminhos das imagens no disco. */
  imagens: string[]
}

/** Imagem como o Rust recebe: conteúdo em base64 (botão) ou caminho (arraste). */
interface ImagemEntrada {
  nome: string
  dados?: string
  caminho?: string
}

const refs = {
  listar: () => invoke<DesignRef[]>('refs_list'),
  salvar: (nome: string, projeto: string, conteudo: string, origem?: string, imagens: ImagemEntrada[] = []) =>
    invoke<number>('refs_save', { nome, projeto: projeto || null, conteudo, origem: origem ?? null, imagens }),
  mover: (id: number, projeto: string) => invoke<void>('refs_mover', { id, projeto: projeto || null }),
  remover: (id: number) => invoke<void>('refs_remove', { id }),
  imagem: (caminho: string) => invoke<string>('refs_imagem', { caminho }),
  lerTexto: (caminho: string) => invoke<[string, string]>('refs_ler_arquivo', { caminho }).then(([, t]) => t)
}

const ACEITOS = '.md,.markdown,.txt,.png,.jpg,.jpeg,.webp,.gif'
const MAX_TEXTO = 512 * 1024
const MAX_IMAGEM = 10 * 1024 * 1024
const MAX_IMAGENS = 12
const E_TEXTO = /\.(md|markdown|txt)$/i
const E_IMAGEM = /\.(png|jpe?g|webp|gif)$/i
const SECAO_IMAGENS = '## Imagens de referência'

/** Um arquivo a importar, venha ele como `File` (botão) ou caminho (arraste). */
type Importado =
  | { tipo: 'texto'; nome: string; ler: () => Promise<string> }
  | { tipo: 'imagem'; nome: string; entrada: () => Promise<ImagemEntrada>; previa: () => Promise<string> }
  | { tipo: 'outro'; nome: string }

interface ImagemNoForm {
  id: string
  nome: string
  previa: string
  entrada: ImagemEntrada
}

const lerComoDataUrl = (f: File): Promise<string> =>
  new Promise((ok, falha) => {
    const r = new FileReader()
    r.onload = () => ok(String(r.result))
    r.onerror = () => falha(new Error(`Não consegui ler ${f.name}`))
    r.readAsDataURL(f)
  })

const deArquivos = (fl: FileList | File[]): Importado[] =>
  Array.from(fl).map((f): Importado => {
    if (E_TEXTO.test(f.name))
      return {
        tipo: 'texto',
        nome: f.name,
        ler: async () => {
          if (f.size > MAX_TEXTO) throw new Error(`Arquivo grande demais (máx. 512 KB): ${f.name}`)
          return f.text()
        }
      }
    if (E_IMAGEM.test(f.name)) {
      let url: Promise<string> | null = null
      const dataUrl = (): Promise<string> => {
        if (f.size > MAX_IMAGEM) return Promise.reject(new Error(`Imagem grande demais (máx. 10 MB): ${f.name}`))
        return (url ??= lerComoDataUrl(f))
      }
      return {
        tipo: 'imagem',
        nome: f.name,
        previa: dataUrl,
        entrada: async () => ({ nome: f.name, dados: (await dataUrl()).split(',')[1] ?? '' })
      }
    }
    return { tipo: 'outro', nome: f.name }
  })

/**
 * Arquivos arrastados para a janela: o Tauri captura o arraste e entrega os
 * caminhos (o `drop` do HTML não recebe nada), então o Rust lê cada um.
 */
const deCaminhos = (caminhos: string[]): Importado[] =>
  caminhos.map((caminho): Importado => {
    const nome = caminho.split(/[\\/]/).pop() ?? caminho
    if (E_TEXTO.test(nome)) return { tipo: 'texto', nome, ler: () => refs.lerTexto(caminho) }
    if (E_IMAGEM.test(nome))
      return { tipo: 'imagem', nome, previa: () => refs.imagem(caminho), entrada: async () => ({ nome, caminho }) }
    return { tipo: 'outro', nome }
  })

const nomeDoArquivo = (n: string): string =>
  n
    .replace(/\.[^.]+$/, '')
    .replace(/[-_]+/g, ' ')
    .trim()

/** O texto da ref sem a seção que lista os caminhos das imagens (elas aparecem como miniaturas). */
const semSecaoDeImagens = (c: string): string => {
  const i = c.indexOf(SECAO_IMAGENS)
  return i < 0 ? c : c.slice(0, i).trim()
}

function Miniatura({ caminho }: { caminho: string }): React.JSX.Element {
  const [src, setSrc] = useState<string | null>(null)
  const [falhou, setFalhou] = useState(false)
  useEffect(() => {
    refs
      .imagem(caminho)
      .then(setSrc)
      .catch(() => setFalhou(true))
  }, [caminho])
  const nome = caminho.split(/[\\/]/).pop()
  if (falhou)
    return (
      <span className="flex aspect-square items-center justify-center rounded-xl bg-surface-selected p-2 text-center text-[11px] text-muted-foreground">
        Imagem não encontrada
      </span>
    )
  return src ? (
    <img src={src} alt={nome} title={nome} className="aspect-square w-full rounded-xl object-cover" />
  ) : (
    <span className="block aspect-square animate-pulse rounded-xl bg-surface-selected" />
  )
}

/** Projeto do Designer: atende todos, então não tem refs próprias. */
const PROJETO_DO_DESIGNER = 'design'
const CAMPO_PROJETO = 'h-8 min-w-0 flex-1 rounded-lg border border-hairline bg-background px-2 text-[13px] text-foreground outline-none focus-visible:ring-2 focus-visible:ring-unread/60'

interface Props {
  agentes: Pet[]
  /** Projeto da conversa aberta: a pasta já abre nele. */
  projetoAtual?: string
  onFechar: () => void
}

/**
 * Pasta de referências de design. Cada ref vira uma memória do cérebro
 * (projeto `design`, escopo `ref:<nome>`) que o Designer e os agentes de front consultam.
 * Pode ter texto, imagens ou os dois; as imagens ficam em `~/.horlux/refs/`.
 * Cada ref vale para um projeto ou para todos: um time só acha as do projeto dele.
 * A pasta fechada é a capa; clicar nela abre a lista.
 */
export function RefsPanel({ agentes, projetoAtual, onFechar }: Props): React.JSX.Element {
  const inicial = projetoAtual && projetoAtual !== PROJETO_DO_DESIGNER ? projetoAtual : ''
  /** Projeto à mostra; vazio mostra tudo. */
  const [filtro, setFiltro] = useState(inicial)
  /** Para quem vai a ref nova; vazio vale para todos. */
  const [destino, setDestino] = useState(inicial)
  const [aberta, setAberta] = useState(false)
  const [lista, setLista] = useState<DesignRef[]>([])
  const [erro, setErro] = useState<string | null>(null)
  const [aviso, setAviso] = useState<string | null>(null)
  const [criando, setCriando] = useState(false)
  const [nome, setNome] = useState('')
  const [texto, setTexto] = useState('')
  const [imagens, setImagens] = useState<ImagemNoForm[]>([])
  const [origem, setOrigem] = useState<string | undefined>()
  const [salvando, setSalvando] = useState(false)
  const [vendo, setVendo] = useState<number | null>(null)
  const [arrastando, setArrastando] = useState(false)
  const arquivos = useRef<HTMLInputElement>(null)
  const painel = useRef<HTMLElement>(null)
  // O ouvinte do arraste é registrado uma vez; a função de importar muda a cada render.
  const importarRef = useRef<(itens: Importado[]) => Promise<void>>(async () => {})

  const carregar = useCallback(() => {
    refs
      .listar()
      .then(setLista)
      .catch((e) => setErro(String(e)))
  }, [])

  useEffect(carregar, [carregar])

  useEffect(() => {
    const aoTeclar = (e: KeyboardEvent): void => {
      if (e.key === 'Escape') onFechar()
    }
    window.addEventListener('keydown', aoTeclar)
    return () => window.removeEventListener('keydown', aoTeclar)
  }, [onFechar])

  useEffect(() => {
    setFiltro(inicial)
  }, [inicial])

  // Fora de um rascunho, a ref nova vai para o projeto à mostra.
  useEffect(() => {
    if (!criando) setDestino(filtro)
  }, [filtro, criando])

  const projetos = [...new Set([...agentes.map((a) => a.projeto), ...lista.flatMap((r) => r.projeto ?? [])])].filter((p) => p && p !== PROJETO_DO_DESIGNER).sort((a, b) => a.localeCompare(b, 'pt-BR'))
  const opcoes = projetos.map((p) => {
    const nomes = agentes.filter((a) => a.projeto === p).map((a) => a.nome)
    return (
      <option key={p} value={p}>
        {nomes.length ? `${p} (${nomes.join(', ')})` : p}
      </option>
    )
  })
  const visiveis = lista.filter((r) => !filtro || !r.projeto || r.projeto === filtro)

  const avisar = (msg: string): void => {
    setAviso(msg)
    window.setTimeout(() => setAviso(null), 2600)
  }

  const limparForm = (): void => {
    setCriando(false)
    setNome('')
    setTexto('')
    setImagens([])
    setOrigem(undefined)
  }

  const podeSalvar = !salvando && nome.trim().length > 0 && (texto.trim().length > 0 || imagens.length > 0)

  const salvar = async (): Promise<void> => {
    if (!podeSalvar) return
    setSalvando(true)
    setErro(null)
    try {
      await refs.salvar(
        nome.trim(),
        destino,
        texto,
        origem,
        imagens.map((i) => i.entrada)
      )
      avisar(`"${nome.trim()}" guardada na pasta`)
      limparForm()
      carregar()
    } catch (e) {
      setErro(String(e))
    } finally {
      setSalvando(false)
    }
  }

  /**
   * Imagens sempre vão para o formulário (para dar nome e conferir).
   * Texto: um arquivo vai para o formulário; vários sem imagem são guardados direto.
   */
  const importar = async (itens: Importado[]): Promise<void> => {
    if (itens.length === 0) {
      setErro('Não recebi nenhum arquivo. Tente o botão "Importar".')
      return
    }
    const textos = itens.filter((f) => f.tipo === 'texto')
    const imgs = itens.filter((f) => f.tipo === 'imagem')
    const outros = itens.filter((f) => f.tipo === 'outro')
    if (textos.length === 0 && imgs.length === 0) {
      setErro(`Só .md, .txt ou imagens (recebi: ${outros.map((f) => f.nome).join(', ')})`)
      return
    }
    setErro(outros.length ? `Ignorei (formato não aceito): ${outros.map((f) => f.nome).join(', ')}` : null)
    setAberta(true)
    try {
      const lidos = await Promise.all(textos.map(async (f) => ({ nome: f.nome, texto: await f.ler() })))
      if (imgs.length === 0 && lidos.length > 1) {
        for (const f of lidos) await refs.salvar(nomeDoArquivo(f.nome), destino, f.texto, f.nome)
        avisar(`${lidos.length} referências guardadas`)
        carregar()
        return
      }
      if (imagens.length + imgs.length > MAX_IMAGENS) throw new Error(`No máximo ${MAX_IMAGENS} imagens por referência`)
      const novas = await Promise.all(
        imgs.map(async (f) => ({
          id: `${Date.now()}-${Math.random().toString(36).slice(2)}`,
          nome: f.nome,
          previa: await f.previa(),
          entrada: await f.entrada()
        }))
      )
      setImagens((atual) => [...atual, ...novas])
      if (lidos.length) {
        setTexto((t) => [t.trim(), ...lidos.map((l) => l.texto.trim())].filter(Boolean).join('\n\n'))
        setOrigem(lidos.map((l) => l.nome).join(', '))
      }
      setNome((n) => n || nomeDoArquivo((lidos[0] ?? novas[0])?.nome ?? ''))
      setCriando(true)
    } catch (e) {
      setErro(String(e))
    }
  }

  importarRef.current = importar

  // Arraste nativo do Tauri. A posição vem em pixels físicos; só conta o que
  // cai em cima deste painel (soltar na conversa continua sendo da conversa).
  useEffect(() => {
    const dentro = (x: number, y: number): boolean => {
      const r = painel.current?.getBoundingClientRect()
      const k = window.devicePixelRatio || 1
      return !!r && x / k >= r.left && x / k <= r.right && y / k >= r.top && y / k <= r.bottom
    }
    const un = getCurrentWebview().onDragDropEvent(({ payload: p }) => {
      if (p.type === 'leave') return setArrastando(false)
      const sobre = dentro(p.position.x, p.position.y)
      if (p.type === 'drop') {
        setArrastando(false)
        if (sobre) void importarRef.current(deCaminhos(p.paths))
      } else {
        setArrastando(sobre)
      }
    })
    return () => {
      void un.then((f) => f())
    }
  }, [])

  const mover = async (r: DesignRef, projeto: string): Promise<void> => {
    try {
      await refs.mover(r.id, projeto)
      avisar(`"${r.nome}" agora vale para ${projeto || 'todos os projetos'}`)
    } catch (e) {
      setErro(String(e))
    }
    carregar()
  }

  const remover = async (r: DesignRef): Promise<void> => {
    try {
      await refs.remover(r.id)
      if (vendo === r.id) setVendo(null)
      avisar(`"${r.nome}" saiu da pasta`)
      carregar()
    } catch (e) {
      setErro(String(e))
    }
  }

  const botaoSecundario =
    'inline-flex h-8 items-center gap-1.5 rounded-full bg-surface-selected px-3.5 text-[13px] outline-none transition-colors hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60'

  return (
    <aside
      aria-label="Referências de design"
      ref={painel}
      className="relative z-10 flex min-h-0 w-[min(440px,60%)] shrink-0 flex-col border-l border-hairline bg-background"
    >
      <header className="flex h-12 shrink-0 items-center gap-2 border-b border-hairline pl-4 pr-12">
        <h2 className="text-sm font-semibold tracking-[-0.224px]">Referências</h2>
        <span className="text-[13px] text-muted-foreground">{visiveis.length}</span>
        <IconButton label="Fechar (Esc)" onClick={onFechar} className="ml-auto">
          <X size={16} />
        </IconButton>
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto">
        <button
          type="button"
          onClick={() => setAberta((v) => !v)}
          aria-expanded={aberta}
          aria-label={aberta ? 'Fechar a pasta' : 'Abrir a pasta de referências'}
          className={cn(
            'group mx-auto block rounded-3xl outline-none transition-all duration-500 ease-[var(--ease-spring)] focus-visible:ring-2 focus-visible:ring-unread/60',
            aberta ? 'mt-3 w-40' : 'mt-10 w-72 hover:scale-[1.02] active:scale-[0.99]',
            arrastando && 'scale-105'
          )}
        >
          <RefsFolder aberta={aberta || arrastando} />
        </button>

        {!aberta ? (
          <p className="mt-4 px-8 text-center text-[13px] leading-5 text-muted-foreground">
            {visiveis.length === 0
              ? 'A pasta está vazia. Clique para abrir e guardar a primeira referência, ou arraste .md e imagens para cá.'
              : `${visiveis.length} ${visiveis.length === 1 ? 'referência guardada' : 'referências guardadas'}. Clique na pasta para ver.`}
          </p>
        ) : (
          <div className="px-4 pb-6 pt-3">
            <label className="mb-3 flex items-center gap-2 text-[13px] text-muted-foreground">
              Mostrar
              <select value={filtro} onChange={(e) => setFiltro(e.target.value)} className={CAMPO_PROJETO}>
                <option value="">Tudo</option>
                {opcoes}
              </select>
            </label>
            <div className="mb-3 flex items-center gap-2">
              <button
                type="button"
                onClick={() => setCriando(true)}
                className="inline-flex h-8 items-center gap-1.5 rounded-full bg-foreground px-3.5 text-[13px] font-medium text-background outline-none transition-opacity hover:opacity-90 focus-visible:ring-2 focus-visible:ring-unread/60"
              >
                <Plus size={15} /> Nova referência
              </button>
              <button type="button" onClick={() => arquivos.current?.click()} className={botaoSecundario}>
                <Upload size={14} /> Importar
              </button>
              <input
                ref={arquivos}
                type="file"
                accept={ACEITOS}
                multiple
                hidden
                onChange={(e) => {
                  if (e.target.files) void importar(deArquivos(e.target.files))
                  e.target.value = ''
                }}
              />
            </div>

            {criando && (
              <div className="mb-4 rounded-2xl border border-hairline bg-surface p-3">
                <input
                  value={nome}
                  onChange={(e) => setNome(e.target.value)}
                  placeholder="Assunto (ex.: Dashboard, Login, Estilo Apple)"
                  aria-label="Nome da referência"
                  autoFocus
                  className="mb-2 h-9 w-full rounded-xl border border-hairline bg-background px-3 text-sm outline-none focus:border-foreground/25"
                />
                <label className="mb-2 flex items-center gap-2 text-[13px] text-muted-foreground">
                  Vale para
                  <select value={destino} onChange={(e) => setDestino(e.target.value)} className={CAMPO_PROJETO}>
                    <option value="">Todos os projetos</option>
                    {opcoes}
                  </select>
                </label>
                <textarea
                  value={texto}
                  onChange={(e) => setTexto(e.target.value)}
                  placeholder="Cole aqui as regras, o DESIGN.md ou a análise da referência (opcional se houver imagens)…"
                  aria-label="Conteúdo da referência"
                  rows={imagens.length ? 4 : 8}
                  className="w-full resize-y rounded-xl border border-hairline bg-background px-3 py-2 font-mono text-[12px] leading-5 outline-none focus:border-foreground/25"
                />
                {origem && <p className="mt-1 text-xs text-muted-foreground">Importado de {origem}</p>}

                <div className="mt-2">
                  {imagens.length > 0 && (
                    <ul className="mb-2 grid grid-cols-4 gap-2" aria-label="Imagens da referência">
                      {imagens.map((img) => (
                        <li key={img.id} className="relative">
                          <img src={img.previa} alt={img.nome} title={img.nome} className="aspect-square w-full rounded-xl object-cover" />
                          <button
                            type="button"
                            aria-label={`Remover ${img.nome}`}
                            onClick={() => setImagens((l) => l.filter((x) => x.id !== img.id))}
                            className="absolute -right-1.5 -top-1.5 flex size-5 items-center justify-center rounded-full bg-foreground text-background outline-none focus-visible:ring-2 focus-visible:ring-unread/60"
                          >
                            <X size={11} strokeWidth={2.6} />
                          </button>
                        </li>
                      ))}
                    </ul>
                  )}
                  <button type="button" onClick={() => arquivos.current?.click()} className={botaoSecundario}>
                    <ImagePlus size={14} /> {imagens.length ? 'Mais imagens' : 'Adicionar imagens'}
                  </button>
                </div>

                <div className="mt-3 flex justify-end gap-2">
                  <button
                    type="button"
                    onClick={limparForm}
                    className="h-8 rounded-full px-3.5 text-[13px] text-muted-foreground outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60"
                  >
                    Cancelar
                  </button>
                  <button
                    type="button"
                    disabled={!podeSalvar}
                    onClick={() => void salvar()}
                    className="h-8 rounded-full bg-foreground px-3.5 text-[13px] font-medium text-background outline-none transition-opacity hover:opacity-90 focus-visible:ring-2 focus-visible:ring-unread/60 disabled:opacity-40"
                  >
                    {salvando ? 'Guardando…' : 'Guardar na pasta'}
                  </button>
                </div>
              </div>
            )}

            {visiveis.length === 0 && !criando ? (
              <p className="py-8 text-center text-[13px] text-muted-foreground">
                Nenhuma referência ainda. Cole um texto ou arraste .md e imagens.
              </p>
            ) : (
              <ul className="flex flex-col gap-2">
                {visiveis.map((r) => {
                  const aberto = vendo === r.id
                  const corpo = semSecaoDeImagens(r.conteudo)
                  const detalhes = [
                    r.projeto ?? 'todos os projetos',
                    corpo ? `${corpo.length.toLocaleString('pt-BR')} caracteres` : null,
                    r.imagens.length ? `${r.imagens.length} ${r.imagens.length === 1 ? 'imagem' : 'imagens'}` : null,
                    `usada ${r.acessos}×`
                  ].filter(Boolean)
                  const Icone = r.imagens.length && !corpo ? ImageIcon : FileText
                  return (
                    <li key={r.id} className="rounded-2xl border border-hairline bg-surface">
                      <div className="flex items-center gap-2 p-2 pl-3">
                        <button
                          type="button"
                          onClick={() => setVendo(aberto ? null : r.id)}
                          aria-expanded={aberto}
                          className="flex min-w-0 flex-1 items-center gap-2.5 rounded-lg text-left outline-none focus-visible:ring-2 focus-visible:ring-unread/60"
                        >
                          <Icone size={16} className="shrink-0 text-muted-foreground" />
                          <span className="min-w-0 flex-1">
                            <span className="block truncate text-sm font-medium">{r.nome}</span>
                            <span className="block truncate text-xs text-muted-foreground">{detalhes.join(' · ')}</span>
                          </span>
                          <ChevronDown
                            size={16}
                            className={cn('shrink-0 text-muted-foreground transition-transform', aberto && 'rotate-180')}
                          />
                        </button>
                        <IconButton label={`Tirar "${r.nome}" da pasta`} onClick={() => void remover(r)}>
                          <Trash2 size={15} />
                        </IconButton>
                      </div>
                      {aberto && (
                        <div className="max-h-[28rem] overflow-y-auto border-t border-hairline px-4 py-3 text-sm">
                          <label className="mb-3 flex items-center gap-2 text-[13px] text-muted-foreground">
                            Vale para
                            <select value={r.projeto ?? ''} onChange={(e) => void mover(r, e.target.value)} className={CAMPO_PROJETO}>
                              <option value="">Todos os projetos</option>
                              {opcoes}
                            </select>
                          </label>
                          {r.imagens.length > 0 && (
                            <div className={cn('grid grid-cols-3 gap-2', corpo && 'mb-3')}>
                              {r.imagens.map((c) => (
                                <Miniatura key={c} caminho={c} />
                              ))}
                            </div>
                          )}
                          {corpo && <Markdown texto={corpo} />}
                        </div>
                      )}
                    </li>
                  )
                })}
              </ul>
            )}
          </div>
        )}
      </div>

      {(erro || aviso) && (
        <div
          role={erro ? 'alert' : 'status'}
          className={cn(
            'mx-4 mb-4 flex items-start gap-2 rounded-xl px-3 py-2 text-[13px]',
            erro ? 'bg-destructive/12 text-destructive' : 'bg-surface-selected'
          )}
        >
          <span className="flex-1">{erro ?? aviso}</span>
          {erro && (
            <button type="button" aria-label="Fechar aviso" onClick={() => setErro(null)} className="opacity-70 hover:opacity-100">
              <X size={14} />
            </button>
          )}
        </div>
      )}

      {arrastando && (
        <div className="pointer-events-none absolute inset-2 rounded-3xl border-2 border-dashed border-unread/60 bg-unread/5" />
      )}
    </aside>
  )
}
