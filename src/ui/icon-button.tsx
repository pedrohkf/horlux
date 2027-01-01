import { forwardRef } from 'react'
import { cn } from '../lib/utils'

interface Props extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  /** Obrigatório: botão só com ícone precisa de nome para leitor de tela. */
  label: string
}

export const IconButton = forwardRef<HTMLButtonElement, Props>(function IconButton(
  { label, className, children, ...rest },
  ref
) {
  return (
    <button
      ref={ref}
      type="button"
      aria-label={label}
      title={label}
      className={cn(
        'inline-flex size-8 items-center justify-center rounded-full text-muted-foreground transition-colors duration-200 outline-none hover:bg-surface-hover hover:text-foreground focus-visible:ring-2 focus-visible:ring-unread/60 active:scale-95 disabled:opacity-40',
        className
      )}
      {...rest}
    >
      {children}
    </button>
  )
})
