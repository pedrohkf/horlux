import { agentesDb } from './agentes-db'
import type { Pet } from './types'
import { pastaLocal } from './use-conversas'

/** Projeto que está neste PC. Agentes do mesmo repositório dividem o mesmo projeto. */
export interface ProjetoLocal {
  chave: string
  nome: string
  pasta: string
  agentes: string[]
}

const ultimo = (caminho: string): string => caminho.split(/[\\/]/).filter(Boolean).pop() ?? caminho

/** `host/dono/repo` e a subpasta do agente. HTTPS e SSH dão o mesmo resultado. */
function lerRepo(url: string): { id: string; nome: string; sub: string } | null {
  const [base, sub = ''] = url.split('#')
  const m = base.match(/^(?:(?:https|ssh):\/\/)?(?:[^@/]+@)?([^/:]+)(?::\d+(?=\/))?[/:](.+?)(?:\.git)?\/?$/)
  if (!m) return null
  return { id: `${m[1]}/${m[2]}`.toLowerCase(), nome: ultimo(m[2]), sub: sub.replace(/%20/g, ' ').replace(/%25/g, '%') }
}

/** `/x/ticket/backend` com a subpasta `backend` vira `/x/ticket`. */
function raizDoRepo(pasta: string, sub: string): string {
  const p = pasta.replace(/[\\/]+$/, '')
  const fim = `/${sub}`
  return sub && p.replace(/\\/g, '/').endsWith(fim) ? p.slice(0, -fim.length) : p
}

/** Projetos dos agentes que existem neste computador, em ordem alfabética. */
export async function listarProjetosLocais(agentes: Pet[]): Promise<ProjetoLocal[]> {
  const achados = await Promise.all(
    agentes.map(async (a) => {
      // Como no chat, `/pasta` vale mais que o banco. Aí o repositório do agente pode ser outro.
      const local = pastaLocal(a.id)
      if (local) return { id: a.id, pasta: local, repo: null }
      const r = await agentesDb.projeto(a.id)
      return { id: a.id, pasta: r.pasta, repo: r.repoUrl ? lerRepo(r.repoUrl) : null }
    })
  )
  const porChave = new Map<string, ProjetoLocal>()
  for (const { id, pasta, repo } of achados) {
    if (!pasta) continue
    const raiz = raizDoRepo(pasta, repo?.sub ?? '')
    const chave = repo?.id ?? raiz
    const existente = porChave.get(chave) ?? [...porChave.values()].find((p) => p.pasta === raiz)
    if (existente) existente.agentes.push(id)
    else porChave.set(chave, { chave, nome: repo?.nome ?? ultimo(raiz), pasta: raiz, agentes: [id] })
  }
  return [...porChave.values()].sort((a, b) => a.nome.localeCompare(b.nome, 'pt-BR'))
}
