<p align="center">
  <img src="data/org.talesam.Pulse.svg" alt="Pulse icon" width="128" height="128">
</p>

<h1 align="center">Pulse</h1>

<p align="center">
  <strong>One tap. Perfect timing.</strong><br>
  The arcade game for the Linux desktop, native in GTK 4 and libadwaita.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-2024-CE422B?logo=rust&logoColor=white" alt="Rust, 2024 edition">
  <img src="https://img.shields.io/badge/GTK-4.20%2B-4A86CF?logo=gtk&logoColor=white" alt="GTK 4.20 or newer">
  <img src="https://img.shields.io/badge/libadwaita-1.8%2B-3584E4?logo=gnome&logoColor=white" alt="libadwaita 1.8 or newer">
  <img src="https://img.shields.io/badge/languages-30-00BFA5" alt="30 languages">
</p>

<p align="center">
  <a href="https://play.google.com/store/apps/details?id=org.talesam.pulse"><img src="https://play.google.com/intl/en_us/badges/static/images/badges/en_badge_web_generic.png" alt="Get it on Google Play" height="80"></a>
</p>

<p align="center">
  <img src="docs/images/game.png" alt="A run in phase 2: the pointer, its trail and the lit zone" width="640">
</p>

A pointer runs around a shape. Tap when it crosses the lit zone: the closer to
the middle, the more it pays. Every hit turns the pointer around and speeds it
up. How far can you go?

## ✨ Features

- **Five shapes, endless phases:** each phase starts over faster and tighter
- **Special zones:** golden, double, ghost and shield
- **Perfect streaks:** hit the middle in a row and multiply your orbs up to ×9
- **Looks to unlock:** pointers, themes, backgrounds and trails, bought with
  orbs you earn by playing, never with money
- **Daily bonus and capsules** for coming back and for beating your record
- **Online ranking:** weekly and all-time, optional, without an account
- **Serene mode:** no game over, for calm practice
- **Focus mode:** silences notifications while you play
- **Share card:** copy or save an image of your score
- **Light on your computer:** at rest, the menu and a finished run stop drawing

## 📸 Screenshots

| Menu | Result |
|:---:|:---:|
| <img src="docs/images/menu.png" alt="Main menu with the Play button"> | <img src="docs/images/result.png" alt="End of a run with a new record"> |
| **Customize** | **Share card** |
| <img src="docs/images/customize.png" alt="Shop with pointers to unlock"> | <img src="docs/images/share.png" alt="Card with the score, ready to share"> |

## 🎮 How to play

You do not need a mouse. Tap in any of these ways:

| Key | What it does |
|---|---|
| <kbd>Space</kbd> or <kbd>T</kbd> | Tap; also starts a run and plays again |
| Mouse click or touch | Tap, anywhere on the field |
| <kbd>Esc</kbd> | Back |
| <kbd>F11</kbd> | Fullscreen |
| <kbd>Ctrl</kbd> + <kbd>,</kbd> | Preferences |
| <kbd>Ctrl</kbd> + <kbd>Q</kbd> | Quit |

## 📦 Installation

### Arch Linux, Manjaro and BigLinux

```bash
git clone https://github.com/talesam/pulse.git
cd pulse/pkgbuild
makepkg -s
sudo pacman -U pulse-game-*.pkg.tar*
```

### Other distributions

You need Rust 1.92, GTK 4.20, libadwaita 1.8, Pango 1.56, libsoup 3, ALSA, make and
gettext, with their development files.

```bash
git clone https://github.com/talesam/pulse.git
cd pulse
make build
sudo make install
```

To try it without installing, use `make run`.

## 🌍 Languages

Bulgarian, Chinese (Simplified and Traditional), Croatian, Czech, Danish,
Dutch, English, Estonian, Finnish, French, German, Greek, Hebrew, Hungarian,
Icelandic, Italian, Japanese, Korean, Norwegian, Polish, Portuguese (Brazil and
Portugal), Romanian, Russian, Slovak, Spanish, Swedish, Turkish and Ukrainian.

The game follows the language of your system. To see another one:

```bash
LANGUAGE=ja pulse-game
```

## 🛠️ Development

```bash
make run     # build and run without installing
make check   # format, lints, tests, translations and metadata
make pot     # refresh the translation template after changing a text
```

| File | What it decides |
|---|---|
| `src/engine.rs` | Rules of a run; knows nothing of the interface |
| `src/progress.rs` | Orbs, unlocked items, daily bonus and the saved file |
| `src/catalog.rs` | Items, prices and what unlocks them |
| `src/draw.rs` | Pointers, trails, themes and backgrounds |
| `src/game.rs` | A run on screen: input, effects and result |
| `src/ranking_api.rs` | Requests to the ranking server |

Progress is kept in `~/.local/share/pulse-game/progress.json`.
`PULSE_RANKING_URL` points the game at another ranking server, for tests.
After `make pot`, merge the template into each `po/*.po` with `msgmerge --update`.

## 📱 On Android

Pulse is also an Android game, free on Google Play. Learn more at
[pulse.talesam.org](https://pulse.talesam.org).

<p align="center">
  <a href="https://play.google.com/store/apps/details?id=org.talesam.pulse"><img src="https://play.google.com/intl/en_us/badges/static/images/badges/en_badge_web_generic.png" alt="Get it on Google Play" height="80"></a>
</p>

Android, Google Play and the Google Play logo are trademarks of Google LLC. The
Android robot is modified from work created and shared by Google and used
according to the [Creative Commons 3.0 Attribution License](https://creativecommons.org/licenses/by/3.0/).

## 📄 License

Copyright © 2026 Tales A. Mendonça. All rights reserved.

The Rubik font comes under the [SIL Open Font License](data/fonts/OFL.txt).

---

<p align="center">
  <a href="https://pulse.talesam.org">Website</a> •
  <a href="https://github.com/talesam/pulse/issues">Issues</a>
</p>
