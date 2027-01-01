# ADR-252: On Linux, reduced motion is read from the desktop portal, then from GNOME's animations switch

- Status: Accepted; amends [ADR-182](ADR-182-reduce-motion-is-read-on-a-thread-and-waited-for-at-most-a-second.md)
- Date: 2027-01-01
- Decision: Where `TILES_MOTION` is unset, `tiles run` on Linux asks the desktop portal for `org.freedesktop.appearance` `reduced-motion` with `gdbus`, and where the portal says no preference or cannot answer reads GNOME's `org.gnome.desktop.interface` `enable-animations` with `gsettings`; a portal 1 or an animations `false` plays the reduced entrance, and both reads share ADR-182's thread and one-second deadline

## Context

Until now only macOS's Reduce Motion was read. On Linux the reduced entrance came only from `TILES_MOTION=reduce`, so someone who had asked their desktop for less motion still got the full entrance. Emil Kowalski's animation skills (`emilkowalski/skills` at f5ea3bc734), which Tiles' motion follows, make missing reduced-motion handling a finding.

Linux desktops say it in two places:

- **The desktop portal**, `org.freedesktop.portal.Settings`, key `org.freedesktop.appearance` `reduced-motion`: 1 is reduced motion, 0 no preference, and an unknown value counts as 0. It is the one cross-desktop place for it, added to the portal in November 2025. GNOME's backend answers from its accessibility switch (`org.gnome.desktop.a11y.interface` `reduced-motion`), and KDE's from its animation speed set to instant (`AnimationDurationFactor` 0). Portals and desktops from before then do not have the key, and the call fails.
- **GNOME's animations switch**, `org.gnome.desktop.interface` `enable-animations`, which GNOME's settings set off for reduced motion before the accessibility key, and which GTK's `gtk-enable-animations` follows. Firefox reads that as `prefers-reduced-motion` on Linux. KDE Plasma's settings for GTK programs write it too when its animations are off.

## Decision

- **Where.** On Linux only. macOS reads `defaults` as before. Other systems read nothing.
- **In order.** `gdbus call --session` to `org.freedesktop.portal.Desktop`, method `org.freedesktop.portal.Settings.ReadOne`, asking `org.freedesktop.appearance` `reduced-motion`. It prints `(<uint32 N>,)`: N 1 reduces motion, and GNOME's switch is not read. Any other number is no preference, not motion on, so GNOME's switch is read next, as it is where `gdbus` fails, is missing, or prints anything else: `gsettings get org.gnome.desktop.interface enable-animations` prints `false` to reduce motion, `true` not to, and anything else is unreadable.
- **How long.** Both run on ADR-182's thread, one after the other, within its one-second deadline from the read's start. A program still running at the deadline is killed by its process id, and none is started after it. Past the deadline the setting is unreadable, and unreadable means on.
- **Nothing new is installed or fetched.** `gdbus` and `gsettings` ship together with GLib on Linux desktops and are found on `PATH`. No library is linked, and the reads stay on the machine's own session bus and settings.
- `tiles doctor` names the source `the desktop's reduced motion`; on macOS it stays `macOS Reduce Motion`.

## Consequences

- On GNOME, KDE Plasma and other desktops whose portal has the key, the desktop's reduced-motion switch plays the reduced entrance (a 150 ms fade, nothing moving). On GNOME, turning animations off does too, whether the portal says no preference or has no key. `TILES_MOTION` still wins over both.
- Over SSH, in a container or anywhere with no session bus, `gdbus` fails at once. `gsettings` then reads that user's GNOME key where one is set; where none is, it reads its default, `true`, and the entrance is on, as before.
- A desktop with neither (no portal key, no GNOME settings) cannot be read; `TILES_MOTION=reduce` remains the way to ask.
- Tests: `motion::tests` in `tiles-cli` runs stand-in `gdbus` and `gsettings` for each answer, the order and the shared deadline, and checks that a Linux launch starts the read.
