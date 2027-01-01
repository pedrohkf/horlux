import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { agente, LIMITE_HISTORICO, type EventoPet, type MensagemSalva, type PedidoAprovacao } from './agente'
import { modoDo, type Modo } from './modo'
import { donoDe } from './time'
import type { Anexo, ContextoSessao, EstadoProjeto, LimitesPlano, Mensagem, Pet, Progresso } from './types'
import { agentesDb } from './agentes-db'

function paraSalvar(petId: string, m: Mensagem): MensagemSalva {
  return { id: m.id, petId, tipo: m.tipo, de: m.de ?? '', texto: m.texto, em: m.em }
}

function doBanco(m: MensagemSalva): Mensagem {
  return m.tipo === 'texto'
    ? { id: m.id, tipo: 'texto', de: m.de, texto: m.texto, em: m.em }
    : { id: m.id, tipo: 'atividade', de: m.de || undefined, texto: m.texto, em: m.em }
}

/** Dois PCs podem criar mensagens no mesmo instante. */
const SUFIXO = Math.random().toString(36).slice(2, 8)

const agora = (): string => new Date().toISOString()

function resumo(pet: Pet, msgs: Mensagem[] | undefined, pensando: boolean): string {
  const ultima = msgs?.[msgs.length - 1]
  if (pensando && (!ultima || (ultima.tipo === 'texto' && ultima.de === 'usuario'))) return 'pensando…'
  const doPet = [...(msgs ?? [])].reverse().find((m) => m.tipo === 'texto' && m.de !== 'usuario')
  if (doPet?.tipo === 'texto') {
    const texto = doPet.texto.replace(/[`*#>_]/g, '').replace(/\s+/g, ' ').trim()
    const quem = pet.membros?.find((m) => m.id === doPet.de)?.nome
    return texto ? (quem ? `${quem}: ${texto}` : texto) : pet.ultimaMensagem
  }
  return pet.ultimaMensagem
}

/**
 * Estado das conversas com os pets: mensagens, sessão do Claude Code de cada
 * um, quem está respondendo e o que ficou por ler. O histórico vai para o
 * SQLite quando a resposta termina (não a cada pedaço do streaming).
 */
const CHAVE_LIMITES = 'horlux:limites'

/** Os limites só chegam quando um agente responde; o último valor fica guardado para o card não abrir vazio. */
function lerLimites(): LimitesPlano {
  try {
    return JSON.parse(localStorage.getItem(CHAVE_LIMITES) ?? '{}') as LimitesPlano
  } catch {
    return {}
  }
}
function guardarLimites(l: LimitesPlano): void {
  try {
    localStorage.setItem(CHAVE_LIMITES, JSON.stringify(l))
  } catch {
    // sem armazenamento: o card só perde o valor ao reiniciar
  }
}

const CHAVE_PASTAS = 'horlux.pastas-locais'
/** Pasta que a pessoa escolheu só para este PC, com `/pasta`. */
export function pastaLocal(id: string): string | undefined {
  try {
    return JSON.parse(localStorage.getItem(CHAVE_PASTAS) ?? '{}')[id]
  } catch {
    return undefined
  }
}
function guardarPastaLocal(id: string, pasta?: string): void {
  try {
    const m = JSON.parse(localStorage.getItem(CHAVE_PASTAS) ?? '{}')
    if (pasta) m[id] = pasta
    else delete m[id]
    localStorage.setItem(CHAVE_PASTAS, JSON.stringify(m))
  } catch {
    /* sem armazenamento: segue com a pasta do banco */
  }
}

/** Mostra o endereço na conversa (que vai para a nuvem) sem usuário nem senha. */
const semCredencial = (texto: string): string => texto.replace(/((?:https?|ssh):\/\/)\S*@/gi, '$1')

/** De quanto em quanto tempo (ms) o texto que está chegando aparece na tela. */
const INTERVALO_TEXTO = 80

export function useConversas(petsBase: Pet[], abertoId: string | null) {
  const [conversas, setConversas] = useState<Record<string, Mensagem[]>>({})
  const [aprovacoes, setAprovacoes] = useState<PedidoAprovacao[]>([])
  const [sessoes, setSessoes] = useState<Record<string, string>>({})
  const [pensando, setPensando] = useState<ReadonlySet<string>>(new Set())
  const [progresso, setProgresso] = useState<Record<string, Progresso>>({})
  /** Nos times: quem está com a palavra. */
  const [ativos, setAtivos] = useState<Record<string, string>>({})
  const [limites, setLimites] = useState<LimitesPlano>(lerLimites)
  const [contextos, setContextos] = useState<Record<string, ContextoSessao>>({})
  const [naoLidas, setNaoLidas] = useState<ReadonlySet<string>>(
    () => new Set(petsBase.filter((p) => p.naoLida).map((p) => p.id))
  )

  const [projetos, setProjetos] = useState<Record<string, EstadoProjeto>>({})

  const aberto = useRef(abertoId)
  aberto.current = abertoId
  const sessoesRef = useRef(sessoes)
  sessoesRef.current = sessoes
  /** Mensagem de texto que está recebendo streaming, por pet, e de quem é. */
  const emAndamento = useRef<Record<string, { id: string; de: string } | null>>({})
  const contador = useRef(0)
  const novoId = (): string => `m-${Date.now()}-${contador.current++}-${SUFIXO}`

  /** Cópia síncrona das conversas, para gravar no fim sem esperar o React renderizar. */
  const espelho = useRef<Record<string, Mensagem[]>>({})
  /** Ids das mensagens ainda não gravadas, por pet. */
  const pendentes = useRef<Record<string, Set<string>>>({})

  /** Espera em curso para mostrar os pedaços de texto que chegaram. */
  const espera = useRef<number | undefined>(undefined)

  /** `juntar`: o espelho muda já, e a tela só no próximo intervalo, com tudo o que chegou até lá. */
  const atualizar = useCallback((petId: string, fn: (ms: Mensagem[]) => Mensagem[], juntar = false) => {
    espelho.current = { ...espelho.current, [petId]: fn(espelho.current[petId] ?? []) }
    if (juntar) {
      espera.current ??= window.setTimeout(() => {
        espera.current = undefined
        setConversas(espelho.current)
      }, INTERVALO_TEXTO)
      return
    }
    window.clearTimeout(espera.current)
    espera.current = undefined
    setConversas(espelho.current)
  }, [])

  const adicionar = useCallback(
    (petId: string, m: Mensagem) => {
      atualizar(petId, (ms) => [...ms, m])
      ;(pendentes.current[petId] ??= new Set()).add(m.id)
    },
    [atualizar]
  )

  /** Grava no banco o que ficou pendente deste pet. */
  const gravar = useCallback((petId: string, sessao?: string) => {
    const ids = pendentes.current[petId]
    const lote = (espelho.current[petId] ?? []).filter((m) => ids?.has(m.id)).map((m) => paraSalvar(petId, m))
    if (lote.length === 0 && !sessao) return
    agente
      .gravarHistorico(petId, lote, sessao)
      // Só deixa de ser pendente depois de gravada; se falhar, tenta de novo no próximo fim (repetir não duplica).
      .then(() => lote.forEach((m) => pendentes.current[petId]?.delete(m.id)))
      .catch(() => {})
  }, [])

  const conjunto = (set: ReadonlySet<string>, id: string, entra: boolean): ReadonlySet<string> => {
    const novo = new Set(set)
    if (entra) novo.add(id)
    else novo.delete(id)
    return novo
  }

  const terminar = useCallback((petId: string) => {
    emAndamento.current[petId] = null
    setAprovacoes((a) => a.filter((p) => p.petId !== petId))
    setPensando((s) => conjunto(s, petId, false))
    setProgresso(({ [petId]: _, ...resto }) => resto)
    setAtivos(({ [petId]: _, ...resto }) => resto)
    // O terminal de um membro avisa no contato do time.
    if (aberto.current !== donoDe(petId)) setNaoLidas((s) => conjunto(s, donoDe(petId), true))
  }, [])

  // Eventos que o Rust manda enquanto os pets respondem.
  useEffect(() => {
    let desligar: (() => void) | undefined
    let cancelado = false
    const tratar = (e: EventoPet): void => {
      const { petId, autor } = e
      if (autor && e.tipo !== 'fim' && e.tipo !== 'erro') setAtivos((a) => (a[petId] === autor ? a : { ...a, [petId]: autor }))
      if (e.tipo === 'limites') {
        setLimites((l) => {
          const novo = { cincoHoras: e.cincoHoras ?? l.cincoHoras, seteDias: e.seteDias ?? l.seteDias }
          guardarLimites(novo)
          return novo
        })
      } else if (e.tipo === 'contexto') {
        // Num time guarda também o de cada membro.
        const donos = autor ? [petId, autor] : [petId]
        setContextos((c) => ({ ...c, ...Object.fromEntries(donos.map((d) => [d, { usados: e.usados, janela: e.janela ?? c[d]?.janela }])) }))
      } else if (e.tipo === 'uso') {
        setProgresso((p) => (p[petId] ? { ...p, [petId]: { ...p[petId], saida: e.saida } } : p))
      } else if (e.tipo === 'texto') {
        const de = autor ?? petId
        const atual = emAndamento.current[petId]
        if (atual?.de === de) {
          atualizar(petId, (ms) => ms.map((m) => (m.id === atual.id && m.tipo === 'texto' ? { ...m, texto: m.texto + e.texto } : m)), true)
        } else {
          const id = novoId()
          emAndamento.current[petId] = { id, de }
          adicionar(petId, { id, tipo: 'texto', de, texto: e.texto, em: agora() })
        }
      } else if (e.tipo === 'atividade') {
        emAndamento.current[petId] = null // o texto seguinte abre um balão novo
        adicionar(petId, { id: novoId(), tipo: 'atividade', de: autor, texto: e.texto, em: agora(), chave: e.chave ?? undefined })
      } else if (e.tipo === 'saida') {
        atualizar(petId, (ms) => ms.map((m) => (m.tipo === 'atividade' && m.chave === e.chave ? { ...m, saida: e.texto } : m)))
      } else if (e.tipo === 'fim') {
        if (e.erro) adicionar(petId, { id: novoId(), tipo: 'atividade', texto: e.erro === 'Interrompido' ? 'Interrompido' : `Erro: ${e.erro}`, em: agora() })
        if (e.sessao) setSessoes((s) => ({ ...s, [petId]: e.sessao as string }))
        gravar(petId, e.sessao ?? undefined)
        terminar(petId)
      } else {
        adicionar(petId, { id: novoId(), tipo: 'atividade', texto: `Erro: ${e.mensagem}`, em: agora() })
        gravar(petId)
        terminar(petId)
      }
    }
    void agente.ouvir(tratar).then((f) => (cancelado ? f() : (desligar = f)))
    return () => {
      cancelado = true
      desligar?.()
    }
  }, [adicionar, atualizar, gravar, terminar])

  // Pedidos de aprovação: o agente espera a sua resposta.
  useEffect(() => {
    let desligar: (() => void) | undefined
    let cancelado = false
    void agente
      .ouvirAprovacoes((p) => {
        setAprovacoes((a) => [...a, p])
        if (aberto.current !== donoDe(p.petId)) setNaoLidas((s) => conjunto(s, donoDe(p.petId), true))
      })
      .then((f) => (cancelado ? f() : (desligar = f)))
    return () => {
      cancelado = true
      desligar?.()
    }
  }, [])

  // Carrega o histórico do banco ao abrir.
  useEffect(() => {
    agente
      .carregarHistorico()
      .then((h) => {
        const porPet: Record<string, Mensagem[]> = {}
        for (const m of h.mensagens) (porPet[m.petId] ??= []).push(doBanco(m))
        espelho.current = porPet
        setConversas(porPet)
        setSessoes(h.sessoes)
      })
      .catch(() => {})
  }, [])

  /** Junta o que chegou de outro PC ao que está na tela, sem mexer no que ainda não foi gravado. */
  const recarregarHistorico = useCallback(() => {
    agente
      .carregarHistorico()
      .then((h) => {
        const doDisco: Record<string, Mensagem[]> = {}
        for (const m of h.mensagens) (doDisco[m.petId] ??= []).push(doBanco(m))
        const novo: Record<string, Mensagem[]> = {}
        for (const petId of new Set([...Object.keys(doDisco), ...Object.keys(espelho.current)])) {
          const disco = doDisco[petId] ?? []
          const tela = espelho.current[petId] ?? []
          const ids = new Set(disco.map((m) => m.id))
          const maisAntiga = disco[0]?.em
          // Some da tela só o que foi apagado no outro PC: nem está no banco, nem espera gravação,
          // nem é mais antigo que o trecho carregado.
          const ficam = tela.filter(
            (m) =>
              ids.has(m.id) ||
              pendentes.current[petId]?.has(m.id) ||
              (disco.length >= LIMITE_HISTORICO && maisAntiga !== undefined && m.em < maisAntiga)
          )
          const naTela = new Set(ficam.map((m) => m.id))
          const chegaram = disco.filter((m) => !naTela.has(m.id))
          novo[petId] = [...ficam, ...chegaram].sort((a, b) => (a.em < b.em ? -1 : a.em > b.em ? 1 : 0))
        }
        espelho.current = novo
        setConversas(novo)
      })
      .catch(() => {})
  }, [])

  // Abrir a conversa marca como lida.
  useEffect(() => {
    if (abertoId) setNaoLidas((s) => conjunto(s, abertoId, false))
  }, [abertoId])

  const responderAvulso = useCallback(
    (petId: string, texto: string) => adicionar(petId, { id: novoId(), tipo: 'texto', de: petId, texto, em: agora() }),
    [adicionar]
  )

  const mudarProjeto = useCallback(
    (petId: string, novo: EstadoProjeto | undefined) =>
      setProjetos(({ [petId]: _, ...resto }) => (novo ? { ...resto, [petId]: novo } : resto)),
    []
  )

  /** Pets com download ou instalação em curso: a checagem não mexe no cartão deles. */
  const ocupados = useRef(new Set<string>())

  /** Procura a pasta neste PC; sem ela, mostra o cartão de baixar. Devolve a pasta. */
  const conferirProjeto = useCallback(
    async (petId: string): Promise<string | undefined> => {
      const local = pastaLocal(petId)
      const r = local ? null : await agentesDb.projeto(petId).catch(() => null)
      const pasta = local ?? r?.pasta ?? undefined
      if (!ocupados.current.has(petId)) {
        setProjetos((ps) => {
          const atual = ps[petId]
          // A oferta de instalar continua valendo quando a pasta existe.
          if (pasta && atual?.fase !== 'ausente') return ps
          const { [petId]: _, ...resto } = ps
          if (pasta) return resto
          return { ...resto, [petId]: { fase: 'ausente', repoUrl: r?.repoUrl ?? undefined, destino: r?.destino ?? undefined, erro: atual?.erro } }
        })
      }
      return pasta
    },
    []
  )

  // Ao abrir a conversa, e quando os agentes mudam (o endereço pode chegar do outro PC).
  useEffect(() => {
    if (abertoId) void conferirProjeto(abertoId)
  }, [abertoId, petsBase, conferirProjeto])

  /** Clona o projeto e oferece o que falta para usá-lo. */
  const baixarProjeto = useCallback(
    async (petId: string, url?: string): Promise<void> => {
      if (ocupados.current.has(petId)) return
      ocupados.current.add(petId)
      mudarProjeto(petId, { fase: 'baixando' })
      try {
        const r = await agentesDb.baixarProjeto(petId, url)
        // "/pasta" vale mais que a raiz; se apontava para outro lugar, o download não teria efeito.
        guardarPastaLocal(petId)
        const p = await agentesDb.preparo(petId).catch(() => null)
        const env = p?.faltaEnv ? ' Falta o arquivo .env: ele não vem pelo Git. Copie o .env.example para .env e preencha, ou traga o do outro computador.' : ''
        responderAvulso(petId, `Projeto pronto em ${r.pasta ?? r.destino}.${env}`)
        mudarProjeto(petId, p?.instalar ? { fase: 'instalar', comando: p.instalar, pasta: p.pasta } : undefined)
      } catch (e) {
        const r = await agentesDb.projeto(petId).catch(() => null)
        mudarProjeto(petId, { fase: 'ausente', repoUrl: r?.repoUrl ?? undefined, destino: r?.destino ?? undefined, erro: String(e) })
      } finally {
        ocupados.current.delete(petId)
        gravar(petId)
      }
    },
    [gravar, mudarProjeto, responderAvulso]
  )

  const instalarProjeto = useCallback(
    async (petId: string, comando: string, pasta: string): Promise<void> => {
      if (ocupados.current.has(petId)) return
      ocupados.current.add(petId)
      mudarProjeto(petId, { fase: 'instalando', comando, pasta })
      try {
        await agentesDb.instalar(petId, comando)
        responderAvulso(petId, 'Dependências instaladas.')
        mudarProjeto(petId, undefined)
      } catch (e) {
        mudarProjeto(petId, { fase: 'instalar', comando, pasta, erro: String(e) })
      } finally {
        ocupados.current.delete(petId)
        gravar(petId)
      }
    },
    [gravar, mudarProjeto, responderAvulso]
  )

  const dispensarProjeto = useCallback((petId: string) => mudarProjeto(petId, undefined), [mudarProjeto])

  const enviar = useCallback(
    async (pet: Pet, texto: string, anexos: Anexo[], modo: Modo = modoDo(pet.id)): Promise<void> => {
      const visivel = texto.startsWith('/baixar') ? semCredencial(texto) : texto
      adicionar(pet.id, { id: novoId(), tipo: 'texto', de: 'usuario', texto: visivel, em: agora(), anexos })
      emAndamento.current[pet.id] = null
      if (!texto && anexos.length === 0) return
      if (pet.ia !== 'claude-code') {
        responderAvulso(pet.id, `Ainda só consigo conversar com agentes que usam o Claude Code. Este usa ${pet.ia}.`)
        return
      }
      // A pasta é do projeto: num terminal, a do time.
      const dono = donoDe(pet.id)
      // A pasta do agente vem do banco (sincronizado entre PCs), então pode ser de outro sistema.
      // "/pasta <caminho>" guarda uma pasta só deste computador; "/pasta" sozinho remove.
      const cmd = texto.match(/^\/pasta(?:\s+(.+))?$/s)
      if (cmd) {
        const novo = cmd[1]?.trim().replace(/^["']|["']$/g, '')
        guardarPastaLocal(dono, novo)
        responderAvulso(pet.id, novo ? `Pasta deste computador: ${novo}` : 'Voltei a usar a pasta salva no banco.')
        void conferirProjeto(dono)
        return
      }
      // "/baixar [endereço]" faz o mesmo que o botão do cartão.
      const baixar = texto.match(/^\/baixar(?:\s+(\S+))?$/)
      if (baixar) {
        await baixarProjeto(dono, baixar[1])
        return
      }
      const pasta = await conferirProjeto(dono)
      if (!pasta) {
        responderAvulso(
          pet.id,
          `O projeto "${pet.projeto}" ainda não está neste computador. Baixe pelo cartão abaixo ou, se ele já está em outro lugar, mande /pasta <caminho>.`
        )
        return
      }
      setPensando((s) => conjunto(s, pet.id, true))
      setProgresso((p) => ({ ...p, [pet.id]: { inicio: Date.now(), saida: 0 } }))
      try {
        await agente.enviar(
          pet.id,
          pasta,
          texto || 'Veja os arquivos anexados.',
          sessoesRef.current[pet.id],
          anexos.flatMap((a) => (a.arquivo ? [a.arquivo] : [])),
          pet.projeto,
          modo === 'time'
        )
      } catch (e) {
        adicionar(pet.id, { id: novoId(), tipo: 'atividade', texto: `Erro: ${String(e)}`, em: agora() })
        if (String(e).includes('não existe')) {
          responderAvulso(pet.id, 'Essa pasta não existe neste computador. Mande "/pasta C:\\caminho\\do\\projeto" para indicar onde o projeto está aqui (vale só para este PC).')
        }
        terminar(pet.id)
      }
    },
    [adicionar, baixarProjeto, conferirProjeto, responderAvulso, terminar]
  )

  /** Apaga a conversa e esquece a sessão: a próxima mensagem começa do zero. */
  const limpar = useCallback(
    async (petId: string): Promise<void> => {
      await agente.limparHistorico(petId)
      pendentes.current[petId] = new Set()
      emAndamento.current[petId] = null
      atualizar(petId, () => [])
      setSessoes((s) => {
        const { [petId]: _, ...resto } = s
        return resto
      })
      // Sessão nova, contexto zerado (a janela do modelo continua valendo).
      setContextos(({ [petId]: antigo, ...resto }) => (antigo?.janela ? { ...resto, [petId]: { usados: 0, janela: antigo.janela } } : resto))
    },
    [atualizar]
  )

  const responder = useCallback(
    async (pedido: PedidoAprovacao, permitir: boolean): Promise<void> => {
      setAprovacoes((a) => a.filter((p) => p.id !== pedido.id))
      adicionar(pedido.petId, { id: novoId(), tipo: 'atividade', de: pedido.autor, texto: `${permitir ? 'Você permitiu' : 'Você negou'}: ${pedido.resumo}`, em: agora() })
      await agente.responderAprovacao(pedido.id, permitir).catch(() => {})
    },
    [adicionar]
  )

  const parar = useCallback((petId: string) => void agente.parar(petId), [])

  const pets = useMemo(
    () =>
      petsBase.map((p) => ({
        ...p,
        estado: pensando.has(p.id) ? ('pensando' as const) : ('parado' as const),
        ativo: ativos[p.id],
        terminais: p.membros?.filter((m) => pensando.has(m.id)).map((m) => m.id),
        naoLida: naoLidas.has(p.id),
        ultimaMensagem: resumo(p, conversas[p.id], pensando.has(p.id))
      })),
    [petsBase, pensando, ativos, naoLidas, conversas]
  )

  return { conversas, pets, enviar, parar, limpar, aprovacoes, responder, pensando, progresso, contextos, limites, recarregarHistorico, projetos, baixarProjeto, instalarProjeto, dispensarProjeto }
}
