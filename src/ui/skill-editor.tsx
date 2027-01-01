import { useEffect, useState } from 'react'
import { Dialog } from 'radix-ui'
import { AREAS_DA_SKILL, skillsDb, type AreaDaSkill, type Skill } from '../pets/skills'

interface Props {
  aberto: boolean
  /** Skill em edição; vazio cria uma nova. */
  skill?: Skill
  categorias: string[]
  onFechar: () => void
  onSalva: (skill: Skill) => void
}

const campo =
  'w-full rounded-lg border border-hairline bg-transparent px-3 py-2 text-[14px] tracking-[-0.224px] outline-none focus-visible:ring-2 focus-visible:ring-unread/60'

export function SkillEditor({ aberto, skill, categorias, onFechar, onSalva }: Props): React.JSX.Element {
  const [dados, setDados] = useState({ nome: '', descricao: '', categoria: '', conteudo: '', area: 'todos' as AreaDaSkill })
  const [erro, setErro] = useState<string | null>(null)
  const [salvando, setSalvando] = useState(false)

  useEffect(() => {
    if (!aberto) return
    setErro(null)
    setDados({ nome: skill?.nome ?? '', descricao: skill?.descricao ?? '', categoria: skill?.categoria ?? '', conteudo: skill?.conteudo ?? '', area: skill?.area ?? 'todos' })
  }, [aberto, skill])

  const mudar = (k: keyof typeof dados) => (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement>) => setDados((d) => ({ ...d, [k]: e.target.value }))

  const salvar = async (e: React.FormEvent): Promise<void> => {
    e.preventDefault()
    setSalvando(true)
    setErro(null)
    try {
      onSalva(await skillsDb.salvar({ ...dados, slug: skill?.slug }))
      onFechar()
    } catch (err) {
      setErro(String(err))
    } finally {
      setSalvando(false)
    }
  }

  return (
    <Dialog.Root open={aberto} onOpenChange={(o) => !o && onFechar()}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-black/40" />
        <Dialog.Content className="fixed left-1/2 top-1/2 z-50 max-h-[90vh] w-[min(620px,92vw)] -translate-x-1/2 -translate-y-1/2 overflow-y-auto rounded-2xl border border-hairline bg-popover p-5 shadow-xl outline-none">
          <Dialog.Title className="text-[17px] font-semibold tracking-[-0.374px]">{skill ? 'Editar skill' : 'Nova skill'}</Dialog.Title>
          <Dialog.Description className="mt-1 text-xs text-muted-foreground">Vale para todos os agentes deste computador.</Dialog.Description>
          <form onSubmit={salvar} className="mt-4 space-y-4">
            <div className="grid grid-cols-2 gap-3">
              <label className="block space-y-1">
                <span className="text-xs text-muted-foreground">Nome</span>
                <input className={campo} value={dados.nome} onChange={mudar('nome')} maxLength={60} required autoFocus />
              </label>
              <label className="block space-y-1">
                <span className="text-xs text-muted-foreground">Categoria</span>
                <input className={campo} value={dados.categoria} onChange={mudar('categoria')} list="categorias-de-skill" placeholder="Outras" />
                <datalist id="categorias-de-skill">
                  {categorias.map((c) => (
                    <option key={c} value={c} />
                  ))}
                </datalist>
              </label>
            </div>
            <label className="block space-y-1">
              <span className="text-xs text-muted-foreground">Num time, quem recebe</span>
              <select className={`${campo} bg-popover`} value={dados.area} onChange={mudar('area')}>
                {/* O Mercado só leva a skill dele: oferecer a área numa skill nova não teria efeito. */}
                {Object.entries(AREAS_DA_SKILL).filter(([id]) => id !== 'mercado' || dados.area === 'mercado').map(([id, rotulo]) => (
                  <option key={id} value={id}>
                    {rotulo}
                  </option>
                ))}
              </select>
            </label>
            <label className="block space-y-1">
              <span className="text-xs text-muted-foreground">O que faz e quando usar (é por aqui que o agente decide chamar a skill)</span>
              <textarea className={`${campo} min-h-16 resize-y`} value={dados.descricao} onChange={mudar('descricao')} maxLength={500} required />
            </label>
            <label className="block space-y-1">
              <span className="text-xs text-muted-foreground">Instruções, em Markdown</span>
              <textarea className={`${campo} min-h-52 resize-y font-mono text-[13px]`} value={dados.conteudo} onChange={mudar('conteudo')} required />
            </label>
            {erro && <p role="alert" className="text-xs text-red-500">{erro}</p>}
            <div className="flex justify-end gap-2">
              <Dialog.Close className="rounded-lg px-3 py-1.5 text-[14px] outline-none hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-unread/60">Cancelar</Dialog.Close>
              <button type="submit" disabled={salvando} className="rounded-lg bg-foreground px-3 py-1.5 text-[14px] font-medium text-background outline-none focus-visible:ring-2 focus-visible:ring-unread/60 disabled:opacity-50">
                Salvar
              </button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
