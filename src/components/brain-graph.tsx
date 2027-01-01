import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import ForceGraph2D, { type ForceGraphMethods } from 'react-force-graph-2d'
import { pedirArranjo } from '../lib/arranjo'
import { CURVA, TIPOS, desenharNo, ehCentro, tipoDe } from '../lib/desenho-grafo'
import { distanciaEmCasa, raioDoNo, voltarPraCasa, type NoNaTela, type Posicoes } from '../lib/forcas-grafo'
import { cn } from '../lib/utils'
import type { GraphNode, GraphView, Memory } from '../shared/types'
import type { Pet } from '../pets/types'
import { Dot } from '../ui/dot'
import { BrainDock } from './brain-dock'
import { BrainNote } from './brain-note'
import { BrainPulsos } from './brain-pulsos'

/** Até onde a câmera aproxima sozinha. */
const ZOOM_MAXIMO = 1.8
/** O grafo nasce um pouco encolhido e se abre até o lugar. 1 = sem movimento. */
const ENCOLHIDO = 0.88

/** Duração do acender e apagar em volta do foco. */
const TRANSICAO = 180
/** O que os controles que flutuam ocupam nas bordas: o grafo se enquadra no resto. */
const MARGEM = { topo: 72, base: 112, lado: 40, legenda: 216 }
/** Largura mínima da área para a legenda caber sem cobrir o grafo. */
const LARGURA_LEGENDA = 760
const LARGURA_NOTA = 340
/** Com mais vizinhas que isto acesas, só os centros mostram o nome. */
const MAX_NOMES = 14

/** Notas a mais em cada "Mostrar mais", e o teto: daí em diante, filtrar ajuda mais. */
const PARTE = 300
const MAX_NOTAS = 900
const numero = new Intl.NumberFormat('pt-BR')

const acao = 'pointer-events-auto rounded-full px-1 text-unread outline-none hover:underline focus-visible:ring-2 focus-visible:ring-unread/60'

const idDe = (x: unknown): string => (typeof x === 'object' && x !== null ? (x as { id: string }).id : String(x))

interface Props {
  pets?: Pet[]
  /** Nota já aberta ao entrar, vinda da pesquisa. */
  notaInicial?: number
}

