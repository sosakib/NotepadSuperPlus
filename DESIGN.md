# The design of Notepad Super Plus

This page says how the app should look and feel, and why. The numbers live in the code, in
[`style.rs`](crates/nsp-app/src/style.rs) (steps), [`paint.rs`](crates/nsp-app/src/paint.rs)
(surfaces), [`motion.rs`](crates/nsp-app/src/motion.rs) (movement) and
[`theme.rs`](crates/nsp-core/src/theme.rs) (colours). If this page and the code disagree, one of
them has a bug.

## Five rules

1. **The text is the brightest thing in the room.** Everything around it is glass, everything
   under it is paper. Light, colour and movement stay out of the writing area.
2. **What you press is a pill, a circle or a lens. What you read stands on a rounded rectangle.** The two
   can be told apart without colour.
3. **One leading button in each view.** It is solid ink. All others are clear glass.
4. **One hue for each theme.** Red, amber and green keep their meaning and are used for nothing
   else. The light on the glass has the hue of the theme too, in every shade from dark to white.
5. **Nothing moves without a reason.** Movement shows where something came from. It is short,
   and *Reduce motion* turns all of it off.

## Buttons

| Kind | Looks like | Used for |
|---|---|---|
| Leading | Solid ink, white by night and nearly black by day | The one thing most people came to do: Save, Export, Open |
| Glass | Clear, with a lit upper edge | Every other choice |
| Danger | Glass with red words | Losing something. Never solid, so it doesn't invite |
| Icon | A circle of 28 to 36 | Tools with a well known symbol. The name appears when pointed at |

A button rises by one pixel when it is pointed at and gives way a little when it is pressed. Its
name, its role and its state are spoken by screen readers. The focus ring is two pixels of the
accent colour and lies outside, so it never covers the words.

**Ink does, a lens tells.** Solid ink is a button that does something. A lens shows where you are.
It slides to the next place instead of vanishing here and appearing there. There are two:

* **The clear lens** lies on the open tab, on the chosen view and on the page of the settings. It is
  brighter glass and has no colour. On the switch it leans towards what you point at.
* **The lit lens** lies on the side menu, and small on a setting that is switched on. It glows in the
  colour of the theme, and nothing else in the liquid themes does.

**The side menu** is a sheet of the same glass as the panel beside it. The name of each place stands
below its icon, because an icon alone is a guess. In a window below 760, or when the names are
switched off, it is narrower and the name appears beside it at once. The lens hangs on the pointer
like a drop, gets longer the faster it moves, and goes home when the pointer leaves. The open panel
keeps its colour meanwhile, so one never loses the place.

There are six ways to show it, in *Settings → Side menu*. They are painted by
[`rail.rs`](crates/nsp-app/src/rail.rs), on the menu and on their own small pictures alike.

| Way | What it does |
|---|---|
| Liquid lens | Follows the pointer and stretches. The one to start with |
| Neon lens | Goes from place to place, with a stronger glow |
| Bounce | A ball that jumps in an arc and gets flat where it lands |
| Neon wave | The edge of the menu is a line of light that bulges at the place |
| Spotlight | A lamp at the edge that shines on the place |
| Floating button | A ball that sits in the edge and carries the icon |

**A hand brings light.** Glass gets brighter below the pointer: the side menu, buttons, cards, the
search field. The light on every rim turns towards it as well. Paper stays as it is.

**One light for all rows.** In menus and in the command palette the light behind a row slides from
row to row, so the eye keeps hold of it.

**Fields** are pills as well. The one in the header says what it does, *Go to file*, and which keys
do the same.

## Steps

Only these sizes are used.

| | |
|---|---|
| Text | 11 key caps and counters · 12 notes · 13 everything else · 14 leads · 17 titles · 32 the start page |
| Corners | 6 key caps · 10 tabs and rows · 14 bars and the lens · 16 menus and cards · 18 the page and the panels · 22 dialogs · 26 the window |
| Heights | 28 rows · 34 controls · 36 large targets |

**Corners share one middle**, as on Apple's devices. The corner of what lies inside is that of what
lies around it, less the gap between the two, so the gap is as wide in the corner as along the sides:

| Around | less the gap | is inside |
|---|---|---|
| Window 26 | 8 | panels and the page 18, and the capsules in the header, which are 36 high |
| Panel 18 | 4 | the tab bar, the status bar and the lens 14 |
| Bar 14 | 4 | a tab 10 |
| Tab or row 10 | 4 | a key cap 6 |
| Panel 18 | 8 | a row 10 |
| Menu or card 16 | 6 | a row 10 |
| Dialog 22 | 8 | a page of the settings, a row of the palette 14 |

A test holds the numbers to that. Buttons and fields that stand on their own are capsules, half as
round as they are high. The close button of a Mac lies on the middle of the window's corner.

**The window** gets its 26 from macOS, which gives them to windows with a toolbar. Ours is empty. The
blurred desktop is a view of the system inside the window, so it has exactly the same corners. Windows
11 rounds its windows by 8, and on Linux it is up to the desktop.

