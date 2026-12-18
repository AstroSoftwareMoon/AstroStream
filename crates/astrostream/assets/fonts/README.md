Inter 4.1 (SIL Open Font License 1.1, see `Inter-LICENSE.txt`) from
https://github.com/rsms/inter, subset with fonttools to drop the Unicode
Private Use Area (U+E000–U+F8FF) so it doesn't hide the Phosphor icon font:

    pyftsubset Inter-Regular.ttf --unicodes="U+0000-DFFF,U+F900-FFFF,U+10000-10FFFF" \
      --layout-features='*' --name-IDs='*' --notdef-outline --glyph-names
