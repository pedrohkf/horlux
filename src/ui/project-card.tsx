import { useState } from 'react'
import { textoSobre } from '../lib/cor'
import type { EstadoProjeto, Pet } from '../pets/types'
import { Rosto } from './rosto'
import { RepoPicker } from './repo-picker'

interface Props {
  pet: Pet
  estado: EstadoProjeto
  onBaixar: (url?: string) => void
  onInstalar: (comando: string, pasta: string) => void
  onDispensar: () => void
}

const secundario =
  'h-8 rounded-full border border-hairline px-4 text-[14px] tracking-[-0.224px] outline-none transition-transform hover:bg-white/5 focus-visible:ring-2 focus-visible:ring-unread/60 active:scale-95'
const principal =
  'h-8 rounded-full px-4 text-[14px] font-semibold tracking-[-0.224px] outline-none transition-transform focus-visible:ring-2 focus-visible:ring-unread/60 active:scale-95 disabled:opacity-50'

/** Baixar o projeto que não está neste PC e, depois, instalar as dependências dele. */
export function ProjectCard({ pet, estado, onBaixar, onInstalar, onDispensar }: Props): React.JSX.Element {
  const [url, setUrl] = useState('')
  const [trocando, setTrocando] = useState(false)
  const cor = { backgroundColor: pet.cor, color: textoSobre(pet.cor) }
  const ausente = estado.fase === 'ausente'
  const pedeUrl = ausente && (!estado.repoUrl || trocando)

  const titulo = {
    ausente: `O projeto "${pet.projeto}" não está neste computador`,
    baixando: 'Baixando o projeto…',
    instalar: 'Instalar as dependências?',
    instalando: 'Instalando as dependências…'
  }[estado.fase]

  let detalhe = 'Pode levar alguns minutos. Você pode usar outras conversas enquanto isso.'
  if (estado.fase === 'instalar' || estado.fase === 'instalando') {
    detalhe = `${estado.comando} em ${estado.pasta}. Isso roda scripts do projeto.`
  } else if (pedeUrl) {
    detalhe = url
      ? `Vai baixar ${url}. A escolha fica salva no agente, para todos os seus computadores.`
      : 'Escolha o repositório. É só uma vez: fica salvo no agente, para todos os seus computadores.'
  } else if (ausente) {
    detalhe = `${estado.repoUrl} → ${estado.destino ?? 'pasta de projetos do Horlux'}`
  }

  const baixar = (e: React.FormEvent): void => {
    e.preventDefault()
    onBaixar(pedeUrl ? url.trim() : undefined)
  }

  return (
    <section role="group" aria-label="Projeto do agente" className="rounded-[18px] border border-hairline bg-surface-selected p-4">
      <div className="flex items-center gap-2.5">
        <Rosto pet={pet} estado={estado.fase === 'baixando' || estado.fase === 'instalando' ? 'pensando' : 'parado'} tamanho={24} />
        <div className="min-w-0 flex-1" role="status">
          <p className="text-[14px] font-semibold tracking-[-0.224px]">{titulo}</p>
          <p className="break-words text-xs tracking-[-0.12px] text-muted-foreground">{detalhe}</p>
        </div>
      </div>

      {estado.erro && (
        <p role="alert" className="mt-3 max-h-40 overflow-auto whitespace-pre-wrap break-words text-xs leading-[1.5] text-red-500">
          {estado.erro}
        </p>
      )}

      {ausente && (
        <form onSubmit={baixar} className="mt-3 flex flex-wrap items-center justify-end gap-2">
          {pedeUrl && (
            <div className="w-full">
              <RepoPicker agenteId={pet.id} valor={url} onMudar={setUrl} />
            </div>
          )}
          {estado.repoUrl && (
            <button type="button" onClick={() => {
                setUrl('')
                setTrocando(!trocando)
              }} className={secundario}>
              {trocando ? 'Voltar' : 'Trocar endereço'}
            </button>
          )}
          <button type="submit" disabled={pedeUrl && !url} style={cor} className={principal}>
            Baixar projeto
          </button>
        </form>
      )}

      {estado.fase === 'instalar' && (
        <div className="mt-3 flex justify-end gap-2">
          <button type="button" onClick={onDispensar} className={secundario}>
            Agora não
          </button>
          <button type="button" onClick={() => onInstalar(estado.comando, estado.pasta)} style={cor} className={principal}>
            Instalar
          </button>
        </div>
      )}
    </section>
  )
}
