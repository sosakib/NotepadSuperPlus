# The design of Notepad Super Plus

This page says how the app should look and feel, and why. The numbers live in the code, in
[`style.rs`](crates/nsp-app/src/style.rs) (steps), [`paint.rs`](crates/nsp-app/src/paint.rs)
(surfaces), [`motion.rs`](crates/nsp-app/src/motion.rs) (movement) and
[`theme.rs`](crates/nsp-core/src/theme.rs) (colours). If this page and the code disagree, one of
them has a bug.

## Five rules

1. **The text is the brightest thing in the room.** Everything around it is glass, everything
   under it is paper. Light, colour and movement stay out of the writing area.
2. **What you press is a pill or a circle. What you read stands on a rounded rectangle.** The two
   can be told apart without colour.
3. **One leading button in each view.** It is solid ink. All others are clear glass.
4. **One hue for each theme.** Red, amber and green keep their meaning and are used for nothing
   else.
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

**The switch** between source, preview and split is one capsule. The choice is solid ink.

**The rail** is a dark capsule, in light themes too, so that it is always found in the same
place. An orb in the colour of the theme sits on the panel that is open. It travels to the next
one in 0.42 seconds and stretches on its way. The names of the closed panels appear beside the
rail at once, because an icon alone is a guess.

**Fields** are pills as well. The one in the header says what it does, *Go to file*, and which keys
do the same.

## Steps

Only these sizes are used.

| | |
|---|---|
| Text | 11 key caps and counters · 12 notes · 13 everything else · 14 leads · 17 titles · 32 the start page |
| Corners | 6 chips · 10 rows and small cards · 16 menus and cards · 22 the page and the panels · half the height for whatever one presses |
| Heights | 28 rows · 34 controls · 36 large targets |

**Corners fit into each other.** Something inside a round shape has a smaller corner, by its
distance to the edge. A row of 10 lies in a menu of 16 with 6 free around it.

The interface is set in Inter, the text in Cascadia Code, JetBrains Mono or a font of your own.
Symbols are from Lucide, in one weight.

## Liquid glass

Six themes are made of real glass: *Liquid Glass*, *Liquid Glass Light*, *Claret*, *Claret Night*,
*Tide* and *Dusk*. The engine in [`crates/nsp-glass`](crates/nsp-glass) takes the picture below a
pane, blurs it, bends it at the edges like a lens, splits the colours a trace there, and puts a
tint and a lit edge on top.

**Behind the glass** lie four large sheets of paper in the colours of the theme. Glass over a
smooth gradient looks flat, it needs a few clear edges to melt. Where the system can blur what is
behind a window, the desktop itself takes their place: Windows 11, macOS and KDE.

**Each surface has its own glass**, thin where little text stands on it and frosted where more
does.

| Surface | Blur | Tint | Lens at the edge |
|---|---|---|---|
| Header, tabs, status | 10 | 60 % | strong and clear, the text scrolls below them |
| Side panel | 26 | 60 % | soft |
| Rail | 18 | 80 % | soft, always dark |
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
* The same over the scene of the theme, and for the icons on the rail and on the orb.

## Adding something

* Look for a step, a surface or a button that exists before making a new one.
* Give it a name for screen readers and a way to reach it with the keyboard.
* Look at it in *Liquid Glass*, *Claret*, *Miami Sunset* and *High Contrast*, in a window 640 wide,
  and with `NSP_GLASS=off`.
* What moves on its own costs power. A window that nobody touches must not draw.

## Where it comes from

The buttons, the rail with its orb and the rule of one hue come from *One hue glass*, a design
system by the owner of this project. It was made for dashboards. An editor is looked at for hours,
so its splash screen, counting numbers, hatched areas and swelling icons were left out.
