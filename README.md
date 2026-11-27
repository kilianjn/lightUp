# lightUp – Lithophan-Lampen-Generator

Ein Programm in Rust, das aus Bildern komplette **Lithophan-Lampen** zum 3D-Drucken
erzeugt. Es macht einen Lithophan-Zylinder für eine Lampenfassung (E27/E14), dazu
Sockelplatte, Adapterringe und ein rundes Deckel-Lithophan mit eigenem Bild.
Alle Teile entstehen in einem Rutsch und passen zusammen.

![Live-Vorschau mit Lichtsimulation](docs/vorschau_licht.png)

## Funktionen

**Bildbearbeitung für Lithophane** (für Zylinder und Deckel getrennt)
- Drehen (90°-Schritte), horizontal/vertikal spiegeln
- Einpassen: *Füllen (zuschneiden)*, *Einpassen (mit Rand)* oder *Strecken*, dazu Zoom und Versatz
- Helligkeit, Kontrast, Gamma
- Tonwertkorrektur (Schwarz-/Weißpunkt) und automatische Tonwertspreizung
- Histogrammausgleich (stufenlos)
- Weichzeichnen/Entrauschen und Schärfen (Unscharf maskieren); Radien in mm, damit Vorschau und Export gleich aussehen
- Negativ (invertieren)
- Kennlinie *linear* oder *physikalisch (Beer-Lambert)* mit einstellbarer Lichtdämpfung des Filaments

**Live-Vorschau**
- 3D-Ansicht des ganzen Zusammenbaus mit Fassung und Leuchtmittel als Attrappe
- Modus **„Licht an“**: simuliert, wie das Lithophan mit Licht von innen leuchtet
- Schnittansicht (Relief innen und Passungen sehen), Explosionsansicht, Teile ein-/ausblenden
- Tab **„Bilder & Lichtsimulation“** mit abgewickeltem Zylinderbild und Deckel
- Jede Änderung erscheint sofort (Berechnung im Hintergrund, typ. < 50 ms)
- Prüfungen mit Hinweisen: Wandstärke zu dünn, Fassung zu groß, Leuchtmittel passt nicht, Rand kürzer als die Nut …

**Erzeugte Teile** (binäre STL, geschlossen, liegen druckfertig auf z = 0)

| Datei | Teil | Zweck |
|---|---|---|
| `…_zylinder.stl` | Lithophan-Zylinder | Lampenschirm mit massiven Rändern oben/unten, Relief innen oder außen, Bild rundherum wiederholbar |
| `…_sockelplatte.stl` | Sockelplatte | Wird mit dem Schraubring der Fassung festgeklemmt; Loch fürs Fassungsgewinde, Nut für den Zylinder, Lüftungsschlitze |
| `…_deckelring.stl` | Deckelring (Adapterring oben) | Steckt auf dem oberen Zylinderrand, trägt den Deckel |
| `…_deckel_lithophan.stl` | Deckel-Lithophan | Runde Lithophan-Platte mit eigenem Bild, Größe passt automatisch zum Deckelring |
| `…_fassungsadapter.stl` | Fassungs-Adapterring (optional) | Reduzierring, z. B. Sockelplatte für E27 mit E14-Fassung verwenden |
| `…_projekt.json` | Projektdatei | Alle Einstellungen zum späteren Weiterarbeiten |
| `…_anleitung.txt` | Anleitung | Maße, Druckhinweise und Montageschritte |

Die Passmaße (Nutbreite, Deckeldurchmesser, Lichtöffnung …) werden aus Zylinderdurchmesser,
Randstärke, Spiel und Wandstärke berechnet. Ändert man den Zylinder, wachsen alle anderen
Teile mit.

![Schnitt durch den Zusammenbau](docs/schnitt_passungen.png)

## Aufbau der Lampe

```
        ┌──────────────┐  ← Deckel-Lithophan (liegt im Deckelring)
       ┌┴──┐        ┌──┴┐ ← Deckelring: Nut unten, Auflage für den Deckel oben
       │   │        │   │
       │   │        │   │ ← Lithophan-Zylinder (Ränder stecken in den Nuten)
       │   │  (  )  │   │ ← LED-Leuchtmittel
       └┬──┘  ┌┴┴┐  └──┬┘
     ═══╧═════╧══╧═════╧═══ ← Sockelplatte, geklemmt vom Schraubring
              │  │          ← Fassung (E27/E14) am Lampenfuß
```

