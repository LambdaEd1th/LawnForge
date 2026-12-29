# Using LawnForge

## Open and switch files

Drop files on **Home** or choose **Open files**. The app routes recognized
extensions to the right tool. For a mixed selection or a name such as
`level.json`, **Open with** sends the whole selection to the tool you choose.
Open a PAM with its PNGs or a DZip archive with its numbered volumes.
Choose **New** to start a document.

Use the path beside the logo to switch tools while keeping your documents
open. In **Data / RTON Editor**, select **Data** to browse the section, its
arrow to jump to another section, or **RTON Editor** to pick another data
tool. Use the arrow keys and Enter to select an item, or Escape to go back.
On narrow screens, open the menu beside the page title.

| Action | macOS | Other platforms |
| --- | --- | --- |
| Find a tool by name or extension | ⌘K | Ctrl+K |
| Switch between open documents | ⌘⇧P | Ctrl+Shift+P |
| Open files from Home, Libraries or About | ⌘O | Ctrl+O |

At widths of 768 pixels or more, select the keyboard icon beside Settings
or press `/` or `?` outside an editor for the full shortcut list.

**Continue working** shows open files and unsaved changes. Use **Open
documents** to switch files or create another document on a phone. Each tool
keeps its tabs while you switch workspaces. Save before quitting or reloading.
**Quick access** pins, theme and accent color persist across sessions.
**Libraries** links each format crate to its repository and tool.

## Tool overview

| Tool | Try this with a file open |
| --- | --- |
| RSB | Switch from archive files to logical resources, filter by mapping status and inspect a texture. |
| RSB Patch | Filter for **Changed** packets or select **Largest delta** to locate the biggest change. |
| PAK | Clear the selection to see the archive format and path separator in **Properties**. Select a file to inspect its path, size and timestamp. |
| DZip | Open the main file and its volumes together. Choose a volume in the file scope to see its entries. |
| SMF | Compare raw and packed sizes. Choose the header and compression level, rebuild and export the container or its MD5 tag. |
| RTON | Switch formats above the editor. Use **Inspector** to jump to a node or review file properties. In binary mode you can also enter a hexadecimal offset. |
| NEWTON | Choose a group, select a record and edit its properties. Follow subgroup references to their linked groups. |
| Compiled Text | Enter the seed to decode, edit the text, then check the SMF header and compression level before encoding. |
| Crypt-Data | Check the processed range, run the conversion and compare input and output bytes before exporting. |
| PAM | Find a clip, select a label to set the playback range, then duplicate or edit a frame on the timeline. |
| Particle | Select an emitter or an active track to locate its XML. Apply and validate edits before exporting. |
| REANIM | Scrub through the track, select a transform and edit its values in the frame inspector. |
| WEM | Preview the audio, check its codec and choose an output format. Convert before saving the result. |
| BNK | Select a chunk by size, filter HIRC objects by type or double-click an embedded WEM to open it in WEM Audio. |

## Arrange side panels

Use the buttons below the file tabs to show or hide a panel. Drag its
divider, or focus the divider and press **←** or **→** to move it by 16
pixels. **Home** and **End** set the minimum and maximum width. **Enter**
restores the default.

LawnForge remembers panel widths per tool. Shrinking the window keeps
those preferences and gives the main view priority. On small screens,
switch views or open a sheet to reach the same controls.

## RTON and Hex Editor

Choose RTON, JSON, YAML or TOML above the editor. Use **+** to create a
document. The adjacent arrow opens files, folders or a new document of a
specific format. Drag tabs to reorder them.

Use the folder and tree buttons beside **Search** in the lower editor
controls to toggle **File List** on the left and **Inspector** on the right.
Opening a folder shows the file tree. Click a name to edit the file, or
use the checkboxes to select files for batch export.

**File List**, **Inspector** and **Byte Info** have separate width settings.

The **Inspector** docks beside JSON, YAML and TOML. In binary mode it
opens as a sheet so **Byte Info** can use the right panel. Each document
remembers its selected section, search and expanded branches.

- In **Outline**, expand branches or search for a key, path or value.
  Select a node or match to jump to the corresponding text or byte.
- In **Properties**, check the file name, input, output, node counts,
  nesting depth and value types.

Edits invalidate the index. Choose **Validate** or **Update index** to
rebuild it without changing which panel is open.

In the binary view, click the offset above the grid to enter a hexadecimal
address. Switch between insert and overwrite with the mode button. **Byte
Info** shows the selected byte, its bits and the RTON fields at that offset.
On narrow screens, open it beside the mode button.

Press **⌘F** or **Ctrl+F** to open Find and Replace below the editor.
Use **Aa** to match case in JSON, YAML, TOML or ASCII. In the text search
field, Enter moves to the next match and Shift+Enter goes back. Close
search to restore the document controls on short screens.

In the binary view, choose **HEX** or **ASCII**. The current match uses
your accent color and other matches use a tint. Drag across bytes or hold
Shift and use the arrow keys to extend the selection. HEX and ASCII
highlight the same bytes. Undo and redo work in both modes.

