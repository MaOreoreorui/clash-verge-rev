import { Box, Typography, useTheme } from '@mui/material'
import dayjs from 'dayjs'
import { type PointerEvent, useEffect, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'

import type { TrafficSeriesPoint } from '@/services/bindings'
import { formatTrafficBytes } from '@/utils/traffic-stats'

const CHART_HEIGHT = 240
const PADDING_TOP = 18
const PADDING_RIGHT = 18
const PADDING_BOTTOM = 30
const PADDING_LEFT = 68
const GRID_STEPS = 4

interface TrafficSeriesChartProps {
  points: TrafficSeriesPoint[]
  bucketHours: number
}

type CurvePoint = [number, number]

const niceMax = (value: number) => {
  if (value <= 0) return 1
  const exponent = Math.floor(Math.log10(value))
  const fraction = value / 10 ** exponent
  let step = 10
  if (fraction <= 1) {
    step = 1
  } else if (fraction <= 2) {
    step = 2
  } else if (fraction <= 2.5) {
    step = 2.5
  } else if (fraction <= 5) {
    step = 5
  }
  return step * 10 ** exponent
}

const buildLinePath = (points: CurvePoint[], minY: number, maxY: number) => {
  if (points.length === 0) return ''
  if (points.length === 1) return `M ${points[0][0]} ${points[0][1]}`
  const clampY = (value: number) => Math.min(Math.max(value, minY), maxY)
  let path = `M ${points[0][0]} ${points[0][1]}`
  for (let index = 0; index < points.length - 1; index += 1) {
    const previous = points[Math.max(index - 1, 0)]
    const current = points[index]
    const next = points[index + 1]
    const afterNext = points[Math.min(index + 2, points.length - 1)]
    const control1x = current[0] + (next[0] - previous[0]) / 6
    const control1y = clampY(current[1] + (next[1] - previous[1]) / 6)
    const control2x = next[0] - (afterNext[0] - current[0]) / 6
    const control2y = clampY(next[1] - (afterNext[1] - current[1]) / 6)
    path += ` C ${control1x} ${control1y}, ${control2x} ${control2y}, ${next[0]} ${next[1]}`
  }
  return path
}

const buildAreaPath = (
  points: CurvePoint[],
  baseline: number,
  minY: number,
  maxY: number,
) => {
  if (points.length === 0) return ''
  const line = buildLinePath(points, minY, maxY)
  const last = points[points.length - 1]
  const first = points[0]
  return `${line} L ${last[0]} ${baseline} L ${first[0]} ${baseline} Z`
}

const formatPointRange = (point: TrafficSeriesPoint, bucketHours: number) => {
  const start = dayjs.unix(point.start)
  if (bucketHours >= 24) return start.format('YYYY-MM-DD')
  if (bucketHours === 1) {
    return `${start.format('MM-DD HH:00')} - ${dayjs.unix(point.end).format('HH:mm')}`
  }
  const end = dayjs.unix(point.end)
  const endLabel = start.isSame(end, 'day')
    ? end.format('HH:mm')
    : end.format('MM-DD HH:mm')
  return `${start.format('MM-DD HH:mm')} - ${endLabel}`
}

const formatAxisLabel = (
  start: number,
  bucketHours: number,
  multiDay: boolean,
) => {
  const time = dayjs.unix(start)
  if (bucketHours >= 24) return time.format('MM-DD')
  if (bucketHours === 1 && !multiDay) return time.format('HH:mm')
  return time.format('MM-DD HH:mm')
}

const TrafficSeriesChart = ({
  points,
  bucketHours,
}: TrafficSeriesChartProps) => {
  const theme = useTheme()
  const { t } = useTranslation()
  const containerRef = useRef<HTMLDivElement>(null)
  const [width, setWidth] = useState(720)
  const [hoverIndex, setHoverIndex] = useState<number | null>(null)

  useEffect(() => {
    const element = containerRef.current
    if (!element) return
    const observer = new ResizeObserver(() => {
      setWidth(Math.max(element.clientWidth, 320))
    })
    observer.observe(element)
    return () => observer.disconnect()
  }, [])

  const maxValue = points.reduce(
    (current, point) => Math.max(current, point.download, point.upload),
    0,
  )
  const chartMax = niceMax(maxValue)
  const innerWidth = Math.max(width - PADDING_LEFT - PADDING_RIGHT, 1)
  const innerHeight = CHART_HEIGHT - PADDING_TOP - PADDING_BOTTOM
  const baseline = PADDING_TOP + innerHeight
  const stepX = points.length > 1 ? innerWidth / (points.length - 1) : 0
  const toX = (index: number) =>
    PADDING_LEFT + (points.length > 1 ? index * stepX : innerWidth / 2)
  const toY = (value: number) =>
    PADDING_TOP + innerHeight * (1 - value / chartMax)

  const downloadCurve: CurvePoint[] = points.map((point, index) => [
    toX(index),
    toY(point.download),
  ])
  const uploadCurve: CurvePoint[] = points.map((point, index) => [
    toX(index),
    toY(point.upload),
  ])

  const gridValues = Array.from(
    { length: GRID_STEPS + 1 },
    (_, index) => (chartMax * index) / GRID_STEPS,
  )
  const tickCount = Math.min(
    points.length,
    Math.max(2, Math.floor(innerWidth / 120)),
  )
  const multiDay = points.length > 24
  const tickIndices = Array.from({ length: tickCount }, (_, index) =>
    tickCount === 1
      ? 0
      : Math.round((index * (points.length - 1)) / (tickCount - 1)),
  )

  const handlePointerMove = (event: PointerEvent<SVGRectElement>) => {
    if (points.length === 0) return
    const rect = event.currentTarget.getBoundingClientRect()
    if (rect.width <= 0) return
    const offsetX = ((event.clientX - rect.left) / rect.width) * innerWidth
    const rawIndex =
      points.length > 1 && stepX > 0 ? Math.round(offsetX / stepX) : 0
    setHoverIndex(Math.min(Math.max(rawIndex, 0), points.length - 1))
  }

  const hovered = hoverIndex === null ? null : points[hoverIndex]
  const hoverX = hoverIndex === null ? 0 : toX(hoverIndex)
  const total = hovered ? hovered.upload + hovered.download : 0

  const legendItemSx = {
    display: 'inline-flex',
    alignItems: 'center',
    gap: 0.75,
  }
  const dotSx = {
    width: 8,
    height: 8,
    borderRadius: '50%',
    display: 'inline-block',
  }

  return (
    <Box>
      <Box sx={{ display: 'flex', alignItems: 'center', gap: 2, mb: 0.5 }}>
        <Box sx={legendItemSx}>
          <Box sx={{ ...dotSx, bgcolor: 'primary.main' }} />
          <Typography variant="caption" color="text.secondary">
            {t('traffic.summary.download')}
          </Typography>
        </Box>
        <Box sx={legendItemSx}>
          <Box sx={{ ...dotSx, bgcolor: 'warning.main' }} />
          <Typography variant="caption" color="text.secondary">
            {t('traffic.summary.upload')}
          </Typography>
        </Box>
      </Box>
      <Box ref={containerRef} sx={{ position: 'relative', width: '100%' }}>
        <svg
          width={width}
          height={CHART_HEIGHT}
          style={{ display: 'block', overflow: 'visible' }}
        >
          <defs>
            <linearGradient
              id="traffic-download-fill"
              x1="0"
              y1="0"
              x2="0"
              y2="1"
            >
              <stop
                offset="0%"
                stopColor={theme.palette.primary.main}
                stopOpacity={0.32}
              />
              <stop
                offset="100%"
                stopColor={theme.palette.primary.main}
                stopOpacity={0.02}
              />
            </linearGradient>
            <linearGradient
              id="traffic-upload-fill"
              x1="0"
              y1="0"
              x2="0"
              y2="1"
            >
              <stop
                offset="0%"
                stopColor={theme.palette.warning.main}
                stopOpacity={0.24}
              />
              <stop
                offset="100%"
                stopColor={theme.palette.warning.main}
                stopOpacity={0.02}
              />
            </linearGradient>
          </defs>

          {gridValues.map((value) => {
            const y = toY(value)
            return (
              <g key={value}>
                <line
                  x1={PADDING_LEFT}
                  x2={width - PADDING_RIGHT}
                  y1={y}
                  y2={y}
                  stroke={theme.palette.divider}
                  strokeWidth={1}
                />
                <text
                  x={PADDING_LEFT - 8}
                  y={y + 4}
                  textAnchor="end"
                  fontSize={11}
                  fill={theme.palette.text.secondary}
                >
                  {formatTrafficBytes(value)}
                </text>
              </g>
            )
          })}

          {tickIndices.map((index) => {
            const point = points[index]
            if (!point) return null
            const anchor =
              index === 0
                ? 'start'
                : index === points.length - 1
                  ? 'end'
                  : 'middle'
            return (
              <text
                key={point.start}
                x={toX(index)}
                y={CHART_HEIGHT - 8}
                textAnchor={anchor}
                fontSize={11}
                fill={theme.palette.text.secondary}
              >
                {formatAxisLabel(point.start, bucketHours, multiDay)}
              </text>
            )
          })}

          <path
            d={buildAreaPath(downloadCurve, baseline, PADDING_TOP, baseline)}
            fill="url(#traffic-download-fill)"
          />
          <path
            d={buildAreaPath(uploadCurve, baseline, PADDING_TOP, baseline)}
            fill="url(#traffic-upload-fill)"
          />
          <path
            d={buildLinePath(downloadCurve, PADDING_TOP, baseline)}
            fill="none"
            stroke={theme.palette.primary.main}
            strokeWidth={2}
            strokeLinejoin="round"
          />
          <path
            d={buildLinePath(uploadCurve, PADDING_TOP, baseline)}
            fill="none"
            stroke={theme.palette.warning.main}
            strokeWidth={2}
            strokeLinejoin="round"
          />

          {hovered && hoverIndex !== null && (
            <g pointerEvents="none">
              <line
                x1={hoverX}
                x2={hoverX}
                y1={PADDING_TOP}
                y2={baseline}
                stroke={theme.palette.text.secondary}
                strokeDasharray="3 3"
                strokeWidth={1}
              />
              <circle
                cx={hoverX}
                cy={toY(hovered.download)}
                r={4}
                fill={theme.palette.primary.main}
                stroke={theme.palette.background.paper}
                strokeWidth={2}
              />
              <circle
                cx={hoverX}
                cy={toY(hovered.upload)}
                r={4}
                fill={theme.palette.warning.main}
                stroke={theme.palette.background.paper}
                strokeWidth={2}
              />
            </g>
          )}

          <rect
            x={PADDING_LEFT}
            y={PADDING_TOP}
            width={innerWidth}
            height={innerHeight}
            fill="transparent"
            onPointerMove={handlePointerMove}
            onPointerLeave={() => setHoverIndex(null)}
          />
        </svg>

        {hovered && (
          <Box
            sx={{
              position: 'absolute',
              top: 0,
              left: Math.min(Math.max(hoverX, 96), width - 96),
              transform: 'translateX(-50%)',
              px: 1.25,
              py: 0.75,
              borderRadius: 1,
              bgcolor: 'background.paper',
              border: 1,
              borderColor: 'divider',
              boxShadow: 2,
              pointerEvents: 'none',
              whiteSpace: 'nowrap',
              zIndex: 2,
            }}
          >
            <Typography
              variant="caption"
              color="text.secondary"
              sx={{ display: 'block', mb: 0.25 }}
            >
              {formatPointRange(hovered, bucketHours)}
            </Typography>
            <Typography variant="caption" sx={{ display: 'block' }}>
              {t('traffic.summary.download')}{' '}
              {formatTrafficBytes(hovered.download)}
            </Typography>
            <Typography variant="caption" sx={{ display: 'block' }}>
              {t('traffic.summary.upload')} {formatTrafficBytes(hovered.upload)}
            </Typography>
            <Typography
              variant="caption"
              sx={{ display: 'block', fontWeight: 600 }}
            >
              {t('traffic.summary.total')} {formatTrafficBytes(total)}
            </Typography>
          </Box>
        )}
      </Box>
    </Box>
  )
}

export default TrafficSeriesChart
