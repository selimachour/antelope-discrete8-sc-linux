# Screenshot preparation

Use lossless ImageMagick cropping for these technical reference images, as requested by the user. Keep all retained pixels identical: no generation, scaling, sharpening or recoloring.

Trim to each FX panel's actual edges. For menu captures, retain both the category menu and effect submenu, including their outlines and grayed-out entries. Staggered menus can leave background inside their combined rectangular bounds.

Originals are preserved in `.originals/`, with their relative folders and filenames. `crops.json` records each crop rectangle, original/cropped dimensions, hashes and pixel-identity verification. The FX catalog's screenshot source records point to the cropped files and retain the original identities and backup paths.

For newly added screenshots, inspect the edges before selecting the crop. Keep the original, crop with ImageMagick, verify the retained pixels, then update the manifest and any catalog source hash/dimensions. Apply the same lossless trimming to future screenshot additions when working with them.
