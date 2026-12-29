import { getTrafficStats } from '@/services/cmds'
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
