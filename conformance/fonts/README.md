# خطوط اختبارات المطابقة

نسخ حرفية من الأرشيف البحثي المحلي (للقراءة فقط)، بلا تنزيل. كل الخطوط مرخَّصة بترخيص SIL Open Font License 1.1، ونصوص الترخيص بجوارها. تحقق منها بـ`shasum -a 256 *.otf *.ttf`. ويولّد هذا الملف `conformance/generate.py`.

| المفتاح | الملف | SHA-256 | المحاور (الافتراضي) | نص الترخيص | المصدر | حقوق النشر (`name` ID 0) |
|---|---|---|---|---|---|---|
| `plex_ar` | `IBMPlexSansArabic-Regular.otf` | `43e49963739117096e589ab50e776535d8028fd10a1cd716320616c15168f60e` | — | `Plex-OFL.txt` | `research/archive/visual-geometry/type/fonts/IBMPlexSansArabic-Regular.otf` | Copyright 2019 IBM Corp. All rights reserved. |
| `noto_ar` | `NotoSansArabic.ttf` | `930b71f4cb4ae3eebe1efccbd5eecda5dd0c7de642af3f62c838bbdeac7afc18` | `wght` 100–900 (400), `wdth` 62.5–100 (100) | `Noto-OFL.txt` | `research/archive/visual-geometry/type/fonts/NotoSansArabic.ttf` | Copyright 2022 The Noto Project Authors (https://github.com/notofonts/arabic) |
| `plex_la` | `IBMPlexSans-Regular.otf` | `c2d471ed566d2b4ca41edd775812edb1139fe9378398778a3c22dd1b1ef09203` | — | `Plex-OFL.txt` | `research/archive/visual-geometry/type/fonts/IBMPlexSans-Regular.otf` | Copyright 2018 IBM Corp. All rights reserved. |
| `amiri` | `Amiri-Regular.ttf` | `f3615b08cc3d78409474c28ed7c9e0fb5cc42435e12080a385e1a4163ab46708` | — | `Amiri-OFL.txt` | `research/archive/visual-geometry/sources/resvg/crates/resvg/tests/fonts/Amiri-Regular.ttf` | Copyright (c) 2010-2016, Khaled Hosny <khaledhosny@eglug.org>. |
| `noto_sans` | `NotoSans-Regular.ttf` | `6b04c8dd65af6b73eb4279472ed1580b29102d6496a377340e80a40cdb3b22c9` | — | `NotoSans-NotoSerif-OFL.txt` | `research/archive/visual-geometry/sources/resvg/crates/resvg/tests/fonts/NotoSans-Regular.ttf` | Copyright 2015 Google Inc. All Rights Reserved. |
| `noto_serif` | `NotoSerif-Regular.ttf` | `0fa6d56e4d826f72c1bc6c287b43fa1ae85b4369339f989cfa5bdf1595f22673` | — | `NotoSans-NotoSerif-OFL.txt` | `research/archive/visual-geometry/sources/resvg/crates/resvg/tests/fonts/NotoSerif-Regular.ttf` | Copyright 2015 Google Inc. All Rights Reserved. |
| `source_sans` | `SourceSansPro-Regular.ttf` | `30e35dda7a179dadec11c58e89835b5006ee69d3bd43b55a91dd52f1f02a8cac` | — | `SourceSansPro-OFL.md` | `research/archive/visual-geometry/sources/resvg/crates/resvg/tests/fonts/SourceSansPro-Regular.ttf` | © 2010 - 2019 Adobe Systems Incorporated (http://www.adobe.com/), with Reserved Font Name ‘Source’. |
| `roboto_flex` | `RobotoFlex.subset.ttf` | `724582eca27d1159d06bf62f5f9cb10322e6c2229db28850c42be79a4d8f496e` | `opsz` 8–144 (14), `wght` 100–1000 (400), `GRAD` -200–150 (0), `wdth` 25–151 (100), `slnt` -10–0 (0), `XOPQ` 27–175 (96), `YOPQ` 25–135 (79), `XTRA` 323–603 (468), `YTUC` 528–760 (712), `YTLC` 416–570 (514), `YTAS` 649–854 (750), `YTDE` -305–-98 (-203), `YTFI` 560–788 (738) | `RobotoFlex-OFL.txt` | `research/archive/visual-geometry/sources/resvg/crates/resvg/tests/fonts/RobotoFlex.subset.ttf` | Copyright 2017 The Roboto Flex Project Authors (https://github.com/TypeNetwork/Roboto-Flex) |

- `NotoSans-NotoSerif-OFL.txt`: الملف المحلي `Noto-LICENSE-OFL.txt` في مصدرهما لا يحمل سطر حقوق النشر، فكُتب قبله سطر حقوق النشر من جدول `name` في الخطين.
- `research/archive/visual-geometry/sources/hyperglot/tests/Noto_Sans_Arabic/NotoSansArabic[wdth,wght].ttf` مطابق بايتًا ببايت لـ`NotoSansArabic.ttf` (البصمة نفسها)، فهو الخط المتغير نفسه ولم يُنسخ مرتين.
- `RobotoFlex.subset.ttf` مجموعة جزئية (U+0020–U+007E) بكل محاورها، كما أعدّها مشروع resvg (`README.md` في مصدره)؛ فما خرج عنها من حروف يُرسم بـ`.notdef`.
- **لا خط نستعليق محليًّا:** الأردية والفارسية في الحزمة بخط النسخ (Amiri وNoto وPlex العربي).