export function BrainGraph({ pets: petsVivos = [], notaInicial }: Props): React.JSX.Element {
  // `petsVivos` muda a cada pedaço de resposta. O desenho só depende disto aqui, que quase nunca muda.
  const chavePets = petsVivos.map((p) => [p.id, p.nome, p.forma, p.cor].join('\u0001')).join('\u0002')
  const pets = useMemo(() => petsVivos, [chavePets]) // eslint-disable-line react-hooks/exhaustive-deps
  const [grafo, setGrafo] = useState<GraphView | null>(null)
  const [erro, setErro] = useState<string | null>(null)
  const [projeto, setProjeto] = useState('todos')
  const [agente, setAgente] = useState('todos')
  const [semSubstituidas, setSemSubstituidas] = useState(false)
  const [nota, setNota] = useState<Memory | null>(null)
  /** Nó sob o mouse, no grafo ou na lista de notas ligadas. */
  const [sobre, setSobre] = useState<string | null>(null)
  /** Tipo aceso pela legenda: fixo com o clique, de passagem com o mouse. */
  const [tipoFixo, setTipoFixo] = useState<string | null>(null)
  const [tipoSobre, setTipoSobre] = useState<string | null>(null)
  // Nomes embaixo dos nós (a escolha fica salva).
  const [mostrarTexto, setMostrarTexto] = useState<boolean>(() => {
    try {
      return localStorage.getItem('horlux:grafo-texto') !== '0'
    } catch {
      return true
    }
  })
  const alternarTexto = (ligado: boolean): void => {
    setMostrarTexto(ligado)
    try {
      localStorage.setItem('horlux:grafo-texto', ligado ? '1' : '0')
    } catch {
      // sem armazenamento: a escolha só não é lembrada
    }
  }
  const [tamanho, setTamanho] = useState({ w: 600, h: 400 })
  const caixa = useRef<HTMLDivElement>(null)

  const [limite, setLimite] = useState(PARTE)
  /** Só em volta desta nota. `seGrande`: apenas se o cérebro não couber inteiro na tela. */
  const [local, setLocal] = useState<{ id: number; seGrande: boolean } | null>(notaInicial === undefined ? null : { id: notaInicial, seGrande: true })
  const pedidoGrafo = useRef(0)
  const carregar = (): void => {
    const n = ++pedidoGrafo.current
    const query = {
      project: projeto === 'todos' ? null : projeto,
      agent: agente === 'todos' ? null : agente,
      hideSuperseded: semSubstituidas,
      limit: limite,
      focus: local?.id ?? null,
      focusIfLarge: local?.seGrande ?? false
    }
    invoke<GraphView>('brain_graph', { query })
      .then((g) => {
        if (n !== pedidoGrafo.current) return
        setVista(g.mode === 'local' ? `nota:${local?.id}` : g.mode === 'overview' ? 'geral' : `${projeto}|${agente}`)
        setGrafo(g)
      })
      .catch((e) => n === pedidoGrafo.current && setErro(String(e)))
  }
  /** Nome da vista à mostra: cada uma lembra os lugares dos seus nós. */
  const [vista, setVista] = useState('')
  useEffect(carregar, [projeto, agente, semSubstituidas, limite, local]) // eslint-disable-line react-hooks/exhaustive-deps
  const geral = grafo?.mode === 'overview'

  /** Troca o recorte e volta ao começo da lista de notas. */
  const recortar = (muda: () => void): void => {
    muda()
    setLocal(null)
    setLimite(PARTE)
  }

  useEffect(() => {
    const el = caixa.current
    if (!el) return
    const ro = new ResizeObserver(() => setTamanho({ w: el.clientWidth, h: el.clientHeight }))
    ro.observe(el)
    return () => ro.disconnect()
  }, [])

  // Agentes que já escreveram no cérebro, com o nome do pet quando ele existe.
  const petDe = (id: string): Pet | undefined => pets.find((p) => p.id === id)
  const petDoNo = (n: GraphNode): Pet | undefined => (n.category === 'agent' ? petDe(n.id.slice('agent:'.length)) : undefined)
  const nomeDoAgente = (id: string): string => petDe(id)?.nome ?? id
  const visivel = useMemo(() => {
    if (!grafo) return { nodes: [], links: [] }
    return {
      // Na visão geral o grau é o número de notas, que vai de uma a milhares: o log junta as pontas.
      nodes: grafo.nodes.map((n) => (geral ? { ...n, notas: n.degree, degree: Math.round(Math.log2(1 + n.degree) ** 2 / 2) } : n)),
      links: grafo.edges.map((a) => ({ source: a.from, target: a.to, type: a.type }))
    }
  }, [grafo, geral])

  const legenda = useMemo(() => {
    const quantas = new Map<string, number>()
    for (const [tipo, n] of grafo?.types ?? []) {
      const t = tipo in TIPOS ? tipo : 'GENERAL'
      quantas.set(t, (quantas.get(t) ?? 0) + n)
    }
    return Object.keys(TIPOS).filter((t) => quantas.has(t)).map((t) => ({ tipo: t, ...TIPOS[t], quantas: quantas.get(t)! }))
  }, [grafo])
  const notas = grafo?.total ?? 0

  const vizinhos = useMemo(() => {
    const m = new Map<string, Set<string>>()
    const liga = (a: string, b: string): void => void (m.get(a) ?? m.set(a, new Set()).get(a)!).add(b)
    for (const l of visivel.links) {
      liga(l.source, l.target)
      liga(l.target, l.source)
    }
    return m
  }, [visivel])

  // Quem fica aceso. O mouse vale mais que o que está fixo.
  const notaId = nota ? `memory:${nota.id}` : null
  const existe = (id: string | null): string | null => (id && visivel.nodes.some((n) => n.id === id) ? id : null)
  // Na visão geral não há notas para acender.
  const tipoAceso = geral ? null : tipoSobre ?? (sobre || nota ? null : tipoFixo)
  const foco = tipoAceso ? null : existe(sobre ?? notaId)
  const acesos = useMemo(() => {
    if (tipoAceso) return new Set(visivel.nodes.filter((n) => n.category === 'memory' && tipoDe(n.type) === TIPOS[tipoAceso]).map((n) => n.id))
    return foco ? new Set([foco, ...(vizinhos.get(foco) ?? [])]) : null
  }, [tipoAceso, foco, vizinhos, visivel])

  /** Último conjunto aceso (continua valendo enquanto apaga) e o quanto o resto está apagado. */
  const luz = useRef({ acesos: null as Set<string> | null, foco: null as string | null, de: 0, ate: 0, inicio: 0, mistura: 0 })
  const [animando, setAnimando] = useState(false)
  useEffect(() => {
    const l = luz.current
    if (acesos) Object.assign(l, { acesos, foco })
    const ate = acesos ? 1 : 0
    if (l.mistura === ate) return
    Object.assign(l, { de: l.mistura, ate, inicio: performance.now() })
    setAnimando(true)
    const t = setTimeout(() => setAnimando(false), TRANSICAO + 60)
    return () => clearTimeout(t)
  }, [acesos, foco])
  const avancarLuz = (): void => {
    const l = luz.current
    l.mistura = l.de + (l.ate - l.de) * Math.min(1, (performance.now() - l.inicio) / TRANSICAO)
  }

  const rotulo = (n: GraphNode & { notas?: number }): string => {
    const nome = (n.category === 'agent' ? nomeDoAgente(n.label) : n.label).slice(0, 40)
    return n.notas === undefined ? nome : `${nome} · ${numero.format(n.notas)}`
  }

  const fg = useRef<ForceGraphMethods | undefined>(undefined)
  /** A pessoa já mexeu na câmera: daí em diante ela não anda sozinha. */
  const mexeu = useRef(false)
  /** Onde cada nó vai parar. A câmera enquadra isto, e não o movimento. */
  const destino = useRef<Posicoes>([])
  /** O desenho só aparece depois de enquadrado. */
  const [pronto, setPronto] = useState(false)
  /** O que está desenhado: `visivel` com a posição de cada nó. */
  const [dados, setDados] = useState<{ nodes: (GraphNode & NoNaTela & { x: number; y: number })[]; links: { source: string; target: string; type: string }[] }>({ nodes: [], links: [] })

  /** O desenho ainda está se formando: os nós seguem a casa, que muda a cada passo. */
  const [formando, setFormando] = useState(false)
  useEffect(() => {
    mexeu.current = false
    setPronto(false)
    // Tira o grafo anterior já: a simulação dele ainda poderia estar andando.
    setDados({ nodes: [], links: [] })
    setFormando(false)
    if (visivel.nodes.length === 0) return
    const quieto = window.matchMedia('(prefers-reduced-motion: reduce)').matches
    const entrada = { nos: visivel.nodes.map(({ id, degree }) => ({ id, degree })), ligacoes: visivel.links.map(({ source, target }) => ({ source, target })) }
    let nos: (typeof dados)['nodes'] | null = null
    let assentar = 0
    const cancelar = pedirArranjo(vista, entrada, (pos, fim) => {
      if (quieto && !fim) return
      destino.current = pos
      if (!nos) {
        // Vindo pronto, o grafo se abre de leve; se formando, ele já se move sozinho.
        const escala = quieto || !fim ? 1 : ENCOLHIDO
        // O force-graph muta os objetos que recebe, então entrega cópias.
        nos = visivel.nodes.map((n, i) => ({ ...n, casa: pos[i], x: pos[i][0] * escala, y: pos[i][1] * escala }))
        setDados({ nodes: nos, links: visivel.links.map((l) => ({ ...l })) })
        setFormando(!fim)
        return
      }
      nos.forEach((n, i) => (n.casa = pos[i]))
      if (!fim) return
      assentar = window.setTimeout(() => {
        // As molas das ligações medem a casa: mede de novo, agora no lugar certo.
        fg.current?.d3Force('link')?.distance(distanciaEmCasa)
        setFormando(false)
      }, 700)
    })
    return () => {
      cancelar()
      clearTimeout(assentar)
    }
  }, [visivel]) // eslint-disable-line react-hooks/exhaustive-deps

  /** A cada quadro enquanto se forma: cada nó desliza até a casa e a câmera acompanha. */
  const seguirCasa = (): void => {
    if (!formando) return
    for (const n of dados.nodes) {
      n.x += (n.casa[0] - n.x) * 0.22
      n.y += (n.casa[1] - n.y) * 0.22
      n.vx = n.vy = 0
    }
    if (pronto) enquadrar(0, dados.nodes.map((n) => [n.x, n.y]))
  }

  // Física da tela: abre o grafo de leve e, ao arrastar uma bolinha, leva as vizinhas junto.
  // Antes de o force-graph montar a simulação, que ele faz logo depois deste efeito.
  useLayoutEffect(() => {
    const g = fg.current
    if (!g || dados.nodes.length === 0) return
    type ForcaDaTela = Parameters<typeof g.d3Force>[1]
    // Só molas: as forças que arrumam o grafo ficam no worker, e aqui o deformariam.
    g.d3Force('charge', null)
    g.d3Force('center', null)
    g.d3Force('link')?.distance(distanciaEmCasa).strength(0.12)
    g.d3Force('casa', voltarPraCasa(0.035) as unknown as ForcaDaTela)
  }, [dados])

  const enquadrar = (ms = 0, lugares: Posicoes = destino.current): void => {
    const g = fg.current
    if (!g || mexeu.current || dados.nodes.length === 0) return
    let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity]
    lugares.forEach(([x, y], i) => {
      const r = raioDoNo(dados.nodes[i])
      x0 = Math.min(x0, x - r)
      y0 = Math.min(y0, y - r)
      x1 = Math.max(x1, x + r)
      y1 = Math.max(y1, y + r)
    })
    const esquerda = tamanho.w >= LARGURA_LEGENDA ? MARGEM.legenda : MARGEM.lado
    // Com a nota aberta, o cartão ocupa a direita (se sobrar tela para o grafo).
    const direita = nota && tamanho.w >= LARGURA_LEGENDA ? LARGURA_NOTA + 40 : MARGEM.lado
    const w = Math.max(tamanho.w - esquerda - direita, 50)
    const h = Math.max(tamanho.h - MARGEM.topo - MARGEM.base, 50)
    // Com poucas notas, encher a tela deixaria as bolinhas enormes.
    const k = Math.min(ZOOM_MAXIMO, w / (x1 - x0), h / (y1 - y0))
    g.zoom(k, ms)
    // O meio da área livre não é o meio da tela.
    g.centerAt((x0 + x1) / 2 - (esquerda - direita) / 2 / k, (y0 + y1) / 2 - (MARGEM.topo - MARGEM.base) / 2 / k, ms)
  }
  useEffect(() => {
    if (pronto) enquadrar()
  }, [tamanho]) // eslint-disable-line react-hooks/exhaustive-deps

  const pedido = useRef(0)
  const abrirNota = (id: number): void => {
    // Cliques rápidos: vale a última nota pedida, não a última a chegar.
    const n = ++pedido.current
    invoke<Memory | null>('brain_memory', { id })
      .then((m) => n === pedido.current && setNota(m))
      .catch((e) => setErro(String(e)))
  }
  const fecharNota = (): void => {
    pedido.current++
    setNota(null)
    setSobre(null)
  }
  const abrir = (id: string): void => {
    setSobre(null)
    if (id.startsWith('memory:')) return abrirNota(Number(id.slice('memory:'.length)))
    fecharNota()
    // Na visão geral, o clique entra no projeto ou no agente.
    if (!geral) return
    if (id.startsWith('project:')) recortar(() => setProjeto(id.slice('project:'.length)))
    if (id.startsWith('agent:')) recortar(() => setAgente(id.slice('agent:'.length)))
  }
  useEffect(() => {
    if (notaInicial !== undefined) abrirNota(notaInicial)
  }, [notaInicial])

  // Nota aberta: a câmera só anda se ela estiver fora da vista ou embaixo do cartão.
  useEffect(() => {
    const g = fg.current
    const no = pronto && notaId ? dados.nodes.find((n) => n.id === notaId) : undefined
    if (!g || !no) return
    // Em volta de uma nota, cabe tudo ao lado do cartão.
    if (grafo?.mode === 'local' && !mexeu.current) return enquadrar(400)
    const p = g.graph2ScreenCoords(no.x, no.y)
    const direita = tamanho.w - LARGURA_NOTA - 40
    // O menor passo que a deixa à vista, com uma folga em volta para as vizinhas.
    const passo = (v: number, min: number, max: number): number => (max < min ? v - (min + max) / 2 : v < min ? v - min : v > max ? v - max : 0)
    const dx = passo(p.x, 80, direita - 60)
    const dy = passo(p.y, MARGEM.topo + 20, tamanho.h - MARGEM.base - 20)
    if (dx === 0 && dy === 0) return
    mexeu.current = true
    const c = g.centerAt()
    g.centerAt(c.x + dx / g.zoom(), c.y + dy / g.zoom(), 500)
  }, [notaId, pronto]) // eslint-disable-line react-hooks/exhaustive-deps

  // Esc solta o que estiver aceso. Os menus abertos cuidam do próprio Esc.
  useEffect(() => {
    const aoTeclar = (e: KeyboardEvent): void => {
      if (e.key !== 'Escape' || e.defaultPrevented || document.querySelector('[role=dialog],[role=menu]')) return
      fecharNota()
      setTipoFixo(null)
    }
    window.addEventListener('keydown', aoTeclar)
    return () => window.removeEventListener('keydown', aoTeclar)
  }, [])

  const relacionadas = useMemo(() => {
    if (!grafo || !notaId) return []
    const daNota = grafo.edges.filter((a) => a.from === notaId || a.to === notaId)
    const arquivos = new Set(daNota.filter((a) => a.type === 'source').map((a) => a.to))
    const ids = new Set([
      ...daNota.filter((a) => a.type === 'supersedes').flatMap((a) => [a.from, a.to]),
      ...grafo.edges.filter((a) => a.type === 'source' && arquivos.has(a.to)).map((a) => a.from)
    ])
    ids.delete(notaId)
    return grafo.nodes.filter((n) => ids.has(n.id)).slice(0, 12)
  }, [grafo, notaId])

  // Guardado: sem mudança no que ele usa, o force-graph não redesenha.
  const desenho = useMemo(() => {
    const tema = getComputedStyle(document.documentElement)
    const texto = tema.getPropertyValue('--foreground') || '#111'
    const fundo = tema.getPropertyValue('--background') || '#fff'

    const fonte = getComputedStyle(document.body).fontFamily

    /**
     * Nomes por cima de tudo. De longe, só os centros (projeto, agente, escopo); de
     * perto, também notas e arquivos. O nó em foco sempre mostra o nome, e os vizinhos
     * dele também se forem poucos. Quem tem mais ligações escolhe o lugar primeiro, e
     * um nome que cairia em cima de outro não aparece.
     */
    const desenharNomes = (ctx: CanvasRenderingContext2D, escala: number): void => {
      const l = luz.current
      const aceso = (id: string): boolean => l.mistura > 0 && !!l.acesos?.has(id)
      const emFoco = (id: string): boolean => l.mistura > 0 && l.foco === id
      const poucos = l.foco !== null && (l.acesos?.size ?? 0) <= MAX_NOMES
      const ocupados: [number, number, number, number][] = []
      const m = ctx.getTransform()
      const nos = dados.nodes
        .map((no) => ({ no, centro: ehCentro(no) }))
        .filter(({ no, centro }) => emFoco(no.id) || (mostrarTexto && ((poucos && aceso(no.id)) || (centro ? raioDoNo(no) * escala >= 4 : escala >= 2))))
        .sort((a, b) => Number(emFoco(b.no.id)) - Number(emFoco(a.no.id)) || Number(aceso(b.no.id)) - Number(aceso(a.no.id)) || Number(b.centro) - Number(a.centro) || b.no.degree - a.no.degree)
      ctx.save()
      ctx.textAlign = 'center'
      ctx.textBaseline = 'top'
      ctx.lineJoin = 'round'
      ctx.lineWidth = 3 / escala
      ctx.strokeStyle = fundo
      ctx.fillStyle = texto
      for (const { no, centro } of nos) {
        const y = no.y + raioDoNo(no) * (no.category === 'project' ? 0.6 : 0.95) + 4 / escala
        // Fora da tela: nem mede.
        const tx = m.a * no.x + m.e
        const ty = m.d * y + m.f
        if (tx < 0 || ty < 0 || tx > ctx.canvas.width || ty > ctx.canvas.height) continue
        const corpo = (centro ? 12 : 10) / escala
        ctx.font = `${centro || emFoco(no.id) ? 600 : 400} ${corpo}px ${fonte}`
        const nome = rotulo(no)
        const meia = ctx.measureText(nome).width / 2
        const caixaNome: [number, number, number, number] = [no.x - meia, y, no.x + meia, y + corpo * 1.2]
        if (ocupados.some((o) => caixaNome[0] < o[2] && caixaNome[2] > o[0] && caixaNome[1] < o[3] && caixaNome[3] > o[1])) continue
        ocupados.push(caixaNome)
        ctx.globalAlpha = (centro || aceso(no.id) ? 1 : 0.75) * (aceso(no.id) ? 1 : 1 - l.mistura * 0.8)
        // Contorno na cor do fundo: legível por cima das bolinhas.
        ctx.strokeText(nome, no.x, y)
        ctx.fillText(nome, no.x, y)
      }
      ctx.restore()
    }

    const corDaLigacao = (o: object): string => {
      const { source, target } = o as { source: unknown; target: unknown }
      const { mistura, foco: f, acesos: a } = luz.current
      // Só as ligações do próprio foco acendem, não as que os vizinhos têm entre si.
      if (f && a && (idDe(source) === f || idDe(target) === f)) return `rgba(220,226,240,${(0.13 + mistura * 0.32).toFixed(3)})`
      return `rgba(200,208,225,${(0.13 - mistura * 0.095).toFixed(3)})`
    }

    return (
      <ForceGraph2D
        ref={fg}
        // Mais atrito que o padrão (0,4): o movimento fica macio, sem balançar.
        d3VelocityDecay={0.55}
        d3AlphaDecay={0.04}
        cooldownTime={4000}
        onEngineTick={() => {
          if (pronto || dados.nodes.length === 0) return
          enquadrar()
          setPronto(true)
        }}
        width={tamanho.w}
        height={tamanho.h}
        graphData={dados}
        backgroundColor="transparent"
        minZoom={0.15}
        maxZoom={8}
        autoPauseRedraw={!animando && !formando}
        nodeRelSize={4}
        nodeVal={(n) => 1 + (n as GraphNode).degree}
        nodeLabel=""
        nodeCanvasObject={(o, ctx, escala) => {
          const n = o as GraphNode & { x: number; y: number }
          const { acesos: a, mistura } = luz.current
          desenharNo(ctx, n, escala, a?.has(n.id) ? 1 : 1 - mistura * 0.86, fundo, petDoNo(n))
        }}
        linkCurvature={CURVA}
        linkColor={corDaLigacao}
        linkDirectionalArrowLength={(l) => ((l as { type: string }).type === 'supersedes' ? 4 : 0)}
        onNodeHover={(n) => setSobre(n ? (n as GraphNode).id : null)}
        onNodeClick={(n) => abrir((n as GraphNode).id)}
        onBackgroundClick={() => {
          fecharNota()
          setTipoFixo(null)
        }}
        onRenderFramePre={() => {
          avancarLuz()
          seguirCasa()
        }}
        onRenderFramePost={desenharNomes}
      />
    )
  }, [dados, tamanho, pronto, formando, animando, mostrarTexto, pets, acesos, nota]) // eslint-disable-line react-hooks/exhaustive-deps

  if (erro) return <p role="alert" className="px-6 pt-16 text-sm text-destructive">Erro: {erro}</p>
  if (grafo && grafo.nodes.length === 0 && grafo.projects.length === 0)
    return (
      <p className="flex h-full items-center justify-center p-6 text-center text-sm text-muted-foreground">
        O cérebro está vazio. As notas que os agentes guardarem aparecem aqui.
      </p>
    )

  return (
    <div
      ref={caixa}
      onPointerDown={() => (mexeu.current = true)}
      onWheel={() => (mexeu.current = true)}
      className="relative h-full min-h-0 w-full overflow-hidden"
    >
      <div data-grafo className={cn('absolute inset-0 transition-opacity duration-500 motion-reduce:transition-none', pronto ? 'opacity-100' : 'opacity-0')}>
        {desenho}
        {pronto && !formando && <BrainPulsos grafico={fg} ligacoes={dados.links} foco={foco} acesos={acesos} pets={petsVivos} largura={tamanho.w} altura={tamanho.h} />}
      </div>

      {!pronto && (!grafo || visivel.nodes.length > 0) && (
        <p role="status" className="absolute inset-0 flex animate-pulse items-center justify-center text-sm text-muted-foreground motion-reduce:animate-none">
          Organizando as notas…
        </p>
      )}
      {grafo && visivel.nodes.length === 0 && (
        <p className="absolute inset-0 flex items-center justify-center p-6 text-center text-sm text-muted-foreground">
          {agente !== 'todos'
            ? `${nomeDoAgente(agente)} ainda não guardou notas${projeto !== 'todos' ? ` no projeto ${projeto}` : ''}. Escolha "Todos os agentes" para ver o resto.`
            : 'Nada para mostrar com esses filtros.'}
        </p>
      )}

      {tamanho.w >= LARGURA_LEGENDA && legenda.length > 0 && (
        <div className="vidro absolute bottom-5 left-4 w-48 rounded-[18px] p-2">
          <p className="px-2 pb-1 pt-1 text-xs tracking-[-0.12px] text-muted-foreground">{notas === 1 ? '1 nota' : `${numero.format(notas)} notas`}</p>
          <ul aria-label="Tipos de nota">
            {legenda.map((l) => (
              <li key={l.tipo}>
                <button
                  type="button"
                  aria-pressed={tipoFixo === l.tipo}
                  disabled={geral}
                  onClick={() => {
                    fecharNota()
                    setTipoFixo(tipoFixo === l.tipo ? null : l.tipo)
                  }}
                  onMouseEnter={() => setTipoSobre(l.tipo)}
                  onMouseLeave={() => setTipoSobre(null)}
                  className={cn(
                    'flex h-7 w-full items-center gap-2.5 rounded-lg px-2 text-left text-xs tracking-[-0.12px] outline-none transition-colors duration-200 enabled:hover:bg-surface-hover enabled:hover:text-foreground focus-visible:ring-2 focus-visible:ring-unread/60',
                    tipoFixo === l.tipo && !geral ? 'bg-surface-selected' : 'text-muted-foreground'
                  )}
                >
                  <span aria-hidden className="size-2 shrink-0 rounded-full" style={{ background: l.cor }} />
                  <span className="flex-1 truncate">{l.nome}</span>
                  <span className="tabular-nums opacity-60">{numero.format(l.quantas)}</span>
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}

      <div className="pointer-events-none absolute inset-x-4 bottom-5 flex flex-col items-center gap-2.5">
        {grafo && grafo.mode !== 'all' && (
          <p role="status" className="flex items-center gap-3 text-xs tracking-[-0.12px] text-muted-foreground">
            {geral
              ? 'Clique num projeto ou agente para ver as notas'
              : grafo.mode === 'local'
                ? grafo.shown > 1
                  ? `Esta nota e ${grafo.shown === 2 ? '1 ligada' : `${grafo.shown - 1} ligadas`} a ela`
                  : 'Nenhuma nota ligada a esta'
                : `${numero.format(grafo.shown)} de ${numero.format(grafo.total)} notas, as mais importantes primeiro`}
            {grafo.mode === 'part' && limite < MAX_NOTAS && (
              <button type="button" onClick={() => setLimite(limite + PARTE)} className={acao}>
                Mostrar mais
              </button>
            )}
            {!geral && (
              <button
                type="button"
                onClick={() => {
                  fecharNota()
                  recortar(() => {
                    if (grafo.mode === 'local') return
                    setProjeto('todos')
                    setAgente('todos')
                  })
                }}
                className={acao}
              >
                {grafo.mode === 'local' ? 'Voltar' : 'Visão geral'}
              </button>
            )}
          </p>
        )}
        <BrainDock
          projetos={(grafo?.projects ?? []).map((p) => ({ id: p, nome: p }))}
          projeto={projeto}
          onProjeto={(v) => recortar(() => setProjeto(v))}
          agentes={(grafo?.agents ?? []).map((a) => {
            const pet = petDe(a)
            return { id: a, nome: nomeDoAgente(a), icone: pet && <Dot forma={pet.forma} cor={pet.cor} tamanho={18} /> }
          })}
          agente={agente}
          onAgente={(v) => recortar(() => setAgente(v))}
          nomes={mostrarTexto}
          onNomes={alternarTexto}
          substituidas={!semSubstituidas}
          onSubstituidas={(v) => setSemSubstituidas(!v)}
          onRecarregar={carregar}
          onZoom={(fator) => {
            const g = fg.current
            if (g) g.zoom(Math.min(8, Math.max(0.15, g.zoom() * fator)), 250)
          }}
          onEnquadrar={() => {
            mexeu.current = false
            enquadrar(500)
          }}
        />
      </div>

      {nota && (
        <div className="pointer-events-none absolute bottom-20 right-4 top-14 flex max-w-[calc(100%-2rem)] items-start" style={{ width: LARGURA_NOTA }}>
          <div className="flex max-h-full w-full">
            <BrainNote
              nota={nota}
              pet={nota.agent ? petDe(nota.agent) : undefined}
              relacionadas={relacionadas}
              onAbrir={abrir}
              onRealcar={setSobre}
              onIsolar={grafo?.mode === 'local' && local?.id === nota.id ? undefined : () => setLocal({ id: nota.id, seGrande: false })}
              onFechar={fecharNota}
            />
          </div>
        </div>
      )}
    </div>
  )
}
