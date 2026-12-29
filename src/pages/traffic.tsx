import { RefreshRounded } from '@mui/icons-material'
import {
  Alert,
  Box,
  ButtonBase,
  Grid,
  IconButton,
  Tab,
  Tabs,
  Tooltip,
  Typography,
} from '@mui/material'
import dayjs from 'dayjs'
import { type ReactNode, useMemo, useState } from 'react'
import { useTranslation } from 'react-i18next'

import { BaseEmpty, BasePage } from '@/components/base'
import TrafficSeriesDialog from '@/components/traffic/traffic-series-dialog'
import { useTrafficStats } from '@/hooks/use-traffic-stats'
import { useVisibility } from '@/hooks/use-visibility'
import type { TrafficSeriesQuery } from '@/services/cmds'
import type { TranslationKey } from '@/types/generated/i18n-keys'
import {
  formatSharePercent,
  formatTrafficBytes,
  trafficConvertedTotal,
  trafficSharePercent,
  trafficTotal,
} from '@/utils/traffic-stats'

interface RangeOption {
  days: number
  labelKey: TranslationKey
}

const RANGE_OPTIONS: RangeOption[] = [
  { days: 1, labelKey: 'traffic.ranges.today' },
  { days: 7, labelKey: 'traffic.ranges.week' },
  { days: 30, labelKey: 'traffic.ranges.month' },
  { days: 90, labelKey: 'traffic.ranges.quarter' },
]

interface TrafficBarRowProps {
  label: string
  hint?: string
  upload: number
  download: number
  converted: number
  total: number
  onClick: () => void
}

const TrafficBarRow = ({
  label,
  hint,
  upload,
  download,
  converted,
  total,
  onClick,
}: TrafficBarRowProps) => {
  const { t } = useTranslation()
  const amount = upload + download
  const share = trafficSharePercent(amount, total)
  const showConverted = converted !== amount

  return (
    <ButtonBase
      onClick={onClick}
      sx={{
        display: 'flex',
        alignItems: 'center',
        gap: 1.5,
        py: 0.75,
        px: 1,
        mx: -1,
        width: 'calc(100% + 16px)',
        borderRadius: 1,
        textAlign: 'left',
        justifyContent: 'flex-start',
      }}
    >
      <Box sx={{ width: 148, flexShrink: 0, minWidth: 0 }}>
        <Typography variant="body2" noWrap title={label}>
          {label}
        </Typography>
        {hint !== undefined && (
          <Typography
            variant="caption"
            color="text.secondary"
            noWrap
            title={hint}
          >
            {hint}
          </Typography>
        )}
      </Box>
      <Box
        sx={{
          flex: 1,
          height: 6,
          borderRadius: 3,
          bgcolor: 'action.hover',
          overflow: 'hidden',
        }}
      >
        <Box
          sx={{
            width: `${share}%`,
            height: '100%',
            borderRadius: 3,
            bgcolor: 'primary.main',
          }}
        />
      </Box>
      <Box sx={{ width: 104, flexShrink: 0, textAlign: 'right' }}>
        <Typography variant="body2" sx={{ fontVariantNumeric: 'tabular-nums' }}>
          {formatTrafficBytes(amount)}
        </Typography>
        {showConverted && (
          <Typography
            variant="caption"
            color="text.secondary"
            noWrap
            sx={{ display: 'block', fontVariantNumeric: 'tabular-nums' }}
          >
            {t('traffic.row.converted', {
              value: formatTrafficBytes(converted),
            })}
          </Typography>
        )}
      </Box>
      <Typography
        variant="caption"
        color="text.secondary"
        sx={{
          width: 48,
          flexShrink: 0,
          textAlign: 'right',
          fontVariantNumeric: 'tabular-nums',
        }}
      >
        {formatSharePercent(share)}
      </Typography>
    </ButtonBase>
  )
}

interface TrafficSectionProps {
  title: string
  children: ReactNode
}

const TrafficSection = ({ title, children }: TrafficSectionProps) => (
  <Box
    sx={{
      height: '100%',
      borderRadius: 2,
      bgcolor: 'background.paper',
    }}
  >
    <Box sx={{ px: 2, py: 1.25, borderBottom: 1, borderColor: 'divider' }}>
      <Typography variant="subtitle2" sx={{ fontWeight: 600 }}>
        {title}
      </Typography>
    </Box>
    <Box sx={{ px: 2, py: 0.5, maxHeight: 420, overflowY: 'auto' }}>
      {children}
    </Box>
  </Box>
)

