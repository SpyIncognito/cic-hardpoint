# Asset licences

## body-skin.webp, body-bones.webp, body-skin-small.webp, body-bones-small.webp

Rendered pictures made from 3D models in BodyParts3D: the skin and the bones as two separate pictures, each in a big and a small size.

- Source: BodyParts3D, version 4.0, "part-of" tree, OBJ files at 99 % detail
  - Download: https://dbarchive.biosciencedbc.jp/data/bodyparts3d/LATEST/partof_BP3D_4.0_obj_99.zip
  - Database page: https://dbarchive.biosciencedbc.jp/en/bodyparts3d/
- Author / licensor: The Database Center for Life Science (DBCLS), Japan
- Licence: Creative Commons Attribution 4.0 International (CC BY 4.0), https://creativecommons.org/licenses/by/4.0/
  - Checked on 21 Dec 2026 at https://dbarchive.biosciencedbc.jp/en/bodyparts3d/lic.html (page dated 2025/02/27) and in the README_e.html shipped with the download (licence section dated 2025/02/25).
- Required attribution (wording set by the licensor):
  "BodyParts3D, © The Database Center for Life Science licensed under CC Attribution 4.0 International"

### Changes we made

- Used only the skin surface (FJ2810) and the bones of the skeletal system (FMA23881) plus the arm and leg bones. Eye parts, discs, arteries and other organs were left out.
- Posed the model: arms turned out from the shoulder, legs turned out from the hip. The skin follows the nearest bone, with a blend at the shoulder and hip, and a blend between the thighs.
- Pressed the outer genitals flat into the groin, for a neutral figure. Removed stretched skin at the armpits and small loose pieces.
- Rendered in three.js (MIT licence) as an x-ray: see-through skin with a light rim, solid shaded bones, a soft glow; white on black, front view, orthographic.
- The app uses both pictures as masks: the skin takes the health colour, the bones a near-white fill.

## body-xray.json

Sizes and the heart position used to build the pictures; kept with the mockup, not shipped.

Nothing in these files comes from the game or from the reference picture.