Saving in binary mode writes the edited bytes directly. Switching to a
structured format validates and decodes the edited document in the background.

## PAM animation

### Navigate and edit

Choose **Open folder**, select a PAM and its images together, or use
**New animation**. The stage, timeline and playback controls appear once a
document is open. Select a clip and a label to set the playback range.
**Layers** appears for animations with plant layers, zombie states or a ground
swatch. On a narrow screen, use the clip picker on the stage. In a short
window, open **Timeline** beside the frame counter. Click the zoom percentage
to reset the view or use **Focus on stage** to hide the side panels.

On wide screens, switch between clips, **Images** and **Sprites** in the
left panel. Use the properties button on the right to make room for the
stage. **Images ZIP**, export and save sit beside the document tabs.

- Select a sprite and frame to insert hold frames, edit labels and stop
  markers, or change instances, transforms and RGBA values. Editing an
  inherited instance creates a keyframe at the selected frame.
- Use **Frame events / advanced editing** to edit commands, clipping and
  other frame fields as JSON. **Apply frame** creates one undo step. Resizing
  preserves the draft. Apply it before switching frames, editing another
  property, saving or exporting.
- Enable **Boundary** and drag an edge or corner to resize the canvas. The
  artwork stays in place and one drag creates one undo step. Preset export
  sizes follow the canvas. Custom sizes stay independent.
- Filter **Images** and **Sprites** with a regular expression. Checkboxes and
  bulk actions control visibility on stage and in rendered exports. Choose
  **Activate** to open a sprite's timeline.

Each tab keeps its view and undo history. Reordering tabs preserves the
playhead. Playback options remember loop, reverse, autoplay, speed and boundary
settings. Use the folder menu to open additional files or **Close all**.
You can cancel closing all tabs if any document has unsaved changes.

### Save and export

**Save PAM** writes the document and preserves the original bytes for an
unchanged binary input. Numeric edits use PAM's fixed-point precision.
Drawing, curve-based tweens and FLA/XFL import and export are unsupported.

| Export | Output |
| --- | --- |
| PNG | Transparent image of the current frame |
| APNG / WebP | Playback range at the current playback FPS |
| JSON / YAML / TOML | Structured animation data |
| Images ZIP | Loaded PNGs in `<name>_sprites.zip` with original dimensions and alpha |

The 1×–4× presets scale the canvas and content together. Custom canvas sizes
keep content at 1×. The stage and rendered exports use WGPU. Web exports run
in a cancellable Worker. Images ZIP ignores transforms and visibility filters,
numbers duplicate names and lists missing images in `_missing-images.txt`.
Exports leave unsaved edits pending.

## Selecting archive entries

PAK, DZip and both RSB views share the same selection controls. PAK and
RSB **Physical files** use a list. DZip and RSB **Logical resources** also
offer a grid. Changing the layout or sorting keeps the selection.

- Click a row to select it. Double-click or press Enter on the row to open it.
  Use checkboxes or Ctrl/⌘-click to toggle individual items. Shift-click
  selects a range in the current order.
- Use the header checkbox or press Ctrl/⌘+A in the list to select all
  matching rows, including those outside the visible area. Press Escape
  in the list or click the selection count to clear it.
- Folders include their descendants. The details panel shows how many
  entries the selection covers. Selecting a folder and a file inside it
  includes that file once.

In PAK and DZip, **Extract selection** exports the checked entries. Clearing
the selection restores **Extract all**, which includes the whole archive.
Review the entry count before confirming **Delete selected**.

### Preview or open a file

In PAK, DZip, either RSB view or BNK **Embedded media**, double-click a file
or focus its row and press Enter. Right-click a single file to choose
**Text preview** or **Hex preview** directly. Closing the preview keeps
the current selection and search.

- Read plain text, JSON, YAML and TOML in place. Switch to **Hex** for
  the original bytes. The reader accepts UTF-8 and BOM-marked UTF-16
  and splits large files into pages. Right-click the text or byte grid
  to copy a selection or select all. Text selection covers the current page.
- Zoom, copy or export a full-size PNG from PNG, JPEG, WebP, BMP, GIF,
  ICO or TIFF. Animated images show a still frame. RSB supplies the
  metadata for PTX textures and atlas regions.
- Play WAV, Ogg, FLAC, MP3, AAC and M4A in the preview. Playback starts
  when you press **Play**. Press Escape to stop playback and close the
  preview. For a WEM, right-click and choose **Audio preview** to listen
  without opening the editor. Codec support depends on the host.
- Unknown binary files and undecodable media open in a read-only **Hex**
  grid. Select bytes in the Hex or ASCII column and copy with Ctrl/⌘+C.
- **Export** in the text, Hex or audio preview saves the entire entry,
  including its original encoding, even when viewing a single page or
  listening to a decoded stream.
- Dedicated formats such as `.rton`, `.wem`, `.compiled.txt`, `.rsbp`,
  `walk.reanim.json` and `scene.pam.yaml` open an independent copy in the
  corresponding editor. A PAM can use nearby images. Use **Replace** in
  the archive to bring an edited file back.
