const hora = new Intl.DateTimeFormat('pt-BR', { hour: '2-digit', minute: '2-digit' })
const diaCurto = new Intl.DateTimeFormat('pt-BR', { weekday: 'short', day: 'numeric', month: 'short' })

export function formatarHora(iso: string): string {
  return hora.format(new Date(iso))
}

export function mesmoDia(a: string, b: string): boolean {
  const x = new Date(a)
  const y = new Date(b)
  return x.getFullYear() === y.getFullYear() && x.getMonth() === y.getMonth() && x.getDate() === y.getDate()
}

/** "Hoje 13:39", "Ontem 18:02" ou "seg., 3 nov. 09:10". */
export function rotuloDoDia(iso: string, agora = new Date()): string {
  const ontem = new Date(agora)
  ontem.setDate(agora.getDate() - 1)
  const h = formatarHora(iso)
  if (mesmoDia(iso, agora.toISOString())) return `Hoje ${h}`
  if (mesmoDia(iso, ontem.toISOString())) return `Ontem ${h}`
  return `${diaCurto.format(new Date(iso))} ${h}`
}
