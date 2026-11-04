# Equipment caption art

Equipment uses the original authored italic lettering for slot names and Storage Options.
It does not slant the glyph images again.

The slot captions use `menu    framesus` elements 40–55 in grid order.
Their `menu    menu2fon` letters and `font    font` digits form one caption.
The existing grid owner supplies the `menu    itemslot` backgrounds.
Slot lettering remains below item icons, including equipped slots.

The atlas composes overlapping additive glyph contributions into one cached emission image per caption.
The image stores gamma-space RGB contributions without an sRGB decode during sampling.
`UiLayeredAdditiveMaterial` samples the cell background before calculating its linear-light blend delta.
The caption owner copies that background material after the chrome owner updates its body color.
Selection changes the foreground tint and background UV mapping independently.
Other additive widgets retain their existing material.

The caption plane uses the cell's 32-pixel coordinate space.
Its origin cancels the cell border without changing the flex layout.
Range and Hands retain their authored one-pixel right bearing into the inter-cell gap.
Selection moves that plane one pixel up and left.
Selected lettering uses amber modulation; other lettering retains its authored neutral color and alpha.
The selected reticle is a separate presentation owner.

Storage Options uses element 185's `font    font` lettering and `menu    keytop` triangle.
The existing row bar owns its gauge and focus background.
Caption art contributes no layout size and creates no input target.

The Equipment plugin installs the caption module after its widget update and grid-art loader.
A corresponding text fallback becomes invisible only after every caption quad is available.
Missing or late asset providers leave that fallback intact.
The fallback keeps its existing layout allocation.

Parent cleanup removes caption entities with the Equipment widgets.
The shared atlas retains reusable asset handles for the application lifetime.
No runtime language or asset-pack switch is exposed by this module.
Other menus and missing HUD captions require their own observed mappings.

The baseline observations use pinned reference commit `feca21f0ad3393a44d6b87f328949f805cecd60e` and retail DATs.
Source identities, effective settings, selected-state draw records and captures are under `artifacts/ui-caption-dat-20261103`.