1. Schraubring der Fassung abschrauben, Sockelplatte (Nut nach oben) aufs Gewinde stecken, Schraubring wieder festdrehen
2. LED-Leuchtmittel einschrauben
3. Zylinder in die Nut der Sockelplatte stecken
4. Deckelring mit der Nut nach unten aufstecken, Deckel-Lithophan einlegen

> **Wichtig:** Nur LED-Leuchtmittel verwenden. PLA wird ab ca. 55 °C weich, Glühbirnen und
> Halogen sind zu heiß. Sockelplatte und Ringe am besten aus PETG drucken.

## Installation

Benötigt wird [Rust](https://rustup.rs) (stable).

```bash
git clone https://github.com/kilianjn/lightUp.git
```

```bash
cd lightUp
```

```bash
cargo run --release
```

Unter Linux braucht die Oberfläche die üblichen X11/Wayland-Bibliotheken
(z. B. `libxkbcommon-x11-0`, `libgl1`). Windows und macOS brauchen nichts weiter.

## Bedienung

1. **Zylinder-Bild laden** (Knopf oder Bild ins Fenster ziehen). Werden zwei Bilder gleichzeitig hineingezogen, wird das zweite zum Deckelbild.
2. Bild bearbeiten. **„Höhe an Bild anpassen“** wählt die Zylinderhöhe so, dass das Bild unverzerrt und ohne Beschnitt passt.
3. Zylinder-Maße und Wandstärken einstellen und mit **„Licht an“** prüfen.
4. Optional ein **Deckelbild** laden. Ohne Bild wird eine gleichmäßige Streuscheibe erzeugt.
5. **Fassung** wählen und das **Loch Ø auf die eigene Fassung abstimmen** (Außengewinde messen; die Voreinstellungen E27 ≈ 40,5 mm und E14 ≈ 29 mm sind nur Richtwerte).
6. **„Alle Teile exportieren“** schreibt alle STLs, die Projektdatei und die Anleitung in den Zielordner.

Kamera: linke Maustaste drehen, rechte (oder mittlere) verschieben, Mausrad zoomen, Doppelklick zurücksetzen.

### Ohne Oberfläche (Kommandozeile)

```bash
cargo run --release -- export --bild foto.jpg --deckel deckel.png --aus mein_export --name Oma
```

```bash
cargo run --release -- export --projekt mein_export/Oma_projekt.json --aufloesung 0.2
```

`lightup --help` zeigt alle Optionen. Die Kommandozeile lässt sich auch ganz ohne GUI-Abhängigkeiten bauen:
`cargo build --release --no-default-features`.

## Druckempfehlungen

- Weißes PLA/PETG, Schichthöhe 0,1–0,15 mm, Düse 0,4 mm
- Lithophan-Teile mit 100 % Füllung, keine Stützen
- Zylinder stehend drucken (wie exportiert), ggf. mit Brim
- Deckel flach drucken, Relief nach oben
- Deckelring wie exportiert drucken (Nut unten, wird überbrückt)
- Sitzt der Zylinder zu stramm oder zu locker: **Passung → Spiel je Seite** anpassen (0,15–0,3 mm)

Typische Werte: Wandstärke 0,8 mm (hell) bis 3,0 mm (dunkel), Export-Auflösung 0,2–0,25 mm.

## Projektstruktur

```
src/
  params.rs              Parameter, Voreinstellungen, abgeleitete Passmaße (Layout)
  imaging.rs             Laden, Zuschnitt, Tonwerte, Schärfen, Histogrammausgleich
  geometry/lithophane.rs Zylinder und Deckel aus Helligkeitskarten
  geometry/polar.rs      Ringe/Platten aus Polar-Zellen (immer wasserdicht)
  geometry/sweep.rs      Rotationskörper mit variablem Profil
  geometry/parts.rs      Alle Teile in einem Rutsch erzeugen
  mesh.rs                Dreiecksnetz, Wasserdicht-Prüfung, STL-Export
  export.rs              Export aller Dateien und Anleitung
  gui/                   Oberfläche (egui), OpenGL-Vorschau, Hintergrund-Threads
```

Tests (`cargo test`) prüfen u. a., dass alle Teile geschlossene, korrekt orientierte Netze
sind und dass Zylinderrand, Nuten und Deckel zueinander passen.