interface TrafficSummaryProps {
  upload: number
  download: number
  convertedUpload: number
  convertedDownload: number
  range: string
}

interface TrafficSummaryMetric {
  label: string
  value: number
  hint?: string
}

const TrafficSummary = ({
  upload,
  download,
  convertedUpload,
  convertedDownload,
  range,
}: TrafficSummaryProps) => {
  const { t } = useTranslation()
  const metrics: TrafficSummaryMetric[] = [
    { label: t('traffic.summary.download'), value: download },
    { label: t('traffic.summary.upload'), value: upload },
    { label: t('traffic.summary.total'), value: upload + download },
    {
      label: t('traffic.summary.converted'),
      value: convertedUpload + convertedDownload,
      hint: t('traffic.summary.convertedHint'),
    },
  ]

  return (
    <Box
      sx={{
        display: 'flex',
        alignItems: 'center',
        flexWrap: 'wrap',
        gap: 3,
        px: 2.5,
        py: 2,
        borderRadius: 2,
        bgcolor: 'background.paper',
      }}
    >
      {metrics.map((metric) => (
        <Box key={metric.label} sx={{ flex: '1 1 140px' }}>
          <Typography variant="caption" color="text.secondary">
            {metric.label}
          </Typography>
          <Typography
            sx={{
              fontSize: 24,
              fontWeight: 700,
              fontVariantNumeric: 'tabular-nums',
            }}
          >
            {formatTrafficBytes(metric.value)}
          </Typography>
          {metric.hint !== undefined && (
            <Typography
              variant="caption"
              color="text.secondary"
              sx={{ display: 'block' }}
            >
              {metric.hint}
            </Typography>
          )}
        </Box>
      ))}
      <Typography variant="caption" color="text.secondary" sx={{ ml: 'auto' }}>
        {range}
      </Typography>
    </Box>
  )
}

interface TrafficSeriesSelection {
  target: TrafficSeriesQuery
  title: string
  subtitle?: string
}

