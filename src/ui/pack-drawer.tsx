import { useEffect, useState } from 'react'
import { Dialog } from 'radix-ui'
import { X } from 'lucide-react'
import { agrupar, partesDe, type Pacote } from '../pets/pacotes'
import type { Skill } from '../pets/skills'
import { cn } from '../lib/utils'
import { IconButton } from './icon-button'
import { SkillIcon } from './skill-icon'

interface Props {
  pacote: Pacote
  skills: Skill[]
  aberto: boolean
  onFechar: () => void
  /** Partes ligadas ao abrir. */
  ligadas: string[]
  onAplicar: (ligadas: string[]) => void
  /** Texto do botão, conforme o que vai entrar e sair. */
  rotulo: (entram: number, saem: number, total: number) => string
  /** Aviso quando alguma parte vai sair. */
  avisoAoTirar?: string
  /** Abre a página da parte, para ler as instruções. */
  onLer?: (slug: string) => void
}

function Chave({ ligada }: { ligada: boolean }): React.JSX.Element {
  return (
    <span aria-hidden className={cn('flex h-5 w-9 shrink-0 items-center rounded-full p-0.5 transition-colors duration-200', ligada ? 'bg-emerald-500' : 'bg-foreground/20')}>
      <span className={cn('size-4 rounded-full bg-white shadow-sm transition-transform duration-200', ligada && 'translate-x-4')} />
    </span>
  )
}

/** Gaveta de um pacote: liga completo ou parte por parte. Nada muda até confirmar. */
export function PackDrawer({ pacote, skills, aberto, onFechar, ligadas, onAplicar, rotulo, avisoAoTirar, onLer }: Props): React.JSX.Element {
  const [escolha, setEscolha] = useState<string[]>(ligadas)
  const partes = partesDe(pacote, skills)

  // Só ao abrir: o que muda por fora não pode desfazer a escolha em curso.
  useEffect(() => {
    if (aberto) setEscolha(ligadas)
  }, [aberto]) // eslint-disable-line react-hooks/exhaustive-deps

  const completa = partes.length > 0 && partes.every((s) => escolha.includes(s.slug))
  const entram = escolha.filter((s) => !ligadas.includes(s)).length
  const saem = ligadas.filter((s) => !escolha.includes(s)).length
  const alternar = (slug: string): void => setEscolha((e) => (e.includes(slug) ? e.filter((s) => s !== slug) : [...e, slug]))

  return (
    <Dialog.Root open={aberto} onOpenChange={(o) => !o && onFechar()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-black/40 data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=open]:animate-in data-[state=open]:fade-in-0 motion-reduce:animate-none" />
        <Dialog.Content className="fixed inset-y-0 right-0 z-50 flex w-[min(420px,100vw)] flex-col border-l border-hairline bg-popover shadow-xl outline-none duration-300 ease-[var(--ease-spring)] data-[state=closed]:animate-out data-[state=closed]:slide-out-to-right data-[state=open]:animate-in data-[state=open]:slide-in-from-right motion-reduce:animate-none">
          <header className="shrink-0 border-b border-hairline px-5 pb-4 pt-4">
            <div className="flex items-center gap-3">
              <SkillIcon slug={pacote.categoria} categoria={pacote.categoria} />
              <Dialog.Title className="flex-1 text-[17px] font-semibold tracking-[-0.374px]">{pacote.categoria}</Dialog.Title>
              <IconButton label="Fechar" onClick={onFechar}>
                <X size={17} />
              </IconButton>
            </div>
            <Dialog.Description className="mt-2.5 text-[13px] leading-snug text-muted-foreground">{pacote.descricao}</Dialog.Description>
            <button
              type="button"
              role="switch"
              aria-checked={completa}
              onClick={() => setEscolha(completa ? [] : partes.map((s) => s.slug))}
              className="mt-4 flex w-full items-center gap-3 rounded-xl border border-hairline bg-surface px-3.5 py-3 text-left outline-none transition-colors hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60"
            >
              <span className="flex-1">
                <span className="block text-[14px] font-semibold tracking-[-0.224px]">Completa</span>
                <span className="block text-xs tabular-nums text-muted-foreground">
                  {escolha.length} de {partes.length} partes ligadas
                </span>
              </span>
              <Chave ligada={completa} />
            </button>
          </header>

          <div className="min-h-0 flex-1 overflow-y-auto px-3 py-3">
            {agrupar(pacote, partes).map(([nome, lista]) => (
              <section key={nome} aria-label={nome} className="mb-3">
                <h3 className="px-2 py-1.5 text-xs text-muted-foreground">{nome}</h3>
                {lista.map((s) => (
                  <div key={s.slug} className="flex items-start rounded-xl transition-colors hover:bg-surface-hover">
                    <button
                      type="button"
                      role="switch"
                      aria-checked={escolha.includes(s.slug)}
                      aria-label={s.nome}
                      aria-describedby={`parte-${s.slug}`}
                      onClick={() => alternar(s.slug)}
                      className="flex min-w-0 flex-1 items-start gap-3 rounded-xl p-2 text-left outline-none focus-visible:ring-2 focus-visible:ring-unread/60"
                    >
                      <SkillIcon slug={s.slug} categoria={s.categoria} tamanho="mini" />
                      <span className="min-w-0 flex-1">
                        <span className="block text-[13px] font-medium leading-6 tracking-[-0.2px]">{s.nome}</span>
                        <span id={`parte-${s.slug}`} className="block text-xs leading-snug text-muted-foreground">{s.descricao}</span>
                      </span>
                      <Chave ligada={escolha.includes(s.slug)} />
                    </button>
                    {onLer && (
                      <button type="button" aria-label={`Ler ${s.nome}`} onClick={() => onLer(s.slug)} className="m-1.5 h-7 shrink-0 rounded-lg px-2 text-xs text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-unread/60">
                        Ler
                      </button>
                    )}
                  </div>
                ))}
              </section>
            ))}
          </div>

          <footer className="shrink-0 border-t border-hairline px-5 py-4">
            {saem > 0 && avisoAoTirar && <p className="mb-3 text-xs text-muted-foreground">{avisoAoTirar}</p>}
            <button
              type="button"
              disabled={entram + saem === 0}
              onClick={() => {
                onAplicar(escolha)
                onFechar()
              }}
              className="h-10 w-full rounded-full bg-foreground text-[14px] font-medium text-background outline-none transition focus-visible:ring-2 focus-visible:ring-unread/60 active:scale-[0.98] disabled:opacity-40"
            >
              {rotulo(entram, saem, escolha.length)}
            </button>
          </footer>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
