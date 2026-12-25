// 与官网图集共用机器人导出的原图。每列向两端排布，中心的三张图对应同一天的推送。
const plane = document.querySelector('.plane')
const gallery = ['day', 'next', 'evening', 'week', 'changes', 'exam', 'notice', 'sports', 'military']
const center = {
  '-1,0': 'day',
  '0,0': 'next',
  '1,0': 'evening',
  '-1,-1': 'changes',
  '0,-1': 'week',
  '1,-1': 'sports',
  '-1,1': 'exam',
  '0,1': 'notice',
  '1,1': 'day',
}
const width = 420
const gap = 18
async function build() {
  const images = new Map()
  await Promise.all(
    gallery.map(async (key) => {
      const image = new Image()
      image.alt = ''
      image.src = 'assets/' + key + '.png'
      await image.decode()
      images.set(key, image)
    }),
  )
  const fragment = document.createDocumentFragment()
  for (let x = -6; x <= 6; x++) {
    const column = []
    for (let y = -5; y <= 5; y++) {
      const key = center[x + ',' + y] || gallery[((x + 6) * 5 + (y + 5) * 7) % gallery.length]
      const source = images.get(key)
      const height = (width * source.naturalHeight) / source.naturalWidth
      const card = source.cloneNode()
      card.className = 'tile' + (x || y ? '' : ' focus')
      card.style.width = width + 'px'
      card.dataset.distance = Math.hypot(x, y)
      column.push({ card, height })
    }
    const offset = [-34, 56, -12, 40, -90, -67, 0, 49, -42, 64, -43, 85, -25][x + 6]
    let top = offset - column[5].height / 2 - column.slice(0, 5).reduce((acc, t) => acc + t.height + gap, 0)
    for (const { card, height } of column) {
      card.style.transform = `translate(${x * (width + gap) - width / 2}px,${top}px)`
      fragment.append(card)
      top += height + gap
    }
  }
  plane.replaceChildren(fragment)
  await Promise.all([...plane.children].map((el) => el.decode()))
}
function setView(scale, tilt = 19, roll = -13, dist = 3200) {
  const camera = plane.parentElement
  const factor = (camera.parentElement.clientWidth * scale) / 1280
  camera.style.transform = `scale(${factor})`
  plane.style.transform = `perspective(${dist}px) rotateX(${tilt}deg) rotateZ(${roll}deg)`
  for (const el of plane.children) {
    const distance = Number(el.dataset.distance)
    if (distance) el.style.filter = `blur(${Math.min(4, distance ** 2) * Math.min(1, scale)}px)`
  }
}
