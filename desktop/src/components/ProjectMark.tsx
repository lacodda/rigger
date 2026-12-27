import { useId } from 'react'
import { useQuery } from '@tanstack/react-query'
import { cn } from 'dowel-ui'
import type { Face } from '@/lib/api'
import { queries } from '@/lib/query'

/** The tile of a project: a hexagon in its colour with its two letters. The
 *  record says both, so a project of anybody's has one. */
export function ProjectMark({ project, size = 20 }: { project: string; size?: number }) {
  const { data } = useQuery(queries.faces())
  const face = data?.find((one) => one.name === project)
  const id = `mark-${useId().replace(/[^\w-]/g, '')}`
  const tile = tileOf(face, id)
  return (
    <svg width={size} height={size} viewBox="0 0 100 100" aria-hidden className="shrink-0">
      {face?.accent2 != null && (
        <linearGradient id={id} gradientUnits="userSpaceOnUse" x1="11" y1="5" x2="89" y2="95">
          <stop offset="0" stopColor={face.accent ?? undefined} />
          <stop offset="1" stopColor={face.accent2} />
        </linearGradient>
      )}
      <polygon
        points="50,5 89,27.5 89,72.5 50,95 11,72.5 11,27.5"
        fill={tile}
        stroke={tile}
        strokeWidth="9"
        strokeLinejoin="round"
      />
      <text
        x="50"
        y="66"
        textAnchor="middle"
        fontWeight="800"
        fontSize="46"
        className={cn('font-mono', face?.accent == null ? 'fill-bg' : inkOn(face.accent))}
      >
        {face?.code ?? project.slice(0, 2).toLowerCase()}
      </text>
    </svg>
  )
}

/** What the tile is filled with; a project without a mark is a quiet one. */
function tileOf(face: Face | undefined, gradient: string): string {
  if (face?.accent == null) return 'var(--faint)'
  return face.accent2 == null ? face.accent : `url(#${gradient})`
}

/** The letters stand out of any colour a person may have given the tile, which
 *  is the project's own and the same in both themes. */
export function inkOn(accent: string): string {
  const [red = 0, green = 0, blue = 0] = [1, 3, 5].map((at) =>
    Number.parseInt(accent.slice(at, at + 2), 16),
  )
  // eslint-disable-next-line dowel/no-raw-color -- it stands on that colour, not on the theme's
  return red * 0.299 + green * 0.587 + blue * 0.114 > 165 ? 'fill-black' : 'fill-white'
}