- Extract nested archives before opening them. For split DZip files, include
  the volume containing the selected entry. PAK and DZip support direct
  opening of individual entries up to 512 MiB.

## RSB and RSG

The file and resource views share the folder and details panel widths.
Resizing either view carries over when you switch.

### Physical files

Choose **New RSG** at the archive root to create a packet. Select an RSG to
replace, rename, recompress or remove it. Inside a packet, use **New** to
add files and folders. Only folders containing files persist in the archive.
Right-click, long-press or use the Web keyboard menu key for entry actions.

- Add original bytes to Part 0, import a headerless PTX into Part 1, or
  encode a PNG, WebP or JPEG in the background. File properties control path
  and placement. Raw PTX replacements must match dimensions and format.
  Removing textures updates the PTX indices. Edit logical definitions
  separately in **Resources**.
- Select an item to inspect it without unpacking. Double-click or press
  Enter to open it. Back, Forward and Up restore path, filter, selection and
  scroll position. Each tab remembers its own location.
- Inspect a PTX in Auto, RGBA or Apple channel order. Select the thumbnail
  for a larger preview. On small screens the viewer opens full screen.
- In a texture or resource preview, use the wheel to zoom up to 1600% and
  drag to pan. Double-click to switch between Fit and 1:1. With the canvas
  focused, use `0` to fit, `1` for 1:1 and `+` or `-` to zoom. `Esc` closes the viewer.
- Right-click the image to copy it. Export a full-resolution PNG from the
  preview header or the same context menu. Browser clipboard access
  requires a secure context.
- Check several RSG packets at the archive root and choose **Extract** for a
  ZIP of raw `.rsg` files. Inside a packet, check files and folders together
  to extract a ZIP that preserves their paths and original file formats.
  On Web, batch downloads split at 512 MiB of file data per ZIP. Larger
  individual entries are skipped and listed in `_export-errors.txt` when
  other entries succeed. Select a single RSG to download it directly.
  Extracting one folder downloads a ZIP on Web. Desktop writes that folder
  to a chosen directory without overwriting existing files.
- Use **Delete selected** in the details panel or **Delete** from a checked
  row's menu. Review the count before confirming. Deleting physical entries
  does not update references in resource manifests. Save the archive to commit edits.

### Logical resources

Open **Resources** from the address bar. The explorer combines v3/v4 embedded
descriptions and packaged `RESOURCES.RTON` and `.NEWTON` manifests.
Import RTON, NEWTON or resource-description JSON to map additional resources
in this tab. External manifests leave the archive unchanged.

Search includes subfolders. Filter by group, type or mapping status.
Directories retain source casing and match case-insensitively. The explorer
keeps variants distinct, merges complementary fields and preserves conflicting
definitions. The footer lists the source manifests. Matching considers full
paths, subgroup and extensions. Missing, ambiguous, generated and unlisted
resources have distinct states. Locate a logical ID in the physical browser
to find its file. Atlas children point to a crop of the parent texture.

**Edit definition**, **Add definition** and **Delete definition** update
matching internal manifests after validation. Unknown RTON fields and slots
are retained. Changing an atlas ID updates child references. Editing paths
or groups leaves physical files in place. Deleting a definition preserves
the file and is blocked for referenced atlases. Use **Save** to commit edits.

**Replace content** accepts same-size PNG, WebP or JPEG images for textures
and atlas children. The original texture format is re-encoded. Lossy encoding
can affect the whole atlas. Check references in PAMs, levels and scripts
separately.

### Open and export resources

Opening a PAM from either RSB view resolves image IDs using the group,
locale, resolution and dimensions, then
crops atlas children in memory. Ambiguous and missing matches are reported.

A single file saves directly. Batch ZIPs use
logical paths, disambiguate duplicate names and report skipped entries.
Ordinary files keep their bytes and atlas crops export as transparent PNGs.
Web batches split after 512 MiB of payload. Cancellation leaves completed
downloads intact.

On Web, the browser retains the file handle and reads metadata and RSG
slices on demand. Unmodified **Save as** downloads the original. Edited saves
combine rebuilt metadata, changed packets and unchanged slices. The browser
limits metadata to 128 MiB and individual reads to 256 MiB. Use desktop for
larger packets. RSB offsets have a 4 GiB format limit.

## Other controls

- In **PAK and DZip**, switch between **Archive settings** and the selected
  entry's **Details** below the tabs. Switching panels keeps a settings
  draft. Choose **Apply** to update the archive or **Cancel** to discard it.
  On phones, switch panels above the list.
- On phones, choose a **NEWTON** group and then a record, or choose
  **All** for all three panels. **BNK** offers separate browse and edit views.
- In **WEM**, focus the playback controls. Space or K toggles playback, Left and
  Right skip five seconds, Home and End seek to either end, and M toggles
  mute. Unmuting at zero volume restores the last audible level for that tab.

## Logs

**Settings → Logs** shows file, processing and export events. Some events
include the outer file name. Paths, document contents, keys, seeds and raw
error details are omitted. Look in the workspace for detailed errors.
