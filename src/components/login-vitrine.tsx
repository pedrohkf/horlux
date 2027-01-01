import { useEffect, useState } from 'react'
import { Brain, Check, CircleCheck, Zap } from 'lucide-react'
import type { FormaDot } from '../pets/types'
import { cn } from '../lib/utils'
import { Dot } from '../ui/dot'

const TROCA_MS = 7000

const linha = 'flex items-center gap-3 px-4 py-2.5 text-[13px]'
const cartao = 'login-cartao overflow-hidden rounded-2xl border border-white/10 bg-black/25 divide-y divide-white/8'

function Agente({ forma, cor, nome, faz, feito }: { forma: FormaDot; cor: string; nome: string; faz: string; feito?: boolean }): React.JSX.Element {
  return (
    <div className={linha}>
      <Dot forma={forma} cor={cor} tamanho={30} estado={feito ? 'parado' : 'pensando'} />
      <span className="min-w-0 flex-1">
        <span className="block font-medium">{nome}</span>
        <span className="block truncate text-xs text-white/55">{faz}</span>
      </span>
      {feito ? <CircleCheck size={16} className="text-emerald-400" aria-hidden /> : <span className="size-2 rounded-full bg-amber-300 motion-safe:animate-pulse" />}
    </div>
  )
}

interface Cena {
  tema: string
  titulo: string
  pedido: string
  resposta: string
  detalhe: React.JSX.Element
}

const CENAS: Cena[] = [
  {
    tema: 'Agentes',
    titulo: 'Um time de agentes, uma conversa.',
    pedido: 'Preparem a versão nova para publicar.',
    resposta: 'Dividimos o trabalho. A revisão já terminou.',
    detalhe: (
      <div className={cartao}>
        <Agente forma="quadrado" cor="#7d7aff" nome="Revisor" faz="Revisou as mudanças" feito />
        <Agente forma="gota" cor="#30d158" nome="Testador" faz="Rodando os testes" />
        <Agente forma="triangulo" cor="#ff9f0a" nome="Pesquisador" faz="Conferindo a documentação" />
      </div>
    )
  },
  {
    tema: 'Cérebro',
    titulo: 'O que um aprende, todos lembram.',
    pedido: 'Por que escolhemos SQLite neste projeto?',
    resposta: 'Achei a decisão no cérebro, com o motivo e a fonte.',
    detalhe: (
      <div className={cartao}>
        {['Decisão: banco local em SQLite', 'Convenção: datas sempre em UTC', 'Bug: trava ao abrir duas janelas'].map((t) => (
          <div key={t} className={linha}>
            <Brain size={16} className="text-[#a9b1ff]" aria-hidden />
            {t}
          </div>
        ))}
      </div>
    )
  },
  {
    tema: 'Controle',
    titulo: 'Eles fazem. Você decide.',
    pedido: 'Corrija o erro do login.',
    resposta: 'Achei a causa. Posso aplicar a correção?',
    detalhe: (
      <div className={cartao}>
        <div className={linha}>
          <code className="min-w-0 flex-1 truncate font-mono text-xs">Editar src/login.tsx</code>
        </div>
        <div className={cn(linha, 'text-white/65')}>
          <Check size={16} className="text-emerald-400" aria-hidden /> Permitido por você
        </div>
      </div>
    )
  },
  {
    tema: 'Skills',
    titulo: 'Ensine uma vez, use sempre.',
    pedido: 'Arrume o espaçamento e as cores desta tela.',
    resposta: 'Vou usar as peças de design que você ligou em mim.',
    detalhe: (
      <div className={cartao}>
        {['Layout', 'Cores', 'Acabamento'].map((t) => (
          <div key={t} className={linha}>
            <Zap size={16} className="text-amber-300" aria-hidden />
            {t}
          </div>
        ))}
      </div>
    )
  }
]

/** Painel ao lado do login: cenas de exemplo do que o app faz. */
export function LoginVitrine(): React.JSX.Element {
  const [i, setI] = useState(0)
  const [parada, setParada] = useState(false)
  const cena = CENAS[i]

  useEffect(() => {
    if (parada || window.matchMedia('(prefers-reduced-motion: reduce)').matches) return
    const t = setTimeout(() => setI((i + 1) % CENAS.length), TROCA_MS)
    return () => clearTimeout(t)
  }, [i, parada])

  return (
    <aside
      aria-label="O que dá para fazer no Horlux"
      onMouseEnter={() => setParada(true)}
      onMouseLeave={() => setParada(false)}
      onFocus={() => setParada(true)}
      onBlur={() => setParada(false)}
      className="login-vitrine flex h-full flex-col overflow-y-auto rounded-[28px] border border-white/8 p-9 text-white"
    >
      {/* A troca de `key` recomeça a cena: título, pedido, resposta e as linhas do cartão, nessa ordem. */}
      <div key={i} className="login-cena flex flex-1 flex-col">
        <p className="login-titulo text-[13px] font-medium text-white/60">{cena.tema}</p>
        <h2 className="login-titulo mt-1.5 max-w-sm text-balance text-[32px] font-semibold leading-[1.12] tracking-[-0.9px]">{cena.titulo}</h2>
        <div className="mx-auto my-auto w-full max-w-md space-y-4 py-8">
          <p className="login-pedido ml-auto w-fit max-w-[85%] rounded-[20px] bg-[#6366f1] px-4 py-2.5 text-[14px] leading-snug">{cena.pedido}</p>
          <p className="login-resposta text-[14px] leading-relaxed">{cena.resposta}</p>
          {cena.detalhe}
        </div>
      </div>
      <div className="flex justify-end gap-1" role="group" aria-label="Cenas">
        {CENAS.map((c, n) => (
          <button key={c.tema} type="button" aria-label={c.tema} aria-current={n === i ? 'true' : undefined} onClick={() => setI(n)} className="group rounded-full px-0.5 py-2 outline-none focus-visible:ring-2 focus-visible:ring-white/60">
            <span className={cn('block h-1 rounded-full transition-all duration-300', n === i ? 'w-7 bg-white' : 'w-3.5 bg-white/25 group-hover:bg-white/50')} />
          </button>
        ))}
      </div>
    </aside>
  )
}
