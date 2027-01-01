import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { LoginForm } from './components/login-form'
import { LoginVitrine } from './components/login-vitrine'
import { Folder, FolderOpen } from 'lucide-react'
import { BrainView } from './ui/brain-view'
import { RefsPanel } from './ui/refs-panel'
import { IconButton } from './ui/icon-button'
import { cn } from './lib/utils'
import { Sidebar, type Tela } from './ui/sidebar'
import { NewAgentDialog } from './ui/new-agent-dialog'
import type { MudouNuvem } from './ui/nuvem-indicador'
import { NuvemConfig } from './ui/nuvem-config'
import { agentesDb, comMembros, paraPet } from './pets/agentes-db'
import { donoDe } from './pets/time'
import type { Pet } from './pets/types'
import { useConversas } from './pets/use-conversas'
import { agente } from './pets/agente'
import { ChatView } from './ui/chat-view'
import { SearchDialog } from './ui/search-dialog'
import { ProjectsView } from './ui/projects-view'
import { MetricsView } from './ui/metrics-view'
import { HomeView } from './ui/home-view'
import { AgentSkillsView } from './ui/agent-skills-view'
import { SkillsView } from './ui/skills-view'
import { comandoDaSkill } from './pets/skills'
import type { DeviceCodeInfo, GithubUser } from './shared/types'

// Equivalente ao `window.api.auth.*` do preload do Electron, só que
// falando com os commands do Rust via `invoke`.
const auth = {
  getUser: () => invoke<GithubUser | null>('auth_get_user'),
  login: () => invoke<GithubUser>('auth_login'),
  cancel: () => invoke<void>('auth_cancel'),
  logout: () => invoke<void>('auth_logout'),
  onDeviceCode: (cb: (info: DeviceCodeInfo) => void) =>
    listen<DeviceCodeInfo>('auth:device-code', (e) => cb(e.payload))
}

