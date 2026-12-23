# Medusa: Style Guide

Level: technical

<!-- overlord:standard-document -->

The [original picture](style-guide-original.png) and [Fold rules](../assets/Design.txt) govern the website. Section 12 identifies additions. Generate site CSS from `style-guide.tokens.json`. The editor keeps its own theme and controls.

## 1. Principles and brand

1. Distinguish complete programs, excerpts and expected output. Never imply that static code ran in the browser.
2. Keep the cause, its location and the correction together. Never trade the conflicting line for a shorter message.
3. Keep the page readable as a document. Use links for travel, buttons for actions. No dashboard of cards, floating toolbars or decorative labels.

Use native HTML and the [GOV.UK Design System](https://design-system.service.gov.uk/) for interaction guidance where the picture is silent, not its branding or CSS. Follow the [VS Code UX guidelines](https://code.visualstudio.com/api/ux-guidelines/overview) in the extension.

Fold is the primary mark for the Medusa programming language. The [curled husky](../assets/Medusa%20Logo.png) remains the project mascot. Place Fold beside **Medusa**: [light](../assets/Medusa-M.svg) on light grounds, [dark](../assets/Medusa-M-dark.svg) on dark grounds, [single color](../assets/Medusa-M-mono.svg) for printing in one ink or engraving. Preserve the full square view box, clear space and proportions. Display at 32 px with 8 px before the name. Minimum 16 px for an icon. Never redraw, crop, recolor, stretch or add effects.

Use [favicon.ico](../assets/favicon.ico) at 16, 32, 48, 64, 128 or 256 px. The [PNG exports](../assets/icons/) have transparent backgrounds. `medusa-N.png` exists at 16, 32, 48, 64, 128, 180, 192, 256, 512 and 1024 px, `medusa-dark-N.png` at 16, 32, 48, 128 and 512, `medusa-mono-512.png` at 512. Use the matching size or reduce the next larger one. Use 128 for the extension listing, 180 for a touch icon, 192 and 512 for site icons.

## 2. Color

The light version of Fold uses midnight navy #172942, steel blue #507FB5 and ice blue #9CD9FB. These are artwork colors, not a scale for text. The current page has a solid bar as well as a tint.

### Tokens

| Token | Dark | Light | Used for |
|---|---|---|---|
| fold-left | #C2DCF5 | #172942 | Left stroke, midnight navy in light mode |
| fold-right | #6098D0 | #507FB5 | Right stroke, steel blue in light mode |
| fold-center | #F1FBFF | #9CD9FB | Center fold, ice blue in light mode |
| background | #101D30 | #FFFFFF | Page, field, output, pressed inset |
| surface | #172942 | #F0F5FA | Header, secondary button, code, column headings |
| text | #F1FBFF | #172942 | Titles, prose, values, selected link |
| muted | #B3C9DE | #415873 | Captions, progress label, hints, comments |
| action | #9CD9FB | #205C97 | Primary button, links, keywords, current bar, progress |
| on-action | #101D30 | #FFFFFF | Primary button text in all enabled states |
| hover | #C2E8FF | #174C80 | Pointer over action |
| pressed | #79BDE9 | #123A63 | Action while held |
| selected | #203F60 | #DEEEFC | Current page only |
| border | #86A5C3 | #607D9A | Control, track, output and table edges |
| focus | #F1FBFF | #0E508D | Keyboard focus |
| success | #83E0C1 | #00624D | Confirmation and string literals |
| warning | #FFD18D | #814600 | Warning |
| error | #FFA9AE | #A3233A | Error text and invalid field edge |

### Contrast pairs

| Foreground | Background | Least |
|---|---|---|
| text | background | 4.5 |
| text | surface | 4.5 |
| text | selected | 4.5 |
| muted | background | 4.5 |
| muted | surface | 4.5 |
| action | background | 4.5 |
| action | surface | 4.5 |
| action | selected | 3 |
| hover | background | 4.5 |
| hover | surface | 4.5 |
| pressed | background | 4.5 |
| pressed | surface | 4.5 |
| on-action | action | 4.5 |
| on-action | hover | 4.5 |
| on-action | pressed | 4.5 |
| border | background | 3 |
| border | surface | 3 |
| focus | background | 3 |
| focus | surface | 3 |
| focus | selected | 3 |
| success | background | 4.5 |
| success | surface | 4.5 |
| warning | background | 4.5 |
| warning | surface | 4.5 |
| error | background | 4.5 |
| error | surface | 4.5 |

## 3. Typography

Nominal sizes at a 16 px browser default. Use relative sizes and unitless line heights. Disable ligatures in source. The code spacing matches the original's 8.25 px character advance on Linux.

| Token | Typeface | Weight | Size | Line height | Letter spacing | Used for |
|---|---|---|---|---|---|---|
| heading-l | Segoe UI, Open Sans, system-ui, sans-serif | 700 | 32px | 40px | normal | Page title, Count: 0 |
| heading-m | Segoe UI, Open Sans, system-ui, sans-serif | 600 | 24px | 32px | normal | Section or theme heading |
| heading-s | Segoe UI, Open Sans, system-ui, sans-serif | 600 | 20px | 28px | normal | Medusa, local navigation title |
| body | Segoe UI, Open Sans, system-ui, sans-serif | 400 | 16px | 24px | normal | Text, links and field values |
| label | Segoe UI, Open Sans, system-ui, sans-serif | 600 | 16px | 24px | normal | Controls, current page, panel heading |
| body-small | Segoe UI, Open Sans, system-ui, sans-serif | 400 | 14px | 20px | normal | Hints, swatch values, messages, captions |
| code | Consolas, Liberation Mono, monospace | 400 | 14px | 24px | -0.15px | Source, output, commands, diagnostic spans |

Use installed faces only. Segoe UI and Consolas are proprietary Microsoft fonts; use them under the host licence, never copy or serve them. Open Sans (Apache 2.0 or OFL 1.1 by version) and Liberation Mono 2 (OFL 1.1) are local fallbacks. Generic families follow the OS. No font files or network font requests.

## 4. Spacing, shape and elevation

Use the scale for minimums and gaps, never to clip larger text. Header and code lie on `surface`. Results have an outline and a flat title strip. No shadows or floating layers.

| Token | Value | Used for |
|---|---|---|
| space-1 | 4px | Caption gap, space between local links |
| space-2 | 8px | Mark to name, neighboring controls |
| space-3 | 12px | Control and navigation side padding |
| space-4 | 16px | Code inset, narrow gutter, state gap |
| space-5 | 24px | Major gap, panel inset, header links |
| space-6 | 32px | Rail to article, top of article |
| space-7 | 48px | Wide gutter, brand swatch height |
| radius-control | 4px | Button and field corners |
| radius-panel | 8px | Source and output corners |
| rule | 1px | Border and underline |
| inset | 2px | Invalid border, pressed inset width, focus offset |
| indicator | 3px | Focus outline and current page bar |
| target-min | 24px | Smallest standalone hit area per axis |
| target-touch | 44px | Coarse pointer hit area per axis |
| control | 40px | Control minimum size and panel title height |
| track | 10px | Progress height including edge |
| mark | 32px | Fold square in header |
| rail | 192px | Local navigation width |
| result | 400px | Wide result panel width |
| frame | 1184px | Maximum content width |
| split | 1120px | Start of side-by-side code and result |
| compact | 800px | Start of side navigation |

## 5. Components

Use visible labels as accessible names. Tab and Shift+Tab follow reading order. Every interactive part adds an `indicator`-wide `focus` outline at `inset` distance on keyboard focus, even when invalid, pressed or current. Reserve the full 5 px around the focused edge. Never clip the outline.

### Button

For an action, not a destination. Use a native button, Enter or Space. Primary (“Start”): `action` with `on-action`; on hover use `hover` and underline; while down use `pressed` with a `rule` outer edge and `inset` inner line of `background`. Secondary (“Stop”, “Reset”, “Copy”, theme): `surface`, `text`, `rule` of `border`; hover underlines with `hover` edge; press keeps the face with a `pressed` inset line. Both use `label`, `radius-control`, `control` minimum and `space-3` horizontal padding. Square − and + name their operation (“− Decrease count”, “+ Increase count”).

Disabled: native disabled, `surface`, `muted`, dashed `border`, no pointer states; explain why beside it. During work keep focus, prevent repeat activation with `aria-disabled` and a handler, and announce progress.

The theme button names the destination: “Dark theme” or “Light theme”. Start with the system preference. Remember an explicit choice across pages in local storage when available. If storage fails, still change this page. Keep focus and announce the new theme. No toggle role with a changing name.

### Links and navigation lists

Use anchors with `href`, activated by Enter. Underline `action` text, offset `space-1`, thickness `rule`. Hover uses `hover` and a thicker `inset` underline; press uses `pressed`. Group lists in separately named navigation landmarks. Local rows have `control` minimum height, `space-3` side inset and square corners. Current: `aria-current="page"`, `selected` fill, `indicator` start bar in `action`, `label` in `text`, underline retained. Keep the current color and bar on hover and press; thicken the underline. Omit absent destinations.

### Field

For editable input only. Associate a permanent `label` with the native input. Use `body` on `background`, `radius-control`, `rule` of `border`; hover changes the edge to `hover`. Preserve native selection, typing, paste and arrow keys. Empty means blank, not a placeholder label. For Epochs use numeric input, minimum 1, step 1. On invalid submission retain the value (e.g. 0), use an `inset`-wide `error` border, `aria-invalid` and a connected `aria-describedby` error. Focus the first invalid field; clear the error when corrected. Disabled: same treatment as a disabled button. The invalid edge stays on hover and focus.

### Messages and progress

Put `body-small` text next to the cause, not in a disappearing toast. Use `success` with a check and “Saved”, `warning` with “Warning: Low memory”, `error` with “Error: Enter a whole number greater than zero.”, `muted` for hints. Use a polite status for new confirmations; announce a blocking failure once, not with every keystroke. Static text is not a live region.

Label a native progress bar with its unit and position (“Epoch 6 of 10”). `track` high, `border` edge, `background` remainder and `action` fill proportional to the value. No estimate: omit the value and give the current step in words; no moving stripe. Remove it on completion and announce the result. No keyboard stop for read-only status.

### Source and result

Use a caption in `muted` naming the file or “Excerpt from …”. Selectable `pre` and `code`, `code` face on `surface`, `space-4` inset, `radius-panel`. The shared TextMate grammar maps keywords to `action`, strings to `success`, comments to `muted`, all other source to `text`. Highlighting never changes the text. Wrap long lines visually, preserving indentation and newlines for copy. Put “Read the complete program” below an excerpt. Use “Copy” with the file or excerpt in its accessible name. Copy only the displayed source, never the caption, prompt or output. Confirm after success; on refusal leave the text selectable and say how to copy manually.

Use a separate figure for the result. `rule` of `border`, `radius-panel`, `surface` strip with `label` caption, `background` body with `space-5` inset. Label static results “Expected output”; show “No output” for an empty stream. Use live controls only for an interactive example. In the original Counter the − and + buttons change Count by one, Reset returns it to zero; announce the new count without moving focus. No loading state for static examples.

### Compiler messages and editor

Use the [diagnostic contract](specification/contracts.md#diagnostics) verbatim, including severity, code, file, line, column, source, markers, related places and help. On the site use the source block treatment, severity in `error`, `warning` or `muted` for a note. No color dependency, rewritten explanations in place of the diagnostic, or alerts for static samples.

VS Code owns Problems, hover, selection, focus, key bindings, contrast and syntax colors. Supply grammar scopes, not CSS. Publish only diagnostics for the current text. Preserve related locations and clear resolved messages. Use the editor’s accessible commands: next problem, show hover, go to definition, format document. No separate webview or dialog. If the server cannot start, name the missing executable or failed path and offer a correction in the editor’s normal error notification.

## 6. Layout and navigation

Start with “Skip to content”. Then a full-width `surface` header with `space-4` vertical padding: Fold and Medusa link home, Guide / Reference / Examples in the center, theme button at the end. Guide leads to installation and the first program. Use normal page navigation, stable URLs, headings with fragment links and browser history. No sticky overlays. Static pages and selection of code work without scripts; only show enhancements when usable.

| Available width at default text size | Arrangement |
|---|---|
| From `split`, usually 1280 px | Center within `frame` with `space-7` minimum gutters. Under the header leave `space-6`. Local `rail`, `space-6` gap, article. Under the introduction put source and result side by side, `space-5` apart. At 1280 the source is 536 px and the result 400 px. |
| `compact` to below `split` | `space-5` gutters. Keep the rail. Result follows source and its actions at full width. |
| Below `compact`, down to 320 px | `space-4` gutters. Brand and theme wrap as needed, then the three links on their own line. Local links wrap as a list above the article, current bar retained. Stack source, actions, result. Allow labels, field errors and long identifiers to break; never scroll the page sideways. |

Use em breakpoints relative to 16 px. Let the frame shrink and rows grow with text. Limit prose to 72 characters per line where space permits. Keep installation steps in an ordered list with each command and its expected result together. No modal navigation.

## 7. Content

Use sentence case and direct verbs. “Save the file as `b1.dusa`. Run `medusa run b1.dusa`.” Not “Simply execute the above.” Keep case in source, commands, files and product names. Use ISO dates (2026-12-23), tabular digits for comparisons, a decimal point in program values and units with measurements. Never localize literal output.

Success says what happened (“Copied excerpt”). A hint gives the next step (“Add a grade before the last report”). A warning states the risk before the action (“Warning: The checksum differs. Do not unpack the archive.”). An error identifies the failed operation and a remedy (“Copy failed. Select the code and use your browser’s Copy command.”). Use the compiler’s own words for compiler errors.

## 8. Accessibility

Target: WCAG 2.2 AA, [NFR-5](specification.md). No exceptions planned. Each page has `lang`, a distinct title, one main heading, ordered headings, named navigation and one main landmark. Use meaningful link names. The skip link appears on focus and takes focus to main. Keep the focus outline visible across wrapping and at viewport edges. Use `target-min` or larger except inline prose links; on coarse pointers extend standalone hit areas to `target-touch` without overlap. No timed input or pointer-only action.

In forced colors let the system replace the palette. Use real borders and outlines in system colors, including a solid current bar and an outline for the pressed inset. Keep underlines, textual severity, labels and values. At 200% text and 320 px width content must remain readable in order, with no obscured focus, lost controls or page overflow.

Run automated checks on every page in both themes. Manually navigate, follow installation, copy source (including denial), and change theme; in VS Code read a diagnostic, jump to it, read a type, follow a definition and format. Repeat with keyboard alone, a screen reader, enlarged text, no color, high contrast and reduced motion. Check the supported browsers and editor in specification §4. Images of states are not evidence that the implementation passes.

## 9. Motion

Nothing moves. Focus, theme, status and progress changes are immediate, also with reduced motion. No automatic scrolling, animated fills, flashing or autoplay.

## 10. Iconography and images

No icon library. Fold is project artwork; use the supplied files unchanged (§1). Beside “Medusa” it has empty alt text. Alone as a home link it needs the name “Medusa home”. A check mark, − and + are font glyphs at the adjacent text size and weight, not separate strokes or downloaded icons. Hide redundant checks from assistive technology. Only the named counter controls use symbols without words. Prefer text for an empty state. No decorative photography; explain any teaching diagram in adjacent text and give it a short alternative.

## 11. Data visualization

No charts in this release. Use a table for comparisons, not layout. Put a caption above it, scoped header cells in `label` on `surface`, body cells in `body` on `background`, `space-2` vertical and `space-3` horizontal padding, `rule` of `border` below each row. Align words left and tabular numbers right. Put units in headings. Spell out evidence levels and missing values. Wrap cells; split wide comparisons into smaller tables with the identifying column repeated.

## 12. Example

The [binding original](style-guide-original.png) shows “Build a counter”. Its layout applies now; native UI examples belong to milestone H. The release specimen uses the `main` excerpt and expected output from [B.1 Gradebook](specification/programs.md#b1-gradebook), not a claim that the compiler has already run.

**Additions to the picture:** dark current page `#203F60`; inferred type metrics and local fallbacks; small-window layout, touch targets and system preferences; unspecified interaction, empty and failure states; copy feedback, compiler messages, tables, keyboard and screen-reader behavior. The first-release example replaces the teaching content and adds Copy. The palette, Fold assets, illustrated control states and wide layout come from the original.

The [review board](style-guide.html) loads [generated tokens](style-guide.tokens.json) over HTTP. Its upper controls are static specimens. For comparison, the example below starts light in the wide picture and dark in the narrow one. This is a preview, not the published guide.

![Both palettes, controls and status messages above the wide Gradebook page in light mode.](style-guide.png)

![The same samples stacked above the dark Gradebook page, with output after the source.](style-guide-narrow.png)

## 13. History

| Date | Change | Reason |
|---|---|---|
| 2026-12-23 | Converted the supplied two-theme board and Fold rules. Added the cases listed in §12. | Give the documentation site one set of values and keep the extension native to VS Code. |
