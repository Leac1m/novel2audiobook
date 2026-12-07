/// <reference types="node" />
import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'

// Vitest empties `?raw` CSS imports, so the file is read directly (tests run from apps/desktop).
const css = readFileSync('src/styles/tokens.css', 'utf8')

// WCAG AA check of the design tokens (design.md §4.1): 4.5:1 for text, 3:1 for UI.
function block(css: string, selector: string): Record<string, string> {
  const start = css.indexOf(`\n${selector} {`)
  const body = css.slice(start, css.indexOf('}', start))
  const out: Record<string, string> = {}
  for (const m of body.matchAll(/--([a-z-]+):\s*([^;]+);/g))
    out[m[1] as string] = (m[2] as string).trim()
  return out
}

function oklchToLinear(l: number, c: number, hDeg: number): [number, number, number] {
  const h = (hDeg * Math.PI) / 180
  const a = c * Math.cos(h)
  const b = c * Math.sin(h)
  const l_ = (l + 0.3963377774 * a + 0.2158037573 * b) ** 3
  const m_ = (l - 0.1055613458 * a - 0.0638541728 * b) ** 3
  const s_ = (l - 0.0894841775 * a - 1.291485548 * b) ** 3
  return [
    4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_,
    -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
    -0.0041960863 * l_ - 0.7034186147 * m_ + 1.707614701 * s_,
  ].map((v) => Math.min(1, Math.max(0, v))) as [number, number, number]
}

function luminance(color: string): number {
  const m = /oklch\(([\d.]+)\s+([\d.]+)\s+([\d.]+)/.exec(color)
  if (!m) throw new Error(`cannot parse ${color}`)
  const [r, g, b] = oklchToLinear(Number(m[1]), Number(m[2]), Number(m[3]))
  return 0.2126 * (r as number) + 0.7152 * (g as number) + 0.0722 * (b as number)
}

function ratio(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number]
  return (hi + 0.05) / (lo + 0.05)
}

const themes = { light: block(css, ':root'), dark: block(css, '.dark') }

describe.each(Object.entries(themes))('%s theme contrast', (_name, t) => {
  const text: [string, string][] = [
    ['foreground', 'background'],
    ['foreground', 'card'],
    ['muted-foreground', 'background'],
    ['muted-foreground', 'muted'],
    ['primary', 'background'],
    ['primary-foreground', 'primary'],
    ['success', 'background'],
    ['warning', 'background'],
    ['destructive', 'background'],
    ['destructive-foreground', 'destructive'],
  ]
  it.each(text)('%s on %s is at least 4.5:1', (fg, bg) => {
    expect(ratio(t[fg] as string, t[bg] as string)).toBeGreaterThanOrEqual(4.5)
  })

  it('borders and the focus ring meet 3:1 for UI where required', () => {
    expect(ratio(t['ring'] as string, t['background'] as string)).toBeGreaterThanOrEqual(3)
  })
})
