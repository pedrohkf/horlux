import { BookOpenText, Boxes, Feather, Flame, Gauge, Hand, Images, Layers, LayoutDashboard, MessageSquareText, MonitorSmartphone, PencilRuler, Rocket, ScanEye, Scissors, ShieldCheck, Smile, Sparkles, SwatchBook, Type, Umbrella, Wind, Telescope, Zap, type LucideIcon } from 'lucide-react'
import { cn } from '../lib/utils'

const ICONES: Record<string, LucideIcon> = {
  'design-layout': LayoutDashboard,
  'design-cores': SwatchBook,
  'design-tipografia': Type,
  'design-textos': MessageSquareText,
  'design-animacao': Wind,
  'design-critica': ScanEye,
  'design-auditoria': ShieldCheck,
  'design-acabamento': Sparkles,
  'design-planejar': PencilRuler,
  'design-documentar': BookOpenText,
  'design-extrair': Boxes,
  'design-adaptar': MonitorSmartphone,
  'design-boas-vindas': Hand,
  'design-ousar': Flame,
  'design-suavizar': Feather,
  'design-enxugar': Scissors,
  'design-encanto': Smile,
  'design-impressionar': Rocket,
  'design-resistencia': Umbrella,
  'design-desempenho': Gauge,
  'design-referencias': Images,
  'mercado-pesquisa': Telescope,
  Impeccable: Layers
}

const CORES: Record<string, string> = {
  Código: '#7cc4f5',
  Planejamento: '#bb9dfb',
  Pesquisa: '#eec57a',
  Design: '#f29ac8',
  Impeccable: '#f2a08a',
  Comunicação: '#6fd6ae'
}

const TAMANHOS = {
  mini: { caixa: 'size-6 rounded-lg', icone: 13 },
  normal: { caixa: 'size-10 rounded-xl', icone: 18 },
  grande: { caixa: 'size-12 rounded-2xl', icone: 22 }
}

/** Ícone da skill, na cor da categoria. */
export function SkillIcon({ slug, categoria, tamanho = 'normal' }: { slug: string; categoria: string; tamanho?: keyof typeof TAMANHOS }): React.JSX.Element {
  const Icone = ICONES[slug] ?? Zap
  const cor = CORES[categoria] ?? '#a9afb8'
  return (
    <span
      aria-hidden
      style={{ color: cor, backgroundColor: `color-mix(in oklab, ${cor} 14%, transparent)` }}
      className={cn('flex shrink-0 items-center justify-center', TAMANHOS[tamanho].caixa)}
    >
      <Icone size={TAMANHOS[tamanho].icone} strokeWidth={1.8} />
    </span>
  )
}