const TrafficPage = () => {
  const { t } = useTranslation()
  const pageVisible = useVisibility()
  const [rangeDays, setRangeDays] = useState(1)
  const [selection, setSelection] = useState<TrafficSeriesSelection | null>(
    null,
  )
  const { report, error, refresh } = useTrafficStats(rangeDays, pageVisible)

  const dailyRows = useMemo(() => {
    if (!report) return []
    return report.daily.filter((row) => trafficTotal(row) > 0).reverse()
  }, [report])

  const statusText = useMemo(() => {
    if (!report || report.sampledAt <= 0) {
      return t('traffic.status.waiting')
    }
    const sampled = t('traffic.status.sampledAt', {
      time: dayjs.unix(report.sampledAt).format('HH:mm:ss'),
    })
    if (report.sampleIntervalSeconds <= 0) return sampled
    return `${sampled} · ${t('traffic.status.interval', {
      seconds: report.sampleIntervalSeconds,
    })}`
  }, [report, t])

  const total = report ? report.upload + report.download : 0
  const hasProcessNames = report?.processNamesAvailable ?? true

  return (
    <BasePage
      title={
        <span style={{ whiteSpace: 'nowrap' }}>{t('traffic.page.title')}</span>
      }
      header={
        <Box sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
          <Typography
            variant="caption"
            color="text.secondary"
            sx={{ whiteSpace: 'nowrap' }}
          >
            {statusText}
          </Typography>
          <Tooltip title={t('traffic.status.refresh')}>
            <IconButton
              size="small"
              aria-label={t('traffic.status.refresh')}
              onClick={() => {
                void refresh()
              }}
            >
              <RefreshRounded fontSize="small" />
            </IconButton>
          </Tooltip>
        </Box>
      }
    >
      <Box sx={{ display: 'flex', flexDirection: 'column', gap: 2, pb: 2 }}>
        <Box
          sx={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            flexWrap: 'wrap',
            gap: 1,
          }}
        >
          <Tabs
            value={rangeDays}
            onChange={(_, value: number) => setRangeDays(value)}
            textColor="primary"
            indicatorColor="primary"
          >
            {RANGE_OPTIONS.map((option) => (
              <Tab
                key={option.days}
                value={option.days}
                label={t(option.labelKey)}
                sx={{ minWidth: 72 }}
              />
            ))}
          </Tabs>
          <Typography variant="caption" color="text.secondary">
            {t('traffic.series.hint')}
          </Typography>
        </Box>

        {error ? (
          <Alert severity="error">
            {t('traffic.feedback.loadFailed', {
              message: error instanceof Error ? error.message : String(error),
            })}
          </Alert>
        ) : null}

        {report && total > 0 && !hasProcessNames ? (
          <Alert severity="warning">
            {t('traffic.feedback.processNamesUnavailable')}
          </Alert>
        ) : null}

        {!report ? (
          <Box sx={{ py: 8 }}>
            <BaseEmpty text={t('traffic.feedback.notReady')} />
          </Box>
        ) : total <= 0 ? (
          <Box sx={{ py: 8 }}>
            <BaseEmpty text={t('traffic.feedback.empty')} />
          </Box>
        ) : (
          <>
            <TrafficSummary
              upload={report.upload}
              download={report.download}
              convertedUpload={report.convertedUpload}
              convertedDownload={report.convertedDownload}
              range={t('traffic.summary.range', {
                start: report.startDate,
                end: report.endDate,
              })}
            />
            <Grid container spacing={2}>
              <Grid size={{ xs: 12, lg: 6 }}>
                <TrafficSection title={t('traffic.sections.processes')}>
                  {report.processes.map((row) => (
                    <TrafficBarRow
                      key={row.name}
                      label={row.name}
                      upload={row.upload}
                      download={row.download}
                      converted={trafficConvertedTotal(row)}
                      total={total}
                      onClick={() =>
                        setSelection({
                          target: {
                            scope: 'process',
                            name: row.name,
                            host: null,
                          },
                          title: row.name,
                        })
                      }
                    />
                  ))}
                </TrafficSection>
              </Grid>
              <Grid size={{ xs: 12, lg: 6 }}>
                <TrafficSection title={t('traffic.sections.hosts')}>
                  {report.hosts.map((row) => (
                    <TrafficBarRow
                      key={row.name}
                      label={row.name}
                      upload={row.upload}
                      download={row.download}
                      converted={trafficConvertedTotal(row)}
                      total={total}
                      onClick={() =>
                        setSelection({
                          target: { scope: 'host', name: row.name, host: null },
                          title: row.name,
                        })
                      }
                    />
                  ))}
                </TrafficSection>
              </Grid>
              <Grid size={{ xs: 12, lg: 6 }}>
                <TrafficSection title={t('traffic.sections.daily')}>
                  {dailyRows.map((row) => (
                    <TrafficBarRow
                      key={row.date}
                      label={row.date}
                      upload={row.upload}
                      download={row.download}
                      converted={trafficConvertedTotal(row)}
                      total={total}
                      onClick={() =>
                        setSelection({
                          target: { scope: 'day', name: row.date, host: null },
                          title: row.date,
                        })
                      }
                    />
                  ))}
                </TrafficSection>
              </Grid>
              <Grid size={{ xs: 12, lg: 6 }}>
                <TrafficSection title={t('traffic.sections.pairs')}>
                  {report.pairs.map((row) => (
                    <TrafficBarRow
                      key={`${row.process}\u0000${row.host}`}
                      label={row.process}
                      hint={row.host}
                      upload={row.upload}
                      download={row.download}
                      converted={trafficConvertedTotal(row)}
                      total={total}
                      onClick={() =>
                        setSelection({
                          target: {
                            scope: 'pair',
                            name: row.process,
                            host: row.host,
                          },
                          title: row.process,
                          subtitle: row.host,
                        })
                      }
                    />
                  ))}
                </TrafficSection>
              </Grid>
            </Grid>
          </>
        )}
      </Box>
      <TrafficSeriesDialog
        days={rangeDays}
        target={selection?.target ?? null}
        title={selection?.title ?? ''}
        subtitle={selection?.subtitle}
        onClose={() => setSelection(null)}
      />
    </BasePage>
  )
}

export default TrafficPage
