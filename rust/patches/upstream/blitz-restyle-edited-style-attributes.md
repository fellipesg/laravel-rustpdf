# Blitz: elements whose `style` attribute is edited never share a computed style

Target: DioxusLabs/blitz (blitz-dom 0.3.0-beta.7). Status: not reported. Patch: `series/blitz-dom/0007-restyle-edited-style-attributes.patch`. Test here: `rust/tests/collapse_style_sharing.rs`.

## Issue text

**Title:** Memory: each element restyled after a `style` attribute edit keeps its own `ComputedValues`

When the `style` attribute of an element is rewritten after the first style pass (a consumer that adjusts inline styles before layout), the element is restyled through Stylo's `CascadeWithReplacements`, which does not consult the style sharing cache. Each of the 100,000 cells of a large table whose cells were edited kept a `ComputedValues` of its own: about 1.1 GB peak, where cells with equal styles could share one.

## Proposed change

`BaseDocument::restyle_edited_elements_from_scratch` drops the computed style of every element whose `style` attribute was rewritten since the last style pass. The next pass matches the element from scratch, so equal styles share again. The method is called by the consumer after its edits; nothing changes for documents that do not edit `style` attributes.
