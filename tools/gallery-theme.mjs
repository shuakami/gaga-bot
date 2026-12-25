import { readFileSync } from 'node:fs'

const palette = readFileSync(new URL('./gallery-dark.css', import.meta.url), 'utf8')

// 保留课程色相，单独调整模板内联的底色和文字混色比例。
export function darkPreview(html) {
  return html
    .replace('</style>', palette + '</style>')
    .replaceAll(/color-mix\(in srgb, (#[\da-f]+) (\d+)%, white\)/gi, 'color-mix(in srgb, $1 $2%, #242932)')
    .replaceAll(
      /color-mix\(in srgb, (#[\da-f]+) \d+%, (black|#14202b)\)/gi,
      'color-mix(in srgb, $1 50%, white)',
    )
    .replaceAll(/#E4E1DE|#D9D6D3/g, '#5e6470')
}
