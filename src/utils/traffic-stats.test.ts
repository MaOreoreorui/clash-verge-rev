import { describe, expect, it } from 'vitest'

import {
  formatSharePercent,
  formatTrafficBytes,
  trafficConvertedTotal,
  trafficSharePercent,
  trafficTotal,
} from './traffic-stats'

describe('traffic stats formatting', () => {
  it('formats bytes using binary units', () => {
    expect(formatTrafficBytes(0)).toBe('0 B')
    expect(formatTrafficBytes(512)).toBe('512 B')
    expect(formatTrafficBytes(1536)).toBe('1.50 KB')
    expect(formatTrafficBytes(10 * 1024 * 1024)).toBe('10.0 MB')
    expect(formatTrafficBytes(250 * 1024 * 1024)).toBe('250 MB')
  })

  it('formats shares', () => {
    expect(formatSharePercent(0)).toBe('0%')
    expect(formatSharePercent(0.05)).toBe('<0.1%')
    expect(formatSharePercent(3.24)).toBe('3.2%')
    expect(formatSharePercent(42.6)).toBe('43%')
  })

  it('clamps shares to the range total', () => {
    expect(trafficSharePercent(0, 100)).toBe(0)
    expect(trafficSharePercent(50, 0)).toBe(0)
    expect(trafficSharePercent(25, 100)).toBe(25)
    expect(trafficSharePercent(200, 100)).toBe(100)
  })

  it('sums upload and download', () => {
    expect(trafficTotal({ upload: 2, download: 3 })).toBe(5)
  })

  it('sums converted upload and download', () => {
    expect(
      trafficConvertedTotal({
        upload: 100,
        download: 200,
        convertedUpload: 20,
        convertedDownload: 40,
      }),
    ).toBe(60)
  })
})
