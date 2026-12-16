# Blitz: `Node::layout_data()` panics on text and comment nodes

Target: DioxusLabs/blitz (blitz-dom 0.3.0-beta.7). Status: not reported. Patch: `series/blitz-dom/0001-text-node-layout-data.patch`.

## Issue text

**Title:** `Node::layout_data()` panics for text nodes, `final_layout()` of a text node is unusable

`Node::layout_data()` ends in `_ => panic!("`layout_data` is not available on this node kind")` for text and comment nodes. `Node::final_layout()` goes through it, so code that walks the whole tree and reads the final layout of every node (a paginator or a painter that needs the box of a text run) panics on the first text node.

Layout of a text node is never computed, so there is nothing to read, but the shared default layout is a sensible answer and it is what the other accessors already return for nodes without layout.

**Expected:** `final_layout()` returns the default `Layout` for text and comment nodes.

## PR text

Return the shared default `LayoutData` for text and comment nodes instead of panicking. No behaviour change for element nodes. Found while porting a PDF backend (fulgur-blitz) that reads `final_layout()` for every child of a block.