**Corners have no kink.** An ordinary round corner glues a quarter of a circle to two straight
lines. Where they meet, the bend jumps from nothing to its full strength, and light that runs along
an edge of glass shows it. Here the bend starts 1.53 times earlier and grows, as on Apple's devices.
The corner is a part of a superellipse and passes through the middle of the circle it stands for,
so it looks as large as before. A pill gets longer, softer ends, and a circle stays a circle. There
is one formula, in [`corner.rs`](crates/nsp-glass/src/corner.rs). The shaders and everything that is
painted use it, so use `paint::round` and `paint::ring` and not the shapes of the toolkit.

The interface is set in Inter, the text in Cascadia Code, JetBrains Mono or a font of your own.
Symbols are from Lucide, in one weight.

## Movement

What appears starts fast and settles gently, in less than a fifth of a second. What travels hangs on
a spring, so it can turn around on its way without a jerk. The spring of a lens is a trace of life
without a wobble, the one behind rows has none at all. The numbers are in
[`motion.rs`](crates/nsp-app/src/motion.rs).

When everything has arrived, the window stops drawing. A test looks after that for each kind of
menu. With *Reduce motion* everything is where it belongs at once.

## Liquid glass

Eight themes are made of real glass: *Liquid Glass*, *Liquid Glass Light*, *Claret*, *Claret Night*,
*Tide*, *Dusk*, *Lagoon* and *Prism*. The engine in [`crates/nsp-glass`](crates/nsp-glass) takes the picture below a
pane, blurs it, bends it at the edges like a lens, and puts a
tint and a lit edge on top.

**Behind the glass** lie four large sheets of paper in the colours of the theme. Glass over a
smooth gradient looks flat, it needs a few clear edges to melt. Where the system can blur what is
behind a window, the desktop itself takes their place: Windows 11, macOS and KDE.

**One lamp lights every rim.** It hangs at the upper left. Where it is nearest, a rim is almost white,
from there it runs through the hue of the theme into the dark, and the opposite side answers softly. A
little of the light spills into the glass and around it. The lamp glides after the pointer, so the
light runs round every panel, tab and card with it. When the app starts or gets another theme, it goes
round the window once. The hue is the `rim` of a theme: silver in *Prism*, mint in *Lagoon*, coral in
*Liquid Glass*. The shaders and `paint::rim` share one formula, `lit` in
[`nsp-glass`](crates/nsp-glass/src/lib.rs).

**Each surface has its own glass**, thin where little text stands on it and frosted where more
does.

| Surface | Blur | Tint | Lens at the edge |
|---|---|---|---|
| Header, tabs, status | 10 | 60 % | strong and clear, the text scrolls below them |
| Side panel | 26 | 60 % | soft |
| Side menu | 18 | 72 % by night, 62 % by day | soft |
| Find card, messages | 16 | 76 % | medium |
| Menus | 24 | 80 % | medium |
| Dialogs | 38 | 84 % | wide |
| The page | none | 83 to 86 % | none. It is paper, not glass |

**By day each layer is whiter than the one below it. By night each is a little lighter.** So one
always knows what lies on top.

### When glass isn't possible

| If | then |
|---|---|
| there is no graphics card | the panes are painted: the same colours and edges, without blur. What lies over text is solid |
| the system asks for less transparency, or *Reduce transparency* is on | every pane is solid, and the desktop stays out |
| the system can't blur the desktop | the window paints a scene of its own |

`NSP_GLASS=on` or `off` and `NSP_DESKTOP=on` or `off` decide it by hand, for tests.

## Colour and contrast

Tests measure every theme, and a theme that fails can't be merged:

* Text has 4.5 to 1, accents and symbols 3 to 1.
* The same for text on every glass surface, over the darkest and the brightest picture that could
  lie below it.
* The same over the scene of the theme, for the names on the side menu, and for the icon and the
  name on the lens.

## Adding something

* Look for a step, a surface or a button that exists before making a new one.
* Give it a name for screen readers and a way to reach it with the keyboard.
* Look at it in *Liquid Glass*, *Claret*, *Prism*, *Miami Sunset* and *High Contrast*, in a window 640 wide,
  and with `NSP_GLASS=off`.
* What moves on its own costs power. A window that nobody touches must not draw.

* To see it without starting the app, write a scene and let the app take
  [pictures](assets/screenshots/README.md) of itself.

## Where it comes from

The buttons and the rule of one hue come from *One hue glass*, a design system by the owner of this
project. It was made for dashboards. An editor is looked at for hours,
so its splash screen, counting numbers, hatched areas and swelling icons were left out.

The corners without a kink and the six ways of the side menu
follow two short films about design: [one on Apple's corners](https://www.instagram.com/p/DgHo3AxIw75/)
by metic.studio and [one with six glass menus](https://www.instagram.com/p/Dfal33nCpt0/) by
me20.studio. Only the ideas are from there. The drawing, the shaders and the movement were written
for this app.
