import { useEffect, useState } from 'react'
import { Dialog } from 'radix-ui'
import { agentesDb, paraMembros } from '../pets/agentes-db'
import { listarModelos, type ModeloAgente } from '../pets/modelos'
import { NOME_DA_IA, type IaDoPet } from '../pets/types'
import { cn } from '../lib/utils'
import { Rosto } from './rosto'
import { RepoPicker } from './repo-picker'
import { SkillPicker } from './skill-picker'
import type { FormaDot } from '../pets/types'

interface Props {
  aberto: boolean
  onFechar: () => void
  /** Pasta e projeto do agente aberto, para pré-preencher. */
  padraoProjeto?: string
  padraoPasta?: string
  onCriado: () => void
}

const campo =
  'w-full rounded-lg border border-hairline bg-transparent px-3 py-2 text-[14px] tracking-[-0.224px] outline-none focus-visible:ring-2 focus-visible:ring-unread/60'

export function NewAgentDialog({ aberto, onFechar, padraoProjeto, padraoPasta, onCriado }: Props): React.JSX.Element {
  const [modelos, setModelos] = useState<ModeloAgente[]>([])
  const [modeloId, setModeloId] = useState('geral')
  const [nome, setNome] = useState('')
  const [projeto, setProjeto] = useState('')
  const [pasta, setPasta] = useState('')
  const [repo, setRepo] = useState('')
  const [escolhendo, setEscolhendo] = useState(false)
  const [motor, setMotor] = useState<IaDoPet>('claude-code')
  const [extra, setExtra] = useState('')
  const [pecas, setPecas] = useState<string[] | null>(null)
  const [erro, setErro] = useState<string | null>(null)
  const [salvando, setSalvando] = useState(false)

  useEffect(() => {
    if (!aberto) return
    void listarModelos().then(setModelos).catch(() => {})
    setModeloId('geral')
    setNome('')
    setExtra('')
    setPecas(null)
    setErro(null)
    setRepo('')
    setEscolhendo(false)
    setProjeto(padraoProjeto ?? '')
    setPasta(padraoPasta ?? '')
  }, [aberto, padraoProjeto, padraoPasta])

  const modelo = modelos.find((m) => m.id === modeloId)

  const criar = async (e: React.FormEvent): Promise<void> => {
    e.preventDefault()
    setErro(null)
    setSalvando(true)
    try {
      const criado = await agentesDb.criar(
        { name: nome, project: projeto, engine: motor, folder: pasta || undefined, repoUrl: repo || undefined, instructions: extra || undefined, skills: pecas ?? undefined },
        modeloId
      )
      // O modelo tem peças próprias e a pessoa pediu todas: sem lista, valeriam as do modelo.
      if (pecas === null && modelo?.skills) await agentesDb.definirSkills(criado.id, null)
      onCriado()
      onFechar()
    } catch (err) {
      setErro(typeof err === 'string' ? err : err instanceof Error ? err.message : 'Não consegui criar o agente')
    } finally {
      setSalvando(false)
    }
  }

  return (
    <Dialog.Root open={aberto} onOpenChange={(o) => !o && onFechar()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-black/40" />
        <Dialog.Content className="fixed left-1/2 top-1/2 z-50 max-h-[90vh] w-[min(520px,92vw)] -translate-x-1/2 -translate-y-1/2 overflow-y-auto rounded-2xl border border-hairline bg-popover p-5 shadow-xl outline-none">
          <Dialog.Title className="text-[17px] font-semibold tracking-[-0.374px]">Novo agente</Dialog.Title>
          <Dialog.Description className="mt-1 text-xs tracking-[-0.12px] text-muted-foreground">
            Escolha um modelo; ele define o papel, a forma, a cor e as peças.
          </Dialog.Description>

          <form onSubmit={criar} className="mt-4 space-y-4">
            <div role="radiogroup" aria-label="Modelo" className="grid grid-cols-2 gap-2">
              {modelos.map((m) => (
                <button
                  key={m.id}
                  type="button"
                  role="radio"
                  aria-checked={m.id === modeloId}
                  onClick={() => {
                    setModeloId(m.id)
                    setPecas(m.skills)
                  }}
                  className={cn(
                    'flex items-start gap-2.5 rounded-xl border border-hairline p-2.5 text-left outline-none transition-colors hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60',
                    m.id === modeloId && 'bg-surface-selected hover:bg-surface-selected'
                  )}
                >
                  <Rosto pet={{ forma: m.forma as FormaDot, cor: m.cor, membros: m.time && paraMembros(m.id, m.time) }} estado="parado" tamanho={m.time ? 32 : 28} />
                  <span className="min-w-0">
                    <span className="block text-[13px] font-semibold tracking-[-0.2px]">{m.label}</span>
                    <span className="block text-xs leading-snug tracking-[-0.12px] text-muted-foreground">{m.descricao}</span>
                  </span>
                </button>
              ))}
            </div>

            <label className="block space-y-1">
              <span className="text-xs text-muted-foreground">Nome</span>
              <input className={campo} value={nome} onChange={(e) => setNome(e.target.value)} placeholder={modelo?.label ?? 'Nome'} required autoFocus />
            </label>
            <div className="grid grid-cols-2 gap-3">
              <label className="block space-y-1">
                <span className="text-xs text-muted-foreground">Projeto</span>
                <input className={campo} value={projeto} onChange={(e) => setProjeto(e.target.value)} required />
              </label>
              <label className="block space-y-1">
                <span className="text-xs text-muted-foreground">Motor</span>
                <select className={campo} value={motor} onChange={(e) => setMotor(e.target.value as IaDoPet)}>
                  {(Object.keys(NOME_DA_IA) as IaDoPet[]).map((k) => (
                    <option key={k} value={k} disabled={k !== 'claude-code'}>
                      {NOME_DA_IA[k]}{k !== 'claude-code' ? ' (em breve)' : ''}
                    </option>
                  ))}
                </select>
              </label>
            </div>
            {escolhendo ? (
              <div className="space-y-1">
                <span className="text-xs text-muted-foreground">Repositório do GitHub</span>
                <RepoPicker
                  valor={repo}
                  onMudar={(u) => {
                    setRepo(u)
                    const nome = u.replace(/[?#].*$/, '').replace(/\/+$/, '').split(/[/:]/).pop()?.replace(/\.git$/, '')
                    if (!nome) return
                    // A pasta sugerida é a do agente aberto, de outro projeto. Sem pasta, o chat oferece baixar.
                    setProjeto(nome)
                    setPasta('')
                  }}
                />
              </div>
            ) : (
              <button type="button" onClick={() => setEscolhendo(true)} className="rounded-lg border border-hairline px-3 py-1.5 text-[14px] outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60">
                Escolher do GitHub
              </button>
            )}
            <label className="block space-y-1">
              <span className="text-xs text-muted-foreground">Pasta do projeto{repo && ' (opcional: sem ela, dá para baixar pelo chat)'}</span>
              <input className={campo} value={pasta} onChange={(e) => setPasta(e.target.value)} placeholder="/home/você/projeto" />
            </label>
            <div className="space-y-1.5">
              <span className="block text-xs text-muted-foreground">Peças (skills)</span>
              <SkillPicker valor={pecas} onMudar={setPecas} />
            </div>
            <label className="block space-y-1">
              <span className="text-xs text-muted-foreground">Instruções extras (opcional)</span>
              <textarea className={cn(campo, 'min-h-16 resize-y')} value={extra} onChange={(e) => setExtra(e.target.value)} />
            </label>

            {erro && <p role="alert" className="text-xs text-red-500">{erro}</p>}

            <div className="flex justify-end gap-2">
              <Dialog.Close className="rounded-lg px-3 py-1.5 text-[14px] outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60">Cancelar</Dialog.Close>
              <button type="submit" disabled={salvando} className="rounded-lg bg-foreground px-3 py-1.5 text-[14px] font-medium text-background outline-none focus-visible:ring-2 focus-visible:ring-unread/60 disabled:opacity-50">
                Criar agente
              </button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
