import type { SectionKindDto } from '../../bindings/SectionKindDto'

export const KIND_OPTIONS: { value: SectionKindDto; label: string }[] = [
  { value: 'chapter', label: 'Chapter' },
  { value: 'prologue', label: 'Prologue' },
  { value: 'interlude', label: 'Interlude' },
  { value: 'epilogue', label: 'Epilogue' },
  { value: 'afterword', label: 'Afterword' },
  { value: 'author_note', label: 'Author’s note' },
  { value: 'bonus', label: 'Bonus' },
  { value: 'front_matter', label: 'Front matter' },
  { value: 'toc', label: 'Contents' },
  { value: 'copyright', label: 'Copyright' },
  { value: 'dedication', label: 'Dedication' },
  { value: 'back_matter', label: 'Back matter' },
  { value: 'unknown', label: 'Unknown' },
]

export function kindLabel(kind: SectionKindDto): string {
  return KIND_OPTIONS.find((k) => k.value === kind)?.label ?? kind
}
