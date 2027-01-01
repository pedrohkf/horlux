import { useState } from 'react'
import { DropdownMenu } from 'radix-ui'
import { ChevronDown } from 'lucide-react'
import { rotuloDoDia } from '../lib/datas'
import type { PedidoAprovacao } from '../pets/agente'
import { donoDe } from '../pets/time'
import type { Anexo, Mensagem, Pet } from '../pets/types'
import { Composer } from './composer'
import { Rosto } from './rosto'

interface Props {
  nome: string
  pets: Pet[]
  conversas: Record<string, Mensagem[]>
  aprovacoes: PedidoAprovacao[]
  onEnviar: (pet: Pet, texto: string, anexos: Anexo[]) => void
  onParar: (petId: string) => void
  onAbrirConversa: (id: string) => void
  onAbrirSkills: () => void
  onNovoAgente: () => void
}

const SUGESTOES = [
  ['Entender o projeto', 'Explique este projeto para quem está chegando agora.'],
  ['Revisar mudanças', 'Revise as mudanças que ainda não têm commit.'],
  ['Ver o que falta', 'Quais tarefas estão abertas neste projeto e qual vem primeiro?']
] as const

function saudacao(h = new Date().getHours()): string {
  return h >= 5 && h < 12 ? 'Bom dia' : h >= 12 && h < 18 ? 'Boa tarde' : 'Boa noite'
}

const ultimaEm = (msgs?: Mensagem[]): string => msgs?.[msgs.length - 1]?.em ?? ''

function Linha({ pet, texto, lado, onAbrir }: { pet: Pet; texto: string; lado: React.ReactNode; onAbrir: () => void }): React.JSX.Element {
  return (
    <li>
      <button type="button" onClick={onAbrir} className="flex w-full items-center gap-3 rounded-xl px-3 py-2 text-left outline-none transition-colors hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60">
        <Rosto pet={pet} tamanho={30} />
        <span className="min-w-0 flex-1">
          <span className="block truncate text-[14px] font-medium tracking-[-0.224px]">{pet.nome}</span>
          <span className="block truncate text-xs text-muted-foreground">{texto}</span>
        </span>
        <span className="shrink-0 text-xs text-muted-foreground">{lado}</span>
      </button>
    </li>
  )
}

