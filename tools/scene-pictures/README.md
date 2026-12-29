# scene-pictures

Turns ISOSCELES's preset previews into the tracker's scene pictures: each of
the 9,795 Cream of the Crop previews, scaled to cover 160x90 and written back
as JPEG quality 80 — the same size and quality the droid keeps when it takes a
scene's picture itself.

`android/pictures.sh` builds and runs it; on its own:

```
cargo run --release -p scene-pictures -- <src> <dst>
```

walks `<src>` for `*.jpg`, writes each to the same relative path under `<dst>`,
and skips pictures already made.
