export interface DeviceCodeInfo {
  userCode: string
  verificationUri: string
  copied: boolean
}

export interface GithubUser {
  login: string
  name: string | null
  avatarUrl: string
}

export interface GraphNode {
  id: string
  category: 'memory' | 'project' | 'source' | 'scope' | 'agent'
  label: string
  type: string | null
  status: string | null
  degree: number
}

export interface GraphEdge {
  from: string
  to: string
  type: 'project' | 'source' | 'scope' | 'agent' | 'supersedes'
}

export interface Graph {
  nodes: GraphNode[]
  edges: GraphEdge[]
}

/** Parte do grafo que o backend manda (`brain_graph`). */
export interface GraphView extends Graph {
  /** Tudo, só os centros, as notas principais de um filtro, ou em volta de uma nota. */
  mode: 'all' | 'overview' | 'part' | 'local'
  /** Notas que passam nos filtros, e quantas delas vieram. */
  total: number
  shown: number
  types: [string, number][]
  projects: string[]
  agents: string[]
}

export interface Memory {
  id: number
  project: string
  scope: string
  type: string
  title: string
  summary: string
  content: string
  status: string
  supersededBy: number | null
  priority: number
  confidence: number | null
  createdAt: string
  /** Só muda quando o conteúdo muda; acesso e status não mexem. */
  updatedAt: string
  lastAccessedAt: string | null
  lastUsedAt: string | null
  lastVerifiedAt: string | null
  accessCount: number
  useCount: number
  successfulUseCount: number
  rejectedCount: number
  agent: string | null
  evidence: Evidence[]
}

/** Um ponteiro de relatório, lido agora neste PC (`brain_pointers`). */
export interface Pointer {
  path: string
  symbol: string | null
  note: string
  line: number | null
  state: 'igual' | 'mudou' | 'sumiu'
  /** Só quando esta versão do arquivo já está no GitHub. */
  url: string | null
}

export interface Evidence {
  id: number
  memoryId: number
  type: string
  sourcePath: string | null
  sourceRef: string | null
  commitHash: string | null
  verificationId: number | null
  description: string
  result: 'SUPPORTS' | 'CONTRADICTS' | 'INCONCLUSIVE'
  createdAt: string
  /** Só preenchido quando uma verificação ou revisão confirmou; vazio = apenas declarada. */
  verifiedAt: string | null
}

/** Resumo do cérebro (`brain_overview`). Os pares são nome e quantidade. */
export interface BrainOverviewData {
  active: number
  pending: number
  lastUpdate: string | null
  types: [string, number][]
  projects: [string, number][]
  days: [string, number][]
}

/** Memória na fila de revisão (`brain_review_queue`). */
export interface ReviewItem {
  id: number
  project: string
  type: string
  title: string
  summary: string
  content: string
  status: 'NEEDS_VERIFICATION' | 'DISPUTED'
  priority: number
  confidence: number | null
  /** Por que entrou na fila. */
  reason: string | null
  flaggedAt: string | null
  evidence: Evidence[]
}
