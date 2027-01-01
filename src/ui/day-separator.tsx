export function DaySeparator({ rotulo }: { rotulo: string }): React.JSX.Element {
  return (
    <div className="my-3 flex justify-center">
      <span className="rounded-full bg-surface px-3 py-1 text-xs tracking-[-0.12px] text-muted-foreground">{rotulo}</span>
    </div>
  )
}