function App(): React.JSX.Element {
  const [user, setUser] = useState<GithubUser | null>(null)
  const [checking, setChecking] = useState(true)
  const [loading, setLoading] = useState(false)
  const [deviceCode, setDeviceCode] = useState<DeviceCodeInfo | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [verRefs, setVerRefs] = useState(false)
  const [petId, setPetId] = useState<string | null>(null)
  const [tela, setTela] = useState<Tela>('inicio')
  const [pesquisando, setPesquisando] = useState(false)
  /** O que a tela abre de início. `n` muda a cada pedido e faz a tela recomeçar. */
  const [alvo, setAlvo] = useState<{ n: number; projeto?: string; nota?: number }>({ n: 0 })
  /** Texto para deixar escrito na conversa que vai abrir. */
  const [rascunho, setRascunho] = useState({ n: 0, texto: '' })
  const [auto, setAuto] = useState<boolean>(() => {
    try {
      return localStorage.getItem('horlux:auto') === '1'
    } catch {
      return false
    }
  })
  const [petsBase, setPetsBase] = useState<Pet[]>([])
  const [novoAgente, setNovoAgente] = useState(false)
  const [verConfig, setVerConfig] = useState(false)
  const { conversas, pets, enviar, parar, limpar, aprovacoes, responder, progresso, contextos, limites, recarregarHistorico, projetos, baixarProjeto, instalarProjeto, dispensarProjeto } = useConversas(petsBase, tela === 'conversa' ? petId : null)

  useEffect(() => {
    void agente.modoAuto(auto).catch(() => {})
    try {
      localStorage.setItem('horlux:auto', auto ? '1' : '0')
    } catch {
      // sem armazenamento: o modo só não é lembrado
    }
    // Ligou com pedidos na fila: libera todos.
    // Decidir uma tarefa e consultar o banco são da pessoa, mesmo no automático (`so_pessoa` em aprovacao.rs).
    if (auto) aprovacoes.filter((p) => !p.soPessoa).forEach((p) => void responder(p, true))
  }, [auto]) // eslint-disable-line react-hooks/exhaustive-deps

  const recarregarAgentes = (): void => {
    agentesDb
      .listar()
      .then((l) => setPetsBase(l.map(paraPet)))
      .catch((e) => console.error('Falha ao carregar os agentes:', e))
  }

  useEffect(recarregarAgentes, [])

  // Um agente pode criar outro (ferramenta MCP): ao fim de cada resposta, relê a lista.
  useEffect(() => {
    const un = agente.ouvir((e) => {
      if (e.tipo === 'fim') recarregarAgentes()
    })
    return () => {
      void un.then((f) => f())
    }
  }, [])

  // Chegou algo de outro PC: relê só o que mudou.
  useEffect(() => {
    const un = listen<MudouNuvem>('nuvem:mudou', (e) => {
      if (e.payload.brain) recarregarAgentes()
      if (e.payload.conversas) recarregarHistorico()
    })
    return () => {
      void un.then((f) => f())
    }
  }, [recarregarHistorico])

  useEffect(() => {
    auth
      .getUser()
      .then(setUser)
      .catch((e) => setError(e instanceof Error ? e.message : String(e)))
      .finally(() => setChecking(false))

    const unlisten = auth.onDeviceCode(setDeviceCode)
    return () => {
      unlisten.then((fn) => fn())
    }
  }, [])

  // Ctrl/⌘+K abre a pesquisa, menos por cima de outra janela.
  useEffect(() => {
    if (!user) return
    const aoTeclar = (e: KeyboardEvent): void => {
      if (!(e.ctrlKey || e.metaKey) || e.key.toLowerCase() !== 'k') return
      e.preventDefault()
      if (!document.querySelector('[role=dialog]')) setPesquisando(true)
    }
    window.addEventListener('keydown', aoTeclar)
    return () => window.removeEventListener('keydown', aoTeclar)
  }, [user])

  const login = async (): Promise<void> => {
    setError(null)
    setLoading(true)
    try {
      setUser(await auth.login())
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e)
      if (!msg.includes('cancelado')) setError(msg)
    } finally {
      setLoading(false)
      setDeviceCode(null)
    }
  }

  const logout = async (): Promise<void> => {
    await auth.logout()
    setUser(null)
  }

  const abrirTela = (nova: Tela, inicio: { projeto?: string; nota?: number } = {}): void => {
    setTela(nova)
    setAlvo((a) => ({ ...inicio, n: a.n + 1 }))
  }

  const abrirConversa = (id: string, texto = ''): void => {
    setRascunho((r) => ({ n: r.n + 1, texto }))
    setTela('conversa')
    setPetId(id)
  }

  if (checking) return <div className="h-full" />

  if (user) {
    const pet = pets.find((p) => p.id === petId)
    return (
      <div className="relative flex h-full w-full">
        <Sidebar
          pets={pets}
          usuario={user}
          limites={limites}
          selecionadoId={tela === 'conversa' || tela === 'pecas' ? petId : null}
          onSelecionar={(id) => abrirConversa(id)}
          tela={tela}
          onAbrirTela={(t) => abrirTela(t)}
          onPesquisar={() => setPesquisando(true)}
          onNovoAgente={() => setNovoAgente(true)}
          onAbrirConfig={() => setVerConfig(true)}
          onSair={logout}
        />
        <SearchDialog
          aberto={pesquisando}
          onFechar={() => setPesquisando(false)}
          agentes={petsBase}
          pets={pets}
          conversas={conversas}
          onAbrirConversa={abrirConversa}
          onAbrirProjeto={(projeto) => abrirTela('projetos', { projeto })}
          onAbrirCerebro={(nota) => abrirTela('cerebro', { nota })}
          onNovoAgente={() => setNovoAgente(true)}
          onAbrirConfig={() => setVerConfig(true)}
        />
        <NuvemConfig aberto={verConfig} onFechar={() => setVerConfig(false)} />
        <NewAgentDialog
          aberto={novoAgente}
          onFechar={() => setNovoAgente(false)}
          padraoProjeto={pet?.projeto}
          padraoPasta={pet?.pasta}
          onCriado={recarregarAgentes}
        />
        <main className="min-h-0 min-w-0 flex-1 overflow-hidden">
          {tela === 'cerebro' ? (
            <BrainView key={alvo.n} pets={comMembros(pets)} notaInicial={alvo.nota} />
          ) : tela === 'metricas' ? (
            <MetricsView key={alvo.n} />
          ) : tela === 'projetos' ? (
            <ProjectsView key={alvo.n} chaveInicial={alvo.projeto} agentes={petsBase} pets={pets} estados={projetos} onAbrirConversa={abrirConversa} />
          ) : tela === 'skills' ? (
            <SkillsView key={alvo.n} pets={pets} onUsar={(id, slug) => abrirConversa(id, `${comandoDaSkill(slug)} `)} />
          ) : tela === 'pecas' && pet ? (
            <AgentSkillsView key={pet.id} pet={pet} onVoltar={() => setTela('conversa')} onAbrirMarket={() => abrirTela('skills')} onSalvo={recarregarAgentes} />
          ) : tela === 'conversa' && pet ? (
            <ChatView
              pet={pet}
              pets={pets}
              mensagens={conversas[pet.id] ?? []}
              conversas={conversas}
              onEnviar={(texto, anexos, modo, contato = pet) => void enviar(contato, texto, anexos, modo)}
              onParar={parar}
              onLimpar={(id) => void limpar(id)}
              onAbrirPecas={() => setTela('pecas')}
              refsAbertas={verRefs}
              progresso={progresso}
              contexto={contextos[pet.id]}
              contextos={contextos}
              aprovacoes={aprovacoes.filter((a) => donoDe(a.petId) === pet.id)}
              onResponder={(p, ok) => void responder(p, ok)}
              projeto={projetos[pet.id]}
              onBaixar={(url) => void baixarProjeto(pet.id, url)}
              onInstalar={(comando, pasta) => void instalarProjeto(pet.id, comando, pasta)}
              onDispensarProjeto={() => dispensarProjeto(pet.id)}
              auto={auto}
              onAuto={setAuto}
              rascunho={rascunho}
            />
          ) : (
            <HomeView
              nome={(user.name ?? user.login).split(' ')[0]}
              pets={pets}
              conversas={conversas}
              aprovacoes={aprovacoes}
              onEnviar={(p, texto, anexos) => {
                void enviar(p, texto, anexos)
                abrirConversa(p.id)
              }}
              onParar={parar}
              onAbrirConversa={(id) => abrirConversa(id)}
              onAbrirSkills={() => abrirTela('skills')}
              onNovoAgente={() => setNovoAgente(true)}
            />
          )}
        </main>
        {verRefs && <RefsPanel agentes={petsBase} projetoAtual={pet?.projeto} onFechar={() => setVerRefs(false)} />}
        <IconButton
          label={verRefs ? 'Fechar as referências' : 'Referências de design'}
          aria-pressed={verRefs}
          onClick={() => setVerRefs(!verRefs)}
          className={cn('absolute right-2 top-2 z-40', verRefs && 'bg-surface-hover text-foreground')}
        >
          {verRefs ? <FolderOpen size={18} /> : <Folder size={18} />}
        </IconButton>
      </div>
    )
  }

  return (
    <div className="grid h-full w-full lg:grid-cols-[1fr_minmax(0,46%)]">
      <div className="flex min-h-0 overflow-y-auto p-6 md:p-10">
        <LoginForm
          loading={loading}
          deviceCode={deviceCode}
          error={error}
          onGithubLogin={login}
          onCancel={() => auth.cancel()}
          className="m-auto w-full max-w-sm"
        />
      </div>
      <div className="hidden min-h-0 p-3 lg:block">
        <LoginVitrine />
      </div>
    </div>
  )
}

export default App
