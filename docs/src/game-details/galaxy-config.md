# Galaxy Configuration

The server embeds `crates/bin/galaxies/blitz.yaml` at compile time and uses it
when you create a galaxy in the browser. There is no runtime rules-file option
or game-mode selector. The other file, `classic.yaml`, is not used by the
server; use `blitz.yaml` as the reference for the current YAML format.

For local changes, edit `blitz.yaml`, rebuild with `just serve` and create a
new galaxy. Existing galaxies keep the configuration stored when they were
created. See [Development](../technical/development.md#local-server-and-player-smoke)
for an in-memory session if you want to try changes without touching a file-backed
save. `DATABASE_URL` selects the database, not the rules file.

## Rules File

The root fields are `system_count`, `size` (with `x` and `y`), and `systems`.
`systems.resources` sets starting resources and `systems.structures` defines
buildings. For example, the Asteroid Mine entry in `blitz.yaml` has these
settings (other buildings are omitted):

```yaml
systems:
  structures:
    asteroidmine:
      multiplier: 1.25
      production:
        metal: 60
      cost:
        metal: 10
        water: 10
        crew: 10
        time: 100
```

`starting_level` defaults to zero. `production` sets resource rates per hour,
`cost` sets resources and time in ticks, and `storage` sets resource capacity.
At level L ≥ 1, each section scales its base values by `multiplier^(L-1)`.
Set `multiplier` inside a section to override the structure-wide multiplier
for that section. The multiplier defaults to `1.0` if neither value is set.
