import { Pause, Play, X } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { convertFileSrc } from '@tauri-apps/api/core'
import { useAudio } from '../lib/audio-store'

function fmt(s: number): string {
  if (!Number.isFinite(s)) return '0:00'
  const m = Math.floor(s / 60)
  return `${m}:${String(Math.floor(s % 60)).padStart(2, '0')}`
}

/** The bottom bar. Renders only while audio is loaded, using one shared <audio> element. */
export function MiniPlayer() {
  const { src, label, close } = useAudio()
  const ref = useRef<HTMLAudioElement>(null)
  const [playing, setPlaying] = useState(false)
  const [time, setTime] = useState(0)
  const [duration, setDuration] = useState(0)

  useEffect(() => {
    const a = ref.current
    if (a && src) {
      a.load()
      a.play().catch(() => setPlaying(false))
    }
  }, [src])

  if (!src) return null
  const url = /^(https?:|blob:|data:)/.test(src) ? src : convertFileSrc(src)
  return (
    <div
      className="flex h-14 items-center gap-3 border-t border-border bg-card px-4"
      role="region"
      aria-label="Audio player"
    >
      <audio
        ref={ref}
        src={url}
        onPlay={() => setPlaying(true)}
        onPause={() => setPlaying(false)}
        onTimeUpdate={(e) => setTime(e.currentTarget.currentTime)}
        onLoadedMetadata={(e) => setDuration(e.currentTarget.duration)}
        onEnded={() => setPlaying(false)}
      />
      <button
        type="button"
        className="inline-flex size-8 items-center justify-center rounded-control hover:bg-muted"
        aria-label={playing ? 'Pause' : 'Play'}
        onClick={() => (playing ? ref.current?.pause() : void ref.current?.play())}
      >
        {playing ? <Pause className="size-4" /> : <Play className="size-4" />}
      </button>
      <span className="min-w-0 max-w-64 truncate text-[13px]">{label}</span>
      <span className="tnum w-10 text-right text-xs text-muted-foreground">{fmt(time)}</span>
      <input
        type="range"
        className="h-1 flex-1 accent-[var(--primary)]"
        aria-label="Seek"
        min={0}
        max={duration || 0}
        step={0.1}
        value={time}
        onChange={(e) => {
          if (ref.current) ref.current.currentTime = Number(e.target.value)
        }}
      />
      <span className="tnum w-10 text-xs text-muted-foreground">{fmt(duration)}</span>
      <button
        type="button"
        className="inline-flex size-8 items-center justify-center rounded-control hover:bg-muted"
        aria-label="Close player"
        onClick={close}
      >
        <X className="size-4" />
      </button>
    </div>
  )
}
