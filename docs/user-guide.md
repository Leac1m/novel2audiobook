# User guide

novel2audiobook turns an EPUB into one MP3 per chapter and, if you want, a single M4B
audiobook with chapter marks. Speech is made on your own computer with Piper; nothing about your
books is sent anywhere.

## First run
1. Open the app. The setup page lists what is needed: the speech engine (Piper), FFmpeg, a voice
   and an output folder. Each step shows what it will download and how big it is.
2. When the checklist is done it plays a short sample so you know it works.
3. You can redo any step later in **Settings**. **Settings → Diagnostics** shows what the app
   found and can copy a report for a bug.

## Converting a book
1. **Library → Add**: choose an EPUB. The app finds the chapters.
2. **Chapters**: check the list. Rename, merge or split chapters, move them up or down, and
   untick front matter or anything else you do not want read. Warnings list things worth a look.
3. **Preview**: read exactly what will be spoken for a chapter. Use boundary mode (the button or
   `B`) to split or merge at a paragraph. The text is never edited, only spacing is tidied.
4. **Voice**: pick a voice, play a sample, adjust the controls that voice supports, and test a
   real chapter.
5. **Add to queue**. The **Queue** page shows progress, lets you pause, resume, cancel and
   reorder, and has a "Stop after the current book" option.
6. **Output**: play chapters, open the folder, and **Build M4B** when you are happy.

## Good to know
- Finished chapters are kept if you pause, cancel, quit or the computer loses power. Starting
  again continues where it stopped.
- If a chapter fails, the rest still convert. Retry the failed ones from the Queue.
- If you rename a chapter or move a boundary after it was made, Output marks it **Out of date**.
  Nothing is remade until you press Regenerate and confirm.
- If the M4B fails, your MP3 files are untouched and you can try again.
- Command line: `n2a convert`, `n2a output`, `n2a regenerate`, `n2a m4b` do the same jobs
  without the window (run `n2a --help`).

## Troubleshooting
| You see | Try |
|---|---|
| "The speech engine could not be found" and a paused queue | Settings → Voices: reinstall or point at your own Piper, then Resume. No work is lost. |
| A voice is missing | Settings → Voices, install it again. |
| "Not enough space" | Free space or choose another output folder, then Resume. |
| Output folder cannot be written | Pick a folder you own in Settings. |
| M4B build failed | Read the message under the M4B card, fix it, then Try again. The MP3s are fine. |
| Chapter names look wrong | Rename them on the Chapters page. Titles come from the book's contents, never its filenames. |

## Known limitations
- Chapters cannot be reordered by dragging yet (buttons and Alt+Arrow work).
- A chapter's text is read-only; to change where it starts or ends, move the boundary.
- One conversion runs at a time.
- The M4B is not marked out of date when chapters change; rebuild it by hand.
- English-first chapter detection (Chinese 第N章 numbering is supported).
- Piper voices vary in quality and each has its own licence, shown before download.
- Windows has not been tested yet.
