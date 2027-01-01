import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { Dialog } from 'radix-ui'
import { cn } from '../lib/utils'
import { MODO_NUVEM, useNuvem, type StatusNuvem } from './nuvem-indicador'

interface ConfigNuvem {
  url: string | null
  temToken: boolean
  status: StatusNuvem
}

interface Props {
  aberto: boolean
  onFechar: () => void
}

const campo =
  'w-full rounded-lg border border-hairline bg-transparent px-3 py-2 text-[14px] tracking-[-0.224px] outline-none focus-visible:ring-2 focus-visible:ring-unread/60'
const botao =
  'rounded-lg px-3 py-1.5 text-[14px] outline-none focus-visible:ring-2 focus-visible:ring-unread/60 disabled:opacity-50'

function quando(seg: number | null): string {
  if (!seg) return 'ainda não'
  return new Date(seg * 1000).toLocaleString('pt-BR', { dateStyle: 'short', timeStyle: 'medium' })
}

function mensagem(e: unknown): string {
  return typeof e === 'string' ? e : e instanceof Error ? e.message : 'Algo deu errado'
}

/** Configurações do app. Por enquanto, só a conexão com a nuvem (Turso). */
export function NuvemConfig({ aberto, onFechar }: Props): React.JSX.Element {
  const [config, setConfig] = useState<ConfigNuvem | null>(null)
  const [url, setUrl] = useState('')
  const [token, setToken] = useState('')
  const [erro, setErro] = useState<string | null>(null)
  const [ocupado, setOcupado] = useState<'salvar' | 'remover' | 'sincronizar' | null>(null)

  const carregar = (): void => {
    invoke<ConfigNuvem>('nuvem_config_ler')
      .then((c) => {
        setConfig(c)
        setUrl(c.url ?? '')
      })
      .catch((e) => setErro(mensagem(e)))
  }

  useEffect(() => {
    if (!aberto) return
    setToken('')
    setErro(null)
    carregar()
  }, [aberto])

  const salvar = async (e: React.FormEvent): Promise<void> => {
    e.preventDefault()
    setErro(null)
    setOcupado('salvar')
    try {
      await invoke<StatusNuvem>('nuvem_config_salvar', { url, token: token || null })
      setToken('')
      carregar()
    } catch (err) {
      setErro(mensagem(err))
    } finally {
      setOcupado(null)
    }
  }

  const remover = async (): Promise<void> => {
    setErro(null)
    setOcupado('remover')
    try {
      await invoke('nuvem_config_remover')
      setUrl('')
      setToken('')
      carregar()
    } catch (err) {
      setErro(mensagem(err))
    } finally {
      setOcupado(null)
    }
  }

  const sincronizar = async (): Promise<void> => {
    setOcupado('sincronizar')
    try {
      await invoke('nuvem_sincronizar')
      carregar()
    } finally {
      setOcupado(null)
    }
  }

  // O status ao vivo vale mais que o lido ao abrir.
  const st = useNuvem() ?? config?.status
  const conectado = !!config?.url && config.temToken

  return (
    <Dialog.Root open={aberto} onOpenChange={(o) => !o && onFechar()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-black/40" />
        <Dialog.Content className="fixed left-1/2 top-1/2 z-50 max-h-[90vh] w-[min(480px,92vw)] -translate-x-1/2 -translate-y-1/2 overflow-y-auto rounded-2xl border border-hairline bg-popover p-5 shadow-xl outline-none">
          <Dialog.Title className="text-[17px] font-semibold tracking-[-0.374px]">Configurações</Dialog.Title>
          <Dialog.Description className="mt-1 text-xs tracking-[-0.12px] text-muted-foreground">
            Nuvem: mantém o cérebro, as conversas e as referências iguais nos seus PCs. Cada um funciona sozinho e se atualiza quando há internet.
          </Dialog.Description>

          {st && (
            <div className="mt-4 rounded-lg border border-hairline px-3 py-2 text-[13px]">
              <p className="flex items-center gap-2">
                <span
                  aria-hidden
                  className={cn(
                    'size-2 rounded-full',
                    MODO_NUVEM[st.modo].cor
                  )}
                />
                {MODO_NUVEM[st.modo].texto}
              </p>
              {st.modo !== 'desligado' && (
                <p className="mt-1 text-xs text-muted-foreground">
                  Este PC: {st.pcNome} · última sincronização: {quando(st.ultimaSync)}
                  {st.pendentes > 0 ? ` · ${st.pendentes} para enviar` : ''}
                </p>
              )}
              {st.aviso && <p className="mt-1 text-xs text-muted-foreground">{st.aviso}</p>}
            </div>
          )}

          <form onSubmit={salvar} className="mt-4 space-y-4">
            <label className="block space-y-1.5">
              <span className="text-[13px] font-medium">Endereço do banco</span>
              <input
                className={campo}
                value={url}
                onChange={(e) => setUrl(e.target.value)}
                placeholder="libsql://seu-banco.turso.io"
                spellCheck={false}
                autoComplete="off"
                required
              />
            </label>
            <label className="block space-y-1.5">
              <span className="text-[13px] font-medium">Token</span>
              <input
                className={campo}
                type="password"
                value={token}
                onChange={(e) => setToken(e.target.value)}
                placeholder={config?.temToken ? 'Salvo. Cole outro para trocar.' : 'Cole o token do banco'}
                spellCheck={false}
                autoComplete="off"
                required={!config?.temToken}
              />
              <span className="block text-xs text-muted-foreground">
                Fica guardado no chaveiro do sistema. Gere no painel da Turso, sem data de validade.
              </span>
            </label>

            {erro && (
              <p role="alert" className="text-xs text-red-500">
                {erro}
              </p>
            )}

            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex gap-2">
                {conectado && (
                  <>
                    <button
                      type="button"
                      disabled={ocupado !== null}
                      onClick={() => void remover()}
                      className={cn(botao, 'text-red-500 hover:bg-surface-hover')}
                    >
                      {ocupado === 'remover' ? 'Desconectando…' : 'Desconectar'}
                    </button>
                    {st && st.modo !== 'desligado' && (
                      <button
                        type="button"
                        disabled={ocupado !== null}
                        onClick={() => void sincronizar()}
                        className={cn(botao, 'hover:bg-surface-hover')}
                      >
                        {ocupado === 'sincronizar' ? 'Sincronizando…' : 'Sincronizar agora'}
                      </button>
                    )}
                  </>
                )}
              </div>
              <div className="flex gap-2">
                <Dialog.Close className={cn(botao, 'hover:bg-surface-hover')}>Fechar</Dialog.Close>
                <button type="submit" disabled={ocupado !== null} className={cn(botao, 'bg-foreground font-medium text-background')}>
                  {ocupado === 'salvar' ? 'Conectando…' : conectado ? 'Salvar' : 'Conectar'}
                </button>
              </div>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