/** Tela de entrada: escrever para um agente, o que espera a pessoa e as conversas recentes. */
export function HomeView({ nome, pets, conversas, aprovacoes, onEnviar, onParar, onAbrirConversa, onAbrirSkills, onNovoAgente }: Props): React.JSX.Element {
  const [escolhido, setEscolhido] = useState<string | null>(null)
  const [rascunho, setRascunho] = useState({ n: 0, texto: '' })

  const recentes = pets.filter((p) => ultimaEm(conversas[p.id])).sort((a, b) => ultimaEm(conversas[b.id]).localeCompare(ultimaEm(conversas[a.id])))
  const pet = pets.find((p) => p.id === escolhido) ?? recentes[0] ?? pets[0]
  const esperando = pets.flatMap((p) => {
    const pedidos = aprovacoes.filter((a) => donoDe(a.petId) === p.id)
    if (pedidos.length > 0) return [{ pet: p, texto: pedidos[0].resumo, lado: 'Pede permissão' }]
    return p.naoLida ? [{ pet: p, texto: p.ultimaMensagem, lado: 'Resposta nova' }] : []
  })
  const outras = recentes.filter((p) => !esperando.some((e) => e.pet.id === p.id)).slice(0, 4)

  return (
    <section aria-label="Início" className="h-full overflow-y-auto">
      <div className="mx-auto flex min-h-full max-w-3xl flex-col justify-center px-3 py-16">
        <div className="mb-5 flex flex-col items-center px-5 text-center">
          {pet && <Rosto pet={pet} tamanho={52} />}
          <h1 className="mt-4 text-[32px] font-semibold tracking-[-0.9px]">
            {saudacao()}, {nome}
          </h1>
          <p className="mt-1 text-[15px] text-muted-foreground">{pet ? 'O que vamos fazer agora?' : 'Crie o primeiro agente para começar.'}</p>
        </div>

        {pet ? (
          <>
            <Composer
              pet={pet}
              manterAoTrocar
              rascunho={rascunho}
              onEnviar={(texto, anexos) => onEnviar(pet, texto, anexos)}
              ocupado={pet.estado === 'pensando'}
              onParar={() => onParar(pet.id)}
              rodape={
                <DropdownMenu.Root>
                  <DropdownMenu.Trigger aria-label={`Agente: ${pet.nome}. Trocar`} className="flex h-8 max-w-full items-center gap-2 rounded-full px-2 text-[13px] outline-none transition-colors hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60">
                    <Rosto pet={pet} tamanho={20} />
                    <span className="truncate font-medium">{pet.nome}</span>
                    <span className="truncate text-muted-foreground">{pet.projeto}</span>
                    <ChevronDown size={14} className="shrink-0 text-muted-foreground" aria-hidden />
                  </DropdownMenu.Trigger>
                  <DropdownMenu.Portal>
                    <DropdownMenu.Content align="start" sideOffset={6} className="z-50 max-h-80 min-w-56 overflow-y-auto rounded-xl border border-hairline bg-popover p-1 shadow-xl">
                      {pets.map((p) => (
                        <DropdownMenu.Item key={p.id} onSelect={() => setEscolhido(p.id)} className="flex items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-[13px] outline-none data-[highlighted]:bg-surface-hover">
                          <Rosto pet={p} tamanho={22} />
                          <span className="flex-1 truncate">{p.nome}</span>
                          <span className="max-w-32 truncate text-xs text-muted-foreground">{p.projeto}</span>
                        </DropdownMenu.Item>
                      ))}
                    </DropdownMenu.Content>
                  </DropdownMenu.Portal>
                </DropdownMenu.Root>
              }
            />
            <div className="flex flex-wrap justify-center gap-2 px-5">
              {SUGESTOES.map(([rotulo, texto]) => (
                <button key={rotulo} type="button" onClick={() => setRascunho((r) => ({ n: r.n + 1, texto }))} className="h-8 rounded-full bg-surface px-3.5 text-[13px] text-muted-foreground outline-none transition-colors hover:bg-surface-hover hover:text-foreground focus-visible:ring-2 focus-visible:ring-unread/60">
                  {rotulo}
                </button>
              ))}
              <button type="button" onClick={onAbrirSkills} className="h-8 rounded-full bg-surface px-3.5 text-[13px] text-muted-foreground outline-none transition-colors hover:bg-surface-hover hover:text-foreground focus-visible:ring-2 focus-visible:ring-unread/60">
                Usar uma skill
              </button>
            </div>
          </>
        ) : (
          <button type="button" onClick={onNovoAgente} className="mx-auto h-9 rounded-full bg-foreground px-5 text-[14px] font-medium text-background outline-none focus-visible:ring-2 focus-visible:ring-unread/60">
            Criar agente
          </button>
        )}

        {(esperando.length > 0 || outras.length > 0) && (
          <div className="mt-10 grid grid-cols-[repeat(auto-fit,minmax(min(280px,100%),1fr))] items-start gap-4 px-5">
            {esperando.length > 0 && (
              <section aria-label="Precisa de você" className="rounded-2xl border border-hairline bg-surface p-1.5">
                <h2 className="px-3 pb-1 pt-2 text-[13px] font-semibold">Precisa de você</h2>
                <ul>
                  {esperando.map((e) => (
                    <Linha key={e.pet.id} pet={e.pet} texto={e.texto} lado={<span className="text-unread">{e.lado}</span>} onAbrir={() => onAbrirConversa(e.pet.id)} />
                  ))}
                </ul>
              </section>
            )}
            {outras.length > 0 && (
              <section aria-label="Recentes" className="rounded-2xl border border-hairline bg-surface p-1.5">
                <h2 className="px-3 pb-1 pt-2 text-[13px] font-semibold">Recentes</h2>
                <ul>
                  {outras.map((p) => (
                    <Linha key={p.id} pet={p} texto={p.ultimaMensagem} lado={rotuloDoDia(ultimaEm(conversas[p.id]))} onAbrir={() => onAbrirConversa(p.id)} />
                  ))}
                </ul>
              </section>
            )}
          </div>
        )}
      </div>
    </section>
  )
}
