import {
  Alert,
  Box,
  Button,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Typography,
} from '@mui/material'
import { useTranslation } from 'react-i18next'

import { useTrafficSeries } from '@/hooks/use-traffic-stats'
import type { TrafficSeriesQuery } from '@/services/cmds'
import { formatTrafficBytes } from '@/utils/traffic-stats'

import TrafficSeriesChart from './traffic-series-chart'

interface TrafficSeriesDialogProps {
  days: number
  target: TrafficSeriesQuery | null
  title: string
  subtitle?: string
  onClose: () => void
}

const TrafficSeriesDialog = ({
  days,
  target,
  title,
  subtitle,
  onClose,
}: TrafficSeriesDialogProps) => {
  const { t } = useTranslation()
  const { series, error } = useTrafficSeries(days, target)
  const points = series?.points ?? []
  const upload = points.reduce((sum, point) => sum + point.upload, 0)
  const download = points.reduce((sum, point) => sum + point.download, 0)
  const total = upload + download

  const bucketLabel = !series
    ? ''
    : series.bucketHours <= 1
      ? t('traffic.series.bucketHourly')
      : series.bucketHours >= 24
        ? t('traffic.series.bucketDaily')
        : t('traffic.series.bucketHours', { hours: series.bucketHours })

  const metrics = [
    { label: t('traffic.summary.download'), value: download },
    { label: t('traffic.summary.upload'), value: upload },
    { label: t('traffic.summary.total'), value: total },
  ]

  return (
    <Dialog open={target !== null} onClose={onClose} maxWidth="md" fullWidth>
      <DialogTitle>
        <Box
          sx={{
            display: 'flex',
            alignItems: 'baseline',
            gap: 1,
            flexWrap: 'wrap',
          }}
        >
          <Typography
            component="span"
            sx={{ fontSize: 18, fontWeight: 600, overflowWrap: 'anywhere' }}
          >
            {title}
          </Typography>
          {subtitle !== undefined && (
            <Typography
              component="span"
              variant="body2"
              color="text.secondary"
              sx={{ overflowWrap: 'anywhere' }}
            >
              {subtitle}
            </Typography>
          )}
        </Box>
      </DialogTitle>
      <DialogContent dividers>
        {error ? (
          <Alert severity="error">
            {t('traffic.series.loadFailed', {
              message: error instanceof Error ? error.message : String(error),
            })}
          </Alert>
        ) : !series ? (
          <Box sx={{ py: 8, display: 'flex', justifyContent: 'center' }}>
            <CircularProgress size={28} />
          </Box>
        ) : total <= 0 ? (
          <Box sx={{ py: 8 }}>
            <Typography variant="body2" color="text.secondary" align="center">
              {t('traffic.series.empty')}
            </Typography>
          </Box>
        ) : (
          <>
            <Box
              sx={{
                display: 'flex',
                alignItems: 'flex-end',
                gap: 3,
                flexWrap: 'wrap',
                mb: 1.5,
              }}
            >
              {metrics.map((metric) => (
                <Box key={metric.label}>
                  <Typography
                    variant="caption"
                    color="text.secondary"
                    sx={{ display: 'block' }}
                  >
                    {metric.label}
                  </Typography>
                  <Typography
                    sx={{
                      fontSize: 18,
                      fontWeight: 600,
                      fontVariantNumeric: 'tabular-nums',
                    }}
                  >
                    {formatTrafficBytes(metric.value)}
                  </Typography>
                </Box>
              ))}
              <Typography
                variant="caption"
                color="text.secondary"
                sx={{ ml: 'auto' }}
              >
                {bucketLabel}
              </Typography>
            </Box>
            <TrafficSeriesChart
              points={series.points}
              bucketHours={series.bucketHours}
            />
          </>
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>{t('traffic.series.close')}</Button>
      </DialogActions>
    </Dialog>
  )
}

export default TrafficSeriesDialog
