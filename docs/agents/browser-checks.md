# Browser checks

How an agent checks the `serve` page in a browser it drives itself, on Windows.

- **Drive Chrome or Playwright's `chrome-headless-shell`, never Edge.** Each headless Edge run measured left
  an empty window in Alt+Tab, titled as the page was. It stays after Edge exits, until Explorer
  restarts.
- **Send no keys to the desktop.** They go to whatever window is in front, which may be another
  session. Send them to the page over CDP.

## Measured

On 2026-12-22, Windows 11 build 26300: each browser opened one page with a fresh profile over CDP and
was closed, then the windows Explorer still held were listed.

| Browser | How it was closed | Windows left |
|---|---|---|
| Edge, `--headless=new` | `Browser.close` | 1 |
| Edge, `--headless=new` | the tab first, then `Browser.close` | 1 |
| Chrome, `--headless=new` | `Browser.close` | 0 |
| `chrome-headless-shell` | `Browser.close` | 0 |

One run each. By then 57 windows titled `gltree` had piled up; restarting Explorer cleared them all.
`EnumWindows` does not list them, so an empty result from it does not show there are none.
