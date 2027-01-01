import type { SVGProps } from 'react'

// Ícones próprios, traço fino. Os SF Symbols são da Apple e não podem ser usados aqui.
const base: SVGProps<SVGSVGElement> = {
  width: 18,
  height: 18,
  viewBox: '0 0 24 24',
  fill: 'none',
  stroke: 'currentColor',
  strokeWidth: 1.8,
  strokeLinecap: 'round',
  strokeLinejoin: 'round',
  'aria-hidden': true
}

export const IconeLupa = (p: SVGProps<SVGSVGElement>): React.JSX.Element => (
  <svg {...base} {...p}>
    <circle cx="11" cy="11" r="6.5" />
    <path d="m20 20-4.2-4.2" />
  </svg>
)
export const IconeMais = (p: SVGProps<SVGSVGElement>): React.JSX.Element => (
  <svg {...base} {...p}>
    <path d="M12 5v14M5 12h14" />
  </svg>
)
export const IconeFechar = (p: SVGProps<SVGSVGElement>): React.JSX.Element => (
  <svg {...base} {...p}>
    <path d="m6 6 12 12M18 6 6 18" />
  </svg>
)
export const IconeReticencias = (p: SVGProps<SVGSVGElement>): React.JSX.Element => (
  <svg {...base} {...p}>
    <circle cx="6" cy="12" r="1" />
    <circle cx="12" cy="12" r="1" />
    <circle cx="18" cy="12" r="1" />
  </svg>
)

export const IconeSetaCima = (p: SVGProps<SVGSVGElement>): React.JSX.Element => (
  <svg {...base} strokeWidth={2.2} {...p}>
    <path d="M12 19V5M5.5 11.5 12 5l6.5 6.5" />
  </svg>
)
export const IconeSetaBaixo = (p: SVGProps<SVGSVGElement>): React.JSX.Element => (
  <svg {...base} strokeWidth={2.2} {...p}>
    <path d="M12 5v14M5.5 12.5 12 19l6.5-6.5" />
  </svg>
)
export const IconeArquivo = (p: SVGProps<SVGSVGElement>): React.JSX.Element => (
  <svg {...base} {...p}>
    <path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8Z" />
    <path d="M14 3v5h5" />
  </svg>
)
export const IconeGostei = (p: SVGProps<SVGSVGElement>): React.JSX.Element => (
  <svg {...base} {...p}>
    <path d="M7 11v9H4v-9Zm0 0 4-7a2 2 0 0 1 3 1.7L13.4 9H19a2 2 0 0 1 2 2.4l-1.3 6.5a2 2 0 0 1-2 1.6H7" />
  </svg>
)
export const IconeNaoGostei = (p: SVGProps<SVGSVGElement>): React.JSX.Element => (
  <svg {...base} {...p}>
    <path d="M7 13V4H4v9Zm0 0 4 7a2 2 0 0 0 3-1.7L13.4 15H19a2 2 0 0 0 2-2.4l-1.3-6.5a2 2 0 0 0-2-1.6H7" />
  </svg>
)

export const IconeParar = (p: SVGProps<SVGSVGElement>): React.JSX.Element => (
  <svg {...base} fill="currentColor" stroke="none" {...p}>
    <rect x="7" y="7" width="10" height="10" rx="2.5" />
  </svg>
)
