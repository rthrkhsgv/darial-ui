<p align="center"><img src="docs/images/icon.png" width="128" alt="A line of mountains over mountains"></p>
<h1 align="center">Darial UI</h1>
<p align="center">A glass shell for Windows 11: a floating bar, and a desktop with tiles, a clock, a calendar, notes and a planet you can spin.</p>
<p align="center"><a href="../../releases/latest">Download</a> · <a href="README.ru.md">По-русски</a> · <a href="CHANGELOG.md">What is new</a></p>

![The settings, the weather, the planet with cities, and the bar](docs/images/screens.jpg)

![Four views of the glass globe: a net of points and lines over the continents, and solid land](docs/images/planet.png)

Darial UI takes the place of the taskbar, the Start menu, Alt+Tab and the quick settings, and puts glass widgets on the
desktop. It is one native program written in Rust. No browser engine, no background service, no account.

**It is built on [Smooth](https://github.com/fursonek/smooth) by fursonek and its contributors.** The bar, the panels, the
glass and the care for your taskbar are theirs. Darial UI is a changed version of Smooth 0.6 under the same licence, and is not
connected with its authors. Please do not send them reports about this version.

> **This is 1.0 beta.** It has been used on a single computer so far, so expect rough edges. Want a careful look first?
> `Darial.UI.exe --try` starts it next to the normal taskbar and takes no keys. To go back at any time, quit it: right-click the bar,
> *Quit*. **Found a bug? [Tell us](../../issues/new/choose)**, in English or Russian.

## What Darial UI adds

**On the desktop** (*Settings → Desktop*):

- **Planet.** A round globe of glass. It turns slowly by itself. Drag to spin it, click it: the nearest city, its time and weather. A star keeps the city
  on the desktop, the magnifier finds any other. Turn the wheel over it to see what time it will be there later. Night falls
  where it is night. Click the card of a city for the forecast by hours and days.
- **Calendar.** Click a day and add something to do, an event, an alarm or a birthday, right there: `18:30 Dinner`,
  `Mum 1970`. Repeats, holidays of your country, moved working days in Russia, the moon, what comes next,
  and the events of the calendars you have added. Reminders can also come to Telegram, through a bot of your own.
- **Clock** with digits or hands, **notes** with text and photos, **tiles** of glass instead of icons.
- **Liquid glass** for all of it and the bar: clear, bending the wallpaper at its edges. *Settings → Appearance → Background*.

**On the bar:** rates of currencies and coins, matches with live scores (football, basketball, ice hockey, tennis, fights, Formula 1 and, with a free key, esports; teams, athletes or whole tournaments), news from public Telegram channels. Islands
can be moved from the settings too.

**In games** the widgets hide, notifications wait and nothing is fetched; alarms still ring. *Settings → General → Game mode*.

**Black cursors:** four sets of our own and Bibata Modern Classic. Yours come back with one click.

![Five sets of black cursors](docs/images/cursors.png)

**A backup** of settings, notes, calendar and cities in one file: *Settings → About*. It holds the private addresses of your
calendars, so keep it to yourself.

**Around it:** all windows at once on <kbd>Win</kbd>+<kbd>Tab</kbd>, with the minimised ones as they were; Explorer in the
colours of the bar; a choice of typefaces; Yandex among the search engines; Russian news and leagues.

Everything Smooth 0.6 does is here as well. Its [README](https://github.com/fursonek/smooth#readme) shows it best.

## Getting it

Download `Darial.UI.exe` from the [latest release](../../releases/latest). It is one file:

```
Darial.UI.exe --try        beside the Windows taskbar, no keys taken
Darial.UI.exe              the real thing
Darial.UI.exe --install    copies it to your programs, with a shortcut
Darial.UI.exe --quit       ends it; the taskbar comes back
Darial.UI.exe --restore    brings the taskbar back if anything went wrong
Darial.UI.exe --uninstall  removes it
```

The file is not signed, so Windows SmartScreen may warn about it the first time. Compare its SHA-256 with the one in the
release, or build it yourself: get [Rust](https://rustup.rs) and the Visual Studio C++ build tools, then `cargo build --release`.

Needs Windows 11 on x64. Settings, notes and the calendar live in `%LOCALAPPDATA%\DarialUI`.

## Removing it

From version 1.0 beta 3: *Settings → About → Remove Darial UI*. In earlier ones, or if it does not start:

1. Press `Win`, type `PowerShell`, open it, paste this line and press Enter:

   ```powershell
   $f="$env:LOCALAPPDATA\Programs\Darial UI\Darial UI.exe"; if (!(Test-Path $f)) { $f="$HOME\Downloads\Darial.UI.exe" }; & $f --uninstall
   ```

   It finds the program by itself, installed or only downloaded. If the downloaded file is not in your Downloads, say where it
   is: `& "D:\Folder\Darial.UI.exe" --uninstall`.
2. It asks whether to remove Darial UI, and then whether your settings, notes and lists should go too. Answer *No* to the second
   question if you may come back.
3. Delete the `Darial.UI.exe` you downloaded.

The taskbar and your desktop icons return, as do the cursors you had before, and Darial UI no longer starts with Windows. If you kept the
settings and change your mind, delete the folder `%LOCALAPPDATA%\DarialUI`.

**Not in *Installed apps*?** That is as it should be if you only ran the downloaded file. It is listed there after `--install`, and can
then be removed from there as well.

Only want a break? Right-click the bar and choose *Quit*. If it starts with Windows, switch that off first under *Settings → General*.

## Your taskbar always comes back

What the taskbar was like is written down before it is hidden. A second, tiny process waits for the first and puts the taskbar
back when Darial UI quits, crashes or is killed. No system file is touched, nothing is injected, no administrator rights are needed.

## Privacy

There is no telemetry and no account. One thing is on from the start and can be switched off under *Settings → About*: a few times
a day GitHub is asked whether there is a new version. Copies you build yourself do not ask. Everything else is used only once
you switch it on:

| | |
|---|---|
| Weather | what you type to find a town, to [Open-Meteo](https://open-meteo.com); then coordinates to the sources: Open-Meteo, [Yr](https://www.yr.no) of MET Norway, and [Yandex](https://yandex.ru/pogoda) with a key of your own; once an hour the area, then the nearest airport, to [aviationweather.gov](https://aviationweather.gov) |
| Planet | what you type to find a city, to Open-Meteo; then coordinates of your cities to Open-Meteo, Yr and aviationweather.gov |
| Holidays | the code of your country, to [Nager.Date](https://date.nager.at) and [isdayoff.ru](https://isdayoff.ru) |
| News | the names of the channels you add, to `t.me` |
| Rates | [jsDelivr](https://www.jsdelivr.com) and [Kraken](https://www.kraken.com) |
| Matches | what you type to find a team, and the leagues of those you follow, to ESPN and fnl.pro; esports to [PandaScore](https://pandascore.co) with a key of your own |
| Reminders in Telegram | what is due, to `api.telegram.org`, with the key of your own bot, which stays on your computer encrypted by Windows |
| GitHub, calendars, AI limits | the names and addresses you enter |

Alarms ring only while the computer is on and awake.

## Who made it

- **[rthrkhsgv](https://github.com/rthrkhsgv)**: the idea, the direction, and trying everything on a real computer.
- **Claude**, the AI by Anthropic: the code of this version, written in conversation with him.
- **fursonek and the contributors of Smooth**: the program all of this stands on. [CREDITS.md](CREDITS.md) names everyone whose proposals were taken on top.

## Languages

The languages of Smooth 0.6, and Georgian, Armenian and Ossetian (made with a translator, a speaker has yet to look through it). Russian is written
by us; the other translations of the new parts were made by Claude and
have not been read by native speakers.
Corrections are welcome: one text per line in [`crates/core/src/lang`](crates/core/src/lang).

## Licence

Free software under the [GNU GPL, version 3](LICENSE), like Smooth itself. If you pass on a changed version, pass on its source too.
`motion`, `shapes` and `compose` can be used under MIT or Apache 2.0, as in Smooth.

Weather data by [Open-Meteo](https://open-meteo.com) and [MET Norway](https://api.met.no), both CC BY 4.0, and by [Yandex Weather](https://yandex.ru/pogoda) for those who enter a key. Reports of airports by the [Aviation Weather Center](https://aviationweather.gov). The map is made from [Natural Earth](https://www.naturalearthdata.com),
public domain. Names of cities and countries come from [Unicode CLDR](https://cldr.unicode.org), Unicode License v3.

The cursors Bibata Modern Classic are by [Abdulkaiz Khatri](https://github.com/ful1e5/Bibata_Cursor), GPL-3.0. Ours are drawn by
[`art/cursors/build.py`](art/cursors/build.py).

Not affiliated with or endorsed by Microsoft, Telegram or Anthropic. Windows is a trademark of Microsoft.
