import {
  type TrafficSeriesQuery,
  getTrafficSeries,
  getTrafficStats,
} from '@/services/cmds'
import { useQuery } from '@/services/query-client'

const TRAFFIC_STATS_REFRESH_MS = 5000

export const useTrafficStats = (days: number, enabled = true) => {
  const { data, error, refetch } = useQuery({
    queryKey: ['getTrafficStats', days],
    queryFn: () => getTrafficStats(days),
    enabled,
    refetchInterval: enabled ? TRAFFIC_STATS_REFRESH_MS : false,
    staleTime: TRAFFIC_STATS_REFRESH_MS,
  })

  return {
    report: data,
    error,
    refresh: refetch,
  }
}

export const useTrafficSeries = (
  days: number,
  query: TrafficSeriesQuery | null,
) => {
  const { data, error } = useQuery({
    queryKey: [
      'getTrafficSeries',
      days,
      query?.scope,
      query?.name,
      query?.host,
    ],
    queryFn: () => {
      if (!query) return Promise.resolve(null)
      return getTrafficSeries(days, query)
    },
    enabled: query !== null,
    refetchInterval: query !== null ? TRAFFIC_STATS_REFRESH_MS : false,
    staleTime: TRAFFIC_STATS_REFRESH_MS,
  })

  return {
    series: data,
    error,
  }
}
