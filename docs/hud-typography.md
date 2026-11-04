# Scoped HUD typography

The observed baseline uses italic text for compact HUD labels and values.
Chat bodies, item descriptions, item-list names and descriptive toolbar help use upright text.
These roles require separate font selection.

`HudTypographyPlugin` owns scoped font policy after Update creates or refreshes widgets.
`HudTypographySet` runs before `UiSystems::Prepare` in PostUpdate.
The existing global UI font initializes ordinary text during Update.
The scoped provider finalizes selected labels before text measurement.

Party names and the Equipment status name reuse `EntityNameFont`.
When that provider is absent, those labels retain the regular UI face.
Other observed labels use an independently selected `HudFace`.
Its default is the bundled DejaVu Sans Mono Oblique face; `Regular` selects the existing upright face.
Omitting the provider preserves existing fallback text.
No runtime face switch is exposed.

The selector reads typed widget roles instead of matching displayed strings.
A selected outlined label gives the same face to every outline sibling.
The toolbar capacity numerator and denominator form one font family.
Their neighboring title and help sentence remain upright.

The policy covers party values and headings, target headings, network text, clock coordinates, Status summaries, Job Levels cells, Equipment summary values and gil.
Job Levels shares cell entities with other Status pages.
Those cells return to the regular face when another page reuses them.
Equipment item descriptions and storage list rows retain their regular source.
Original static menu lettering and missing widgets are separate presentation contracts.

The two bundled faces have matching ASCII and ellipsis advances, units and line height.
Existing width budgets, font sizes, flex layout, line pitch, colors, hit targets and command owners remain unchanged.
Their glyph contours still differ from the original DAT font.
Style coverage does not establish numerical font fidelity.

The provider owns font assets for the application lifetime and creates no UI entities.
Existing feature owners remove their labels during screen or session cleanup.
The provider safely ignores absent or removed labels.

The baseline evidence uses reference commit `feca21f0ad3393a44d6b87f328949f805cecd60e`, retail DATs and verified baseline settings.
Rendered observations and source identities are under `artifacts/ui-typography-20261103`.
