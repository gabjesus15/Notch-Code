# Lights

The notch can set a fixed color on three specific devices, without vendor software running:

| `lights` | Device | How |
|---|---|---|
| `"motherboard"` | MSI Z590 board with USB id `1462:7D06` | HID report |
| `"gpu"` | EVGA RTX 3070 XC3 Ultra | I²C through the NVIDIA driver |
| `"mouse"` | Redragon M711 with USB id `04D9:FC30` | HID report |

It is off unless you ask for it in `config.json`, and each device is checked before anything is written. Something that isn't
exactly one of these won't do anything.

```json
"lights": ["motherboard", "mouse"]
```

On the board and the graphics card the color isn't saved in the device: the notch sets it when it starts and when the PC wakes
up, and without the notch they go back to their own. The mouse remembers it by itself. Close iCUE, Mystic Light or similar
while you use this, or they will fight over the color.

## Adding a device

This is the part of the project where a mistake reaches real hardware. Before writing a single byte:

- **Identify it exactly** by vendor, product and, if there is one, sub-model, and refuse everything else. The same USB id is
  sometimes used by devices that work differently.
- **Read first.** If it can tell you its current state, save it, change only the bytes for the color and send back the rest
  untouched, as `placa` does. Some zones, like fan or pump headers, are not lights.
- **Never send "save" or firmware commands.** Memory in these chips wears out, and a wrong write can be permanent.
- **Use documented packets**, for example those in [OpenRGB](https://openrgb.org)'s documentation. Its code is GPL and this
  project is MIT: learn the facts, don't copy the code.
- **Have the owner watching**, and one change at a time.

Learned the hard way:

- On the Redragon M711, `02 F5 00` pauses the mouse completely until `02 F5 01` arrives or it is unplugged. The notch never
  sends it.
- Keyboards with USB id `258A:0049` are off limits: that id is shared by many models, and some were bricked by other RGB
  programs.
- RAM lights need a kernel driver to reach the memory bus. Those drivers can conflict with anti-cheat software, so this project
  doesn't use them.

Unit tests cover the packets without hardware. To try a real one, with someone watching:

```powershell
$env:LUZ = "mouse=0000ff"; cargo test de_verdad -- --ignored --nocapture
```
