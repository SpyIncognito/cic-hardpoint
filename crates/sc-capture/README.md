# sc-capture

Reads a contract page off the game's screen, only when the player presses for it, and returns
the text under the page's two headings for the contract parser (`sc_cargo::parse_page`).

## What it does

1. **Find the game window** by its process (`StarCitizen.exe`) and a title setting
   (default `Star Citizen`, matched at the start, case ignored). A window that is gone or not
   valid gives `NoGameWindow`; a minimised one gives `Minimised`.
2. **One picture**: `PrintWindow` with `PW_RENDERFULLCONTENT` (works with the game behind other
   windows). If that comes back black, one frame from `Windows.Graphics.Capture` (Windows draws its
   yellow border round the window for that frame). Both black: `Blank`, which says to use
   borderless windowed.
3. **Two passes with the Windows OCR** (`Windows.Media.Ocr`, English):
   - pass one reads the whole picture only to find "PRIMARY OBJECTIVES" and "DETAILS" by their
     word rectangles; its words are dropped as soon as the panels are found;
   - pass two reads only the panel under each heading (side by side, or stacked; a panel ends at
     the button row, or after a gap of four heading heights). Everything else on the screen, such
     as the bottom bar with the player's name and balance, is never kept, returned or logged.
   - Amounts are read again from a 2x crop. Where the first read is unclear (`O/S`) the enlarged
     one is used; where both are clear and disagree, the digits become `S` so the parser marks
     them for checking.

The picture lives in memory for one read: it is never written to disk, logged or returned.
`read_picture` does steps 3 on a picture file the player dropped.

## API

```rust
sc_capture::capture_contract(title) -> Result<String, CaptureError>   // blocks: run on a blocking thread
sc_capture::read_picture(bytes)     -> Result<String, CaptureError>
sc_capture::available()             // true on Windows
CaptureError::code()                // "noGameWindow", "minimised", ...; Display is the player's text
```

On other platforms both return `CaptureError::Unsupported`, which says to paste the text.

## Unsafe code

The workspace forbids unsafe code. This crate denies it instead, and only `src/win/win32.rs`
allows it: window enumeration, `PrintWindow` into a GDI bitmap, and the Direct3D device and
capture item that `Windows.Graphics.Capture` starts from. Each block says why it is sound. The
WinRT calls (OCR, picture decoding, the frame pool) are safe in the `windows` crate.

## Test

```sh
cargo test -p sc-capture                                              # crop, scale, the two passes
cargo xwin check --target x86_64-pc-windows-msvc -p sc-capture        # the Windows code compiles
```

The panel finding and the digit merge are tested on synthetic word rectangles. The Windows calls
can only be tried on a Windows PC with the game.
