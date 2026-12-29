// What Windfall has made, one entry for each. A new one is added here and nowhere else.
// The first six that are ready stand on the first screen, the others in the row "More it has made".
//
//   id      a short name of its own
//   ready   false keeps it off the page until its address is online
//   said    the exact words that were said; short: the few of them that name it in the list
//   time    how long it took, as in its own README; later: the same as words over the picture
//   what    what came of it. phone and wide: a line that is added on small and on large screens
//   page    where it lies under linkoinsight.github.io, and at github.com/linkoinsight
//   kind    play, print or look (the picture on the button); verb: what the button says
//   keys    how it is steered, shown while it runs on a computer. esc: it has a use of its own for Esc, which elsewhere leaves it
//   film    a loop, wide, with the thing itself to the right; still: its first picture; thumb: the small one
//   near    where the thing is in the picture and how much closer small screens go to it
//   world   the colours the page takes: top and foot of the page, text, softer text, the button and its text, the shade behind the words
//   start   presses the thing's own start, so that one press is enough. w is its window; when(ready, then) waits until it is ready
window.WORKS = [
  {
    id: 'cat', ready: true, kind: 'play', verb: 'Play it', page: 'cat',
    said: 'Hey Windfall, turn my drawing into a game. The cat is scared of cucumbers.', short: '… turn my drawing into a game.',
    time: '14 minutes', later: '14 minutes later', what: 'a game with six levels, out of a doodle in Paint.', wide: 'No person wrote any of the code.',
    phone: 'One more request, 9 minutes, and it fits a phone.',
    keys: 'Arrow keys to run, space to jump. A scared cat jumps higher.', esc: true,
    thumb: 'img/thumb-cat.webp', live: true,
    world: { top: '#ffffff', foot: '#ffffff', ink: '#17201b', soft: '#56625c', button: '#ff8a34', on: '#17201b', shade: '#ffffff00' },
    start: (w, when) => setTimeout(() => when(() => w.press, () => w.press('play')), 350),
  },
  {
    id: 'solar', ready: false, kind: 'play', verb: 'Fly there', page: 'solar-system',
    said: 'Make me a web page where I can fly around the solar system. Do it in the background.', short: '… fly around the solar system.',
    time: 'about 30 minutes', later: 'About 30 minutes later', what: 'every planet, where it is right now. Fly there, or steer yourself.',
    keys: 'Click a planet to fly there, or hold W and steer yourself.',
    film: 'media/world-saturn.mp4', still: 'img/world-saturn.webp', thumb: 'img/thumb-solar.webp', near: { x: 92, y: 76, zoom: 1.4 },
    world: { top: '#020208', foot: '#04050d', ink: '#ffffff', soft: '#c9cbda', button: '#f3dcaa', on: '#1a1408', shade: '#020208cc' },
    start: (w, when) => when(() => w.document.body.classList.contains('ready'), () => w.document.querySelector('#go').click()),
  },
  {
    id: 'paris', ready: true, kind: 'play', verb: 'Ride it', page: 'paris-at-sunset',
    said: 'Build me a game where I can ride a bike through Paris at sunset.', short: '… ride a bike through Paris at sunset.',
    time: 'some hours', later: 'Some hours later', what: 'from Notre-Dame to the Eiffel Tower, with sixteen postcards on the way. Made in two requests.',
    keys: 'Up arrow to pedal, left and right to steer.', esc: true,
    film: 'media/world-paris.mp4', still: 'img/world-paris.webp', thumb: 'img/thumb-paris.webp', near: { x: 84, y: 82, zoom: 1.5 },
    world: { top: '#7f5a72', foot: '#4a3542', ink: '#ffffff', soft: '#fff5ed', button: '#fdf0dc', on: '#3a2230', shade: '#2f1a30f2' },
    start: (w, when) => when(() => w.__ready, () => w.document.querySelector('#go').click()),
  },
  {
    id: 'car', ready: true, kind: 'play', verb: 'Race it', page: 'little-red-car',
    said: 'Make a little red car in Blender, let me watch, and then turn it into a game I can play right now.', short: 'Make a little red car in Blender …',
    time: 'a little over an hour', later: 'A little over an hour later', what: 'first the car, in Blender. Then a race for it, in a room full of toys.',
    keys: 'Arrow keys to drive. Hold space in a bend, and let go for a boost.', esc: true,
    film: 'media/world-car.mp4', still: 'img/world-car.webp', thumb: 'img/thumb-car.webp', near: { x: 86, y: 62, zoom: 1.62 },
    world: { top: '#6d5a43', foot: '#262d33', ink: '#ffffff', soft: '#efe7da', button: '#ffd25a', on: '#2a1410', shade: '#1d1712d9' },
    start: (w, when) => when(() => w.document.body.classList.contains('title'), () => w.document.querySelector('#go').click()),
  },
  {
    id: 'board', ready: true, kind: 'print', verb: 'Print it', page: 'acorn',
    said: 'Make me a board game that I can print at home, for the whole family. Take your time and do it in the background.', short: 'Make me a board game …',
    time: '14 minutes', later: '14 minutes later', what: 'a board, 72 finds, six animals and the rules. A computer played it more than 17,000 times first, to see that it was fair.',
    still: 'img/world-board.webp', thumb: 'img/thumb-board.webp', near: { x: 99, y: 73, zoom: 2.05 },
    world: { top: '#027c6e', foot: '#01635a', ink: '#ffffff', soft: '#dff5f0', button: '#ffd25a', on: '#2b1c50', shade: '#015048e6' },
  },
  {
    id: 'throne', ready: true, kind: 'look', verb: 'Spin it', page: 'controller-throne',
    said: 'Make me a 3D model of a throne for my game controller so that I can print it.', short: '… a throne for my game controller …',
    time: '35 minutes', later: '35 minutes later', what: 'with a file for a 3D printer. Nobody has printed it yet, so you can be the first.',
    keys: 'Drag to turn it, scroll to come closer.',
    film: 'media/world-throne.mp4', still: 'img/world-throne.webp', thumb: 'img/thumb-throne.webp', near: { x: 100, y: 55, zoom: 1.6 },
    world: { top: '#1d1412', foot: '#4a322a', ink: '#ffffff', soft: '#eadbd0', button: '#e2b64a', on: '#2a1a0c', shade: '#1d141299' },
  },
  {
    id: 'party', ready: true, kind: 'play', verb: 'Play it', page: 'party',
    said: 'Make us a party game for tonight. Six people, one laptop, one key each.', short: 'Make us a party game for tonight.',
    time: '8 minutes', later: '8 minutes later', what: 'Hands Off My Key! Quick games for one to six people, on one laptop or one phone. Made in three requests.',
    still: 'img/world-party.webp', thumb: 'img/thumb-party.webp', near: { x: 100, y: 74, zoom: 1.9 },
    world: { top: '#ffca27', foot: '#ffc21f', ink: '#21153b', soft: '#3a2c58', button: '#21153b', on: '#ffffff', shade: '#ffcc2e00' },
  },
  {
    id: 'calendar', ready: false, kind: 'print', verb: 'Print it', page: 'animal-calendar-2027',
    said: 'And make a calendar for 2027 that I can print, with a funny animal for every month.', short: '… a calendar for 2027 that I can print …',
    time: 'about 35 minutes', later: 'About 35 minutes later', what: 'twelve pages to print. The two photos here: U.S. Fish and Wildlife Service, and Christian Mehlführer (CC BY 2.5, cropped, bubble added).',
    still: 'img/world-calendar.webp', thumb: 'img/thumb-calendar.webp', near: { x: 100, y: 57, zoom: 1.6 },
    world: { top: '#2e4634', foot: '#233528', ink: '#ffffff', soft: '#dbe8dd', button: '#ffb45c', on: '#23180a', shade: '#2e463400' },
  },
];
