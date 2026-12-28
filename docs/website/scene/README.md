# The website's 3D pictures

Our own models, rendered with Blender's Python module (`pip install bpy`, 5.3) on an NVIDIA card. Pictures land in
`out/`, which isn't committed; convert them to WebP (quality 90) for `site/img/`.

- `python scene.py front,tall,iso day,night,hp,p32,p32b,lap 1920 90`: the desk, one picture per light. The page adds
  them together, so a slider is the opacity of one picture. `front` is for wide windows, `tall` for narrow ones (1280 wide).
- `iso` is for the sunset story; `iso-dusk` is its day picture tinted by `strip.py`.
- `python strip.py out <folder>`: cuts the `iso` pictures into the four times of day.
- `python extra.py keys up-ot,down-ot,up-ed,down-ed 1920 72`: two computers, one monitor.
- `python extra.py cable all,off 2200 72`: will it work, with and without the signal.

The PNG files here are what the screens show.
