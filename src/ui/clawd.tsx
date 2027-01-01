import { useId } from 'react'
import { OLHOS, tonsDoPet } from './dot'

export const COR_CLAUDE = '#d97757'

interface Props {
  tamanho?: number
  /** Calmo: parado, porque ele está sempre na tela. Trabalhando: os olhos passeiam. Cansado (limite no fim): os olhos fecham. */
  humor?: 'calmo' | 'trabalhando' | 'cansado'
}

/** O caranguejo do Claude Code, desenhado aqui com o mesmo acabamento dos agentes (ver `Dot`). */
export function Clawd({ tamanho = 40, humor = 'calmo' }: Props): React.JSX.Element {
  const id = useId()
  const movimento = humor === 'trabalhando' ? 'horlux-olhando' : undefined
  return (
    <svg width={tamanho} height={tamanho * 0.76} viewBox="0 0 100 76" aria-hidden className="shrink-0">
      <defs>
        {/* Em coordenadas do desenho, para corpo, garras e patas dividirem a mesma luz. */}
        <linearGradient id={`${id}luz`} gradientUnits="userSpaceOnUse" x1="42" y1="2" x2="58" y2="74">
          {tonsDoPet(COR_CLAUDE).map(([em, tom]) => (
            <stop key={em} offset={em} stopColor={tom} />
          ))}
        </linearGradient>
      </defs>
      <g fill={`url(#${id}luz)`}>
        <rect x="1" y="23" width="26" height="20" rx="8" />
        <rect x="73" y="23" width="26" height="20" rx="8" />
        {[21, 34, 57, 70].map((x) => (
          <rect key={x} x={x} y="50" width="9" height="24" rx="4.5" />
        ))}
        <rect x="13" y="3" width="74" height="58" rx="17" />
      </g>
      <g fill={OLHOS.cor} className={movimento} style={{ transformOrigin: '50px 30px' }}>
        {[31, 61].map((x) => (humor === 'cansado' ? <rect key={x} x={x - 2} y="30" width="12" height="4" rx="2" /> : <rect key={x} x={x} y="21" width="8" height="18" rx="4" />))}
      </g>
    </svg>
  )
}
