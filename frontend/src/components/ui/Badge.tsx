import './Badge.css'

interface BadgeProps {
  label: string
  color: string
}

export function Badge({ label, color }: BadgeProps) {
  return (
    <span className="badge" style={{ backgroundColor: color }}>
      {label}
    </span>
  )
}
