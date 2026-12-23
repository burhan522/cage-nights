![Cage Nights](docs/banner.png)

# Cage Nights

Underground cage fights for GTA VI on PengVIn (Linux), inspired by other underground fighting mods.

> **This mod is designed to work on a NON-OFFICIAL port of GTA VI on PC.**
> It may be unstable or not work properly.
>
> This mod contains:
>
> - No files belonging to Rockstar Games
> - No port or files required for a port
> - No bypassing of anti-piracy protections

| | |
|---|---|
| ![Fight](docs/shot-start.jpg) | ![Heavy hit](docs/shot-heavy-hit.jpg) |
| ![Survival Hardcore](docs/shot-survival.jpg) | ![The count](docs/shot-count.jpg) |

Taken in play with 0.5.0 and 0.5.1, cropped and brightened.

## What you do

Between 22:00 and 04:00 there are six pins on the map. Go to one and talk to Marguerite.

- **Fight card**: a night of fights with a purse for each win, up to the main event. You can bet on yourself. Bets and entry fees are paid in cash, not from BuckMe.
- **Undercard**: two others fight first. Watch, or bet on one of them at the ring. Talk to Marguerite to skip it and fight yourself.
- **Survival** ($100): six rounds, three opponents each. Take the pot after a round or go on.
- **Survival Hardcore** ($250): no last round. Every round they have more health, hit harder and come faster.

There is a referee, a count, and rules: hit somebody who is down and you get a warning, then lose money, then the fight. Weapons
stay out of the ring.

## Keys

| | Keyboard | Controller |
|---|---|---|
| Yes / next | E | D-pad right |
| Other choice / leave | Q | D-pad left |

## Settings

Everything is under **Mods > Cage Nights**, among them **Difficulty** (1 to 100, 100 cannot be knocked out), who you meet
(mixed, men, women), damage, toughness, betting, referee, music, the size of the display and the
colour of the badge on the map. **Fights stay off your record** keeps your criminal profile as it is from bell to bell of your own bouts and for three seconds after. It cannot tell a punch in the ring from anything else you do in that time.
**The game's own messages** shows notices and subtitles the way the game does; off, the mod draws them itself.

## Install

Take the zip from the [releases](https://github.com/burhan522/cage-nights/releases) or build it yourself (below). Copy the folder `dist/cage-nights` into PengVIn's `mods` folder and switch the mod on in the launcher.

## Build

You need the Rust toolchain named in `rust-toolchain.toml` and a C++20 compiler. `./build.sh` puts the finished folder into
`dist/cage-nights`. The pictures are drawn by `port/design/make.py` (Pillow and rsvg-convert).

## Status

Made for game version 1.0.2.1. Single player only. 0.6.1 has been tested in the game, though not at every venue. If something goes wrong, switch on
**Test log**, let it happen again and send `cage-nights.log` from the mod's data folder along with your report.

E, Q and the D-pad keep their usual meaning in the game: near the host and the ring one press can do both.

## Licence

GPL-3.0-or-later, see [LICENSE](LICENSE) and [CREDITS.md](CREDITS.md). Not affiliated with or endorsed by Rockstar Games or Take-Two
Interactive. No game files are included.
