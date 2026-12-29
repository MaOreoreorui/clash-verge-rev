export interface TrafficBytes {
  upload: number
  download: number
}

export interface TrafficConvertedBytes extends TrafficBytes {
  convertedUpload: number
  convertedDownload: number
}

const UNITS = ['B', 'KB', 'MB', 'GB', 'TB'] as const

export const trafficTotal = (row: TrafficBytes) => row.upload + row.download

export const trafficConvertedTotal = (row: TrafficConvertedBytes) =>
  row.convertedUpload + row.convertedDownload

export const formatTrafficBytes = (bytes: number) => {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B'
  const exponent = Math.min(
    Math.floor(Math.log(bytes) / Math.log(1024)),
    UNITS.length - 1,
  )
  const value = bytes / 1024 ** exponent
  let fractionDigits = 2
  if (value >= 100) {
    fractionDigits = 0
  } else if (value >= 10) {
    fractionDigits = 1
  }
  return `${value.toFixed(fractionDigits)} ${UNITS[exponent]}`
}

export const trafficSharePercent = (part: number, total: number) => {
  if (total <= 0 || part <= 0) return 0
  return Math.min((part / total) * 100, 100)
}

export const formatSharePercent = (percent: number) => {
  if (percent <= 0) return '0%'
  if (percent < 0.1) return '<0.1%'
  if (percent >= 10) return `${percent.toFixed(0)}%`
  return `${percent.toFixed(1)}%`
}
