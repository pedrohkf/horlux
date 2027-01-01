import { useId } from 'react'
import { cn } from '../lib/utils'

interface Props {
  /** Aberta: as folhas sobem um pouco, como se a pasta abrisse. */
  aberta?: boolean
  className?: string
}

/**
 * Pasta de vidro: fundo escuro, folhas brancas e a frente de vidro fosco.
 * O "fosco" é uma cópia desfocada do fundo e das folhas, recortada no
 * formato da frente. Não depende de `backdrop-filter`, então sai igual em
 * qualquer WebView.
 */
export function RefsFolder({ aberta = false, className }: Props): React.JSX.Element {
  const id = useId().replace(/:/g, '')
  const u = (nome: string): string => `${nome}-${id}`

  const frente =
    'M172,302 Q172,286 188,286 L370,286 Q386,286 395,299 L413,327 Q422,340 438,340 L564,340 Q580,340 578,356 L562,516 Q560,532 544,532 L208,532 Q192,532 190,516 L173,318 Z'

  const folhas = (
    <g
      className="transition-transform duration-500 ease-[var(--ease-spring)]"
      style={{ transform: aberta ? 'translateY(-26px)' : 'translateY(0)' }}
    >
      {/* De trás para a frente: direita, meio, esquerda. */}
      <g transform="rotate(5 495 360)">
        <rect x="455" y="262" width="82" height="200" rx="12" fill="#f4f4f6" />
        <rect x="470" y="298" width="50" height="7" rx="3.5" fill="#d2d2d6" />
        <rect x="470" y="314" width="40" height="6" rx="3" fill="#dcdce0" />
      </g>
      <g transform="rotate(2.5 430 340)">
        <rect x="382" y="238" width="96" height="214" rx="13" fill="#f7f7f9" />
        <rect x="398" y="272" width="62" height="8" rx="4" fill="#d2d2d6" />
        <rect x="398" y="290" width="48" height="6" rx="3" fill="#dcdce0" />
        <rect x="398" y="312" width="52" height="6" rx="3" fill="#dcdce0" />
      </g>
      <g transform="rotate(-4 318 340)">
        <rect x="220" y="228" width="196" height="232" rx="15" fill="#fafafb" />
        <rect x="246" y="258" width="138" height="11" rx="5.5" fill="#cfcfd4" />
        <rect x="246" y="300" width="70" height="7" rx="3.5" fill="#d8d8dc" />
        <rect x="246" y="318" width="80" height="7" rx="3.5" fill="#d8d8dc" />
        <rect x="246" y="336" width="64" height="7" rx="3.5" fill="#d8d8dc" />
        <rect x="330" y="300" width="60" height="7" rx="3.5" fill="#d8d8dc" />
        <rect x="330" y="318" width="54" height="7" rx="3.5" fill="#d8d8dc" />
        <rect x="330" y="336" width="62" height="7" rx="3.5" fill="#d8d8dc" />
      </g>
    </g>
  )

  const fundo = <rect x="190" y="222" width="370" height="310" rx="20" fill={`url(#${u('fundo')})`} />

  return (
    <svg viewBox="150 190 452 380" className={cn('h-auto w-full select-none', className)} aria-hidden>
      <defs>
        <linearGradient id={u('fundo')} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#3b3b3d" />
          <stop offset="0.5" stopColor="#262628" />
          <stop offset="1" stopColor="#1c1c1e" />
        </linearGradient>
        {/* Bordas da frente mais escuras, como o vidro grosso da imagem. */}
        <linearGradient id={u('lados')} x1="0" y1="0" x2="1" y2="0">
          <stop offset="0" stopColor="#000" stopOpacity="0.38" />
          <stop offset="0.12" stopColor="#000" stopOpacity="0.08" />
          <stop offset="0.5" stopColor="#000" stopOpacity="0" />
          <stop offset="0.88" stopColor="#000" stopOpacity="0.08" />
          <stop offset="1" stopColor="#000" stopOpacity="0.38" />
        </linearGradient>
        <linearGradient id={u('base')} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#fff" stopOpacity="0.22" />
          <stop offset="0.6" stopColor="#fff" stopOpacity="0.08" />
          <stop offset="0.9" stopColor="#000" stopOpacity="0.18" />
          <stop offset="1" stopColor="#000" stopOpacity="0.35" />
        </linearGradient>
        <clipPath id={u('recorte')}>
          <path d={frente} />
        </clipPath>
        <filter id={u('fosco')} x="-20%" y="-20%" width="140%" height="140%">
          <feGaussianBlur stdDeviation="6.5" />
        </filter>
        <filter id={u('sombra')} x="-30%" y="-30%" width="160%" height="170%">
          <feDropShadow dx="0" dy="14" stdDeviation="16" floodColor="#000" floodOpacity="0.22" />
        </filter>
      </defs>

      <g filter={`url(#${u('sombra')})`}>
        {fundo}
        {/* Brilho fino na borda de cima do fundo. */}
        <rect x="191" y="223" width="368" height="308" rx="19" fill="none" stroke="#fff" strokeOpacity="0.08" />
        {folhas}

        {/* Frente de vidro: o que está atrás, desfocado e recortado. */}
        <g clipPath={`url(#${u('recorte')})`}>
          <rect x="150" y="190" width="452" height="380" fill="#3a3a3c" />
          <g filter={`url(#${u('fosco')})`}>
            {fundo}
            {folhas}
          </g>
          <path d={frente} fill="#d9d9de" fillOpacity="0.16" />
          <path d={frente} fill={`url(#${u('base')})`} />
          <path d={frente} fill={`url(#${u('lados')})`} />
        </g>
        <path d={frente} fill="none" stroke="#fff" strokeOpacity="0.28" strokeWidth="1.2" />
      </g>
    </svg>
  )
}
