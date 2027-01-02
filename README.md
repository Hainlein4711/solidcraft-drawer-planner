# Drawer & Storage Organizer Planner (`drawer-planner`)

[![CI](https://github.com/Hainlein4711/solidcraft-drawer-planner/actions/workflows/release.yml/badge.svg)](https://github.com/Hainlein4711/solidcraft-drawer-planner/actions/workflows/release.yml)

Parametric drawer storage and organizer plugin for [SolidCraft](https://github.com/Hainlein/Solidcraft). Requires SolidCraft 0.79.0 or newer. Generates exact-fit drawer bin matrices, divider grids, labeled compartment trays, and stackable trays with matching lids.

![Drawer & Storage Organizer Planner](images/workshop-card.png)

## Demo

![Drawer & Storage Organizer Planner Demo](images/demo.gif)

[Watch Full HD Demo (MP4)](images/demo.mp4)

## Tools

- **Drawer Bin Matrix** (`drawer-grid-bins`) — Subdivides any drawer footprint into a grid of individual solid storage bins with configurable clearance and front finger scoops.
- **Drawer Divider Grid** (`divider-grid`) — Builds a full-footprint X/Y divider grid with optional outer perimeter frame.
- **Labeled Compartment Tray** (`label-tray`) — Creates a multi-bay tray with a front label ledge and recessed label slot.
- **Stackable Tray & Lid** (`tray-stack-lid`) — Generates a recessed-lip stackable tray and an optional matching lid.
- **Drawer Cutlist & Fit** (`open-cutlist`) — Opens a docked panel with the size and estimated PLA weight of every body.
- **Print Cut List** (`cut-list`) — Lists the parts with quantity and size on a printable A4 Drawing sheet. Also on the panel as **Print**.
- **Edit Last Layout** (`edit-last`) — Reopens the previous drawer layout dialog with its saved parameters.


## Cut list

**Print Cut List** adds an A4 Drawing sheet named *Cut List* to the design, which you can print or save as PDF. Pick the bodies to list, or leave **Bodies** empty to list every body.

- Sizes are the outer width, depth and height of each body in millimeters, measured along X, Y and Z.
- Equal sizes share one row, with the quantity in front.
- The sheet does not follow later changes. Run the command again for a new one.

## Works well with

- [Tool Inserts](https://workshop.solidcraft.io/plugin/hainlein/tool-inserts)
- [Board Game Inserts](https://workshop.solidcraft.io/plugin/hainlein/boardgame-inserts)
- [Cabinet Doors & Millwork](https://workshop.solidcraft.io/plugin/hainlein/cabinet-doors)

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
