The templates' fonts, each a smaller copy of an open one. The license of each stands beside it.

| Files      | From                                                                       | License                          |
| ---------- | -------------------------------------------------------------------------- | -------------------------------- |
| `serif-*`  | [Source Serif 4](https://github.com/adobe-fonts/source-serif) 4.005        | [serif.OFL.txt](serif.OFL.txt)   |
| `sans-*`   | [Inter](https://github.com/rsms/inter) 4.1                                 | [sans.OFL.txt](sans.OFL.txt)     |
| `narrow-*` | [Carlito](https://github.com/googlefonts/carlito) 1.104                    | [narrow.OFL.txt](narrow.OFL.txt) |
| `grid-*`   | [IBM Plex Sans](https://github.com/IBM/plex) 3.006                         | [grid.OFL.txt](grid.OFL.txt)     |

Each keeps the letters a resume needs in Latin, Cyrillic and Greek, and loses kerning and joined letters: some programs that read resumes take a wide kern for a space and a joined letter for a strange one. A test looks at the files for that. To make one again, with [fonttools](https://github.com/fonttools/fonttools):

```sh
pyftsubset SourceSerif4-Regular.ttf --output-file=serif-400.ttf \
  --unicodes=20-7E,A0-24F,300-36F,370-3FF,400-45F,490-4FF,1E00-1EFF,2010-2015,2018-201E,2020-2022,2026,2030,2032,2033,2039,203A,2044,2070-209F,20A0-20BF,2116,2122,2150-215E,2190-2193,2212,2248,2260,2264,2265 \
  --layout-features=ccmp,locl,mark,mkmk --no-hinting --notdef-outline --name-IDs=0,13,14 --drop-tables+=DSIG,meta,kern
```

The licenses reserve the names of the originals, so a changed file carries another one: "Resume Serif", "Resume Sans", "Resume Narrow" and "Resume Grid", set in the `name` table as 1, 3, 4 and 6 with the style as 2.
