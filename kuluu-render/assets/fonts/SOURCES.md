# Font sources

All five files carry the bracket patch: `scripts/add_bracket_glyphs.py` adds Kuluu-owned outlines for
U+3010 and U+3011. No other glyph differs from the original files, except in `KuluuListSans.ttf`.
Each entry gives the hash of the original file and the hash of the patched file in this directory.

`DejaVuSansMono-Oblique.ttf` is patched from the official DejaVu 2.37 release.

- Release: https://github.com/dejavu-fonts/dejavu-fonts/releases/tag/version_2_37
- Archive: `dejavu-fonts-ttf-2.37.tar.bz2`
- Archive path: `dejavu-fonts-ttf-2.37/ttf/DejaVuSansMono-Oblique.ttf`
- Original SHA-256: `742097840c541870e8d6dc5c9b37bb1ceeea6c0dedd1d475faf903ef9df734b0`
- Patched SHA-256: `6a2ce3795e19f0c023c7db8f74f878ae7f48be946eed7fd4eed639af84805548`
- License: [DejaVu-LICENSE.txt](DejaVu-LICENSE.txt), identical to the release license.

`DejaVuSansCondensed-BoldOblique.ttf` is patched from the same release archive.

- Archive path: `dejavu-fonts-ttf-2.37/ttf/DejaVuSansCondensed-BoldOblique.ttf`
- Original SHA-256: `43f9fd6b77edf174553cf94857c77c63de7ddb0c6751fd1390e73223518e128f`
- Patched SHA-256: `b0c3d0dfaffda02054fb84a4ad99b69c41d461f90fadaa0800249ed8183e51d5`
- Archive SHA-256: `fa9ca4d13871dd122f61258a80d01751d603b4d3ee14095d65453b4e846e17d7`
- Use: menu list labels.

`KuluuListSans.ttf` is a modified DejaVu Sans, renamed. `scripts/embolden_list_face.py` thickens the
vertical stems by 14 font units; advances and vertical metrics are unchanged. Its hinting is removed.

- Archive path of the original: `dejavu-fonts-ttf-2.37/ttf/DejaVuSans.ttf`
- Original SHA-256: `7da195a74c55bef988d0d48f9508bd5d849425c1770dba5d7bfc6ce9ed848954`
- Source of the script run: the original with the bracket glyphs added, SHA-256 `3e4b8ac4f09c7c9870d88062ce3aaf9880f95b706b8aabda0259a836d29e8270`
  (`git show a2ac25bc3:kuluu-render/assets/fonts/DejaVuSans.ttf`).
- Output SHA-256: `b468cc7fcd608a6247a91b75f506ffba444d78ff859fc4c9bd2c86a2bb22478e`
- Archive SHA-256: `fa9ca4d13871dd122f61258a80d01751d603b4d3ee14095d65453b4e846e17d7`
- License: [DejaVu-LICENSE.txt](DejaVu-LICENSE.txt), which permits modified copies under a name without "Bitstream" or "Vera".
- Use: list rows, the help bar, chat log lines and event messages.

`DejaVuSansMono-Bold.ttf` is patched from the same release archive.

- Archive path: `dejavu-fonts-ttf-2.37/ttf/DejaVuSansMono-Bold.ttf`
- Original SHA-256: `bce60f1b4421acd9ea51ba6623d7024ecbe6817a953e3654df62a5e6bdf8f769`
- Patched SHA-256: `a8ad3740c1f63d7e14bc73443c727831ed422ed199e1f08c0ea321faab329205`
- Archive SHA-256: `fa9ca4d13871dd122f61258a80d01751d603b4d3ee14095d65453b4e846e17d7`
- Use: the screenshot album mark.

`DejaVuSansMono.ttf` is patched from the file in the baseline import (`docs/baseline-import-manifest.json`).

- Original SHA-256: `b4a6c3e4faab8773f4ff761d56451646409f29abedd68f05d38c2df667d3c582`
- Patched SHA-256: `0aa9abb9f9b540a5d2a81210effaefe9f5525d6eaf9bbd21c7a8858d2577986a`
- Use: the default font for other interface text.
