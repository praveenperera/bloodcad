# Inter Bold, reduced

Two small fonts for the tests and the label example, made from
[Inter](https://github.com/rsms/inter) 4.1 by the Inter Project Authors. They are under the
[SIL Open Font License 1.1](LICENSE.txt), not the license of this repository. Use the full font
from the link for other letters.

| File | Outlines | Letters |
| --- | --- | --- |
| `Inter-Bold-subset.ttf` | TrueType | ASCII, Latin-1 without the soft hyphen, Latin Extended-A without `ŉ`, `€` and the arrows `←` to `↙` |
| `Inter-Bold-subset.otf` | CFF | `ABPTVaioré58%.-` and space |

Both keep their kerning. To make them again from `Inter-4.1.zip`
(SHA-256 `9883fdd4a49d4fb66bd8177ba6625ef9a64aa45899767dde3d36aa425756b11e`), with fonttools 4.60.1
and cffsubr 0.4.0:

```sh
pyftsubset extras/ttf/Inter-Bold.ttf --unicodes=U+0020-007E,U+00A0-017F,U+20AC,U+2190-2199 \
  --layout-features=kern --no-hinting --name-IDs='*' --output-file=Inter-Bold-subset.ttf
pyftsubset extras/otf/Inter-Bold.otf --text='ABPTVaioré58%.- ' \
  --layout-features=kern --no-hinting --name-IDs='*' --output-file=plain.otf
python -c 'import cffsubr; from fontTools.ttLib import TTFont
f = TTFont("plain.otf"); cffsubr.subroutinize(f); f.save("Inter-Bold-subset.otf")'
```
